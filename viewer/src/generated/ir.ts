/* Generated from schema/ir.schema.json by scripts/gen-types.sh. Do not edit. */

/**
 * An attribute value: text, a number or true/false. Text such as `28 N·m` is read as a quantity.
 */
export type Value = string | number | boolean;
/**
 * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
 */
export type Id = string;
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
 * The whole product graph.
 */
export interface Graph {
  edges: Edge[];
  nodes: Node[];
  /**
   * IR version; always 2 for this crate.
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
