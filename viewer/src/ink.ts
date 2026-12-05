// The map's pen: everything the 2D Map draws by hand. Walls ruled with a
// draughtsman's overshoot, symbols in the same ink, hatching for tone,
// footprints along a connection, the title cartouche and the compass rose.
// All of it is deterministic: the same part is drawn the same way each time.
import type { IconNode } from "lucide";
import { h, s } from "./dom";

/** A steady number in [-1, 1] from a seed and an index. */
export function jitter(seed: string, i: number): number {
  let x = 2166136261 ^ i;
  for (let k = 0; k < seed.length; k++) {
    x ^= seed.charCodeAt(k);
    x = Math.imul(x, 16777619);
  }
  x ^= x >>> 13;
  x = Math.imul(x, 0x5bd1e995);
  x ^= x >>> 15;
  return ((x >>> 0) / 0xffffffff) * 2 - 1;
}

const r3 = (n: number): number => Math.round(n * 1000) / 1000;

/**
 * A rectangle ruled by hand: four strokes, each bowed a hair and run a
 * little past the corner, as a pen does against a straight edge.
 */
export function ruled(x: number, y: number, w: number, h: number, seed: string): string {
  const reach = Math.min(0.09, Math.min(w, h) * 0.12);
  const bow = Math.min(0.03, Math.min(w, h) * 0.02);
  const sides: [number, number, number, number][] = [
    [x, y, x + w, y],
    [x + w, y, x + w, y + h],
    [x + w, y + h, x, y + h],
    [x, y + h, x, y],
  ];
  return sides
    .map(([x1, y1, x2, y2], i) => {
      const len = Math.hypot(x2 - x1, y2 - y1) || 1;
      const ux = (x2 - x1) / len;
      const uy = (y2 - y1) / len;
      const a = reach * (0.35 + 0.65 * Math.abs(jitter(seed, i * 3)));
      const b = reach * (0.35 + 0.65 * Math.abs(jitter(seed, i * 3 + 1)));
      const k = bow * jitter(seed, i * 3 + 2);
      const mx = (x1 + x2) / 2 - uy * k;
      const my = (y1 + y2) / 2 + ux * k;
      return `M${r3(x1 - ux * a)} ${r3(y1 - uy * a)}Q${r3(mx)} ${r3(my)} ${r3(x2 + ux * b)} ${r3(y2 + uy * b)}`;
    })
    .join("");
}

/** A Lucide icon at `(x, y)`, `size` across, drawn with the map's pen. */
export function icon(node: IconNode, x: number, y: number, size: number, cls = "glyph"): SVGGElement {
  const g = s("g", { class: cls, transform: `translate(${r3(x)} ${r3(y)}) scale(${r3(size / 24)})` });
  for (const [tag, attrs] of node) g.append(s(tag as keyof SVGElementTagNameMap, attrs as Record<string, string | number>));
  return g;
}

/** A Lucide icon as a small standalone picture, for buttons and lists. */
export function iconSvg(node: IconNode, size = 16): SVGSVGElement {
  const svg = s("svg", { class: "ico", viewBox: "0 0 24 24", width: size, height: size, "aria-hidden": "true" });
  for (const [tag, attrs] of node) svg.append(s(tag as keyof SVGElementTagNameMap, attrs as Record<string, string | number>));
  return svg;
}

/** Hatching for tone: three weights, the densest for what is nearest. */
export function hatches(): SVGElement[] {
  return ([0.14, 0.26, 0.44] as const).map((gap, i) =>
    s(
      "pattern",
      { id: `hatch-${i + 1}`, class: "hatch", patternUnits: "userSpaceOnUse", width: gap, height: gap, patternTransform: "rotate(38)" },
      s("path", { d: `M0 0V${gap}` }),
    ),
  );
}

/** The gentle arc a trail follows between two points. */
export function arc(x1: number, y1: number, x2: number, y2: number): { d: string; at: (t: number) => [number, number, number] } {
  const len = Math.hypot(x2 - x1, y2 - y1) || 1;
  const sag = Math.min(0.9, len * 0.07);
  const cx = (x1 + x2) / 2 + ((y2 - y1) / len) * sag;
  const cy = (y1 + y2) / 2 - ((x2 - x1) / len) * sag;
  const at = (t: number): [number, number, number] => {
    const u = 1 - t;
    const px = u * u * x1 + 2 * u * t * cx + t * t * x2;
    const py = u * u * y1 + 2 * u * t * cy + t * t * y2;
    const dx = 2 * u * (cx - x1) + 2 * t * (x2 - cx);
    const dy = 2 * u * (cy - y1) + 2 * t * (y2 - cy);
    return [px, py, (Math.atan2(dy, dx) * 180) / Math.PI];
  };
  return { d: `M${r3(x1)} ${r3(y1)}Q${r3(cx)} ${r3(cy)} ${r3(x2)} ${r3(y2)}`, at };
}

/** One footprint, toe towards +x: a sole and a heel. */
const FOOT = "M.15 0a.085 .05 0 1 1-.17 0a.085 .05 0 1 1 .17 0zM-.05 0a.036 .04 0 1 1-.072 0a.036 .04 0 1 1 .072 0z";
const MAX_STEPS = 36;

/**
 * Footprints walking a trail from its start to its end, left foot then
 * right. Each carries its delay as `--d`, so they appear in order and the
 * whole walk takes about half a second however long it is.
 */
export function footprints(x1: number, y1: number, x2: number, y2: number): SVGGElement {
  const g = s("g", { class: "steps" });
  const a = arc(x1, y1, x2, y2);
  const len = Math.hypot(x2 - x1, y2 - y1);
  const n = Math.max(1, Math.min(MAX_STEPS, Math.floor((len - 0.3) / 0.46)));
  for (let i = 0; i < n; i++) {
    const [px, py, deg] = a.at((i + 0.7) / (n + 0.4));
    const side = i % 2 ? 0.095 : -0.095;
    const rad = (deg * Math.PI) / 180;
    const fx = px - Math.sin(rad) * side;
    const fy = py + Math.cos(rad) * side;
    g.append(s("path", { d: FOOT, class: "step", style: `--d:${Math.round(i * Math.min(34, 520 / n))}ms`, transform: `translate(${r3(fx)} ${r3(fy)}) rotate(${r3(deg + (i % 2 ? 9 : -9))}) scale(1.45)` }));
  }
  return g;
}

/**
 * The title cartouche: the product's name on a ribbon, with a line above
 * and below it. `sub` says what the map is drawn by.
 */
export function cartouche(name: string, sub: string): HTMLElement {
  const title = name.toUpperCase();
  const band = Math.max(150, Math.min(360, title.length * 15 + 56));
  const tail = 30;
  const W = band + tail * 2;
  const H = 96;
  const top = 30;
  const bot = 62;
  const x0 = tail;
  const x1 = tail + band;
  const svg = s("svg", { class: "cartouche-art", viewBox: `0 0 ${W} ${H}`, width: W, height: H });
  // The tails sit behind the band, a step lower, each cut to a swallowtail.
  const tailPath = (x: number, dir: 1 | -1) => `M${x} ${top + 8}h${dir * tail}l${-dir * 10} ${(bot - top) / 2}l${dir * 10} ${(bot - top) / 2}h${-dir * tail}z`;
  // The fold: a small dark turn-under joining band and tail.
  const fold = (x: number, dir: 1 | -1) => `M${x} ${bot}h${dir * 9}v8z`;
  svg.append(
    s("path", { class: "ribbon tail", d: tailPath(x0 + 9, -1) }),
    s("path", { class: "ribbon tail", d: tailPath(x1 - 9, 1) }),
    s("path", { class: "ribbon fold", d: fold(x0, 1) }),
    s("path", { class: "ribbon fold", d: fold(x1, -1) }),
    s("path", { class: "ribbon band", d: `M${x0} ${top}Q${W / 2} ${top - 5} ${x1} ${top}V${bot}Q${W / 2} ${bot - 5} ${x0} ${bot}z` }),
    s("path", { class: "ribbon rule", d: `M${x0 + 8} ${top + 4.5}Q${W / 2} ${top - 0.5} ${x1 - 8} ${top + 4.5}M${x0 + 8} ${bot - 4.5}Q${W / 2} ${bot - 9.5} ${x1 - 8} ${bot - 4.5}` }),
    s("text", { class: "cartouche-over", x: W / 2, y: 17, "text-anchor": "middle" }, "A Map of"),
    s("text", { class: "cartouche-title", x: W / 2, y: 52, "text-anchor": "middle", textLength: band - 44, lengthAdjust: "spacing" }, title),
    s("text", { class: "cartouche-sub", x: W / 2, y: 86, "text-anchor": "middle" }, sub),
  );
  return h("div", { class: "cartouche", "aria-hidden": "true" }, svg);
}

/** The compass rose: eight points in a graduated ring. */
export function rose(size = 76): SVGSVGElement {
  const svg = s("svg", { class: "rose", viewBox: "-50 -50 100 100", width: size, height: size, "aria-hidden": "true" });
  const ticks: string[] = [];
  for (let i = 0; i < 32; i++) {
    const a = (i * Math.PI) / 16;
    const r1 = i % 4 === 0 ? 37 : 40;
    ticks.push(`M${r3(Math.sin(a) * r1)} ${r3(-Math.cos(a) * r1)}L${r3(Math.sin(a) * 44)} ${r3(-Math.cos(a) * 44)}`);
  }
  svg.append(s("circle", { class: "rose-ring", r: 44 }), s("circle", { class: "rose-ring thin", r: 36 }), s("path", { class: "rose-ring thin", d: ticks.join("") }));
  // Each point is a kite split down its spine: one half inked, one left bare.
  const point = (deg: number, long: number, wide: number) => {
    const g = s("g", { transform: `rotate(${deg})` });
    g.append(s("path", { class: "rose-dark", d: `M0 ${-long}L${wide} ${-wide}L0 0z` }), s("path", { class: "rose-light", d: `M0 ${-long}L${-wide} ${-wide}L0 0z` }));
    return g;
  };
  for (const d of [45, 135, 225, 315]) svg.append(point(d, 24, 5));
  for (const d of [0, 90, 180, 270]) svg.append(point(d, 34, 7));
  svg.append(s("circle", { class: "rose-hub", r: 2.2 }));
  return svg;
}
