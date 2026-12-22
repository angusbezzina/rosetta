// The 3D World view (E7): the shared layout extruded. Camera glides to the
// selection (E7.2), districts zoom semantically (E7.3), picking uses the
// layout boxes (E7.4), edges appear on demand (E7.5), plinths and boundary
// walls show hosting and rules (E7.6), and the switch from the Map is a
// camera tilt from top-down (E7.7).
import CameraControls from "camera-controls";
import * as THREE from "three";
import type { ViewHandle } from "../app";
import { h } from "../dom";
import { nearest } from "../map";
import type { Model } from "../model";
import { activeLayers, envStatus, marks, partShown } from "../layers";
import { type State, type Store, stageOf } from "../state";
import { getViewport, setViewport } from "../viewport";
import { channels } from "./channels";
import { type Level, levels, screenSizes } from "./lod";
import { type Box, PLINTH, boxes, grounds, providerIndex } from "./model";
import { Bvh } from "./pick";
import { type Palette, WorldScene } from "./scene";
import { SKINS, citySkin } from "./skins";
import { walls } from "./walls";

CameraControls.install({ THREE });

const PROVIDERS = ["#e69f00", "#56b4e9", "#009e73", "#cc79a7", "#d55e00", "#0072b2", "#f0e442", "#999999"];
const TILT = Math.PI * 0.3;
const MORPH_MS = 700;

export function webglAvailable(): boolean {
  try {
    const c = document.createElement("canvas");
    return !!(c.getContext("webgl2") ?? c.getContext("webgl"));
  } catch {
    return false;
  }
}

function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#888888";
}

function palette(): Palette {
  const kind = (a: string) => cssVar(`--arch-${a}`);
  return {
    ground: cssVar("--region"),
    groundStroke: cssVar("--region-stroke"),
    edge: cssVar("--edge"),
    accent: cssVar("--accent"),
    allowed: "#1a7f37",
    denied: "#cf222e",
    wall: cssVar("--arch-external"),
    arch: {
      interface: kind("interface"),
      compute: kind("compute"),
      function: kind("function"),
      stream: kind("stream"),
      store: kind("store"),
      blob: kind("blob"),
      library: kind("library"),
      external: kind("external"),
      gate: kind("gate"),
    },
    kind: {
      actor: kind("gate"),
      entry: kind("gate"),
      frontend: kind("interface"),
      service: kind("compute"),
      worker: kind("compute"),
      function: kind("function"),
      datastore: kind("store"),
      cache: kind("store"),
      queue: kind("stream"),
      object_storage: kind("blob"),
      external: kind("external"),
      package: kind("library"),
    },
    providers: PROVIDERS,
  };
}

function reducedMotion(): boolean {
  return typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export class WorldView implements ViewHandle {
  readonly el: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly renderer: THREE.WebGLRenderer;
  private readonly camera: THREE.PerspectiveCamera;
  private readonly controls: CameraControls;
  private readonly scene = new THREE.Scene();
  private readonly labels: HTMLElement;
  private readonly tip: HTMLElement;
  private readonly stats: HTMLElement | null;
  private city!: WorldScene;
  private bvh!: Bvh;
  private byId = new Map<string, Box>();
  private lod = new Map<string, Level>();
  private hover: string | null = null;
  private dirty = true;
  private raf = 0;
  private readonly clock = new THREE.Clock();
  private readonly observer: ResizeObserver;
  private morph: { from: Map<string, Box>; to: Map<string, Box>; start: number } | null = null;
  private frames: number[] = [];

  constructor(model: Model, store: Store) {
    this.model = model;
    this.store = store;
    const canvas = h("canvas", {
      class: "world-canvas",
      tabindex: 0,
      role: "application",
      "aria-roledescription": "3D map",
      "aria-label": `3D world of ${model.bundle.product.name}. Drag to orbit, scroll to zoom, arrow keys move between parts, F fits, Enter opens details.`,
    });
    this.labels = h("div", { class: "world-labels", "aria-hidden": "true" });
    this.tip = h("div", { class: "world-tip", role: "tooltip", hidden: true });
    this.stats = location.hash.includes("stats=1") ? h("div", { class: "world-stats" }) : null;
    this.el = h("div", { class: "world" }, canvas, this.labels, this.tip, this.stats);
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true, powerPreference: "high-performance" });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.camera = new THREE.PerspectiveCamera(45, 1, 0.1, 5000);
    this.controls = new CameraControls(this.camera, canvas);
    this.controls.smoothTime = 0.22;
    this.controls.maxPolarAngle = Math.PI * 0.46;
    this.controls.dollyToCursor = true;
    this.controls.addEventListener("control", () => (this.dirty = true));
    this.scene.add(new THREE.HemisphereLight(0xffffff, 0x445566, 1.6));
    const sun = new THREE.DirectionalLight(0xffffff, 1.4);
    sun.position.set(-40, 80, -20);
    this.scene.add(sun);

    this.build(store.get());
    this.startCamera();
    this.listen(canvas);
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(this.el);
    const loop = () => {
      this.raf = requestAnimationFrame(loop);
      this.frame();
    };
    this.raf = requestAnimationFrame(loop);
  }

  private skin() {
    const name = new URLSearchParams(location.hash.slice(1)).get("skin");
    return (name && SKINS.get(name)) || citySkin;
  }

  private build(st: State): void {
    this.city?.dispose();
    if (this.city) this.scene.remove(this.city.root);
    const layout = this.model.grouped(st.proj);
    // Hidden graph layers leave their lots empty; nothing else moves.
    const bs = boxes(this.model, layout).filter((b) => partShown(this.model, st, b.id));
    this.byId = new Map(bs.map((b) => [b.id, b]));
    this.scene.background = new THREE.Color(cssVar("--bg"));
    this.city = new WorldScene(bs, grounds(layout), walls(this.model, layout, this.model.bundle.boundaries ?? []), this.skin(), palette(), (b) => providerIndex(b.provider ?? "", PROVIDERS.length));
    this.scene.add(this.city.root);
    this.bvh = new Bvh(bs.map((b) => ({ id: b.id, min: [b.x, 0, b.z], max: [b.x + b.w, PLINTH + b.h, b.z + b.d] })));
    this.lod = new Map();
    this.applyLod(true);
    this.paint(st);
    this.edges(st);
  }

  /** Open where the Map was looking, top-down, then tilt (E7.7). */
  private startCamera(): void {
    const st = this.store.get();
    const v = getViewport(st.proj);
    const b = this.model.grouped(st.proj).bounds;
    const cx = v?.cx ?? b.x + b.w / 2;
    const cz = v?.cy ?? b.y + b.h / 2;
    const w = v?.w ?? Math.max(b.w, b.h) + 6;
    const dist = w / (2 * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2)));
    void this.controls.setLookAt(cx, dist, cz + 0.001, cx, 0, cz, false);
    void this.controls.rotatePolarTo(TILT, !reducedMotion());
    void this.controls.rotateAzimuthTo(-Math.PI / 10, !reducedMotion());
  }

  private resize(): void {
    const r = this.el.getBoundingClientRect();
    if (!r.width || !r.height) return;
    this.renderer.setSize(r.width, r.height, false);
    this.camera.aspect = r.width / r.height;
    this.camera.updateProjectionMatrix();
    this.dirty = true;
  }

  private frame(): void {
    const dt = this.clock.getDelta();
    const moved = this.controls.update(dt);
    if (this.morph) this.stepMorph();
    if (!moved && !this.dirty && !this.morph) return;
    const t0 = performance.now();
    this.applyLod(false);
    this.renderer.render(this.scene, this.camera);
    this.placeLabels();
    this.dirty = false;
    if (this.stats) {
      this.frames.push(performance.now());
      this.frames = this.frames.filter((t) => t > performance.now() - 1000);
      this.stats.textContent = `${this.frames.length} fps · ${this.city.instances()} instances · ${this.renderer.info.render.calls} draw calls · ${(performance.now() - t0).toFixed(1)} ms`;
    }
  }

  /** Screen size of each district; pick its level. */
  private applyLod(force: boolean): void {
    const r = this.el.getBoundingClientRect();
    const W = r.width || 800;
    const H = r.height || 600;
    const sizes = screenSizes(this.city.districts(), this.camera, W, H);
    const next = levels(sizes, this.lod);
    if (this.city.setLevels(next.levels) || force) {
      this.lod = next.levels;
      this.paint(this.store.get());
    }
  }

  private paint(st: State): void {
    const sel = st.sel ? (this.model.resolve(st.sel) ?? null) : null;
    const hops = sel ? this.model.blast(sel, st.blast) : null;
    const stage = stageOf(this.model, st);
    const over = new Map<string, { tint?: string; outline?: string; faded?: boolean }>();
    for (const b of this.city.boxes) {
      const m = marks(this.model, st, b.id);
      const env = envStatus(this.model, b.id, stage);
      if (m?.tint || m?.outline || env === "absent") over.set(b.id, { tint: m?.tint, outline: m?.outline, faded: env === "absent" });
    }
    this.city.colour(sel, hops, this.hover, cssVar("--bg"), over);
    this.dirty = true;
  }

  private edges(st: State): void {
    const sel = st.sel ? this.model.resolve(st.sel) : undefined;
    const own =
      st.edges === "all"
        ? this.model.bundle.graph.edges
        : st.edges === "selection" && sel
          ? [...this.model.flows(sel, "down"), ...this.model.flows(sel, "up")]
          : [];
    const list = [...own, ...activeLayers(st).flatMap((l) => l.lines?.(this.model) ?? [])];
    const regions = new Map(grounds(this.model.grouped(st.proj)).map((g) => [g.id, g]));
    this.city.setChannels(channels(list, this.byId, regions));
    this.dirty = true;
  }

  /** Glide to a part (E7.2); reduced motion cuts instead. */
  private glide(id: string): void {
    const b = this.byId.get(id);
    if (!b) return;
    const pad = 6;
    const box = new THREE.Box3(new THREE.Vector3(b.x - pad, 0, b.z - pad), new THREE.Vector3(b.x + b.w + pad, PLINTH + b.h, b.z + b.d + pad));
    void this.controls.fitToBox(box, !reducedMotion(), { cover: false });
  }

  private placeLabels(): void {
    const r = this.el.getBoundingClientRect();
    const W = r.width;
    const H = r.height;
    const v = new THREE.Vector3();
    const items: { text: string; x: number; y: number; d: number; strong: boolean }[] = [];
    const layout = this.model.grouped(this.store.get().proj);
    for (const g of layout.regions) {
      if (g.parent) continue;
      v.set(g.rect.x, 0.3, g.rect.y).project(this.camera);
      if (v.z >= 1) continue;
      const text = g.kind === "district" ? this.model.domainName(g.label === "Unassigned" ? null : g.label) : g.label;
      items.push({ text, x: ((v.x + 1) / 2) * W, y: ((1 - v.y) / 2) * H, d: 0, strong: true });
    }
    const cam = this.camera.position;
    const near: { b: Box; d: number }[] = [];
    for (const b of this.city.boxes) {
      if ((this.lod.get(b.region) ?? 0) < 2) continue;
      near.push({ b, d: cam.distanceTo(v.set(b.x + b.w / 2, b.h, b.z + b.d / 2)) });
    }
    near.sort((a, c) => a.d - c.d);
    const st = this.store.get();
    for (const { b, d } of near.slice(0, 120)) {
      v.set(b.x + b.w / 2, PLINTH + b.h + 0.3, b.z + b.d / 2).project(this.camera);
      if (v.z >= 1 || v.x < -1 || v.x > 1 || v.y < -1 || v.y > 1) continue;
      const m = marks(this.model, st, b.id);
      const text = [this.model.node(b.id)?.name ?? b.id, m?.badge, m?.label ? `“${m.label}”` : ""].filter(Boolean).join(" ");
      items.push({ text, x: ((v.x + 1) / 2) * W, y: ((1 - v.y) / 2) * H, d, strong: false });
    }
    while (this.labels.childElementCount > items.length) this.labels.lastElementChild!.remove();
    while (this.labels.childElementCount < items.length) this.labels.append(h("span", {}));
    items.forEach((it, i) => {
      const el = this.labels.children[i] as HTMLElement;
      if (el.textContent !== it.text) el.textContent = it.text;
      el.className = it.strong ? "district" : "part";
      el.style.transform = `translate(${it.x.toFixed(1)}px, ${it.y.toFixed(1)}px) translate(-50%, -100%)`;
    });
  }

  private pick(clientX: number, clientY: number): string | null {
    const r = this.el.getBoundingClientRect();
    const ndc = new THREE.Vector2(((clientX - r.left) / r.width) * 2 - 1, -((clientY - r.top) / r.height) * 2 + 1);
    const ray = new THREE.Raycaster();
    ray.setFromCamera(ndc, this.camera);
    const o = ray.ray.origin;
    const d = ray.ray.direction;
    return this.bvh.ray([o.x, o.y, o.z], [d.x, d.y, d.z]);
  }

  private listen(canvas: HTMLCanvasElement): void {
    let down: [number, number] | null = null;
    canvas.addEventListener("pointerdown", (e) => (down = [e.clientX, e.clientY]));
    canvas.addEventListener("pointerup", (e) => {
      if (down && Math.abs(e.clientX - down[0]) + Math.abs(e.clientY - down[1]) < 4) {
        this.store.set({ sel: this.pick(e.clientX, e.clientY) });
      }
      down = null;
    });
    canvas.addEventListener("pointermove", (e) => {
      const id = this.pick(e.clientX, e.clientY);
      if (id !== this.hover) {
        this.hover = id;
        this.paint(this.store.get());
      }
      const n = id ? this.model.node(id) : undefined;
      const b = id ? this.byId.get(id) : undefined;
      if (n && b) {
        const r = this.el.getBoundingClientRect();
        this.tip.hidden = false;
        this.tip.textContent = `${n.name} · ${this.model.archLabel(b.archetype)}${b.provider ? ` · on ${b.provider}` : ""}${b.runtime ? ` · ${b.runtime}` : ""}`;
        this.tip.style.transform = `translate(${e.clientX - r.left + 12}px, ${e.clientY - r.top + 12}px)`;
      } else this.tip.hidden = true;
    });
    canvas.addEventListener("pointerleave", () => {
      this.tip.hidden = true;
      this.hover = null;
      this.paint(this.store.get());
    });
    canvas.addEventListener("keydown", (ev) => {
      const st = this.store.get();
      const dirs: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
      const parts = this.model.grouped(st.proj).parts;
      if (ev.key in dirs) {
        const [dx, dy] = dirs[ev.key];
        const next = st.sel ? nearest(parts, st.sel, dx, dy) : [...parts].sort((a, b) => a.rect.y - b.rect.y || a.rect.x - b.rect.x)[0]?.id;
        if (next) this.store.set({ sel: next });
      } else if (ev.key === "f" || ev.key === "0") this.fit();
      else if (ev.key === "Escape") this.store.set({ sel: null });
      else if (ev.key === "Enter") document.getElementById("panel")?.focus();
      else if (ev.key === "+" || ev.key === "=") void this.controls.dolly(8, !reducedMotion());
      else if (ev.key === "-") void this.controls.dolly(-8, !reducedMotion());
      else return;
      ev.preventDefault();
    });
  }

  private fit(): void {
    const b = this.model.grouped(this.store.get().proj).bounds;
    void this.controls.fitToBox(new THREE.Box3(new THREE.Vector3(b.x, 0, b.y), new THREE.Vector3(b.x + b.w, 3, b.y + b.h)), !reducedMotion());
  }

  /** A live update: rebuild on the new model, buildings slide into place. */
  reload(model: Model, st: State): void {
    const from = new Map(this.byId);
    this.model = model;
    this.build(st);
    if (!reducedMotion()) this.morph = { from, to: this.byId, start: performance.now() };
  }

  /** Morph between projections: every building keeps its shape and moves. */
  private startMorph(prev: State, st: State): void {
    const from = new Map(boxes(this.model, this.model.grouped(prev.proj)).map((b) => [b.id, b]));
    this.build(st);
    if (reducedMotion()) return;
    this.morph = { from, to: this.byId, start: performance.now() };
  }

  private stepMorph(): void {
    const m = this.morph!;
    const t = Math.min(1, (performance.now() - m.start) / MORPH_MS);
    const e = t < 0.5 ? 2 * t * t : 1 - (-2 * t + 2) ** 2 / 2;
    const pos = new Map<string, Box>();
    for (const [id, b] of m.to) {
      const a = m.from.get(id) ?? b;
      pos.set(id, { ...b, x: a.x + (b.x - a.x) * e, z: a.z + (b.z - a.z) * e });
    }
    // Draw everything as plain buildings in motion, then settle.
    const all = new Map<string, Level>([...this.lod.keys()].map((k) => [k, 2]));
    this.city.setLevels(all, pos);
    this.dirty = true;
    if (t >= 1) {
      this.morph = null;
      this.lod = new Map();
      this.city.setLevels(new Map(), undefined);
      this.applyLod(true);
    }
  }

  update(st: State, prev: State | null): void {
    if (!prev) {
      if (st.sel) this.glide(st.sel);
      return;
    }
    if (prev.proj !== st.proj) {
      this.startMorph(prev, st);
      return;
    }
    if (prev.sel !== st.sel || prev.blast !== st.blast) {
      this.paint(st);
      if (st.sel && prev.sel !== st.sel) this.glide(st.sel);
    }
    if (prev.sel !== st.sel || prev.edges !== st.edges) this.edges(st);
    const layersChanged = JSON.stringify(prev.layers) !== JSON.stringify(st.layers);
    if (prev.theme !== st.theme || layersChanged) this.build(st);
    else if (prev.env !== st.env) this.paint(st);
  }

  destroy(): void {
    // Leave the Map looking where the World looked.
    const t = new THREE.Vector3();
    this.controls.getTarget(t);
    const dist = this.camera.position.distanceTo(t);
    const w = 2 * dist * Math.tan(THREE.MathUtils.degToRad(this.camera.fov / 2)) * this.camera.aspect;
    setViewport({ cx: t.x, cy: t.z, w, proj: this.store.get().proj });
    cancelAnimationFrame(this.raf);
    this.observer.disconnect();
    this.controls.dispose();
    this.city.dispose();
    this.renderer.dispose();
  }
}
