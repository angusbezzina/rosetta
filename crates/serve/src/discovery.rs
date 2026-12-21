//! Static, reviewable starter journeys. The graph remains authoritative for
//! connections. A nearby action in source is only a landmark.
use crate::Bundle;
use crate::bundle::{StepInfo, TourInfo};
use rosetta_extract::{
    RepoFiles,
    extractors::access::{PostAction, post_actions},
    extractors::code::{block_range, mask_literals as code},
    files::{is_secret_path, join, parent, under},
};
use rosetta_ir::{Edge, EdgeKind, Evidence, Kind, Node, Source};
use rosetta_overlay::schema::Via;
use std::collections::BTreeMap;

pub(crate) fn eligible(b: &Bundle) -> bool {
    !b.redacted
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

// Authored routes win an ID collision unconditionally. Otherwise compare
// action *and* product. Just mentioning a part (for example, a phone in a
// push walkthrough) must not hide the other things a reader can do there.
fn covers(t: &TourInfo, route: &str, key: &str, owner: &Node) -> bool {
    if t.id == route {
        return true;
    }
    if !t.steps.iter().any(|s| {
        s.target == owner.id.as_str() || owner.aliases.iter().any(|a| s.target == a.as_str())
    }) {
        return false;
    }
    let name = format!("{} {}", t.id, t.title).to_ascii_lowercase();
    let words: Vec<_> = name.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let any = |matches: &[&str]| matches.iter().any(|w| words.contains(w));
    match key {
        "send-desktop" | "send-mobile" => {
            let desktop = any(&["desktop", "macos", "windows", "linux"]);
            let mobile = any(&["mobile", "phone", "iphone", "ios", "android"]);
            let matches_platform = if desktop || mobile {
                if key == "send-desktop" {
                    desktop
                } else {
                    mobile
                }
            } else {
                // A mixed-platform product needs an explicit platform.
                !(has(owner, "ships_as", "desktop") && has(owner, "ships_as", "mobile"))
            };
            matches_platform
                && any(&["send", "sending", "submit", "post"])
                && (any(&["message", "messages", "chat"]) || desktop || mobile)
                && !any(&["push", "notification", "notifications", "email"])
        }
        "clip" => any(&["clip", "clipping"]) || any(&["capture"]) && any(&["page"]),
        "guest" => any(&["guest", "invite", "invitation"]),
        "search" => any(&["search", "query"]),
        "push" => any(&["push", "notification", "notifications"]),
        "calendar" => any(&["calendar", "caldav"]),
        _ => false,
    }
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
        self.read_limit(file, 512 * 1024)
    }

    fn read_limit(&mut self, file: &str, limit: u64) -> Option<String> {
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
        if size > self.bytes.min(limit) || path.canonicalize().ok()? != path {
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
            if !import[1].split(',').any(|s| s.trim() == name)
                || !src
                    .get(import.get(0)?.range())?
                    .trim()
                    .starts_with("import")
            {
                continue;
            }
            let Some(Some(entry)) = exports.get(&import[2]) else {
                continue;
            };
            let Some(index) = reader.read(entry) else {
                continue;
            };
            let mut paths = vec![entry.clone()];
            let index_code = code(&index);
            for c in pattern!(r#"(?m)^\s*export\s+(?:\*|\{[^}]+\})\s+from\s+["'](\./[^"']+)["']"#)
                .captures_iter(&index)
            {
                if index_code
                    .get(c.get(0)?.range())?
                    .trim()
                    .starts_with("export")
                    && std::path::Path::new(&c[1])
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
                let shared = code(&raw);
                if !shared.contains(&format!("export function {name}("))
                    && !shared.contains(&format!("export const {name} "))
                {
                    continue;
                }
                if let Some(send) = sends(&path, &shared) {
                    return Some((at(file, src, tag.get(0)?.start()), send));
                }
            }
        }
    }
    None
}

// Resolve a concrete client implementation via a constructor imported from
// a workspace export. This adds local landmarks only. A component receiving
// an interface can still be wired to a different implementation at runtime.
fn local_outbox(
    reader: &mut Reader,
    exports: &Exports,
    raw: &str,
    src: &str,
) -> Option<(Evidence, Option<Evidence>)> {
    let constructor =
        pattern!(r"\bnew\s+((?:[A-Z]\w*)?(?:Conversation|Chat|Message)Repository)\s*\(");
    let imports = pattern!(r#"(?m)^\s*import\s*\{([^}]*)\}\s*from\s*["']([^"']+)["']"#);
    let modules = pattern!(
        r#"(?m)^\s*export\s+(?:\*|\{[^}]+\})\s+from\s+["'](\./[^"']*repository\.tsx?)["']"#
    );
    for create in constructor.captures_iter(src).take(4) {
        for import in imports.captures_iter(raw).take(160) {
            let Some(Some(entry)) = exports.get(&import[2]) else {
                continue;
            };
            if !import[1].split(',').any(|s| s.trim() == &create[1])
                || !src
                    .get(import.get(0)?.range())?
                    .trim()
                    .starts_with("import")
            {
                continue;
            }
            let index = reader.read(entry)?;
            let visible_index = code(&index);
            for module in modules.captures_iter(&index).take(16) {
                let Some(file) = join(parent(entry), &module[1]) else {
                    continue;
                };
                if !under(&file, parent(entry))
                    || !visible_index
                        .get(module.get(0)?.range())?
                        .trim()
                        .starts_with("export")
                {
                    continue;
                }
                let Some(implementation) =
                    reader.read_limit(&file, rosetta_extract::files::MAX_READ_BYTES)
                else {
                    continue;
                };
                let declaration = format!("export class {} ", &create[1]);
                if !implementation.contains(&declaration) {
                    continue;
                }
                let text = code(&implementation);
                let start = text.find(&declaration)?;
                // Limit the search to one top-level class. Regex literals
                // in unrelated methods can contain unmatched braces, so
                // balance braces only in the candidate method itself.
                let start = start + declaration.len();
                let class = pattern!(r"(?m)^\}|\bclass\s+\w+")
                    .split(&text[start..])
                    .next()?;
                let method =
                    pattern!(r"\basync\s+send\s*\([^)]{0,200}\)[^{]{0,96}\{").find(class)?;
                let function = &class[method.end() - 1..];
                let body = &function[block_range(function)?];
                let staged = pattern!(r"\bthis\.outbox\.(?:set|push|add)\(").find(body)?;
                let evidence = |pos: usize| at(&file, &text, start + method.end() + pos);
                let transmit = pattern!(r"\bthis\.(?:transmit|flushOutbox)\(")
                    .find_at(body, staged.end())
                    .map(|m| evidence(m.start()));
                return Some((evidence(staged.start()), transmit));
            }
        }
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Mount,
    Send,
    Outbox,
    Transmit,
    PostMessage,
    PostClip,
    PostGuest,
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
            Outbox => (
                "Check the local outbox",
                "The client constructs a repository whose send method stages a pending message. Which implementation handles this particular send is unverified.",
            ),
            Transmit => (
                "Attempt transmission",
                "The send method asks the client to transmit the pending item. Its remote destination is unresolved.",
            ),
            PostMessage => (
                "Inspect the message request",
                "The product also contains a message submission request. Its connection to this send action is unverified.",
            ),
            PostClip => (
                "Inspect the clip request",
                "The extension has a POST request for submitting clips. Check whether this capture uses it.",
            ),
            PostGuest => (
                "Inspect the guest request",
                "The client has a POST request for guest redemption. Check whether this invitation uses it.",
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
            || pattern!(r"register|sendMessage|send_message|submitMessage|postMessageToChannel|Repository\(|POST").is_match(raw))
            || command && (raw.contains("QueryRequest") || raw.contains("scope") && pattern!(r"(?i)search").is_match(raw))
            || extension
            || web && pattern!(r"(?i)redeem|acceptInvite|acceptGuest|connect_?(?:calendar|caldav)").is_match(raw)
            || server && pattern!(r"(?i)push_?(?:delivery|attempt|provider|store)|apns|fcm|(?:send|dispatch|deliver)_?push|calendar|guest").is_match(raw))
        {
            return;
        }
        let src = code(raw);
        if client || extension || web {
            for (post, pos) in post_actions(raw, &src) {
                let action = match post {
                    PostAction::Clip if extension => PostClip,
                    PostAction::Message if client => PostMessage,
                    PostAction::Redeem if web => PostGuest,
                    _ => continue,
                };
                self.add(n, action, at(file, &src, pos));
            }
        }
        if client && let Some((outbox, transmit)) = local_outbox(reader, exports, raw, &src) {
            self.add(n, Outbox, outbox);
            if let Some(ev) = transmit {
                self.add(n, Transmit, ev);
            }
        }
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
            if pattern!(r"(?i)\b(?:guest|invite|invitation|acceptInvite|redeemInvitation)\w*")
                .is_match(&src)
            {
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

    fn journeys(&self, b: &Bundle) -> Vec<TourInfo> {
        let graph = &b.graph;
        let mut tours = Vec::new();
        let mut owners = Vec::new();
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
                let route_id = format!("suggested-{key}-{}", owner.id.slug());
                if b.tours.iter().any(|t| covers(t, &route_id, key, owner)) {
                    continue;
                }
                let mut stops: Vec<StepInfo> = Vec::new();
                for a in steps {
                    let Some(hits) = self.0.get(a) else { continue };
                    let origin_only = !matches!(a, Register | Connect | Redeem);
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
                    let connection = previous
                        .and_then(|s| handoff(b, s))
                        .filter(|edge| edge.to.as_str() == target);
                    let via = connection.map(edge_via);
                    let (title, text) = a.caption();
                    stops.push(StepInfo {
                        target: target.into(),
                        title: Some(title.into()),
                        text: text.into(),
                        evidence: Some(ev.clone()),
                        condition: connection
                            .and_then(|e| e.attrs.text("condition"))
                            .map(str::to_owned),
                        outcome: None,
                        gap: (previous.is_some() && via.is_none())
                            .then(|| "No verified handoff connects these code locations.".into()),
                        via,
                    });
                }
                if let Some(step) = stops.last()
                    && step.via.is_none()
                    && let Some(edge) = handoff(b, step)
                {
                    stops.push(transfer(b, step, edge));
                }
                let Some(last) = stops.last_mut() else {
                    continue;
                };
                last.gap = Some(match &last.gap {
                    Some(prev) => format!("{prev} {gap}"),
                    None => gap.into(),
                });
                let title = match (
                    key,
                    has(owner, "platforms", "ios"),
                    has(owner, "platforms", "android"),
                ) {
                    ("send-mobile", true, false) => "Send a message from iOS",
                    ("send-mobile", false, true) => "Send a message from Android",
                    _ => title,
                };
                owners.push(owner);
                tours.push(TourInfo {
                    id: route_id,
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
            &[Mount, Send, Outbox, Transmit, PostMessage],
            "Saving, synchronisation and receipt are unverified.",
            Some("desktop"),
        );
        route(
            Send,
            "send-mobile",
            "Send a message from mobile",
            &[Mount, Send, Outbox, Transmit, PostMessage],
            "Saving, synchronisation and receipt are unverified.",
            Some("mobile"),
        );
        route(
            Clip,
            "clip",
            "Clip a page",
            &[Capture, Clip, PostClip],
            "Storage and indexing are unverified.",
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
            &[Guest, PostGuest, Redeem],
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
        // Same-platform products can offer the same action. Preserve the
        // stable ID, disambiguating labels only when a duplicate exists.
        let mut counts = BTreeMap::new();
        for tour in b.tours.iter().chain(&tours) {
            *counts.entry(tour.title.clone()).or_insert(0) += 1;
        }
        for (tour, owner) in tours.iter_mut().zip(owners) {
            if counts[&tour.title] > 1 {
                tour.title = format!("{} ({})", tour.title, owner.name);
            }
        }
        tours
    }
}

fn edge_via(edge: &Edge) -> Via {
    Via {
        from: edge.from.to_string(),
        kind: edge.kind,
    }
}

// Exactly one supported runtime relationship must originate at this site.
// Competing targets or verbs leave the handoff unresolved, even if one
// happens to be the next part in the suggested reading order.
fn handoff<'a>(b: &'a Bundle, step: &StepInfo) -> Option<&'a Edge> {
    let ev = step.evidence.as_ref()?;
    let mut matches = b.graph.edges.iter().filter(|edge| {
        edge.from.as_str() == step.target
            && edge.from != edge.to
            && edge.kind.is_flow()
            && edge
                .layer
                .as_ref()
                .is_none_or(|l| b.view.layers.get(l) != Some(&false))
            && !["hidden", "restricted", "redacted"]
                .iter()
                .any(|key| edge.attrs.text(key) == Some("true"))
            && b.graph.node(&edge.to).is_some_and(|n| visible(b, n))
            && edge.provenance.iter().any(|p| {
                p.source != Source::Agent
                    && !matches!(p.by.as_deref(), Some("manifests" | "env"))
                    && p.evidence
                        .iter()
                        .any(|e| e.repo.is_none() && e.file == ev.file && e.line == ev.line)
            })
            && edge_via(edge).edge(&b.graph, edge.to.as_str()).is_some()
    });
    let only = matches.next()?;
    matches.next().is_none().then_some(only)
}

fn transfer(b: &Bundle, step: &StepInfo, edge: &Edge) -> StepInfo {
    let name = |id| {
        b.graph
            .node(id)
            .map(|n| n.name.as_str())
            .unwrap_or("the part")
    };
    let (title, verb) = match edge.kind {
        EdgeKind::Reads => ("Read data", "reads from"),
        EdgeKind::Writes => ("Write data", "writes to"),
        EdgeKind::Publishes => ("Publish an event", "publishes to"),
        EdgeKind::Consumes => ("Consume an event", "consumes from"),
        _ => ("Inspect the destination", "calls"),
    };
    let basis = if edge.is_inferred() {
        "The source suggests"
    } else {
        "The graph records"
    };
    StepInfo {
        target: edge.to.to_string(),
        title: Some(title.into()),
        text: format!(
            "{basis} that {} {verb} {}.",
            name(&edge.from),
            name(&edge.to)
        ),
        evidence: step.evidence.clone(),
        condition: edge.attrs.text("condition").map(str::to_owned),
        outcome: None,
        gap: None,
        via: Some(edge_via(edge)),
    }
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
    hits.journeys(b)
}
