// The details panel (E6.4): what a part is, why it exists, who owns it,
// where it runs, what it talks to, and the evidence, with open-in-editor
// links (infrastructure-as-code first). Stale and proposed reasons are
// marked plainly.
import { clear, h } from "./dom";
import { iconSvg } from "./ink";
import { iconFor } from "./palette";
import { postEdit } from "./live";
import type { Anchor } from "./generated/bundle";
import { type Edge, type Model, type Note, editorLink } from "./model";
import type { State, Store } from "./state";

export class Panel {
  readonly el: HTMLElement;
  private model: Model;
  private readonly store: Store;
  private readonly live: boolean;
  private message = "";

  constructor(model: Model, store: Store, live = false) {
    this.model = model;
    this.store = store;
    this.live = live;
    this.el = h("aside", {
      id: "panel",
      class: "panel",
      tabindex: -1,
      "aria-label": "Details",
    });
    this.update(store.get());
  }

  setModel(m: Model): void {
    this.model = m;
  }

  update(st: State): void {
    // Keep a half-typed edit across live updates.
    if (this.el.contains(document.activeElement) && document.activeElement?.closest("form.edit")) return;
    clear(this.el);
    const id = st.sel ? this.model.resolve(st.sel) : undefined;
    const n = id ? this.model.node(id) : undefined;
    if (!id || !n) {
      this.el.append(
        ...compact(
        h("h2", {}, this.model.bundle.product.name),
        this.model.bundle.product.description ? h("p", {}, this.model.bundle.product.description) : null,
        h("p", { class: "muted" }, "Select a part on the map, in the outline or by search to see what it is, why it exists and what it touches."),
        this.summary(),
        ),
      );
      return;
    }
    const placed = this.model.layout(st.proj).parts.find((p) => p.id === id);
    const arch = placed ? this.model.archLabel(placed.archetype) : n.kind;
    const domain = this.model.bundle.domains.find((d) => d.id === n.domain);
    const hosts = this.model.hosts(id);
    const bone = this.model.bone(id);
    this.el.append(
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
      ),
    );
    const inside = this.model.bundle.graph.nodes.filter((k) => k.parent === id);
    if (inside.length) {
      const ul = h("ul", {});
      for (const k of inside) {
        ul.append(h("li", {}, h("button", { type: "button", class: "link", onclick: () => this.store.set({ sel: k.id }) }, k.name), k.description ? h("span", { class: "muted small" }, ` ${k.description}`) : null));
      }
      this.el.append(h("section", { class: "links" }, h("h3", {}, `Parts inside (${inside.length})`), ul));
    }
    const facts = Object.entries(n.attrs ?? {}).filter(([k]) => !INTERNAL_ATTRS.has(k));
    if (facts.length) {
      this.el.append(h("section", { class: "facts" }, h("h3", {}, "Facts"), dl(facts.map(([k, v]): [string, string] => [k.replace(/_/g, " "), String(v)]))));
    }
    this.el.append(this.notes(id));
    this.el.append(this.vocabulary(id));
    if (this.live) this.el.append(this.edits(id, n.domain ?? null));
    this.el.append(this.links(id, "down", "Depends on"), this.links(id, "up", "Used by"));
    this.el.append(this.evidence(id));
  }

  /** Forms that write to the overlay as proposals (E8.4). */
  private edits(id: string, domain: string | null): HTMLElement {
    const status = h("p", { class: "muted small", role: "status" }, this.message);
    const send = async (edit: Record<string, unknown>, form: HTMLFormElement) => {
      status.textContent = "Writing…";
      try {
        const r = await postEdit(edit);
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
    return h(
      "details",
      { class: "edits" },
      h("summary", {}, "Edit (written to .rosetta/ as proposals)"),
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
    );
  }

  /** The project terms that name or live in this part (E10.4). */
  private vocabulary(id: string): HTMLElement {
    const terms = this.model.bundle.terms.filter((t) => (t.refs ?? []).some((r) => this.model.resolve(r) === id));
    const sec = h("section", { class: "vocabulary" }, h("h3", {}, "Vocabulary"));
    if (!terms.length) {
      sec.append(h("p", { class: "muted small" }, "No project terms name this part."));
      return sec;
    }
    const dl = h("dl", {});
    for (const t of terms) {
      dl.append(
        h("dt", {}, t.term, t.status === "proposed" ? h("span", { class: "badge proposed" }, "proposed") : null),
        h("dd", {}, t.definition, t.avoid?.length ? h("span", { class: "muted small" }, ` Not: ${t.avoid.join(", ")}.`) : null),
      );
    }
    sec.append(dl);
    return sec;
  }

  private summary(): HTMLElement {
    const g = this.model.bundle.graph;
    return dl([
      ["Parts", String(g.nodes.length)],
      ["Connections", String(g.edges.length)],
      ["Domains", String(this.model.bundle.domains.length || "-")],
    ]);
  }

  private notes(id: string): HTMLElement {
    const notes = this.model.notesFor(id);
    const sec = h("section", { class: "notes" }, h("h3", {}, "Why"));
    if (!notes.length) {
      sec.append(h("p", { class: "muted" }, "No reason recorded yet."));
      return sec;
    }
    for (const n of notes) sec.append(this.note(n));
    return sec;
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
    const sec = h("section", { class: "links" }, h("h3", {}, `${title} (${edges.length})`));
    if (!edges.length) return sec;
    const ul = h("ul", {});
    for (const e of edges) {
      const other = dir === "down" ? e.to : e.from;
      const n = this.model.node(other);
      const inferred = (e.provenance ?? []).length > 0 && (e.provenance ?? []).every((p) => p.source === "inferred" || p.source === "agent");
      const conf = inferred ? Math.max(0, ...(e.provenance ?? []).map((p) => p.confidence ?? 0)) : 0;
      ul.append(
        h(
          "li",
          {},
          h("button", { type: "button", class: "link", onclick: () => this.store.set({ sel: other }) }, n?.name ?? other),
          ` ${e.kind.replace(/_/g, " ")}`,
          detail(e) ? h("span", { class: "muted small" }, ` (${detail(e)})`) : null,
          inferred ? h("span", { class: "badge inferred" }, conf ? `inferred ~${conf}%` : "inferred") : null,
        ),
      );
    }
    sec.append(ul);
    return sec;
  }

  private evidence(id: string): HTMLElement {
    const ev = this.model.evidence(id);
    const n = this.model.node(id);
    const sources = [...new Set((n?.provenance ?? []).map((p) => `${p.source}${p.by ? ` (${p.by})` : ""}`))];
    const sec = h(
      "section",
      { class: "evidence" },
      h("h3", {}, "Evidence"),
      sources.length ? h("p", { class: "muted small" }, `From ${sources.join(", ")}`) : null,
    );
    const ul = h("ul", {});
    for (const e of ev.slice(0, 30)) {
      const where = `${e.repo ? `${e.repo}/` : ""}${e.file}${e.line ? `:${e.line}` : ""}`;
      const link = e.repo ? null : editorLink(this.model.bundle, e.file, e.line);
      ul.append(
        h(
          "li",
          {},
          link ? h("a", { href: link }, where) : h("code", {}, where),
          e.anchor ? h("span", { class: "muted small" }, ` ${anchorText(e.anchor)}`) : null,
          e.excerpt ? h("span", { class: "muted small" }, ` ${e.excerpt}`) : null,
        ),
      );
    }
    if (ev.length) sec.append(ul);
    if (ev.length > 30) sec.append(h("p", { class: "muted small" }, `and ${ev.length - 30} more`));
    return sec;
  }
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
