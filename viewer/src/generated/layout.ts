/* Generated from schema/layout.schema.json by scripts/gen-types.sh. Do not edit. */

/**
 * A skin-neutral shape class. Skins decide how each one looks.
 */
export type Archetype =
  "interface" | "compute" | "function" | "stream" | "store" | "blob" | "library" | "external" | "gate";
/**
 * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
 */
export type Id = string;
/**
 * What a part is: a kind one of the product's profiles declares, such as `service` or `datastore` in the software profile.
 */
export type Kind =
  | "actor"
  | "entry"
  | "frontend"
  | "service"
  | "worker"
  | "function"
  | "datastore"
  | "cache"
  | "queue"
  | "object_storage"
  | "external"
  | "package"
  | "robot"
  | "link"
  | "joint"
  | "sensor";
/**
 * Where a part sits.
 */
export type Slot = "lot" | "dock" | "gate" | "inside";
/**
 * Which grouping the layout shows.
 */
export type Projection = "logical" | "deployment" | "body";
/**
 * What a region is.
 */
export type RegionKind = "district" | "docks" | "gates" | "provider" | "account" | "region";

/**
 * Both projections, as the viewer loads them.
 */
export interface Layouts {
  /**
   * The product in its real shape, when a profile gives positions.
   */
  body?: Layout | null;
  deployment: Layout;
  logical: Layout;
  /**
   * The body in each named pose, by the pose's variant ID.
   */
  poses?: {
    [k: string]: Layout;
  };
}
/**
 * One projection of the map: the document the viewer draws.
 */
export interface Layout {
  bounds: Rect;
  /**
   * Sorted by ID.
   */
  parts: Placed[];
  projection: Projection;
  /**
   * Sorted by ID.
   */
  regions: Region[];
  /**
   * Layout document version; always 1.
   */
  schema: number;
  /**
   * Present in a given layout: the real unit its coordinates are whole
   * numbers of (`mm`). Absent when coordinates are lots.
   */
  unit?: string | null;
  /**
   * Pins that could not be honoured, and similar notes.
   */
  warnings?: string[];
  /**
   * Width of the plane that holds districts or deployment regions; docks
   * sit east of it, gates west of it.
   */
  width: number;
}
/**
 * Everything drawn, in lots.
 */
export interface Rect {
  h: number;
  w: number;
  x: number;
  y: number;
}
/**
 * A part's place on the map.
 */
export interface Placed {
  archetype: Archetype;
  /**
   * In a given layout, for a part whose source gives no shape Rosetta
   * can draw (none, or a mesh): the points its bone runs to from
   * `pose.at`, in the layout's unit. A bone is a bar between the part's
   * joints: a schematic of where it reaches, not its outline.
   */
  bones?: [number, number, number][];
  id: Id;
  kind: Kind;
  /**
   * In a given layout: the part's outline in the plane the Map draws,
   * as a convex polygon. `rect` is its bounding rectangle.
   */
  outline?: [number, number][];
  /**
   * Placed where the overlay pins it.
   */
  pinned?: boolean;
  /**
   * In a given layout: where the part is in three dimensions.
   */
  pose?: Pose | null;
  rect: Rect1;
  /**
   * The region it sits in.
   */
  region: string;
  slot: Slot;
}
/**
 * A position and a rotation in a given layout.
 */
export interface Pose {
  /**
   * The part's origin, in whole units of the layout's `unit`.
   *
   * @minItems 3
   * @maxItems 3
   */
  at: [number, number, number];
  /**
   * Its rotation, a unit quaternion `[w, x, y, z]`.
   *
   * @minItems 4
   * @maxItems 4
   */
  rot: [number, number, number, number];
}
/**
 * An axis-aligned rectangle on the lot grid. `y` grows southwards.
 */
export interface Rect1 {
  h: number;
  w: number;
  x: number;
  y: number;
}
/**
 * A labelled area of the map.
 */
export interface Region {
  /**
   * `domain:<slug>`, `docks:<category>`, `gates:<actor|entry>`,
   * `provider:<p>`, `account:<p>/<a>` or `region:<p>/<a>/<r>`.
   */
  id: string;
  kind: RegionKind;
  label: string;
  /**
   * The enclosing region, in the deployment projection.
   */
  parent?: string | null;
  rect: Rect1;
  /**
   * Lots covered by parts.
   */
  used: number;
}
