// The miniature cutaway uses the same landmarks and sourced connections as
// the map. Geometry is built only on first use or a change of inventory.
import { h, s } from "../dom";
import { landmarkLabel, type Landmark, type PathLink, type Plan, type Shape } from "./plan";
import { lane, linkAttrs } from "./paths";
import * as T from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";

const ink = 0x283846, steel = 0x71848c, porcelain = 0xfffdf3, teal = 0x277974, glow = 0x6adeca, red = 0xe44c2b;

function part(parent: T.Group, shape: T.BufferGeometry, color: number, x: number, y: number, z: number) {
  const mesh = new T.Mesh(shape, new T.MeshStandardMaterial({
    color, metalness: color === steel ? 0.45 : 0.1, roughness: 0.42,
    emissive: color === glow ? 0x247f73 : 0,
  }));
  mesh.position.set(x, y, z);
  mesh.castShadow = mesh.receiveShadow = true;
  parent.add(mesh);
  return mesh;
}

function box(g: T.Group, color: number, x: number, y: number, z: number, w: number, h: number, d: number) {
  return part(g, new RoundedBoxGeometry(w, h, d, 2, 0.06), color, x, y, z);
}

function disc(g: T.Group, color: number, x: number, y: number, z: number, radius: number, height: number) {
  return part(g, new T.CylinderGeometry(radius, radius, height, 48), color, x, y, z);
}

function desktop(g: T.Group) {
  box(g, steel, 0, 0.08, -0.22, 0.84, 0.1, 0.6);
  box(g, steel, 0, 0.28, -0.27, 0.25, 0.55, 0.14);
  box(g, ink, 0, 1, -0.21, 2.35, 1.44, 0.17);
  box(g, porcelain, 0, 1, -0.1, 2.15, 1.23, 0.05);
  box(g, teal, -0.86, 1, -0.06, 0.41, 1.23, 0.04);
  for (let i = 0; i < 4; i++) box(g, glow, -0.86, 1.46 - i * 0.14, -0.03, 0.21, 0.045, 0.03);
  box(g, steel, -0.14, 1.35, -0.05, 0.77, 0.21, 0.05);
  box(g, teal, 0.46, 1.03, -0.05, 0.97, 0.22, 0.05);
  box(g, steel, 0.04, 0.6, -0.05, 1.15, 0.07, 0.04);
  disc(g, red, 0.84, 0.6, -0.04, 0.12, 0.07).rotation.x = Math.PI / 2;
  box(g, ink, 0, 0.08, 0.47, 1.52, 0.09, 0.46);
  for (let i = 0; i < 3; i++) box(g, steel, 0, 0.13, 0.35 + i * 0.12, 1.31, 0.02, 0.065);
}

function processor(g: T.Group) {
  box(g, teal, 0, 0.13, 0, 2.38, 0.18, 1.49);
  box(g, ink, 0, 0.44, 0, 1.42, 0.45, 1.03);
  box(g, steel, 0, 0.7, 0, 1.26, 0.13, 0.93);
  box(g, ink, 0, 0.79, 0, 1.02, 0.09, 0.71);
  for (let i = -1; i <= 1; i++) box(g, glow, i * 0.2, 0.84, 0, 0.09, 0.01, 0.32);
  for (const sign of [-1, 1]) {
    for (let i = -2; i <= 2; i++) {
      box(g, 0xe8b868, sign * 0.86, 0.27, i * 0.18, 0.35, 0.09, 0.08);
      box(g, 0xe8b868, i * 0.24, 0.27, sign * 0.57, 0.09, 0.09, 0.19);
    }
  }
}

function gateway(g: T.Group) {
  // Include the open passage in the click target.
  box(g, teal, 0, 0.7, 0, 1.1, 1.1, 0.8).visible = false;
  box(g, ink, 0, 0.11, 0, 2.24, 0.2, 1.14);
  for (const sign of [-1, 1]) {
    box(g, ink, sign * 0.78, 0.74, 0, 0.52, 1.16, 0.84);
    box(g, teal, sign * 0.52, 0.74, 0, 0.14, 1.1, 0.77);
    box(g, glow, sign * 0.5, 0.74, 0.41, 0.07, 1.02, 0.04);
    for (let i = 0; i < 4; i++) box(g, steel, sign * 0.8, 0.44 + i * 0.13, 0.43, 0.24, 0.04, 0.05);
  }
  box(g, steel, 0, 1.34, 0, 2.2, 0.23, 0.96);
  box(g, glow, 0, 1.34, 0.49, 0.66, 0.07, 0.03);
  box(g, teal, 0, 0.47, 0.31, 0.46, 0.4, 0.4);
  box(g, porcelain, 0, 0.48, 0.52, 0.31, 0.05, 0.02);
}

function database(g: T.Group) {
  disc(g, ink, 0, 0.64, 0, 0.68, 1.16);
  for (let i = 0; i < 3; i++) {
    const y = 0.29 + i * 0.4;
    disc(g, steel, 0, y, 0, 0.78, 0.32);
    disc(g, porcelain, 0, y + 0.12, 0, 0.79, 0.11);
    box(g, glow, 0, y - 0.05, 0.78, 0.25, 0.08, 0.05);
  }
  disc(g, teal, 0, 1.27, 0, 0.56, 0.04);
}

function radio(g: T.Group) {
  disc(g, ink, 0, 0.15, 0, 0.64, 0.24);
  disc(g, teal, 0, 0.3, 0, 0.46, 0.1);
  disc(g, steel, 0, 0.79, 0, 0.08, 1.1);
  part(g, new T.SphereGeometry(0.17), teal, 0, 1.34, 0);
  for (const sign of [-1, 1]) {
    box(g, ink, sign * 0.19, 0.68, 0, 0.11, 0.84, 0.16).rotation.z = sign * 0.38;
    for (const radius of [0.43, 0.75]) {
      const wave = part(g, new T.TorusGeometry(radius, 0.055, 10, 40, 1.6), teal, 0, 1.34, 0);
      wave.rotation.z = sign === -1 ? Math.PI - 0.8 : -0.8;
    }
  }
}

function phone(g: T.Group) {
  box(g, steel, 0, 0.11, 0, 1.18, 0.18, 0.63);
  box(g, ink, 0, 0.98, 0, 0.99, 1.83, 0.19);
  box(g, porcelain, 0, 0.99, 0.1, 0.88, 1.67, 0.04);
  box(g, teal, 0, 1.64, 0.12, 0.86, 0.36, 0.03);
  box(g, ink, 0, 1.75, 0.15, 0.31, 0.07, 0.04);
  box(g, steel, -0.1, 1.23, 0.14, 0.53, 0.2, 0.05);
  box(g, teal, 0.05, 0.91, 0.14, 0.62, 0.25, 0.05);
  box(g, steel, -0.1, 0.43, 0.14, 0.46, 0.06, 0.04);
  disc(g, red, 0.27, 0.43, 0.15, 0.1, 0.07).rotation.x = Math.PI / 2;
  box(g, ink, 0, 0.22, 0.13, 0.37, 0.03, 0.04);
}

function windowFrame(g: T.Group, background: number) {
  box(g, steel, 0, 0.1, 0, 1.78, 0.17, 0.57);
  box(g, ink, 0, 0.92, 0, 2.32, 1.58, 0.19);
  box(g, background, 0, 0.79, 0.1, 2.14, 1.14, 0.05);
  for (const [i, color] of [red, 0xf7bf5a, glow].entries()) {
    disc(g, color, -0.95 + 0.19 * i, 1.53, 0.11, 0.057, 0.04).rotation.x = Math.PI / 2;
  }
}

function browser(g: T.Group) {
  windowFrame(g, porcelain);
  box(g, teal, -0.75, 0.79, 0.13, 0.6, 1.11, 0.04);
  box(g, teal, 0.3, 1.1, 0.13, 1.19, 0.18, 0.04);
  for (let i = 0; i < 3; i++) box(g, steel, 0.22, 0.82 - 0.17 * i, 0.14, 1, 0.06, 0.03);
}

function extension(g: T.Group) {
  browser(g);
  box(g, ink, 0.53, 0.78, 0.3, 1.05, 1.14, 0.22);
  box(g, porcelain, 0.53, 0.78, 0.41, 0.93, 1.01, 0.04);
  box(g, teal, 0.53, 0.78, 0.45, 0.53, 0.53, 0.08);
  for (const [x, y] of [[0.53, 1.06], [0.79, 0.78]]) disc(g, teal, x, y, 0.45, 0.12, 0.08).rotation.x = Math.PI / 2;
}

function terminal(g: T.Group) {
  windowFrame(g, 0x1a2933);
  for (const sign of [-1, 1]) {
    box(g, glow, -0.62, 0.86 + sign * 0.12, 0.15, 0.37, 0.08, 0.05).rotation.z = -sign * 0.77;
  }
  box(g, porcelain, 0.04, 0.66, 0.15, 0.58, 0.08, 0.05);
}

function worker(g: T.Group) {
  box(g, ink, 0, 0.74, 0, 1.93, 1.42, 1.1);
  for (let i = 0; i < 3; i++) {
    const y = 0.34 + i * 0.41;
    box(g, i === 2 ? teal : steel, 0, y, 0.56, 1.73, 0.33, 0.14);
    disc(g, glow, -0.62, y, 0.64, 0.068, 0.04).rotation.x = Math.PI / 2;
    for (let j = 0; j < 5; j++) box(g, ink, 0.02 + j * 0.14, y, 0.64, 0.06, 0.16, 0.03);
  }
}

function files(g: T.Group) {
  for (let i = 0; i < 3; i++) {
    box(g, i === 0 ? steel : porcelain, 0, 0.78 + i * 0.1, -0.41 + i * 0.24, 1.42, 1.16, 0.14);
  }
  box(g, ink, 0, 0.13, 0, 2, 0.2, 1.17);
  box(g, teal, 0, 0.55, 0.41, 1.99, 0.88, 0.25);
  box(g, teal, -0.61, 1, 0.41, 0.77, 0.29, 0.25);
  box(g, porcelain, 0, 0.59, 0.56, 0.76, 0.2, 0.04);
}

function cloud(g: T.Group) {
  disc(g, ink, 0, 0.11, 0, 0.74, 0.17);
  disc(g, teal, 0, 0.24, 0, 0.49, 0.11);
  box(g, teal, 0, 0.55, 0, 0.15, 0.63, 0.15);
  for (const [x, y, r] of [[-0.63, 0.99, 0.44], [-0.04, 1.26, 0.65], [0.63, 1.03, 0.47]]) {
    part(g, new T.SphereGeometry(r, 24, 16), porcelain, x, y, 0);
  }
  box(g, porcelain, 0, 0.82, 0, 1.25, 0.5, 0.64);
  for (let i = -1; i <= 1; i++) disc(g, teal, 0.25 * i, 1.15, 0.64, 0.075, 0.08).rotation.x = Math.PI / 2;
}

function person(g: T.Group) {
  disc(g, ink, 0, 0.11, 0, 0.72, 0.2);
  part(g, new T.CapsuleGeometry(0.44, 0.23), teal, 0, 0.59, 0).scale.set(1.33, 0.8, 0.85);
  part(g, new T.SphereGeometry(0.42), porcelain, 0, 1.4, 0);
}

const builders: Record<Shape, (g: T.Group) => void> = {
  desktop, phone, browser, extension, terminal, processor, gateway, database, radio, worker, files, cloud, person,
};
// Row membership follows architectural boundaries. The number on a tour
// label is deliberately absent from this calculation.
interface Slot { id: string; row: number; x: number; side: number; tier: number }
const home = Math.atan2(7, 16);

export function cutawayRows(nodes: Landmark[], width: number, height: number) {
  const tiers = new Map<number, Landmark[]>();
  for (const n of nodes) {
    const tier = tiers.get(n.tier) ?? [];
    tier.push(n);
    tiers.set(n.tier, tier);
  }
  const groups = [...tiers.keys()].sort((a, b) => a - b).map((k) => tiers.get(k)!);
  // Choose columns independently of orbit and selection. Balance incomplete rows.
  let columns = 1, best = 0;
  const max = Math.max(1, ...groups.map((g) => g.length));
  for (let c = 1; c <= Math.min(5, max); c++) {
    const rows = groups.reduce((s, g) => s + Math.ceil(g.length / c), 0);
    const size = Math.min(width / (c * 4.25), height / (rows * 3.2));
    if (size > best) { best = size; columns = c; }
  }
  const rows: Landmark[][] = [];
  for (const group of groups) {
    for (let start = 0; start < group.length;) {
      const left = group.length - start;
      const count = Math.ceil(left / Math.ceil(left / columns));
      rows.push(group.slice(start, start + count));
      start += count;
    }
  }
  const slots: Slot[] = rows.flatMap((r, row) => r.map(({ id, tier }, i) =>
    ({ id, tier, row, x: i - (r.length - 1) / 2, side: 0 })));
  // Prefer the nearest label rail. Split ties between rails so one very
  // populous tier cannot crowd all the labels to one side.
  const order = [...slots].sort((a, b) => a.x - b.x || a.row % 2 - b.row % 2);
  order.forEach((slot, i) => slot.side = i < Math.ceil(order.length / 2) ? -1 : 1);
  return { slots, rows: rows.length, columns };
}

function miniature(node: Landmark, select: (id: string) => void) {
  const g = new T.Group();
  const rim = box(g, ink, 0, -0.19, 0, 3.16, 0.16, 1.86);
  box(g, porcelain, 0, -0.06, 0, 3.12, 0.15, 1.82);
  for (const x of [-1.39, 1.39]) for (const z of [-0.73, 0.73]) disc(g, steel, x, 0.021, z, 0.047, 0.018);
  builders[node.shape](g);
  g.userData.id = node.id;
  const title = h("strong", {});
  const detail = h("small", {});
  const label = h("button", {
    class: "cutaway-label", type: "button", "data-id": node.id, onclick: () => select(node.id),
  }, h("span", {}, title, detail));
  const line = s("path", { fill: "none" });
  const pin = s("circle", { r: 3 });
  const leader = s("g", {}, line, pin);
  const top = new T.Box3().setFromObject(g).max.y;
  return { g, rim, top, shape: node.shape, title, detail, label, leader, line, pin };
}

type Mini = ReturnType<typeof miniature>;

function dispose(root: T.Object3D) {
  root.removeFromParent();
  root.traverse((part) => {
    if (part instanceof T.Mesh) {
      part.geometry.dispose();
      part.material.dispose();
    }
  });
}

interface Point { x: number; y: number }
interface Bounds { left: number; right: number; top: number; bottom: number }
interface Footprint extends Point, Bounds { row: number }
interface Route { edge: PathLink; points: Point[]; tip: Point; angle: number }

function between(n: number, a: number, b: number) {
  return n >= Math.min(a, b) && n <= Math.max(a, b);
}

// In screen space a projected cable can't disappear inside an intervening
// object. Keep long connections in a free column and distribute ports on
// the same face so that replies and fan-in have their own arrowheads.
export function cutawayRoutes(edges: PathLink[], parts: Map<string, Footprint>, rowHeight: number) {
  const boxes = [...parts.values()];
  const routes: Route[] = [];
  const links = edges.filter((e) => e.from !== e.to && parts.has(e.from) && parts.has(e.to));
  const lanes: number[] = [];
  const runs: { x1: number; x2: number; y: number }[] = [];
  // Distinct paths may need to turn in the same gap. Avoid drawing
  // separate arrows as a single line, particularly in the hosting view.
  function turn(x1: number, x2: number, center: number) {
    if (Math.abs(x1 - x2) < 5) return center;
    const step = Math.min(6, rowHeight * 0.06);
    const y = [center, center - step, center + step].find((candidate) => !runs.some((r) =>
      Math.abs(r.y - candidate) < step - 0.1 && r.x1 < Math.max(x1, x2) && r.x2 > Math.min(x1, x2))) ?? center;
    runs.push({ x1: Math.min(x1, x2), x2: Math.max(x1, x2), y });
    return y;
  }
  function port(id: string, sign: number, edge: PathLink) {
    const p = parts.get(id)!;
    const others = links.flatMap((e) => {
      if (e.from !== id && e.to !== id) return [];
      const other = parts.get(e.from === id ? e.to : e.from)!;
      return Math.sign(other.row - p.row) === sign ? [{ e, x: other.x }] : [];
    }).sort((a, b) => a.x - b.x);
    const index = others.findIndex(({ e }) => e === edge);
    const spacing = Math.min(18, (p.right - p.left) * 0.65 / Math.max(1, others.length - 1));
    return p.x + (index - (others.length - 1) / 2) * spacing;
  }

  for (const edge of links) {
    const a = parts.get(edge.from)!, b = parts.get(edge.to)!;
    const dy = Math.sign(b.row - a.row), dx = Math.sign(b.x - a.x);
    let points: Point[];
    if (!dy) {
      const reciprocal = links.some((e) => e.from === edge.to && e.to === edge.from);
      const offset = dx * lane(edge, links, Math.min(16, rowHeight * 0.24));
      const start = { x: dx > 0 ? a.right : a.left, y: a.y + offset };
      const end = { x: dx > 0 ? b.left : b.right, y: b.y + offset };
      if (boxes.some((p) => p.row === a.row && p !== a && p !== b && between(p.x, a.x, b.x))) {
        const direction = reciprocal ? dx : 1;
        const y = a.y + direction * (rowHeight / 2 - 4);
        points = [start, { x: start.x + dx * 5, y }, { x: end.x - dx * 5, y }, end];
      } else points = [start, end];
    } else {
      const start = { x: port(edge.from, dy, edge), y: dy > 0 ? a.bottom : a.top };
      const end = { x: port(edge.to, -dy, edge), y: dy > 0 ? b.top : b.bottom };
      const first = a.y + dy * rowHeight / 2;
      const last = b.y - dy * rowHeight / 2;
      if (Math.abs(a.row - b.row) === 1) {
        const y = turn(start.x, end.x, first - dx * dy * lane(edge, links, Math.min(14, rowHeight * .16)));
        points = Math.abs(start.x - end.x) < 6 ? [start, end]
          : [start, { x: start.x, y }, { x: end.x, y }, end];
      } else {
        const middle = boxes.filter((p) => between(p.y, first, last));
        const candidates = [start.x, end.x, (start.x + end.x) / 2,
          ...middle.flatMap((p) => [p.left - 7, p.right + 7])];
        const cost = (x: number) => Math.abs(x - start.x) + Math.abs(x - end.x)
          + middle.filter((p) => between(x, p.left - 4, p.right + 4)).length * 10000
          + lanes.filter((other) => Math.abs(x - other) < 7).length * 300;
        const x = candidates.sort((p, q) => cost(p) - cost(q))[0];
        lanes.push(x);
        const enter = turn(start.x, x, first), exit = turn(x, end.x, last);
        points = [start, { x: start.x, y: enter }, { x, y: enter }, { x, y: exit }, { x: end.x, y: exit }, end];
      }
    }
    // Prefer the destination. If a turn falls immediately before it, put
    // the arrow on the preceding run where its direction is unambiguous.
    let i = points.length - 1;
    while (i > 1 && Math.hypot(points[i].x - points[i - 1].x, points[i].y - points[i - 1].y) < (i === points.length - 1 ? 10 : 20)) i--;
    const source = points[i - 1], dest = points[i];
    const tip = i === points.length - 1 ? dest : { x: (dest.x + source.x) / 2, y: (dest.y + source.y) / 2 };
    routes.push({ edge, points, tip, angle: Math.atan2(dest.y - source.y, dest.x - source.x) });
  }
  return routes;
}

function connections(svg: SVGSVGElement, plan: Plan, parts: Map<string, Footprint>, rowHeight: number, rail: number, width: number,
  labels: Bounds[]) {
  const related = (e: PathLink) => e.from === plan.selected || e.to === plan.selected;
  const routes = cutawayRoutes(plan.edges, parts, rowHeight);
  const emphasis = routes.some(({ edge }) => related(edge));
  const occupied: Bounds[] = [...parts.values(), ...labels, ...routes.map(({ tip: { x, y } }) =>
    ({ left: x - 9, right: x + 9, top: y - 9, bottom: y + 9 }))];
  const shafts = routes.flatMap(({ edge, points }) => points.slice(1).map((p, i) => ({
    edge, left: Math.min(p.x, points[i].x), right: Math.max(p.x, points[i].x),
    top: Math.min(p.y, points[i].y), bottom: Math.max(p.y, points[i].y),
  })));
  const size = width < 560 ? 5 : 6;
  const height = svg.clientHeight;
  const captions = s("g", { class: "cutaway-verbs", "aria-hidden": "true" });
  const marked: (Point & { verb: string })[] = [];
  svg.replaceChildren();
  // Keep evidence-linked routes visible above every model and leader.
  routes.sort((a, b) => Number(related(a.edge)) - Number(related(b.edge)));
  for (const { edge, points, tip, angle } of routes) {
    const d = "M" + points.map(({ x, y }) => x + "," + y).join("L");
    const arrow = `M0,0 l${-size * 1.9},${-size} l${size * 0.4},${size} l${-size * 0.4},${size} Z`;
    const state = related(edge) ? "active" : emphasis ? "muted" : "";
    svg.append(s("g", { class: "cutaway-link " + state, ...linkAttrs(edge) }, s("title", {}, edge.label),
      s("path", { d, class: "path-hit" }), s("path", { d, class: "halo" }), s("path", { d, class: "shaft" }),
      s("path", { d: arrow, class: "head", transform: `translate(${tip.x},${tip.y}) rotate(${angle * 180 / Math.PI})` })));
  }
  // Prefer shorter connections, where the relationship would otherwise
  // be hardest to read. Don't let a badge bridge two unrelated routes.
  for (const { edge, points } of routes.sort((a, b) => a.points.length - b.points.length)) {
    const verb = edge.verb;
    if (!verb || (emphasis && !related(edge))) continue;
    const w = verb.length * (width < 560 ? 5.5 : 6.2) + 12;
    const spots: (Point & { anchor?: Point; gutter?: boolean })[] = [];
    const beside = (x: number, y: number, side: number) => spots.push({ anchor: { x, y }, x: x + side * (w / 2 + 8), y });
    const parallel = routes.filter(r => r.edge.from === edge.from && r.edge.to === edge.to);
    if (parallel.length > 1) {
      // Leaders on opposite sides keep reads and writes distinguishable
      // even when the short run between the two models cannot fit a verb.
      const side = Math.sign(lane(edge, plan.edges, 1)) || 1;
      const pin = points.reduce((best, p) => side * p.x > side * best.x ? p : best);
      const bend = points.find(p => p.x === pin.x && p.y !== pin.y);
      const y = bend && pin === points[0] ? bend.y : pin.y;
      beside(pin.x, y, side);
    }
    for (let i = 1; i < points.length; i++) {
      const a = points[i - 1], b = points[i];
      const x = (a.x + b.x) / 2, y = (a.y + b.y) / 2;
      if (Math.abs(a.x - b.x) > w + 4 || Math.abs(a.y - b.y) > 30) spots.push({ x, y });
      if (Math.abs(a.y - b.y) > 10) { beside(x, y, -1); beside(x, y, 1); }
      if (Math.abs(a.y - b.y) > 95) {
        for (const pos of [a.y, b.y]) {
          beside(x, (y + pos) / 2, -1);
          beside(x, (y + pos) / 2, 1);
        }
      }
      if (Math.abs(a.x - b.x) > 20) {
        beside(Math.min(a.x, b.x), y, -1);
        beside(Math.max(a.x, b.x), y, 1);
      }
    }
    // A busy channel may leave no room directly against the shaft.
    // Use an unoccupied gap in a label rail and draw a short leader.
    if (parallel.length > 1 || (edge.relations?.length ?? 0) > 1) {
      for (const dy of [0, -18, 18, -30, 30]) for (const side of [-1, 1]) {
        const leftFirst = points[0].x < points.at(-1)!.x;
        const anchor = leftFirst === (side < 0) ? points[1] : points[points.length - 2];
        for (const gap of [10, 30, 58]) {
          spots.push({ anchor, x: anchor.x + side * (w / 2 + gap), y: anchor.y + dy, gutter: true });
        }
      }
    }
    for (const { x, y, anchor, gutter } of spots) {
      const margin = gutter ? 4 : rail + 3;
      if (x - w / 2 < margin || x + w / 2 > width - margin || y < 11 || y + 11 > height) continue;
      if (marked.some((p) => p.verb === verb && Math.hypot(x - p.x, y - p.y) < 135)) continue;
      const overlaps = (r: Bounds) => x - w / 2 < r.right + 5 && x + w / 2 > r.left - 5 && y - 11 < r.bottom && y + 11 > r.top;
      if (occupied.some(overlaps) || shafts.some((p) => p.edge !== edge && overlaps(p))) continue;
      marked.push({ x, y, verb });
      occupied.push({ left: x - w / 2, right: x + w / 2, top: y - 11, bottom: y + 11 });
      captions.append(s("g", { class: related(edge) ? "active" : "", "data-from": edge.from, "data-to": edge.to, "data-kind": edge.kind },
        anchor == null ? null : s("line", { x1: anchor.x, y1: anchor.y, x2: x, y2: y, stroke: "currentColor" }),
        s("rect", { x: x - w / 2, y: y - 9, width: w, height: 18, rx: 5 }),
        s("text", { x, y: y + 4, "text-anchor": "middle" }, verb)));
      break;
    }
  }
  svg.append(captions);
}

// Fit labels in projected order. Reserve space for the remaining labels
// from the bottom up, then place each as close to its pin as possible.
export function labelCenters(points: number[], heights: number[], height: number) {
  const space = Math.min(8, (height - heights.reduce((a, b) => a + b, 0)) / (points.length + 1));
  let limit = height - space;
  const ends = new Array<number>(points.length);
  for (let i = points.length - 1; i >= 0; i--) {
    ends[i] = limit - heights[i] / 2;
    limit -= heights[i] + space;
  }
  limit = space;
  return points.map((y, i) => {
    const cy = Math.min(ends[i], Math.max(y, limit + heights[i] / 2));
    limit = cy + heights[i] / 2 + space;
    return cy;
  });
}

interface Pin { mini: Mini; row: number; x: number; y: number; bottom: number; edge: number }

function placeLabels(list: Pin[], side: number, width: number, top: number, height: number, labels: Bounds[]) {
  // An inner label's leader must clear the base of its neighbour, even
  // on a wide screen where four or five parts share a row.
  list.sort((a, b) => a.row - b.row || side * (b.x - a.x));
  const routes = list.map((pin, i) => {
    const adjacent = list.slice(0, i).filter((p) => p.row === pin.row);
    if (!adjacent.length) return { y: pin.y, bend: "" };
    const y = Math.max(pin.bottom, ...adjacent.map((p) => p.bottom)) + 5 * adjacent.length;
    return { y, bend: `L${adjacent[0].edge},${y} L${pin.edge},${y}` };
  });
  for (const { mini } of list) {
    mini.label.classList.toggle("dense", list.length * 62 > height);
    mini.label.classList.toggle("snug", width < 550 && list.length * 37 > height);
    mini.label.classList.toggle("compact", list.length * (width < 550 ? 30 : 47) > height);
  }
  const heights = list.map(p => p.mini.label.offsetHeight);
  const centers = labelCenters(routes.map((r) => r.y - top), heights, height);
  const widths = list.map((p) => p.mini.label.offsetWidth);
  for (const [i, { mini, x, y }] of list.entries()) {
    const { label, line, pin } = mini;
    const w = widths[i], cy = centers[i] + top;
    const left = side < 0 ? 9 : width - w - 7;
    const half = heights[i] / 2;
    labels.push({ left, right: left + w, top: cy - half, bottom: cy + half });
    label.style.left = left + "px";
    label.style.top = cy + "px";
    line.setAttribute("d", `M${side < 0 ? left + w : left},${cy} ${routes[i].bend} L${x},${y}`);
    pin.setAttribute("cx", String(x));
    pin.setAttribute("cy", String(y));
  }
}

// Reserve rails for the labels and a gap between rows for arrowheads.
// The shelf positions stay fixed through orbit so labels and layer
// boundaries remain aligned even as the reader looks down onto the bases.
export function cutawayGrid(nodes: Landmark[], width: number, height: number) {
  const rail = Math.min(185, Math.floor(width * 0.265));
  const room = Math.max(30, width - 2 * rail - 30);
  const { slots, rows, columns } = cutawayRows(nodes, room, height);
  const rowHeight = height / Math.max(1, rows);
  const cell = room / columns;
  const scale = Math.max(1, Math.min(80, (cell - 11) / 3.7, (rowHeight - 12) / 3.05));
  const stride = Math.min(cell, Math.max(6 * scale, room / 4));
  const shelves = slots.map((slot) => {
    const single = !slots.some((p) => p.row === slot.row && p.id !== slot.id);
    const shift = Math.min(scale * 1.15, Math.max(0, (room - 4 * scale) / 2));
    const dx = single && rows > 1 ? shift * slot.side : slot.x * stride;
    return { ...slot, x: width / 2 + dx, y: (slot.row + 0.5) * rowHeight };
  });
  return { rail, rowHeight, scale, shelves };
}

function tierName(plan: Plan, tier: number) {
  return plan.tiers?.[tier] ?? ["Entry points", "Compute", "Storage", "Integrations"][tier] ?? `Level ${tier + 1}`;
}

export function mountCutaway(host: HTMLElement, select: (id: string) => void, fallback: () => void) {
  const canvas = h("canvas", {
    tabindex: 0,
    role: "img",
    "aria-label": "3D cutaway. Drag or use the arrow keys to rotate. Home resets the camera. Tab through the labels to select a part.",
  });
  const renderer = new T.WebGLRenderer({ canvas, antialias: true, alpha: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  const bands = h("div", { class: "cutaway-bands", "aria-hidden": "true" });
  const leaders = s("svg", { class: "cutaway-leaders", "aria-hidden": "true" });
  const links = s("svg", { class: "cutaway-links", role: "group", "aria-label": "Connection evidence" });
  const empty = h("p", { class: "ex-empty", hidden: true });
  const stage = h("div", { class: "cutaway" }, bands, canvas, leaders, links, empty);
  host.append(stage);
  const scene = new T.Scene();
  const key = new T.DirectionalLight(0xfff6e8, 2.4);
  key.position.set(-10, 26, 16);
  key.castShadow = true;
  key.shadow.mapSize.set(1024, 1024);
  key.shadow.normalBias = 0.018;
  key.shadow.radius = 3;
  Object.assign(key.shadow.camera, { left: -13, right: 13, top: 13, bottom: -13, far: 70 });
  key.shadow.camera.updateProjectionMatrix();
  scene.add(key, new T.HemisphereLight(0xf1f7ff, 0xd0c9bb, 2));
  const camera = new T.OrthographicCamera(-5, 5, 5, -5, 0.1, 100);
  camera.position.set(14, 18, 32);
  const orbit = new OrbitControls(camera, canvas);
  orbit.enableZoom = orbit.enablePan = false;
  orbit.minPolarAngle = 0.98;
  orbit.maxPolarAngle = 1.36;
  orbit.minAzimuthAngle = home - 0.37;
  orbit.maxAzimuthAngle = home + 0.37;
  orbit.saveState();

  const objects = new Map<string, Mini>();
  const tiers = new Map<number, HTMLElement>();
  let plan: Plan = { nodes: [], edges: [], selected: null };
  let disposed = false;
  let lastWidth = 0, lastHeight = 0;

  function sync(next: Plan) {
    empty.hidden = next.nodes.length > 0;
    if (!empty.hidden) empty.textContent = next.empty ?? "No visible parts in this scope. Select Overview to return.";
    canvas.hidden = !empty.hidden;
    stage.dataset.lens = next.lens ?? "structure";
    const long = next.nodes.length > 8;
    stage.classList.toggle("scrollable", long);
    stage.style.minHeight = long ? Math.ceil(next.nodes.length / 3) * 105 + "px" : "";
    bands.replaceChildren();
    tiers.clear();
    for (const tier of [...new Set(next.nodes.map((n) => n.tier))].sort((a, b) => a - b)) {
      const name = tierName(next, tier);
      const heading = h("span", {}, h("b", {}, String(tiers.size + 1).padStart(2, "0")), name);
      const band = h("div", { class: "cutaway-tier", "data-tier": tier }, heading);
      bands.append(band);
      tiers.set(tier, band);
    }
    const wanted = new Map(next.nodes.map((n) => [n.id, n]));
    for (const [id, old] of objects) {
      if (wanted.get(id)?.shape === old.shape) continue;
      old.leader.remove();
      old.label.remove();
      dispose(old.g);
      objects.delete(id);
    }
    for (const n of next.nodes) {
      let model = objects.get(n.id);
      if (!model) {
        model = miniature(n, select);
        objects.set(n.id, model);
        scene.add(model.g);
        stage.append(model.label);
        leaders.append(model.leader);
      }
      const { rim, label, title, detail, leader } = model;
      const selected = n.id === next.selected;
      rim.material.color.set(selected ? red : ink);
      rim.material.emissive.set(selected ? 0x7f2308 : 0);
      leader.classList.toggle("active", selected);
      label.setAttribute("aria-pressed", String(selected));
      label.classList.toggle("is-muted", !!n.muted);
      title.textContent = n.label;
      detail.textContent = n.detail ? " " + n.detail : "";
      detail.hidden = !n.detail;
      const count = n.members.length > 1 ? n.members.length : 0;
      const number = n.number ? String(n.number).padStart(2, "0") : count ? "×" + count : "";
      if (number) label.dataset.number = number;
      else delete label.dataset.number;
      label.setAttribute("aria-label", landmarkLabel(n));
      const paths = next.edges.filter((e) => e.from === n.id || e.to === n.id).map((e) => e.label).join("\n");
      label.title = [n.label, n.sourceName, n.detail, paths].filter(Boolean).join("\n");
      label.setAttribute("aria-description", [tierName(next, n.tier), paths].filter(Boolean).join("\n"));
    }

    plan = next;
  }

  function draw() {
    if (disposed) return;
    const width = stage.clientWidth, height = stage.clientHeight;
    if (!width || !height) return;
    if (width !== lastWidth || height !== lastHeight) {
      renderer.setSize(width, height, false);
      lastWidth = width;
      lastHeight = height;
    }
    const { rail, rowHeight, scale, shelves } = cutawayGrid(plan.nodes, width, height);
    stage.style.setProperty("--label-width", rail + "px");
    camera.right = width / (2 * scale);
    camera.left = -camera.right;
    camera.top = height / (2 * scale);
    camera.bottom = -camera.top;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();

    const azimuth = orbit.getAzimuthalAngle();
    const tilt = orbit.getPolarAngle();
    const boxes = new Map<string, Footprint>();
    const labels: Bounds[] = [];
    for (const [tier, band] of tiers) {
      const group = shelves.filter((p) => p.tier === tier);
      const top = group[0].row * rowHeight;
      const depth = (group.at(-1)!.row - group[0].row + 1) * rowHeight;
      band.style.top = top + "px";
      band.style.height = depth + "px";
      const left: Pin[] = [], right: Pin[] = [];
      for (const { id, x, y, side, row } of group) {
        const mini = objects.get(id)!;
        const across = (x - width / 2) / scale;
        const up = (height / 2 - y) / (scale * Math.sin(tilt)) - 0.58;
        mini.g.position.set(across * Math.cos(azimuth), up, -across * Math.sin(azimuth));
        const anchor = new T.Vector3(side * 1.39, 0.05, 0.65).add(mini.g.position).project(camera);
        const corner = new T.Vector3(1.58, -0.27, 0.93).add(mini.g.position).project(camera);
        const rim = (1 - corner.y) * height / 2;
        (side < 0 ? left : right).push({
          mini, row, x: (1 + anchor.x) * width / 2, y: (1 - anchor.y) * height / 2,
          bottom: rim, edge: x + side * 1.9 * scale,
        });
        boxes.set(id, {
          row, x, y, left: x - 1.55 * scale, right: x + 1.55 * scale,
          top: y - ((mini.top - 0.58) * Math.sin(tilt) + 0.38) * scale, bottom: rim - 0.16 * scale,
        });
      }
      const header = width < 550 ? 17 : 22;
      labels.push({ left: 0, right: 127, top, bottom: top + header });
      placeLabels(left, -1, width, top + header, depth - header - 2, labels);
      placeLabels(right, 1, width, top + 2, depth - 4, labels);
    }
    connections(links, plan, boxes, rowHeight, rail, width, labels);
    renderer.render(scene, camera);
  }

  function fail() {
    if (disposed) return;
    destroy();
    fallback();
  }
  function render() {
    try { draw(); } catch { fail(); }
  }


  const resize = new ResizeObserver(render);
  resize.observe(stage);
  orbit.addEventListener("change", render);
  canvas.addEventListener("webglcontextlost", fail);
  canvas.onkeydown = (e) => {
    switch (e.key) {
      case "ArrowLeft": orbit.rotateLeft(0.1); break;
      case "ArrowRight": orbit.rotateLeft(-0.1); break;
      case "ArrowUp": orbit.rotateUp(0.08); break;
      case "ArrowDown": orbit.rotateUp(-0.08); break;
      case "Home": orbit.reset(); break;
      default: return;
    }
    e.preventDefault();
    e.stopPropagation();
  };
  const pointer = new T.Vector2();
  canvas.onpointerdown = (e) => pointer.set(e.clientX, e.clientY);
  canvas.onclick = (e) => {
    if (pointer.distanceTo(new T.Vector2(e.clientX, e.clientY)) > 5) return;
    const rect = canvas.getBoundingClientRect();
    pointer.set(2 * (e.clientX - rect.left) / rect.width - 1, 1 - 2 * (e.clientY - rect.top) / rect.height);
    const ray = new T.Raycaster();
    ray.setFromCamera(pointer, camera);
    const hit = ray.intersectObjects([...objects.values()].map((m) => m.g))[0];
    if (hit) select(hit.object.parent!.userData.id);
  };

  function destroy() {
    if (disposed) return;
    disposed = true;
    resize.disconnect();
    canvas.removeEventListener("webglcontextlost", fail);
    orbit.removeEventListener("change", render);
    orbit.dispose();
    dispose(scene);
    key.shadow.dispose();
    renderer.dispose();
    if (!renderer.getContext().isContextLost()) renderer.forceContextLoss();
    stage.remove();
  }

  return {
    update(next: Plan) {
      if (disposed) return;
      if (plan !== next) sync(next);
      render();
      const label = next.selected && objects.get(next.selected)?.label;
      host.scrollTop = label ? Math.max(0, label.offsetTop - host.clientHeight / 2) : 0;
    },
    reset() { orbit.reset(); },
    destroy,
  };
}
