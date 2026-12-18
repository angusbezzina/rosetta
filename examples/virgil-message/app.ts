import type { AtlasBundle } from "../../packages/atlas-viewer/src/types";
import { capabilityId, correction, flow, locate, revision, steps } from "./journey";
import { mountCutaway } from "./cutaway";
import { mountMap } from "./map";

const get = <T extends HTMLElement = HTMLElement>(selector: string) => document.querySelector<T>(selector)!;
const button = (selector: string) => get<HTMLButtonElement>(selector);
const pressed = (selector: string, state: boolean) => button(selector).setAttribute("aria-pressed", String(state));
const pad = (value: number) => String(value).padStart(2, "0");

async function read<T>(url: string, options?: RequestInit): Promise<T> {
  const response = await fetch(url, options);
  if (!response.ok) throw new Error(await response.text());
  return response.json();
}

async function open() {
  const [bundle, session] = await Promise.all([
    read<AtlasBundle>("/bundle.json"),
    read<{ token: string; can_undo: boolean }>("/session.json"),
  ]);
  const snapshot = bundle.snapshot;
  const capability = bundle.capabilities?.find(c => c.id === capabilityId);
  if (!capability || snapshot?.head !== revision || !bundle.views.some(view => view.id === flow.id) ||
      steps.some(s => !capability.implementation.some(link => link.part === s.part && link.path === s.path) ||
        !bundle.nodes.some(node => node.id === s.part) || !bundle.terms.some(term => term.id === s.term))) {
    throw new Error("This journey needs the prepared Virgil snapshot.");
  }
  const post = <T>(url: string, data: unknown) => read<T>(url, {
    method: "POST", body: JSON.stringify(data),
    headers: { "Content-Type": "application/json", "X-Rosetta-Session": session.token },
  });

  const labels = steps.map(s => s.label);
  const links = steps.map((step, i) => {
    if (!i) return "Proposed entry point · " + capability.name;
    const from = i === 4 ? 2 : i - 1; // Publication branches at Door.
    const edge = bundle.edges.find(e => e.from === steps[from].part && e.to === step.part);
    if (!edge) return "Gap · No link in this Atlas";
    const verb = edge.kind === "calls" ? "calls" : edge.kind + " to";
    return `Atlas model · ${labels[from]} ${verb} ${step.label}`;
  });
  const map = mountMap(get("#plan"), labels, select);
  const peel = get<HTMLInputElement>("#peel");
  const evidence = get<HTMLDetailsElement>("#source");
  const proposal = get<HTMLDetailsElement>("#proposal");
  const url = new URL(location.href);
  let model: ReturnType<typeof mountCutaway> | undefined;
  let index = -1, solid = false, infra = false, expanded = false;
  let request = 0;

  function draw() {
    map(index);
    if (solid) model?.update(index, peel.valueAsNumber / 100);
    get("output").textContent = peel.value + "%";
    url.searchParams.set("view", solid ? "3d" : "2d");
    url.searchParams.set("step", String(index + 1));
    url.searchParams.set("peel", peel.value);
    history.replaceState(null, "", url);
  }

  function mode(is3d: boolean) {
    solid = is3d;
    get("#model").hidden = !solid;
    const hint = get("#hint");
    hint.classList.remove("error");
    hint.textContent = solid ? "Drag to rotate" : "Select any part to explore";
    if (solid && !model) {
      try {
        model = mountCutaway(get("#model"), labels, select);
      } catch {
        get("#model").hidden = true;
        solid = false;
        hint.classList.add("error");
        hint.textContent = "3D unavailable. Continue in 2D.";
      }
    }
    pressed("#flat", !solid);
    pressed("#solid", solid);
    get("#plan").hidden = solid;
    get("#reset").hidden = !solid;
    get("#separation").hidden = !solid;
    draw();
  }

  function select(next: number) {
    index = next;
    const step = steps[index];
    get("#journey").hidden = !step;
    get("#start").hidden = !!step;
    draw();
    if (!step) {
      evidence.open = proposal.open = false;
      get<HTMLDetailsElement>("#definition").open = false;
      return;
    }
    get("aside").scrollTop = 0;
    if (get("#progress").getBoundingClientRect().top < 0) get("#journey").scrollIntoView();
    get("#progress").textContent = `Step ${pad(index + 1)} / ${pad(steps.length)}`;
    get("#title").textContent = step.title;
    get("#summary").textContent = step.summary;
    get("#relationship").textContent = links[index];
    get("#owner").textContent = bundle.nodes.find(n => n.id === step.part)!.label;
    get("#gap").hidden = !step.gap;
    get("#gap").textContent = step.gap ?? "";
    const term = bundle.terms.find(t => t.id === step.term)!;
    get("#term").textContent = `Glossary · ${term.name}`;
    get("#meaning").textContent = term.definition;
    button("#prev").disabled = index === 0;
    button("#next").textContent = index === steps.length - 1 ? "Finish ↗" : "Next step →";
    Array.from(get("#numbers").children).forEach((item, i) => item.setAttribute("aria-current", i === index ? "step" : "false"));
    get("#sources").hidden = !step.infra;
    infra = false;
    if (evidence.open) void inspect();
  }

  // Only the latest request may update the panel when the reader jumps ahead.
  async function inspect() {
    const current = ++request;
    const step = steps[index];
    if (!step || !evidence.open) return;
    const target = (infra && step.infra) || step;
    pressed("#infra", infra);
    pressed("#code", !infra);
    get("#path").textContent = target.path + ":" + target.line;
    const code = get("#excerpt");
    code.textContent = "Checking this snapshot…";
    const expand = button("#expand");
    expand.hidden = true;
    try {
      const { content } = await post<{ content: string }>("/evidence/read", {
        path: target.path, fingerprint: snapshot!.fingerprint,
      });
      if (current !== request) return;
      const line = locate(target, content);
      const rows = content.split("\n");
      const display = () => {
        code.replaceChildren();
        const radius = expanded ? 9 : 2;
        const start = Math.max(1, line - radius);
        const end = Math.min(rows.length, line + radius);
        const indent = Math.min(...rows.slice(start - 1, end).filter(row => row.trim()).map(row => row.search(/\S/)));
        for (let n = start; n <= end; n++) {
          const row = document.createElement(line === n ? "mark" : "span");
          row.textContent = String(n).padStart(4) + "  " + rows[n - 1].slice(indent);
          code.append(row);
        }
        expand.textContent = expanded ? "Less context" : "Show context";
        expand.hidden = false;
      };
      expand.onclick = () => { expanded = !expanded; display(); };
      display();
    } catch (error) {
      if (current === request) code.textContent = String(error);
    }
  }

  function change(action: "preview" | "apply" | "undo") {
    const control = button("#" + action);
    const review = get("#review");
    const edit = {
      schema: "rosetta.curation/v1", base_model_revision: snapshot!.model_revision,
      rationale: correction.rationale,
      changes: [{ kind: "set_capability_purpose", id: capabilityId, value: correction.value }],
    };
    control.onclick = async () => {
      control.disabled = true;
      try {
        const result = await post<{ changes: { after: string }[]; affected_files: string[] }>(
          "/curation/" + action, action === "undo" ? {} : edit,
        );
        if (action === "preview") {
          review.textContent = `Proposed wording · ${result.changes[0].after}\n\n${result.affected_files.join(" · ")}`;
          control.hidden = true;
          button("#apply").hidden = false;
          button("#apply").focus();
        } else {
          url.searchParams.set("review", action);
          location.replace(url);
        }
      } catch (error) {
        review.textContent = String(error);
        control.disabled = false;
      }
    };
  }

  get("#name").textContent = capability.name;
  get("#purpose").textContent = capability.purpose;
  get("#reason").textContent = correction.rationale;
  get("#preview").hidden = capability.purpose === correction.value;
  get("#undo").hidden = !session.can_undo;
  change("preview");
  change("apply");
  change("undo");
  steps.forEach((step, i) => {
    const item = document.createElement("li");
    const start = document.createElement("button");
    start.textContent = step.title;
    start.onclick = () => select(i);
    item.append(start);
    get("#stops").append(item);
    const number = document.createElement("button");
    number.textContent = String(i + 1);
    number.setAttribute("aria-label", step.title);
    number.onclick = () => select(i);
    get("#numbers").append(number);
  });
  get("#pin").textContent = revision.slice(0, 8);
  get("footer").textContent = "Local snapshot · " + snapshot.fingerprint.slice(0, 12);
  get("main").hidden = false;
  get("#loading").hidden = true;
  button("#choose").onclick = () => { select(0); button("#numbers button").focus({ preventScroll: true }); };
  button("#back").onclick = () => { select(-1); button("#choose").focus(); };
  button("#flat").onclick = () => mode(false);
  button("#solid").onclick = () => mode(true);
  button("#reset").onclick = () => { peel.value = "65"; model?.reset(); draw(); };
  peel.oninput = draw;
  button("#prev").onclick = () => select(index - 1);
  button("#next").onclick = () => {
    if (index < steps.length - 1) select(index + 1);
    else button("#back").click();
  };
  evidence.ontoggle = inspect;
  button("#infra").onclick = () => { infra = true; void inspect(); };
  button("#code").onclick = () => { infra = false; void inspect(); };

  const selected = Number(url.searchParams.get("step")) - 1;
  const initial3d = url.searchParams.get("view") === "3d";
  peel.value = url.searchParams.get("peel") ?? "65";
  select(steps[selected] ? selected : -1);
  mode(initial3d);
  if (index >= 0 && url.searchParams.has("review")) {
    proposal.open = true;
    proposal.scrollIntoView({ block: "nearest" });
    get("#review").textContent = session.can_undo ? "Correction applied in the local model." : "Original wording restored.";
    url.searchParams.delete("review");
    draw();
  }
}

open().catch(error => { get("#loading").textContent = String(error); });
