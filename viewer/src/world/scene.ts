// The World's three.js scene, without a renderer: ground plates, plinths,
// buildings (instanced per kind, in the chosen skin), plain blocks and
// district blocks for semantic zoom, boundary walls and edge channels.
// Building it needs no WebGL, so it is tested and timed in Node.
import * as THREE from "three";
import type { Archetype, Kind } from "../generated/bundle";
import type { Channel } from "./channels";
import { type Level } from "./lod";
import { type Box, type Ground, PLINTH } from "./model";
import { KINDS, type Skin } from "./skins";
import type { Wall } from "./walls";

export interface Palette {
  ground: string;
  groundStroke: string;
  edge: string;
  accent: string;
  allowed: string;
  denied: string;
  wall: string;
  /** Colour per kind. */
  /** Colour per kind; a kind not listed takes its archetype's. */
  kind: Partial<Record<Kind, string>>;
  arch?: Partial<Record<Archetype, string>>;
  /** Plinth colours, indexed by provider. */
  providers: string[];
}

/** Where each box is drawn right now, for colour updates. */
interface Slot {
  mesh: THREE.InstancedMesh;
  index: number;
}

const UNIT = new THREE.BoxGeometry(1, 1, 1).translate(0, 0.5, 0);

export class WorldScene {
  readonly root = new THREE.Group();
  readonly boxes: Box[];
  private readonly byDistrict = new Map<string, Box[]>();
  private readonly skinMeshes = new Map<Kind, THREE.InstancedMesh>();
  private readonly plain: THREE.InstancedMesh;
  private readonly plinths: THREE.InstancedMesh;
  private readonly blocks: THREE.InstancedMesh;
  private readonly blockIds: string[] = [];
  private readonly slots = new Map<string, Slot[]>();
  private readonly channelsGroup = new THREE.Group();
  private readonly palette: Palette;
  private levels = new Map<string, Level>();
  private colours = new Map<string, THREE.Color>();
  private readonly scratch = new THREE.Matrix4();

  constructor(boxes: Box[], grounds: Ground[], walls: Wall[], skin: Skin, palette: Palette, providerOf: (b: Box) => number) {
    this.boxes = boxes;
    this.palette = palette;
    for (const b of boxes) {
      const list = this.byDistrict.get(b.region) ?? [];
      list.push(b);
      this.byDistrict.set(b.region, list);
    }
    const lambert = () => new THREE.MeshLambertMaterial({ color: 0xffffff });

    // Ground plates: regions, nested ones a little higher.
    const plates = new THREE.InstancedMesh(UNIT, lambert(), Math.max(1, grounds.length));
    plates.count = grounds.length;
    grounds.forEach((g, i) => {
      const lined = g.kind === "docks" || g.kind === "gates";
      this.scratch.compose(
        new THREE.Vector3(g.x + g.w / 2, -0.06 + g.depth * 0.02, g.z + g.d / 2),
        new THREE.Quaternion(),
        new THREE.Vector3(g.w, lined ? 0.02 : 0.06, g.d),
      );
      plates.setMatrixAt(i, this.scratch);
      // Nested regions alternate a shade, so each level reads as a step.
      plates.setColorAt(i, new THREE.Color(palette.ground).lerp(new THREE.Color(palette.groundStroke), g.depth % 2 ? 0.22 : 0));
    });
    plates.name = "ground";
    this.root.add(plates);

    // Plinths: one per part, coloured by provider (E7.6).
    this.plinths = new THREE.InstancedMesh(UNIT, lambert(), Math.max(1, boxes.length));
    this.plinths.name = "plinths";
    boxes.forEach((b, i) => {
      this.scratch.compose(
        new THREE.Vector3(b.x + b.w / 2, 0, b.z + b.d / 2),
        new THREE.Quaternion(),
        new THREE.Vector3(b.w + 0.08, PLINTH, b.d + 0.08),
      );
      this.plinths.setMatrixAt(i, this.scratch);
      const colour = b.provider ? palette.providers[providerOf(b) % palette.providers.length] : palette.groundStroke;
      this.plinths.setColorAt(i, new THREE.Color(colour));
    });
    this.root.add(this.plinths);

    // Buildings in the skin, one instanced mesh per kind.
    const perKind = new Map<Kind, number>();
    const archOf = new Map<Kind, Archetype>();
    for (const b of boxes) {
      perKind.set(b.kind, (perKind.get(b.kind) ?? 0) + 1);
      archOf.set(b.kind, b.archetype);
      this.archOf.set(b.kind, b.archetype);
    }
    // Software's kinds in their fixed order, then any other profile's.
    const kinds = [...KINDS, ...[...perKind.keys()].filter((k) => !KINDS.includes(k)).sort()];
    for (const k of kinds) {
      const n = perKind.get(k) ?? 0;
      if (!n) continue;
      const m = new THREE.InstancedMesh(skin.geometry(k, archOf.get(k)!), lambert(), n);
      m.name = `skin:${k}`;
      m.count = 0;
      m.frustumCulled = false;
      this.skinMeshes.set(k, m);
      this.root.add(m);
    }
    // Plain blocks for parts in districts seen from afar.
    this.plain = new THREE.InstancedMesh(UNIT, lambert(), Math.max(1, boxes.length));
    this.plain.name = "plain";
    this.plain.count = 0;
    this.plain.frustumCulled = false;
    this.root.add(this.plain);
    // One block per district at context level.
    const districts = [...this.byDistrict.keys()].sort();
    this.blocks = new THREE.InstancedMesh(UNIT, lambert(), Math.max(1, districts.length));
    this.blocks.name = "districts";
    this.blocks.count = 0;
    this.blocks.frustumCulled = false;
    this.blockIds.push(...districts);
    this.root.add(this.blocks);

    // Boundary walls and their gates.
    for (const w of walls) this.root.add(wallMesh(w, palette));

    this.channelsGroup.name = "channels";
    this.root.add(this.channelsGroup);
  }

  private readonly archOf = new Map<Kind, Archetype>();
  private kindHex(k: Kind): string {
    const a = this.archOf.get(k);
    return this.palette.kind[k] ?? (a && this.palette.arch?.[a]) ?? this.palette.edge;
  }
  private readonly kindColours = new Map<Kind, THREE.Color>();
  private kindColour(k: Kind): THREE.Color {
    let c = this.kindColours.get(k);
    if (!c) {
      c = new THREE.Color(this.kindHex(k));
      this.kindColours.set(k, c);
    }
    return c;
  }

  /** Draw calls the scene needs (instanced meshes count once). */
  drawCalls(): number {
    let n = 0;
    this.root.traverse((o) => {
      if ((o as THREE.Mesh).isMesh || (o as THREE.Line).isLine) n++;
    });
    return n;
  }

  /** Instances currently drawn (buildings, blocks and districts). */
  instances(): number {
    let n = this.plain.count + this.blocks.count;
    for (const m of this.skinMeshes.values()) n += m.count;
    return n;
  }

  /** The district IDs, for LOD sizing. */
  districts(): { id: string; x: number; z: number; w: number; d: number; parts: number }[] {
    return [...this.byDistrict.entries()].map(([id, list]) => {
      let x0 = Infinity;
      let z0 = Infinity;
      let x1 = -Infinity;
      let z1 = -Infinity;
      for (const b of list) {
        x0 = Math.min(x0, b.x);
        z0 = Math.min(z0, b.z);
        x1 = Math.max(x1, b.x + b.w);
        z1 = Math.max(z1, b.z + b.d);
      }
      return { id, x: x0, z: z0, w: x1 - x0, d: z1 - z0, parts: list.length };
    });
  }

  /**
   * Apply per-district levels: refill the instanced meshes so only what is
   * seen is drawn. Returns whether anything changed.
   */
  setLevels(levels: Map<string, Level>, positions?: Map<string, Box>): boolean {
    let changed = !!positions;
    for (const [id, l] of levels) if (this.levels.get(id) !== l) changed = true;
    if (!changed && this.levels.size) return false;
    this.levels = new Map(levels);
    this.slots.clear();
    const counts = new Map<THREE.InstancedMesh, number>();
    const m4 = this.scratch;
    const put = (mesh: THREE.InstancedMesh, id: string, b: Box, h: number) => {
      const i = counts.get(mesh) ?? 0;
      counts.set(mesh, i + 1);
      // Scale and translate only: no allocations per instance.
      m4.makeScale(b.w, h, b.d).setPosition(b.x + b.w / 2, PLINTH, b.z + b.d / 2);
      mesh.setMatrixAt(i, m4);
      mesh.setColorAt(i, this.colours.get(id) ?? this.kindColour(b.kind));
      const list = this.slots.get(id);
      if (list) list.push({ mesh, index: i });
      else this.slots.set(id, [{ mesh, index: i }]);
    };
    for (const b0 of this.boxes) {
      const b = positions?.get(b0.id) ?? b0;
      const l = levels.get(b0.region) ?? 0;
      if (l === 2) put(this.skinMeshes.get(b0.kind)!, b0.id, b, b0.h);
      else if (l === 1) put(this.plain, b0.id, b, b0.h);
    }
    let bi = 0;
    for (const id of this.blockIds) {
      if ((levels.get(id) ?? 0) !== 0) continue;
      const list = this.byDistrict.get(id)!;
      let x0 = Infinity;
      let z0 = Infinity;
      let x1 = -Infinity;
      let z1 = -Infinity;
      let h = 0;
      for (const b0 of list) {
        const b = positions?.get(b0.id) ?? b0;
        x0 = Math.min(x0, b.x);
        z0 = Math.min(z0, b.z);
        x1 = Math.max(x1, b.x + b.w);
        z1 = Math.max(z1, b.z + b.d);
        h += b0.h;
      }
      h = (h / list.length) * 0.8;
      this.scratch.compose(new THREE.Vector3((x0 + x1) / 2, PLINTH, (z0 + z1) / 2), new THREE.Quaternion(), new THREE.Vector3(x1 - x0, h, z1 - z0));
      this.blocks.setMatrixAt(bi, this.scratch);
      this.blocks.setColorAt(bi, new THREE.Color(this.palette.groundStroke));
      bi++;
    }
    this.blocks.count = bi;
    this.plain.count = counts.get(this.plain) ?? 0;
    for (const m of this.skinMeshes.values()) m.count = counts.get(m) ?? 0;
    for (const m of [this.plain, this.blocks, ...this.skinMeshes.values()]) {
      m.instanceMatrix.needsUpdate = true;
      if (m.instanceColor) m.instanceColor.needsUpdate = true;
    }
    if (positions) {
      // Plinths follow the buildings while morphing.
      this.boxes.forEach((b0, i) => {
        const b = positions.get(b0.id) ?? b0;
        this.scratch.compose(new THREE.Vector3(b.x + b.w / 2, 0, b.z + b.d / 2), new THREE.Quaternion(), new THREE.Vector3(b.w + 0.08, PLINTH, b.d + 0.08));
        this.plinths.setMatrixAt(i, this.scratch);
      });
      this.plinths.instanceMatrix.needsUpdate = true;
    }
    return true;
  }

  /** Colour each part: selection, reach and fading, like the Map. */
  colour(
    selected: string | null,
    hops: Map<string, number> | null,
    hover: string | null,
    bg: string,
    layers?: Map<string, { tint?: string; outline?: string; faded?: boolean }>,
  ): void {
    const fade = new THREE.Color(bg);
    this.colours.clear();
    for (const b of this.boxes) {
      const over = layers?.get(b.id);
      const c = new THREE.Color(over?.tint ?? this.kindHex(b.kind));
      if (over?.outline) c.lerp(new THREE.Color(over.outline), 0.6);
      if (over?.faded) c.lerp(fade, 0.75);
      if (b.id === selected) c.set(this.palette.accent);
      else if (hops && !hops.has(b.id)) c.lerp(fade, 0.72);
      else if (hops) c.lerp(fade, Math.min(0.45, (hops.get(b.id) ?? 0) * 0.12));
      if (b.id === hover && b.id !== selected) c.lerp(new THREE.Color(this.palette.accent), 0.4);
      this.colours.set(b.id, c);
      for (const s of this.slots.get(b.id) ?? []) s.mesh.setColorAt(s.index, c);
    }
    for (const m of [this.plain, ...this.skinMeshes.values()]) if (m.instanceColor) m.instanceColor.needsUpdate = true;
  }

  /** Replace the drawn edge channels. */
  setChannels(chs: Channel[]): void {
    for (const c of [...this.channelsGroup.children]) {
      this.channelsGroup.remove(c);
      disposeTree(c);
    }
    for (const ch of chs) {
      const pts = ch.points.map(([x, y, z]) => new THREE.Vector3(x, y, z));
      if (ch.kind === "pipe") {
        const curve = new THREE.CatmullRomCurve3(pts, false, "catmullrom", 0.1);
        const tube = new THREE.Mesh(
          new THREE.TubeGeometry(curve, Math.max(8, pts.length * 8), 0.09, 6, false),
          new THREE.MeshLambertMaterial({ color: this.palette.edge, transparent: ch.inferred, opacity: ch.inferred ? 0.55 : 1 }),
        );
        tube.name = ch.key;
        this.channelsGroup.add(tube);
      } else if (ch.kind === "road") {
        this.channelsGroup.add(ribbon(pts, 0.22, this.palette.edge, ch.inferred, ch.key));
      } else {
        const geo = new THREE.BufferGeometry().setFromPoints(new THREE.CatmullRomCurve3(pts).getPoints(Math.max(12, pts.length * 10)));
        const mat = new THREE.LineDashedMaterial({ color: this.palette.edge, dashSize: ch.inferred ? 0.25 : 10, gapSize: ch.inferred ? 0.18 : 0 });
        const line = new THREE.Line(geo, mat);
        line.computeLineDistances();
        line.name = ch.key;
        this.channelsGroup.add(line);
      }
    }
  }

  dispose(): void {
    disposeTree(this.root);
  }
}

/** A flat ribbon along a polyline, for roads. */
function ribbon(pts: THREE.Vector3[], width: number, colour: string, inferred: boolean, name: string): THREE.Mesh {
  const pos: number[] = [];
  for (let i = 0; i + 1 < pts.length; i++) {
    const a = pts[i];
    const b = pts[i + 1];
    const dir = new THREE.Vector3().subVectors(b, a).setY(0).normalize();
    const n = new THREE.Vector3(-dir.z, 0, dir.x).multiplyScalar(width / 2);
    const [a1, a2, b1, b2] = [a.clone().add(n), a.clone().sub(n), b.clone().add(n), b.clone().sub(n)];
    pos.push(...a1.toArray(), ...a2.toArray(), ...b1.toArray(), ...b1.toArray(), ...a2.toArray(), ...b2.toArray());
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.Float32BufferAttribute(pos, 3));
  g.computeVertexNormals();
  const m = new THREE.Mesh(g, new THREE.MeshBasicMaterial({ color: colour, side: THREE.DoubleSide, transparent: inferred, opacity: inferred ? 0.5 : 0.9 }));
  m.name = name;
  return m;
}

function wallMesh(w: Wall, p: Palette): THREE.Group {
  const g = new THREE.Group();
  g.name = `wall:${w.id}`;
  const h = 2.6;
  const mat = new THREE.MeshBasicMaterial({ color: p.wall, transparent: true, opacity: 0.18, side: THREE.DoubleSide, depthWrite: false });
  const sides: [number, number, number, number][] = [
    [w.x, w.z, w.x + w.w, w.z],
    [w.x + w.w, w.z, w.x + w.w, w.z + w.d],
    [w.x + w.w, w.z + w.d, w.x, w.z + w.d],
    [w.x, w.z + w.d, w.x, w.z],
  ];
  for (const [x0, z0, x1, z1] of sides) {
    const len = Math.hypot(x1 - x0, z1 - z0);
    const plane = new THREE.Mesh(new THREE.PlaneGeometry(len, h), mat);
    plane.position.set((x0 + x1) / 2, h / 2, (z0 + z1) / 2);
    plane.rotation.y = -Math.atan2(z1 - z0, x1 - x0);
    g.add(plane);
  }
  for (const c of w.crossings) {
    const gate = new THREE.Mesh(
      new THREE.BoxGeometry(0.5, h * 0.9, 0.5).translate(0, (h * 0.9) / 2, 0),
      new THREE.MeshBasicMaterial({ color: c.allowed ? p.allowed : p.denied, transparent: true, opacity: 0.85 }),
    );
    gate.position.set(c.at[0], 0, c.at[1]);
    gate.name = `gate:${c.edge}`;
    g.add(gate);
  }
  return g;
}

function disposeTree(o: THREE.Object3D): void {
  o.traverse((x) => {
    const m = x as THREE.Mesh;
    if (m.geometry && m.geometry !== UNIT) m.geometry.dispose();
    const mat = m.material as THREE.Material | THREE.Material[] | undefined;
    if (Array.isArray(mat)) mat.forEach((y) => y.dispose());
    else mat?.dispose();
  });
}
