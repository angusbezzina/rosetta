// The miniature cutaway uses the same landmarks and sourced connections as
// the map. Geometry is built only on first use or a change of inventory.
import { h, s } from "../dom";
import { landmarkLabel, type Landmark, type Plan, type Shape } from "./plan";
import * as T from "three";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoundedBoxGeometry } from "three/addons/geometries/RoundedBoxGeometry.js";

const ink = 0x283846, steel = 0x71848c, porcelain = 0xfffdf3, teal = 0x277974, glow = 0x6adeca, red = 0xe44c2b;
const up = new T.Vector3(0, 1, 0);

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
interface Slot { id: string; row: number; x: number; side: number }
const home = Math.atan2(7, 16);

export function cutawayRows(nodes: Landmark[], width: number, height: number) {
  const tiers = new Map<number, Landmark[]>();
  for (const n of nodes) {
    const tier = tiers.get(n.tier) ?? [];
    tier.push(n);
    tiers.set(n.tier, tier);
  }
  const groups = [...tiers.keys()].sort((a, b) => a - b).map((k) => tiers.get(k)!);
  // Choose columns for the available space once, independent of orbit,
  // selection or the reader's spacing preference. Balance incomplete rows.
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
  const slots: Slot[] = rows.flatMap((r, row) => r.map(({ id }, i) =>
    ({ id, row, x: i - (r.length - 1) / 2, side: 0 })));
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
  return { g, rim, shape: node.shape, title, detail, label, leader, line, pin };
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

function wire(from: T.Group, to: T.Group, conditional: boolean) {
  const g = new T.Group();
  const shaft = part(g, new T.BufferGeometry(), teal, 0, 0, 0);
  const arrow = part(g, new T.ConeGeometry(0.18, 0.46, 16), teal, 0, 0, 0);
  const socket = disc(g, teal, 0, 0, 0, 0.085, 0.05);
  const a = new T.Vector3(), b = new T.Vector3();
  const previousFrom = new T.Vector3(NaN), previousTo = new T.Vector3();
  return {
    g,
    align() {
      if (previousFrom.equals(from.position) && previousTo.equals(to.position)) return;
      previousFrom.copy(from.position);
      previousTo.copy(to.position);
      const horizontal = from.position.y === to.position.y;
      const right = from.position.x < to.position.x ? 1 : -1;
      const down = from.position.y > to.position.y;
      const side = horizontal ? right : down ? 1 : -1;
      a.set(horizontal ? side * 1.51 : side * 1.24, down ? -0.21 : 0.03, 0.38 * side).add(from.position);
      b.set(horizontal ? -side * 1.51 : side * 1.39, down || horizontal ? 0.03 : -0.21, 0.38 * side).add(to.position);
      socket.position.copy(b);
      const length = a.distanceTo(b);
      // A small bow keeps the cable clear of the rim and separates replies.
      const mid = a.clone().lerp(b, 0.5);
      mid.z += Math.min(1.7, length * 0.25);
      if (horizontal) mid.y += length > 3 ? 2.3 : 0.36;
      const path = new T.QuadraticBezierCurve3(a, mid, b);
      const segments = conditional ? Math.max(6, Math.round(length / 0.44) * 2) : 12;
      const tube = new T.TubeGeometry(path, segments, 0.035, 8);
      if (conditional) {
        // Each ring has eight quads. Omit alternate rings to mark a condition.
        const indices = Array.from(tube.index!.array);
        tube.setIndex(indices.filter((_, i) => Math.floor(i / (8 * 6)) % 2 === 0));
      }
      shaft.geometry.dispose();
      shaft.geometry = tube;
      const t = horizontal || length < 3 ? 0.56 : 1 - 0.92 / length;
      arrow.position.copy(path.getPoint(t));
      arrow.quaternion.setFromUnitVectors(up, path.getTangent(t));
    },
  };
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

function placeLabels(list: Pin[], side: number, width: number, height: number) {
  // An inner label's leader must clear the base of its neighbour, even
  // on a wide screen where four or five parts share a row.
  list.sort((a, b) => a.row - b.row || side * (b.x - a.x));
  const routes = list.map((pin, i) => {
    const adjacent = list.slice(0, i).filter((p) => p.row === pin.row);
    if (!adjacent.length) return { y: pin.y, bend: "" };
    const y = Math.max(pin.bottom, ...adjacent.map((p) => p.bottom)) + 5 * adjacent.length;
    return { y, bend: `L${adjacent[0].edge},${y} L${pin.edge},${y}` };
  });
  const centers = labelCenters(routes.map((r) => r.y), list.map((p) => p.mini.label.offsetHeight), height);
  const widths = list.map((p) => p.mini.label.offsetWidth);
  for (const [i, { mini, x, y }] of list.entries()) {
    const { label, line, pin } = mini;
    const w = widths[i], cy = centers[i];
    const left = side < 0 ? 5 : width - w - 5;
    label.style.left = left + "px";
    label.style.top = cy + "px";
    line.setAttribute("d", `M${side < 0 ? left + w : left},${cy} ${routes[i].bend} L${x},${y}`);
    pin.setAttribute("cx", String(x));
    pin.setAttribute("cy", String(y));
  }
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
  const leaders = s("svg", { class: "cutaway-leaders", "aria-hidden": "true" });
  const empty = h("p", { class: "ex-empty", hidden: true }, "No visible parts in this scope. Select Overview to return.");
  const stage = h("div", { class: "cutaway" }, canvas, leaders, empty);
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
  const wires = new Map<string, ReturnType<typeof wire>>();
  const reduced = window.matchMedia("(prefers-reduced-motion: reduce)");
  let plan: Plan = { nodes: [], edges: [], selected: null };
  let peel = 0.65, target = peel, frame = 0, disposed = false;
  let lastWidth = 0, lastHeight = 0;

  function sync(next: Plan) {
    empty.hidden = next.nodes.length > 0;
    canvas.hidden = !empty.hidden;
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
      if (paths) label.setAttribute("aria-description", paths);
      else label.removeAttribute("aria-description");
    }
    const routes = new Set<string>();
    for (const edge of next.edges) {
      const a = objects.get(edge.from), b = objects.get(edge.to);
      if (!a || !b || a === b) continue;
      const id = JSON.stringify([edge.from, edge.to, edge.conditional, a.shape, b.shape]);
      routes.add(id);
      if (!wires.has(id)) {
        const cable = wire(a.g, b.g, edge.conditional);
        scene.add(cable.g);
        wires.set(id, cable);
      }
    }
    for (const [id, cable] of wires) {
      if (routes.has(id)) continue;
      dispose(cable.g);
      wires.delete(id);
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
    const rail = Math.min(185, Math.floor(width * 0.265));
    const room = Math.max(30, width - 2 * rail - 26);
    const { slots, rows, columns } = cutawayRows(plan.nodes, room, height);
    stage.style.setProperty("--label-width", rail + "px");
    const labels = Math.ceil(slots.length / 2);
    stage.classList.toggle("dense", labels * 62 > height);
    stage.classList.toggle("compact", labels * 48 > height);
    const shift = rows === 1 ? 0 : (0.16 + 1.56 * peel) * (columns === 1 ? 0.6 : 1);
    const stride = 3.96 + 0.64 * peel;
    const angle = Math.abs(orbit.getAzimuthalAngle() - home);
    const rise = 2.65 + 0.86 * peel + 0.75 * angle * Math.max(1, columns - 1);
    const extent = Math.max((columns - 1) * stride, 2 * shift);
    // Allow for the full projected diagonal of the stack at this azimuth.
    // Tilting the camera then never clips the nearest base or changes zoom.
    const diagonal = Math.hypot((rows - 1) * rise, extent * Math.sin(angle));
    const scale = Math.min(room / (4 + extent), (height - 16) / (3.6 + diagonal));
    camera.right = width / (2 * Math.max(scale, 0.1));
    camera.left = -camera.right;
    camera.top = height / (2 * Math.max(scale, 0.1));
    camera.bottom = -camera.top;
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
    const left: Pin[] = [], right: Pin[] = [];
    for (const { id, x, side, row } of slots) {
      const mini = objects.get(id)!;
      const across = x === 0 ? side * shift * (slots.some((s) => s.row === row && s.x !== 0) ? 0 : 1) : x * stride;
      const y = ((rows - 1) / 2 - row) * rise - 0.69;
      mini.g.position.set(across * Math.cos(home), y, -across * Math.sin(home));
      const anchor = new T.Vector3(side * 1.39, 0.05, 0.65).add(mini.g.position).project(camera);
      const corner = new T.Vector3(1.58, -0.27, 0.93).add(mini.g.position).project(camera);
      const center = mini.g.position.clone().project(camera);
      (side < 0 ? left : right).push({
        mini, row, x: (1 + anchor.x) * width / 2, y: (1 - anchor.y) * height / 2,
        bottom: (1 - corner.y) * height / 2, edge: (1 + center.x) * width / 2 + side * 1.9 * scale,
      });
    }
    placeLabels(left, -1, width, height);
    placeLabels(right, 1, width, height);
    for (const cable of wires.values()) cable.align();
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
  function animate() {
    frame = 0;
    peel = reduced.matches || Math.abs(target - peel) < 0.003 ? target : T.MathUtils.lerp(peel, target, 0.24);
    render();
    if (!disposed && peel !== target) frame = requestAnimationFrame(animate);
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
    cancelAnimationFrame(frame);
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
    update(next: Plan, value: number) {
      if (disposed) return;
      if (plan !== next) sync(next);
      target = T.MathUtils.clamp(value / 100, 0, 1);
      if (!frame) animate();
    },
    reset() { orbit.reset(); },
    destroy,
  };
}
