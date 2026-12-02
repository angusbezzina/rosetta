# The linker: one part per real thing, and the edges code implies

<!-- Generated from crates/link/src/linker.rs; edit the module docs there. -->

`link` runs on a merged graph and its records: once per repo (in
`rosetta_extract::run`) and again after a product merge, where parts
from different repos can meet. It is idempotent.

**Identity (E3.1).** Different sources describe the same part under
different IDs. Each join keeps one ID (catalog name, then deploy config,
then manifest name; content hashes last), lists the others as `aliases`,
moves edges and records over, marks the joined claims with the join's
confidence and writes a `link` record. Rules, in order:

| Rule | Joins | Confidence |
|---|---|---|
| `same-source-dir` | parts in one repo with the same code `path` | 95 |
| `image-build` | a workload's `image` and the directory a build record builds it from | 90 |
| `catalog-name` / `catalog-only` | a Backstage entry and the one same-kind part in its repo, by name or because it is the only one | 85 / 65 |
| `deploy-name` | a pathless deployed runtime and the code unit with its name | 70 |
| `local-stand-in` | a local-only compose store and the one deployed store of its kind and technology | 75 |

Code units that a repo with deploy config never deploys (a load
generator, a deprecated service) are dropped with a triage question.

**Edges (E3.2).** Every edge it adds is `inferred`, `by = "linker"`, with
a confidence; nothing it infers is ever `declared`.
- Code-derived edges and access records move to the deepest part whose
  `path` holds their evidence (a Supabase function inside a Next.js app).
- Access records become `reads`/`writes`/`publishes`/`consumes`/`calls`
  edges. The target is the one compatible part, chosen by: the env var
  the code names among the part's `addresses` (95); the parts its
  config wires it to (Terraform `wired`, compose `depends_on`; 90); the
  name the code uses (80); the only one in the repo (65) or product (60).
  Anything still ambiguous becomes a triage question, never a guess.
- A webhook check (`receives`) draws the vendor calling the part, and
  drops a `calls` edge whose only code evidence is that check.
- An entry (CDN, load balancer) wired to a part routes to it.
- With no actor in the graph, `actor:user` calls each public entry.
- Local stand-ins left with nothing connected are dropped.

**Answers.** `link_with` follows `.rosetta/triage.toml` (see
`crate::triage`): `ignore` on a `link:A:B` question stops that join,
`accept` confirms it (confidence 100); `accept ID` picks a candidate for
an ambiguous join or edge, drawn as `curated`; an accepted unknown SDK
becomes an external service the part calls.
