// A legend for every encoding (E6.6): the symbol of each kind of part,
// trails and footprints, ink and hatching for the selection and its reach,
// pins and note badges.
import { h, s } from "./dom";
import { footprints, icon } from "./ink";
import type { Archetype } from "./generated/bundle";
import { ARCHETYPES, ARCH_LABEL, ICON } from "./palette";

export function legend(label: (a: Archetype) => string = (a) => ARCH_LABEL[a], body = false): HTMLElement {
  const items = h("ul", { class: "legend-list" });
  for (const a of ARCHETYPES) {
    items.append(
      h(
        "li",
        {},
        swatch(s("g", { class: `part arch-${a}` }, icon(ICON[a], 0.1, 0.1, 0.8))),
        label(a),
      ),
    );
  }
  const line = (cls: string, label: string) =>
    h("li", {}, wide(s("g", { class: `edge ${cls}` }, s("path", { class: "trail", d: "M.1 .5H2.3" }))), label);
  const walk = (cls: string, label: string) => h("li", {}, wide(s("g", { class: `edge walked ${cls}` }, footprints(0, 0.32, 1.6, 0.32)), "0 0 1.6 0.64"), label);
  const room = (cls: string, tone: string | null, label: string, extra?: SVGElement) =>
    h(
      "li",
      {},
      swatch(s("g", { class: `part arch-compute ${cls}` }, s("rect", { class: "card", x: 0.08, y: 0.08, width: 0.84, height: 0.84 }), tone ? s("rect", { class: "tone", x: 0.08, y: 0.08, width: 0.84, height: 0.84, fill: `url(#${tone})` }) : null, s("rect", { class: "wall", x: 0.08, y: 0.08, width: 0.84, height: 0.84 }), extra)),
      label,
    );
  const lines = h(
    "ul",
    { class: "legend-list" },
    walk("", "A connection of the selected part, walked from its source to its target"),
    walk("inferred", "The same, inferred from code: open footprints, with confidence"),
    line("", "With every connection shown: declared in config (the selection's are still walked)"),
    line("inferred", "With every connection shown: inferred from code"),
    room("selected", null, "The selected part: flooded with ink"),
    room("hop-1", "hatch-1", "Within reach of the selection: hatched, finer with each of 3 hops"),
    room("faded", null, "Out of reach (faded)"),
    room("", null, "Pinned in place", s("circle", { class: "pin", cx: 0.72, cy: 0.28, r: 0.1 })),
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
    h("div", { class: "legend-body" }, h("h3", {}, "Parts"), items, h("p", { class: "muted small" }, "A wall ruled twice is a domain. A dotted fence is not a domain: external services line the right edge by category, actors and entry points the left."), h("h3", {}, "Connections and focus"), lines, h("h3", {}, "Reasons"), badges, ...real, h("h3", {}, "In the World"), city),
  );
}

function wide(content: SVGElement, viewBox = "0 0 2.5 1"): SVGSVGElement {
  return s("svg", { class: "swatch", viewBox, width: 55, height: 22, "aria-hidden": "true" }, content);
}

function swatch(content: SVGElement): SVGSVGElement {
  return s("svg", { class: "swatch", viewBox: "0 0 1 1", width: 22, height: 22, "aria-hidden": "true" }, content);
}
