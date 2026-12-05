/* Generated from schema/ir.schema.json by scripts/gen-types.sh. Do not edit. */

/**
 * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
 */
export type Id = string;
/**
 * How two parts relate: a connection kind one of the product's profiles declares, such as `calls` or `reads` in the software profile.
 */
export type EdgeKind = "calls" | "publishes" | "consumes" | "reads" | "writes" | "runs_on" | "deploys_to" | "owned_by";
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
  | "package";

/**
 * The whole product graph.
 */
export interface Graph {
  edges: Edge[];
  environments?: Environment[];
  nodes: Node[];
  /**
   * IR version; always 2 for this crate.
   */
  schema: number;
}
/**
 * A typed connection between two parts, or from a part to an environment.
 */
export interface Edge {
  from: Id;
  kind: EdgeKind;
  label?: string | null;
  layer?: string | null;
  provenance?: Provenance[];
  to: Id;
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
 * Where parts run or are released: a provider, account or region, and
 * stage; or a release channel.
 */
export interface Environment {
  /**
   * Account, project or subscription within the provider.
   */
  account?: string | null;
  /**
   * What kind of destination this is. Absent means a place parts run
   * (a hosting stage); `channel` means a place they are released to: a
   * package registry, a releases page, an app store.
   */
  axis?: string | null;
  /**
   * Global ID `<family>:<slug>`. Families: actor, svc, store, ext, env, pkg, mod.
   */
  id: string;
  name: string;
  provenance?: Provenance[];
  /**
   * Provider, such as `gcp`, `aws`, `cloudflare`, `vercel`, `device`.
   */
  provider?: string | null;
  region?: string | null;
  /**
   * Stage, such as `staging` or `prod`.
   */
  stage?: string | null;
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
  /**
   * Extractor-specific extras, such as a runtime or an image name.
   */
  attrs?: {
    [k: string]: string;
  };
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
   * Main source directory, relative to the repo root.
   */
  path?: string | null;
  provenance?: Provenance[];
  /**
   * Repo that defines the part, in a multi-repo product.
   */
  repo?: string | null;
  /**
   * True when this repo only references the part; another repo defines it.
   */
  stub?: boolean;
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
