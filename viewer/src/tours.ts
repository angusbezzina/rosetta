// Tours (E9.4): narrated paths through the map, authored in the overlay or
// recorded here. Playback drives the shared selection, so the Map and the
// World both follow each step.
import { ArrowLeft, ArrowRight, Route } from "lucide";
import { clear, h } from "./dom";
import { iconSvg } from "./ink";
import { postEdit, revision } from "./live";
import type { Model } from "./model";
import { tourEdge } from "./route";
import { supported } from "./movement";
import { locationFor } from "./evidence";
import type { State, Store } from "./state";
import { type Popover, button, popover } from "./ui";

export class Tours {
  readonly menu: HTMLElement;
  readonly bar: HTMLElement;
  private readonly list: HTMLElement;
  private readonly pop: Popover;
  private recording: { rev?: number; title: string; steps: { target: string; title: string; text: string }[] } | null = null;

  constructor(
    private readonly model: () => Model,
    private readonly store: Store,
    private readonly live: boolean,
  ) {
    this.pop = popover("Tours", Route);
    this.list = this.pop.body;
    this.menu = this.pop.el;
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
        button(
          [h("strong", {}, t.title), h("span", { class: "muted small" }, ` ${t.steps.length} steps`)],
          () => {
            this.pop.close();
            this.store.set({ tour: t.id, step: 0, sel: this.model().resolve(t.steps[0]?.target) ?? null });
            this.bar.focus();
          },
          { class: "menu-item" },
        ),
      );
    }
    if (this.live) {
      this.list.append(button("Record a tour…", () => this.startRecording(), { class: "menu-item" }));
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
    this.store.set({ step, sel: this.model().resolve(t.steps[step]?.target) ?? null });
    this.bar.focus();
  }

  private update(st: State, prev: State | null): void {
    if (this.recording) return this.renderRecorder();
    const t = this.tour(st);
    this.bar.hidden = !st.tour;
    clear(this.bar);
    if (!st.tour) return;
    const end = h("button", { type: "button", class: "icon-btn", onclick: () => this.store.set({ tour: null, step: 0 }) }, "End tour");
    if (!t?.steps[st.step]) {
      this.bar.append(h("p", { role: "status" }, "This tour or step is no longer available."), end);
      return;
    }
    const m = this.model();
    const i = st.step;
    const s = t.steps[i];
    const target = m.resolve(s.target);
    // A link may open on a neighbour. Respect explicit selections on refresh.
    if (target && !st.sel && (!prev || prev.tour !== st.tour || prev.step !== st.step)) {
      queueMicrotask(() => {
        if (this.store.get() === st) this.store.set({ sel: target });
      });
    }
    const node = target ? m.node(target) : undefined;
    const handoff = tourEdge(m, s);
    const edge = handoff && m.repository.routes.get(t.id)?.edges.has(handoff) ? handoff : undefined;
    const gap = !node ? `Part unavailable · ${s.target}` :
      s.via && !edge ? `Unverified connection · ${s.via.from} ${s.via.kind} ${s.target}` : null;
    const claims = edge?.provenance ?? node?.provenance ?? [];
    const sources = claims.flatMap((p) => (p.evidence ?? []).flatMap((ev) => {
      if (edge && (p.by === "manifests" || p.by === "env")) return [];
      if (!supported({ ...p, evidence: [ev] }, m)) return [];
      const loc = locationFor(m.bundle, ev);
      const line = loc?.actual ?? ev.line;
      return [`${p.source} · ${ev.file}${line ? ":" + line : ""}${loc?.revision ? " · " + loc.revision : ""}`];
    }));
    const proof = sources[0] ?? (m.bundle.redacted ? "Evidence withheld" : "Source unverified");
    const relation = edge
      ? `${m.node(edge.from)?.name} ${edge.kind} ${node?.name}`
      : "Suggested order";
    const nav = h(
      "div",
      { class: "tour-nav" },
      h("button", { type: "button", class: "icon-btn", disabled: i === 0, onclick: () => this.go(-1) }, iconSvg(ArrowLeft, 14), " Back"),
      h("button", { type: "button", class: "icon-btn", disabled: i === t.steps.length - 1, onclick: () => this.go(1) }, "Next ", iconSvg(ArrowRight, 14)),
      target && st.sel !== target && h("button", { type: "button", class: "icon-btn", onclick: () => this.go(0) }, "Return to step"),
      end,
    );
    this.bar.append(
      h("p", { class: "tour-title" }, h("strong", {}, t.title), h("span", { class: "muted small" }, ` step ${i + 1} of ${t.steps.length}`)),
      h("h3", { class: "tour-step", "aria-live": "polite" }, gap ?? s.title ?? node?.name ?? s.target),
    );
    if (!gap) {
      this.bar.append(
        h("p", {}, s.condition && h("strong", {}, s.condition + " · "), s.text,
          s.outcome && sources.length > 0 && h("strong", {}, " " + s.outcome)),
        h("p", { class: "small muted", "data-relation": edge && [edge.from, edge.kind, edge.to].join(" ") }, relation, " · ", proof),
      );
      if (sources.length > 1) {
        this.bar.append(h("details", { class: "small" },
          h("summary", {}, `${sources.length - 1} more references`),
          ...sources.slice(1).map((ref) => h("p", {}, ref)),
        ));
      }
      if (s.gap) this.bar.append(h("p", {}, h("strong", {}, "Evidence gap · "), s.gap));
    }
    this.bar.append(nav);
  }

  // ── recording ────────────────────────────────────────────────────────────

  private startRecording(): void {
    this.pop.close();
    this.store.set({ tour: null, step: 0 });
    this.recording = { rev: revision(this.model().bundle), title: "", steps: [] };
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
                const res = await postEdit({ op: "tour", id: t.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, ""), title: t, steps: r.steps.map((s) => ({ target: s.target, text: s.text })) }, r.rev);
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
