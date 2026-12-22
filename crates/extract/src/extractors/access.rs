//! What code does to backing services (E3.2's input).
//!
//! Each live source file of a code unit is scanned with line-level regexes
//! for operations on a backing service. Every hit becomes an `access`
//! record: a verb, a technology and, when the code names it, the env var or
//! literal that picks the target (`Bucket=LABELS_BUCKET`,
//! `storage.from("avatars")`). The linker resolves the target and draws
//! the edge; this extractor never guesses which part is meant.
//!
//! | Technology | Reads / consumes | Writes / publishes |
//! |---|---|---|
//! | `sql` | `"SELECT ... FROM` strings, Prisma `find*` | `INSERT INTO`, `UPDATE x SET`, `DELETE FROM`, Prisma `create/update/upsert/delete` |
//! | `supabase-db` | `.from("t").select()` | `.insert/.update/.upsert/.delete` |
//! | `supabase-storage` | `storage.from("b").download/getPublicUrl/list` | `.upload/.update/.remove/.move/.copy` |
//! | `redis` | `get`, `hgetall`, ... on a Redis client | `set`, `hset`, `del`, `expire`, ...; session stores do both |
//! | `s3`, `gcs` | `get_object`, `GetObjectCommand`, `download_*` | `put_object`, `PutObjectCommand`, `upload_from_*` |
//! | `sqs`, `nats`, `kafka`, `pubsub`, `rabbitmq` | receive, subscribe, consume | send, publish, produce |
//!
//! Also:
//! - `calls` with technology `function`: `functions.invoke("name")`.
//! - `calls` with technology `supabase-auth`: `supabase.auth.*`.
//! - HTTP requests that use an endpoint variable directly or through a
//!   local name, and WebSocket constructors with a direct URL variable.
//!   The variable name becomes `via`.
//! - `receives` with a vendor as technology: webhook signature checks
//!   (`stripe.webhooks.constructEvent`, Twilio's `RequestValidator`), so
//!   the linker can draw the vendor calling in rather than being called.
//! - Deno-style `npm:`/`jsr:` imports of a registry vendor: a `calls` edge,
//!   like the manifest scanner draws for `package.json`.
//!
//! Test, mock and fixture files, dead code (see the manifest scanner) and
//! `scripts/`, `seeds/` and `migrations/` directories are skipped.
//!
//! Loopback HTTP clients and listeners are paired by literal port. Local
//! gRPC clients and registered Rust services are paired by service name.
//! A Tauri invocation with a matching native command marks an in-process
//! adapter. The linker retains both locations and asks for review when
//! the handler is missing or ambiguous. Dynamic endpoints may be missed.
//!
//! An explicit SQLite open and SQL in the same file identify device state
//! per owner. References to a recognised full-text table address a separate
//! derived index. SQL mentioning a pending or outbox table can label the
//! operation. A Cloud Tasks create call can support `publishes` to a queue.
//! These matches cannot verify commit, delivery, consumption or display.
//!
//! A request to a recognised provider host has `basis = request`. A signature
//! check has `basis = webhook` and points from provider to handler. A Deno
//! import alone has `basis = import`. The provider's category supplies
//! `purpose` where available. Literal request paths and queries are discarded.

use crate::extractors::env::CODE_READ;
use crate::extractors::manifests::UnitSources;
use crate::registry::{Ecosystem, Registry, Role};
use crate::unit::{Unit, units};
use crate::{At, Context, ExtractError, Extractor, Fragment, RecordKind, line_at};
use regex::Regex;
use rosetta_ir::{EdgeKind, Id, Kind, Source};
use std::collections::BTreeMap;
use std::sync::LazyLock;

mod posts;
pub use posts::{PostAction, post_actions};
mod transport;

pub struct Access;

const SKIP_SEGMENTS: &[&str] = &["scripts", "seeds", "seed", "migrations"];

fn re(s: &str) -> Regex {
    Regex::new(s).expect("valid regex")
}

static SQLITE_OPEN: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(?:sqlite3\.connect|rusqlite::Connection::open|Sqlite(?:Connection|Pool)::connect|DatabaseSync)\(",
    )
});
static SQLITE_FTS: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\bcreate\s+virtual\s+table\s+(?:if\s+not\s+exists\s+)?([a-z_]\w*)\s+using\s+fts[345]\b",
    )
});
static SQL_READ: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?is)["'`]\s*(?:with\s+\w+\s+as\s*\(\s*)?select\s[^"'`;]{0,400}?\bfrom\s+[a-z_"]"#)
});
static SQL_WRITE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?is)["'`]\s*(?:insert\s+into|update\s+[a-z_][\w."]*\s+set|delete\s+from|merge\s+into)\s"#,
    )
});
static PRISMA: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bprisma\.\w+\.(find\w*|count|aggregate|groupBy|create\w*|update\w*|upsert|delete\w*)\(")
});
static SB_TABLE: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"\.from\(\s*["'`]([\w.-]+)["'`]\s*\)\s*\.(select|insert|update|upsert|delete)\b"#)
});
static SB_STORAGE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"storage\s*\.from\(\s*["'`]([\w.-]+)["'`]\s*\)\s*\.(upload|update|remove|move|copy|download|getPublicUrl|list)\b"#,
    )
});
static SB_INVOKE: LazyLock<Regex> =
    LazyLock::new(|| re(r#"functions\.invoke\(\s*["'`]([\w-]+)["'`]"#));
static SB_AUTH: LazyLock<Regex> = LazyLock::new(|| re(r"\.auth\.(?:admin\.)?\w+\("));
static REDIS_CLIENT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?m)\b(\w+)\s*(?::\s*[\w.\[\]<>]+\s*)?:?=\s*(?:await\s+)?(?:new\s+)?(?:redis\.(?:asyncio\.)?(?:Strict)?Redis(?:\.from_url)?|aioredis\.from_url|Redis(?:\.from_url)?|redis\.NewClient|redis\.NewClusterClient|createClient|createCluster)\s*\(",
    )
});
static PIPELINE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(\w+)\s*:?=\s*(\w+)\.(?:pipeline|Pipeline|TxPipeline|multi)\("));
static REDIS_SESSION: LazyLock<Regex> =
    LazyLock::new(|| re(r"connect-redis|\bRedisStore\b|SESSION_ENGINE.*redis"));
const REDIS_READS: &[&str] = &[
    "get",
    "mget",
    "hget",
    "hgetall",
    "hmget",
    "hkeys",
    "hvals",
    "hlen",
    "hexists",
    "exists",
    "ttl",
    "pttl",
    "smembers",
    "sismember",
    "scard",
    "lrange",
    "llen",
    "lindex",
    "zrange",
    "zrangebyscore",
    "zrevrange",
    "zscore",
    "zcard",
    "scan",
    "sscan",
    "hscan",
    "zscan",
    "keys",
    "xread",
    "xrange",
    "getex",
];
const REDIS_WRITES: &[&str] = &[
    "set",
    "setex",
    "psetex",
    "setnx",
    "mset",
    "msetnx",
    "hset",
    "hmset",
    "hsetnx",
    "hincrby",
    "hincrbyfloat",
    "incr",
    "incrby",
    "decr",
    "decrby",
    "del",
    "delete",
    "unlink",
    "expire",
    "pexpire",
    "expireat",
    "persist",
    "lpush",
    "rpush",
    "lpop",
    "rpop",
    "lrem",
    "ltrim",
    "sadd",
    "srem",
    "spop",
    "zadd",
    "zrem",
    "zincrby",
    "hdel",
    "getdel",
    "rename",
    "xadd",
    "append",
];
static S3_WRITE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\.(?:put_object|upload_file|upload_fileobj|copy_object|delete_object|delete_objects)\(|\b(?:Put|Copy|Delete)Objects?Command\b|\.(?:PutObject|DeleteObject)(?:WithContext)?\(",
    )
});
static S3_READ: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\.(?:get_object|download_file|download_fileobj|head_object|list_objects(?:_v2)?)\(|\b(?:Get|Head)ObjectCommand\b|\bListObjects(?:V2)?Command\b|\.GetObject(?:WithContext)?\(",
    )
});
static GCS_WRITE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.upload_from_(?:string|filename|file)\("));
static GCS_READ: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.download_(?:as_\w+|to_filename|to_file)\("));
static SQS_SEND: LazyLock<Regex> = LazyLock::new(|| {
    re(r"(?i)\.send_?message(?:_?batch)?(?:withcontext)?\(|\bSendMessage(?:Batch)?Command\b")
});
static SQS_RECEIVE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\.receive_?message(?:withcontext)?\(|\bReceiveMessageCommand\b"));
static NATS_PUB: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.(?:publish|Publish|PublishMsg|PublishAsync)\("));
static NATS_SUB: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\.(?:subscribe|Subscribe|QueueSubscribe|QueueSubscribeSync|SubscribeSync|ChanSubscribe|pull_subscribe|PullSubscribe)\(",
    )
});
static KAFKA_PUB: LazyLock<Regex> = LazyLock::new(|| {
    re(r"\bproducer\.(?:send|produce|send_and_wait)\(|\.Produce\(|\.WriteMessages\(")
});
static KAFKA_SUB: LazyLock<Regex> =
    LazyLock::new(|| re(r"\bconsumer\.(?:subscribe|run|poll)\(|\.ReadMessage\(|\.FetchMessage\("));
static AMQP_PUB: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.basic_publish\(|\.sendToQueue\(|\.PublishWithContext\("));
static AMQP_SUB: LazyLock<Regex> =
    LazyLock::new(|| re(r"\.basic_consume\(|\.consume\(|\.Consume\("));
static PUBSUB_PUB: LazyLock<Regex> = LazyLock::new(|| re(r"\.publish(?:_message)?\("));
static PUBSUB_SUB: LazyLock<Regex> =
    LazyLock::new(|| re(r#"\.subscribe\(|\.on\(\s*["']message["']"#));
/// The env var (or ALL_CAPS constant) named by a `Bucket=`/`QueueUrl=` argument.
static TARGET_ARG: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r#"(?:Bucket|QueueUrl|bucket|queueUrl|QueueURL)\s*[=:]\s*(?:os\.environ(?:\.get)?\s*[\[(]\s*["']([A-Z][A-Z0-9_]*)|process\.env\.([A-Z][A-Z0-9_]*)|(?:aws\.String\()?([A-Z][A-Z0-9_]+)\b)"#,
    )
});
static SUBJECT_ARG: LazyLock<Regex> = LazyLock::new(|| re(r#"^\s*["'`]([\w.>*-]+)["'`]"#));
static HTTP_CLIENT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\bfetch\(|\baxios\b|\bhttpx\b|\brequests\.|\bgot\(|\bky\.|\bhttp\.(?:Get|Post|NewRequest)|\breqwest::|\baiohttp\b|\burllib\.request",
    )
});
static URL_VAR: LazyLock<Regex> =
    LazyLock::new(|| re(r"_(?:URL|URI|BASE_URL|ENDPOINT|HOST|ADDR|ADDRESS)$"));
/// URL vars that never name a service this code calls.
const NOT_A_CALLEE: &[&str] = &[
    "DATABASE",
    "DB_",
    "REDIS",
    "NATS",
    "QUEUE",
    "SQS",
    "AWS_",
    "KAFKA",
    "AMQP",
    "RABBIT",
    "CALLBACK",
    "REDIRECT",
    "WEBHOOK",
    "ORIGIN",
    "CORS",
    "SITE_URL",
    "APP_URL",
    "PUBLIC_URL",
    "SUPABASE",
    "SENTRY",
    "OTEL",
    "OTLP",
    "TRACE",
    "MONGO",
    "POSTGRES",
    "MYSQL",
    "ELASTIC",
];
static DENO_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    re(r#"(?m)from\s+["'](?:npm|jsr):(@?[\w.-]+(?:/[\w.-]+)?)(?:@[^"'/]*)?(?:/[^"']*)?["']"#)
});
/// Webhook signature checks, by vendor.
static WEBHOOKS: LazyLock<Vec<(&'static str, Regex)>> = LazyLock::new(|| {
    vec![
        (
            "stripe",
            re(
                r"webhooks\.constructEvent(?:Async)?\(|Webhook\.construct_event\(|webhook\.ConstructEvent\(",
            ),
        ),
        (
            "twilio",
            re(r"\bRequestValidator\b|\bvalidateRequest(?:WithBody)?\(|\btwilio\.webhook\("),
        ),
        ("github", re(r"@octokit/webhooks|X-Hub-Signature")),
        ("slack", re(r"\bSignatureVerifier\b|X-Slack-Signature")),
        ("shopify", re(r"X-Shopify-Hmac")),
    ]
});

/// One thing a file does.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Hit {
    verb: &'static str,
    tech: String,
    via: Option<String>,
}

fn prefix(s: &str, bytes: usize) -> &str {
    let mut end = s.len().min(bytes);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn arg_var(src: &str, from: usize) -> Option<String> {
    let window = prefix(&src[from..], 300);
    let end = window
        .find(['\n', ')'])
        .map(|e| e.max(1))
        .unwrap_or(window.len());
    let window = prefix(window, end + 120);
    TARGET_ARG.captures(window).and_then(|c| {
        c.iter()
            .skip(1)
            .flatten()
            .next()
            .map(|m| m.as_str().to_string())
    })
}

fn subject_after(src: &str, end: usize) -> Option<String> {
    SUBJECT_ARG
        .captures(prefix(&src[end..], 120))
        .map(|c| c[1].to_string())
}

/// A URL read has to feed a request, directly or as a named base.
/// A form, socket and request can live side by side in one module.
fn http_argument(src: &str, offset: usize) -> bool {
    let before = src[..offset].rsplit([';', '\n']).next().unwrap_or_default();
    if before.trim_start().starts_with(['#', '*']) || before.contains("//") {
        return false;
    }
    if HTTP_CLIENT.is_match(before) {
        return true;
    }
    let Some((lhs, _)) = before.rsplit_once('=') else {
        return false;
    };
    let Some(name) = lhs.split_whitespace().next_back() else {
        return false;
    };
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    HTTP_CLIENT.find_iter(src).any(|call| {
        let args = src[call.end()..]
            .split([';', ',', ')'])
            .next()
            .unwrap_or_default();
        args.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|s| s == name)
    })
}

/// Scan one file. `redis` holds the unit's Redis client names.
fn scan(src: &str, redis: &[String]) -> Vec<(Hit, usize)> {
    let mut out: Vec<(Hit, usize)> = Vec::new();
    let mut hit = |verb: &'static str, tech: &str, via: Option<String>, pos: usize| {
        out.push((
            Hit {
                verb,
                tech: tech.to_string(),
                via,
            },
            pos,
        ));
    };
    let lower = src.to_ascii_lowercase();

    // Bind SQL to a device only with executable open evidence. Do not
    // attribute its reads/writes to a remote SQL store on uniqueness alone.
    let sqlite =
        SQLITE_OPEN.is_match(src) && !lower.contains("postgres") && !lower.contains("pgpool");
    let index = sqlite.then(|| SQLITE_FTS.captures(src)).flatten();
    for (pattern, verb) in [(&SQL_READ, "reads"), (&SQL_WRITE, "writes")] {
        for m in pattern.find_iter(src) {
            let statement = src[m.start()..]
                .trim_start_matches(['"', '\'', '`'])
                .split(['"', '\'', '`', ';'])
                .next()
                .unwrap_or_default();
            let tech = if !sqlite {
                "sql"
            } else if index.as_ref().is_some_and(|c| {
                statement
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .any(|word| word.eq_ignore_ascii_case(&c[1]))
            }) {
                "sqlite-index"
            } else {
                "sqlite"
            };
            let via = statement
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .find_map(|word| {
                    if word.eq_ignore_ascii_case("outbox") || word.ends_with("_outbox") {
                        Some("outbox".to_owned())
                    } else if word.starts_with("pending_") {
                        Some("pending".to_owned())
                    } else {
                        None
                    }
                });
            hit(verb, tech, via, m.start());
        }
    }
    if lower.contains("cloudtasks") || lower.contains("cloud_tasks") {
        static TASK: LazyLock<Regex> =
            LazyLock::new(|| re(r"\.(?:createTask|create_task|CreateTask)\("));
        for m in TASK.find_iter(src) {
            hit("publishes", "cloud-tasks", None, m.start());
        }
    }
    for c in PRISMA.captures_iter(src) {
        let op = &c[1];
        let verb = if op.starts_with("find") || ["count", "aggregate", "groupBy"].contains(&op) {
            "reads"
        } else {
            "writes"
        };
        hit(verb, "sql", None, c.get(0).expect("match").start());
    }

    if lower.contains("supabase") {
        for c in SB_TABLE.captures_iter(src) {
            let start = c.get(0).expect("match").start();
            let mut begin = start.saturating_sub(40);
            while !src.is_char_boundary(begin) {
                begin += 1;
            }
            let before = &src[begin..start];
            if before.contains("storage") {
                continue;
            }
            let verb = if &c[2] == "select" { "reads" } else { "writes" };
            hit(verb, "supabase-db", None, start);
        }
        for c in SB_STORAGE.captures_iter(src) {
            let verb = match &c[2] {
                "upload" | "update" | "remove" | "move" | "copy" => "writes",
                _ => "reads",
            };
            hit(
                verb,
                "supabase-storage",
                Some(c[1].to_string()),
                c.get(0).expect("match").start(),
            );
        }
        for c in SB_INVOKE.captures_iter(src) {
            hit(
                "calls",
                "function",
                Some(c[1].to_string()),
                c.get(0).expect("match").start(),
            );
        }
        for m in SB_AUTH.find_iter(src) {
            hit("calls", "supabase-auth", None, m.start());
        }
    }

    if lower.contains("redis") || !redis.is_empty() {
        if REDIS_SESSION.is_match(src) {
            let pos = REDIS_SESSION.find(src).expect("match").start();
            hit("reads", "redis", None, pos);
            hit("writes", "redis", None, pos);
        }
        for c in redis {
            if !src.contains(c) {
                continue;
            }
            let op_re = Regex::new(&format!(r"\b{}\.(\w+)\(", regex::escape(c))).expect("valid");
            for m in op_re.captures_iter(src) {
                let op = m[1].to_ascii_lowercase();
                let pos = m.get(0).expect("match").start();
                if REDIS_READS.contains(&op.as_str()) {
                    hit("reads", "redis", None, pos);
                } else if REDIS_WRITES.contains(&op.as_str()) {
                    hit("writes", "redis", None, pos);
                }
            }
        }
    }

    if lower.contains("s3") {
        for m in S3_WRITE.find_iter(src) {
            hit("writes", "s3", arg_var(src, m.end()), m.start());
        }
        for m in S3_READ.find_iter(src) {
            hit("reads", "s3", arg_var(src, m.end()), m.start());
        }
    }
    if lower.contains("google.cloud") || lower.contains("@google-cloud/storage") {
        for m in GCS_WRITE.find_iter(src) {
            hit("writes", "gcs", None, m.start());
        }
        for m in GCS_READ.find_iter(src) {
            hit("reads", "gcs", None, m.start());
        }
    }
    if lower.contains("sqs") {
        for m in SQS_SEND.find_iter(src) {
            hit("publishes", "sqs", arg_var(src, m.end()), m.start());
        }
        for m in SQS_RECEIVE.find_iter(src) {
            hit("consumes", "sqs", arg_var(src, m.end()), m.start());
        }
    }
    let brokers: [(&str, bool, &LazyLock<Regex>, &LazyLock<Regex>); 4] = [
        ("nats", lower.contains("nats"), &NATS_PUB, &NATS_SUB),
        ("kafka", lower.contains("kafka"), &KAFKA_PUB, &KAFKA_SUB),
        (
            "rabbitmq",
            lower.contains("amqp") || lower.contains("pika"),
            &AMQP_PUB,
            &AMQP_SUB,
        ),
        (
            "pubsub",
            lower.contains("google.cloud import pubsub") || lower.contains("@google-cloud/pubsub"),
            &PUBSUB_PUB,
            &PUBSUB_SUB,
        ),
    ];
    for (tech, present, publish, subscribe) in brokers {
        if !present {
            continue;
        }
        for m in publish.find_iter(src) {
            hit("publishes", tech, subject_after(src, m.end()), m.start());
        }
        for m in subscribe.find_iter(src) {
            hit("consumes", tech, subject_after(src, m.end()), m.start());
        }
    }

    if HTTP_CLIENT.is_match(src) {
        let reg = Registry::get();
        for c in CODE_READ.captures_iter(src) {
            let Some(m) = c.iter().skip(1).flatten().next() else {
                continue;
            };
            let var = m.as_str();
            if URL_VAR.is_match(var)
                && !NOT_A_CALLEE.iter().any(|n| var.contains(n))
                && reg.for_env(var).is_none()
                && http_argument(src, m.start())
            {
                hit("calls", "http", Some(var.to_string()), m.start());
            }
        }
    }

    for (vendor, re) in WEBHOOKS.iter() {
        if let Some(m) = re.find(src) {
            hit("receives", vendor, None, m.start());
        }
    }
    out
}

impl Extractor for Access {
    fn name(&self) -> &'static str {
        "access"
    }

    fn extract(&self, cx: &Context) -> Result<Fragment, ExtractError> {
        let mut f = cx.fragment(self.name());
        let reg = Registry::get();
        let mut all = units(cx);
        let mut posts = posts::Posts::default();
        let dirs: Vec<String> = all.iter().map(|u| u.dir.clone()).collect();
        // Files no unit owns (a Lambda with only `requirements.txt`) are
        // scanned too, with no part: the linker places them by path.
        let orphan = !dirs.iter().any(String::is_empty);
        if orphan {
            all.push(Unit {
                id: Id::from_name(rosetta_ir::Family::Svc, "repo").expect("ok"),
                kind: Kind::Service,
                name: String::new(),
                dir: String::new(),
                declared: None,
                file: String::new(),
                line: None,
                fingerprint: rosetta_ir::Fingerprint::of(""),
            });
        }
        for unit in &all {
            let pseudo = orphan && unit.dir.is_empty();
            let part = (!pseudo).then_some(&unit.id);
            let sources = UnitSources::load(cx, unit, &dirs);
            let live: Vec<&(String, String)> = sources
                .files()
                .iter()
                .filter(|(rel, _)| !sources.is_dead(unit, rel))
                .filter(|(rel, _)| {
                    let r = rel.strip_prefix(&format!("{}/", unit.dir)).unwrap_or(rel);
                    !r.split('/').any(|s| SKIP_SEGMENTS.contains(&s))
                })
                .collect();
            // Redis clients are often made in one file and used in another.
            let mut redis: Vec<String> = Vec::new();
            for (_, src) in &live {
                if !src.to_ascii_lowercase().contains("redis") {
                    continue;
                }
                for c in REDIS_CLIENT.captures_iter(src) {
                    redis.push(c[1].to_string());
                }
            }
            if !redis.is_empty() {
                for (_, src) in &live {
                    for c in PIPELINE.captures_iter(src) {
                        if redis.contains(&c[2].to_string()) {
                            redis.push(c[1].to_string());
                        }
                    }
                }
            }
            redis.sort();
            redis.dedup();

            for (rel, src) in &live {
                if let Some(id) = part {
                    transport::scan(&mut f, id, rel, src);
                    posts.scan(unit, rel, src);
                }
                let mut seen: BTreeMap<Hit, usize> = BTreeMap::new();
                for (h, pos) in scan(src, &redis) {
                    seen.entry(h).or_insert(pos);
                }
                for (h, pos) in seen {
                    let at = At::new(rel, Some(line_at(src, pos)));
                    f.access(part, h.verb, &h.tech, h.via, &at);
                }
                // Deno-style vendor imports.
                for c in DENO_IMPORT.captures_iter(src) {
                    let Some(s) = reg
                        .for_package(Ecosystem::Npm, &c[1])
                        .filter(|s| s.role == Role::Vendor)
                    else {
                        continue;
                    };
                    let at = At::new(rel, Some(line_at(src, c.get(0).expect("m").start())));
                    let kind = s.kind.unwrap_or(Kind::External);
                    let Some(ext) = Id::from_name(kind.family(), &s.id) else {
                        continue;
                    };
                    if pseudo {
                        continue;
                    }
                    unit.stub_in(&mut f);
                    f.node(ext.clone(), kind, &s.name, Source::Inferred, &at)
                        .attrs
                        .insert("category".into(), s.category.clone());
                    let edge = f.edge(&unit.id, EdgeKind::Calls, &ext, Source::Inferred, &at);
                    edge.attrs.insert("basis".into(), "import");
                    edge.attrs.insert("purpose".into(), s.category.clone());
                }
            }
        }
        posts.link(&mut f);
        Ok(f)
    }
}

impl Fragment {
    /// Record an access: `part` `verb`s something of technology `tech`.
    pub fn access(
        &mut self,
        part: Option<&Id>,
        verb: &str,
        tech: &str,
        via: Option<String>,
        at: &At,
    ) {
        self.record(
            RecordKind::Access,
            part,
            verb,
            Some(tech.to_string()),
            Vec::new(),
            Source::Inferred,
            at,
        );
        if let Some(r) = self.records.last_mut() {
            r.via = via;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hits(src: &str, redis: &[&str]) -> Vec<String> {
        let redis: Vec<String> = redis.iter().map(|s| s.to_string()).collect();
        let mut v: Vec<String> = scan(src, &redis)
            .into_iter()
            .map(|(h, _)| match h.via {
                Some(v) => format!("{} {} {v}", h.verb, h.tech),
                None => format!("{} {}", h.verb, h.tech),
            })
            .collect();
        v.sort();
        v.dedup();
        v
    }

    #[test]
    fn sql_strings_and_orms() {
        let py = r#"
conn.execute("select id from shipments where id = %s", (x,))
conn.execute("""INSERT INTO deliveries (a) VALUES (%s)""", (a,))
print("Please select a plan from the list")
"#;
        assert_eq!(hits(py, &[]), ["reads sql", "writes sql"]);
        let go = "rows, err := s.pool.Query(ctx,\n\t\t`SELECT id FROM products`)";
        assert_eq!(hits(go, &[]), ["reads sql"]);
        assert_eq!(
            hits(
                "await prisma.user.findMany(); await prisma.post.create({})",
                &[]
            ),
            ["reads sql", "writes sql"]
        );
    }

    #[test]
    fn supabase_tables_buckets_functions_and_auth() {
        let ts = r#"
import { createClient } from "@supabase/supabase-js";
const { data } = await supabase
    .from("profiles")
    .select("*");
await supabase.storage.from("avatars").upload(path, file);
await supabase.from("profiles").update({ a }).eq("id", id);
supabase.storage.from("avatars").getPublicUrl(p);
await supabaseAdmin.functions.invoke("weekly-digest", {});
await supabase.auth.admin.getUserById(id);
"#;
        assert_eq!(
            hits(ts, &[]),
            [
                "calls function weekly-digest",
                "calls supabase-auth",
                "reads supabase-db",
                "reads supabase-storage avatars",
                "writes supabase-db",
                "writes supabase-storage avatars",
            ]
        );
    }

    #[test]
    fn redis_ops_only_on_redis_clients() {
        let py = "import redis\ncache = redis.Redis.from_url(os.environ['REDIS_URL'])\n";
        let mut redis = Vec::new();
        for c in REDIS_CLIENT.captures_iter(py) {
            redis.push(c[1].to_string());
        }
        assert_eq!(redis, ["cache"]);
        let used = "x = cache.get(k)\ncache.setex(k, 60, v)\nheaders.get('a')\nd.set(1)\n";
        assert_eq!(hits(used, &["cache"]), ["reads redis", "writes redis"]);
        assert_eq!(
            hits("import RedisStore from 'connect-redis';", &[]),
            ["reads redis", "writes redis"]
        );
    }

    #[test]
    fn queues_buckets_and_their_names() {
        let py = r#"
s3 = boto3.client("s3")
sqs = boto3.client("sqs")
s3.put_object(Bucket=LABELS_BUCKET, Key=k, Body=b)
sqs.send_message(QueueUrl=os.environ["EVENTS_QUEUE_URL"], MessageBody=m)
resp = sqs.receive_message(QueueUrl=QUEUE_URL, MaxNumberOfMessages=10)
"#;
        assert_eq!(
            hits(py, &[]),
            [
                "consumes sqs QUEUE_URL",
                "publishes sqs EVENTS_QUEUE_URL",
                "writes s3 LABELS_BUCKET",
            ]
        );
        let go = "import \"github.com/nats-io/nats.go\"\n_, err = p.js.Publish(SubjectOrderPlaced, body)\n";
        assert_eq!(hits(go, &[]), ["publishes nats"]);
        let py = "import nats\nsub = await js.pull_subscribe(\"orders.placed\", durable=\"f\")\n";
        assert_eq!(hits(py, &[]), ["consumes nats orders.placed"]);
    }

    #[test]
    fn http_calls_through_url_env_vars_and_webhooks() {
        let ts = "const BASE = process.env.NEXT_PUBLIC_API_URL;\nconst r = await fetch(`${BASE}/x`);\nconst cb = process.env.STATUS_CALLBACK_URL;\n";
        assert_eq!(hits(ts, &[]), ["calls http NEXT_PUBLIC_API_URL"]);
        let ts = "event = stripe.webhooks.constructEvent(body, sig, secret);";
        assert_eq!(hits(ts, &[]), ["receives stripe"]);
        let py = "from twilio.request_validator import RequestValidator\n";
        assert_eq!(hits(py, &[]), ["receives twilio"]);
    }
}
