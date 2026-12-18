/* Generated from schema/bundle.schema.json by scripts/gen-types.sh. Do not edit. */

/**
 * How two parts relate: a connection kind one of the product's profiles declares, such as `calls` or `reads` in the software profile.
 */
export type EdgeKind =
  | "calls"
  | "publishes"
  | "consumes"
  | "reads"
  | "writes"
  | "runs_on"
  | "ships_to"
  | "deploys_to"
  | "owned_by"
  | "carries"
  | "moves";
export type Severity = "error" | "warn" | "off";
/**
 * An attribute value: text, a number or true/false. Text such as `28 N·m` is read as a quantity.
 */
export type Value = string | number | boolean;
/**
 * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
 */
export type Id = string;
/**
 * Where a claim about a part or edge came from.
 */
export type Source = "declared" | "inferred" | "observed" | "curated" | "agent";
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
 * A part's real shape, in the unit its profile names (metres for a
 * robot), with where it sits in the part's own frame.
 */
export type Shape = {
  /**
   * Its rotation in that frame: roll, pitch and yaw, in radians.
   *
   * @minItems 3
   * @maxItems 3
   */
  rpy?: [number, number, number] | null;
  /**
   * Offset of the shape's centre from the part's frame.
   *
   * @minItems 3
   * @maxItems 3
   */
  xyz?: [number, number, number] | null;
} & Shape1;
export type Shape1 =
  | {
      box: {
        /**
         * @minItems 3
         * @maxItems 3
         */
        size: [number, number, number];
      };
    }
  | {
      cylinder: {
        l: number;
        r: number;
      };
    }
  | {
      sphere: {
        r: number;
      };
    }
  | {
      mesh: {
        file: string;
        /**
         * @minItems 3
         * @maxItems 3
         */
        scale?: [number, number, number] | null;
      };
    };
/**
 * A skin-neutral shape class. Skins decide how each one looks.
 */
export type Archetype =
  "interface" | "compute" | "function" | "stream" | "store" | "blob" | "library" | "external" | "gate";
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
 * Who wrote a piece of curated content.
 */
export type Author = "human" | "agent";
export type NoteKind = "why" | "decision" | "hosting";
export type DecisionState = "active" | "superseded";
/**
 * Review status of curated content (D7). Agents may only write `proposed`;
 * a human-approved PR makes it `accepted`.
 */
export type Status = "proposed" | "accepted";
export type Resolution = "located" | "moved" | "range_only" | "multiple" | "missing" | "stale" | "withheld";

export interface Bundle {
  /**
   * Connections that must not exist (`[[boundary]]` in atlas.toml).
   */
  boundaries?: BoundaryInfo[];
  /**
   * Sorted by ID.
   */
  domains: DomainInfo[];
  /**
   * What `rosetta check` finds right now, for the failing-checks layer.
   */
  findings?: FindingInfo[];
  graph: Graph;
  layouts: Layouts;
  /**
   * Whys, decisions and hosting reasons, in file order.
   */
  notes: Note[];
  product: ProductInfo;
  /**
   * The vocabulary of each profile the product selects: its kinds,
   * connection kinds and legend. The views draw from this.
   */
  profiles: Profile[];
  /**
   * True when an export deliberately omits evidence and deployment details.
   */
  redacted?: boolean;
  /**
   * Always 1.
   */
  schema: number;
  /**
   * Where the source lives, for open-in-editor links. Only a local
   * server sets it; exports never carry paths from the machine.
   */
  source?: SourceInfo | null;
  /**
   * Glossary terms, sorted.
   */
  terms: TermInfo[];
  tours: TourInfo[];
  view: ViewInfo;
}
export interface BoundaryInfo {
  except?: string[];
  /**
   * `*`, a domain id or a part ID.
   */
  from: string;
  id: string;
  /**
   * Edge kinds covered; empty means calls, publishes, consumes, reads, writes.
   */
  kinds?: EdgeKind[];
  text: string;
  /**
   * A domain id or a part ID.
   */
  to: string;
}
export interface DomainInfo {
  description?: string | null;
  id: string;
  name: string;
  /**
   * Code owners of the domain's file.
   */
  owners?: string[];
}
export interface FindingInfo {
  file: string;
  line: number;
  message: string;
  /**
   * Part IDs the finding names.
   */
  parts?: string[];
  rule: string;
  severity: Severity;
}
/**
 * The whole product graph.
 */
export interface Graph {
  edges: Edge[];
  nodes: Node[];
  /**
   * IR version; always 3 for this crate.
   */
  schema: number;
  variants?: Variant[];
}
/**
 * A typed connection between two parts, or from a part to an environment.
 */
export interface Edge {
  attrs?: Attrs;
  from: Id;
  kind: EdgeKind;
  label?: string | null;
  layer?: string | null;
  provenance?: Provenance[];
  to: Id;
}
/**
 * Named facts about the connection, such as a protocol, a port or a
 * joint's limits. They never make a second connection: a connection
 * is still identified by `(from, kind, to)`.
 */
export interface Attrs {
  [k: string]: Value;
}
/**
 * One source's claim, with its evidence.
 */
export interface Provenance {
  /**
   * The extractor, curator or agent that made the claim, such as `npm` or `terraform`.
   */
  by?: string | null;
  /**
   * How sure the claim is, as a percentage. Absent means stated outright;
   * the linker sets it on every identity join and inferred edge.
   */
  confidence?: number | null;
  evidence?: Evidence[];
  source: Source;
}
/**
 * A pointer to the evidence for a claim.
 */
export interface Evidence {
  /**
   * Where in the source, in the source's own terms. A text file's
   * evidence still gives a line; the anchor is what survives an edit
   * that shifts lines.
   */
  anchor?: Anchor | null;
  /**
   * Last line, 1-based, inclusive.
   */
  end_line?: number | null;
  /**
   * A short excerpt. Never a secret value.
   */
  excerpt?: string | null;
  /**
   * Path relative to the repo root, `/`-separated.
   */
  file: string;
  /**
   * First line, 1-based.
   */
  line?: number | null;
  /**
   * Repo name, when the graph spans several repos.
   */
  repo?: string | null;
}
/**
 * A position that means something in the source's own terms.
 */
export interface Anchor {
  /**
   * A section of a document, by its heading.
   */
  heading?: string | null;
  /**
   * An element with an ID of its own.
   */
  id?: string | null;
  /**
   * A page of a paged file, from 1.
   */
  page?: number | null;
  /**
   * An element in a structured file (XML, JSON, YAML), as a path such
   * as `robot/joint[@name='elbow_joint']/limit`.
   */
  path?: string | null;
}
/**
 * A system-level part of the product.
 */
export interface Node {
  /**
   * Other IDs sources gave this part, joined into it by the linker. The
   * overlay may name a part by any of them.
   */
  aliases?: Id[];
  attrs?: Attrs1;
  description?: string | null;
  /**
   * The domain (a slug) the part is grouped under in the logical view.
   * The overlay decides when it names the part; otherwise the linker
   * assigns one (see `rosetta_link::domains`).
   */
  domain?: string | null;
  fingerprint?: Fingerprint | null;
  id: Id;
  kind: Kind;
  /**
   * Layer this part belongs to; absent means the default layer.
   */
  layer?: string | null;
  /**
   * Grouped resources folded into this part.
   */
  members?: string[];
  /**
   * Display name.
   */
  name: string;
  /**
   * The part this one is inside, when it is nested. The ID does not
   * encode the parent, so moving a part keeps its ID. A nested part
   * belongs to its root's domain.
   */
  parent?: Id | null;
  /**
   * Main source directory, relative to the repo root.
   */
  path?: string | null;
  provenance?: Provenance[];
  /**
   * Repo that defines the part, in a multi-repo product.
   */
  repo?: string | null;
  /**
   * The part's real shape, when its source gives one. Extractors set
   * it; nobody writes it by hand.
   */
  shape?: Shape | null;
  /**
   * True when this repo only references the part; another repo defines it.
   */
  stub?: boolean;
}
/**
 * Named facts about the part, such as a runtime, an image name or a
 * mass. Values are typed; see [`crate::Value`].
 */
export interface Attrs1 {
  [k: string]: Value;
}
/**
 * A path-independent summary of a part's defining content.
 *
 * `digest` identifies identical content; `simhash` lets [`reconcile`] pair
 * parts whose content changed a little between runs.
 */
export interface Fingerprint {
  /**
   * SHA-256 of the normalised content, hex.
   */
  digest: string;
  /**
   * 64-bit SimHash of the normalised content's tokens, hex.
   */
  simhash: string;
}
/**
 * An alternative state of the same product, on one axis: a hosting stage
 * (`env:gcp-prod`), a release channel (`channel:npm`), a pose.
 *
 * Variants differ in two ways. **Membership**: a part points at a variant
 * with a connection whose kind names the axis (`runs_on`, `ships_to`).
 * **Overrides**: a variant gives parts new attribute values (`set`).
 */
export interface Variant {
  /**
   * Facts about the variant. A hosting stage has `provider`, `account`,
   * `region` and `stage`; a release channel has `provider`.
   */
  attrs?: {
    [k: string]: string;
  };
  /**
   * The axis this variant is on, as a profile declares it.
   */
  axis: string;
  /**
   * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
   */
  id: string;
  name: string;
  provenance?: Provenance[];
  /**
   * Attribute values parts take in this variant, by part ID.
   */
  set?: {
    /**
     * This interface was referenced by `undefined`'s JSON-Schema definition
     * via the `patternProperty` "^(actor|svc|store|ext|env):[a-z0-9][a-z0-9._-]*$|^(pkg|mod):[a-z0-9][a-z0-9._-]*(/[a-z0-9][a-z0-9._-]*)*$".
     */
    [k: string]: {
      [k: string]: string;
    };
  };
}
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
/**
 * A reason a person (or an agent) gave about parts.
 */
export interface Note {
  approved_by?: string | null;
  author: Author;
  by: string;
  date: string;
  domain: string;
  /**
   * The overlay file, relative to the repo root.
   */
  file: string;
  /**
   * Where it runs, for a hosting reason.
   */
  host?: string | null;
  kind: NoteKind;
  line: number;
  reviewed?: string | null;
  /**
   * Why it may no longer hold; empty when it is fresh.
   */
  stale?: string[];
  /**
   * A decision's state.
   */
  state?: DecisionState | null;
  status: Status;
  /**
   * Part IDs it is about.
   */
  targets: string[];
  text: string;
  /**
   * A decision's title.
   */
  title?: string | null;
}
export interface ProductInfo {
  description?: string | null;
  name: string;
}
/**
 * One subject's vocabulary.
 */
export interface Profile {
  axis?: AxisDef[];
  connection: ConnectionDef[];
  family: FamilyDef[];
  id: string;
  kind: KindDef[];
  legend?: {
    [k: string]: string;
  };
  name: string;
}
/**
 * An axis along which a product has variants: alternative states of the
 * same thing, such as hosting stages, release channels or poses.
 */
export interface AxisDef {
  /**
   * The names of the variant a reader starts on (for stages: `prod`,
   * `production`, `live`).
   */
  default?: string[];
  /**
   * The ID family this axis's variants use.
   */
  family: string;
  id: string;
  /**
   * What one variant is called, such as "Environment".
   */
  label: string;
}
/**
 * A kind of connection.
 */
export interface ConnectionDef {
  /**
   * Carries requests or data: counts for reach, data flow and boundaries.
   */
  flow?: boolean;
  id: string;
  /**
   * Points at a variant on this axis: the part is a member of that
   * variant. Only such a kind may point at a variant.
   */
  to_axis?: string | null;
}
/**
 * An ID family: the prefix of a global ID.
 */
export interface FamilyDef {
  id: string;
  /**
   * Whether the slug may contain `/`-separated segments.
   */
  segments?: boolean;
}
/**
 * A kind of part.
 */
export interface KindDef {
  /**
   * Other spellings accepted when reading.
   */
  aliases?: string[];
  /**
   * A skin-neutral shape class. Skins decide how each one looks.
   */
  archetype: "interface" | "compute" | "function" | "stream" | "store" | "blob" | "library" | "external" | "gate";
  /**
   * The ID family parts of this kind belong to.
   */
  family: string;
  /**
   * Building height in the 3D view, in storeys.
   */
  height: number;
  id: string;
  /**
   * What a reader calls it.
   */
  label: string;
}
export interface SourceInfo {
  /**
   * Link template with `{path}` (absolute) and `{line}`, such as
   * `vscode://file/{path}:{line}`.
   */
  editor: string;
  /**
   * Local evidence resolved in this snapshot. Never embedded in exports.
   */
  locations?: Location[];
  /**
   * Absolute path of the repo root.
   */
  root: string;
}
export interface Location {
  actual?: number | null;
  declaration?: string | null;
  end_line?: number | null;
  /**
   * The original reference. Different claims can share a location.
   */
  file: string;
  line?: number | null;
  /**
   * Short SHA-256 of this file, including whitespace.
   */
  revision?: string | null;
  status: Resolution;
  symbol?: string | null;
}
export interface TermInfo {
  aliases?: string[];
  avoid?: string[];
  definition: string;
  refs?: string[];
  status: Status;
  term: string;
}
export interface TourInfo {
  description?: string | null;
  id: string;
  steps: StepInfo[];
  /**
   * Suggested from static source landmarks. Authored tours omit this flag.
   */
  suggested?: boolean;
  title: string;
}
export interface StepInfo {
  condition?: string | null;
  /**
   * Local source landmark on the target. Does not imply a transition.
   */
  evidence?: Evidence | null;
  gap?: string | null;
  outcome?: string | null;
  target: string;
  text: string;
  title?: string | null;
  via?: Via | null;
}
/**
 * The target of the step supplies the third part of the IR edge key.
 */
export interface Via {
  from: string;
  kind: EdgeKind;
}
export interface ViewInfo {
  /**
   * The view new readers open on.
   */
  default: "map" | "world" | "outline";
  /**
   * Parts hidden from every view.
   */
  hidden: string[];
  /**
   * Layers shown by default, by name.
   */
  layers: {
    [k: string]: boolean;
  };
  /**
   * Which grouping the layout shows.
   */
  projection: "logical" | "deployment" | "body";
}
