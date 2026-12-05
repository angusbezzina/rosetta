// The 3D City (E7). Loaded on demand: nothing here is in the Map's bundle,
// and without WebGL the City says so and the Map carries on.
import type { ViewHandle } from "./app";
import { BodyView } from "./body/view";
import { CityView, webglAvailable } from "./city/view";
import { h } from "./dom";
import type { Model } from "./model";
import type { Store } from "./state";

export function mount(model: Model, store: Store): ViewHandle {
  if (!webglAvailable()) {
    const el = h(
      "div",
      { class: "city-placeholder" },
      h("p", {}, "The City needs WebGL, which this browser does not offer. The Map and the Outline show the same atlas."),
      h("button", { type: "button", class: "icon-btn", onclick: () => store.set({ view: "map" }) }, "Open the Map"),
    );
    return { el, update: () => {} };
  }
  return new CityView(model, store);
}

/** The 3D Model: a body's parts as their real shapes. */
export function body(model: Model, store: Store): ViewHandle {
  if (!webglAvailable()) {
    const el = h(
      "div",
      { class: "city-placeholder" },
      h("p", {}, "The 3D Model needs WebGL, which this browser does not offer. The Map shows the same body from the side."),
      h("button", { type: "button", class: "icon-btn", onclick: () => store.set({ view: "map", proj: "body" }) }, "Open the Map"),
    );
    return { el, update: () => {} };
  }
  return new BodyView(model, store);
}
