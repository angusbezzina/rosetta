//! One same-origin socket = one user-selected provider at one Atlas revision.
//! hello → connect → ready → ask → delta* → done. Only one active turn.
//! Changing shared context starts a fresh agent process. Closing the socket
//! drops the process even if the provider is still waiting for a response.
mod evidence;
mod rpc;

use super::Server;
use axum::Extension;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use evidence::{Context, Evidence};
use futures_util::{
    SinkExt, StreamExt,
    stream::{SplitSink, SplitStream},
};
use rpc::{Agent, Provider};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::time::{Duration, timeout};

type Result<T> = std::result::Result<T, &'static str>;
type Out = SplitSink<WebSocket, Message>;
type Incoming = SplitStream<WebSocket>;
const CHANGED: &str = "The map changed. Review the new context and reconnect.";
const BUSY: &str = "One request at a time. Reconnect to start over.";
const INVALID: &str = "Invalid assistant request.";
const TIMED_OUT: &str = "The agent timed out. Check its configuration and try again.";
const DISCONNECTED: &str = "Viewer disconnected.";
const START_TIMEOUT: Duration = Duration::from_secs(30);
const TURN_TIMEOUT: Duration = Duration::from_secs(120);
static LIMIT: Semaphore = Semaphore::const_new(4);

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
enum Request {
    Connect {
        provider: String,
    },
    Ask {
        id: u64,
        rev: u64,
        question: String,
        context: Context,
    },
    Cancel {
        id: u64,
    },
}

fn local(headers: &HeaderMap) -> bool {
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok());
    let origin = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok());
    host.is_some_and(|h| origin.is_some_and(|o| o.strip_prefix("http://") == Some(h)))
}

pub(super) async fn upgrade(
    Extension(server): Extension<Arc<Server>>,
    headers: HeaderMap,
    up: WebSocketUpgrade,
) -> Response {
    // guard already checks the Host allowlist. A GET upgrade additionally
    // needs an exact Origin and a server bound only to loopback.
    if !server.cfg.addr.ip().is_loopback() || !local(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let providers = Provider::configured();
    up.max_message_size(32768)
        .max_frame_size(32768)
        .on_upgrade(move |socket| session(socket, server, providers))
}

async fn send(out: &mut Out, event: Value) -> Result<()> {
    timeout(
        Duration::from_secs(5),
        out.send(Message::Text(event.to_string().into())),
    )
    .await
    .map_err(|_| DISCONNECTED)?
    .map_err(|_| DISCONNECTED)
}

async fn receive(input: &mut Incoming) -> Result<Request> {
    loop {
        match input.next().await {
            Some(Ok(Message::Text(t))) => return serde_json::from_str(&t).map_err(|_| INVALID),
            Some(Ok(Message::Pong(_) | Message::Ping(_))) => {}
            _ => return Err(DISCONNECTED),
        }
    }
}

async fn session(socket: WebSocket, server: Arc<Server>, providers: Vec<Provider>) {
    let (mut out, mut input) = socket.split();
    let mut changes = server.tx.subscribe();
    let revision = server.rev();
    let result = tokio::select! {
        biased;
        _ = changes.recv() => Err(CHANGED),
        r = converse(&server,revision,&providers,&mut out,&mut input) => r,
    };
    if let Err(message) = result
        && message != DISCONNECTED
    {
        let _ = send(&mut out, json!({"type":"error","message":message})).await;
    }
    let _ = out.close().await;
}

async fn converse(
    server: &Arc<Server>,
    rev: u64,
    providers: &[Provider],
    out: &mut Out,
    input: &mut Incoming,
) -> Result<()> {
    let menu: Vec<_> = providers
        .iter()
        .map(|p| json!({"id":p.id,"name":p.name}))
        .collect();
    send(out, json!({"type":"hello","rev":rev,"providers":menu})).await?;
    let Request::Connect { provider } = receive(input).await? else {
        return Err(INVALID);
    };
    let provider = providers
        .iter()
        .find(|p| p.id == provider)
        .ok_or("Agent unavailable. Configure it locally and restart atlas serve.")?;
    let _permit = LIMIT
        .try_acquire()
        .map_err(|_| "Too many active agents. Close another chat and retry.")?;
    let mut agent = Some(tokio::select! {
        r = timeout(START_TIMEOUT,Agent::open(provider,&server.cfg.root)) => r.map_err(|_|TIMED_OUT)??,
        _ = receive(input) => return Err(BUSY),
    });
    send(out, json!({"type":"ready","provider":provider.id})).await?;
    let mut last = None;
    let mut scope = None;
    loop {
        let message = timeout(Duration::from_secs(900), receive(input))
            .await
            .map_err(|_| "Session expired. Reconnect to continue.")??;
        let (id, question, context) = match message {
            Request::Ask {
                id,
                rev: current,
                question,
                context,
            } => {
                if current != rev {
                    return Err(CHANGED);
                }
                if last.is_some_and(|prev| id <= prev) {
                    return Err(INVALID);
                }
                (id, question, context)
            }
            // A cancellation can race a completed answer.
            Request::Cancel { id } if last == Some(id) => continue,
            _ => return Err(INVALID),
        };
        last = Some(id);
        if question.trim().is_empty() || question.chars().count() > 4000 {
            send(
                out,
                json!({"type":"error","id":id,"message":"Ask a question up to 4000 characters."}),
            )
            .await?;
            continue;
        }
        if scope.as_ref().is_some_and(|previous| previous != &context) {
            agent = None;
        }
        scope = Some(context);
        let work = async {
            let evidence =
                collect(server.clone(), rev, scope.as_ref().ok_or(INVALID)?.clone()).await?;
            let prompt = evidence.prompt(&question)?;
            if agent.is_none() {
                agent = Some(Agent::open(provider, &server.cfg.root).await?);
            }
            if server.rev() != rev {
                return Err(CHANGED);
            }
            let reply = agent.as_mut().ok_or(INVALID)?.ask(&prompt, id, out).await?;
            Ok::<_, &'static str>(evidence.references(&reply))
        };
        let result = tokio::select! {
            incoming=receive(input)=>match incoming? {
                Request::Cancel{id:cancel} if cancel==id=>None,
                _=>return Err(BUSY),
            },
            result=timeout(TURN_TIMEOUT,work)=>Some(result.unwrap_or(Err(TIMED_OUT))),
        };
        let event = match result {
            Some(Ok(refs)) => json!({"type":"done","id":id,"refs":refs}),
            Some(Err(message)) => {
                agent = None;
                json!({"type":"error","id":id,"message":message})
            }
            None => {
                if let Some(mut cancelled) = agent.take() {
                    let _ = timeout(Duration::from_millis(250), cancelled.interrupt()).await;
                }
                json!({"type":"cancelled","id":id})
            }
        };
        send(out, event).await?;
    }
}

async fn collect(server: Arc<Server>, rev: u64, scope: Context) -> Result<Evidence> {
    tokio::task::spawn_blocking(move || {
        let bundle = {
            let live = server.live.lock().map_err(|_| CHANGED)?;
            if live.rev != rev {
                return Err(CHANGED);
            }
            crate::Bundle::deserialize(&live.bundle)
                .map_err(|_| "Unable to read the current map.")?
        };
        Evidence::from_bundle(bundle, &scope)
    })
    .await
    .map_err(|_| CHANGED)?
}

#[cfg(test)]
mod tests;
