# Graph IR v3

The IR is the contract between extractors, the linker, the overlay, the
renderers and the viewer. It lives in `crates/ir`; its JSON Schema is
`schema/ir.schema.json`, and the viewer's TypeScript types in
`viewer/src/generated/ir.ts` are generated from that schema
(`scripts/gen-types.sh`, checked in CI).

**Variants** are alternative states of the same product, grouped by axis.
The software profile has two axes: `stage` (hosting environments, `env:`
IDs, reached by `runs_on`) and `channel` (release channels, `channel:`
IDs, reached by `ships_to`). A variant's facts are in `attrs`; `set` gives
parts new attribute values in that variant. Only a connection kind that
names an axis may point at a variant.

Kinds of part, kinds of connection and ID families are declared by
**profiles** (`docs/profiles.md`), not fixed here. The ones below belong to
the software profile, the default.

## Graph

```json
{
  "schema": 3,
  "nodes": [ { "id": "svc:portal", "kind": "service", "name": "Portal", "provenance": [ ... ] } ],
  "edges": [ { "from": "ext:stripe", "to": "svc:portal", "kind": "calls", "label": "webhook" } ],
  "variants": [ { "id": "env:gcp-staging", "axis": "stage", "name": "GCP staging", "attrs": { "provider": "gcp", "account": "acme-staging", "region": "europe-west1", "stage": "staging" } } ]
}
```

Nodes may also carry `aliases`: IDs other sources gave the same part,
joined in by the linker.

`Graph::canonicalize` sorts everything, so equal graphs serialise to identical bytes.
`Graph::validate` catches the following:

- duplicate IDs
- a kind and an ID family that disagree
- dangling edges
- duplicate edges
- `runs_on` edges that don't point at an environment, and other edges that do

## Parts inside parts

A part may carry `parent`, the ID of the part it is inside. That gives a
tree of any depth. `Graph::validate` rejects a parent that is not a part
and a cycle. The ID does not encode the parent, so moving a part keeps its
ID. A nested part belongs to its root's domain; the overlay lists only
roots as domain members. `members` are still names, not parts.

Software parts nest only when a view asks: with `[view] depth = 2` in
`atlas.toml`, each code module becomes a `mod:<unit>/<module>` part inside
its unit. With the default, 1, modules stay records and the map is as
before.

## Shapes

A part may carry `shape`, set by an extractor from the source and never
written by hand: `box` (`size`), `cylinder` (`r`, `l`, along z), `sphere`
(`r`) or `mesh` (`file`, optional `scale`), with an optional `xyz` and
`rpy` placing it in the part's own frame. Lengths are in the profile's
unit (metres for a robot). Rosetta never opens a mesh file.

## Part kinds (12)

| Kind | Family | Meaning |
|---|---|---|
| `actor` | `actor` | A person or outside system that starts interactions |
| `entry` | `svc` | A way in that is not a UI: CLI, MCP server, API gateway |
| `frontend` | `svc` | Web, desktop or mobile app, browser extension |
| `service` | `svc` | A long-running process that answers requests |
| `worker` | `svc` | A long-running process that does background work |
| `function` | `svc` | A serverless or scheduled function, or a one-off job |
| `datastore` | `store` | A database |
| `cache` | `store` | A cache |
| `queue` | `store` | A queue, topic or stream |
| `object_storage` | `store` | Object or blob storage |
| `external` | `ext` | A third-party service |
| `package` | `pkg` / `mod` | A published package or module other parts consume |

## Edge kinds

Edges point in the direction of the action:

| Edge | Meaning |
|---|---|
| `calls` | Request, SDK call or webhook delivery |
| `publishes` | Puts messages on a queue or topic |
| `consumes` | Takes messages from a queue or topic |
| `reads` | Reads from a store |
| `writes` | Writes to a store |
| `runs_on` | Runs on an environment; the target is an `env:` ID |
| `deploys_to` | Delivery tooling ships the target |
| `owned_by` | Owned by a team or actor |

## Provenance

Every node, edge and environment carries a list of claims. Each claim has a
`source`, an optional `by` (the extractor or curator) and a list of
`evidence` entries: `{file, repo?, line?, end_line?, excerpt?, anchor?}`. An
excerpt never contains a secret value. An `anchor` gives the position in
the source's own terms (`path`, `heading`, `id` or `page`); see
`docs/limits.md`.

Parts and connections carry `attrs`, named facts whose values are text,
numbers, booleans or quantities such as `"28 N·m"` (`docs/limits.md`).

A claim may also carry a `confidence`, a percentage. The linker sets it on
every edge it infers and on every claim it joins into another part; a
claim without one is stated outright. `Edge::is_inferred` is true when no
claim is `declared`, `observed` or `curated`: renderers and exports must
draw such edges as inferred (the Mermaid renderer dots them and shows the
confidence), never as declared.

| Source | Meaning |
|---|---|
| `declared` | Stated outright in config: manifests, IaC, deploy files |
| `inferred` | Derived from code: SDK imports, URLs, env var reads |
| `observed` | Seen at runtime: traces, logs, cloud inventory |
| `curated` | Written by a person in the overlay, approved in a PR |
| `agent` | Proposed by an agent; never accepted without human approval (D7) |

## Stable IDs

An ID is `<family>:<slug>`. The families are `actor`, `svc`, `store`, `ext`,
`env`, `pkg` and `mod`.

- **Declared names, never paths.** The slug comes from the name the part
  declares, such as `package.json` `name`, `Cargo.toml` `[package] name`,
  `pyproject.toml` `[project] name`, the last segment of a `go.mod` module, a
  Helm chart name or a cloud service name. The name is lowercased and reduced
  to `[a-z0-9-]`. Moving a directory never changes an ID.
- **Content-hash fallback.** When nothing declares a name, the slug is
  `h-` plus the first 12 hex characters of a SHA-256 over the part's
  defining content. The hash ignores line order, indentation, blank lines and
  comment lines, so it is also path-independent.
- **The family, not the kind, is in the ID.** A service that becomes a worker
  keeps its ID.
- **Renames.** Every part carries a fingerprint: a SHA-256 digest and a
  64-bit SimHash. When IDs vanish and new ones appear in the same family
  between two runs, `reconcile` pairs them: identical digests first, then
  the nearest SimHash within 10 bits. The overlay can then follow the rename
  (E3.4).

`crates/extract/tests/stable_ids.rs` checks that every manifest in every
fixture keeps its ID across reruns and after the whole fixture is relocated.
`rosetta id <manifest>` prints the ID for one manifest.

## Multi-repo products

`rosetta.workspace.toml` lists a product's repos:

```toml
[product]
name = "inkwell"

[[repo]]
name = "web"          # slug, recorded on every part the repo defines
path = "../inkwell-web"  # relative to this file
```

`rosetta_link::merge` joins the per-repo graphs by global ID:

- A stub (a part a repo only references) is replaced by the defining repo's node.
- Edges are unioned by `(from, kind, to)`.
- Provenance accumulates.
- A disagreement on kind between two definitions is reported as a conflict.

`rosetta merge` takes each repo's `rosetta extract` output (graph plus
records) and then runs the linker over the product, so parts and edges
that span repos are joined too.

## Linking

Different sources name one part differently: a Backstage entry `api`, a
Fly app `inkwell-api`, a compose service built from the same directory.
`rosetta_link::link` joins them, keeps one ID and lists the others in the
node's `aliases`; the overlay may name a part by any of them. It then turns
code-level `access` records into edges. See [linker.md](linker.md) for the
rules and their confidences.

`crates/link/tests/three_repo.rs` merges the three-repo fixture and checks
the result against its product-level truth.
