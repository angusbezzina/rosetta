//! Private stdio transport. Only the server's own environment can nominate
//! executables. Never use a shell, workspace configuration or a browser path.
use super::{Out, Result, evidence::GUIDE, send};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const CLOSED: &str =
    "The local agent disconnected. Check its installation and sign-in, then try again.";
const INVALID: &str = "Incompatible agent response. Check the installed version and protocol.";
const PERMISSIONS: &str = "The agent did not confirm a restricted session. Update the agent or configure a read-only mode.";
const FAILED: &str =
    "The provider could not answer. Check sign-in, model configuration and connectivity.";
const MAX_FRAME: usize = 1024 * 1024;
const MAX_REPLY: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind {
    Codex,
    OpenCode,
    Acp,
}

#[derive(Clone)]
pub(super) struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub kind: Kind,
    pub path: PathBuf,
}

impl Provider {
    pub(super) fn configured() -> Vec<Self> {
        [
            ("codex", "Codex", Kind::Codex, "ROSETTA_CODEX"),
            ("opencode", "OpenCode", Kind::OpenCode, "ROSETTA_OPENCODE"),
            ("acp", "ACP", Kind::Acp, "ROSETTA_ACP"),
        ]
        .into_iter()
        .filter_map(|(id, name, kind, key)| {
            let path = PathBuf::from(std::env::var_os(key)?);
            Some(Self {
                id,
                name,
                kind,
                path,
            })
        })
        .collect()
    }
}

// Use provider-managed sign-in. Avoid forwarding unrelated process secrets,
// loader overrides or a repository-supplied PATH entry to the agent.
fn runtime(cmd: &mut Command, root: &Path) -> Result<()> {
    let invalid = "Agent configuration must live outside the scanned repository.";
    cmd.env_clear();
    for key in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "CODEX_HOME",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "XDG_CACHE_HOME",
        "XDG_STATE_HOME",
        "XDG_RUNTIME_DIR",
        "TMPDIR",
        "TMP",
        "TEMP",
    ] {
        if let Some(value) = std::env::var_os(key) {
            let path = Path::new(&value);
            if !path.is_absolute()
                || path.starts_with(root)
                || path.canonicalize().is_ok_and(|p| p.starts_with(root))
            {
                return Err(invalid);
            }
            cmd.env(key, value);
        }
    }
    for key in [
        "USER",
        "USERNAME",
        "SYSTEMROOT",
        "LANG",
        "LC_ALL",
        "SHELL",
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        if let Some(value) = std::env::var_os(key) {
            cmd.env(key, value);
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        let dirs = std::env::split_paths(&path).filter(|p| {
            p.is_absolute()
                && !p.starts_with(root)
                && p.canonicalize().is_ok_and(|p| !p.starts_with(root))
        });
        cmd.env("PATH", std::env::join_paths(dirs).map_err(|_| invalid)?);
    }
    Ok(())
}

// The process and scratch directory live only as long as this connection.
pub(super) struct Agent {
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    _child: Child,
    _work: tempfile::TempDir,
    kind: Kind,
    session: String,
    next: u64,
    turn: Option<String>,
}

#[cfg(unix)]
impl Drop for Agent {
    fn drop(&mut self) {
        use rustix::process::{Pid, Signal, kill_process_group};
        // CLI wrappers can spawn a native agent or a private local server.
        // We never wait on this child before dropping it, so its PID cannot
        // have been reused. Only signal its dedicated process group.
        if let Some(pid) = self._child.id().and_then(|id| Pid::from_raw(id as i32)) {
            let _ = kill_process_group(pid, Signal::KILL);
        }
    }
}

impl Agent {
    pub(super) async fn open(provider: &Provider, root: &Path) -> Result<Self> {
        let invalid = "Set the agent to an absolute executable path outside this repository and restart atlas serve.";
        let root = root.canonicalize().map_err(|_| invalid)?;
        let exe = provider.path.canonicalize().map_err(|_| invalid)?;
        let work =
            tempfile::tempdir().map_err(|_| "Cannot create the temporary agent directory.")?;
        let cwd = work.path().canonicalize().map_err(|_| invalid)?;
        if !provider.path.is_absolute()
            || !exe.is_file()
            || provider.path.starts_with(&root)
            || exe.starts_with(&root)
            || cwd.starts_with(&root)
        {
            return Err(invalid);
        }
        let mut cmd = Command::new(exe);
        runtime(&mut cmd, &root)?;
        match provider.kind {
            Kind::Codex => {
                cmd.arg("app-server");
            }
            Kind::OpenCode => {
                // OpenCode v2 appends agent rules after global permissions.
                // Require the selected session mode to acknowledge this profile.
                let profile = json!({
                    "default_agent":"rosetta",
                    "agents":{"rosetta":{"mode":"primary","system":GUIDE,
                      "permissions":[{"action":"*","resource":"*","effect":"deny"}]}}
                });
                std::fs::write(cwd.join("opencode.json"), profile.to_string())
                    .map_err(|_| PERMISSIONS)?;
                cmd.arg("acp");
            }
            Kind::Acp => {}
        }
        #[cfg(unix)]
        cmd.process_group(0);
        let mut child = cmd
            .current_dir(&cwd)
            .env("PWD", &cwd)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
            .map_err(|_| invalid)?;
        let mut agent = Self {
            input: child.stdin.take().ok_or(CLOSED)?,
            output: BufReader::new(child.stdout.take().ok_or(CLOSED)?),
            _child: child,
            _work: work,
            kind: provider.kind,
            session: String::new(),
            next: 0,
            turn: None,
        };
        agent.start(&cwd).await?;
        Ok(agent)
    }

    async fn start(&mut self, cwd: &Path) -> Result<()> {
        let info = json!({"name":"rosetta","version":env!("CARGO_PKG_VERSION")});
        let session = if self.kind == Kind::Codex {
            self.call(
                "initialize",
                json!({"clientInfo":info,"capabilities":{"experimentalApi":true}}),
            )
            .await?;
            self.notify("initialized", json!({})).await?;
            let thread = self.call("thread/start",json!({
                "cwd":cwd,"ephemeral":true,"sandbox":"read-only","approvalPolicy":"never",
                "isolatedDynamicTools":true,"dynamicTools":[],"environments":[],
                "baseInstructions":GUIDE, "developerInstructions":"Do not run tools or access files."
            })).await?;
            if thread["isolatedDynamicTools"] != true
                || thread["thread"]["ephemeral"] != true
                || thread["approvalPolicy"] != "never"
                || thread["sandbox"]["type"] != "readOnly"
                || thread["sandbox"]["networkAccess"] != false
            {
                return Err(PERMISSIONS);
            }
            thread["thread"]["id"].clone()
        } else {
            let hello = self
                .call(
                    "initialize",
                    json!({"protocolVersion":1,"clientInfo":info,"clientCapabilities":{}}),
                )
                .await?;
            if hello["protocolVersion"] != 1 {
                return Err(INVALID);
            }
            let session = self
                .call("session/new", json!({"cwd":cwd,"mcpServers":[]}))
                .await?;
            check_mode(self.kind, &session)?;
            session["sessionId"].clone()
        };
        self.session = session
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or(INVALID)?
            .to_owned();
        Ok(())
    }

    async fn write(&mut self, mut message: Value) -> Result<()> {
        if self.kind != Kind::Codex {
            message["jsonrpc"] = json!("2.0");
        }
        let mut line = message.to_string();
        line.push('\n');
        self.input
            .write_all(line.as_bytes())
            .await
            .map_err(|_| CLOSED)
    }

    async fn request(&mut self, method: &str, params: Value) -> Result<()> {
        self.next += 1;
        self.write(json!({"id":self.next,"method":method,"params":params}))
            .await
    }

    async fn notify(&mut self, method: &str, params: Value) -> Result<()> {
        self.write(json!({"method":method,"params":params})).await
    }

    /// Never show provider logs, RPC failure details or credential prompts
    /// in the browser. No filesystem, terminal, approval or MCP capabilities.
    async fn read(&mut self) -> Result<Value> {
        let mut line = Vec::new();
        (&mut self.output)
            .take(MAX_FRAME as u64)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| CLOSED)?;
        if line.is_empty() {
            return Err(CLOSED);
        }
        if line.len() >= MAX_FRAME {
            return Err(INVALID);
        }
        let msg: Value = serde_json::from_slice(&line).map_err(|_| INVALID)?;
        if !msg.is_object() {
            return Err(INVALID);
        }
        if !msg["id"].is_null() && !msg["method"].is_null() {
            let id = &msg["id"];
            if msg["method"] == "session/request_permission" {
                self.write(json!({"id":id,"result":{"outcome":{"outcome":"cancelled"}}}))
                    .await?;
            } else {
                self.write(json!({"id":id,"error":{"code":-32601,"message":"No tools available"}}))
                    .await?;
            }
            return Err(PERMISSIONS);
        }
        if !msg["id"].is_null() && (msg["id"] != self.next || msg["result"].is_null()) {
            return Err(if !msg["error"].is_null() {
                FAILED
            } else {
                INVALID
            });
        }
        Ok(msg)
    }

    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        self.request(method, params).await?;
        loop {
            let mut msg = self.read().await?;
            if msg["id"] == self.next {
                return Ok(msg["result"].take());
            }
        }
    }

    pub(super) async fn ask(&mut self, prompt: &str, id: u64, out: &mut Out) -> Result<String> {
        let mut reply = String::new();
        if self.kind == Kind::Codex {
            let started = self
                .call(
                    "turn/start",
                    json!({
                        "threadId":self.session,"input":[{"type":"text","text":prompt}]
                    }),
                )
                .await?;
            self.turn = Some(started["turn"]["id"].as_str().ok_or(INVALID)?.to_owned());
        } else {
            self.request(
                "session/prompt",
                json!({"sessionId":self.session,"prompt":[{"type":"text","text":prompt}]}),
            )
            .await?;
        }
        loop {
            let msg = self.read().await?;
            let p = &msg["params"];
            let delta = if self.kind == Kind::Codex {
                if p["threadId"] != self.session {
                    continue;
                }
                let turn = self.turn.as_deref().ok_or(INVALID)?;
                match msg["method"].as_str() {
                    Some("turn/completed") if p["turn"]["id"] == turn => {
                        if p["turn"]["status"] != "completed" {
                            return Err(FAILED);
                        }
                        self.turn = None;
                        break;
                    }
                    Some("item/agentMessage/delta") if p["turnId"] == turn => &p["delta"],
                    _ => continue,
                }
            } else {
                if msg["id"] == self.next {
                    if msg["result"]["stopReason"] != "end_turn" {
                        return Err(FAILED);
                    }
                    break;
                }
                if msg["method"] != "session/update" || p["sessionId"] != self.session {
                    continue;
                }
                let update = &p["update"];
                match update["sessionUpdate"].as_str() {
                    Some("agent_message_chunk") if update["content"]["type"] == "text" => {
                        &update["content"]["text"]
                    }
                    Some("current_mode_update")
                        if !allowed_mode(self.kind, update["currentModeId"].as_str()) =>
                    {
                        return Err(PERMISSIONS);
                    }
                    Some("tool_call") => return Err(PERMISSIONS),
                    Some("config_option_update") => {
                        check_mode(self.kind, update)?;
                        continue;
                    }
                    _ => continue,
                }
            };
            let text = delta.as_str().ok_or(INVALID)?;
            if reply.len() + text.len() > MAX_REPLY {
                return Err("Reply too long. Ask a narrower question.");
            }
            reply.push_str(text);
            send(out, json!({"type":"delta","id":id,"text":text})).await?;
        }
        if reply.trim().is_empty() {
            return Err(FAILED);
        }
        Ok(reply)
    }

    pub(super) async fn interrupt(&mut self) -> Result<()> {
        if self.kind == Kind::Codex {
            if let Some(turn) = self.turn.take() {
                self.request(
                    "turn/interrupt",
                    json!({"threadId":self.session,"turnId":turn}),
                )
                .await?;
            }
        } else {
            self.notify("session/cancel", json!({"sessionId":self.session}))
                .await?;
        }
        Ok(())
    }
}

fn allowed_mode(kind: Kind, mode: Option<&str>) -> bool {
    mode == Some("rosetta") || kind == Kind::Acp && matches!(mode, Some("read-only" | "readonly"))
}

fn check_mode(kind: Kind, session: &Value) -> Result<()> {
    let mode = session["configOptions"]
        .as_array()
        .and_then(|v| {
            v.iter()
                .find(|c| c["category"] == "mode" || c["id"] == "mode")
        })
        .and_then(|v| v["currentValue"].as_str())
        .or_else(|| session["modes"]["currentModeId"].as_str());
    if !allowed_mode(kind, mode) {
        return Err(PERMISSIONS);
    }
    Ok(())
}

#[test]
fn unsupported_modes_are_not_accepted() {
    for mode in ["plan", "build", "accept-edits", "full-access"] {
        assert!(check_mode(Kind::Acp, &json!({"modes":{"currentModeId":mode}})).is_err());
    }
    assert!(check_mode(Kind::OpenCode, &json!({})).is_err());
}

#[cfg(unix)]
#[tokio::test]
async fn dropping_a_session_terminates_its_process_group() {
    use rustix::process::{Pid, test_kill_process_group};
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/agent.py");
    let p = Provider {
        id: "acp",
        name: "Fixture",
        kind: Kind::Acp,
        path: fixture,
    };
    let root = tempfile::tempdir().unwrap();
    let agent = Agent::open(&p, root.path()).await.unwrap();
    let pid = Pid::from_raw(agent._child.id().unwrap() as i32).unwrap();
    let cwd = agent._work.path().to_owned();
    assert!(test_kill_process_group(pid).is_ok());
    drop(agent);
    assert!(!cwd.exists());
    for _ in 0..50 {
        if test_kill_process_group(pid) == Err(rustix::io::Errno::SRCH) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    panic!("provider survived disconnect");
}
