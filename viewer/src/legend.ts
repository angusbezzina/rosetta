// A legend for every encoding (E6.6): archetype colour and glyph, edge
// styles, blast-radius fading, pins and note badges.
import { h, s } from "./dom";
import type { Archetype } from "./generated/bundle";
import { ARCHETYPES, ARCH_LABEL, GLYPH } from "./palette";

export function legend(label: (a: Archetype) => string = (a) => ARCH_LABEL[a], body = false): HTMLElement {
  const items = h("ul", { class: "legend-list" });
  for (const a of ARCHETYPES) {
    items.append(
      h(
        "li",
        {},
        swatch(s("g", { class: `part arch-${a}` }, s("rect", { class: "card", x: 0.05, y: 0.05, width: 0.9, height: 0.9, rx: 0.15 }), s("path", { class: "glyph", d: GLYPH[a], transform: "translate(.15 .15) scale(.7)" }))),
        label(a),
      ),
    );
  }
  const line = (cls: string, label: string) =>
    h("li", {}, swatch(s("g", { class: `edge ${cls}` }, s("line", { x1: 0.05, y1: 0.5, x2: 0.95, y2: 0.5 }))), label);
  const lines = h(
    "ul",
    { class: "legend-list" },
    line("", "Declared connection (in config)"),
    line("inferred", "Inferred connection, with confidence"),
    h("li", {}, swatch(s("g", { class: "part arch-compute hop-1" }, s("rect", { class: "card", x: 0.05, y: 0.05, width: 0.9, height: 0.9, rx: 0.15 }))), "Within reach of the selection (1–3 hops)"),
    h("li", {}, swatch(s("g", { class: "part arch-compute faded" }, s("rect", { class: "card", x: 0.05, y: 0.05, width: 0.9, height: 0.9, rx: 0.15 }))), "Out of reach (faded)"),
    h("li", {}, swatch(s("g", { class: "part arch-compute" }, s("rect", { class: "card", x: 0.05, y: 0.05, width: 0.9, height: 0.9, rx: 0.15 }), s("circle", { class: "pin", cx: 0.75, cy: 0.25, r: 0.1 }))), "Pinned in place"),
  );
  const badges = h(
    "ul",
    { class: "legend-list" },
    h("li", {}, h("span", { class: "badge proposed" }, "proposed"), " awaiting human review"),
    h("li", {}, h("span", { class: "badge stale" }, "may be stale"), " not reviewed lately, or the part changed"),
    h("li", {}, h("span", { class: "badge inferred" }, "inferred"), " derived from code, not stated in config"),
  );
  const city = h(
    "ul",
    { class: "legend-list" },
    h("li", {}, "Buildings: towers are services, halls with chimneys workers, kiosks functions, tanks and drums stores, conveyors queues, barrel-roofed warehouses object storage, crates packages, cranes external services, arches entry points, figures actors."),
    h("li", {}, "Height grows with how much a part holds; plinth colour shows the provider it runs on."),
    h("li", {}, "Roads on the ground are calls; raised pipes are messages through queues; arcs into roofs are reads and writes. Dashed or faint means inferred."),
    h("li", {}, "Translucent walls are boundaries; a green post is an allowed crossing, a red one a crossing the boundary forbids."),
    h("li", {}, "Far away, a district is one block; closer, plain blocks; close up, buildings and names."),
  );
  // A product with a body: what the real-shape drawings mean.
  const real = body
    ? [
        h("h3", {}, "In its real shape"),
        h(
          "ul",
          { class: "legend-list" },
          h("li", {}, swatch(s("g", { class: "part given arch-store" }, s("rect", { class: "card", x: 0.05, y: 0.25, width: 0.9, height: 0.5 }))), "Solid edge: the part's true outline, to scale"),
          h("li", {}, swatch(s("g", { class: "part given bone arch-store" }, s("rect", { class: "card", x: 0.05, y: 0.25, width: 0.9, height: 0.5 }))), "Dashed edge: a bar between the part's joints, where its shape is a mesh or missing"),
          h("li", {}, swatch(s("g", { class: "part given mark arch-function" }, s("circle", { class: "card", cx: 0.5, cy: 0.5, r: 0.28 }))), "Circle: a joint"),
        ),
      ]
    : [];
  return h(
    "details",
    { class: "legend" },
    h("summary", {}, "Legend"),
    h("div", { class: "legend-body" }, h("h3", {}, "Parts"), items, h("h3", {}, "Connections and focus"), lines, h("h3", {}, "Reasons"), badges, ...real, h("h3", {}, "In the City"), city, h("p", { class: "muted small" }, "External services line the right edge by category; actors and entry points the left.")),
  );
}

function swatch(content: SVGElement): SVGSVGElement {
  return s("svg", { class: "swatch", viewBox: "0 0 1 1", width: 22, height: 22, "aria-hidden": "true" }, content);
}
