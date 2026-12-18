// The review queue (E8.5): references in the overlay to parts that no
// longer exist, and identity links too uncertain to trust. Each is
// resolved here with the answer `rosetta triage` would record.
import { clear, h } from "./dom";
import { type QueueItem, getQueue, postEdit, revision } from "./live";
import { Model } from "./model";
import type { Store } from "./state";

/** Project the visible impact of an orphan correction on a separate
 * snapshot. The server alone can validate and write the full overlay. */
export function previewRetarget(m: Model, from: string, to: string) {
  const b = m.bundle;
  const replace = (s: string) => s === from ? to : s;
  const notes = b.notes.filter((n) => n.targets.includes(from));
  const terms = b.terms.filter((t) => t.refs?.includes(from));
  const tours = b.tours.filter((t) => t.steps.some((s) => s.target === from || s.via?.from === from));
  const boundaries = (b.boundaries ?? []).filter((v) => v.from === from || v.to === from || v.except?.includes(from));
  const model = new Model({
    ...b,
    notes: b.notes.map((n) => notes.includes(n) ? { ...n, status: "proposed", targets: n.targets.map(replace) } : n),
    terms: b.terms.map((t) => terms.includes(t) ? { ...t, status: "proposed", refs: t.refs?.map(replace) } : t),
    tours: b.tours.map((t) => tours.includes(t) ? { ...t, steps: t.steps.map((s) => ({
      ...s, target: replace(s.target), via: s.via && { ...s.via, from: replace(s.via.from) },
    })) } : t),
    boundaries: b.boundaries?.map((v) => ({
      ...v, from: replace(v.from), to: replace(v.to), except: v.except?.map(replace),
    })),
  });
  const count = (n: number, label: string, plural = label + "s") => n + " " + (n === 1 ? label : plural);
  const impact = [count(notes.length, "note"), count(terms.length, "term"), count(tours.length, "tour"),
    count(boundaries.length, "boundary", "boundaries")].join(" · ");
  return { model, impact };
}

export class Queue {
  readonly button: HTMLButtonElement;
  readonly dialog: HTMLDialogElement;
  private readonly list: HTMLElement;
  private readonly status: HTMLElement;
  private items: QueueItem[] = [];
  private preview?: { before: Model; after: Model };
  private request = 0;

  constructor(
    private readonly store: Store,
    private readonly model: () => Model,
    private readonly show: (m: Model) => void,
  ) {
    this.button = h("button", { type: "button", class: "icon-btn", "aria-haspopup": "dialog", onclick: () => this.open() }, "Review");
    this.list = h("ul", { class: "queue-list" });
    this.status = h("p", { class: "muted small", role: "status" });
    this.dialog = h(
      "dialog",
      { class: "queue", "aria-labelledby": "queue-title" },
      h("h2", { id: "queue-title" }, "Review queue"),
      h("p", { class: "muted" }, "Notes that point at parts which no longer exist, and links between sources the linker is not sure about. Answers are written to .rosetta/ for review in a pull request."),
      this.list,
      this.status,
      h("form", { method: "dialog" }, h("button", { type: "submit", class: "icon-btn" }, "Close")),
    );
    this.dialog.addEventListener("close", () => {
      if (this.preview) this.undo();
    });
    void this.refresh();
  }

  private undo(): void {
    if (this.preview && this.model() === this.preview.after) this.show(this.preview.before);
    this.preview = undefined;
    this.status.textContent = "Preview discarded. No files changed.";
    this.render();
  }

  async refresh(): Promise<void> {
    if (this.preview && this.model() !== this.preview.after) {
      this.preview = undefined;
      this.status.textContent = "The repository changed. Review the latest revision before applying a correction.";
    }
    const request = ++this.request;
    const items = await getQueue();
    if (request !== this.request || this.preview) return;
    this.items = items;
    this.button.textContent = this.items.length ? `Review (${this.items.length})` : "Review";
    this.button.classList.toggle("has-items", this.items.length > 0);
    this.render();
  }

  private open(): void {
    void this.refresh();
    if (typeof this.dialog.showModal === "function") this.dialog.showModal();
    else this.dialog.setAttribute("open", "");
  }

  private async answer(base: Model, key: string, answer: "accept" | "ignore", value?: string): Promise<void> {
    if (this.preview?.before === base) this.undo();
    if (this.model() !== base) {
      this.status.textContent = "This correction is stale. Review the latest revision.";
      return;
    }
    this.status.textContent = "Writing…";
    try {
      const r = await postEdit({ op: "resolve", key, answer, value }, revision(base.bundle));
      this.status.textContent = `Proposed in ${r.files.join(", ") || ".rosetta/"}. Review the diff in a pull request.`;
    } catch (e) {
      this.status.textContent = String(e instanceof Error ? e.message : e);
    }
    await this.refresh();
  }

  private render(): void {
    clear(this.list);
    if (!this.items.length) {
      this.list.append(h("li", { class: "muted" }, "Nothing to review."));
      return;
    }
    const m = this.model();
    for (const q of this.items) {
      const li = h("li", { class: `queue-item topic-${q.topic}` });
      if (q.topic === "orphan") {
        const id = q.key.replace(/^orphan:/, "");
        li.append(h("p", {}, h("strong", {}, id), " is named in the overlay but no longer exists. ", h("span", { class: "muted small" }, q.text)));
        const pick = h("select", { "aria-label": `New target for ${id}` });
        for (const c of q.candidates ?? []) pick.append(h("option", { value: c }, `${m.node(c)?.name ?? c} (${c})`));
        const preview = () => {
          if (!m.node(pick.value) || this.model() !== m) return;
          const { model, impact } = previewRetarget(m, id, pick.value);
          this.preview = { before: m, after: model };
          this.show(model);
          const undo = h("button", { type: "button", class: "icon-btn", onclick: () => this.undo() }, "Undo preview");
          this.list.replaceChildren(h("li", { class: "queue-item" },
            h("strong", {}, "Preview · ", id, " → ", pick.value),
            h("p", {}, "Affected in this bundle · ", impact),
            h("p", {}, "Submitting replaces matching references across the overlay. Review all changed files."),
            undo, h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(m, q.key, "accept", pick.value) }, "Propose replacement")));
          this.status.textContent = "Preview only. Nothing has been written.";
          undo.focus();
        };
        li.append(
          h("label", { class: "control" }, h("span", {}, "It is now"), pick),
          h("button", { type: "button", class: "icon-btn", disabled: !pick.value, onclick: preview }, "Preview change"),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(m, q.key, "accept", pick.value) }, "Point notes here"),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(m, q.key, "ignore") }, "Leave as is"),
        );
      } else {
        li.append(h("p", {}, q.text));
        if (q.part) li.append(h("button", { type: "button", class: "link", onclick: () => this.store.set({ sel: q.part ?? null }) }, `Show ${m.node(q.part)?.name ?? q.part}`));
        li.append(
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(m, q.key, "accept", q.candidates?.[0]) }, "Same thing"),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(m, q.key, "ignore") }, "Not the same"),
        );
      }
      this.list.append(li);
    }
  }
}
