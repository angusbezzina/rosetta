//! Keep both sides of a local transport. No source URL, path, socket name,
//! query, token or configuration value goes into an access record.

use super::{Registry, Role, re};
use crate::{At, Fragment, RecordKind, line_at};
use regex::Regex;
use rosetta_ir::{Family, Id, Kind, Source};
use std::sync::LazyLock;

static HTTP: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"\b(?:fetch|axios\.(?:get|post|put|patch|delete)|requests\.(?:get|post|put|patch|delete)|reqwest::get|client\.(?:get|post|put|patch|delete))\(\s*["'`]https?://([a-zA-Z0-9.-]+)(?::(\d{1,5}))?(?:/|["'`])"#,
    )
});
static LISTEN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?:\.listen\(\s*(\d{1,5})\s*,\s*["'](?:127\.0\.0\.1|localhost)["']|TcpListener::bind\(\s*["'](?:127\.0\.0\.1|localhost):(\d{1,5})["'])"#,
    )
});
static GRPC_CLIENT: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"\bnew\s+(?:\w+\.)*([A-Z]\w*?)Client\(\s*["'`](?:unix:|127\.0\.0\.1:|localhost:)"#)
});
static GRPC_HANDLER: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.add_service\(\s*(?:\w+::)*([A-Z]\w*?)Server::new\("));
static TAURI_BINDING: LazyLock<Regex> =
    LazyLock::new(|| re(r"#\[tauri::command\]\s*(?:pub\s+)?(?:async\s+)?fn\s+(\w+)\s*\("));
static TAURI_INVOKE: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\binvoke(?:<[^>]+>)?\(\s*["'](\w+)["']"#));
static WS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"\bnew\s+WebSocket\(\s*(?:process\.env\.|import\.meta\.env\.)([A-Z][A-Z0-9_]*_(?:URL|HOST|ENDPOINT))\b"#,
    )
});

pub(super) fn scan(f: &mut Fragment, part: &Id, file: &str, src: &str) {
    let at = |m: regex::Match<'_>| At::new(file, Some(line_at(src, m.start())));
    let code = |m: regex::Match<'_>| {
        let line = src[..m.start()]
            .rsplit('\n')
            .next()
            .unwrap_or_default()
            .trim_start();
        !line.starts_with(['#', '*']) && !line.contains("//") && !line.starts_with("/*")
    };
    for c in HTTP.captures_iter(src) {
        let m = c.get(0).unwrap();
        if !code(m) {
            continue;
        }
        let host = &c[1];
        if matches!(host, "127.0.0.1" | "localhost") {
            if let Some(port) = c
                .get(2)
                .and_then(|p| p.as_str().parse::<u16>().ok())
                .filter(|p| *p != 0)
            {
                f.access(
                    Some(part),
                    "calls",
                    "loopback-http",
                    Some(port.to_string()),
                    &at(m),
                );
            }
        } else if let Some(provider) = Registry::get()
            .for_host(host)
            .filter(|svc| svc.role == Role::Vendor)
            && let Some(id) = Id::from_name(Family::Ext, &provider.id)
        {
            let n = f.node(id, Kind::External, &provider.name, Source::Inferred, &at(m));
            n.attrs.insert("category".into(), provider.category.clone());
            f.access(Some(part), "calls", &provider.id, None, &at(m));
        }
    }
    for c in LISTEN.captures_iter(src) {
        let m = c.get(0).unwrap();
        if code(m)
            && let Some(port) = c.get(1).or(c.get(2))
        {
            f.record(
                RecordKind::EntryPoint,
                Some(part),
                format!("loopback-http {}", port.as_str()),
                Some("loopback-http".into()),
                vec![],
                Source::Inferred,
                &at(m),
            );
        }
    }
    if src.contains("grpc") {
        for c in GRPC_CLIENT.captures_iter(src) {
            if code(c.get(0).unwrap()) {
                f.access(
                    Some(part),
                    "calls",
                    "grpc",
                    Some(c[1].to_string()),
                    &at(c.get(0).unwrap()),
                );
            }
        }
    }
    for c in GRPC_HANDLER.captures_iter(src) {
        if code(c.get(0).unwrap()) {
            f.record(
                RecordKind::EntryPoint,
                Some(part),
                format!("grpc {}", &c[1]),
                Some("grpc".into()),
                vec![],
                Source::Inferred,
                &at(c.get(0).unwrap()),
            );
        }
    }
    if src.contains("@tauri-apps/api") {
        for c in TAURI_INVOKE.captures_iter(src) {
            if code(c.get(0).unwrap()) {
                f.access(
                    Some(part),
                    "calls",
                    "tauri",
                    Some(c[1].to_string()),
                    &at(c.get(0).unwrap()),
                );
            }
        }
    }
    for c in TAURI_BINDING.captures_iter(src) {
        if code(c.get(0).unwrap()) {
            f.record(
                RecordKind::EntryPoint,
                Some(part),
                format!("tauri {}", &c[1]),
                Some("tauri".into()),
                vec![],
                Source::Inferred,
                &at(c.get(0).unwrap()),
            );
        }
    }
    for c in WS.captures_iter(src) {
        if code(c.get(0).unwrap()) {
            f.access(
                Some(part),
                "calls",
                "websocket",
                Some(c[1].to_string()),
                &at(c.get(0).unwrap()),
            );
        }
    }
}
