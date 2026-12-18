// Semantic zoom (E7.3): each district is drawn at one of three levels,
// chosen by its size on screen, with hysteresis so it does not flicker at
// a threshold.
//
//   0 context     the district as one block
//   1 containers  its parts as plain boxes
//   2 components  its parts in the skin, with labels
import * as THREE from "three";

export type Level = 0 | 1 | 2;

/** On-screen size (px) at which a district enters each level... */
export const ENTER: readonly [number, number, number] = [0, 60, 200];
/** ...and below which it leaves it again. */
export const EXIT: readonly [number, number, number] = [0, 45, 150];

export function level(px: number, prev: Level): Level {
  let l = prev;
  while (l < 2 && px >= ENTER[l + 1]) l = (l + 1) as Level;
  while (l > 0 && px < EXIT[l]) l = (l - 1) as Level;
  return l;
}

export interface DistrictSize {
  id: string;
  /** Never drawn as one block (docks and gates: each one matters). */
  keep?: boolean;
  /** Screen size in px, or -1 when off screen. */
  px: number;
  parts: number;
}

/**
 * Levels for every district, and how many instances that draws. Off-screen
 * districts drop to context, so the instance count tracks what is seen.
 */
export function levels(sizes: DistrictSize[], prev: ReadonlyMap<string, Level>): { levels: Map<string, Level>; instances: number } {
  const out = new Map<string, Level>();
  let instances = 0;
  for (const s of sizes) {
    let l = s.px < 0 ? 0 : level(s.px, prev.get(s.id) ?? 0);
    if (s.keep) l = 2;
    out.set(s.id, l);
    instances += l === 0 ? 1 : s.parts;
  }
  return { levels: out, instances };
}

export interface DistrictBox {
  id: string;
  x: number;
  z: number;
  w: number;
  d: number;
  parts: number;
}

/** Each district's size on screen (its larger side, px), or -1 off screen. */
export function screenSizes(districts: DistrictBox[], camera: THREE.Camera, width: number, height: number): DistrictSize[] {
  const v = new THREE.Vector3();
  return districts.map((d) => {
    let x0 = Infinity;
    let y0 = Infinity;
    let x1 = -Infinity;
    let y1 = -Infinity;
    let front = false;
    for (const [x, z] of [
      [d.x, d.z],
      [d.x + d.w, d.z],
      [d.x, d.z + d.d],
      [d.x + d.w, d.z + d.d],
    ]) {
      v.set(x, 0, z).project(camera);
      if (v.z < 1) front = true;
      const sx = ((v.x + 1) / 2) * width;
      const sy = ((1 - v.y) / 2) * height;
      x0 = Math.min(x0, sx);
      x1 = Math.max(x1, sx);
      y0 = Math.min(y0, sy);
      y1 = Math.max(y1, sy);
    }
    const off = !front || x1 < 0 || y1 < 0 || x0 > width || y0 > height;
    return { id: d.id, px: off ? -1 : Math.max(x1 - x0, y1 - y0), parts: d.parts, keep: d.id.startsWith("docks:") || d.id.startsWith("gates:") };
  });
}
