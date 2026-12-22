// Skins (E7.1): a skin turns layout boxes into instanced geometry, and
// nothing else. Every geometry fills the unit box (x and z in -0.5..0.5,
// y in 0..1); the scene scales it to each part's box. Picking, LOD and
// edges never look at a skin, so skins swap freely.
import * as THREE from "three";
import { mergeGeometries } from "three/examples/jsm/utils/BufferGeometryUtils.js";
import type { Archetype, Kind } from "../generated/bundle";

export interface Skin {
  name: string;
  /**
   * Geometry for a kind, in the unit box. Called once per kind. A kind
   * the skin does not know is drawn as its archetype.
   */
  geometry(kind: Kind, archetype: Archetype): THREE.BufferGeometry;
}

/** The software kind that stands for each archetype in the city skin. */
export const ARCH_KIND: Record<Archetype, Kind> = {
  interface: "frontend",
  compute: "service",
  function: "function",
  stream: "queue",
  store: "datastore",
  blob: "object_storage",
  library: "package",
  external: "external",
  gate: "entry",
};

/** The software profile's kinds: the ones the city skin has a building for. */
export const KINDS: readonly Kind[] = [
  "actor",
  "entry",
  "frontend",
  "service",
  "worker",
  "function",
  "datastore",
  "cache",
  "queue",
  "object_storage",
  "external",
  "package",
];

/** A box spanning [x0,x1]×[y0,y1]×[z0,z1] of the unit box. */
function box(x0: number, x1: number, y0: number, y1: number, z0 = -0.5, z1 = 0.5): THREE.BufferGeometry {
  const g = new THREE.BoxGeometry(x1 - x0, y1 - y0, z1 - z0);
  g.translate((x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2);
  return g;
}

function cylinder(r: number, y0: number, y1: number, x = 0, z = 0, segments = 16): THREE.BufferGeometry {
  const g = new THREE.CylinderGeometry(r, r, y1 - y0, segments);
  g.translate(x, (y0 + y1) / 2, z);
  return g;
}

function merge(parts: THREE.BufferGeometry[]): THREE.BufferGeometry {
  // Same attributes everywhere (position, normal, uv), non-indexed.
  const flat = parts.map((p) => (p.index ? p.toNonIndexed() : p));
  const g = mergeGeometries(flat, false);
  if (!g) throw new Error("skin geometries could not be merged");
  return g;
}

/** The city archetype skin: a distinct building for each of the twelve kinds. */
export const citySkin: Skin = {
  name: "city",
  geometry(kind, archetype): THREE.BufferGeometry {
    switch (kind) {
      default: // another profile's kind: the building of its archetype
        return citySkin.geometry(ARCH_KIND[archetype], archetype);
      case "service": // a tower with a setback crown
        return merge([box(-0.5, 0.5, 0, 0.82), box(-0.32, 0.32, 0.82, 1, -0.32, 0.32)]);
      case "worker": // a works hall with a chimney
        return merge([box(-0.5, 0.5, 0, 0.62), cylinder(0.12, 0.62, 1, 0.26, 0.22)]);
      case "frontend": // a shopfront under a wide awning
        return merge([box(-0.45, 0.45, 0, 0.9, -0.45, 0.45), box(-0.5, 0.5, 0.9, 1)]);
      case "function": { // a kiosk with a pyramid roof
        const roof = new THREE.ConeGeometry(0.62, 0.45, 4);
        roof.rotateY(Math.PI / 4);
        roof.translate(0, 0.775, 0);
        return merge([box(-0.4, 0.4, 0, 0.55, -0.4, 0.4), roof]);
      }
      case "entry": // a gateway arch
        return merge([box(-0.5, -0.28, 0, 0.8), box(0.28, 0.5, 0, 0.8), box(-0.5, 0.5, 0.8, 1)]);
      case "actor": { // a standing figure
        const head = new THREE.SphereGeometry(0.2, 12, 8);
        head.translate(0, 0.8, 0);
        return merge([cylinder(0.24, 0, 0.6), head]);
      }
      case "datastore": { // a tank with a domed top
        const dome = new THREE.SphereGeometry(0.5, 16, 8, 0, Math.PI * 2, 0, Math.PI / 2);
        dome.scale(1, 0.4, 1);
        dome.translate(0, 0.8, 0);
        return merge([cylinder(0.5, 0, 0.8), dome]);
      }
      case "cache": // a squat drum
        return merge([cylinder(0.5, 0, 0.7), cylinder(0.36, 0.7, 1)]);
      case "queue": // a conveyor with ridges
        return merge([box(-0.5, 0.5, 0, 0.55), box(-0.4, -0.3, 0.55, 1), box(-0.05, 0.05, 0.55, 1), box(0.3, 0.4, 0.55, 1)]);
      case "object_storage": { // a warehouse with a barrel roof
        const roof = new THREE.CylinderGeometry(0.5, 0.5, 1, 16, 1, false, 0, Math.PI);
        roof.rotateZ(Math.PI / 2);
        roof.rotateY(Math.PI / 2);
        roof.scale(1, 0.8, 1);
        roof.translate(0, 0.6, 0);
        return merge([box(-0.5, 0.5, 0, 0.6), roof]);
      }
      case "external": // a dock with a crane
        return merge([box(-0.5, 0.5, 0, 0.3), box(0.2, 0.32, 0.3, 1, -0.06, 0.06), box(-0.4, 0.32, 0.88, 1, -0.06, 0.06)]);
      case "package": // a crate with a lid
        return merge([box(-0.42, 0.42, 0, 0.82, -0.42, 0.42), box(-0.5, 0.5, 0.82, 1)]);
    }
  },
};

/** Plain blocks for every kind: the simplest skin, and the one tests swap in. */
export const blocksSkin: Skin = {
  name: "blocks",
  geometry() {
    return box(-0.5, 0.5, 0, 1);
  },
};

export const SKINS = new Map<string, Skin>([
  [citySkin.name, citySkin],
  [blocksSkin.name, blocksSkin],
]);

/** Add a skin; the World picks it up by name (`#skin=<name>`). */
export function registerSkin(s: Skin): void {
  SKINS.set(s.name, s);
}
