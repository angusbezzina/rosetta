// The review queue (E8.5): references in the overlay to parts that no
// longer exist, and identity links too uncertain to trust. Each is
// resolved here with the answer `rosetta triage` would record.
import { clear, h } from "./dom";
import { type QueueItem, getQueue, postEdit } from "./live";
import type { Model } from "./model";
import type { Store } from "./state";

export class Queue {
  readonly button: HTMLButtonElement;
  readonly dialog: HTMLDialogElement;
  private readonly list: HTMLElement;
  private readonly status: HTMLElement;
  private items: QueueItem[] = [];

  constructor(
    private readonly store: Store,
    private readonly model: () => Model,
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
    void this.refresh();
  }

  async refresh(): Promise<void> {
    this.items = await getQueue();
    this.button.textContent = this.items.length ? `Review (${this.items.length})` : "Review";
    this.button.classList.toggle("has-items", this.items.length > 0);
    this.render();
  }

  private open(): void {
    void this.refresh();
    if (typeof this.dialog.showModal === "function") this.dialog.showModal();
    else this.dialog.setAttribute("open", "");
  }

  private async answer(key: string, answer: "accept" | "ignore", value?: string): Promise<void> {
    this.status.textContent = "Writing…";
    try {
      const r = await postEdit({ op: "resolve", key, answer, value });
      this.status.textContent = `Written to ${r.files.join(", ") || ".rosetta/"}.`;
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
        li.append(
          h("label", { class: "control" }, h("span", {}, "It is now"), pick),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(q.key, "accept", pick.value) }, "Point notes here"),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(q.key, "ignore") }, "Leave as is"),
        );
      } else {
        li.append(h("p", {}, q.text));
        if (q.part) li.append(h("button", { type: "button", class: "link", onclick: () => this.store.set({ sel: q.part ?? null }) }, `Show ${m.node(q.part)?.name ?? q.part}`));
        li.append(
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(q.key, "accept", q.candidates?.[0]) }, "Same thing"),
          h("button", { type: "button", class: "icon-btn", onclick: () => void this.answer(q.key, "ignore") }, "Not the same"),
        );
      }
      this.list.append(li);
    }
  }
}
