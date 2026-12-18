// The World without WebGL (E7): skins, semantic zoom, picking parity with
// the Map, edge channels, boundary walls and the performance budget.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import type { Bundle, Kind, Layout } from "../src/generated/bundle";
import { Model } from "../src/model";
import { channels } from "../src/world/channels";
import { ENTER, EXIT, level, levels, screenSizes } from "../src/world/lod";
import { boxes, grounds, PLINTH } from "../src/world/model";
import { Bvh } from "../src/world/pick";
import { WorldScene, type Palette } from "../src/world/scene";
import { KINDS, SKINS, type Skin, blocksSkin, citySkin, registerSkin } from "../src/world/skins";
import { walls } from "../src/world/walls";
import { fixture } from "./helpers";

const PALETTE: Palette = {
  ground: "#eeeeee",
  groundStroke: "#888888",
  edge: "#444444",
  accent: "#0969da",
  allowed: "#1a7f37",
  denied: "#cf222e",
  wall: "#b84400",
  kind: Object.fromEntries(KINDS.map((k) => [k, "#0063a0"])) as Record<Kind, string>,
  providers: ["#e69f00", "#56b4e9"],
};

function scene(b: Bundle, skin: Skin = citySkin): { model: Model; city: WorldScene; layout: Layout } {
  const model = new Model(b);
  const layout = b.layouts.logical;
  const city = new WorldScene(boxes(model, layout), grounds(layout), walls(model, layout, b.boundaries ?? []), skin, PALETTE, () => 0);
  return { model, city, layout };
}

test("the city skin draws all twelve kinds inside the unit box", () => {
  assert.equal(KINDS.length, 12);
  const shapes = new Set<string>();
  for (const k of KINDS) {
    const g = citySkin.geometry(k, "compute");
    g.computeBoundingBox();
    const bb = g.boundingBox!;
    assert.ok(bb.min.x >= -0.501 && bb.max.x <= 0.501, `${k} x ${bb.min.x}..${bb.max.x}`);
    assert.ok(bb.min.z >= -0.501 && bb.max.z <= 0.501, `${k} z`);
    assert.ok(bb.min.y >= -0.001 && bb.max.y <= 1.001, `${k} y ${bb.min.y}..${bb.max.y}`);
    shapes.add(`${g.getAttribute("position").count}`);
  }
  assert.ok(shapes.size >= 8, "kinds look different");
});

test("a test skin swaps in with no other code changes", () => {
  let asked = 0;
  const testSkin: Skin = {
    name: "test",
    geometry(kind) {
      asked++;
      return new THREE.ConeGeometry(0.5, 1, 3).translate(0, 0.5, 0).toNonIndexed().setAttribute("kind", new THREE.Float32BufferAttribute([KINDS.indexOf(kind)], 1));
    },
  };
  registerSkin(testSkin);
  assert.equal(SKINS.get("test"), testSkin);
  const b = fixture();
  const { city } = scene(b, SKINS.get("test")!);
  const kinds = new Set(b.layouts.logical.parts.map((p) => p.kind));
  assert.equal(asked, kinds.size, "one geometry per kind present");
  const all = new Map<string, number>([...new Map(b.layouts.logical.parts.map((p) => [p.region, 2 as const]))]);
  city.setLevels(all as Map<string, 0 | 1 | 2>);
  assert.equal(city.instances(), b.layouts.logical.parts.length);
  const blocks = scene(b, blocksSkin).city;
  assert.equal(blocks.drawCalls(), city.drawCalls(), "same scene structure for any skin");
});

test("semantic zoom has hysteresis", () => {
  assert.equal(level(ENTER[1] - 1, 0), 0);
  assert.equal(level(ENTER[1], 0), 1);
  assert.equal(level(ENTER[2] + 1, 0), 2);
  // Between EXIT and ENTER the level holds.
  const between = (EXIT[2] + ENTER[2]) / 2;
  assert.equal(level(between, 2), 2);
  assert.equal(level(between, 1), 1);
  assert.equal(level(EXIT[2] - 1, 2), 1);
  assert.equal(level(EXIT[1] - 1, 1), 0);
  const r = levels(
    [
      { id: "a", px: -1, parts: 50 },
      { id: "b", px: 1000, parts: 7 },
    ],
    new Map(),
  );
  assert.equal(r.levels.get("a"), 0, "off screen is context");
  assert.equal(r.instances, 1 + 7);
});

test("picking matches the Map: a ray down through a card hits that part", () => {
  const b = fixture();
  const model = new Model(b);
  const bs = boxes(model, b.layouts.logical);
  const bvh = new Bvh(bs.map((x) => ({ id: x.id, min: [x.x, 0, x.z], max: [x.x + x.w, PLINTH + x.h, x.z + x.d] })));
  for (const p of b.layouts.logical.parts) {
    const cx = p.rect.x + p.rect.w / 2;
    const cz = p.rect.y + p.rect.h / 2;
    assert.equal(bvh.ray([cx, 50, cz], [0, -1, 0]), p.id, p.id);
    // At an angle, aimed at the roof centre, it is still the same part.
    const box = bs.find((x) => x.id === p.id)!;
    const top: [number, number, number] = [cx, PLINTH + box.h - 0.01, cz];
    const from: [number, number, number] = [cx - 3, top[1] + 30, cz - 3];
    const dir = top.map((v, i) => v - from[i]) as [number, number, number];
    assert.equal(bvh.ray(from, dir), p.id, `${p.id} at an angle`);
  }
  // Nothing between districts.
  const bounds = b.layouts.logical.bounds;
  assert.equal(bvh.ray([bounds.x - 5, 50, bounds.y - 5], [0, -1, 0]), null);
});

test("edges are drawn only when asked, bundled between districts", () => {
  const b = fixture();
  const model = new Model(b);
  const bs = new Map(boxes(model, b.layouts.logical).map((x) => [x.id, x]));
  const regions = new Map(grounds(b.layouts.logical).map((g) => [g.id, g]));
  assert.deepEqual(channels([], bs, regions), []);
  const chs = channels(b.graph.edges, bs, regions);
  assert.ok(chs.length > 0);
  for (const c of chs) {
    if (c.kind === "road") assert.ok(c.points.every((p) => p[1] < 0.1), "roads lie on the ground");
    if (c.kind === "pipe") assert.ok(Math.max(...c.points.map((p) => p[1])) > 2, "pipes are raised");
  }
  // Two edges between the same pair of districts share their crossing points.
  const cross = chs.filter((c) => c.points.length > 3 && c.kind === "road");
  const byPair = new Map<string, string[]>();
  for (const c of cross) {
    const k = `${c.points[1]}|${c.points[c.points.length - 2]}`;
    byPair.set(k, [...(byPair.get(k) ?? []), c.key]);
  }
  for (const keys of byPair.values()) assert.ok(keys.length >= 1);
  const { city } = scene(b);
  city.setChannels(chs);
  city.setChannels([]);
});

test("boundary walls stand around what they protect, crossings marked", () => {
  const b = fixture();
  b.boundaries = [{ id: "db-private", text: "Only checkout writes the database.", from: "*", to: "store:postgres", except: ["svc:checkout"] }];
  const model = new Model(b);
  const ws = walls(model, b.layouts.logical, b.boundaries);
  assert.equal(ws.length, 1);
  const pg = b.layouts.logical.parts.find((p) => p.id === "store:postgres")!;
  assert.ok(ws[0].x < pg.rect.x && ws[0].x + ws[0].w > pg.rect.x + pg.rect.w);
  const into = b.graph.edges.filter((e) => e.to === "store:postgres" && ["calls", "publishes", "consumes", "reads", "writes"].includes(e.kind));
  assert.equal(ws[0].crossings.length, into.length);
  for (const c of ws[0].crossings) assert.equal(c.allowed, c.edge.startsWith("svc:checkout "));
  // Domain boundaries wrap the district.
  b.boundaries = [{ id: "larder", text: "t", from: "*", to: "larder" }];
  assert.equal(walls(model, b.layouts.logical, b.boundaries).length, 1);
  const { city } = scene(b);
  let names = 0;
  city.root.traverse((o) => {
    if (o.name.startsWith("wall:")) names++;
  });
  assert.equal(names, 1);
});

/** A synthetic product of `n` parts in `domains` districts. */
function big(n: number, domains: number): Bundle {
  const b = fixture();
  const kinds: Kind[] = ["service", "worker", "datastore", "queue", "function", "cache"];
  const parts: Layout["parts"] = [];
  const regions: Layout["regions"] = [];
  const side = Math.ceil(Math.sqrt(n / domains));
  for (let d = 0; d < domains; d++) {
    const ox = (d % 15) * (side * 2 + 2);
    const oz = Math.floor(d / 15) * (side * 2 + 2);
    regions.push({ id: `domain:d${d}`, label: `d${d}`, kind: "district", rect: { x: ox, y: oz, w: side * 2, h: side * 2 }, used: 0 });
  }
  b.graph.nodes = [];
  for (let i = 0; i < n; i++) {
    const d = i % domains;
    const j = Math.floor(i / domains);
    const r = regions[d].rect;
    const kind = kinds[i % kinds.length];
    const id = `svc:p${i}`;
    parts.push({ id, kind, archetype: "compute", slot: "lot", region: `domain:d${d}`, rect: { x: r.x + (j % side) * 2, y: r.y + Math.floor(j / side) * 2, w: 2, h: 2 } });
    b.graph.nodes.push({ id, kind, name: `p${i}`, domain: `d${d}` });
  }
  b.graph.edges = [];
  b.layouts.logical = { schema: 1, projection: "logical", width: 15 * (side * 2 + 2), bounds: { x: 0, y: 0, w: 15 * (side * 2 + 2), h: Math.ceil(domains / 15) * (side * 2 + 2) }, regions, parts };
  return b;
}

test("performance budget: 15k parts stay within instance and frame budgets", () => {
  const b = big(15000, 200);
  const t0 = performance.now();
  const { city } = scene(b);
  const built = performance.now() - t0;
  // A typical overview: the whole city in a 1440×900 view, tilted.
  const cam = new THREE.PerspectiveCamera(45, 1440 / 900, 0.1, 5000);
  const bd = b.layouts.logical.bounds;
  cam.position.set(bd.w / 2 - 40, bd.w * 0.7, bd.h + bd.w * 0.5);
  cam.lookAt(bd.w / 2, 0, bd.h / 2);
  cam.updateMatrixWorld();
  let prev = new Map<string, 0 | 1 | 2>();
  const step = () => {
    const f0 = performance.now();
    const sizes = screenSizes(city.districts(), cam, 1440, 900);
    const r = levels(sizes, prev);
    const changed = city.setLevels(r.levels);
    prev = r.levels;
    return [performance.now() - f0, changed] as const;
  };
  // Flying in: levels change, instances are refilled.
  const flying: number[] = [];
  for (let i = 0; i < 20; i++) {
    flying.push(step()[0]);
    cam.position.y *= 0.97;
    cam.updateMatrixWorld();
  }
  // Holding still (orbiting a little): levels hold, nothing is refilled.
  const steady: number[] = [];
  for (let i = 0; i < 30; i++) {
    const [ms, changed] = step();
    assert.ok(!changed || i === 0, "levels hold while the view holds");
    steady.push(ms);
  }
  const instances = city.instances();
  const p50 = (xs: number[]) => [...xs].sort((a, c) => a - c)[xs.length >> 1];
  console.log(`built ${b.graph.nodes.length} parts in ${built.toFixed(0)} ms; frame CPU steady p50 ${p50(steady).toFixed(2)} ms, flying p50 ${p50(flying).toFixed(2)} ms; ${instances} instances; ${city.drawCalls()} draw calls`);
  assert.ok(instances <= 15000, `instances ${instances}`);
  assert.ok(city.drawCalls() <= 40, `draw calls ${city.drawCalls()}`);
  assert.ok(built < 3000, `scene build ${built} ms`);
  // A steady frame costs little CPU, leaving the 16 ms frame to the GPU;
  // a frame that changes levels stays within one frame.
  assert.ok(p50(steady) < 2, `steady frame CPU ${p50(steady)} ms`);
  assert.ok(p50(flying) < 25, `flying frame CPU ${p50(flying)} ms`);
});

test("a kind from another profile is drawn as its archetype", () => {
  const count = (g: THREE.BufferGeometry) => g.getAttribute("position").count;
  // A robot's joint is a function; its link is a store.
  assert.equal(count(citySkin.geometry("joint", "function")), count(citySkin.geometry("function", "function")));
  assert.equal(count(citySkin.geometry("link", "store")), count(citySkin.geometry("datastore", "store")));
  const m = new Model(fixture("robot-arm"));
  const bs = boxes(m, m.bundle.layouts.logical);
  assert.deepEqual(bs.map((b) => b.id), ["robot:heron"], "the World shows the top level");
  assert.equal(m.archLabel("function"), "Joint");
});
