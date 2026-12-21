# Rosetta

Rosetta maps how a product works, how its parts connect and why they are
there. Explore a software repository in the **2D map**, **3D cutaway** or
**Outline**. Follow a journey and check the source behind each step.

- **Derived** from the repos: manifests, IaC, deploy files and code.
- **Curated** in `.rosetta/`: domains, whys, decisions, tours and a glossary
  of project-specific terms, changed only through reviewed PRs.
- **Checked**: CI fails when the map stops matching the code.

Software is the first subject it reads. Since v0.2 the kinds of part and
connection come from a **profile**, and a second one reads robots from
URDF files: the structure, the limits, and the body in its real shape and
in each named pose (`docs/profiles.md`, `docs/extractors/urdf.md`).

Status: v0.2. Planning lives in beads (`bd ready`).

## Install

```bash
curl -fsSL https://raw.githubusercontent.com/angusbezzina/rosetta/main/install.sh | sh
```

Or build it: `cargo build --release` (`target/release/rosetta`).

## Getting started

```bash
cd your-repo
rosetta init --owner @your-team     # .rosetta/, CODEOWNERS, PR and drift workflows
rosetta atlas serve --open          # 2D map, 3D cutaway and Outline, live as you save
rosetta check                       # what CI runs on every PR
```

To try the checked-in viewer on another repository, run this from the
Rosetta checkout. Cargo embeds the viewer in the binary.

```sh
cargo run --release --locked -p rosetta-cli -- atlas serve ../your-repo --open
```

If Cargo stalls before it prints `Running`, use the
[startup launcher](docs/serve.md#troubleshooting-cargo-startup) to see which step is waiting.

Use the header slider to switch between **Structure**, **Data flow**,
**Infrastructure** and **Deployment**. Choose a journey under **Data flow**,
or select an arrow and trace a specific connection. Use **Find on map** to
locate a component. [Ask Rosetta](docs/ask-rosetta.md) offers local lookups
and optional conversations through Codex, OpenCode or a compatible ACP agent.

Choose **More options (…) → Open Atlas** for the detailed Map, World and authoring tools.
The [Fieldbook walkthrough](fixtures/journeys/README.md) includes seven
reviewed journeys you can explore offline. Rosetta can also
[suggest journeys from source](docs/auto-journeys.md) for uncovered actions.

## Commands

| Command | Does |
|---|---|
| `rosetta init [repo] [--owner @team]` | Set up an atlas: `.rosetta/`, CODEOWNERS, PR and drift workflows, the lock |
| `rosetta check [repo] [--base REV]` | Fail when the atlas lies (`--format text\|json\|markdown`) |
| `rosetta atlas build [repo] [--check]` | Rebuild `.rosetta/atlas.lock`, the committed shape of the map, and `layout.lock`, where everything sits |
| `rosetta atlas layout [repo] [--projection P]` | The map's coordinates as JSON: logical districts and the deployment projection |
| `rosetta atlas serve [repo] [--open]` | The viewer on localhost, live as you save; edits become proposals in `.rosetta/` |
| `rosetta atlas export [repo] [--format html\|svg\|png] [--redact]` | One offline HTML file with the software cutaway, map and Outline, or a static image |
| `rosetta atlas bundle [repo]` | Everything the viewer draws, as JSON |
| `rosetta atlas query <question> [--root repo]` | Ask the map: hosting, flow, blast, externals, owns, part… (JSON) |
| `rosetta atlas doc [repo]` | ATLAS.md: the map as a document with Mermaid diagrams |
| `rosetta mcp [repo]` | The map for agents over MCP; writes are proposals only |
| `rosetta study run\|plan\|keys\|score` | The evaluation study: timed sessions per view, answer keys, D9's verdict |
| `rosetta glossary candidates [repo]` | Project-specific terms worth a glossary entry, with where each was found |
| `rosetta atlas diff [BASE..HEAD]` | What a change does to the map |
| `rosetta atlas why PART "TEXT"` | Record why a part exists (agents: as proposed) |
| `rosetta atlas accept PART… \| --all` | Accept proposed content (people only) |
| `rosetta atlas reviewed PART…` | Confirm the reasons about a part still hold |
| `rosetta atlas propose` | Open a PR with the changes under `.rosetta/` |
| `rosetta overlay [.rosetta] [--graph g.json]` | Validate the overlay, with `file:line` errors |
| `rosetta truth check <truth.toml>` | Validate a ground truth |
| `rosetta truth graph <truth.toml>` | Print a ground truth as IR JSON |
| `rosetta eval --truth <t> --repo <root> [--curated g.json] [--aggregate --json]` | Score extraction and optionally a reviewed graph against the same key |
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
- `docs/governance.md`: change control: `init`, the lock, `check`, the action, proposals, drift
- `docs/check.md`, `docs/atlas-lock.md`, `docs/atlas-diff.md`: the rules, the lock, the diff
- `docs/layout.md`: the layout engine: districts, vacant lots, docks and gates, the deployment projection
- `docs/viewer.md`: software explorer, detailed Atlas, search and the details panel, exports, PR images, redaction, accessibility
- [Explore a repository](docs/evaluation/repository-map.md) and [follow seven Fieldbook journeys](fixtures/journeys/README.md) offline
- `docs/world.md`: the 3D World: skins, camera, semantic zoom, picking, edges, walls, morphs, performance
- `docs/serve.md`: live serve: watcher, incremental extraction, patches, write-back, the review queue
- `docs/layers.md`: layers (hosting, ownership, why coverage, checks, glossary, data flow), environments, tours
- `docs/glossary.md`: the glossary: candidates, specificity scoring, publishing rules, GLOSSARY.md, enforcement
- `docs/agents.md`: ATLAS.md, `rosetta atlas query`, the MCP server
- `docs/evaluation/protocol.md`: the evaluation study (D9) and `rosetta study`
- `docs/security.md`, `docs/release.md`: security review and release checklist
- `docs/truth-format.md`: ground truths for scoring extractors
- `fixtures/`: four public fixtures with hand-written ground truths

Licensed under Apache-2.0.
