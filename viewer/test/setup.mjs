// Loaded before every test file (node --import): a jsdom window as the
// global one, with what ui-sdk's elements need and jsdom lacks. It has to
// exist before the viewer is imported, because importing a ui-sdk
// component defines its elements on the window it finds.
import { JSDOM } from "jsdom";

const dom = new JSDOM(`<!doctype html><html lang="en"><head><title>t</title></head><body><div id="app"></div></body></html>`, {
  url: "http://localhost/",
  runScripts: "outside-only",
  pretendToBeVisual: true,
});
const w = dom.window;
// axe probes canvas for icon ligatures; jsdom has none.
w.HTMLCanvasElement.prototype.getContext = () => null;
w.HTMLElement.prototype.showPopover = function () {};
w.HTMLElement.prototype.hidePopover = function () {};
w.Element.prototype.getAnimations = () => [];
w.Element.prototype.scrollIntoView = function () {};
w.Element.prototype.checkVisibility = () => true;
w.Element.prototype.getClientRects = () => [];
w.document.elementFromPoint = () => null;
w.document.elementsFromPoint = () => [];
const attach = w.HTMLElement.prototype.attachInternals;
w.HTMLElement.prototype.attachInternals = function () {
  const i = attach.call(this);
  const add = (k, v) => {
    if (!(k in i)) i[k] = v;
  };
  add("setFormValue", () => {});
  add("setValidity", () => {});
  add("checkValidity", () => true);
  add("reportValidity", () => true);
  add("states", new Set());
  return i;
};
globalThis.CSS = { escape: (x) => String(x).replace(/[^a-zA-Z0-9_-]/g, (c) => `\\${c}`), supports: () => false };
globalThis.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
};
for (const k of ["window", "document", "location", "history", "localStorage", "customElements", "Node", "HTMLElement", "SVGElement", "Element", "KeyboardEvent", "MouseEvent", "FocusEvent", "Event", "CustomEvent", "EventTarget", "AbortController", "AbortSignal", "FormData", "HashChangeEvent", "MutationObserver", "getComputedStyle", "requestAnimationFrame", "cancelAnimationFrame"]) {
  globalThis[k] = w[k];
}
// Every other class a component may name (HTMLFieldSetElement and so on).
for (const k of Object.getOwnPropertyNames(w)) {
  if (/^(HTML|SVG|DOM|Node|Shadow|Mutation|Text|Comment|Document)/.test(k) && !(k in globalThis)) globalThis[k] = w[k];
}
globalThis.rosettaDom = dom;
