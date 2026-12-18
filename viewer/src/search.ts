// Search with focus (E6.4): an ARIA combobox. Picking a result selects the
// part everywhere and brings it into view.
import { clear, h } from "./dom";
import { hiddenReason } from "./layers";
import type { Model } from "./model";
import type { Store } from "./state";

export class Search {
  readonly el: HTMLElement;
  private readonly input: HTMLInputElement;
  private readonly list: HTMLUListElement;
  private model: Model;
  private readonly store: Store;
  private results: string[] = [];
  private active = -1;

  constructor(model: Model, store: Store) {
    this.model = model;
    this.store = store;
    this.list = h("ul", { id: "search-results", role: "listbox", class: "results", "aria-label": "Search results", hidden: true });
    this.input = h("input", {
      type: "search",
      id: "search",
      role: "combobox",
      "aria-autocomplete": "list",
      "aria-expanded": "false",
      "aria-controls": "search-results",
      "aria-label": "Search parts",
      placeholder: "Search parts, platforms, tours  /",
      autocomplete: "off",
      value: store.get().q,
    });
    this.input.addEventListener("input", () => this.run());
    this.input.addEventListener("keydown", (ev) => this.key(ev));
    this.input.addEventListener("blur", () => setTimeout(() => this.close(), 150));
    this.el = h("div", { class: "search" }, this.input, this.list);
    store.subscribe((st) => {
      if (this.input.value !== st.q) {
        this.input.value = st.q;
        this.close();
      }
    });
  }

  setModel(m: Model): void {
    this.model = m;
    if (!this.list.hidden) this.run();
  }

  focus(): void {
    this.input.focus();
    this.input.select();
  }

  private run(): void {
    const q = this.input.value;
    this.store.set({ q });
    const found = this.model.search(q, 12);
    this.results = found.map((n) => n.id);
    this.active = found.length ? 0 : -1;
    clear(this.list);
    found.forEach((n, i) => {
      this.list.append(
        h(
          "li",
          {
            id: `result-${i}`,
            role: "option",
            "aria-selected": String(i === this.active),
            onmousedown: (ev: Event) => {
              ev.preventDefault();
              this.pick(i);
            },
          },
          h("span", {}, n.name),
          h("span", { class: "muted small" }, " " + (hiddenReason(this.model, this.store.get(), n.id) ?? n.id)),
        ),
      );
    });
    const open = found.length > 0;
    this.list.hidden = !open;
    this.input.setAttribute("aria-expanded", String(open));
    this.sync();
  }

  private sync(): void {
    this.list.querySelectorAll("li").forEach((li, i) => li.setAttribute("aria-selected", String(i === this.active)));
    if (this.active >= 0) this.input.setAttribute("aria-activedescendant", `result-${this.active}`);
    else this.input.removeAttribute("aria-activedescendant");
  }

  private pick(i: number): void {
    const id = this.results[i];
    if (!id) return;
    this.store.set({ sel: id });
    this.close();
  }

  private close(): void {
    this.list.hidden = true;
    this.active = -1;
    this.results = [];
    this.input.removeAttribute("aria-activedescendant");
    this.input.setAttribute("aria-expanded", "false");
  }

  private key(ev: KeyboardEvent): void {
    switch (ev.key) {
      case "ArrowDown":
        if (this.results.length) this.active = (this.active + 1) % this.results.length;
        break;
      case "ArrowUp":
        if (this.results.length) this.active = (this.active - 1 + this.results.length) % this.results.length;
        break;
      case "Enter":
        this.pick(Math.max(0, this.active));
        break;
      case "Escape":
        this.input.value = "";
        this.store.set({ q: "" });
        this.close();
        break;
      default:
        return;
    }
    ev.preventDefault();
    this.sync();
  }
}
