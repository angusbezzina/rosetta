# The 3D World (E7)

Choose **Open Atlas** to reach World from the software explorer. The
[3D cutaway](viewer.md#software-explorer) shares the explorer's grouped
overview and guided steps. World shows the detailed repository layout.

The World is the exploration mode: the shared layout ([layout.md](layout.md))
extruded into buildings, drawn with three.js. It is a peer of the 2D Map,
not a replacement. Both draw the same coordinates, share the same
selection, search and reach, and a switch between them keeps your place.
The World is a separate chunk (about 210 KB gzipped) that loads only when
it opens. Without WebGL it says so and points to the Map.

The World used to be called the City. `view=city` in a link and
`default = "city"` in `.rosetta/atlas.toml` still open it. The default
skin keeps the name `city`, because it draws a city.

```
viewer/src/world/
  model.ts      layout rectangles → boxes, region ground plates (no three.js)
  lod.ts        semantic zoom levels with hysteresis; on-screen district sizes
  pick.ts       BVH over layout boxes; ray picking
  channels.ts   edges as roads, pipes and data lines, bundled between districts
  walls.ts      boundaries as walls, crossings as gates
  skins.ts      the skin contract, the city skin and a blocks skin
  scene.ts      the three.js scene, instanced, with no renderer (tested in Node)
  view.ts       WebGL, camera, labels, hover, keyboard, morphs
```

## Skins (E7.1)

A skin turns layout boxes into instanced geometry and does nothing else:
one geometry per kind, filling the unit box. The scene scales each
geometry to its part's box. Picking, LOD, edges, walls and labels never
look at a skin, so skins swap freely: `#skin=blocks` shows plain blocks,
and `registerSkin()` adds more. A test swaps in a new skin with no other
code changes.

The **city skin** draws all twelve kinds:

| Kind | Building |
|---|---|
| service | a tower with a setback crown |
| worker | a works hall with a chimney |
| frontend | a shopfront under an awning |
| function | a kiosk with a pyramid roof |
| entry | a gateway arch |
| actor | a standing figure |
| datastore | a tank with a domed top |
| cache | a squat drum |
| queue | a ridged conveyor |
| object storage | a barrel-roofed warehouse |
| external | a dock with a crane |
| package | a crate with a lid |

Height comes from the kind and grows with the part's size bucket.
Colours are the Map's, from the same palette.

## Camera and glide-to (E7.2)

The camera uses `camera-controls`: drag to orbit, right-drag to pan,
scroll to zoom towards the cursor. Selecting a part from the World, the
Outline or search glides the camera to it with an eased fit-to-box
(about 0.25 s smoothing, landing well under a second). Under
`prefers-reduced-motion` the camera cuts instead of gliding, and the
projection morph and the opening tilt are skipped.

Keyboard: the arrow keys move to the nearest part in that direction, `F`
or `0` fits, `+` and `-` zoom, Enter opens details and Escape clears.

## Semantic zoom (E7.3)

Each district is drawn at one of three levels, chosen by its on-screen
size, with hysteresis so it doesn't flicker at a threshold:

| Level | Enters at | Leaves below | Drawn as |
|---|---|---|---|
| 0, context | – | – | the district as one block |
| 1, containers | 60 px | 45 px | its parts as plain blocks |
| 2, components | 200 px | 150 px | its parts in the skin, with names |

Off-screen districts drop to context. Docks and gates are always drawn in
full. Instanced meshes are refilled only when a level changes, so a
steady frame costs well under a millisecond of CPU.

## Picking (E7.4)

Hover and selection ray-cast against a BVH built over the parts' layout
boxes, never over skin meshes. What you hover is the part whose layout
rectangle is under the cursor, the same part the Map would select there.
A parity test fires a ray down through, and at an angle onto, every
part's card and expects that part back.

## Edges on demand (E7.5)

No edges are drawn until asked for: the selection's connections, all of
them, or none, as on the Map.

| Edge | Drawn as |
|---|---|
| calls | a road on the ground |
| publishes, consumes | a raised pipe |
| reads, writes | an arc that drops into the store's roof |

Inferred edges are faint or dashed. Edges between districts are bundled:
each leaves its district through the point on its edge facing the other
district, so many edges between two districts share one channel.

## Hosting foundations and boundary walls (E7.6)

Every building stands on a plinth coloured by the provider it runs on,
with a stable colour per provider. The hover tip names the provider and
runtime. Each `[[boundary]]` in `atlas.toml` stands as a translucent wall
around what it protects, a domain's district or one part. Every edge
that crosses it is a post in the wall: green when allowed by `except`,
red when the boundary forbids it (and `rosetta check` fails on it).

## Map–World morph (E7.7)

The Map and the World share coordinates, so switching is a camera move.
The World opens top-down over exactly what the Map showed, then tilts.
Back on the Map, it opens over what the World looked at. Selection and
search are shared state, so they survive the switch.

Switching the grouping (by domain, or by where it runs) morphs the World:
every building keeps its shape, colour and name, and slides to its new
place (D6).

## Performance (E7.8)

`viewer/test/world.test.ts` builds a 15,000-part world in Node and flies a
camera in over it. CI fails if any of these regress:

| Budget | Limit | Typical |
|---|---|---|
| Instances drawn in an overview | ≤ 15,000 | about 4,400 |
| Draw calls | ≤ 40 | 10 |
| Scene build | < 3 s | about 0.1 s |
| CPU per steady frame | < 2 ms | about 0.2 ms |
| CPU per frame that changes levels | < 25 ms | about 4 ms |

CI has no GPU, so frame rate on integrated graphics is measured by hand:
open the World with `#stats=1`, which overlays fps, instances, draw calls
and frame time. The budget is 60 fps with 15,000 visible instances.
