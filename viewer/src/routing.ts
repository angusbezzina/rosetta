// Follow the streets between lots. Half-lot steps put ports in the middle
// of even the smallest card. The same layout object serves every layer.
import type { Layout, Placed } from "./model";

interface Grid {
  left: number;
  top: number;
  width: number;
  height: number;
  blocked: Uint8Array;
  paths: Map<string, string | null>;
}

const grids = new WeakMap<Layout, Grid>();

function streets(layout: Layout): Grid | undefined {
  const cached = grids.get(layout);
  if (cached) return cached;
  const { x, y, w, h } = layout.bounds;
  const width = w * 2 + 5;
  const height = h * 2 + 5;
  // Keep the ordinary arc on very large maps and non-grid projections.
  if (width * height > 40000 || width < 5 || height < 5 || layout.unit) return;
  const left = x * 2 - 2;
  const top = y * 2 - 2;
  const blocked = new Uint8Array(width * height);
  for (const { rect: r } of layout.parts) {
    const x0 = r.x * 2 - left;
    const y0 = r.y * 2 - top;
    // Bound work even if an older layout carries an invalid rectangle.
    if (x0 < 0 || y0 < 0 || x0 + r.w * 2 >= width || y0 + r.h * 2 >= height) return;
    for (let row = y0 + 1; row < y0 + r.h * 2; row++) {
      blocked.fill(1, row * width + x0 + 1, row * width + x0 + r.w * 2);
    }
  }
  const grid: Grid = { left, top, width, height, blocked, paths: new Map() };
  grids.set(layout, grid);
  return grid;
}

type Port = { point: number; dx: number; dy: number };

function ports(p: Placed, g: Grid): Port[] {
  const { x, y, w, h } = p.rect;
  const center = (y * 2 - g.top + h) * g.width + x * 2 - g.left + w;
  return [
    { point: center + w, dx: 1, dy: 0 },
    { point: center + h * g.width, dx: 0, dy: 1 },
    { point: center - w, dx: -1, dy: 0 },
    { point: center - h * g.width, dx: 0, dy: -1 },
  ];
}

/** Shortest unobstructed route, in a stable order even after input reordering. */
export function routedEdge(a: Placed, b: Placed, layout: Layout): string | null {
  if (a.id === b.id || a.slot === "inside" || b.slot === "inside") return null;
  const g = streets(layout);
  if (!g) return null;
  const key = a.id + " " + b.id;
  if (g.paths.has(key)) return g.paths.get(key)!;
  const { width, blocked } = g;
  const starts = ports(a, g);
  const ends = ports(b, g);
  const queue = new Int32Array(blocked.length);
  const prev = new Int32Array(blocked.length).fill(-1);
  let count = 0;
  for (const { point } of starts) {
    queue[count++] = point;
    prev[point] = point;
  }
  const directions = [1, width, -1, -width];
  for (let i = 0; i < count; i++) {
    const at = queue[i];
    const end = ends.find((p) => p.point === at);
    if (end) {
      const corners = [at];
      let last = 0;
      let point = at;
      while (prev[point] !== point) {
        const d = prev[point] - point;
        if (last && d !== last) corners.push(point);
        last = d;
        point = prev[point];
      }
      const start = starts.find((p) => p.point === point)!;
      // The inked wall is inset by 0.08 lots. Connect shared walls too.
      const xy = (i: number, dx = 0, dy = 0) =>
        `${(g.left + i % width) / 2 - dx * 0.08} ${(g.top + Math.floor(i / width)) / 2 - dy * 0.08}`;
      const points = [xy(point, start.dx, start.dy), xy(point), ...corners.reverse().map((c) => xy(c)), xy(at, end.dx, end.dy)];
      const path = "M" + points.filter((v, j) => v !== points[j - 1]).join("L");
      g.paths.set(key, path);
      return path;
    }
    for (const d of directions) {
      const next = at + d;
      if (prev[next] !== -1 || blocked[next]) continue;
      if (Math.abs(d) === 1 && Math.floor(next / width) !== Math.floor(at / width)) continue;
      prev[next] = at;
      queue[count++] = next;
    }
  }
  g.paths.set(key, null);
  return null;
}
