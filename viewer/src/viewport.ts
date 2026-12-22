// Where the camera is looking, in lots, shared by the Map and the World so a
// switch between them keeps your place (E7.7): the World opens top-down over
// what the Map showed, then tilts; the Map opens over what the World looked at.
import type { Projection } from "./model";

export interface Viewport {
  /** Centre, in lots. */
  cx: number;
  cy: number;
  /** Width shown, in lots. */
  w: number;
  proj: Projection;
}

let current: Viewport | null = null;

export function getViewport(proj: Projection): Viewport | null {
  return current && current.proj === proj ? current : null;
}

export function setViewport(v: Viewport): void {
  current = v;
}
