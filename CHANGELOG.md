# Changelog

## v0.4.0 (2026-12-22)

- **The Explorer.** `rosetta atlas serve` and exports now open on an
  illustrated map of the repository, with a 3D cutaway and the Outline
  beside it. Large groups collapse into counted illustrations; the
  detailed Atlas (the parchment map) stays reachable from it.
- **Multi-platform repositories.** Platform targets and launch roles are
  mapped separately, and **Filters** narrow the map by platform,
  capability and layer.
- **Named layers.** A slider moves between Structure, Data flow,
  Infrastructure and Deployment, each drawn in named tiers.
- **Journeys.** Sourced routes through the product can be stepped
  through with their evidence. A repository without authored tours is
  offered source-cited reading paths; handoffs that the source does not
  support are left unverified.
- **Connections.** Select an arrow to see what it stands for and its
  sources, trace it on the map, and narrow a group's connections by type
  and by direction (incoming, outgoing, internal).
- **A parts directory.** In Structure, the sidebar lists the map's
  groups and parts, with a name filter for large groups. The sidebar
  opens and closes.
- **Ask Rosetta.** An opt-in local agent can answer from the Atlas's
  evidence at the revision on screen.
- **Faster start.** `atlas serve` binds first and reports its progress in
  the terminal and the browser; repository scans are quicker.
- A new wordmark.

- **The City is now the World.** The 3D view is renamed. `view=city` in a
  link and `default = "city"` in `.rosetta/atlas.toml` still work. Its key
  is now `w`.
- **A one-row header.** The Outline is the first view. Connections,
  Reach, Pose, Environment and the sheet moved into a **Display** menu, and
  Group by shows every option at once.
- **The details panel opens and closes** (its close button, the Details
  button, or `i`), and its sections fold. Why and the connections come
  first; Facts and Evidence are folded until asked for. "Depends on" now
  reads from the selected part ("calls cart").
- Single-key shortcuts can be switched off in the Display menu.
- The viewer's controls are built on ui-sdk web components. The initial
  load is about 192 KB gzipped (budget 250 KB).

## v0.3.0 (2026-12-05)

- **The viewer is redrawn as a map inked on parchment.** One indigo ink
  on paper by day, pale ink on indigo by night; these replace the light
  and dark themes. Parts are rooms with hand-ruled walls, domains are
  wings, and the selection's connections are walked in footprints. The
  selected part is flooded with ink and what it reaches is hatched.
- **Lucide symbols.** Each kind of part is shown by a Lucide icon instead
  of a colour and a hand-made glyph.
- **A title and a compass.** The product's name sits on a ribbon on the
  Map; the compass rose fits the whole map and zooms.
- Static images (`--format svg|png`, ATLAS.md) take the new colours but
  not yet the new drawing.
- Known rough edges: long names are cut short in small rooms, trails
  can bunch where several leave one room, and the robot's "Real shape"
  view is not yet redrawn.

## v0.2.1 (2026-12-05)

- **Bones.** A link whose shape is a mesh, or missing, is drawn as a bar
  between its joints, so a real robot reads as a robot. Bones are marked
  as schematic: dashed on the Map and in images, see-through in the 3D
  Model, and explained in the panel and the legend.
- **Tested on a real robot.** CI downloads the UR5 description at a pinned
  commit, without storing it, and scores Rosetta against
  `fixtures/ur5-real/truth.toml` (`scripts/real-robot.sh`).

## v0.2.0 (2026-12-04)

Schema v3 (`docs/schema-v3.md`). Breaking: graphs and bundles from 0.1 are
not read.

- **Profiles.** Kinds of part, kinds of connection and ID families are no
  longer fixed in the code: a profile declares them
  (`crates/profile/data/software.toml`). A product selects profiles with
  `[product] profiles` in `atlas.toml`; the default is `["software"]`.
  Software maps are unchanged. See `docs/profiles.md`.
- **Variants replace environments.** `graph.environments` is now
  `graph.variants`, grouped by axis. Hosting stages are the `stage` axis
  (`env:` IDs, `runs_on`); release channels are the `channel` axis
  (`channel:` IDs, a new `ships_to` connection). A variant's provider,
  account, region and stage are in `attrs`. `atlas.lock` has `[variants]`.
- **Parts inside parts.** A part may name a `parent`; the tree can be any
  depth. A parent is drawn as a box around what is inside it on the Map,
  in exported images and in `ATLAS.md`, and as a branch of the Outline; the
  City shows the top level. `[view] depth = 2` opens each software part
  into its code modules (`mod:` parts); the default, 1, is unchanged.
  `atlas.lock` records `inside`.
- **A second profile: robots.** `profiles = ["robot"]` reads URDF files:
  the robot, its links and joints as nested parts, the kinematic chain as
  `carries` and `moves` connections, limits and masses as quantities, and
  evidence with XML paths (`docs/extractors/urdf.md`). `rosetta init`
  selects it when a repo has `.urdf` files. `ATLAS.md` describes a
  non-software product by its parts and their facts.
- **Real shape.** A part may carry a `shape`, and a profile may give
  positions instead of having Rosetta assign them. A robot has a third
  projection, `body`: each link where the URDF puts it, at its real size,
  on the Map ("Group by: Real shape") and in exported images
  (`--projection body`), with a scale bar (`docs/layout.md`).
- **Poses.** Named poses are read from an SRDF file as variants on the
  `pose` axis. The viewer's Pose menu and `--pose <name>` draw the body in
  each; parts are drawn by their true outline, so a tilted link looks
  tilted. A pose outside a joint's declared limits fails `rosetta check`.
- **3D Model.** A product with a body has a 3D view of it: each part as
  the shape its source gives, in any named pose. Click a part for its
  details.
- **Limits can filter by attribute:** `select = { kind = "joint", with =
  { type = "prismatic" } }`.
- **Typed attributes, on connections too.** `attrs` values are text,
  numbers or booleans, and a connection has `attrs` as a part does. They
  show in the details panel.
- **Quantities and limits.** Text such as `"2 GB"` or `"28 N·m"` is a
  quantity with a unit from a fixed table. A `[[limit]]` in `atlas.toml`
  bounds a measured attribute; `rosetta check` reports it as the `limit`
  rule (`docs/limits.md`).
- **Evidence anchors.** Evidence may give a position in the source's own
  terms (`path`, `heading`, `id`, `page`) as well as a line.

## v0.1.1 (2026-12-04)

- **Products nothing hosts are mapped.** A CLI, a GitHub Action, a web,
  desktop or mobile app, a browser extension, a published library, a data
  pipeline or a set of notebooks is a part even when no infrastructure
  deploys it. Before, such a repo produced an empty map.
- **Release channels.** GitHub Releases, crates.io, npm, PyPI, Homebrew,
  app stores and others appear as where a part is released, read from CI
  release steps.
- A web app built into another part (Vite `outDir`) is drawn as served by it.
- `rosetta check` warns when the map is empty (`empty` rule), and
  `rosetta init` says so.

## v0.1.0 (2026-12-02)

The first release of Rosetta Atlas: a living, system-first map of how a
product works.

- **Extraction** (E2): Terraform, Kubernetes and Helm, compose, platform
  configs (Fly, Render, Vercel, Netlify, Supabase, Cloudflare), CI deploys,
  manifests, Dockerfiles, env, code access and contracts, with evidence for
  every claim and a secret-hygiene suite.
- **Linking and curation** (E3): identity across sources, inferred edges
  with confidence, `.rosetta/` overlay editing, relink after renames,
  triage, domains.
- **Change control** (E4): `atlas.lock`, semantic map diffs, `rosetta
  check` with thirteen rules, `rosetta init`, a GitHub Action with one
  sticky PR comment, before/after map images, and a nightly drift issue.
- **Layout** (E5): stable districts with vacant lots and a committed
  `layout.lock`, docks and gates, a deployment projection.
- **Viewer** (E6–E9): a 2D Map, a 3D City and an Outline sharing one state;
  search, blast radius, the why panel; layers, environments, tours;
  single-file and redacted exports; live `rosetta atlas serve` with
  write-back as proposals and a review queue.
- **Glossary** (E10): project-specific terms mined, scored against general
  vocabulary, published only when accepted and anchored, enforced in CI.
- **Outputs and agents** (E11): ATLAS.md with Mermaid views,
  `rosetta atlas query`, and an MCP server whose writes are proposals.
- **Evaluation** (E12): the study protocol and kit (`rosetta study`).
