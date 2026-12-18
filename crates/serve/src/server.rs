//! `rosetta atlas serve` (E8.1–E8.5): the viewer, embedded in the binary,
//! served on localhost, kept live as files change.
//!
//! | Route | Does |
//! |---|---|
//! | `GET /` and `GET /<file>` | the viewer |
//! | `GET /api/bundle` | the current bundle (`x-rosetta-rev` names its revision) |
//! | `GET /api/ws` | WebSocket: `{"type":"patch",…}` on every change; send `{"type":"resync"}` for the whole bundle |
//! | `POST /api/edit` | write-back: an [`Edit`](crate::edits::Edit) as JSON |
//! | `GET /api/queue` | the review queue |
//!
//! Security: the server binds to 127.0.0.1 unless told otherwise; it
//! answers only requests addressed to a local host name (no DNS
//! rebinding), and writes only for same-origin requests.

use crate::assemble::{self, Options};
use crate::edits::{self, Edit};
use crate::patch::{self, Patch};
use axum::Router;
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use rosetta_extract::Record;
use rosetta_extract::incremental::Incremental;
use rosetta_ir::Graph;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Patches kept for viewers that reconnect a little behind.
const HISTORY: usize = 64;

pub struct Config {
    pub root: PathBuf,
    pub addr: SocketAddr,
    /// Who edits are attributed to.
    pub by: String,
    /// `YYYY-MM-DD`; staleness and edit dates.
    pub today: String,
    /// Open-in-editor link template.
    pub editor: String,
    /// A study plan (E12.1) to run in the viewer, as JSON.
    pub study: Option<String>,
    /// Where study answers are saved, one JSON line each.
    pub results: Option<PathBuf>,
}

struct Live {
    rev: u64,
    bundle: Value,
    graph: Graph,
    records: Vec<Record>,
    history: VecDeque<Patch>,
    inc: Incremental,
    /// The last rebuild: how long it took and which extractors ran.
    last: (Duration, Vec<&'static str>),
}

/// The server's shared state.
pub struct Server {
    cfg: Config,
    live: Mutex<Live>,
    /// One edit and its rebuild must finish before checking the next revision.
    editing: Mutex<()>,
    tx: broadcast::Sender<String>,
}

#[derive(Debug)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl Server {
    /// Extract and assemble the first bundle.
    pub fn new(cfg: Config) -> Result<Arc<Server>, Error> {
        let mut inc = Incremental::new(&cfg.root, None, &[]);
        let t = Instant::now();
        let pass = inc.pass(None).map_err(|e| Error(e.to_string()))?;
        let b = assemble::assemble(&cfg.root, pass.extraction.graph.clone(), &options(&cfg))
            .map_err(diags)?;
        let mut bundle = serde_json::to_value(&b).map_err(|e| Error(e.to_string()))?;
        patch::canonical(&mut bundle);
        let (tx, _) = broadcast::channel(256);
        Ok(Arc::new(Server {
            editing: Mutex::new(()),
            live: Mutex::new(Live {
                rev: 1,
                bundle,
                graph: pass.extraction.graph,
                records: pass.extraction.records,
                history: VecDeque::new(),
                inc,
                last: (t.elapsed(), pass.rerun),
            }),
            cfg,
            tx,
        }))
    }

    pub fn rev(&self) -> u64 {
        self.live.lock().map(|l| l.rev).unwrap_or(0)
    }

    /// How long the last rebuild took, and which extractors ran.
    pub fn last_rebuild(&self) -> (Duration, Vec<&'static str>) {
        self.live.lock().map(|l| l.last.clone()).unwrap_or_default()
    }

    /// Rebuild after `changed` paths (repo-relative; `None` for unknown) and
    /// push a patch if the bundle changed. Returns the new revision.
    pub fn rebuild(&self, changed: Option<&[String]>) -> Result<u64, Error> {
        let mut live = self
            .live
            .lock()
            .map_err(|_| Error("state poisoned".into()))?;
        let t = Instant::now();
        let pass = live.inc.pass(changed).map_err(|e| Error(e.to_string()))?;
        let b = assemble::assemble(
            &self.cfg.root,
            pass.extraction.graph.clone(),
            &options(&self.cfg),
        )
        .map_err(diags)?;
        let mut next = serde_json::to_value(&b).map_err(|e| Error(e.to_string()))?;
        patch::canonical(&mut next);
        live.graph = pass.extraction.graph;
        live.records = pass.extraction.records;
        let ops = patch::diff(&live.bundle, &next);
        live.last = (t.elapsed(), pass.rerun);
        if ops.is_empty() {
            return Ok(live.rev);
        }
        let p = Patch {
            base: live.rev,
            rev: live.rev + 1,
            ops,
        };
        live.rev = p.rev;
        live.bundle = next;
        let msg = json!({"type": "patch", "base": p.base, "rev": p.rev, "ops": p.ops}).to_string();
        live.history.push_back(p);
        while live.history.len() > HISTORY {
            live.history.pop_front();
        }
        let _ = self.tx.send(msg);
        Ok(live.rev)
    }

    fn snapshot(&self) -> (u64, String) {
        let live = self.live.lock().expect("state");
        (live.rev, live.bundle.to_string())
    }

    /// The router, for serving and for tests.
    pub fn router(self: &Arc<Server>) -> Router {
        Router::new()
            .route("/", get(index))
            .route("/api/bundle", get(bundle))
            .route("/api/ws", get(ws))
            .route("/api/edit", axum::routing::post(edit))
            .route("/api/queue", get(queue))
            .route("/api/study", axum::routing::post(study_answer))
            .route("/{file}", get(asset))
            .layer(middleware::from_fn_with_state(self.clone(), guard))
            .with_state(self.clone())
    }

    /// Watch the repo and rebuild on changes, debounced. Runs on its own
    /// thread for as long as the returned watcher lives.
    pub fn watch(self: &Arc<Server>) -> Result<notify::RecommendedWatcher, Error> {
        use notify::Watcher;
        let (tx, rx) = std::sync::mpsc::channel::<notify::Result<notify::Event>>();
        let mut w = notify::recommended_watcher(tx).map_err(|e| Error(e.to_string()))?;
        w.watch(&self.cfg.root, notify::RecursiveMode::Recursive)
            .map_err(|e| Error(e.to_string()))?;
        let me = self.clone();
        let root = self
            .cfg
            .root
            .canonicalize()
            .unwrap_or_else(|_| self.cfg.root.clone());
        std::thread::spawn(move || {
            while let Ok(first) = rx.recv() {
                let mut events = vec![first];
                // Let a save settle: editors write in bursts.
                let until = Instant::now() + Duration::from_millis(40);
                while let Some(left) = until.checked_duration_since(Instant::now()) {
                    match rx.recv_timeout(left) {
                        Ok(e) => events.push(e),
                        Err(_) => break,
                    }
                }
                let mut changed: Vec<String> = events
                    .into_iter()
                    .flatten()
                    .flat_map(|e| e.paths)
                    .filter_map(|p| relative(&root, &p))
                    .filter(|r| !ignored(r))
                    .collect();
                changed.sort();
                changed.dedup();
                if changed.is_empty() {
                    continue;
                }
                if let Err(e) = me.rebuild(Some(&changed)) {
                    eprintln!("rebuild failed: {e}");
                } else {
                    let (took, ran) = me.last_rebuild();
                    eprintln!(
                        "{} changed: rebuilt in {} ms ({})",
                        changed.join(", "),
                        took.as_millis(),
                        if ran.is_empty() {
                            "relinked only".to_string()
                        } else {
                            ran.join(", ")
                        }
                    );
                }
            }
        });
        Ok(w)
    }
}

fn options(cfg: &Config) -> Options<'_> {
    Options {
        source: cfg.addr.ip().is_loopback().then_some(&cfg.editor),
        redact: false,
        today: &cfg.today,
    }
}

fn diags(d: Vec<rosetta_ir::Diagnostic>) -> Error {
    Error(
        d.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn relative(root: &Path, p: &Path) -> Option<String> {
    let abs = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let r = abs.strip_prefix(root).ok()?;
    Some(r.to_string_lossy().replace('\\', "/"))
}

/// Paths whose changes never matter to the map.
fn ignored(rel: &str) -> bool {
    rel.is_empty()
        || ["/.git/", "/target/", "/node_modules/", "/.beads/"]
            .iter()
            .any(|d| format!("/{rel}").contains(d) || format!("/{rel}/").starts_with(d))
}

// ── handlers ────────────────────────────────────────────────────────────────

const INDEX: &str = "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>Rosetta atlas</title>\n<link rel=\"stylesheet\" href=\"app.css\">\n</head>\n<body>\n<div id=\"app\"></div>\n<script type=\"module\" src=\"app.js\"></script>\n</body>\n</html>\n";

async fn index(State(s): State<Arc<Server>>) -> impl IntoResponse {
    let page = match &s.cfg.study {
        // The study plan rides in the page; the viewer shows its panel.
        Some(plan) => INDEX.replace(
            "<script type=\"module\"",
            &format!(
                "<script type=\"application/json\" id=\"rosetta-study\">{}</script>\n<script type=\"module\"",
                plan.replace("</", "<\\/")
            ),
        ),
        None => INDEX.to_string(),
    };
    ([(header::CONTENT_TYPE, "text/html; charset=utf-8")], page)
}

/// Save one study answer (E12.1).
async fn study_answer(State(s): State<Arc<Server>>, body: axum::body::Bytes) -> Response {
    let Some(dir) = &s.cfg.results else {
        return (StatusCode::NOT_FOUND, "no study running").into_response();
    };
    let a: crate::study::Answer = match serde_json::from_slice(&body) {
        Ok(a) => a,
        Err(e) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let file = dir.join(format!("{}-p{}.jsonl", a.fixture, a.participant));
    let line = serde_json::to_string(&a).unwrap_or_default() + "\n";
    let r = std::fs::create_dir_all(dir).and_then(|_| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&file)?
            .write_all(line.as_bytes())
    });
    match r {
        Ok(()) => axum::Json(json!({"ok": true})).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn asset(UrlPath(file): UrlPath<String>) -> Response {
    let Some((_, bytes)) = ASSETS.iter().find(|(n, _)| *n == file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let ct = match file.rsplit('.').next() {
        Some("js") => "text/javascript; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        _ => "application/octet-stream",
    };
    ([(header::CONTENT_TYPE, ct)], *bytes).into_response()
}

async fn bundle(State(s): State<Arc<Server>>) -> Response {
    let (rev, body) = s.snapshot();
    let mut r = ([(header::CONTENT_TYPE, "application/json")], body).into_response();
    r.headers_mut()
        .insert("x-rosetta-rev", HeaderValue::from(rev));
    r
}

async fn queue(State(s): State<Arc<Server>>) -> Response {
    let live = s.live.lock().expect("state");
    let q = edits::queue(&s.cfg.root, &live.graph, &live.records);
    axum::Json(q).into_response()
}

async fn edit(
    State(s): State<Arc<Server>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let expected = match headers.get("x-rosetta-rev") {
        None => None,
        Some(h) => match h.to_str().ok().and_then(|s| s.parse::<u64>().ok()) {
            Some(n) => Some(n),
            None => {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(json!({"error": "invalid revision"})),
                )
                    .into_response();
            }
        },
    };
    let e: Edit = match serde_json::from_slice(&body) {
        Ok(e) => e,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({"error": err.to_string()})),
            )
                .into_response();
        }
    };
    let s2 = s.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _guard = s2
            .editing
            .lock()
            .map_err(|_| "state poisoned".to_string())?;
        let written = {
            let live = s2.live.lock().map_err(|_| "state poisoned".to_string())?;
            if expected.is_some_and(|rev| rev != live.rev) {
                return Ok(None);
            }
            edits::apply(
                &s2.cfg.root,
                &live.graph,
                &live.records,
                &e,
                &s2.cfg.by,
                &s2.cfg.today,
            )
            .map_err(|e| e.to_string())?
        };
        // Do not wait for the watcher: the editor should see its change now.
        let rev = s2
            .rebuild(Some(&written.files))
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(Some((written, rev)))
    })
    .await;
    match result {
        Ok(Ok(None)) => (
            StatusCode::CONFLICT,
            axum::Json(
                json!({"error": "Atlas changed. Review the latest revision before retrying."}),
            ),
        )
            .into_response(),
        Ok(Ok(Some((w, rev)))) => {
            axum::Json(json!({"ok": true, "files": w.files, "rev": rev})).into_response()
        }
        Ok(Err(msg)) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            axum::Json(json!({"error": msg})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

async fn ws(State(s): State<Arc<Server>>, up: WebSocketUpgrade) -> Response {
    up.on_upgrade(move |socket| session(socket, s))
}

async fn session(mut socket: WebSocket, s: Arc<Server>) {
    let mut rx = s.tx.subscribe();
    let hello = json!({"type": "hello", "rev": s.rev()}).to_string();
    if socket.send(Message::Text(hello.into())).await.is_err() {
        return;
    }
    loop {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(text) => {
                    if socket.send(Message::Text(text.into())).await.is_err() {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    // Too far behind for patches: send everything.
                    let (rev, body) = s.snapshot();
                    let m = format!("{{\"type\":\"bundle\",\"rev\":{rev},\"bundle\":{body}}}");
                    if socket.send(Message::Text(m.into())).await.is_err() {
                        return;
                    }
                }
                Err(_) => return,
            },
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(t))) => {
                    let v: Value = serde_json::from_str(&t).unwrap_or_default();
                    if v["type"] == "resync" {
                        let (rev, body) = s.snapshot();
                        let m = format!("{{\"type\":\"bundle\",\"rev\":{rev},\"bundle\":{body}}}");
                        if socket.send(Message::Text(m.into())).await.is_err() {
                            return;
                        }
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                _ => {}
            },
        }
    }
}

/// Answer only local host names; write only from the same origin.
async fn guard(State(s): State<Arc<Server>>, req: Request<Body>, next: Next) -> Response {
    let headers: &HeaderMap = req.headers();
    let host = headers
        .get(header::HOST)
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let name = host
        .rsplit_once(':')
        .filter(|(_, p)| p.chars().all(|c| c.is_ascii_digit()))
        .map_or(host.as_str(), |(h, _)| h);
    let local = matches!(name, "localhost" | "127.0.0.1" | "[::1]");
    if !local && s.cfg.addr.ip().is_loopback() {
        return (StatusCode::FORBIDDEN, "rosetta serves localhost only").into_response();
    }
    if req.method() != Method::GET {
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        let same = origin
            .split_once("://")
            .is_some_and(|(_, rest)| rest == host);
        if !same {
            return (
                StatusCode::FORBIDDEN,
                "edits must come from the viewer itself",
            )
                .into_response();
        }
    }
    next.run(req).await
}

/// Serve until interrupted; `ready` gets the bound address.
pub async fn run(server: Arc<Server>, ready: impl FnOnce(SocketAddr)) -> Result<(), Error> {
    let listener = tokio::net::TcpListener::bind(server.cfg.addr)
        .await
        .map_err(|e| Error(format!("{}: {e}", server.cfg.addr)))?;
    let _watcher = server.watch()?;
    ready(listener.local_addr().map_err(|e| Error(e.to_string()))?);
    axum::serve(listener, server.router())
        .await
        .map_err(|e| Error(e.to_string()))
}
