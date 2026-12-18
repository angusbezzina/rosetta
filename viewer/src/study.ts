// The evaluation study panel (E12.1): when `rosetta study run` serves a
// participant's plan, each question opens in its assigned view, the time
// from Start to Submit is recorded with the answer, and the answer goes to
// the server. Switching to another view is allowed and noted.
import { clear, h } from "./dom";
import type { State, Store, View } from "./state";

export interface StudyPlan {
  fixture: string;
  participant: number;
  tasks: { id: string; question: string; view: View }[];
}

export class Study {
  readonly el: HTMLElement;
  private i = 0;
  private started = 0;
  private strayed = new Set<string>();
  private done = false;

  constructor(
    private readonly plan: StudyPlan,
    private readonly store: Store,
    private readonly now: () => number = () => performance.now(),
  ) {
    this.el = h("section", { class: "study", "aria-label": "Study", "aria-live": "polite" });
    store.subscribe((s: State, p: State) => {
      const t = this.plan.tasks[this.i];
      if (this.started && t && s.view !== p.view && s.view !== t.view) this.strayed.add(s.view);
    });
    this.render();
  }

  private task() {
    return this.plan.tasks[this.i];
  }

  private start(): void {
    const t = this.task();
    this.store.set({ view: t.view, sel: null, q: "", tour: null, step: 0 });
    this.strayed.clear();
    this.started = this.now();
    this.render();
  }

  private async submit(answer: string, confidence: number | null): Promise<void> {
    const t = this.task();
    const record = {
      participant: this.plan.participant,
      fixture: this.plan.fixture,
      task: t.id,
      view: t.view,
      seconds: Math.round((this.now() - this.started) / 100) / 10,
      answer,
      confidence,
      strayed: [...this.strayed],
    };
    try {
      await fetch("api/study", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(record) });
    } catch {
      /* the facilitator still has the screen */
    }
    this.started = 0;
    this.i += 1;
    if (this.i >= this.plan.tasks.length) this.done = true;
    this.render();
  }

  private render(): void {
    clear(this.el);
    if (this.done) {
      this.el.append(h("h2", {}, "Thank you"), h("p", {}, "That was the last question. Your answers are saved."));
      return;
    }
    const t = this.task();
    const n = this.plan.tasks.length;
    const viewName = t.view === "map" ? "Map" : t.view === "world" ? "World" : "Outline";
    this.el.append(h("p", { class: "muted small" }, `Question ${this.i + 1} of ${n} · use the ${viewName}`));
    if (!this.started) {
      this.el.append(
        h("p", {}, "Read the question, then press Start. The clock runs until you submit."),
        h("p", { class: "study-q" }, t.question),
        h("button", { type: "button", class: "icon-btn", onclick: () => this.start() }, "Start"),
      );
      return;
    }
    const answer = h("textarea", { id: "study-answer", rows: 3, "aria-label": "Your answer" });
    const conf = h("select", { id: "study-confidence", "aria-label": "How sure are you?" });
    conf.append(h("option", { value: "" }, "How sure? (optional)"));
    for (const [v, l] of [["1", "1 guessing"], ["2", "2"], ["3", "3 fairly"], ["4", "4"], ["5", "5 certain"]]) conf.append(h("option", { value: v }, l));
    this.el.append(
      h("p", { class: "study-q" }, t.question),
      answer,
      conf,
      h(
        "button",
        {
          type: "button",
          class: "icon-btn",
          onclick: () => void this.submit(answer.value.trim(), conf.value ? Number(conf.value) : null),
        },
        "Submit answer",
      ),
    );
    answer.focus();
  }
}

/** The plan embedded by `rosetta study run`, if any. */
export function studyPlan(): StudyPlan | null {
  const el = document.getElementById("rosetta-study");
  if (!el?.textContent) return null;
  try {
    return JSON.parse(el.textContent) as StudyPlan;
  } catch {
    return null;
  }
}
