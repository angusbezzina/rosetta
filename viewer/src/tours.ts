// Tours (E9.4): narrated paths through the map, authored in the overlay or
// recorded here. Playback drives the shared selection, so the Map and the
// City both follow each step.
import { ArrowLeft, ArrowRight } from "lucide";
import { clear, h } from "./dom";
import { iconSvg } from "./ink";
import { postEdit } from "./live";
import type { Model } from "./model";
import type { State, Store } from "./state";

export class Tours {
  readonly menu: HTMLElement;
  readonly bar: HTMLElement;
  private readonly list: HTMLElement;
  private recording: { title: string; steps: { target: string; title: string; text: string }[] } | null = null;

  constructor(
    private readonly model: () => Model,
    private readonly store: Store,
    private readonly live: boolean,
  ) {
    this.list = h("div", { class: "menu-body" });
    this.menu = h("details", { class: "menu" }, h("summary", { class: "icon-btn" }, "Tours"), this.list);
    this.bar = h("section", { class: "tour-bar", "aria-label": "Tour", hidden: true, tabindex: -1 });
    this.bar.addEventListener("keydown", (ev) => {
      if (ev.key === "ArrowRight") this.go(1);
      else if (ev.key === "ArrowLeft") this.go(-1);
      else if (ev.key === "Escape") this.store.set({ tour: null, step: 0 });
      else return;
      ev.preventDefault();
    });
    this.renderMenu();
    store.subscribe((s, p) => {
      if (s.tour !== p.tour || s.step !== p.step || s.sel !== p.sel) this.update(s, p);
    });
    this.update(store.get(), null);
  }

  refresh(): void {
    this.renderMenu();
    this.update(this.store.get(), null);
  }

  private renderMenu(): void {
    clear(this.list);
    const tours = this.model().bundle.tours;
    if (!tours.length) this.list.append(h("p", { class: "muted small" }, "No tours yet."));
    for (const t of tours) {
      this.list.append(
        h(
          "button",
          {
            type: "button",
            class: "menu-item",
            onclick: () => {
              (this.menu as HTMLDetailsElement).open = false;
              this.store.set({ tour: t.id, step: 0 });
            },
          },
          h("strong", {}, t.title),
          h("span", { class: "muted small" }, ` ${t.steps.length} steps`),
        ),
      );
    }
    if (this.live) {
      this.list.append(h("button", { type: "button", class: "menu-item", onclick: () => this.startRecording() }, "Record a tour…"));
    }
  }

  private tour(st: State) {
    return this.model().bundle.tours.find((t) => t.id === st.tour) ?? null;
  }

  private go(delta: number): void {
    const st = this.store.get();
    const t = this.tour(st);
    if (!t) return;
    const step = Math.max(0, Math.min(t.steps.length - 1, st.step + delta));
    this.store.set({ step });
  }

  private update(st: State, prev: State | null): void {
    if (this.recording) return this.renderRecorder();
    const t = this.tour(st);
    this.bar.hidden = !t;
    clear(this.bar);
    if (!t) return;
    const i = Math.min(st.step, t.steps.length - 1);
    const s = t.steps[i];
    const target = this.model().resolve(s.target) ?? s.target;
    // The step drives the selection; a new step moves the camera.
    if (!prev || prev.tour !== st.tour || prev.step !== st.step) {
      if (st.sel !== target) queueMicrotask(() => this.store.set({ sel: target }));
    }
    const n = this.model().node(target);
    this.bar.append(
      h("p", { class: "tour-title" }, h("strong", {}, t.title), h("span", { class: "muted small" }, ` step ${i + 1} of ${t.steps.length}`)),
      h("h3", { class: "tour-step", "aria-live": "polite" }, s.title ?? n?.name ?? target),
      h("p", {}, s.text),
      h(
        "div",
        { class: "tour-nav" },
        h("button", { type: "button", class: "icon-btn", disabled: i === 0, onclick: () => this.go(-1) }, iconSvg(ArrowLeft, 14), " Back"),
        h("button", { type: "button", class: "icon-btn", disabled: i === t.steps.length - 1, onclick: () => this.go(1) }, "Next ", iconSvg(ArrowRight, 14)),
        h("button", { type: "button", class: "icon-btn", onclick: () => this.store.set({ tour: null, step: 0 }) }, "End tour"),
      ),
    );
  }

  // ── recording ────────────────────────────────────────────────────────────

  private startRecording(): void {
    (this.menu as HTMLDetailsElement).open = false;
    this.store.set({ tour: null, step: 0 });
    this.recording = { title: "", steps: [] };
    this.renderRecorder();
  }

  private renderRecorder(): void {
    const r = this.recording;
    if (!r) return;
    this.bar.hidden = false;
    clear(this.bar);
    const sel = this.store.get().sel;
    const m = this.model();
    const title = h("input", { type: "text", id: "tour-title", value: r.title, placeholder: "Tour title" });
    title.addEventListener("input", () => (r.title = title.value));
    const caption = h("input", { type: "text", id: "tour-caption", placeholder: "What happens here" });
    const status = h("p", { class: "muted small", role: "status" });
    const steps = h("ol", { class: "tour-steps" });
    for (const s of r.steps) steps.append(h("li", {}, h("strong", {}, m.node(s.target)?.name ?? s.target), ` ${s.text}`));
    this.bar.append(
      h("p", { class: "tour-title" }, h("strong", {}, "Recording a tour"), h("span", { class: "muted small" }, " select a part, describe it, add it as the next step")),
      h("label", { class: "field", for: "tour-title" }, h("span", {}, "Title"), title),
      steps,
      h("label", { class: "field", for: "tour-caption" }, h("span", {}, sel ? `Step at ${m.node(sel)?.name ?? sel}` : "Select a part first"), caption),
      h(
        "div",
        { class: "tour-nav" },
        h(
          "button",
          {
            type: "button",
            class: "icon-btn",
            disabled: !sel,
            onclick: () => {
              if (!sel || !caption.value.trim()) return;
              r.steps.push({ target: sel, title: "", text: caption.value.trim() });
              this.renderRecorder();
            },
          },
          "Add step",
        ),
        h(
          "button",
          {
            type: "button",
            class: "icon-btn",
            disabled: !r.steps.length,
            onclick: async () => {
              const t = r.title.trim() || "Untitled tour";
              try {
                const res = await postEdit({ op: "tour", id: t.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, ""), title: t, steps: r.steps.map((s) => ({ target: s.target, text: s.text })) });
                this.recording = null;
                status.textContent = `Saved to ${res.files.join(", ")}.`;
                this.update(this.store.get(), null);
              } catch (e) {
                status.textContent = String(e instanceof Error ? e.message : e);
              }
            },
          },
          "Save tour",
        ),
        h("button", { type: "button", class: "icon-btn", onclick: () => { this.recording = null; this.update(this.store.get(), null); } }, "Cancel"),
      ),
      status,
    );
  }
}
