// Colours and symbols for every encoding (E6.6). The viewer is drawn as one
// ink on paper: indigo on parchment by day, pale ink on deep indigo by
// night. A part's kind is told by its symbol (a Lucide icon), never by
// colour alone; the pigments below colour the 3D views and the washes a
// layer lays over a room. Contrast is checked in test/palette.test.ts.
import {
  AppWindow,
  Archive,
  Bone,
  Bot,
  CircleDot,
  Cloud,
  Cog,
  Database,
  DatabaseZap,
  DoorOpen,
  Folder,
  type IconNode,
  Package,
  Radar,
  Rows3,
  Server,
  SquareFunction,
  User,
} from "lucide";
import type { Archetype } from "./generated/bundle";

export type ThemeName = "light" | "dark";

export interface ThemeColors {
  bg: string;
  surface: string;
  fg: string;
  muted: string;
  region: string;
  regionStroke: string;
  edge: string;
  accent: string;
  arch: Record<Archetype, string>;
}

export const THEMES: Record<ThemeName, ThemeColors> = {
  // Day: indigo ink on parchment; the accent is a rubricator's red.
  light: {
    bg: "#e6d9bd",
    surface: "#efe5cd",
    fg: "#1c1e45",
    muted: "#4a4766",
    region: "#dfd0ae",
    regionStroke: "#55527a",
    edge: "#1c1e45",
    accent: "#8c2b1d",
    arch: {
      interface: "#8a5a00",
      compute: "#2b3a8c",
      function: "#1d6b63",
      stream: "#9a3b6e",
      store: "#2f6b3a",
      blob: "#6e5a1e",
      library: "#5d554a",
      external: "#a33a1c",
      gate: "#2a2a3a",
    },
  },
  // Night: the same sheet read by lamplight, pale ink on indigo.
  dark: {
    bg: "#121430",
    surface: "#1a1d40",
    fg: "#ece2c8",
    muted: "#b9b09a",
    region: "#20244c",
    regionStroke: "#8f8aa8",
    edge: "#d9cfb5",
    accent: "#e2b55c",
    arch: {
      interface: "#e3b04a",
      compute: "#8fa2ff",
      function: "#63cfc2",
      stream: "#e795c4",
      store: "#7fd08c",
      blob: "#d8c56a",
      library: "#b5ad9f",
      external: "#f08e68",
      gate: "#d8d3e6",
    },
  },
};

export const ARCHETYPES: readonly Archetype[] = [
  "interface",
  "compute",
  "function",
  "stream",
  "store",
  "blob",
  "library",
  "external",
  "gate",
];

export const ARCH_LABEL: Record<Archetype, string> = {
  interface: "Frontend",
  compute: "Service or worker",
  function: "Function or job",
  stream: "Queue or stream",
  store: "Database or cache",
  blob: "Object storage",
  library: "Package",
  external: "External service",
  gate: "Actor or entry point",
};

/** The symbol of each archetype: a Lucide icon, drawn in the map's ink. */
export const ICON: Record<Archetype, IconNode> = {
  interface: AppWindow,
  compute: Server,
  function: SquareFunction,
  stream: Rows3,
  store: Database,
  blob: Archive,
  library: Package,
  external: Cloud,
  gate: DoorOpen,
};

/** Kinds with a symbol of their own; any other kind takes its archetype's. */
const KIND_ICON: Record<string, IconNode> = {
  actor: User,
  entry: DoorOpen,
  frontend: AppWindow,
  service: Server,
  worker: Cog,
  function: SquareFunction,
  datastore: Database,
  cache: DatabaseZap,
  queue: Rows3,
  object_storage: Archive,
  external: Cloud,
  package: Package,
  module: Folder,
  robot: Bot,
  link: Bone,
  joint: CircleDot,
  sensor: Radar,
};

export function iconFor(kind: string | undefined, archetype: Archetype): IconNode {
  return (kind && KIND_ICON[kind]) || ICON[archetype];
}

/** WCAG relative luminance of `#rrggbb`. */
export function luminance(hex: string): number {
  const n = Number.parseInt(hex.slice(1), 16);
  const ch = [(n >> 16) & 255, (n >> 8) & 255, n & 255].map((c) => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
}

/** WCAG contrast ratio between two `#rrggbb` colours. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}
