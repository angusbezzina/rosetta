// The details panel (E6.4): what a part is, why it exists, who owns it,
// where it runs, what it talks to, and the evidence, with open-in-editor
// links (infrastructure-as-code first). Stale and proposed reasons are
// marked plainly.
import { X } from "lucide";
import { locationFor } from "./evidence";
import { clear, h } from "./dom";
import { iconSvg } from "./ink";
import { iconFor } from "./palette";
import { postEdit, revision } from "./live";
import type { Anchor, Evidence, Provenance, Resolution } from "./generated/bundle";
import { inventory, layerDetails } from "./inventory";
import { type Edge, type Model, type Note, editorLink } from "./model";
import type { State, Store } from "./state";
import { iconButton, link, section } from "./ui";

export class Panel {
  readonly el: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly live: boolean;
  private message = "";
  /** What update() redraws; the close button above it stays put. */
  private readonly body: HTMLElement;

  constructor(model: Model, store: Store, live = false, onClose?: () => void) {
    this.model = model;
    this.store = store;
    this.live = live;
    this.body = h("div", { class: "panel-body" });
    this.el = h(
      "aside",
      { id: "panel", class: "panel", tabindex: -1, "aria-label": "Details" },
      onClose ? h("div", { class: "panel-close" }, iconButton(X, "Hide details", onClose, "I")) : null,
      this.body,
    );
    this.update(store.get());
  }

  setModel(m: Model): void {
    this.model = m;
    if (this.body.contains(document.activeElement) && document.activeElement?.closest("form.edit")) {
      // Preserve the draft, but do not leave old evidence attached to the new model.
      for (const child of [...this.body.children]) if (!child.classList.contains("edits")) child.remove();
      this.body.prepend(h("p", { role: "status" }, "Atlas changed while editing. Review the updated reference before retrying."));
    }
  }

  update(st: State): void {
    // Keep a half-typed edit across live updates.
    if (this.body.contains(document.activeElement) && document.activeElement?.closest("form.edit")) return;
    clear(this.body);
    const id = st.sel ? this.model.resolve(st.sel) : undefined;
    const n = id ? this.model.node(id) : undefined;
    if (!id || !n) {
      this.body.append(
        ...compact(
        h("h2", {}, this.model.repository.software ? "Repository overview" : this.model.bundle.product.name),
        this.model.bundle.product.description ? h("p", {}, this.model.bundle.product.description) : null,
        !this.model.repository.software && h("p", { class: "muted" }, "Select a part on the map, in the outline or by search to see what it is, why it exists and what it touches."),
        inventory(this.model, this.store) ?? this.summary(),
        ),
      );
      return;
    }
    const placed = this.model.layout(st.proj).parts.find((p) => p.id === id);
    const arch = placed ? this.model.archLabel(placed.archetype) : n.kind;
    const domain = this.model.bundle.domains.find((d) => d.id === n.domain);
    const hosts = this.model.hosts(id);
    const bone = this.model.bone(id);
    this.body.append(
      ...compact(
      h("h2", {}, placed ? iconSvg(iconFor(n.kind, placed.archetype), 22) : null, n.name),
      h(
        "p",
        { class: "meta" },
        h("code", {}, id),
        " · ",
        arch,
        n.stub ? " · defined in another repo" : null,
      ),
      n.description ? h("p", {}, n.description) : null,
      dl([
        ["Inside", n.parent ? (this.model.node(n.parent)?.name ?? n.parent) : null],
        ["Domain", this.model.domainName(n.domain)],
        ["Owners", domain?.owners?.join(", ") || null],
        ["Runs on", where(hosts.filter((e) => e.axis !== "channel"))],
        ["Released on", where(hosts.filter((e) => e.axis === "channel"))],
        ["Repo", n.repo ?? null],
        ["Drawn as", bone ? `a bar between its joints, not its true outline${bone.mesh ? `: its shape is a mesh (${bone.mesh}), which Rosetta does not open` : ": the source gives it no shape"}` : null],
      ]),
      layerDetails(this.model, st, id),
      ),
    );
    this.body.append(this.notes(id));
    this.body.append(this.links(id, "down", "Depends on"), this.links(id, "up", "Used by"));
    const inside = this.model.bundle.graph.nodes.filter((k) => k.parent === id);
    if (inside.length) {
      const ul = h("ul", {});
      for (const k of inside) {
        ul.append(h("li", {}, link(k.name, () => this.store.set({ sel: k.id })), k.description ? h("span", { class: "muted small" }, ` ${k.description}`) : null));
      }
      this.body.append(section("inside", "Parts inside", [ul], { cls: "links", count: inside.length }));
    }
    const voc = this.vocabulary(id);
    if (voc) this.body.append(voc);
    const facts = Object.entries(n.attrs ?? {}).filter(([k]) => !INTERNAL_ATTRS.has(k));
    if (facts.length) {
      this.body.append(section("facts", "Facts", [dl(facts.map(([k, v]): [string, string] => [k.replace(/_/g, " "), String(v)]))], { open: false, cls: "facts" }));
    }
    this.body.append(this.evidence(id));
    if (this.live) this.body.append(this.edits(id, n.domain ?? null));
  }

  /** Forms that write to the overlay as proposals (E8.4). */
  private edits(id: string, domain: string | null): HTMLElement {
    const rev = revision(this.model.bundle);
    const status = h("p", { class: "muted small", role: "status" }, this.message);
    const send = async (edit: Record<string, unknown>, form: HTMLFormElement) => {
      status.textContent = "Writing…";
      try {
        const r = await postEdit(edit, rev);
        this.message = `Proposed in ${r.files.join(", ")}. Review it in a pull request (rosetta atlas propose).`;
        form.reset();
        (document.activeElement as HTMLElement | null)?.blur();
        status.textContent = this.message;
      } catch (e) {
        status.textContent = String(e instanceof Error ? e.message : e);
      }
    };
    const form = (label: string, fields: HTMLElement[], submit: string, make: (f: FormData) => Record<string, unknown>) => {
      const f = h("form", { class: "edit", "aria-label": label }, ...fields, h("button", { type: "submit", class: "icon-btn" }, submit));
      f.addEventListener("submit", (ev) => {
        ev.preventDefault();
        void send(make(new FormData(f)), f);
      });
      return f;
    };
    const field = (name: string, label: string, el: HTMLElement) => {
      el.setAttribute("name", name);
      el.setAttribute("id", `edit-${name}`);
      return h("label", { class: "field", for: `edit-${name}` }, h("span", {}, label), el);
    };
    const domains = h("datalist", { id: "edit-domains" });
    for (const d of this.model.bundle.domains) domains.append(h("option", { value: d.id }, d.name));
    const str = (f: FormData, k: string) => String(f.get(k) ?? "").trim();
    return section(
      "edit",
      "Propose a change",
      [
      h("p", { class: "muted small" }, "Written to .rosetta/ as proposals, for review in a pull request."),
      form("Add a why", [field("why", "Why it exists", h("textarea", { rows: 2, required: true }))], "Propose why", (f) => ({ op: "why", part: id, text: str(f, "why") })),
      form(
        "Record a decision",
        [field("title", "Decision", h("input", { type: "text", required: true })), field("text", "Because", h("textarea", { rows: 2, required: true }))],
        "Propose decision",
        (f) => ({ op: "decision", parts: [id], title: str(f, "title"), text: str(f, "text") }),
      ),
      form("Move to a domain", [field("domain", "Domain", h("input", { type: "text", list: "edit-domains", value: domain ?? "", required: true })), domains], "Move", (f) => ({ op: "domain", part: id, domain: str(f, "domain") })),
      domain
        ? form("Rename the domain", [field("name", "Domain name", h("input", { type: "text", value: this.model.domainName(domain), required: true }))], "Rename", (f) => ({ op: "domain_name", domain, name: str(f, "name") }))
        : null,
      form(
        "Guard this part",
        [field("btext", "Only these may reach it, because", h("input", { type: "text", required: true })), field("except", "Allowed parts (IDs, comma-separated)", h("input", { type: "text" }))],
        "Add boundary",
        (f) => ({
          op: "boundary",
          id: `${id.replace(/^[a-z]+:/, "")}-guard`,
          text: str(f, "btext"),
          from: "*",
          to: id,
          except: str(f, "except")
            .split(",")
            .map((x) => x.trim())
            .filter(Boolean),
        }),
      ),
      status,
      ],
      { open: false, cls: "edits" },
    );
  }

  /** The project terms that name or live in this part (E10.4). */
  private vocabulary(id: string): HTMLElement | null {
    const terms = this.model.bundle.terms.filter((t) => (t.refs ?? []).some((r) => this.model.resolve(r) === id));
    if (!terms.length) return null;
    const dl = h("dl", {});
    for (const t of terms) {
      dl.append(
        h("dt", {}, t.term, t.status === "proposed" ? h("span", { class: "badge proposed" }, "proposed") : null),
        h("dd", {}, t.definition, t.avoid?.length ? h("span", { class: "muted small" }, ` Not: ${t.avoid.join(", ")}.`) : null),
      );
    }
    return section("vocabulary", "Vocabulary", [dl], { cls: "vocabulary", count: terms.length });
  }

  private summary(): HTMLElement {
    const g = this.model.bundle.graph;
    return dl([
      ["Parts", String(g.nodes.length)],
      ["Connections", String(g.edges.length)],
      ["Domains", this.model.bundle.domains.length ? String(this.model.bundle.domains.length) : null],
    ]);
  }

  private notes(id: string): HTMLElement {
    const notes = this.model.notesFor(id);
    return section("why", "Why", notes.length ? notes.map((n) => this.note(n)) : [h("p", { class: "muted" }, "No reason recorded yet.")], { cls: "notes" });
  }

  private note(n: Note): HTMLElement {
    const badges: HTMLElement[] = [];
    if (n.status === "proposed") badges.push(h("span", { class: "badge proposed" }, n.author === "agent" ? "proposed by an agent" : "proposed"));
    if (n.state === "superseded") badges.push(h("span", { class: "badge superseded" }, "superseded"));
    if (n.stale?.length) badges.push(h("span", { class: "badge stale", title: n.stale.join("; ") }, "may be stale"));
    const kind = n.kind === "why" ? "Why" : n.kind === "decision" ? "Decision" : "Hosting";
    const link = editorLink(this.model.bundle, n.file, n.line);
    const where = `${n.file}:${n.line}`;
    return h(
      "article",
      { class: `note note-${n.kind}${n.status === "proposed" ? " is-proposed" : ""}${n.stale?.length ? " is-stale" : ""}` },
      h("header", {}, h("strong", {}, n.title ? `${kind}: ${n.title}` : n.host ? `${kind} (${n.host})` : kind), ...badges),
      h("p", {}, n.text),
      n.stale?.length ? h("p", { class: "stale-why" }, `May be stale: ${n.stale.join("; ")}.`) : null,
      h(
        "p",
        { class: "muted small" },
        `${n.by}, ${n.date}`,
        n.reviewed ? `, reviewed ${n.reviewed}` : "",
        n.approved_by ? `, approved by ${n.approved_by}` : "",
        " · ",
        link ? h("a", { href: link }, where) : h("code", {}, where),
      ),
    );
  }

  private links(id: string, dir: "up" | "down", title: string): HTMLElement {
    const edges = this.model.flows(id, dir);
    if (!edges.length) return section(dir, title, [h("p", { class: "muted small" }, dir === "down" ? "Nothing it depends on is recorded." : "Nothing recorded uses it.")], { cls: "links", count: 0 });
    const ul = h("ul", {});
    for (const e of edges) {
      const other = dir === "down" ? e.to : e.from;
      const n = this.model.node(other);
      const inferred = (e.provenance ?? []).length > 0 && (e.provenance ?? []).every((p) => p.source === "inferred" || p.source === "agent");
      const conf = inferred ? Math.max(0, ...(e.provenance ?? []).map((p) => p.confidence ?? 0)) : 0;
      const verb = e.kind.replace(/_/g, " ");
      const name = link(n?.name ?? other, () => this.store.set({ sel: other }));
      // Read from the selected part: it "calls cart"; "frontend calls" it.
      ul.append(
        h(
          "li",
          {},
          ...(dir === "down" ? [`${verb} `, name] : [name, ` ${verb}`]),
          detail(e) ? h("span", { class: "muted small" }, ` (${detail(e)})`) : null,
          inferred ? h("span", { class: "badge inferred" }, conf ? `inferred ~${conf}%` : "inferred") : null,
          this.edgeEvidence(e),
        ),
      );
    }
    return section(dir, title, [ul], { cls: "links", count: edges.length });
  }

  private reference(e: Evidence, p: Pick<Provenance, "by"> & { source: string }): HTMLElement {
    const b = this.model.bundle;
    const loc = locationFor(b, e);
    const line = loc?.actual ?? e.line;
    const end = e.end_line && line === e.line && e.end_line !== line ? `–${e.end_line}` : "";
    const where = `${e.repo ? `${e.repo}/` : ""}${e.file}${line ? `:${line}${end}` : ""}`;
    const valid = loc ? ["located", "moved", "range_only"].includes(loc.status) : !b.source?.locations;
    const unsafePath = /(^[\\/]|(^|[\\/])\.\.([\\/]|$)|:)/.test(e.file);
    const href = unsafePath || !valid || e.repo || b.redacted ? null : editorLink(b, e.file, line);
    const status = b.redacted ? "Source details redacted" : loc ? RESOLUTION[loc.status] : "Recorded reference";
    const preview = b.redacted ? null : loc ? loc.declaration : b.source?.locations ? null : e.excerpt;
    return h("li", {},
      href ? h("a", { href }, where) : h("code", {}, where),
      e.anchor && !b.redacted ? h("span", { class: "muted small" }, ` ${anchorText(e.anchor)}`) : null,
      h("div", { class: "muted small" }, basis(p), " · ", status,
        loc?.status === "moved" ? ` from line ${e.line}` : "",
        loc?.revision ? ` · file ${loc.revision}` : ""),
      preview ? h("code", {}, preview) : null,
    );
  }

  private edgeEvidence(edge: Edge): HTMLElement {
    const refs = (edge.provenance ?? []).flatMap((p) => (p.evidence ?? []).map((e) => ({ e, p })));
    const claims = (edge.provenance ?? []).map(basis);
    if (!refs.length) return h("div", { class: "muted small" }, ...[...new Set(claims)].map((v) => v + " · "), "No supporting reference");
    const body = h("ul", { hidden: true });
    const toggle = link("Show sources", () => {
      if (!body.childElementCount) for (const { e, p } of refs) body.append(this.reference(e, p));
      body.hidden = !body.hidden;
      const button = toggle.querySelector("button")!;
      button.textContent = body.hidden ? "Show sources" : "Hide sources";
      button.setAttribute("aria-expanded", String(!body.hidden));
    }, { "aria-expanded": "false" });
    return h("div", { class: "small edge-evidence" }, toggle, body);
  }

  private evidence(id: string): HTMLElement {
    const ev = this.model.evidence(id);
    const b = this.model.bundle;
    const sources = [...new Set((this.model.node(id)?.provenance ?? []).map(basis))];
    const rev = revision(b);
    const from = h("p", { class: "muted small" }, sources.join(", ") || "Unknown source",
      rev !== undefined ? ` · Live revision ${rev}` : b.redacted ? " · Redacted" : " · Snapshot");
    const ul = h("ul", {});
    for (const e of ev) ul.append(this.reference(e, e));
    return section("evidence", "Evidence", [from, ev.length ? ul : h("p", { class: "muted" }, "No supporting reference.")], { open: false, cls: "evidence", count: ev.length });
  }
}

const RESOLUTION: Record<Resolution, string> = {
  located: "Declaration located", moved: "Declaration moved", range_only: "Location only · symbol unverified",
  multiple: "Multiple declarations · review required", missing: "File missing", stale: "Stale reference", withheld: "Source withheld",
};

function basis(p: { source: string; by?: string | null }): string {
  const source = p.source === "agent" ? "Agent proposal" : p.source === "observed" ? "Observed at runtime" : p.source;
  return p.by ? `${source} (${p.by})` : source;
}

function dl(rows: [string, string | null][]): HTMLElement {
  const el = h("dl", {});
  for (const [k, v] of rows) {
    if (!v) continue;
    el.append(h("dt", {}, k), h("dd", {}, v));
  }
  return el;
}

function compact(...items: (Node | null | undefined | false)[]): Node[] {
  return items.filter((x): x is Node => !!x);
}

/** Environments as one line, or null when there are none. */
function where(envs: { name: string; account?: string | null; region?: string | null }[]): string | null {
  return envs.map((e) => [e.name, e.account, e.region].filter(Boolean).join(" · ")).join("; ") || null;
}

/** Attributes that record how Rosetta worked, not facts about the part. */
const INTERNAL_ATTRS: ReadonlySet<string> = new Set(["domain_from"]);

/** A connection's label and attributes, as one short phrase. */
function detail(e: Edge): string {
  const attrs = Object.entries(e.attrs ?? {}).map(([k, v]) => `${k.replace(/_/g, " ")} ${String(v)}`);
  return [e.label, ...attrs].filter(Boolean).join(", ");
}

/** An evidence anchor as a person reads it. */
function anchorText(a: Anchor): string {
  return [a.path, a.heading ? `§ ${a.heading}` : null, a.id ? `#${a.id}` : null, a.page ? `page ${a.page}` : null].filter(Boolean).join(", ");
}
