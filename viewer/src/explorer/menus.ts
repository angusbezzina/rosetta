import { Ellipsis, SlidersHorizontal } from "lucide";
import { capabilitiesMenu, envChoice, glossaryMenu, layersMenu, platformsMenu } from "../controls";
import { h } from "../dom";
import type { Model } from "../model";
import { platformName } from "../repository";
import type { Store } from "../state";
import { button, popover, type Popover } from "../ui";

// Use the same controls in a single sheet, without stacking popovers.
function section(owner: Popover, title: string, cls = ""): Popover {
  const summary = h("summary", {}, title);
  const body = h("div", { class: cls });
  const el = h("details", {}, summary, body);
  return { el, body, close: owner.close, label(text) { summary.textContent = text; } };
}

export function explorerMenus(model: () => Model, store: Store, open: HTMLElement, review?: HTMLButtonElement) {
  const more = popover("More", Ellipsis, "ex-options");
  const trigger = more.el.querySelector("button")!;
  trigger.title = "More options";
  trigger.setAttribute("aria-label", "More options");
  const glossary = glossaryMenu(model, store, section(more, "Glossary", "glossary-menu"));
  review?.addEventListener("click", more.close, { capture: true });
  more.body.append(glossary.el);
  if (review) more.body.append(review);
  more.body.append(open);

  const filters = popover("Filters", SlidersHorizontal, "ex-options");
  const platform = platformsMenu(model, store, section(filters, "Platforms", "platform-choices"));
  const capabilities = capabilitiesMenu(model, store, section(filters, "Capabilities", "capability-choices"));
  const layers = layersMenu(model, store, true, section(filters, "More layers", "layer-choices"));
  const env = envChoice(model, store);
  const environment = section(filters, "Environment");
  environment.body.append(env.el);
  const summary = h("span", { class: "ex-filter-summary" });
  const clear = button("Clear all", () => {
    store.set({ platforms: [], capability: null, env: null, layers: {} });
    filters.el.querySelector("button")?.focus();
  }, { class: "link" });
  filters.body.append(h("div", { class: "ex-filter-head" }, summary, clear), platform.el, capabilities.el, environment.el, layers.el);
  const sync = () => {
    const st = store.get();
    const names = [...st.platforms.map(platformName), st.capability, st.env,
      ...Object.entries(st.layers).map(([id, on]) => (on ? "" : "Hide ") + id)].filter(Boolean);
    filters.label(names.length ? "Filters (" + names.length + ")" : "Filters");
    summary.textContent = names.join(" · ") || "Showing all platforms";
    clear.hidden = !names.length;
    environment.el.hidden = env.el.hidden;
    environment.label(st.env ? "Environment · " + st.env : "Environment");
  };
  store.subscribe(sync);
  sync();
  return {
    filters: filters.el, more: more.el,
    refresh() {
      for (const menu of [layers, platform, capabilities, env, glossary]) menu.refresh();
      sync();
    },
  };
}
