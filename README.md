# Rosetta

A living, system-first map of how a product works: its parts, how they
connect, and why they are the way they are. You can view it as a 2D Map, a
3D City or an Outline. People and agents use the same map and the same words.

- **Derived** from the repos: manifests, IaC, deploy files and code.
- **Curated** in `.rosetta/`: domains, whys, decisions, tours and a glossary
  of project-specific terms, changed only through reviewed PRs.
- **Checked**: CI fails when the map stops matching the code.

Status: foundations (E1). Planning lives in beads (`bd ready`).

## Build

```bash
cargo build --release      # target/release/rosetta
cargo test --workspace
```

## Commands so far

| Command | Does |
|---|---|
| `rosetta overlay [.rosetta] [--graph g.json]` | Validate the overlay, with `file:line` errors |
| `rosetta truth check <truth.toml>` | Validate a ground truth |
| `rosetta truth graph <truth.toml>` | Print a ground truth as IR JSON |
| `rosetta eval --truth <t> [--graph g.json]` | Score a graph against a ground truth |
| `rosetta workspace [rosetta.workspace.toml]` | List a multi-repo product's repos |
| `rosetta extract [repo]` | Extract and link a repo's graph, records and warnings |
| `rosetta merge a.json b.json …` | Merge per-repo extractions by global ID and link the product |
| `rosetta relink [repo]` | Follow renamed parts in the overlay; report orphans |
| `rosetta triage list [repo]` | Questions Rosetta could not decide |
| `rosetta triage answer KEY accept\|alias\|ignore [VALUE]` | Answer one; saved to `.rosetta/` |
| `rosetta id <manifest>` | Print the stable ID a manifest gives its unit |
| `rosetta schema <ir\|truth\|atlas\|domain\|tour\|glossary\|triage>` | Print a JSON Schema |
| `rosetta mermaid <g.json>` | Render a graph as Mermaid |

## Docs

- `docs/ir.md`: graph IR v2, IDs and multi-repo workspaces
- `docs/overlay-schema.md`: the `.rosetta/` files
- `docs/extractors/`: what each extractor reads and emits
- `docs/linker.md`: joining parts across sources and inferring edges
- `docs/domains.md`, `docs/triage.md`, `docs/glossary-candidates.md`, `docs/relink.md`: curation
- `docs/truth-format.md`: ground truths for scoring extractors
- `fixtures/`: four public fixtures with hand-written ground truths

Licensed under Apache-2.0.
