import { h, s } from "../dom";

/** Six facets around a hexagonal aperture. Keep the counters open at 22px. */
export function wordmark() {
  const mark = s("svg", { width: 32, height: 32, viewBox: "-16 -16 32 32", "aria-hidden": "true" });
  for (let i = 0; i < 6; i++) {
    mark.append(s("path", {
      transform: "rotate(" + i * 60 + ")",
      fill: i % 2 ? "#0a726d" : "#143e50",
      d: "M-2.45 -5.1 L-6.9 -12.8 L0 -16 L6.9 -12.8 L2.45 -5.1 Z",
    }));
  }
  return h("strong", { class: "ex-brand" }, mark, h("span", {}, "Rosetta"));
}
