//! `rosetta mcp`: the map for agents, over the Model Context Protocol
//! (E11.4). JSON-RPC 2.0 on stdin and stdout, one message per line.
//!
//! Read tools answer the same questions as `rosetta atlas query`. Write
//! tools only ever create proposals: a why or a glossary term written with
//! `status = "proposed"` and `author = "agent"`, which a person accepts
//! through a reviewed pull request (D7). Nothing here can accept.

use crate::Bundle;
use crate::assemble::{Options, assemble};
use crate::query::{Ask, Atlas};
use rosetta_overlay::edit::OverlayEdit;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};

/// The protocol version this server speaks when the client does not say.
pub const PROTOCOL: &str = "2025-06-18";

pub struct Mcp {
    root: PathBuf,
    today: String,
    bundle: Bundle,
}

fn part_arg() -> Value {
    json!({"type": "object", "properties": {"part": {"type": "string", "description": "A part's ID (svc:api), alias or name"}}, "required": ["part"]})
}

fn tools() -> Value {
    json!([
        {"name": "atlas_search", "description": "Find parts by name, ID or alias.", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]}},
        {"name": "atlas_part", "description": "What a part is: kind, domain, owners, hosting, reasons, connections, vocabulary, evidence.", "inputSchema": part_arg()},
        {"name": "atlas_hosting", "description": "Where a part is hosted and why: environments, hosting reasons, infrastructure evidence.", "inputSchema": part_arg()},
        {"name": "atlas_callers", "description": "What calls, reads from or writes to a part.", "inputSchema": part_arg()},
        {"name": "atlas_calls", "description": "What a part calls, reads or writes.", "inputSchema": part_arg()},
        {"name": "atlas_blast", "description": "Blast radius: what breaks if a part fails (direction up, the default), or what it depends on (down).", "inputSchema": {"type": "object", "properties": {"part": {"type": "string"}, "direction": {"type": "string", "enum": ["up", "down"]}, "hops": {"type": "integer", "minimum": 1, "maximum": 6}}, "required": ["part"]}},
        {"name": "atlas_owner", "description": "Who owns a part.", "inputSchema": part_arg()},
        {"name": "atlas_owns", "description": "What a team owns.", "inputSchema": {"type": "object", "properties": {"team": {"type": "string", "description": "A team or owner handle, such as @shop/payments"}}, "required": ["team"]}},
        {"name": "atlas_flow", "description": "What happens at a step of the product (such as checkout): the tour that walks it, else the requests and data a part sets off.", "inputSchema": {"type": "object", "properties": {"subject": {"type": "string"}}, "required": ["subject"]}},
        {"name": "atlas_externals", "description": "External services; with data=true, those that receive data from parts that hold it.", "inputSchema": {"type": "object", "properties": {"data": {"type": "boolean"}}}},
        {"name": "atlas_tours", "description": "The guided tours of the product.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "propose_why", "description": "Propose why a part exists or was chosen. Written as a proposal for human review; never accepted by this tool.", "inputSchema": {"type": "object", "properties": {"part": {"type": "string"}, "text": {"type": "string"}}, "required": ["part", "text"]}},
        {"name": "propose_term", "description": "Propose a project-specific glossary term anchored to parts. Written as a proposal for human review.", "inputSchema": {"type": "object", "properties": {"term": {"type": "string"}, "definition": {"type": "string"}, "refs": {"type": "array", "items": {"type": "string"}}}, "required": ["term", "definition", "refs"]}}
    ])
}

impl Mcp {
    /// Extract and assemble the map of `root`.
    pub fn open(root: &Path, today: &str) -> Result<Mcp, String> {
        let bundle = Self::load(root, today)?;
        Ok(Mcp {
            root: root.to_path_buf(),
            today: today.to_string(),
            bundle,
        })
    }

    fn load(root: &Path, today: &str) -> Result<Bundle, String> {
        let x = rosetta_extract::extract_repo(root, None, &[]).map_err(|e| e.to_string())?;
        assemble(
            root,
            x.graph,
            &Options {
                source: None,
                redact: false,
                today,
            },
        )
        .map_err(|d| {
            d.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    fn str_arg<'a>(args: &'a Value, k: &str) -> Result<&'a str, String> {
        args.get(k)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(|| format!("`{k}` is required"))
    }

    fn call(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let atlas = Atlas::new(&self.bundle);
        let part = || Self::str_arg(args, "part").map(str::to_string);
        let ask = match name {
            "atlas_search" => Ask::Search(Self::str_arg(args, "query")?.to_string()),
            "atlas_part" => Ask::Part(part()?),
            "atlas_hosting" => Ask::Hosting(part()?),
            "atlas_callers" => Ask::Callers(part()?),
            "atlas_calls" => Ask::Calls(part()?),
            "atlas_blast" => Ask::Blast {
                part: part()?,
                down: args.get("direction").and_then(Value::as_str) == Some("down"),
                hops: args
                    .get("hops")
                    .and_then(Value::as_u64)
                    .unwrap_or(3)
                    .clamp(1, 6) as usize,
            },
            "atlas_owner" => Ask::Owner(part()?),
            "atlas_owns" => Ask::Owns(Self::str_arg(args, "team")?.to_string()),
            "atlas_flow" => Ask::Flow(Self::str_arg(args, "subject")?.to_string()),
            "atlas_externals" => Ask::Externals {
                data: args.get("data").and_then(Value::as_bool).unwrap_or(false),
            },
            "atlas_tours" => Ask::Tours,
            "propose_why" | "propose_term" => return self.propose(name, args),
            other => return Err(format!("no tool `{other}`")),
        };
        atlas.answer(&ask)
    }

    /// Write a proposal: agent-authored, `proposed`, for human review.
    fn propose(&mut self, name: &str, args: &Value) -> Result<Value, String> {
        let dir = self.root.join(".rosetta");
        if !dir.join("atlas.toml").is_file() {
            return Err("this repo has no atlas (`rosetta init` first)".into());
        }
        let mut e = OverlayEdit::open(&dir);
        let what = if name == "propose_why" {
            let atlas = Atlas::new(&self.bundle);
            let p = atlas.part(Self::str_arg(args, "part")?)?;
            let domain = p.domain.clone().ok_or("the part has no domain")?;
            let id = p.id.to_string();
            e.add_why(
                &domain,
                &id,
                Self::str_arg(args, "text")?,
                "agent",
                &self.today,
                true,
            )
            .map_err(|x| x.to_string())?;
            format!("a proposed why about {id}")
        } else {
            let term = Self::str_arg(args, "term")?;
            let refs: Vec<String> = args
                .get("refs")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            e.add_term(term, Self::str_arg(args, "definition")?, &refs, true)
                .map_err(|x| x.to_string())?;
            format!("a proposed glossary term `{term}`")
        };
        let files = e.save_checked().map_err(|x| x.to_string())?;
        self.bundle = Self::load(&self.root, &self.today)?;
        Ok(json!({
            "written": what,
            "status": "proposed",
            "files": files.iter().map(|f| f.strip_prefix(&self.root).unwrap_or(f).to_string_lossy().replace('\\', "/")).collect::<Vec<_>>(),
            "next": "A person reviews it in a pull request (`rosetta atlas propose`) and accepts it.",
        }))
    }

    /// Handle one JSON-RPC message; `None` for notifications.
    pub fn handle(&mut self, msg: &Value) -> Option<Value> {
        let id = msg.get("id").cloned();
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let id = id?;
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": msg["params"]["protocolVersion"].as_str().unwrap_or(PROTOCOL),
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "rosetta", "version": env!("CARGO_PKG_VERSION")},
                "instructions": format!("The map of {}: its parts, where they run and why, what talks to what, owners, tours and glossary. Ask before guessing. Writes are proposals for human review.", self.bundle.product.name),
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => {
                let name = msg["params"]["name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
                let args = msg["params"].get("arguments").cloned().unwrap_or(json!({}));
                Ok(match self.call(&name, &args) {
                    Ok(v) => json!({
                        "content": [{"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}],
                        "structuredContent": v,
                    }),
                    Err(e) => json!({"content": [{"type": "text", "text": e}], "isError": true}),
                })
            }
            other => Err(json!({"code": -32601, "message": format!("method not found: {other}")})),
        };
        Some(match result {
            Ok(r) => json!({"jsonrpc": "2.0", "id": id, "result": r}),
            Err(e) => json!({"jsonrpc": "2.0", "id": id, "error": e}),
        })
    }

    /// Serve until stdin closes.
    pub fn run(mut self) -> std::io::Result<()> {
        let stdin = std::io::stdin();
        let mut out = std::io::stdout().lock();
        for line in stdin.lock().lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let reply = match serde_json::from_str::<Value>(&line) {
                Ok(msg) => self.handle(&msg),
                Err(e) => Some(
                    json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": e.to_string()}}),
                ),
            };
            if let Some(r) = reply {
                writeln!(out, "{r}")?;
                out.flush()?;
            }
        }
        Ok(())
    }
}
