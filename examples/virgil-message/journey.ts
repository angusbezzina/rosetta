import type { AtlasCapability } from "../../packages/atlas-viewer/src/types";

// Authored reading order for one source revision. The Atlas owns parts,
// relationships and vocabulary. No source excerpts travel with the example.
export const revision = "aece0f5ee1f1f1367b6805a2d45457868533b0d5";
export const capabilityId = "send-message";

export interface Anchor {
  path: string;
  line: number;
  symbol: string;
}

export interface Step extends Anchor {
  part: string;
  label: string;
  title: string;
  summary: string;
  term: string;
  infra?: Anchor;
  gap?: string;
}

export const steps: Step[] = [
  {
    part: "desktop-app",
    label: "Desktop",
    title: "Send from a channel",
    summary: "Press Send in the desktop app. The composer hands the message and the selected conversation to the app’s send handler.",
    term: "term.channel",
    path: "packages/ui/src/chat/convos/ConvosWorkspace.tsx",
    line: 1124,
    symbol: "repository.send",
  },
  {
    part: "daemon",
    label: "Daemon",
    title: "Queue on this device",
    summary: "The daemon is a background process on your device. It saves the pending write locally so it can retry if the network drops.",
    term: "term.daemon",
    path: "crates/virgil-device-sync/src/records_router.rs",
    line: 2443,
    symbol: "enqueue_pending_routed",
  },
  {
    part: "door",
    label: "Door",
    title: "Check permission",
    summary: "Door is the cloud service that accepts writes. It checks group membership and can refuse a write from someone with read-only access.",
    term: "term.door",
    path: "crates/virgil-serve/src/policy.rs",
    line: 1188,
    symbol: "require_member",
  },
  {
    part: "postgres",
    label: "Postgres",
    title: "Save the message",
    summary: "In the Postgres store, the database commits accepted changes as a batch. The message becomes a shared record.",
    term: "term.records",
    path: "crates/virgil-authority-pg/src/store.rs",
    line: 813,
    symbol: "commit_batch_dated",
    infra: { path: "infra/src/database/cloudsql.ts", line: 82, symbol: "gcp.sql.DatabaseInstance" },
  },
  {
    part: "edge",
    label: "Realtime edge",
    title: "Offer live updates",
    summary: "After a commit, Door can publish changes to the realtime edge. Its gateway tries to send updates to eligible connections.",
    term: "term.edge",
    path: "apps/realtime-edge/src/gateway.ts",
    line: 765,
    symbol: "#send",
    infra: { path: "crates/virgil-serve/src/main.rs", line: 487, symbol: "FastPublisher::for_origin" },
    gap: "The code shows a possible route. It cannot tell us which devices were connected or who saw this message.",
  },
];

export function locate({ path, line, symbol }: Anchor, source: string): number {
  if (!source.split("\n")[line - 1]?.includes(symbol + "(")) {
    throw new Error(`Cannot verify ${symbol} at ${path}:${line}. Check the pinned revision.`);
  }
  return line;
}

export const correction = {
  value: "Save a channel message and offer live updates to connected readers who have access.",
  rationale: "A saved record does not prove every channel member received or read the message.",
};

export const capability = {
  id: capabilityId,
  name: "Send a message",
  purpose: "Send a message to everyone in a channel.",
  status: "proposed",
  terms: steps.map(step => step.term),
  parts: steps.map(step => step.part),
  implementation: steps.map(({ part, path, symbol }) => ({ part, path, symbol })),
} satisfies AtlasCapability;

// Atlas flow arrows join consecutive nodes. Return to Door for publication
// so the baseline never draws a direct Postgres → realtime edge connection.
export const flow = {
  id: "message-route",
  kind: "flow",
  title: "Send a message",
  description: "Proposed route for an accepted channel message with live updates enabled.",
  steps: [
    { node: "desktop-app", label: "Hand off the message" },
    { node: "daemon", label: "Submit the queued write" },
    { node: "door", label: "Request a commit" },
    { node: "postgres", label: "Return the result" },
    { node: "door", label: "Publish if configured" },
    { node: "edge", label: "Offer live updates" },
  ],
};
