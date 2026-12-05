// The body as solids (E15.10): each part's shape, where the given layout
// puts it. Pure data, so it is tested without WebGL. Lengths are metres,
// in the source's own axes (z up).
import type { Model } from "../model";

export type Form = "box" | "cylinder" | "sphere" | "mark" | "bone";

export interface Solid {
  id: string;
  kind: string;
  archetype: string;
  form: Form;
  /** Full extent along the shape's own x, y and z. A cylinder runs along z. */
  size: [number, number, number];
  /** The part's frame: origin, and rotation as a quaternion `[w, x, y, z]`. */
  at: [number, number, number];
  rot: [number, number, number, number];
  /** The shape's centre and roll, pitch, yaw in that frame. */
  offset: [number, number, number];
  rpy: [number, number, number];
  /**
   * For a bone: the points it runs to from `at`, in the body's axes. A
   * bone is a bar between a part's joints, drawn where the source gives a
   * mesh or no shape: a schematic, not the part's outline.
   */
  to?: [number, number, number][];
}

/** The side of the mark drawn for a part with no shape, or a mesh. */
export const MARK = 0.04;

/** Every placed part of the body in a pose; empty when there is no body. */
export function solids(model: Model, pose: string | null = null): Solid[] {
  const layouts = model.bundle.layouts;
  const layout = (pose && layouts.poses?.[pose]) || layouts.body;
  if (!layout) return [];
  const perMetre = layout.unit === "mm" ? 1000 : 1;
  const out: Solid[] = [];
  for (const p of layout.parts) {
    // The root is the frame around its parts, not a solid.
    if (!p.pose || p.slot !== "inside") continue;
    const shape = model.node(p.id)?.shape;
    let form: Form = "mark";
    let size: [number, number, number] = [MARK, MARK, MARK];
    if (shape && "box" in shape) {
      form = "box";
      size = shape.box.size;
    } else if (shape && "cylinder" in shape) {
      form = "cylinder";
      size = [2 * shape.cylinder.r, 2 * shape.cylinder.r, shape.cylinder.l];
    } else if (shape && "sphere" in shape) {
      form = "sphere";
      size = [2 * shape.sphere.r, 2 * shape.sphere.r, 2 * shape.sphere.r];
    }
    const to = form === "mark" ? (p.bones ?? []).map(([x, y, z]) => [x / perMetre, y / perMetre, z / perMetre] as [number, number, number]) : [];
    if (to.length > 0) form = "bone";
    out.push({
      id: p.id,
      kind: p.kind,
      archetype: p.archetype,
      form,
      size,
      at: [p.pose.at[0] / perMetre, p.pose.at[1] / perMetre, p.pose.at[2] / perMetre],
      rot: p.pose.rot as [number, number, number, number],
      offset: shape?.xyz ?? [0, 0, 0],
      rpy: shape?.rpy ?? [0, 0, 0],
      ...(to.length > 0 ? { to } : {}),
    });
  }
  return out;
}
