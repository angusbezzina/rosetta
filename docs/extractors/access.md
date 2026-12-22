# What code does to backing services (E3.2's input)

<!-- Generated from crates/extract/src/extractors/access.rs; edit the module docs there. -->

Each live source file of a code unit is scanned with line-level regexes
for operations on a backing service. Every hit becomes an `access`
record: a verb, a technology and, when the code names it, the env var or
literal that picks the target (`Bucket=LABELS_BUCKET`,
`storage.from("avatars")`). The linker resolves the target and draws
the edge; this extractor never guesses which part is meant.

| Technology | Reads / consumes | Writes / publishes |
|---|---|---|
| `sql` | `"SELECT ... FROM` strings, Prisma `find*` | `INSERT INTO`, `UPDATE x SET`, `DELETE FROM`, Prisma `create/update/upsert/delete` |
| `supabase-db` | `.from("t").select()` | `.insert/.update/.upsert/.delete` |
| `supabase-storage` | `storage.from("b").download/getPublicUrl/list` | `.upload/.update/.remove/.move/.copy` |
| `redis` | `get`, `hgetall`, ... on a Redis client | `set`, `hset`, `del`, `expire`, ...; session stores do both |
| `s3`, `gcs` | `get_object`, `GetObjectCommand`, `download_*` | `put_object`, `PutObjectCommand`, `upload_from_*` |
| `sqs`, `nats`, `kafka`, `pubsub`, `rabbitmq` | receive, subscribe, consume | send, publish, produce |

Also:
- `calls` with technology `function`: `functions.invoke("name")`.
- `calls` with technology `supabase-auth`: `supabase.auth.*`.
- HTTP requests that use an endpoint variable directly or through a
  local name, and WebSocket constructors with a direct URL variable.
  The variable name becomes `via`.
- `receives` with a vendor as technology: webhook signature checks
  (`stripe.webhooks.constructEvent`, Twilio's `RequestValidator`), so
  the linker can draw the vendor calling in rather than being called.
- Deno-style `npm:`/`jsr:` imports of a registry vendor: a `calls` edge,
  like the manifest scanner draws for `package.json`.

Test, mock and fixture files, dead code (see the manifest scanner) and
`scripts/`, `seeds/` and `migrations/` directories are skipped.

Loopback HTTP clients and listeners are paired by literal port. Local
gRPC clients and registered Rust services are paired by service name.
A Tauri invocation with a matching native command marks an in-process
adapter. The linker retains both locations and asks for review when
the handler is missing or ambiguous. Dynamic endpoints may be missed.

An explicit SQLite open and SQL in the same file identify device state
per owner. References to a recognised full-text table address a separate
derived index. SQL mentioning a pending or outbox table can label the
operation. A Cloud Tasks create call can support `publishes` to a queue.
These matches cannot verify commit, delivery, consumption or display.

A request to a recognised provider host has `basis = request`. A signature
check has `basis = webhook` and points from provider to handler. A Deno
import alone has `basis = import`. The provider's category supplies
`purpose` where available. Literal request paths and queries are discarded.
