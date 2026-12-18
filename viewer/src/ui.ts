// The viewer's controls, built from ui-sdk's web components: tabs, popovers,
// segmented choices, radios, checkboxes, toggles, tooltips and collapsible
// sections. ui-sdk gives the keyboard, focus and ARIA; styles.css gives the look.
import "@ui-sdk/web/button";
import "@ui-sdk/web/checkbox";
import "@ui-sdk/web/collapsible";
import "@ui-sdk/web/popover";
import "@ui-sdk/web/radio";
import "@ui-sdk/web/segmented-control";
import "@ui-sdk/web/tabs";
import "@ui-sdk/web/toggle";
import "@ui-sdk/web/tooltip";
import { Check, ChevronDown, type IconNode } from "lucide";
import { h } from "./dom";
import { iconSvg } from "./ink";

type Child = Node | string | null | undefined | false;

function el(tag: string, attrs: Record<string, string | boolean | null | undefined> = {}, ...children: Child[]): HTMLElement {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === null || v === undefined || v === false) continue;
    e.setAttribute(k, v === true ? "" : v);
  }
  for (const c of children) if (c) e.append(c);
  return e;
}

/** What a ui-sdk change event carries. */
interface Change<T> {
  value: T;
}

function onChange<T>(target: HTMLElement, name: string, fn: (value: T) => void): void {
  target.addEventListener(name, (ev) => fn((ev as CustomEvent<Change<T>>).detail.value));
}

/** A button that runs an action. */
export function button(label: Child[] | string, onclick: () => void, attrs: Record<string, string | boolean | null | undefined> = {}): HTMLElement {
  const b = h("button", { type: "button", ...attrs, onclick }, ...(typeof label === "string" ? [label] : label));
  return el("ui-button", {}, b);
}

/** A link-styled button, for a part's name in running text. */
export function link(label: string, onclick: () => void, attrs: Record<string, string> = {}): HTMLElement {
  return button(label, onclick, { class: "link", ...attrs });
}

/** A hint that names an icon-only control, or adds its shortcut. */
export function hinted(trigger: HTMLElement, hint: string, shortcut?: string, side = "bottom"): HTMLElement {
  return el(
    "ui-tooltip",
    {},
    el("ui-tooltip-trigger", {}, trigger),
    el("ui-tooltip-content", { side, class: "tip" }, hint, shortcut ? el("ui-tooltip-shortcut", { class: "kbd" }, shortcut) : null),
  );
}

/** An icon-only button with its name as a hint. */
export function iconButton(icon: IconNode, name: string, onclick: () => void, shortcut?: string): HTMLElement {
  // The tooltip's trigger is the one part that binds the button.
  return hinted(h("button", { type: "button", class: "btn btn-icon", "aria-label": name, onclick }, iconSvg(icon, 18)), name, shortcut);
}

export interface Toggle {
  el: HTMLElement;
  set(pressed: boolean): void;
}

/** A button that stays pressed while something is shown. */
export function toggle(icon: IconNode, name: string, pressed: boolean, onPress: (pressed: boolean) => void, shortcut?: string): Toggle {
  const b = h("button", { class: "btn", "aria-keyshortcuts": shortcut?.toLowerCase() }, el("ui-toggle-icon", {}, iconSvg(icon, 16)), h("span", { class: "btn-words" }, name), shortcut ? h("span", { class: "kbd", "aria-hidden": "true" }, shortcut) : null);
  const t = el("ui-toggle", { pressed }, b) as HTMLElement & { pressed: boolean };
  onChange<boolean>(t, "pressedchange", onPress);
  return {
    el: t,
    set: (p) => {
      if (t.pressed !== p) t.pressed = p;
    },
  };
}

export interface Choice<T extends string> {
  el: HTMLElement;
  set(value: T): void;
}

function labelled(label: string, control: HTMLElement, cls: string, note?: string): HTMLElement {
  const id = `c-${label.toLowerCase().replace(/[^a-z0-9]+/g, "-")}`;
  control.setAttribute("aria-labelledby", id);
  if (note) control.setAttribute("aria-describedby", `${id}-note`);
  return h("div", { class: cls }, h("span", { class: "choice-label", id }, label), control, note ? h("span", { class: "choice-note muted small", id: `${id}-note` }, note) : null);
}

/** One of a few options, all in sight, in a row. */
export function segmented<T extends string>(label: string, options: readonly (readonly [T, string])[], value: T, pick: (value: T) => void, cls = "choice", note?: string): Choice<T> {
  const c = el("ui-segmented-control", { value }, el("ui-segmented-control-indicator")) as HTMLElement & { value: string | null };
  for (const [v, l] of options) c.append(el("ui-segmented-control-item", { value: v }, l));
  onChange<T | null>(c, "valuechange", (v) => v && pick(v));
  return {
    el: labelled(label, c, cls, note),
    set: (v) => {
      if (c.value !== v) c.value = v;
    },
  };
}

/** One of a list of options, one per line. */
export function radios<T extends string>(label: string, options: readonly (readonly [T, string])[], value: T, pick: (value: T) => void): Choice<T> & { fill(options: readonly (readonly [T, string])[]): void } {
  const g = el("ui-radio-group", { value }) as HTMLElement & { value: string | null };
  const fill = (opts: readonly (readonly [T, string])[]) => {
    g.replaceChildren(...opts.map(([v, l]) => h("label", { class: "radio" }, el("ui-radio", { value: v }, el("ui-radio-indicator")), l)));
  };
  fill(options);
  onChange<T | null>(g, "valuechange", (v) => v !== null && pick(v));
  return {
    el: labelled(label, g, "choice choice-list"),
    fill,
    set: (v) => {
      if (g.value !== v) g.value = v;
    },
  };
}

/** A box that is ticked or not, with its text. */
export function checkbox(label: Child[], checked: boolean, onCheck: (checked: boolean) => void, id?: string): HTMLElement {
  const box = el("ui-checkbox", { id, checked }, el("ui-checkbox-indicator", { "aria-hidden": "true" }, iconSvg(Check, 12)));
  onChange<boolean>(box, "checkedchange", onCheck);
  return h("label", { class: "check" }, box, h("span", {}, ...label));
}

export interface Popover {
  el: HTMLElement;
  /** What the popover holds; fill it and refill it freely. */
  body: HTMLElement;
  close(): void;
  /** Change the trigger's words, such as a count. */
  label(text: string): void;
}

/** A button that opens a small sheet beside it. */
export function popover(name: string, icon: IconNode | null, cls = ""): Popover {
  const words = h("span", { class: "btn-words" }, name);
  const trigger = h("button", { class: "btn" }, icon ? iconSvg(icon, 16) : null, words, iconSvg(ChevronDown, 14));
  const body = h("div", { class: `sheet-body ${cls}`.trim() });
  const root = el(
    "ui-popover",
    { class: "menu" },
    el("ui-popover-trigger", {}, trigger),
    el("ui-popover-content", { class: "sheet", align: "end" }, el("ui-popover-title", { class: "sheet-title" }, name), body),
  ) as HTMLElement & { open: boolean };
  return {
    el: root,
    body,
    close: () => {
      root.open = false;
    },
    label: (text) => {
      words.textContent = text;
    },
  };
}

const OPEN_KEY = "rosetta.sections";
const sections = new Map<string, boolean>(readSections());

function readSections(): [string, boolean][] {
  try {
    return Object.entries(JSON.parse(localStorage.getItem(OPEN_KEY) ?? "{}") as Record<string, boolean>);
  } catch {
    return [];
  }
}

/**
 * A titled section that folds away. It remembers whether the reader left it
 * open, by `key`, so the choice holds from one part to the next.
 */
export function section(key: string, title: string, body: Child[], opts: { open?: boolean; cls?: string; count?: number } = {}): HTMLElement {
  const open = sections.get(key) ?? opts.open ?? true;
  const trigger = h("button", { class: "fold" }, h("span", {}, title, opts.count === undefined ? null : h("span", { class: "count" }, ` ${opts.count}`)), iconSvg(ChevronDown, 14));
  const c = el(
    "ui-collapsible",
    { class: `fold-section ${opts.cls ?? ""}`.trim(), "default-open": open },
    h("h3", {}, el("ui-collapsible-trigger", {}, trigger)),
    el("ui-collapsible-panel", { hidden: !open, "keep-mounted": true }, ...body),
  );
  onChange<boolean>(c, "openchange", (v) => {
    sections.set(key, v);
    try {
      localStorage.setItem(OPEN_KEY, JSON.stringify(Object.fromEntries(sections)));
    } catch {
      /* storage may be off */
    }
  });
  return c;
}

export interface Tabs<T extends string> {
  /** The root: the tab list and every panel must sit inside it. */
  root: HTMLElement;
  list: HTMLElement;
  panel(value: T): HTMLElement;
  tab(value: T): HTMLButtonElement;
  set(value: T): void;
}

/** Tabs and the panel each one shows. */
export function tabs<T extends string>(name: string, items: readonly (readonly [T, string])[], value: T, pick: (value: T) => void): Tabs<T> {
  const root = el("ui-tabs", { value }) as HTMLElement & { value: string | null };
  const list = el("ui-tabs-list", { "aria-label": name, class: "tabs" });
  const buttons = new Map<T, HTMLButtonElement>();
  const panels = new Map<T, HTMLElement>();
  for (const [v, l] of items) {
    const b = h("button", { type: "button", id: `tab-${v}` }, l);
    buttons.set(v, b);
    list.append(el("ui-tabs-tab", { value: v }, b));
    panels.set(v, el("ui-tabs-panel", { value: v, class: "view", "keep-mounted": true }));
  }
  onChange<T | null>(root, "valuechange", (v) => v && pick(v));
  return {
    root,
    list,
    panel: (v) => panels.get(v) as HTMLElement,
    tab: (v) => buttons.get(v) as HTMLButtonElement,
    set: (v) => {
      if (root.value !== v) root.value = v;
    },
  };
}
