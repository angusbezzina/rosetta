// Picking on layout boxes (E7.4): a bounding volume hierarchy over the
// parts' boxes, never over skin meshes, so what you hover in the World is
// exactly what the Map would select there.

export interface Aabb {
  id: string;
  min: [number, number, number];
  max: [number, number, number];
}

interface BvhNode {
  min: [number, number, number];
  max: [number, number, number];
  left?: BvhNode;
  right?: BvhNode;
  items?: Aabb[];
}

const LEAF = 8;

function bounds(items: Aabb[]): { min: [number, number, number]; max: [number, number, number] } {
  const min: [number, number, number] = [Infinity, Infinity, Infinity];
  const max: [number, number, number] = [-Infinity, -Infinity, -Infinity];
  for (const b of items) {
    for (let i = 0; i < 3; i++) {
      if (b.min[i] < min[i]) min[i] = b.min[i];
      if (b.max[i] > max[i]) max[i] = b.max[i];
    }
  }
  return { min, max };
}

function build(items: Aabb[]): BvhNode {
  const { min, max } = bounds(items);
  if (items.length <= LEAF) return { min, max, items };
  const axis = max[0] - min[0] >= max[2] - min[2] ? 0 : 2;
  const sorted = [...items].sort((a, b) => a.min[axis] + a.max[axis] - (b.min[axis] + b.max[axis]));
  const mid = sorted.length >> 1;
  return { min, max, left: build(sorted.slice(0, mid)), right: build(sorted.slice(mid)) };
}

/** Distance along the ray to the box, or Infinity. */
function slab(o: number[], inv: number[], min: number[], max: number[]): number {
  let t0 = -Infinity;
  let t1 = Infinity;
  for (let i = 0; i < 3; i++) {
    let a = (min[i] - o[i]) * inv[i];
    let b = (max[i] - o[i]) * inv[i];
    if (a > b) [a, b] = [b, a];
    if (Number.isNaN(a)) a = -Infinity;
    if (Number.isNaN(b)) b = Infinity;
    t0 = Math.max(t0, a);
    t1 = Math.min(t1, b);
  }
  return t1 >= Math.max(t0, 0) ? Math.max(t0, 0) : Infinity;
}

export class Bvh {
  private readonly root: BvhNode | null;
  readonly size: number;

  constructor(items: Aabb[]) {
    this.size = items.length;
    this.root = items.length ? build(items) : null;
  }

  /** The nearest box a ray hits: origin and direction in world units. */
  ray(origin: [number, number, number], dir: [number, number, number]): string | null {
    if (!this.root) return null;
    const inv = dir.map((d) => (d === 0 ? Infinity : 1 / d));
    let best = Infinity;
    let hit: string | null = null;
    const stack: BvhNode[] = [this.root];
    while (stack.length) {
      const n = stack.pop()!;
      if (slab(origin, inv, n.min, n.max) >= best) continue;
      if (n.items) {
        for (const b of n.items) {
          const t = slab(origin, inv, b.min, b.max);
          if (t < best || (t === best && hit !== null && b.id < hit)) {
            best = t;
            hit = b.id;
          }
        }
      } else {
        stack.push(n.left!, n.right!);
      }
    }
    return hit;
  }
}
