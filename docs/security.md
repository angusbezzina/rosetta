# Security review (E12.4, G6)

What Rosetta could leak or let happen, and what stops it. Every control
is backed by a test, named below, so the review is re-run by CI on every
change.

## 1. Secret hygiene: no secret value ever leaves a repo

| Risk | Control | Evidence |
|---|---|---|
| An extractor copies a secret value into the graph, a warning or a record | Extractors read files only through `RepoFiles`, which refuses secret files (`.env*`, key files, `*.pem`, service-account JSON, `.aws/`, SOPS secrets) and keeps env var *names*, never values | `crates/extract/tests/hygiene.rs`: canary values planted across the `hygiene` fixture (env files, Terraform variables, Kubernetes secrets, Helm values, compose, CI) never appear in any output |
| Glossary mining reads a secret | Mining reads through the same `RepoFiles` | `crates/extract/src/vocab.rs` test: a `.env` canary is absent |
| Plan or state files carry secrets | Terraform state files are never read; plan JSON, when given, contributes resource addresses and types only, never attribute values | E2.13 suite; the plan canary test (E2.15) |
| Helm-rendered charts carry secrets | Rendered output goes through the same rules | `hygiene` fixture's `charts/notes`; CI installs helm so the canary is exercised |

## 2. The local server: localhost only, no cross-site writes

| Risk | Control | Evidence |
|---|---|---|
| The map is exposed to the network | `rosetta atlas serve` binds `127.0.0.1` by default; another address prints a warning | `crates/cli/src/atlas.rs` (`serve_with`) |
| A web page uses DNS rebinding to read the map | While bound to localhost, only requests addressed to `localhost`, `127.0.0.1` or `[::1]` are answered | `serves_the_viewer_and_bundle_to_localhost_only` (a foreign `Host` gets 403) |
| A web page writes to `.rosetta/` through the viewer's API | Every write must carry the viewer's own `Origin` | `edits_need_the_same_origin_and_show_as_clean_diffs` (no or foreign `Origin` gets 403) |
| A bad edit corrupts the overlay | Edits are applied with `toml_edit`, validated, and rolled back if invalid | `edits_need_the_same_origin_and_show_as_clean_diffs` (a bad edit writes nothing) |
| Local paths leak into a shared file | Only the live server's bundle carries the repo path (for open-in-editor); exports never do | `html_export_is_one_offline_file`; `assemble` sets `source` only when serving |

## 3. Shared maps: redacted exports

| Risk | Control | Evidence |
|---|---|---|
| A shared map reveals hostnames, account IDs or regions | `rosetta atlas export --redact` rewrites environments (account and region aliases, IDs rebuilt from provider and stage), keeps only descriptive attributes, drops evidence excerpts, scrubs URLs, hostnames, IPs, ARNs, 12-digit accounts and region names from all text, and renames any part whose ID would give one away | `redacted_exports_hide_every_fixture_identifier`: every region, account and hostname in every fixture is absent from its redacted export |
| An exported page runs injected script | Bundle JSON is embedded with `</` and `<!--` escaped; nothing is fetched | `json_cannot_close_the_script`; `html_export_is_one_offline_file` |

## 4. Agents: proposals only

| Risk | Control | Evidence |
|---|---|---|
| An agent approves its own content | Agent-written content is `proposed`; `rosetta atlas accept` refuses to run under an agent; `rosetta check` fails `agent-approved` content without a human `approved_by` | `crates/cli/tests/atlas.rs` (`agent-approved` rule), D7 |
| An agent changes the map over MCP | MCP write tools (`propose_why`, `propose_term`) only write proposals; no tool accepts | `an_agent_answers_the_five_questions_over_mcp_alone` |
| An unreviewed change lands | The map changes only through PRs: `rosetta check` is a required status with CODEOWNERS review per domain (D2) | `docs/governance.md`; `rosetta init` scaffolding |

## 5. Supply chain

| Risk | Control |
|---|---|
| A tampered download | `install.sh` verifies the archive's SHA-256 against the release's `.sha256` before installing (`install_script_verifies_and_installs`) |
| A drifting viewer build | `viewer/dist` is committed and CI rebuilds and compares it byte for byte |
| Dependency drift | `cargo build --locked`, `npm ci` with a lockfile |

## Result

No open findings. Re-run: `cargo test --workspace` and `(cd viewer && npm test)`.
