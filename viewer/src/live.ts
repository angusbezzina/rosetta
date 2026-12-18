// Live updates from `rosetta atlas serve` (E8.3): patches over a WebSocket,
// applied in place. A patch names the revision it applies to; if we missed
// one, we ask for the whole bundle again. Reconnects with backoff.
import type { Bundle } from "./model";

// Keep live revisions out of serialized bundles and offline exports.
const revisions = new WeakMap<Bundle, number>();
export function rememberRevision(bundle: Bundle, rev: number): void {
  revisions.set(bundle, rev);
}
export function revision(bundle: Bundle): number | undefined {
  return revisions.get(bundle);
}

export type Op =
  | { op: "set"; path: string[]; value: unknown }
  | { op: "upsert"; path: string[]; key: string[]; items: Record<string, unknown>[] }
  | { op: "remove"; path: string[]; key: string[]; ids: string[] };

type Json = Record<string, unknown>;

function keyOf(v: Json, fields: string[]): string {
  return fields
    .map((f) => {
      const x = v[f];
      return typeof x === "string" ? x : x === undefined ? "" : JSON.stringify(x);
    })
    .join(" ");
}

function at(root: Json, path: string[]): Json | undefined {
  let cur: Json = root;
  for (const p of path) {
    if (cur[p] === undefined || cur[p] === null) cur[p] = {};
    cur = cur[p] as Json;
  }
  return cur;
}

/** Apply patch operations in place (as `rosetta_serve::patch::apply`). */
export function applyOps(bundle: Bundle, ops: Op[]): void {
  const root = bundle as unknown as Json;
  for (const op of ops) {
    if (op.op === "set") {
      const parent = at(root, op.path.slice(0, -1));
      const last = op.path[op.path.length - 1];
      if (!parent || last === undefined) continue;
      if (op.value === null) delete parent[last];
      else parent[last] = op.value;
    } else {
      const parent = at(root, op.path.slice(0, -1));
      const last = op.path[op.path.length - 1];
      if (!parent || last === undefined) continue;
      if (!Array.isArray(parent[last])) parent[last] = [];
      const arr = parent[last] as Json[];
      if (op.op === "remove") {
        const gone = new Set(op.ids);
        parent[last] = arr.filter((x) => !gone.has(keyOf(x, op.key)));
      } else {
        for (const item of op.items) {
          const k = keyOf(item, op.key);
          const i = arr.findIndex((x) => keyOf(x, op.key) === k);
          if (i >= 0) arr[i] = item;
          else arr.push(item);
        }
      }
    }
  }
}

export interface LiveOptions {
  rev: number;
  bundle: Bundle;
  onChange(b: Bundle, rev: number): void;
  onStatus?(s: "live" | "offline"): void;
}

/** Connect to the server's patch stream. Returns a function that disconnects. */
export function connect(o: LiveOptions): () => void {
  let rev = o.rev;
  let bundle = o.bundle;
  let ws: WebSocket | null = null;
  let closed = false;
  let delay = 500;
  const open = () => {
    if (closed) return;
    const proto = location.protocol === "https:" ? "wss" : "ws";
    ws = new WebSocket(`${proto}://${location.host}/api/ws`);
    ws.onopen = () => {
      delay = 500;
      o.onStatus?.("live");
    };
    ws.onmessage = (ev) => {
      const m = JSON.parse(String(ev.data)) as { type: string; rev: number; base?: number; ops?: Op[]; bundle?: Bundle };
      if (m.type === "hello") {
        if (m.rev !== rev) ws?.send(JSON.stringify({ type: "resync" }));
      } else if (m.type === "patch") {
        if (m.base === rev && m.ops) {
          // Work on a copy so views can compare old and new.
          const next = structuredClone(bundle);
          applyOps(next, m.ops);
          bundle = next;
          rev = m.rev;
          rememberRevision(bundle, rev);
          o.onChange(bundle, rev);
        } else if (m.rev > rev) {
          ws?.send(JSON.stringify({ type: "resync" }));
        }
      } else if (m.type === "bundle" && m.bundle) {
        bundle = m.bundle;
        rev = m.rev;
        rememberRevision(bundle, rev);
        o.onChange(bundle, rev);
      }
    };
    ws.onclose = () => {
      o.onStatus?.("offline");
      if (!closed) setTimeout(open, (delay = Math.min(delay * 2, 8000)));
    };
  };
  open();
  return () => {
    closed = true;
    ws?.close();
  };
}

/** Send an edit to the server; resolves to the files written. */
export async function postEdit(edit: Record<string, unknown>, rev?: number): Promise<{ files: string[]; rev: number }> {
  const r = await fetch("api/edit", {
    method: "POST",
    headers: { "content-type": "application/json", ...(rev === undefined ? {} : { "x-rosetta-rev": String(rev) }) },
    body: JSON.stringify(edit),
  });
  const body = (await r.json()) as { files?: string[]; rev?: number; error?: string };
  if (!r.ok) throw new Error(body.error ?? `edit failed (${r.status})`);
  return { files: body.files ?? [], rev: body.rev ?? 0 };
}

export interface QueueItem {
  key: string;
  topic: "orphan" | "link";
  text: string;
  part?: string;
  candidates?: string[];
  suggestion?: string;
}

export async function getQueue(): Promise<QueueItem[]> {
  const r = await fetch("api/queue");
  if (!r.ok) return [];
  return (await r.json()) as QueueItem[];
}
