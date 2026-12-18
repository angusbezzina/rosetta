//! Static, reviewable starter journeys. The graph remains authoritative for
//! connections. A nearby action in source is only a landmark.
use crate::Bundle;
use crate::bundle::{StepInfo, TourInfo};
use rosetta_extract::{
    RepoFiles,
    files::{is_secret_path, join, parent, under},
};
use rosetta_ir::{EdgeKind, Evidence, Graph, Kind, Node, Source};
use rosetta_overlay::schema::Via;
use std::collections::BTreeMap;

pub(crate) fn eligible(b: &Bundle) -> bool {
    !b.redacted
        && b.tours.is_empty()
        && b.profiles.iter().any(|p| p.id == "software")
        && b.graph.nodes.iter().any(|n| {
            n.path.is_some()
                && (n.attrs.contains_key("ships_as") || n.attrs.contains_key("runtime_role"))
        })
}

macro_rules! pattern {
    ($re:literal) => {{
        static RE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| regex::Regex::new($re).expect("static pattern"));
        &*RE
    }};
}

fn visible(b: &Bundle, n: &Node) -> bool {
    !n.stub
        && n.repo.is_none()
        && n.layer
            .as_deref()
            .is_none_or(|l| l != "delivery" && b.view.layers.get(l) != Some(&false))
        && !matches!(
            n.attrs.text("scope"),
            Some("lab" | "test" | "build-only" | "fixture" | "benchmark" | "restricted")
        )
        && !["hidden", "restricted", "redacted"]
            .iter()
            .any(|k| n.attrs.text(k) == Some("true"))
        && !b
            .view
            .hidden
            .iter()
            .any(|id| id == n.id.as_str() || n.aliases.iter().any(|a| a.as_str() == id))
}

fn has(n: &Node, attr: &str, value: &str) -> bool {
    n.attrs
        .text(attr)
        .is_some_and(|s| s.split(',').any(|v| v.trim() == value))
}

// A finite source budget applies to all parts and module resolution combined.
// Only read files listed by the same scanner that supplies local evidence.
struct Reader<'a> {
    files: &'a RepoFiles,
    blocked: Vec<&'a str>,
    remaining: usize,
    bytes: u64,
}

impl Reader<'_> {
    fn read(&mut self, file: &str) -> Option<String> {
        if self.remaining == 0 || self.bytes == 0 || !self.files.contains(file)
            || file.contains(['\\', ':']) || file.split('/').any(|s| s.starts_with('.') || s.is_empty())
            || is_secret_path(file)
            || self.blocked.iter().any(|p| p.is_empty() || under(file, p))
            || pattern!(r"(?i)(?:^|[/._-])(?:test[s]?|testing|spec[s]?|bench(?:marks)?|scripts|cases|stories|gallery|fixtures?|demos?|mocks?|examples?|fake|e2e|generated|secrets?|credentials|restricted)(?:[/._-]|$)").is_match(file)
        {
            return None;
        }
        self.remaining -= 1;
        let path = self.files.root().join(file);
        let size = path.metadata().ok()?.len();
        if size > self.bytes.min(512 * 1024) || path.canonicalize().ok()? != path {
            return None;
        }
        self.bytes -= size;
        self.files.read(file).ok()
    }
}

fn at(file: &str, src: &str, pos: usize) -> Evidence {
    Evidence {
        file: file.to_owned(),
        repo: None,
        line: Some(
            src.as_bytes()[..pos]
                .iter()
                .filter(|c| **c == b'\n')
                .count() as u32
                + 1,
        ),
        end_line: None,
        anchor: None,
        excerpt: None,
    }
}

// Keep byte offsets and newlines so a call can be cited without retaining
// its arguments, adjacent comments or literal values.
fn code(src: &str) -> String {
    let text = pattern!(r"(?m)^\s*#\[cfg\(test\)\]\s*mod\s+\w+\s*\{")
        .find(src)
        .map_or(src, |m| &src[..m.start()]);
    let literals = pattern!(
        r#"(?s)/\*.*?(?:\*/|$)|//[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\\n])*'|(?:\x60)(?:\\.|[^\x60\\])*\x60"#
    );
    let mut bytes = text.as_bytes().to_owned();
    for m in literals.find_iter(text) {
        for b in &mut bytes[m.range()] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
    }
    String::from_utf8(bytes).expect("complete UTF-8 matches replaced with spaces")
}

fn call(file: &str, src: &str, action: &regex::Regex) -> Option<Evidence> {
    action.find_iter(src).find_map(|m| {
        let prefix = src[..m.start()].rsplit('\n').next()?.trim();
        (!pattern!(r"\b(?:fn|function|async|def|func|class|interface)$").is_match(prefix))
            .then(|| at(file, src, m.start()))
    })
}

fn sends(file: &str, src: &str) -> Option<Evidence> {
    if let Some(ev) = call(
        file,
        src,
        pattern!(r"\b(?:sendMessage|send_message|submitMessage|postMessageToChannel)\s*\("),
    ) {
        return Some(ev);
    }
    // Distinguish a composer dispatch from socket sends and telemetry.
    if pattern!(r"\b(?:const|let)\s+send\s*=\s*(?:useCallback|async|\()").is_match(src)
        && pattern!(r"\bmessages\b").is_match(src)
    {
        return call(file, src, pattern!(r"\.(?:send|sendMessage)\s*\(\s*\{"));
    }
    None
}

type Exports = BTreeMap<String, Option<String>>;

// Resolve only literal local workspace exports. Ambiguous package names,
// build outputs and arbitrary module loaders cannot establish ownership.
fn exports(reader: &mut Reader) -> Exports {
    let mut exports = Exports::new();
    for file in reader.files.named("package.json").take(384) {
        let Some(text) = reader.read(file) else {
            continue;
        };
        let Ok(package) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        let (Some(name), Some(map)) = (package["name"].as_str(), package["exports"].as_object())
        else {
            continue;
        };
        for (key, value) in map {
            let Some(rel) = value
                .as_str()
                .filter(|r| r.starts_with("./") && !r.contains(".."))
            else {
                continue;
            };
            let Some(path) = join(parent(file), rel) else {
                continue;
            };
            if !reader.files.contains(&path) {
                continue;
            };
            let key = format!("{name}{}", key.trim_start_matches('.'));
            exports
                .entry(key)
                .and_modify(|p| *p = None)
                .or_insert(Some(path));
        }
    }
    exports
}

// A shared component belongs to the app's journey only when it is imported,
// mounted and exported from code that contains an actual message action.
fn mounted_send(
    reader: &mut Reader,
    exports: &Exports,
    file: &str,
    raw: &str,
    src: &str,
) -> Option<(Evidence, Evidence)> {
    let tags = pattern!(r"<([A-Z][A-Za-z0-9]*(?:Workspace|Composer|Conversation|Chat|Messages))\b");
    let imports = pattern!(r#"(?m)^\s*import\s*\{([^}]*)\}\s*from\s*["']([^"']+)["']"#);
    for tag in tags.captures_iter(src).take(40) {
        let name = &tag[1];
        for import in imports.captures_iter(raw).take(160) {
            if !import[1].split(',').any(|s| s.trim() == name) {
                continue;
            }
            let Some(Some(entry)) = exports.get(&import[2]) else {
                continue;
            };
            let Some(index) = reader.read(entry) else {
                continue;
            };
            let mut paths = vec![entry.clone()];
            for c in pattern!(r#"(?m)^\s*export\s+(?:\*|\{[^}]+\})\s+from\s+["'](\./[^"']+)["']"#)
                .captures_iter(&index)
            {
                if std::path::Path::new(&c[1])
                    .file_stem()
                    .and_then(|s| s.to_str())
                    == Some(name)
                    && let Some(path) = join(parent(entry), &c[1])
                    && under(&path, parent(entry))
                {
                    paths.push(path);
                }
            }
            for path in paths {
                let Some(raw) = reader.read(&path) else {
                    continue;
                };
                if !raw.contains(&format!("export function {name}("))
                    && !raw.contains(&format!("export const {name} "))
                {
                    continue;
                }
                if let Some(send) = sends(&path, &code(&raw)) {
                    return Some((at(file, src, tag.get(0)?.start()), send));
                }
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Mount,
    Send,
    Capture,
    Clip,
    Search,
    Query,
    Guest,
    Redeem,
    Register,
    Dispatch,
    Provider,
    Connect,
    Sync,
}
use Action::*;

impl Action {
    fn caption(self) -> (&'static str, &'static str) {
        match self {
            Mount => (
                "Open the conversation",
                "The client mounts a shared conversation component.",
            ),
            Send => (
                "Submit a message",
                "A message action calls the send operation. This does not establish persistence or delivery.",
            ),
            Capture => (
                "Capture a page",
                "The extension requests content from the active page.",
            ),
            Clip => ("Submit the clip", "The extension calls its clip operation."),
            Search => (
                "Set the search scope",
                "The command builds a search request with an explicit scope field.",
            ),
            Query => (
                "Check the query client",
                "This tool also contains a query client. Check which requests reach it.",
            ),
            Guest => (
                "Open a guest invitation",
                "The web client calls a redemption operation with invitation input.",
            ),
            Redeem => (
                "Check redemption",
                "A handler processes guest redemption. Check the client endpoint and access policy.",
            ),
            Register => (
                "Check device registration",
                "The client has push registration code. It may be disabled or revoked.",
            ),
            Dispatch => (
                "Attempt notification dispatch",
                "The dispatch code submits a push attempt.",
            ),
            Provider => (
                "Inspect the provider request",
                "The push provider client has a request send site.",
            ),
            Connect => (
                "Connect a calendar",
                "The application calls a calendar connection operation.",
            ),
            Sync => (
                "Check the sync operation",
                "The calendar code calls a synchronisation operation.",
            ),
        }
    }
}

#[derive(Default)]
struct Hits<'a>(BTreeMap<Action, BTreeMap<&'a str, Evidence>>);

impl<'a> Hits<'a> {
    fn add(&mut self, n: &'a Node, a: Action, ev: Evidence) {
        self.0
            .entry(a)
            .or_default()
            .entry(n.id.as_str())
            .or_insert(ev);
    }

    fn scan(&mut self, reader: &mut Reader, exports: &Exports, n: &'a Node, file: &str, raw: &str) {
        let client = has(n, "ships_as", "desktop") || has(n, "ships_as", "mobile");
        let command = has(n, "ships_as", "cli");
        let extension = has(n, "ships_as", "extension");
        let web = has(n, "ships_as", "app");
        let server = matches!(n.kind, Kind::Worker | Kind::Service | Kind::Function);
        let jsx = file.ends_with("tsx") || file.ends_with("jsx");
        // Avoid tokenising large files without any relevant identifiers.
        if !(client && (jsx && pattern!(r"Workspace|Composer|Conversation|Chat|Messages").is_match(raw)
            || pattern!(r"register|sendMessage|send_message|submitMessage|postMessageToChannel").is_match(raw))
            || command && (raw.contains("QueryRequest") || raw.contains("scope") && pattern!(r"(?i)search").is_match(raw))
            || extension
            || web && pattern!(r"(?i)redeem|acceptInvite|acceptGuest|connect_?(?:calendar|caldav)").is_match(raw)
            || server && pattern!(r"(?i)push_?(?:delivery|attempt|provider|store)|apns|fcm|(?:send|dispatch|deliver)_?push|calendar|guest").is_match(raw))
        {
            return;
        }
        let src = code(raw);
        if client
            && !self
                .0
                .get(&Send)
                .is_some_and(|all| all.contains_key(n.id.as_str()))
        {
            if let Some(ev) = sends(file, &src) {
                self.add(n, Send, ev);
            } else if jsx
                && let Some((mount, send)) = mounted_send(reader, exports, file, raw, &src)
            {
                self.add(n, Mount, mount);
                self.add(n, Send, send);
            }
        }
        let mut record = |action, re: &regex::Regex| {
            if let Some(ev) = call(file, &src, re) {
                self.add(n, action, ev);
            }
        };
        if extension {
            record(
                Capture,
                pattern!(
                    r"\b(?:captureFromTab|capturePage|captureVisibleTab|captureSelection)\s*\("
                ),
            );
            record(Clip, pattern!(r"\.(?:clip|clipPage|saveClip)\s*\("));
        }
        if command {
            record(
                Search,
                pattern!(r"(?i)\bsearch\s*\(\s*(?:\w+\s*)?\{[^}]{0,500}\bscope\s*:"),
            );
            record(
                Query,
                pattern!(r"\.query\s*\(\s*(?:[\w:]+\b::)?QueryRequest\s*\{"),
            );
        }
        if web {
            if pattern!(r"(?i)\b(?:guest|invite|invitation)\w*").is_match(&src) {
                record(
                    Guest,
                    pattern!(
                        r"\.(?:redeem|acceptInvite|redeemInvitation)\s*\(\s*(?:code|invite|invitation|token)\b"
                    ),
                );
            }
            record(
                Connect,
                pattern!(r"(?i)\bconnect_?(?:calendar|caldav)\s*\("),
            );
        }
        if web || server {
            record(
                Redeem,
                pattern!(r"(?i)\b(?:accept|redeem)_?guest_?(?:seat|invite|invitation)\s*\("),
            );
        }
        if client && pattern!(r"(?i)push_?(?:installation|notification|token)").is_match(&src) {
            record(
                Register,
                pattern!(r"\b(?:register|register_?push|registerForRemoteNotifications)\s*\("),
            );
        }
        if server {
            record(
                Dispatch,
                pattern!(r"(?i)\b(?:send|dispatch|deliver)_?(?:push|push_?notification)\s*\("),
            );
            if pattern!(r"(?i)push_?(?:delivery|attempt|provider|store)").is_match(&src) {
                record(Dispatch, pattern!(r"\.send\s*\(\s*&?attempt\b"));
            }
            if pattern!(r"(?i)\b(?:apns|fcm)\w*").is_match(&src) {
                record(Provider, pattern!(r"\.send\(\)\s*\.await"));
            }
            if pattern!(r"(?i)calendar_?(?:provider|connection|sync)").is_match(&src) {
                record(Sync, pattern!(r"\.sync\s*\(\s*\w*Request\s*\{"));
            }
            record(Sync, pattern!(r"(?i)\bsync_?calendar\s*\("));
        }
    }

    fn journeys(&self, graph: &Graph) -> Vec<TourInfo> {
        let mut tours = Vec::new();
        let mut route = |start: Action,
                         key: &str,
                         title: &str,
                         steps: &[Action],
                         gap: &str,
                         platform: Option<&str>| {
            let Some(origins) = self.0.get(&start) else {
                return;
            };
            for id in origins.keys().copied() {
                let Some(owner) = graph.nodes.iter().find(|n| n.id.as_str() == id) else {
                    continue;
                };
                if platform.is_some_and(|p| !has(owner, "ships_as", p)) {
                    continue;
                }
                let mut stops: Vec<StepInfo> = Vec::new();
                for a in steps {
                    let Some(hits) = self.0.get(a) else { continue };
                    let origin_only =
                        matches!(a, Mount | Send | Capture | Clip | Search | Query | Provider);
                    let (target, ev) = if let Some(ev) = hits.get(id) {
                        (id, ev)
                    } else if !origin_only && hits.len() == 1 {
                        let Some((&target, ev)) = hits.first_key_value() else {
                            continue;
                        };
                        (target, ev)
                    } else {
                        continue;
                    };
                    let previous = stops.last().filter(|s| s.target != target);
                    let via = previous.and_then(|s| connection(graph, s, target));
                    let (title, text) = a.caption();
                    stops.push(StepInfo {
                        target: target.into(),
                        title: Some(title.into()),
                        text: text.into(),
                        evidence: Some(ev.clone()),
                        condition: None,
                        outcome: None,
                        gap: (previous.is_some() && via.is_none())
                            .then(|| "No verified handoff connects these code locations.".into()),
                        via,
                    });
                }
                let Some(last) = stops.last_mut() else {
                    continue;
                };
                last.gap = Some(match &last.gap {
                    Some(prev) => format!("{prev} {gap}"),
                    None => gap.into(),
                });
                let title = if key == "send-mobile" && has(owner, "platforms", "ios") {
                    "Send a message from iOS"
                } else {
                    title
                };
                tours.push(TourInfo {
                    id: format!("suggested-{key}-{}", owner.id.slug()),
                    title: title.to_owned(),
                    suggested: true,
                    description: Some(
                        "Suggested reading order based on source code. Execution and outcomes are unverified.".into(),
                    ),
                    steps: stops,
                });
            }
        };
        route(
            Send,
            "send-desktop",
            "Send a message from desktop",
            &[Mount, Send],
            "Saving, synchronisation and receipt are unverified.",
            Some("desktop"),
        );
        route(
            Send,
            "send-mobile",
            "Send a message from mobile",
            &[Mount, Send],
            "Saving, synchronisation and receipt are unverified.",
            Some("mobile"),
        );
        route(
            Clip,
            "clip",
            "Clip a page",
            &[Capture, Clip],
            "The destination and indexing status are unknown.",
            None,
        );
        route(
            Search,
            "search",
            "Run a scoped search",
            &[Search, Query],
            "Access checks and returned results are unverified.",
            None,
        );
        route(
            Guest,
            "guest",
            "Open a guest invitation",
            &[Guest, Redeem],
            "Successful admission and message access are unverified.",
            None,
        );
        route(
            Dispatch,
            "push",
            "Send a push notification",
            &[Register, Dispatch, Provider],
            "Provider acceptance and device display are unknown.",
            None,
        );
        route(
            Sync,
            "calendar",
            "Sync a calendar",
            &[Connect, Sync],
            "The connection, schedule and imported events are unverified.",
            None,
        );
        tours
    }
}

// A unique, sourced call must cite the actual action file. Two independent
// locations are never enough to invent a hop between actors.
fn connection(graph: &Graph, step: &StepInfo, target: &str) -> Option<Via> {
    let ev = step.evidence.as_ref()?;
    let via = Via {
        from: step.target.clone(),
        kind: EdgeKind::Calls,
    };
    let edge = via.edge(graph, target)?;
    edge.provenance
        .iter()
        .any(|p| {
            p.source != Source::Agent
                && !matches!(p.by.as_deref(), Some("manifests" | "env"))
                && p.evidence
                    .iter()
                    .any(|e| e.repo.is_none() && e.file == ev.file && e.line == ev.line)
        })
        .then_some(via)
}

pub(crate) fn suggest(b: &Bundle, files: &RepoFiles) -> Vec<TourInfo> {
    let mut dirs = BTreeMap::new();
    let mut reader = Reader {
        files,
        blocked: vec![],
        remaining: 4096,
        bytes: 32 * 1024 * 1024,
    };
    for n in &b.graph.nodes {
        let Some(path) = n.path.as_deref() else {
            continue;
        };
        if !visible(b, n) {
            reader.blocked.push(path);
            continue;
        }
        if matches!(
            n.kind,
            Kind::Frontend | Kind::Entry | Kind::Service | Kind::Worker | Kind::Function
        ) && (n.attrs.contains_key("ships_as") || n.attrs.contains_key("runtime_role"))
        {
            if n.attrs.text("host") == Some("Tauri")
                && n.attrs.contains_key("native_host")
                && let Some(native) = join(path, "src-tauri")
            {
                dirs.entry(native)
                    .and_modify(|slot| *slot = None)
                    .or_insert(Some(n));
            }
            dirs.entry(path.to_owned())
                .and_modify(|slot| *slot = None)
                .or_insert(Some(n));
        }
    }
    let exports = if dirs
        .values()
        .flatten()
        .any(|n| has(n, "ships_as", "desktop") || has(n, "ships_as", "mobile"))
    {
        exports(&mut reader)
    } else {
        Exports::new()
    };
    let mut hits = Hits::default();
    for file in files.all() {
        if reader.remaining == 0 || reader.bytes == 0 {
            break;
        }
        if !matches!(
            file.rsplit('.').next(),
            Some("tsx" | "ts" | "js" | "jsx" | "rs" | "swift")
        ) {
            continue;
        }
        let mut dir = parent(file);
        let n = loop {
            if let Some(slot) = dirs.get(dir) {
                break *slot;
            }
            if dir.is_empty()
                || files.contains(&format!("{dir}/package.json"))
                || files.contains(&format!("{dir}/Cargo.toml"))
            {
                break None;
            }
            dir = parent(dir);
        };
        if let Some(n) = n
            && let Some(src) = reader.read(file)
        {
            hits.scan(&mut reader, &exports, n, file, &src);
        }
    }
    hits.journeys(&b.graph)
}
