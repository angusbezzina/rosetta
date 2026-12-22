# Layout: where things go on the map (E5)

The 2D Map, the 3D World and PR images all draw the same coordinates (D4),
so switching views never loses your place. Position belongs to the
layout. Layers and skins never move anything. The engine is
`crates/layout`. `rosetta atlas layout` prints its output as JSON, typed
for the viewer in `schema/layout.schema.json` and
`viewer/src/generated/layout.ts`.

```sh
rosetta atlas layout [ROOT] [--projection logical|deployment] [--fresh]
```

## Lots, districts, docks and gates

The plane is a grid of **lots**, one unit each, with `y` growing southwards.

```
 gates            districts (logical projection)                docks
┌──────┐   ┌───────────────┐ ┌──────────┐ ┌──────────┐   ┌────────────┐
│actor │   │ billing       │ │ catalog  │ │ checkout │   │ payments   │
│actor │   │ ▣▣ ▣▣ ▢ ·  ·  │ │ ▣▣ ▤ ·   │ │ ▣▣ ▣▣ ·  │   │  stripe    │
├──────┤   │ ▣▣ ▣▣ ▢ ·  ·  │ │ ▣▣ ▤ ·   │ │ ▣▣ ▣▣ ·  │   ├────────────┤
│entry │   └───────────────┘ └──────────┘ └──────────┘   │ email      │
└──────┘   ┌───────────────────┐ ┌─────────────┐          │  postmark  │
           │ identity          │ │ Unassigned  │          └────────────┘
           └───────────────────┘ └─────────────┘
              · vacant lot
```

| Thing | What | Where |
|---|---|---|
| **Part on a lot** | frontends, services, workers, functions, stores, queues, buckets, packages | inside its domain's district |
| **District** | one per domain; parts with no domain share *Unassigned* | ordered strip treemap |
| **Dock** | an external service | east edge, grouped by category |
| **Gate** | an actor or entry point | west edge: actors, then entry points |

### Footprints (E5.1)

A part's footprint comes from its **archetype**, a skin-neutral shape
class, and its **size bucket**:

| Archetype | Kinds | Base footprint |
|---|---|---|
| `interface` | frontend | 2×2 |
| `compute` | service, worker | 2×2 |
| `store` | datastore, cache | 2×2 |
| `stream` | queue | 2×1 |
| `blob` | object storage | 2×1 |
| `function` | function | 1×1 |
| `library` | package | 1×1 |
| `external` | external (dock) | 3×1 |
| `gate` | actor, entry | 3×1 |

Size buckets come from the part's own grouped resources (`members`): 0–2
gives bucket 1, 3–9 gives bucket 2, and 10 or more gives bucket 3. Each
bucket above 1 adds a lot to both sides. Docks and gates have one size.
Edges never change a footprint, so a new connection elsewhere can never
make a part grow and push its neighbours around.

### Districts as an ordered strip treemap (E5.1)

On a fresh software map, two or more frontends with explicit platform
metadata and fallback domains enable grouping by architectural role.
Products, on-device work, hosted compute, other compute, records,
supporting code and distribution get separate districts where present.
Authored domains, gates and docks keep their usual placement. A layout
lock retains the grouping choice even if a product disappears. Use
`atlas layout --fresh` to inspect a new grouping before updating a lock.

The interactive Map routes focused connections around occupied lots
on a half-lot grid. A grid above 40,000 cells, a projection with physical
units or an unreachable route uses the ordinary arc. Filtering and
highlighting reuse the same layout.

Inside a district, parts are ordered by archetype and then by ID. They are
packed in reading order by first fit into a square-ish block that keeps at
least **12.5% of its lots vacant**.

Districts are ordered by `[layout] order` in `atlas.toml`, then by domain
ID, with *Unassigned* last. They are laid left to right in strips about as
wide as the whole map is tall. Every district in a strip takes the
strip's height, which leaves more vacant lots, and a one-lot road runs
between districts.

### Vacant lots, local relayout and pins (E5.2)

`rosetta atlas build` writes `.rosetta/layout.lock`: the plane's width,
every district's rectangle and every part's lot. The next build starts
from it:

1. Every part stays on its lot, and every district keeps its rectangle.
2. A new part takes the first vacant lot in its district, in reading order.
3. A district that has run out of vacant lots is repacked inside its own
   rectangle.
4. If that still doesn't fit, the district alone moves to a new strip
   below the others, and its old ground is left empty.

Nothing outside the district moves. A removed part leaves a vacant lot. A
new domain gets a new district in a strip below the others. To compact the
map, delete `layout.lock` and build again (or preview with `--fresh`).

The lock is generated, so `rosetta atlas build --check` and the
`generated` rule of `rosetta check` fail on a hand edit or a stale lock.
While the shape itself is stale, the shape rules report it instead.

Pins live in `atlas.toml`:

```toml
[[layout.pin]]
part = "svc:checkout-api"
at = [0, 0]          # [column, row] from the district's north-west corner
```

A pin wins over the lock. If it falls past the district's edge, the
district is laid out again around it. A pin that can't be honoured
because another pin holds the lot is reported by `atlas build` as
`layout: pin on … not honoured`.

### Docks and gates (E5.3)

Docks line the east edge, two lots east of the plane. They are grouped by
registry category in a fixed order: payments, commerce, auth, email,
messaging, …, observability, …, devtools. Unknown categories follow
alphabetically, then `other`; the full list is `DOCK_ORDER` in
`crates/layout/src/perimeter.rs`. Within a category, docks are ordered by
ID. Gates line the west edge the same way: actors, then entry points.

A file of docks or gates wraps into a new column at a depth set by the
plane's width, which the lock keeps, so new districts never reshuffle the
docks. A group never splits across columns unless it is taller than one.

### Deployment projection (E5.5, D6)

The deployment projection is a second stable layout: regions are nested
provider › account › region, and parts sit on lots inside them. Each
level is ordered by key and laid out in strips, with *(unhosted)*,
*(any account)* and *(any region)* last.

A part sits under the environment its `runs_on` edge names. When it has
several, it takes the first by provider, account, region and ID. The
account comes from the environment's `account`. Terraform fills it from
the default provider's `project` (Google), `allowed_account_ids` (AWS) or
`subscription_id` (Azure).

Every part keeps its ID, footprint and archetype in both projections, so
the viewer can morph one into the other with every building keeping its
shape, colour and label. The deployment projection is a pure function of
the graph and has no lock. Grouping by hosting is the one sanctioned
change of structure.

## Parts inside parts

A part with parts inside it is a small district of its own. Its footprint
is what its children need, packed in the stable order (archetype, then
ID), plus a border of one lot; a child is at least three lots wide, room
for its name. Children are placed with slot `inside` and `region` set to
the parent's ID, in both projections. `layout.lock` records them, and a
rebuild keeps each child on its lot inside its parent: adding a child
moves no sibling, and moves nothing inside any other parent. A parent that
grows is handled as any part whose footprint changed. Docks and gates
stand in single file and do not open.

## Given placement

The projections above are **assigned**: Rosetta decides where parts go,
on lots. A **given** projection puts each part where its source says it
is. The robot profile's `body` is the one given projection so far.

| | Assigned | Given |
|---|---|---|
| Who decides positions | Rosetta | the source file |
| Coordinates | lots | whole millimetres (`unit = "mm"` on the layout) |
| `layout.lock` | yes (logical) | never: it is a pure function of the source |
| Pins | yes | do not apply |
| Stability | the guarantees below | the source's; Rosetta moves nothing |

In a given layout each part has a `pose` (`at`: its origin in the unit,
`rot`: a unit quaternion `[w, x, y, z]` rounded to six places) and still
has a `rect`: its bounding rectangle seen from the side (x across, z up),
so the Map, picking and exported images work unchanged. The root is the
frame around its parts; everything else has slot `inside`. Each part also
has an `outline`: the convex polygon of its shape in that plane, so a
tilted link is drawn tilted and `rect` is only its bounding box. A part with no
shape, or a mesh (which Rosetta never opens), is drawn as a **bone**: a
40 mm bar from its own origin to each joint it carries, listed in `bones`.
A bone shows where the part reaches, from the file's joint origins; it is
a schematic, not the part's outline, so it has a dashed edge on the Map
and in exported images, is see-through in the 3D Model, and the panel says
so. With no joint to reach to, such a part is a 40 mm mark. The bundle
carries the layout as `layouts.body`, and one more per named pose in
`layouts.poses` (by variant ID); both are absent when no selected profile
gives positions.

## Guarantees (E5.4)

`crates/layout/tests/stability.rs` checks these properties over 200
generated products:

- **Valid:** every part lies inside its region, no two parts overlap, no
  two top-level regions overlap, and a fresh district keeps ≥ 12.5% vacant.
- **Deterministic:** the same graph gives the same layout, whatever the
  order of its nodes and edges.
- **Idempotent:** a build from its own lock changes nothing.
- **Stable:** adding parts one build at a time, each with a new
  connection, moves nothing outside the receiving district. Removing a part
  moves no other part on a lot. Docks and gates close up, since they stand
  in single file.
- **Pins:** a pinned part sits on its pin and stays there through the lock.
- **Identity:** both projections place the same parts with the same
  footprints and archetypes.

`crates/layout/tests/fixtures.rs` lays out every fixture: every external
lands on a dock and every actor or entry point on a gate, deterministically.

`crates/layout/tests/perf.rs` is the performance budget: 100,000 parts in
200 domains, laid out fresh and from the lock, each in under a second. It
runs in release in CI. It takes about 60 ms fresh and 100 ms from the
lock on a laptop.

## The document

`rosetta atlas layout` prints `{ "logical": Layout, "deployment": Layout }`:

| Field | Meaning |
|---|---|
| `width` | the plane's width; docks sit east of it, gates west |
| `bounds` | everything drawn |
| `regions[]` | `id`, `label`, `kind` (`district`, `docks`, `gates`, `provider`, `account`, `region`), `parent`, `rect`, `used` lots |
| `parts[]` | `id`, `kind`, `archetype`, `slot` (`lot`, `dock`, `gate`), `region`, `rect`, `pinned` |
| `warnings[]` | pins that could not be honoured |

Both lists are sorted by ID. Rectangles are `{x, y, w, h}` in lots.
