---
version: 1
slug: "viewer-src-styles-css"
primary_target: "viewer/src/styles.css"
related_targets: ["viewer/src/map.ts","viewer/src/app.ts"]
---

# Viewer (Map, Outline, panel and bar)

Scope: the whole viewer shell and the 2D Map. Mode: Operate. Code-led.
Reader: anyone who comes into the project; no knowledge of the code assumed.
Task: find a part, see what it connects to, read why it exists.
Untouched: layout coordinates, state and URL hash, keyboard model, ARIA roles, the 3D views beyond palette, the Rust SVG renderer (second PR).
Would feel wrong: ornament that hides names, colour as the only cue, a costume over the old cards.

## Direction contract

THESIS: The system is a building you can walk. Parts are rooms, domains are wings, connections are trails of footprints. It refuses the dashboard of coloured cards joined by arrows.

OWN-WORLD: One indigo ink on mottled parchment (night: pale ink on deep indigo). Double-ruled walls with draughtsman's overshoot at the corners, hatching for tone, IM Fell lettering with small caps for wings and italics for notes. Lucide line icons, redrawn in the same ink, are the only symbol set. Colour appears only as a translucent wash when a layer is switched on.

STORY: The reader sees the wings, picks a room, and watches the trails walk out to what it touches; the side sheet says what it is and why.

FIRST VIEWPORT: The Map fills the sheet edge to edge. A title cartouche sits top right with the product's name and what the map is grouped by. A compass rose bottom right is the fit and zoom control. The bar above is one ruled strip; the selected tab is an ink block with reversed lettering. Primary action: select a room.

SIGNATURE INTERACTION: Selecting a room floods it with ink, lettering reversed out; rooms within reach take hatching that thins with each hop; footprints step along each connection from source to target.

FORM: seed: none (pinned) — "make it look more like a Harry Potter style marauder's map", "Replace both" themes, "Whole viewer".

FINISH: unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Shell pass (header and details rail), 2026-12-05

Scope: the header, its menus and the details rail. Refinement inside the same world; the Map's drawing is untouched.
Owner's brief: make the header and the right rail more user friendly; the rail must open and close; Outline is the first view; City is renamed World; controls are built on ui-sdk.
Decisions:
- One row at 1440 px: name, views, search, Group by (every option in sight), then View, Layers, Tours, Glossary, Print, Details.
- Rarely changed settings (Connections, Reach, Pose, Environment, Sheet) live in the View menu.
- One button vocabulary: a ruled box that fills with ink when held, pressed or open, the same as the selected view.
- Control labels are in the body face; the display face is kept for the product name, the views and section headings.
- The rail's sections fold and remember their state. Why and the connections come first; Facts and Evidence start folded.
- Closed rail: the Map takes the room; a tab on its right edge, named for the selection, reopens it.
FINISH: every control reachable and named by keyboard; no wrap at 1440 px; nothing hidden behind hover.
