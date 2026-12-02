// The details panel (E6.4): what a part is, why it exists, who owns it,
// where it runs, what it talks to, and the evidence, with open-in-editor
// links (infrastructure-as-code first). Stale and proposed reasons are
// marked plainly.
import { clear, h } from "./dom";
import { type Model, type Note, editorLink } from "./model";
import { ARCH_LABEL } from "./palette";
import type { State, Store } from "./state";

export class Panel {
  readonly el: HTMLElement;
  private readonly model: Model;
  private readonly store: Store;

  constructor(model: Model, store: Store) {
    this.model = model;
    this.store = store;
    this.el = h("aside", {
      id: "panel",
      class: "panel",
      tabindex: -1,
      "aria-label": "Details",
    });
    this.update(store.get());
  }

  update(st: State): void {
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
    const arch = placed ? ARCH_LABEL[placed.archetype] : n.kind;
    const domain = this.model.bundle.domains.find((d) => d.id === n.domain);
    const hosts = this.model.hosts(id);
    this.el.append(
      ...compact(
      h("h2", {}, n.name),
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
        ["Domain", this.model.domainName(n.domain)],
        ["Owners", domain?.owners?.join(", ") || null],
        ["Runs on", hosts.map((e) => [e.name, e.account, e.region].filter(Boolean).join(" · ")).join("; ") || null],
        ["Repo", n.repo ?? null],
      ]),
      ),
    );
    this.el.append(this.notes(id));
    this.el.append(this.links(id, "down", "Depends on"), this.links(id, "up", "Used by"));
    this.el.append(this.evidence(id));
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
          ` ${e.kind}`,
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
