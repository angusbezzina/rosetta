// Colours and glyphs for every encoding (E6.6). Archetype colours derive
// from the Okabe-Ito colour-blind-safe palette, darkened or lightened per
// theme so each keeps 3:1 against the card surface; every archetype also
// has its own glyph, so colour is never the only cue. Contrast is checked
// in test/palette.test.ts.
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
  light: {
    bg: "#f6f8fa",
    surface: "#ffffff",
    fg: "#1f2328",
    muted: "#59636e",
    region: "#eef1f4",
    regionStroke: "#6e7781",
    edge: "#424a53",
    accent: "#0969da",
    arch: {
      interface: "#a35c00",
      compute: "#0063a0",
      function: "#00758a",
      stream: "#a3407d",
      store: "#00785a",
      blob: "#7a6a00",
      library: "#666666",
      external: "#b84400",
      gate: "#3b3b3b",
    },
  },
  dark: {
    bg: "#0d1117",
    surface: "#1f2328",
    fg: "#e6edf3",
    muted: "#9da7b3",
    region: "#161b22",
    regionStroke: "#6e7681",
    edge: "#b1bac4",
    accent: "#4493f8",
    arch: {
      interface: "#e69f00",
      compute: "#56b4e9",
      function: "#5fd3c7",
      stream: "#e08bc0",
      store: "#2bc497",
      blob: "#f0e442",
      library: "#a8a8a8",
      external: "#ff8a4c",
      gate: "#c9c9c9",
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

/** Stroked glyphs in a unit box. */
export const GLYPH: Record<Archetype, string> = {
  interface: "M.12 .2h.76v.6h-.76z M.12 .36h.76",
  compute: "M.15 .14h.7v.3h-.7z M.15 .56h.7v.3h-.7z M.27 .29h.01 M.27 .71h.01",
  function: "M.22 .16h.2l.38 .7 M.5 .44l-.26 .42",
  stream: "M.1 .32h.62 M.58 .18l.14 .14-.14 .14 M.28 .68h.62 M.42 .54l-.14 .14.14 .14",
  store: "M.2 .26a.3 .1 0 1 0 .6 0a.3 .1 0 1 0-.6 0v.48a.3 .1 0 0 0 .6 0v-.48",
  blob: "M.18 .24h.64l-.08 .62h-.48z M.18 .24l.06 .1h.52l.06-.1",
  library: "M.2 .3l.3-.15.3 .15v.4l-.3 .15-.3-.15z M.2 .3l.3 .15.3-.15 M.5 .45v.4",
  external: "M.26 .72h.48a.16 .16 0 0 0 0-.32a.2 .2 0 0 0-.38-.06a.16 .16 0 0 0-.1 .38z",
  gate: "M.5 .18a.12 .12 0 1 0 .001 0z M.28 .86v-.22a.22 .22 0 0 1 .44 0v.22",
};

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
