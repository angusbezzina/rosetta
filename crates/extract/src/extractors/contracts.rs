//! API contracts: protobuf/gRPC, OpenAPI, GraphQL and AsyncAPI (E2.9).
//!
//! Contracts are not parts. They describe a part's doors, so they become
//! `entry_point` records, and for gRPC they also tell us who calls whom:
//! - **Protobuf** (`*.proto`): every `rpc` of every `service` is an entry
//!   point named by its full gRPC method, `larder.catalog.v1.CatalogService/ListProducts`.
//!   The part that *implements* service `S` is the one whose code registers
//!   a server (Go `RegisterSServer(`, Python `add_SServicer_to_server(`,
//!   Node `server.addService(… S …)`); a part that *uses* it builds a client
//!   (Go `NewSClient(`, Python `SStub(`, Node `new SClient(`, or
//!   `new (….S)(` for `@grpc/proto-loader` packages). Each client part gets
//!   an inferred `calls` edge to each server part, with evidence at the
//!   client line. A service nobody serves gets an `inactive` warning and no
//!   edges. Generated stubs and test files are not scanned.
//! - **OpenAPI / Swagger** (YAML or JSON with a top-level `openapi:` or
//!   `swagger:`): every operation is an entry point, `GET /users/{id}`.
//! - **GraphQL** (`*.graphql`, `*.gql`, `*.graphqls`): every field of the
//!   query, mutation and subscription root types is an entry point,
//!   `Query.products`.
//! - **AsyncAPI** (top-level `asyncapi:`): every channel is an entry point.
//!
//! A code file or spec belongs to the nearest directory holding a Dockerfile
//! or manifest, with IDs minted exactly as the Dockerfile extractor does
//! (see [`crate::parts`]).

use crate::record::RecordKind;
use crate::unit::{Unit, UnitIndex};
use crate::{At, Context, ExtractError, Extractor, Fragment, WarningCode, line_at, line_of};
use regex::Regex;
use rosetta_ir::{EdgeKind, Source};
use serde_yaml_ng::Value;

pub struct Contracts;

/// Source files scanned for gRPC servers and clients.
const CODE_EXTS: &[&str] = &[".go", ".py", ".ts", ".tsx", ".js", ".mjs", ".cjs", ".jsx"];

/// Generated protobuf stubs define the register/client functions; skip them.
fn is_generated(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    [
        ".pb.go",
        "_pb2.py",
        "_pb2_grpc.py",
        "_pb.js",
        "_pb.ts",
        "_pb.d.ts",
        ".pb.ts",
        "_grpc_pb.js",
        "_grpc_pb.ts",
        "_grpc.ts",
        "_connect.ts",
    ]
    .iter()
    .any(|s| name.ends_with(s))
}

fn is_test(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.ends_with("_test.go")
        || name.starts_with("test_") && name.ends_with(".py")
        || name.ends_with("_test.py")
        || [".test.", ".spec."].iter().any(|m| name.contains(m))
        || rel.split('/').any(|d| d == "__tests__")
}

/// Replace `//` and `/* */` comments with spaces, keeping offsets.
fn strip_c_comments(src: &str) -> String {
    let b = src.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if c == b'\\' && i + 1 < b.len() {
                out.push(b[i + 1]);
                i += 2;
                continue;
            }
            if c == b'"' {
                in_str = false;
            }
            i += 1;
        } else if c == b'"' {
            in_str = true;
            out.push(c);
            i += 1;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                out.push(b' ');
                i += 1;
            }
        } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
            while i < b.len() && !(b[i] == b'*' && b.get(i + 1) == Some(&b'/')) {
                out.push(if b[i] == b'\n' { b'\n' } else { b' ' });
                i += 1;
            }
            let n = (b.len() - i).min(2);
            out.extend(std::iter::repeat_n(b' ', n));
            i += n;
        } else {
            out.push(c);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_default()
}

/// The text between the `{` at `open` and its matching `}`.
fn block(src: &str, open: usize) -> &str {
    let mut depth = 0;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open + 1..open + i];
                }
            }
            _ => {}
        }
    }
    &src[open + 1..]
}

/// A protobuf service.
struct ProtoService {
    file: String,
    line: u32,
    package: Option<String>,
    name: String,
    methods: Vec<(String, u32)>,
}

fn parse_proto(rel: &str, src: &str) -> Vec<ProtoService> {
    let clean = strip_c_comments(src);
    let package = Regex::new(r"(?m)^\s*package\s+([\w.]+)\s*;")
        .expect("regex")
        .captures(&clean)
        .map(|c| c[1].to_string());
    let service = Regex::new(r"\bservice\s+(\w+)\s*\{").expect("regex");
    let rpc = Regex::new(r"\brpc\s+(\w+)\s*\(").expect("regex");
    let mut out = Vec::new();
    for c in service.captures_iter(&clean) {
        let m = c.get(0).expect("match");
        let open = m.end() - 1;
        let body = block(&clean, open);
        let methods = rpc
            .captures_iter(body)
            .map(|r| {
                let at = open + 1 + r.get(0).expect("match").start();
                (r[1].to_string(), line_at(&clean, at))
            })
            .collect();
        out.push(ProtoService {
            file: rel.to_string(),
            line: line_at(&clean, m.start()),
            package: package.clone(),
            name: c[1].to_string(),
            methods,
        });
    }
    out
}

/// Line patterns that implement or call a gRPC service.
struct GrpcPatterns {
    name: String,
    server: Vec<Regex>,
    client: Vec<Regex>,
}

impl GrpcPatterns {
    fn new(s: &str) -> GrpcPatterns {
        let s_ = regex::escape(s);
        let r = |p: String| Regex::new(&p).expect("escaped service name");
        GrpcPatterns {
            name: s.to_string(),
            server: vec![
                r(format!(r"\bRegister{s_}Server\s*\(")),
                r(format!(r"\badd_{s_}Servicer_to_server\s*\(")),
                r(format!(r"\.addService\s*\([^)]*\b{s_}\b")),
            ],
            client: vec![
                r(format!(r"\bNew{s_}Client\s*\(")),
                r(format!(r"\b{s_}Stub\s*\(")),
                r(format!(r"\bnew\s+(?:[\w$]+\.)*{s_}(?:Client)?\s*\(")),
                r(format!(r"\bnew\s*\([^;]*\b{s_}\s*\)\s*\(")),
            ],
        }
    }

    /// Lines that declare the helper rather than call it.
    fn is_definition(line: &str) -> bool {
        let t = line.trim_start();
        ["func ", "def ", "class ", "function ", "export function "]
            .iter()
            .any(|p| t.starts_with(p))
    }
}

/// One side of a gRPC service found in code.
struct Use {
    part: Unit,
    at: At,
}

fn http_method(m: &str) -> bool {
    matches!(
        m,
        "get" | "put" | "post" | "delete" | "options" | "head" | "patch" | "trace"
    )
}

/// The first line holding `key:` or `"key"` as a mapping key.
fn key_line(src: &str, key: &str) -> Option<u32> {
    line_of(src, &format!("\"{key}\"")).or_else(|| {
        src.lines()
            .position(|l| {
                let t = l.trim_start();
                let t = t.strip_prefix(['\'', '"']).unwrap_or(t);
                t.strip_prefix(key)
                    .is_some_and(|r| r.trim_start_matches(['\'', '"']).starts_with(':'))
            })
            .map(|i| i as u32 + 1)
    })
}

impl Contracts {
    fn protos(&self, cx: &Context, f: &mut Fragment, parts: &mut UnitIndex) {
        let mut services = Vec::new();
        for rel in cx.files.ending(".proto") {
            match cx.files.read(rel) {
                Ok(src) => services.extend(parse_proto(rel, &src)),
                Err(e) => f.warn(WarningCode::Refused, &At::new(rel, None), e.to_string()),
            }
        }
        if services.is_empty() {
            return;
        }
        let mut names: Vec<&str> = services.iter().map(|s| s.name.as_str()).collect();
        names.sort();
        names.dedup();
        let patterns: Vec<GrpcPatterns> = names.iter().map(|n| GrpcPatterns::new(n)).collect();
        // Every supported registration or client call contains one of
        // these literals. Skip unrelated lines before trying each service.
        let marker = Regex::new(r"Register|add_|\.addService|New|Stub|new").expect("regex");
        // Service name -> (servers, clients).
        let mut servers: Vec<Vec<Use>> = names.iter().map(|_| Vec::new()).collect();
        let mut clients: Vec<Vec<Use>> = names.iter().map(|_| Vec::new()).collect();
        for rel in cx.files.all() {
            if !CODE_EXTS.iter().any(|e| rel.ends_with(e)) || is_generated(rel) || is_test(rel) {
                continue;
            }
            let Ok(src) = cx.files.read(rel) else {
                continue;
            };
            for (i, line) in src.lines().enumerate() {
                if !line.contains('(')
                    || !marker.is_match(line)
                    || GrpcPatterns::is_definition(line)
                {
                    continue;
                }
                for (k, p) in patterns.iter().enumerate() {
                    if !line.contains(p.name.as_str()) {
                        continue;
                    }
                    let side = if p.server.iter().any(|r| r.is_match(line)) {
                        &mut servers[k]
                    } else if p.client.iter().any(|r| r.is_match(line)) {
                        &mut clients[k]
                    } else {
                        continue;
                    };
                    if let Some(part) = parts.part_of(cx, rel) {
                        side.push(Use {
                            part,
                            at: At::new(rel.as_str(), Some(i as u32 + 1)),
                        });
                    }
                }
            }
        }

        for svc in &services {
            let k = names.binary_search(&svc.name.as_str()).expect("listed");
            let mut serving: Vec<&Unit> = Vec::new();
            for u in &servers[k] {
                if !serving.iter().any(|p| p.id == u.part.id) {
                    serving.push(&u.part);
                }
            }
            let full = match &svc.package {
                Some(p) => format!("{p}.{}", svc.name),
                None => svc.name.clone(),
            };
            if serving.is_empty() {
                f.warn(
                    WarningCode::Inactive,
                    &At::new(&svc.file, Some(svc.line)),
                    format!("gRPC service {full}: no part in this repo registers a server"),
                );
            }
            for (m, line) in &svc.methods {
                let at = At::new(&svc.file, Some(*line));
                let name = format!("{full}/{m}");
                if serving.is_empty() {
                    f.record(
                        RecordKind::EntryPoint,
                        None,
                        name.clone(),
                        Some("gRPC".into()),
                        Vec::new(),
                        Source::Declared,
                        &at,
                    );
                }
                for p in &serving {
                    f.record(
                        RecordKind::EntryPoint,
                        Some(&p.id),
                        name.clone(),
                        Some("gRPC".into()),
                        Vec::new(),
                        Source::Declared,
                        &at,
                    );
                }
            }
            for p in &serving {
                p.add_to(f);
            }
            for c in &clients[k] {
                for s in &serving {
                    if c.part.id == s.id {
                        continue;
                    }
                    c.part.add_to(f);
                    f.edge(&c.part.id, EdgeKind::Calls, &s.id, Source::Inferred, &c.at)
                        .label = Some(format!("gRPC {}", svc.name));
                }
            }
        }
    }

    fn openapi(&self, f: &mut Fragment, rel: &str, src: &str, part: Option<&Unit>) {
        let Ok(doc) = serde_yaml_ng::from_str::<Value>(src) else {
            f.warn(
                WarningCode::Unparsed,
                &At::new(rel, None),
                "OpenAPI document is not valid YAML/JSON",
            );
            return;
        };
        let base = doc
            .get("basePath")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim_end_matches('/');
        let Some(paths) = doc.get("paths").and_then(Value::as_mapping) else {
            return;
        };
        for (path, ops) in paths {
            let Some(path) = path.as_str() else { continue };
            let line = key_line(src, path);
            let Some(ops) = ops.as_mapping() else {
                continue;
            };
            for (method, op) in ops {
                let Some(method) = method.as_str().filter(|m| http_method(m)) else {
                    continue;
                };
                let detail = op
                    .get("operationId")
                    .or_else(|| op.get("summary"))
                    .and_then(Value::as_str)
                    .map(str::to_string);
                f.record(
                    RecordKind::EntryPoint,
                    part.map(|p| &p.id),
                    format!("{} {base}{path}", method.to_ascii_uppercase()),
                    detail,
                    Vec::new(),
                    Source::Declared,
                    &At::new(rel, line),
                );
            }
        }
    }

    fn asyncapi(&self, f: &mut Fragment, rel: &str, src: &str, part: Option<&Unit>) {
        let Ok(doc) = serde_yaml_ng::from_str::<Value>(src) else {
            f.warn(
                WarningCode::Unparsed,
                &At::new(rel, None),
                "AsyncAPI document is not valid YAML/JSON",
            );
            return;
        };
        let Some(channels) = doc.get("channels").and_then(Value::as_mapping) else {
            return;
        };
        let operations = doc.get("operations").and_then(Value::as_mapping);
        for (key, ch) in channels {
            let Some(key) = key.as_str() else { continue };
            let name = ch
                .get("address")
                .and_then(Value::as_str)
                .unwrap_or(key)
                .to_string();
            // v2: publish/subscribe on the channel; v3: operations that ref it.
            let mut actions: Vec<String> = ["publish", "subscribe"]
                .iter()
                .filter(|a| ch.get(**a).is_some())
                .map(|a| a.to_string())
                .collect();
            for (_, op) in operations.into_iter().flatten() {
                let refs = op
                    .get("channel")
                    .and_then(|c| c.get("$ref"))
                    .and_then(Value::as_str)
                    .is_some_and(|r| r.rsplit('/').next() == Some(key));
                if let Some(a) = op.get("action").and_then(Value::as_str).filter(|_| refs)
                    && !actions.iter().any(|x| x == a)
                {
                    actions.push(a.to_string());
                }
            }
            let detail = if actions.is_empty() {
                "asyncapi channel".to_string()
            } else {
                format!("asyncapi channel: {}", actions.join(", "))
            };
            f.record(
                RecordKind::EntryPoint,
                part.map(|p| &p.id),
                name,
                Some(detail),
                Vec::new(),
                Source::Declared,
                &At::new(rel, key_line(src, key)),
            );
        }
    }

    fn graphql(&self, f: &mut Fragment, rel: &str, src: &str, part: Option<&Unit>) {
        // Blank out comments and descriptions, keeping offsets.
        let mut clean = String::with_capacity(src.len());
        let mut in_block = false;
        for line in src.split_inclusive('\n') {
            let mut keep = String::new();
            let mut rest = line;
            loop {
                if in_block {
                    match rest.find("\"\"\"") {
                        Some(i) => {
                            keep.push_str(&" ".repeat(i + 3));
                            rest = &rest[i + 3..];
                            in_block = false;
                        }
                        None => {
                            keep.extend(rest.chars().map(|c| if c == '\n' { '\n' } else { ' ' }));
                            break;
                        }
                    }
                } else {
                    let tq = rest.find("\"\"\"");
                    let hash = rest.find('#');
                    match (tq, hash) {
                        (Some(i), h) if h.is_none_or(|h| i < h) => {
                            keep.push_str(&rest[..i]);
                            keep.push_str("   ");
                            rest = &rest[i + 3..];
                            in_block = true;
                        }
                        (_, Some(h)) => {
                            keep.push_str(&rest[..h]);
                            keep.extend(
                                rest[h..]
                                    .chars()
                                    .map(|c| if c == '\n' { '\n' } else { ' ' }),
                            );
                            break;
                        }
                        _ => {
                            keep.push_str(rest);
                            break;
                        }
                    }
                }
            }
            clean.push_str(&keep);
        }

        let mut roots = [
            ("Query".to_string(), "query"),
            ("Mutation".to_string(), "mutation"),
            ("Subscription".to_string(), "subscription"),
        ];
        let schema = Regex::new(r"\bschema\s*\{([^}]*)\}").expect("regex");
        let op = Regex::new(r"\b(query|mutation|subscription)\s*:\s*(\w+)").expect("regex");
        if let Some(c) = schema.captures(&clean) {
            for o in op.captures_iter(&c[1]) {
                if let Some(r) = roots.iter_mut().find(|r| r.1 == &o[1]) {
                    r.0 = o[2].to_string();
                }
            }
        }
        let ty = Regex::new(r"\b(?:extend\s+)?type\s+(\w+)[^{]*\{").expect("regex");
        let field = Regex::new(r"^\s*(\w+)\s*[(:]").expect("regex");
        for c in ty.captures_iter(&clean) {
            let Some((root, op)) = roots.iter().find(|r| r.0 == c[1]) else {
                continue;
            };
            let open = c.get(0).expect("match").end() - 1;
            let body = block(&clean, open);
            let mut parens = 0i32;
            let mut offset = open + 1;
            for line in body.split_inclusive('\n') {
                if parens == 0
                    && let Some(m) = field.captures(line)
                {
                    f.record(
                        RecordKind::EntryPoint,
                        part.map(|p| &p.id),
                        format!("{root}.{}", &m[1]),
                        Some(format!("graphql {op}")),
                        Vec::new(),
                        Source::Declared,
                        &At::new(rel, Some(line_at(&clean, offset))),
                    );
                }
                parens += line.matches('(').count() as i32 - line.matches(')').count() as i32;
                offset += line.len();
            }
        }
    }
}

impl Extractor for Contracts {
    fn name(&self) -> &'static str {
        "contracts"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let mut parts = UnitIndex::default();
        self.protos(cx, &mut f, &mut parts);

        let top_key =
            Regex::new(r#"(?m)^["']?(openapi|swagger|asyncapi)["']?\s*:"#).expect("regex");
        let json_key = Regex::new(r#""(openapi|swagger|asyncapi)"\s*:"#).expect("regex");
        for rel in cx.files.all() {
            let rel = rel.as_str();
            let yaml = rel.ends_with(".yaml") || rel.ends_with(".yml");
            let json = rel.ends_with(".json");
            let gql = [".graphql", ".gql", ".graphqls"]
                .iter()
                .any(|e| rel.ends_with(e));
            if !(yaml || json || gql) || rel.rsplit('/').next() == Some("package.json") {
                continue;
            }
            let Ok(src) = cx.files.read(rel) else {
                continue;
            };
            if gql {
                let part = parts.part_of(cx, rel);
                self.graphql(&mut f, rel, &src, part.as_ref());
                continue;
            }
            let head: String = src.chars().take(4096).collect();
            let found = if yaml {
                top_key.captures(&head)
            } else {
                json_key.captures(&head)
            };
            let Some(kind) = found.map(|c| c[1].to_string()) else {
                continue;
            };
            let part = parts.part_of(cx, rel);
            if kind == "asyncapi" {
                self.asyncapi(&mut f, rel, &src, part.as_ref());
            } else {
                self.openapi(&mut f, rel, &src, part.as_ref());
            }
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx(files: &[(&str, &str)]) -> (tempfile::TempDir, Context) {
        let tmp = tempfile::tempdir().unwrap();
        for (p, s) in files {
            let f = tmp.path().join(p);
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, s).unwrap();
        }
        let cx = Context::scan(tmp.path(), None, &[]).unwrap();
        (tmp, cx)
    }

    fn records(f: &Fragment) -> Vec<String> {
        let mut v: Vec<String> = f
            .records
            .iter()
            .map(|r| {
                format!(
                    "{} {} @{}",
                    r.part.as_ref().map(|p| p.as_str()).unwrap_or("-"),
                    r.name,
                    r.evidence.line.unwrap_or(0)
                )
            })
            .collect();
        v.sort();
        v
    }

    #[test]
    fn grpc_servers_and_clients() {
        let (_t, cx) = cx(&[
            (
                "proto/users.proto",
                "syntax = \"proto3\";\npackage acme.users.v1;\n// service Fake {\nservice UserService {\n  rpc GetUser(Req) returns (User);\n  /* rpc Old(Req) returns (User); */\n  rpc ListUsers(Req) returns (stream User);\n}\nservice Dead { rpc Ping(Req) returns (Req); }\n",
            ),
            ("users/go.mod", "module example.com/acme/users\n"),
            ("users/Dockerfile", "FROM golang\n"),
            (
                "users/main.go",
                "package main\nfunc main() {\n\tpb.RegisterUserServiceServer(g, &server{})\n}\n",
            ),
            (
                "users/pb/users_grpc.pb.go",
                "func NewUserServiceClient(cc grpc.ClientConnInterface) UserServiceClient {}\nfunc RegisterUserServiceServer(s grpc.ServiceRegistrar) {}\n",
            ),
            ("web/package.json", r#"{"name": "@acme/web"}"#),
            (
                "web/src/clients.ts",
                "const users = new (load(\"users.proto\").acme.users.v1.UserService)(\n  addr, creds);\nconst dead = new pkg.Dead(addr, creds);\n",
            ),
            ("jobs/Dockerfile", "FROM python:3.12\n"),
            (
                "jobs/run.py",
                "stub = users_pb2_grpc.UserServiceStub(channel)\n",
            ),
            (
                "jobs/test_run.py",
                "stub = other_pb2_grpc.DeadStub(channel)\n",
            ),
        ]);
        let f = Contracts.extract(&cx).unwrap();
        let mut edges: Vec<String> = f
            .graph
            .edges
            .iter()
            .map(|e| {
                format!(
                    "{} -{}-> {} @{}:{}",
                    e.from,
                    e.kind,
                    e.to,
                    e.provenance[0].evidence[0].file,
                    e.provenance[0].evidence[0].line.unwrap()
                )
            })
            .collect();
        edges.sort();
        assert_eq!(edges.len(), 2, "{edges:?}");
        assert_eq!(
            edges[0],
            "svc:acme-web -calls-> svc:users @web/src/clients.ts:1"
        );
        assert!(
            edges[1].ends_with("-calls-> svc:users @jobs/run.py:1"),
            "{edges:?}"
        );
        assert_eq!(f.graph.edges[0].provenance[0].source, Source::Inferred);
        assert_eq!(
            records(&f),
            [
                "- acme.users.v1.Dead/Ping @9",
                "svc:users acme.users.v1.UserService/GetUser @5",
                "svc:users acme.users.v1.UserService/ListUsers @7",
            ]
        );
        assert_eq!(f.warnings.len(), 1);
        assert_eq!(f.warnings[0].code, WarningCode::Inactive);
        let mut g = f.graph.clone();
        g.canonicalize();
        g.validate().unwrap();
    }

    #[test]
    fn openapi_graphql_asyncapi() {
        let (_t, cx) = cx(&[
            ("api/package.json", r#"{"name": "api"}"#),
            (
                "api/openapi.yaml",
                "openapi: 3.0.3\ninfo: {title: T, version: '1'}\npaths:\n  /users/{id}:\n    get:\n      operationId: getUser\n    parameters: []\n  /users:\n    post:\n      summary: Create\n",
            ),
            (
                "legacy/swagger.json",
                "{\n  \"swagger\": \"2.0\",\n  \"basePath\": \"/v1\",\n  \"paths\": {\n    \"/ping\": {\"get\": {}}\n  }\n}\n",
            ),
            (
                "api/schema.graphql",
                "\"\"\"\ntype Query { fake: Int }\n\"\"\"\nschema { query: Root mutation: Mutation }\ntype Root {\n  # comment: x\n  products(\n    first: Int\n  ): [Product!]!\n  product(id: ID!): Product\n}\nextend type Mutation {\n  addItem(id: ID!): Boolean\n}\ntype Product { id: ID! }\n",
            ),
            (
                "events/asyncapi.yaml",
                "asyncapi: 2.6.0\nchannels:\n  orders.placed:\n    publish: {}\n  orders.shipped:\n    subscribe: {}\n",
            ),
        ]);
        let f = Contracts.extract(&cx).unwrap();
        assert_eq!(
            records(&f),
            [
                "- GET /v1/ping @5",
                "- orders.placed @3",
                "- orders.shipped @5",
                "svc:api GET /users/{id} @4",
                "svc:api Mutation.addItem @13",
                "svc:api POST /users @8",
                "svc:api Root.product @10",
                "svc:api Root.products @7",
            ]
        );
        assert!(f.graph.nodes.is_empty());
        assert!(f.warnings.is_empty());
    }
}
