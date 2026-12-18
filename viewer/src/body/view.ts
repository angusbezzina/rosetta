// The 3D Model view (E15.10): a body's parts drawn as their real shapes,
// where the source puts them. It draws; it does not simulate. Loaded with
// the World, so nothing here is in the Map's bundle.
import CameraControls from "camera-controls";
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import type { ViewHandle } from "../app";
import { h } from "../dom";
import type { Model } from "../model";
import type { State, Store } from "../state";
import { type Solid, solids } from "./solids";

CameraControls.install({ THREE });

function cssVar(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim() || "#888888";
}

const reducedMotion = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

function geometry(s: Solid): THREE.BufferGeometry {
  if (s.form === "cylinder") {
    // three's cylinder runs along y; the source's along z.
    return new THREE.CylinderGeometry(s.size[0] / 2, s.size[0] / 2, s.size[2], 32).rotateX(Math.PI / 2);
  }
  if (s.form === "sphere") return new THREE.SphereGeometry(s.size[0] / 2, 32, 16);
  if (s.form === "mark" && s.kind === "joint") return new THREE.SphereGeometry(s.size[0] / 2, 16, 8);
  return new THREE.BoxGeometry(...s.size);
}

/** A bone's bars, in the body's own axes: one from the part's origin to each point. */
function bars(s: Solid): THREE.BufferGeometry {
  const r = s.size[0] / 2;
  const from = new THREE.Vector3(...s.at);
  const up = new THREE.Vector3(0, 1, 0);
  const parts: THREE.BufferGeometry[] = [new THREE.SphereGeometry(r, 16, 8).translate(from.x, from.y, from.z)];
  for (const p of s.to ?? []) {
    const to = new THREE.Vector3(...p);
    const along = to.clone().sub(from);
    const len = along.length();
    const bar = new THREE.CylinderGeometry(r, r, len, 16);
    bar.applyQuaternion(new THREE.Quaternion().setFromUnitVectors(up, along.normalize()));
    const mid = from.clone().add(to).multiplyScalar(0.5);
    parts.push(bar.translate(mid.x, mid.y, mid.z), new THREE.SphereGeometry(r, 16, 8).translate(to.x, to.y, to.z));
  }
  const merged = mergeGeometries(parts);
  for (const g of parts) g.dispose();
  return merged;
}

export class BodyView implements ViewHandle {
  readonly el: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly renderer: THREE.WebGLRenderer;
  private readonly camera = new THREE.PerspectiveCamera(40, 1, 0.005, 500);
  private readonly controls: CameraControls;
  private readonly scene = new THREE.Scene();
  /** The source's axes (z up) inside three's (y up). */
  private readonly world = new THREE.Group();
  private readonly meshes = new Map<string, THREE.Mesh>();
  private readonly tip: HTMLElement;
  private readonly clock = new THREE.Clock();
  private readonly observer: ResizeObserver;
  private readonly ray = new THREE.Raycaster();
  private floor: THREE.Object3D | null = null;
  private hover: string | null = null;
  private raf = 0;
  private dirty = true;

  constructor(model: Model, store: Store) {
    this.model = model;
    this.store = store;
    const canvas = h("canvas", {
      class: "world-canvas",
      tabindex: 0,
      role: "application",
      "aria-roledescription": "3D model",
      "aria-label": `3D model of ${model.bundle.product.name}. Drag to orbit, scroll to zoom, click a part for details, F fits.`,
    });
    this.tip = h("div", { class: "world-tip", role: "tooltip", hidden: true });
    this.el = h("div", { class: "world body3d" }, canvas, this.tip);
    this.renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
    this.renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    this.controls = new CameraControls(this.camera, canvas);
    this.controls.smoothTime = 0.22;
    this.controls.dollyToCursor = true;
    this.controls.addEventListener("control", () => (this.dirty = true));
    this.world.rotation.x = -Math.PI / 2;
    this.scene.add(this.world, new THREE.HemisphereLight(0xffffff, 0x556677, 1.7));
    const sun = new THREE.DirectionalLight(0xffffff, 1.5);
    sun.position.set(-2, 4, 3);
    this.scene.add(sun);

    this.build(store.get());
    this.fit(false);
    canvas.addEventListener("pointermove", (ev) => this.point(ev));
    canvas.addEventListener("pointerleave", () => this.point(null));
    let down: [number, number] | null = null;
    canvas.addEventListener("pointerdown", (ev) => (down = [ev.clientX, ev.clientY]));
    canvas.addEventListener("pointerup", (ev) => {
      // A drag orbits; only a click selects.
      if (!down || Math.hypot(ev.clientX - down[0], ev.clientY - down[1]) > 4) return;
      this.store.set({ sel: this.pick(ev) });
    });
    canvas.addEventListener("keydown", (ev) => {
      if (ev.key === "f" || ev.key === "0") this.fit(!reducedMotion());
      else if (ev.key === "Escape") this.store.set({ sel: null });
    });
    this.observer = new ResizeObserver(() => this.resize());
    this.observer.observe(this.el);
    const loop = () => {
      this.raf = requestAnimationFrame(loop);
      const moved = this.controls.update(this.clock.getDelta());
      if (!moved && !this.dirty) return;
      this.dirty = false;
      this.renderer.render(this.scene, this.camera);
    };
    this.raf = requestAnimationFrame(loop);
  }

  /** Rebuild every solid: the model, the pose or the theme changed. */
  private build(st: State): void {
    for (const m of this.meshes.values()) {
      m.geometry.dispose();
      (m.material as THREE.Material).dispose();
    }
    this.meshes.clear();
    this.world.clear();
    this.scene.background = new THREE.Color(cssVar("--bg"));
    const surface = new THREE.Color(cssVar("--surface"));
    let low = 0;
    for (const s of solids(this.model, st.pose)) {
      const arch = new THREE.Color(cssVar(`--arch-${s.archetype}`));
      // Links are the body; joints and sensors are marks in their colour.
      const color = s.form === "mark" ? arch : surface.clone().lerp(arch, 0.35);
      if (s.form === "bone") {
        // A schematic, so it is see-through; it is already in the body's axes.
        const bone = new THREE.Mesh(bars(s), new THREE.MeshStandardMaterial({ color: surface.clone().lerp(arch, 0.35), roughness: 0.7, transparent: true, opacity: 0.55 }));
        bone.userData.id = s.id;
        this.world.add(bone);
        this.meshes.set(s.id, bone);
        low = Math.min(low, s.at[2] - s.size[0] / 2, ...(s.to ?? []).map((p) => p[2] - s.size[0] / 2));
        continue;
      }
      const mesh = new THREE.Mesh(geometry(s), new THREE.MeshStandardMaterial({ color, roughness: 0.7, metalness: 0.05 }));
      mesh.position.set(...s.offset);
      mesh.rotation.set(s.rpy[0], s.rpy[1], s.rpy[2], "ZYX");
      mesh.userData.id = s.id;
      const frame = new THREE.Group();
      frame.position.set(...s.at);
      frame.quaternion.set(s.rot[1], s.rot[2], s.rot[3], s.rot[0]);
      frame.add(mesh);
      this.world.add(frame);
      this.meshes.set(s.id, mesh);
      low = Math.min(low, s.at[2] - Math.max(...s.size) / 2);
    }
    if (this.floor) this.scene.remove(this.floor);
    const span = this.span();
    const size = Math.max(1, Math.ceil(span.length() * 2));
    const grid = new THREE.GridHelper(size, size * 10, cssVar("--region-stroke"), cssVar("--region"));
    grid.position.y = low;
    this.floor = grid;
    this.scene.add(grid);
    this.paint(st);
    this.dirty = true;
  }

  private box(): THREE.Box3 {
    this.world.updateMatrixWorld(true);
    const box = new THREE.Box3();
    for (const m of this.meshes.values()) box.expandByObject(m);
    if (box.isEmpty()) box.set(new THREE.Vector3(-0.5, 0, -0.5), new THREE.Vector3(0.5, 1, 0.5));
    return box;
  }

  private span(): THREE.Vector3 {
    return this.box().getSize(new THREE.Vector3());
  }

  private fit(animate: boolean): void {
    const box = this.box();
    const c = box.getCenter(new THREE.Vector3());
    const r = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 0.05);
    const d = (r / Math.sin(THREE.MathUtils.degToRad(this.camera.fov / 2))) * 1.15;
    // From the front and a little above and to one side.
    void this.controls.setLookAt(c.x + d * 0.45, c.y + d * 0.35, c.z + d * 0.82, c.x, c.y, c.z, animate);
    this.dirty = true;
  }

  private pick(ev: PointerEvent): string | null {
    const r = this.renderer.domElement.getBoundingClientRect();
    const at = new THREE.Vector2(((ev.clientX - r.left) / r.width) * 2 - 1, -((ev.clientY - r.top) / r.height) * 2 + 1);
    this.ray.setFromCamera(at, this.camera);
    const hit = this.ray.intersectObjects([...this.meshes.values()], false)[0];
    return (hit?.object.userData.id as string | undefined) ?? null;
  }

  private point(ev: PointerEvent | null): void {
    const id = ev ? this.pick(ev) : null;
    if (id !== this.hover) {
      this.hover = id;
      this.paint(this.store.get());
    }
    const n = id ? this.model.node(id) : undefined;
    this.tip.hidden = !n || !ev;
    if (n && ev) {
      const r = this.el.getBoundingClientRect();
      this.tip.textContent = n.name;
      this.tip.style.transform = `translate(${ev.clientX - r.left + 12}px, ${ev.clientY - r.top + 12}px)`;
    }
    this.renderer.domElement.style.cursor = id ? "pointer" : "";
  }

  /** Show the selection and the part under the pointer. */
  private paint(st: State): void {
    const sel = st.sel ? (this.model.resolve(st.sel) ?? st.sel) : null;
    const accent = new THREE.Color(cssVar("--accent"));
    for (const [id, m] of this.meshes) {
      const mat = m.material as THREE.MeshStandardMaterial;
      mat.emissive.copy(id === sel ? accent : new THREE.Color(0));
      mat.emissiveIntensity = id === sel ? 0.55 : 0;
      if (id === this.hover && id !== sel) {
        mat.emissive.copy(accent);
        mat.emissiveIntensity = 0.2;
      }
    }
    this.dirty = true;
  }

  private resize(): void {
    const w = this.el.clientWidth || 1;
    const hgt = this.el.clientHeight || 1;
    this.renderer.setSize(w, hgt, false);
    this.camera.aspect = w / hgt;
    this.camera.updateProjectionMatrix();
    this.dirty = true;
  }

  update(st: State, prev: State | null): void {
    if (!prev) {
      this.resize();
      this.paint(st);
    } else if (prev.pose !== st.pose || prev.theme !== st.theme) this.build(st);
    else if (prev.sel !== st.sel) this.paint(st);
  }

  reload(model: Model, st: State): void {
    this.model = model;
    this.build(st);
  }

  destroy(): void {
    cancelAnimationFrame(this.raf);
    this.observer.disconnect();
    this.controls.dispose();
    for (const m of this.meshes.values()) {
      m.geometry.dispose();
      (m.material as THREE.Material).dispose();
    }
    this.renderer.dispose();
  }
}
