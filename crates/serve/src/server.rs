//! `rosetta atlas serve` (E8.1–E8.5): the viewer, embedded in the binary,
//! served on localhost, kept live as files change.
//!
//! | Route | Does |
//! |---|---|
//! | `GET /` and `GET /<file>` | the viewer |
//! | `GET /api/bundle` | 202 with progress while starting, then the bundle (`x-rosetta-rev` names its revision) |
//! | `GET /api/ws` | WebSocket: `{"type":"patch",…}` on every change; send `{"type":"resync"}` for the whole bundle |
//! | `GET /api/assistant` | Local, same-origin WebSocket for explicitly connected agents |
//! | `POST /api/edit` | write-back: an [`Edit`](crate::edits::Edit) as JSON |
//! | `GET /api/queue` | the review queue |
//!
//! Security: the server binds to 127.0.0.1 unless told otherwise; it
//! answers only requests addressed to a local host name (no DNS
//! rebinding), and writes only for same-origin requests.

use crate::assemble::{self, Options};
use crate::edits::{self, Edit};
use crate::patch::{self, Patch};
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as UrlPath, Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Extension, Router};
use rosetta_extract::Record;
use rosetta_extract::incremental::Incremental;
use rosetta_ir::Graph;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::broadcast;

mod assistant;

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

/// Serve the viewer immediately, exposing data and edits together only
/// after the first complete snapshot and its watcher are both ready.
struct Site {
    addr: SocketAddr,
    study: Option<String>,
    started: Instant,
    message: Mutex<String>,
    server: OnceLock<Arc<Server>>,
}

impl Site {
    fn new(cfg: &Config) -> Arc<Self> {
        Arc::new(Self {
            addr: cfg.addr,
            study: cfg.study.clone(),
            started: Instant::now(),
            message: Mutex::new("Finding repository files".into()),
            server: OnceLock::new(),
        })
    }

    fn progress(&self, message: String, announce: bool) {
        if announce {
            eprintln!("[{:>4.1}s] {message}", self.started.elapsed().as_secs_f32());
        }
        *self.message.lock().expect("startup progress") = message;
    }

    fn router(self: &Arc<Self>) -> Router {
        Router::new()
            .route("/", get(index))
            .route("/api/bundle", get(bundle))
            .route("/api/ws", get(ws))
            .route("/api/assistant", get(assistant::upgrade))
            .route("/api/edit", axum::routing::post(edit))
            .route("/api/queue", get(queue))
            .route("/api/study", axum::routing::post(study_answer))
            .route("/{file}", get(asset))
            .layer(middleware::from_fn_with_state(self.clone(), guard))
            .with_state(self.clone())
    }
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
        Self::build(cfg, None)
    }

    fn build(cfg: Config, site: Option<&Site>) -> Result<Arc<Server>, Error> {
        let mut inc = Incremental::new(&cfg.root, None, &[]);
        let t = Instant::now();
        let pass = inc
            .pass_with_progress(None, |files, total, left| {
                let Some(site) = site else { return };
                let done = total - left.len();
                if left.is_empty() {
                    site.progress("Linking parts and connections".into(), true);
                } else {
                    let mut text =
                        format!("Analyzing {files} files · {done} of {total} checks complete");
                    if left.len() <= 3 {
                        text.push_str(&format!(" · Still running: {}", left.join(", ")));
                    }
                    site.progress(text, done == 0 || left.len() == 1);
                }
            })
            .map_err(|e| Error(e.to_string()))?;
        if let Some(site) = site {
            site.progress(
                format!(
                    "Mapping {} parts and {} connections · Checking sources",
                    pass.extraction.graph.nodes.len(),
                    pass.extraction.graph.edges.len()
                ),
                true,
            );
        }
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
        let site = Site::new(&self.cfg);
        site.server.get_or_init(|| self.clone());
        site.router()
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

const INDEX: &str = include_str!("../../../viewer/index.html");

async fn index(State(s): State<Arc<Site>>) -> impl IntoResponse {
    let page = match &s.study {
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
    (
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        page,
    )
}

/// Save one study answer (E12.1).
async fn study_answer(Extension(s): Extension<Arc<Server>>, body: axum::body::Bytes) -> Response {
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
    (
        [
            (header::CONTENT_TYPE, ct),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        *bytes,
    )
        .into_response()
}

async fn bundle(Extension(s): Extension<Arc<Server>>) -> Response {
    let (rev, body) = s.snapshot();
    let mut r = ([(header::CONTENT_TYPE, "application/json")], body).into_response();
    r.headers_mut()
        .insert("x-rosetta-rev", HeaderValue::from(rev));
    r
}

async fn queue(Extension(s): Extension<Arc<Server>>) -> Response {
    let live = s.live.lock().expect("state");
    let q = edits::queue(&s.cfg.root, &live.graph, &live.records);
    axum::Json(q).into_response()
}

async fn edit(
    Extension(s): Extension<Arc<Server>>,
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

async fn ws(Extension(s): Extension<Arc<Server>>, up: WebSocketUpgrade) -> Response {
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
async fn guard(State(s): State<Arc<Site>>, mut req: Request<Body>, next: Next) -> Response {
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
    if !local && s.addr.ip().is_loopback() {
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
    if let Some(server) = s.server.get() {
        req.extensions_mut().insert(server.clone());
    } else if req.uri().path().starts_with("/api/") {
        let status = if req.method() == Method::GET && req.uri().path() == "/api/bundle" {
            StatusCode::ACCEPTED
        } else {
            StatusCode::SERVICE_UNAVAILABLE
        };
        return (
            status,
            [
                (header::CACHE_CONTROL, "no-store"),
                (header::RETRY_AFTER, "1"),
            ],
            axum::Json(json!({
                "message": *s.message.lock().expect("startup progress"),
                "elapsed_ms": s.started.elapsed().as_millis(),
            })),
        )
            .into_response();
    }
    next.run(req).await
}

/// Bind before scanning so an occupied port fails immediately and the
/// browser can follow startup even on a single-core machine.
pub async fn launch(cfg: Config, listening: impl FnOnce(SocketAddr)) -> Result<(), Error> {
    let listener = tokio::net::TcpListener::bind(cfg.addr)
        .await
        .map_err(|e| Error(format!("{}: {e}", cfg.addr)))?;
    let site = Site::new(&cfg);
    listening(listener.local_addr().map_err(|e| Error(e.to_string()))?);
    site.progress("Finding repository files".into(), true);
    let worker = site.clone();
    let mut build = tokio::task::spawn_blocking(move || {
        let server = Server::build(cfg, Some(&worker))?;
        worker.progress("Starting live updates".into(), true);
        let watcher = server.watch()?;
        worker.server.get_or_init(|| server);
        Ok::<_, Error>(watcher)
    });
    let serve = axum::serve(listener, site.router()).into_future();
    tokio::pin!(serve);
    let mut tick = tokio::time::interval(Duration::from_secs(5));
    tick.tick().await;
    let _watcher = loop {
        tokio::select! {
            result = &mut serve => return result.map_err(|e| Error(e.to_string())),
            result = &mut build => break result.map_err(|e| Error(e.to_string()))??,
            _ = tick.tick() => {
                let message = site.message.lock().expect("startup progress");
                eprintln!("[{:>4.1}s] {message}", site.started.elapsed().as_secs_f32());
            }
        }
    };
    site.progress("Map ready · Watching for changes".into(), true);
    // Let the runtime drop active WebSocket tasks (and the providers they
    // own) on Ctrl-C, including processes in separate Unix process groups.
    tokio::select! {
        result = &mut serve => result.map_err(|e| Error(e.to_string())),
        Ok(()) = tokio::signal::ctrl_c() => Ok(()),
    }
}

/// Serve an already built snapshot until interrupted; `ready` gets the bound address.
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

#[cfg(test)]
mod tests {
    use super::*;
    use http_body_util::BodyExt;
    use tower::ServiceExt;

    #[tokio::test]
    async fn startup_serves_progress_but_no_partial_graph_or_writes() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = Config {
            root: tmp.path().to_owned(),
            addr: "127.0.0.1:4317".parse().unwrap(),
            by: "tester".into(),
            today: "2026-12-18".into(),
            editor: String::new(),
            study: None,
            results: None,
        };
        let site = Site::new(&cfg);
        let router = site.router();
        let get = |path: &str| {
            router.clone().oneshot(
                Request::get(path)
                    .header("host", "localhost:4317")
                    .body(Body::empty())
                    .unwrap(),
            )
        };
        let html = get("/")
            .await
            .unwrap()
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes();
        assert!(String::from_utf8_lossy(&html).contains("Building your map"));
        assert_eq!(get("/app.js").await.unwrap().status(), StatusCode::OK);
        site.progress("Analyzing files".into(), false);
        let response = get("/api/bundle").await.unwrap();
        assert_eq!(response.status(), StatusCode::ACCEPTED);
        assert_eq!(response.headers()["cache-control"], "no-store");
        assert!(!response.headers().contains_key("x-rosetta-rev"));
        let body = response.into_body().collect().await.unwrap().to_bytes();
        let progress: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(progress["message"], "Analyzing files");
        assert!(progress["elapsed_ms"].is_number());
        assert_eq!(progress.as_object().unwrap().len(), 2);
        let req = Request::post("/api/edit")
            .header("host", "localhost:4317")
            .header("origin", "http://localhost:4317")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router.clone().oneshot(req).await.unwrap().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        assert_eq!(
            get("/api/ws").await.unwrap().status(),
            StatusCode::SERVICE_UNAVAILABLE
        );
        let denied = Request::get("/api/bundle")
            .header("host", "example.org")
            .body(Body::empty())
            .unwrap();
        assert_eq!(
            router.clone().oneshot(denied).await.unwrap().status(),
            StatusCode::FORBIDDEN
        );
        site.server.get_or_init(|| Server::new(cfg).unwrap());
        let ready = get("/api/bundle").await.unwrap();
        assert_eq!(ready.status(), StatusCode::OK);
        assert_eq!(ready.headers()["x-rosetta-rev"], "1");
    }
}
