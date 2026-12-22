# The software explorer and detailed Atlas

The viewer is a TypeScript app in `viewer/` with no framework. It draws
the **bundle**, one JSON document holding the graph, both layouts
([layout.md](layout.md)), domains, reasons, glossary and tours. It is
typed from `schema/bundle.schema.json`.

```sh
rosetta atlas bundle [ROOT]                     # the bundle as JSON
rosetta atlas export [ROOT] [-o atlas.html]     # offline map, software cutaway and Outline
rosetta atlas export --format svg|png [--dark] [--edges] [--projection deployment]
rosetta atlas export --redact                   # hide hostnames, accounts, regions
rosetta atlas diff BASE.. --images DIR          # before/after PNGs for a PR
```

## Software explorer

Run `cargo run --locked --release -p rosetta-cli -- atlas serve ../your-repo --open`
from this checkout. The binary embeds the files in `viewer/dist`. Restart
the server after updating Rosetta. Regenerate older HTML exports to use
the new viewer. Neither an old binary nor an existing export updates when
you pull the branch.

The opening map shows product launchers and collapses large groups into
counted illustrations. In **Structure**, the **Parts** list follows the
map and pairs product labels with their names in the repository. Select
a group to browse its members. Large groups have a name filter. Open a
part to see its source file and implementation details when available.
Use the back link to return to your filtered list. **Journeys** opens
the guided routes for the current selection.

Press `/` to open **Find on map**. Under **Filters**, use **Platforms**
to narrow the products, **Capabilities** to compare starts and **More
layers** to inspect additional facts.

Use **Sidebar** at the top right to hide or reopen the panel. On smaller
screens, look for the panel icon next to **More options**. Closing the
panel gives the current view more space and keeps your selection, journey
step and open evidence in place. **Ask Rosetta** stays available.

Choose a label in the header or drag the slider between the four layers.
With the slider focused, arrow keys move one stop at a time. Home and End select the first and last layer.

| Layer | What to look for |
| --- | --- |
| Structure | Find entry points, compute, storage and integrations. Dense overviews show a subset of connections. |
| Data flow | Follow calls, reads, writes and messages. Arrows point from the caller to its target, including readers to stores. |
| Infrastructure | See where components run. Choose **Environment** to narrow the view to one stage. A provider can represent several environments. |
| Deployment | Trace delivery tools to components and releases to their distribution channels. Configuration alone cannot confirm a successful deployment. |

Choose **Data flow** to see journeys grouped by action. Choose a platform
variant to start. **All connections** includes individual reads, writes and
calls even when multiple connections share an arrow. In a group's
**Connections** tab, larger lists also let you narrow by direction.
**Internal** means both endpoints belong to the group. Filter by verb
and select **Trace**. You can also select an arrow on the map, open its sources
and use **Trace on map** to compare the two endpoints.

Hover a connection in the sidebar or focus one of its controls to highlight
the arrow and endpoints. Expand **Evidence** for the source. Multiple
relationships can share one arrow. A connection within a single collapsed
group highlights that group. Select a part to isolate its connections.
Dashed arrows indicate conditions. Dots mark inferred connections. Missing evidence leaves a gap.

Choose a journey beside the map. **Previous**, **Next step** and the left
and right arrow keys move through the numbered steps. **Inspect evidence**
shows the recorded references. A [suggested journey](auto-journeys.md)
identifies places to read when an action lacks a curated route. Numbers
indicate reading order. Arrows require a supported relation. Visits to
the same part share one illustration. **Full path** keeps the route in
context. **This step** focuses on the selected stop and its supported
links. Select **Current part** to inspect it, then **Return to step**.
Use **All data flows** to switch routes or **Overview** to reset the scope.

Switch among **2D map** (`m`), **3D cutaway** (`w`) and **Outline** (`o`).
Each uses the same selection, platform choices, layers and step. Drag
the cutaway or focus it and use the arrow keys to orbit. Press Home to
reset the camera. Select a model or tab to its label. When WebGL is
unavailable the map keeps your place. Reload a link such as
`#view=world&tour=desktop&step=1&lens=flow` to return to the same step
and layer.

Open [Ask Rosetta](ask-rosetta.md) for local lookups or an optional
conversation with your own agent. The launcher sits below the rail on
desktop and beside **Filters** on phones. Chat and map search have separate
inputs. Choosing a citation changes the map. Browser Back restores the
previous view. Open the conversation again to continue.

**More options (…) → Open Atlas** opens the detailed viewer in another tab with the current
selection. Use it for domain and deployment layouts, proposals and tour
authoring. **Explorer** returns to the illustrated view. Non-software
profiles, body layouts and reader studies retain their original shell.

## Detailed Atlas (E6.1)

Open the [Fieldbook walkthrough](../fixtures/journeys/README.md) to
try the repository overview. The header contains the view switcher,
search, grouping and display controls. On phones, **Group by** moves
into **Display**. Open **Details** without a selection to see the
inventory. Select a part to inspect its facts and references.

The exploration bar groups **Overview**, **Platforms**, **Capabilities**,
**Layers** and **Tours**. The trail identifies the current scope,
selection and missing coverage. **Overview** clears filters and tour
position and fits the repository in the current view and grouping.
See [layers](layers.md) for target comparisons, link syntax and recovery.

The controls are ui-sdk web components (`viewer/src/ui.ts`): tabs,
popovers, segmented choices, radios, checkboxes, a toggle, tooltips and
collapsible sections. ui-sdk supplies the keyboard, focus and ARIA;
`styles.css` supplies the look. On a narrow window the menus wrap to a
second row and keep their names.

Views share selection, search, projection, layers, platforms, capability,
environment and tour position. The URL hash mirrors them
(`#view=outline&sel=svc:api&proj=deployment`), so any view can be linked
and a reload lands in the same place. The Map opens first (D5), and the
last view chosen is remembered.

A product with a body (a robot) has a fourth view, the **3D Model**
(key `d`): each part drawn as the shape its source gives (box, cylinder,
sphere; a part with no shape, or a mesh, is a see-through bar between
its joints), where the given
layout puts it (`docs/layout.md`). Drag to orbit, scroll to zoom, click a
part for its details, `F` to fit. The **Pose** menu redraws it in a named
pose. It draws the file's numbers; it does not simulate, and it does not
load meshes. It ships in the World's chunk, so it also needs WebGL and is
absent from single-file exports, where the Map's "Real shape" shows the
same body from the side.

The 3D World ([world.md](world.md)) is a separate chunk that loads only when
the World opens. The Map needs no WebGL. The served software explorer initially loads about
169 KB gzipped against the 250 KB budget enforced by `npm run size`.
The cutaway and World share a lazy Three.js chunk. The detailed Atlas
loads its own lettering separately.

Keyboard: `/` searches, `o` opens the Outline, `m` the Map, `d` the 3D
Model and `w` the World. `i` shows or hides the details panel.

## The 2D Map (E6.2)

The Map is flat SVG drawn on the shared layout, in lots. It is drawn as
a map inked by hand on parchment: one indigo ink, no colour for kind.

- **Wings:** one per domain (or nested provider › account › region
  regions when grouped by where it runs), inside a wall ruled twice.
- **Rooms:** each part is a room: a wall ruled by hand, the symbol of its
  kind and its name, wrapped onto two lines at a separator on tall
  rooms. The symbols are [Lucide](https://lucide.dev) icons
  (`viewer/src/palette.ts` maps each kind to one; a kind without its own
  takes its archetype's). Kind is told by the symbol, never by colour.
- **The title and the compass:** the product's name sits on a ribbon top
  right with what the map is drawn by. The compass rose bottom right
  fits the whole map; the buttons beside it zoom.
- **Edges:** external services line the right edge as docks, and actors
  and entry points the left edge as gates.
- **Edges on demand:** the selection's connections by default, all of
  them, or none. The selection's are walked in footprints from source to
  target: filled when declared, open when inferred, with the confidence
  (`calls ~85%`). With all of them shown, each is a fine trail: solid
  when declared, dotted when inferred. Trails run under the rooms, so a
  name is never walked over. A label that would overlap another, or
  whose trail is too short to hold it, is left off; the panel lists them
  all.
- **Blast radius:** the selected room is flooded with ink, its lettering
  reversed out. Everything within three hops over request and data edges
  (up, down or both) is hatched, more finely with each hop, and the rest
  fades.
- **Zoom and pan:** wheel, drag and double-click. Labels hide when zoomed
  far out.
- **Keyboard:** the arrow keys move to the nearest part in that
  direction (the first press selects the top-left part), Shift+arrows
  pan, `+` and `-` zoom, `0` fits, Enter opens the details panel and
  Escape clears the selection.

There are two sheets, day (indigo ink on parchment) and night (pale ink
on indigo); the viewer follows the system unless one is chosen. Print
uses the day sheet on A4 landscape, with the details panel on the next
page. Headings and the map's lettering are set in IM Fell English (SIL
Open Font License, `viewer/assets/fonts/`); body text uses the system's
old-style serif.

## The Outline (E6.3)

The Outline is the same map as an ARIA treegrid. Groups follow the
current projection's regions, then gates, then docks; each part row shows
its kind, where it runs and its connection counts. Only one row sits in
the tab order (roving tabindex):

| Key | Does |
|---|---|
| ↓ ↑ | next / previous row |
| → | expand a group, or move to its first row |
| ← | collapse a group, or move to its parent |
| Home / End | first / last row |
| Enter / Space | select the part (Enter also moves to the panel); toggle a group |

## Search, reach and the details panel (E6.4)

Search is an ARIA combobox. It matches exact IDs and names first, then
prefixes, then substrings, then aliases and descriptions. Picking a
result selects the part everywhere and brings it into view.

The details panel sits on the right. Its close button, the **Details**
button in the header and the `i` key hide it, and the Map takes the
room; a tab on the Map's right edge, named for the selected part, brings
it back. The choice is remembered.

With a part selected, the panel includes layer values and the following sections.

- the part's kind, domain, owners (from CODEOWNERS for the domain file),
  where it runs and its repo;
- **Why:** every why, decision and hosting reason about it, with author,
  dates and file:line;
- **Depends on** and **Used by**, with inferred connections marked;
- **Parts inside** and **Vocabulary**;
- **Facts** and **Evidence** (infrastructure-as-code first), folded
  until asked for.

Each section folds under its heading, and stays as the reader left it
from one part to the next.

Reasons awaiting review carry *proposed* (or *proposed by an agent*).
Reasons that may no longer hold carry *may be stale* and say why: not
reviewed within `stale_after_days`, or the part's kind or hosting has
changed since review (the same rules as `rosetta check`).

Use **Show sources** on a relationship to see its own evidence and
[inspect drift](serve.md#check-a-source-and-handle-changes).
Open-in-editor links appear only when a local server provides the source
root (`ROSETTA_EDITOR`, default `vscode://file/{path}:{line}`). Exports
never carry local paths.

## Exports and images (E6.5, E4.4)

`rosetta atlas export` writes one HTML file. The viewer's standalone
script and styles are inline, and the bundle is embedded as JSON. It
opens offline and includes the software cutaway. The detailed World,
body model and live review actions require the server.
`--format svg|png` draws the Map in Rust with no browser, in the viewer's
colours; a test keeps the two palettes equal. These images still draw
plain cards with the earlier glyphs; the hand-inked drawing is the
viewer's only, for now. Static images preserve the chosen projection
and optional connections. Use the HTML for filters, source inspection
and tour playback, or ATLAS.md for captions and Mermaid diagrams.

`rosetta atlas diff BASE.. --images DIR` writes `before` and `after`
images (SVG and PNG). Removed, added and changed parts are outlined in
red, green and amber with a legend. Images are written only when the
shape changed. A 1,500-part map renders in about 0.3 s; CI enforces a 2 s
budget.

The GitHub Action adds the images to its PR comment with
`images: "true"`. It pushes them to a `rosetta-images` branch (the job
needs `contents: write`) and links them from the comment.

### Redaction (E4.10)

`--redact` removes common infrastructure identifiers. Review names,
repository-relative references and authored prose before sharing.
The viewer marks the export as redacted and withholds supported paths
when it cannot verify the evidence.

- Environment accounts and regions become `account-1` and `region-1`.
- Environment IDs and names are rebuilt from provider and stage.
- Parts keep only descriptive attributes (category, framework,
  runtime…).
- Evidence loses its excerpts.
- URLs, hostnames, IP addresses, ARNs, 12-digit account numbers and cloud
  region names are scrubbed from all text, along with every redacted value.
- A part whose ID would give any of this away is renamed
  `<family>:redacted-N`.

A test exports every fixture with `--redact` and checks that none of its
regions, accounts or hostnames survive.

## Visual and accessibility standards (E6.6)

| Check | Light | Dark | How it is verified |
|---|---|---|---|
| Text contrast ≥ 4.5:1 on page, regions and cards | ✓ | ✓ | `viewer/test/palette.test.ts` |
| Part colours, edges and outlines ≥ 3:1 | ✓ | ✓ | `palette.test.ts` |
| Kind shown by a distinct symbol per archetype, never by colour | ✓ | ✓ | `palette.test.ts` (unique symbols) |
| Inferred vs declared shown by line and footprint style, not colour | ✓ | ✓ | `map.ts`, legend |
| A legend for every encoding: archetypes, edges, reach, pins, badges | ✓ | ✓ | `legend.ts` |
| No axe violations in the Map and the Outline | ✓ | ✓ | `viewer/test/app.test.ts` (axe-core in jsdom) |
| Every Map task by keyboard: select, move, zoom, search, details, switch view | ✓ | ✓ | `app.test.ts` |
| Outline is a full keyboard treegrid | ✓ | ✓ | `app.test.ts` |
| Screen readers: labelled map and rows, live announcement of the selection | ✓ | ✓ | `app.test.ts` |
| Reduced motion: transitions off under `prefers-reduced-motion` | ✓ | ✓ | `styles.css` |
| Visible focus on every control | ✓ | ✓ | `styles.css` (`:focus-visible`) |
| Print: light theme, A4 landscape, no controls | ✓ | n/a | `styles.css` |

Colours live in `viewer/src/palette.ts` and are written into CSS custom
properties at start-up; the Rust renderer keeps a copy that a test
compares.

## Building

```sh
cd viewer
npm ci
npm run build      # dist/ includes lazy 3D modules and an offline bundle
npm test           # unit, DOM, keyboard and axe tests
npm run size       # the initial-load budget
npm run typecheck
```

`viewer/dist/` is committed: the `rosetta` binary embeds `standalone.js`
and `app.css` for exports, so building Rust needs no Node. CI rebuilds it
and fails if it differs.

## Check the packaged explorer

On another machine, stop the existing server, update the Rosetta checkout
and use the startup launcher. The tracked viewer is embedded at build time.
A fresh clone needs Rust, Rustup and Python 3 for this command.

```sh
git switch viewer-shell
git pull --ff-only origin viewer-shell
python3 scripts/serve.py --direct ../your-repo --port 4319 --open
```

Check for the header slider, **Find on map** and **Ask Rosetta**. Visit
Data flow, switch between two journeys and compare the same step in
2D, 3D and Outline. Select a connection, check its evidence and return.
Different source revisions can produce different suggestions. Use the
[Fieldbook walkthrough](../fixtures/journeys/README.md) to reproduce
seven fixed routes without access to any private repository.

For optional automated browser coverage on macOS or Linux, provide a
Playwright installation and matching Chromium. The script exercises the
offline Fieldbook export with networking disabled, then starts a loopback
server on a random port with a test provider and the public Shop fixture.
It needs Python 3 for the provider. Run from the project root.

```sh
cargo build --locked -p rosetta-cli
cargo run --locked -p rosetta-cli --example replay -- fixtures/journeys html > /tmp/fieldbook.html
PLAYWRIGHT_CORE=/path/to/playwright-core CHROMIUM=/path/to/chromium \
  node viewer/scripts/explorer-smoke.cjs /tmp/fieldbook.html
```

Set `CAPTURES` to a local directory to save screenshots. Use `ROSETTA_BIN`
to check a different built executable. See the [agent guide](ask-rosetta.md)
to test an installed client separately.
