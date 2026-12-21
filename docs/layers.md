# Layers, environments and tours

## Explore a repository

On first use, a software atlas opens in Map unless the project chooses a
different view. Explicit links take priority. **Overview**
returns to the whole repository in the current view and grouping. Its
inventory separates products and entry points from services, stores,
providers and supporting code. Expand a group to inspect any part.
The inventory counts graph parts. One app targeting three browsers
contributes one entry.

Try the [synthetic Fieldbook example](../fixtures/journeys/README.md).
In the [software explorer](viewer.md#software-explorer), slide between
**Structure**, **Data flow**, **Infrastructure** and **Deployment**.
The header slider changes the connections shown. Open **Filters** for
Platforms, Capabilities, Environment and More layers. **More layers** adds details
to the current view. Infrastructure initially shows all stages, including
hosts without a stage. Use **Environment** to choose a particular stage.

Choose **Capabilities → Send to a group**, then compare **Desktop** and
**iOS (iPhone)** in **Platforms**. The two starts share an editor and have
different device hosts. Add **Data flow** and **Records & storage** to
see how the draft reaches a replica. Select a part to read its full
layer values and supporting references. Select **Outline** to compare
the same information in columns.

- **Platforms** matches any checked target. Type to narrow the list.
  Parts with no known target remain visible for context. **All platforms**
  clears this filter.
- **Capabilities** highlights matching entry points and their recorded
  paths. A declared action can exist without a tour. If several tours
  start at one part, an action needs an exact title match to select one.
  A single tour at a declared start provides its candidate path. A guided
  tour pauses the comparison until **Back to comparison**.
- **Find on map** looks beyond the active filters. It includes product terms,
  accepted glossary aliases, targets, hosts and tour titles. Repository
  exclusions in `[view].hidden` stay excluded. A filtered selection
  retains its identity and offers **Reveal**. A removed or ambiguous
  selection gets an explanation instead.
- In the detailed Atlas, **Fit selection** centres the selected card or Outline row. Narrow
  screens zoom into a selected card automatically. The compass fits the
  whole Map without dropping the selection.
- **More layers** (**Layers** in the detailed Atlas) adds descriptions. **Only** isolates
  one information layer while keeping explicit graph visibility choices.
  **Reset layers** restores the overlay defaults. **Group by**, in
  **Display** on phones, changes the actual layout.

A link can carry the view, platform set, capability, environment, layers,
selection and tour step. For example,
`#view=map&sel=svc:phone&platforms=desktop,ios&capability=Send+to+a+group&layers=flow,records`.
Use the browser's Back and Forward buttons to revisit earlier selections.
Live updates preserve a valid selection and indicate when it no longer
resolves. Under `rosetta atlas serve`, **More options → Review → Preview change** shows
how an orphan's replacement affects visible notes, terms, boundaries
and tours. **Undo preview** discards the local copy. Submitting writes
the overlay for review, including matching references outside the
preview. A newer live revision invalidates the preview. Offline exports
have no write controls.

## Information layers

Map and Outline share an index of graph IDs, aliases and directional
connections. A connection's identity is its source, kind and target.
Each layer has a legend. Short labels appear where there is room on a
card. Select a part for the full descriptions in Details. Project
attributes are optional. A missing host or capability is unknown.

| Layer | Link value | What to look for |
|---|---|---|
| Platforms | `platforms` | OS and browser targets, host, surface, adapter and shared implementation |
| Capabilities | `capabilities` | Entry actions, their availability and reason, and tours with gaps |
| Data flow | `flow` | Direction, action, protocol, payload, conditions and evidence basis |
| Compute | `compute` | Service and worker roles, executable, runtime and scope |
| Records & storage | `records` | Replicas, primary records, indexes, attachments, backing and supported accesses |
| Integrated services | `integrations` | Provider purpose, incoming callbacks, outgoing requests and missing evidence |
| Infrastructure | `infrastructure` | Hosting provider and region for the chosen stage, including unresolved bindings |
| Deployment | `deployment` | Build inputs, generated clients, packaging, deployment jobs and distribution channels |

The eight layers compose. Data flow asks for lines even if ordinary
connections are off. Direction follows the graph, so a read points from
the reader to its store. Dashed lines mark publishing and consuming.
Dotted lines mark inferred connections. A route has a heavier outline.
The active path only uses explicit, evidenced connections. An import,
environment variable alone, package dependency, or deployment membership
cannot establish a runtime call. Agent-only proposals, missing references
and references the live resolver marks stale, ambiguous or withheld leave
a gap. A redacted export can therefore show less than the local atlas.

For bundles produced from other tools, the viewer reads comma-separated
`ships_as`, `platforms` and `runtime_role` attributes. Optional facts include
`host`, `surface`, `adapter`, `shared`, `capability`, `availability`, `reason`,
`scope`, `storage`, `backing`, `purpose` and `category`. Edges can supply
`action`, `protocol`, `payload`, `condition` and `purpose`. These are display
facts. A shared library does not grant any entry action. Legacy bundles
can describe a product shape without specifying its exact targets.

### Context and graph visibility

Ownership and Hosting share a tint, so choosing either replaces the other.
Why coverage badges distinguish accepted, proposed, possibly stale and
missing reasons. Failing checks outlines identify parts in the bundle's
findings. Glossary terms label their referenced parts. These existing
channels also serve World in the detailed Atlas. The illustrated map and
cutaway share the same landmarks, numbered stops and directed arrows.
A label shows the first applicable mark. Select the part to read all
enabled layers.

A graph layer, such as `delivery`, controls whole parts. The repository
can enable it with `[view] layers = { delivery = true }`. Deployment also
shows delivery parts unless explicitly hidden. Old links such as
`#layers=why,hosting,delivery` keep that meaning. Use
`#layers=deployment,-delivery` to inspect release information without CI
parts. Hidden cards keep their lots.

## Environments

**Display → Environment** chooses a stage. Production (`prod`,
`production` or `live`) is preferred when present. A dashed, faded part
has a different declared stage. A highlighted part in another stage
has no production binding. Parts without stage metadata stay neutral.
The Outline spells out these differences. Configuration is evidence
of intended hosting. Confirming activity requires observations.
A `ships_to` channel describes distribution only. The `environments`
fixture has a production replica and cache plus a staging debug console.

## Tours

A tour lives in `.rosetta/tours/<id>.toml`. Earlier tours with plain
steps still play in their suggested order. To describe a handoff,
give the receiving step a `via` table pointing to a previously visited
source and a supported edge kind. See the [tour schema](overlay-schema.md#toursidtoml)
for the complete fields.

```toml
id = "capture"
title = "Clip a page"

[[step]]
target = "svc:clip"
text = "Select a passage in the extension."

[[step]]
target = "svc:daemon"
via = { from = "svc:clip", kind = "calls" }
condition = "Paired and running"
text = "Send the selection to the local service."
outcome = "Submitted"
gap = "Submission alone cannot establish indexing."
```

Choose a journey beside the map, or use **Tours** under **Open Atlas**.
When the repo has no authored tour, [suggested journeys](auto-journeys.md)
can point to relevant source locations. Use **Previous**, **Next step** or
the arrow keys. Escape ends playback. Inspect another part and choose
**Return to step** to resume. A link such as `#tour=clip&step=2` opens the
third step. With a local server, **Open Atlas → Tours → Record a tour…**
saves plain steps for review. Add sourced handoffs
in the overlay.

With `[outputs] tours = "docs/tours"`, `rosetta atlas build` writes
Markdown and Mermaid sequence diagrams. Arrows require explicit
supported handoffs. Suggested order is labelled separately. ATLAS.md
also includes the steps. Use `atlas build --check` and `rosetta check`
to detect stale generated files.
