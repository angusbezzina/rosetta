// All renderers open the same evidence, resolved against the current plan.
// A plotted arrow may summarize multiple calls, reads and writes.
import { h } from "../dom";
import { reference } from "../evidence";
import type { Edge, Model } from "../model";
import { basis, describeEdge, relationId } from "../repository";
import type { Store } from "../state";
import { button } from "../ui";
import type { PathLink, Plan } from "./plan";

export function linkAttrs(edge: PathLink) {
  return {
    "data-from": edge.from, "data-to": edge.to, "data-kind": edge.kind,
    "data-inferred": edge.inferred ? "true" : null,
    "data-conditional": String(edge.conditional),
    role: "button", tabindex: "0", "aria-haspopup": "dialog",
    "aria-label": "Inspect " + edge.label,
  };
}

/** Separate verb lanes and reciprocal traffic in both renderers. */
export function lane(edge: PathLink, links: PathLink[], spacing: number) {
  const parallel = links.filter(e => e.from === edge.from && e.to === edge.to);
  const reciprocal = links.some(e => e.from === edge.to && e.to === edge.from);
  return spacing * (parallel.indexOf(edge) + (reciprocal ? .5 : -(parallel.length - 1) / 2));
}

function dismiss(dialog: HTMLDialogElement) {
  if (dialog.close) dialog.close();
  else dialog.removeAttribute("open");
  dialog.replaceChildren();
}

function evidence(dialog: HTMLDialogElement, m: Model, edges: Edge[], trace: (e: Edge) => void) {
  const many = edges.length > 1;
  const list = h("ol");
  const title = many ? edges.length + " connections" : "Connection evidence";
  const close = button("Close", () => dismiss(dialog), { class: "path-close" });
  dialog.replaceChildren(h("header", {}, h("h2", {}, title), close), list);
  dialog.setAttribute("aria-label", title);
  const name = (id: string) => m.node(id)?.name ?? m.envs.get(id)?.name ?? id;
  // Sort by verb to keep a group's individual reads and writes distinct.
  const sorted = [...edges].sort((a, b) => a.kind.localeCompare(b.kind));
  let start = 0;
  const add = () => {
    for (const edge of sorted.slice(start, start + 20)) {
      const verb = edge.kind.replaceAll("_", " ");
      const refs = h("details", { open: !many }, h("summary", {}, "Sources · " + basis(m, edge)));
      const fill = () => {
        const items = edge.provenance?.flatMap(p => p.evidence?.map(ev => reference(m.bundle, ev, p)) ?? []) ?? [];
        refs.append(h("ul", {}, ...items));
      };
      if (many) refs.addEventListener("toggle", fill, { once: true });
      else fill();
      list.append(h("li", {},
        h("p", {}, name(edge.from), h("strong", {}, " " + verb + " → "), name(edge.to)),
        edge.label && h("small", {}, edge.label),
        refs,
        button("Trace on map", () => trace(edge), { "aria-label": "Trace on map · " + describeEdge(m, edge) }),
      ));
      start++;
    }
    more.hidden = start === edges.length;
  };
  const more = button("Show more connections", () => {
    const prev = list.lastElementChild;
    add();
    prev?.nextElementSibling?.querySelector("summary")?.focus();
  });
  dialog.append(more);
  add();
}

export function attachPaths(stage: HTMLElement, getPlan: () => Plan, store: Store, getModel: () => Model) {
  const dialog = h("dialog", { class: "path-evidence" });
  const visits = h("div", { class: "path-visits", role: "group", hidden: true });
  stage.append(dialog, visits);
  dialog.addEventListener("close", () => { if (!dialog.open) dialog.replaceChildren(); });
  store.subscribe(() => { if (dialog.open) dismiss(dialog); });
  function open(target: Element) {
    const m = getModel();
    if (m.bundle.redacted || dialog.open) return;
    const item = target.closest<HTMLElement | SVGElement>("[data-from][data-to]");
    if (!item) return;
    const { from, to, pathId, kind } = item.dataset;
    const plan = getPlan();
    const edges = pathId
      ? plan.relations?.filter(e => relationId(e) === pathId)
      : plan.edges.find(e => e.from === from && e.to === to && e.kind === kind)?.relations;
    if (!edges?.length) return;
    evidence(dialog, m, edges, edge => {
      dismiss(dialog);
      if (m !== getModel()) return;
      store.set({ relation: relationId(edge) });
      stage.querySelector<HTMLElement>('.ex-plane:not([hidden]) :is([aria-pressed="true"], [aria-selected="true"])')?.focus({ preventScroll: true });
    });
    if (dialog.showModal) dialog.showModal();
    else dialog.setAttribute("open", "");
    dialog.scrollTop = 0;
  }
  stage.addEventListener("click", ev => open(ev.target as Element));
  stage.addEventListener("keydown", ev => {
    if (ev.key !== "Enter" && ev.key !== " ") return;
    if (!(ev.target instanceof SVGElement)) return;
    ev.preventDefault();
    open(ev.target);
  });
  // Several actions can happen within a single component. Keep one
  // landmark and show the actual steps without drawing imaginary calls.
  return function syncPaths() {
    if (dialog.open) dismiss(dialog);
    const inside = visits.contains(document.activeElement);
    visits.replaceChildren();
    visits.hidden = true;
    const st = store.get(), m = getModel(), plan = getPlan();
    if (st.lens !== "flow" || !st.tour || st.relation || !plan.selected || m.bundle.redacted) return;
    const tour = m.bundle.tours.find(t => t.id === st.tour);
    if (!tour?.steps[st.step] || tour.steps.length < 2 ||
        !tour.steps.every(s => m.resolve(s.target) === plan.selected)) return;
    visits.hidden = false;
    visits.setAttribute("aria-label", "Actions in " + m.node(plan.selected)?.name);
    const title = (i: number) => tour.steps[i].title || tour.steps[i].text;
    if (st.stepOnly) {
      visits.append(h("p", {}, "Step " + (st.step + 1) + " · " + title(st.step)));
      return;
    }
    for (let i = 0; i < tour.steps.length; i++) {
      visits.append(button([h("span", {}, String(i + 1).padStart(2, "0")), title(i)],
        () => store.set({ step: i, inspect: false, q: "" }),
        { "aria-current": i === st.step ? "step" : null }));
    }
    const current = visits.querySelector<HTMLElement>("[aria-current=step]")!;
    if (inside) current.focus({ preventScroll: true });
    visits.scrollTop = current.offsetTop - visits.clientHeight / 2;
  };
}
