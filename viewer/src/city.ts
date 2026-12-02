// The 3D City (E7). Loaded on demand: nothing here is in the Map's bundle.
import type { ViewHandle } from "./app";
import { h } from "./dom";
import type { Model } from "./model";
import type { Store } from "./state";

export function mount(model: Model, _store: Store): ViewHandle {
  const el = h("div", { class: "city-placeholder" }, h("p", {}, `The 3D City of ${model.bundle.product.name} is coming.`));
  return { el, update: () => {} };
}
