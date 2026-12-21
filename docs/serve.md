# Live serve and write-back (E8)

```sh
rosetta atlas serve [ROOT] [--port 4317] [--open]
```

`serve` opens the [viewer](viewer.md) embedded in the binary. Software
repositories open in the illustrated explorer. Choose **More options (…) → Open Atlas** for
the detailed Map, World and proposal tools. It runs on `http://localhost:4317/`. The map
updates as you save files, and edits made in the viewer are written to
`.rosetta/` as proposals for a pull request.

Use [Ask Rosetta](ask-rosetta.md) to connect an optional local agent.
The server offers local map lookups without any agent configuration.

## What to expect at startup

When using Cargo, compilation finishes before the line that starts with
`Running`. For large repositories use the release build from the Rosetta
checkout.

```sh
cargo run --release --locked -p rosetta-cli -- atlas serve ../your-repo --open
```

The server prints its URL as soon as it binds the port. You can open that
URL while Rosetta works. The browser and terminal show the current stage,
elapsed time, the number of files found and which checks are still running.
The checks run in parallel and vary in cost. A single remaining check may
take most of the time. The terminal repeats the current stage every five
seconds until the map is ready. The browser switches to the map automatically.

Keep the terminal open for live updates. Press Ctrl-C to stop the server.
If the browser loses the connection during startup, look for an error
in the terminal and restart the command before retrying.

### Troubleshooting Cargo startup

If the terminal stays blank before Cargo prints `Running`, stop that attempt
with Ctrl-C. From the Rosetta checkout, use the optional Python 3 launcher.

```sh
python3 scripts/serve.py ../your-repo --open
```

It prints the Cargo path before invoking it, checks the compiler, builds
the locked release and starts the executable Cargo reports. While a step
is running, it prints the elapsed time and process ID every five seconds.

If the error names a Cargo wrapper, use `--direct` as the first argument
to try the toolchain selected by Rustup for this checkout.

```sh
python3 scripts/serve.py --direct ../your-repo --port 4319 --open
```

This mode puts the toolchain first on `PATH`, clears the `CARGO`, `RUSTC`,
`RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER` environment overrides for the
run and limits Cargo to two build jobs. It leaves your shell settings alone.
If even `rustup which cargo` fails with `Resource temporarily unavailable`,
check for repeated build processes before retrying.

## The server (E8.1)

The server is axum with a WebSocket, and it binds to `127.0.0.1` by
default. `--host 0.0.0.0` serves the network instead, with a warning,
because anyone who can reach the machine can then read the map and write
to `.rosetta/`. Two more defences:

- **No DNS rebinding:** while bound to localhost, the server answers only
  requests addressed to `localhost`, `127.0.0.1` or `[::1]`.
- **Same-origin writes:** every write (`POST /api/edit`) must carry the
  viewer's own `Origin`.

| Route | Does |
|---|---|
| `GET /`, `GET /<file>` | the viewer (`viewer/dist`, embedded at build time) |
| `GET /api/bundle` | HTTP 202 with `message` and `elapsed_ms` during startup, then HTTP 200 with the bundle and its `x-rosetta-rev` header |
| `GET /api/ws` | patches as the bundle changes |
| `POST /api/edit` | write-back (below) |
| `GET /api/queue` | the review queue (below) |

Clients should retry a 202 response until they receive the first complete
bundle. The other API endpoints return 503 during startup.

The bundle served locally carries the repo's absolute path, so evidence
and reasons link straight into an editor (`ROSETTA_EDITOR`, default
`vscode://file/{path}:{line}`). Exports never carry it.

### Check a source and handle changes

On loopback, **Details → Evidence** shows the part's references. Use
**Show sources** on a relationship to inspect that claim separately.
The server resolves references already in the graph against the working
tree. Each readable file has a short SHA-256 revision. A unique simple
declaration matching the anchor can move to another line. The preview
shows its name only. A range without a matched symbol verifies bounds
only. Duplicate declarations, missing files, stale anchors and withheld
paths remain distinct. Cross-repository references stay recorded.

If an anchor is stale, inspect the referenced file at the intended
revision and confirm the operation before updating the reference. Check
the live revision again after saving. The viewer sends `x-rosetta-rev`
with an edit. A stale revision receives HTTP 409 so the reviewer can
refresh and preview the correction again. Exports omit the local resolver
and editor links. The server exposes no route for arbitrary source files.

## Watcher and incremental extraction (E8.2)

A file watcher collects changes for 40 ms (editors save in bursts), then
runs one extraction pass. Each extractor records the files it read. Only
extractors whose inputs changed run again; the rest reuse their last
result. Adding, removing or renaming a file runs every extractor.
Linking, the overlay and domains are then applied to the whole graph, so
links touched by the change are resolved again.

On the fixtures, a save reaches every open viewer in about 60 ms (p95
under 70 ms, of which a rebuild is about 7 ms); the target is p95 under
500 ms. `crates/serve/tests/server.rs` measures this through the real
watcher.

## The patch protocol (E8.3)

Every rebuild that changes the bundle bumps the revision and broadcasts
one patch:

```json
{"type": "patch", "base": 7, "rev": 8, "ops": [
  {"op": "upsert", "path": ["graph", "nodes"], "key": ["id"], "items": [{"id": "svc:cache", ...}]},
  {"op": "remove", "path": ["graph", "edges"], "key": ["from", "kind", "to"], "ids": ["svc:a calls svc:b"]},
  {"op": "set", "path": ["product", "description"], "value": "..."}
]}
```

Collections of things with IDs change item by item: nodes, edges,
environments, layout parts and regions, domains, tours and boundaries.
Everything else is replaced where it differs, and a `null` value removes
it. A viewer applies a patch only when `base` matches its own revision;
otherwise it sends `{"type": "resync"}` and gets the whole bundle back.
It reconnects with backoff if the connection drops.

The explorer updates in place and retains the selected part and step.
A removed step or missing handoff gets an explanation. In the detailed
Atlas, the Map keeps its camera and selection. Cards
that moved slide to their new place, and new ones fade in. The Outline
keeps its open groups and focus, and the World slides its buildings. Under
reduced motion nothing animates.

## Write-back (E8.4)

With a part selected, the panel's **Edit** section writes to the overlay
with `toml_edit`, so every change is a clean diff that leaves comments,
order and layout alone:

| Edit | Writes |
|---|---|
| Why it exists | a `[[why]]` in the part's domain, `status = "proposed"` |
| Decision | a `[[decision]]` about the part, `status = "proposed"` |
| Move to a domain | the part's membership, with its whys, hosting reasons and single-part decisions |
| Rename the domain | the domain's `name`: its label on the map |
| Guard this part | a `[[boundary]]` in `atlas.toml`: nothing may reach it except the parts listed |

Edits are attributed to `git config user.name`. Each is checked: an edit
that would leave an invalid overlay writes nothing and says why. The
change then flows back through the watcher like any other save. To send
the proposals for review, run `rosetta atlas propose`, which opens a PR
(see [governance.md](governance.md)). Merged and accepted by a person,
they become part of the map.

## The review queue (E8.5)

**Review** in the header lists two kinds of question:

- **Orphans:** notes in the overlay that name a part which no longer
  exists and that `relink` could not follow on its own. Pick the part
  they now mean, and every reference is rewritten. Or leave them.
- **Uncertain links:** joins between sources (a catalog entry, a code
  unit, a stand-in) below 80% confidence. Confirm or reject each.

Answers go to `.rosetta/triage.toml` (and the renamed references), the
same records `rosetta triage` keeps, so a question never comes back. A
test renames the small-product fixture's app beyond recognition, then
empties the queue from the server.
