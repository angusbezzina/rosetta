import { h, s } from "../dom";
import { landmarkLabel, type Landmark, type Plan, type Shape } from "./plan";

// Small field drawings on a common 140 × 108 sheet. Only this constant
// artwork is parsed as SVG. Repository labels go through text nodes.
const drawings: Record<Shape, string> = {
  desktop: `<path fill="#88989e" d="M-11 18h22l3 13h-28z"/><path d="M-24 33h48"/>
   <rect x="-58" y="-41" width="116" height="65" rx="6" fill="#273d4b"/>
   <rect x="-52" y="-35" width="104" height="53" rx="2" fill="#fffdf6"/>
   <path fill="#307975" d="M-51-34h23v51h-23z"/><path stroke="#cef1d9" d="M-46-26h12m-12 6h8m-8 6h10"/>
   <rect x="-20" y="-28" width="34" height="10" rx="4" fill="#cfdbd9" stroke="none"/>
   <rect x="4" y="-13" width="40" height="10" rx="4" fill="#31877e" stroke="none"/>
   <path d="M-18 8h39"/><circle cx="38" cy="8" r="7" fill="#e44c2b" stroke="none"/><path stroke="#fff" d="M35 8h6m-3-3 3 3-3 3"/>
   <path d="M-36 36h72l6 7h-84z" fill="#fff"/><path d="M-28 39h56" stroke-dasharray="2 4"/>`,
  processor: `<rect x="-50" y="-37" width="100" height="74" rx="7" fill="#2b817a"/>
   <path d="M-45-20h15m-15 40h15m60-40h15M30 20h15M-45 0h12m66 0h12" stroke="#b0e4cb"/>
   <path stroke="#e9c58a" stroke-width="7" stroke-dasharray="4 4" d="M-26-27h54m-54 54h54M-32-18v39m64-39v39"/>
   <rect x="-30" y="-24" width="60" height="48" rx="4" fill="#84979e"/>
   <rect x="-24" y="-18" width="48" height="36" rx="2" fill="#243846"/>
   <path d="M-10 -8v16M0-8v16M10-8v16" stroke="#7edaca" stroke-width="5"/>`,
  gateway: `<path fill="#294251" d="M-41 35v-69h82v69H19v-52h-38v52z"/>
   <path fill="#fffdf6" d="M-44-39h88v15h-88z"/>
   <path stroke="#73d9be" stroke-width="4" d="M-21 30v-45m42 45v-45"/>
   <path stroke="#95a7a7" d="M-36 6h8m-8 6h8m-8 6h8M28 6h8m-8 6h8m-8 6h8"/>
   <path stroke="#2b817a" stroke-width="4" d="M-8-32H8"/><path fill="#81969d" d="M-46 30h92v9h-92z"/>
   <path fill="#fffdf6" d="M-12-3h24v17h-24z"/><path stroke-width="1.5" d="M-12-3 0 6 12-3"/>`,
  database: `${[8, -12, -32].map(y => `<g transform="translate(0 ${y})">
      <path d="M-40 0v22a40 10 0 0 0 80 0V0z" fill="#304b59"/>
      <ellipse rx="40" ry="10" fill="#fffdf6"/><path d="M-35 7v16" stroke="#76979a" stroke-width="4"/>
      <path d="M12 16h13" stroke="#83dfc9" stroke-dasharray="2 4" stroke-width="3"/>
    </g>`).join("")}`,
  radio: `<path fill="#d3dcd7" d="M-20 38 0-27l20 65z"/><path d="m-12 14 30 23m-6-23-30 23M-10 13h20M-27 38h54"/>
   <path d="M-23 5a33 33 0 0 1 0-46M23 5a33 33 0 0 0 0-46M-14-4a20 20 0 0 1 0-28M14-4a20 20 0 0 0 0-28" stroke="#29847b" stroke-width="5"/>
   <circle cy="-18" r="8" fill="#e44c2b"/><rect x="-23" y="31" width="46" height="10" rx="2" fill="#283c47"/>`,
  phone: `<rect x="-26" y="-46" width="52" height="92" rx="9" fill="#273d4b"/>
   <rect x="-22" y="-42" width="44" height="84" rx="6" fill="#fffdf6"/>
   <path d="M-20-36q0-4 4-4h32q4 0 4 4v12h-40z" fill="#307975" stroke="none"/>
   <path d="M-7-40H7m-16 78H9" stroke-width="3"/>
   <circle cx="-13" cy="-31" r="4" fill="#b6e5d3" stroke="none"/>
   <path d="M-4-31h17" stroke="#fffdf6"/>
   <rect x="-17" y="-18" width="26" height="10" rx="5" fill="#cfdbd9" stroke="none"/>
   <rect x="-12" y="-4" width="29" height="10" rx="5" fill="#31877e" stroke="none"/>
   <path d="M-15 22H2"/><circle cx="12" cy="22" r="6" fill="#e44c2b" stroke="none"/><path d="M12 25v-6l-3 3m3-3 3 3" stroke="#fff"/> `,
  browser: `<rect x="-56" y="-38" width="112" height="77" rx="6" fill="#fffdf6"/>
   <path fill="#304b59" d="M-56-22v-10q0-6 6-6H50q6 0 6 6v10z"/>
   <path d="M-48-30h14" stroke="#83dfc9" stroke-width="4" stroke-dasharray="1 6"/>
   <path d="M-21-30h64" stroke="#fffdf6" stroke-width="5"/>
   <rect x="-47" y="-13" width="39" height="43" rx="2" fill="#307975"/>
   <path d="M-40-4h23m-23 7h15m-15 7h19" stroke="#b6e5d3"/>
   <path d="M2-9h40M2 0h24M2 9h34"/><rect x="1" y="18" width="26" height="10" rx="3" fill="#e44c2b" stroke="none"/>`,
  extension: `<rect x="-53" y="-36" width="91" height="65" rx="6" fill="#fffdf6"/>
   <path fill="#304b59" d="M-53-21v-9q0-6 6-6h79q6 0 6 6v9z"/>
   <path d="M-44-28h14" stroke="#83dfc9" stroke-width="4" stroke-dasharray="1 6"/>
   <path d="M-43-9h32m-32 8h23m-23 8h29m-29 8h20" stroke="#8b999d" stroke-width="3"/>
   <path fill="#2b817a" d="M-6 34V17c12 6 15-15 1-11V-9h16c-6-18 23-18 17 0h15V6c17-5 17 18 0 13v15H26c6-15-21-15-15 0z"/>
   <path stroke="#e5fff6" d="m13 10 5 5 10-11" stroke-width="3"/><circle cx="45" cy="-16" r="6" fill="#e44c2b"/>`,
  terminal: `<rect x="-53" y="-36" width="106" height="73" rx="6" fill="#273d4b"/>
   <path d="M-53-20v-10q0-6 6-6h94q6 0 6 6v10z" fill="#fffdf6"/>
   <path d="M-44-28h14" stroke-dasharray="1 6" stroke-width="4" stroke="#2b817a"/>
   <path d="m-39-8 9 7-9 7m18-7H9m-47 18h20" stroke="#83dfc9" stroke-width="4"/>
   <path d="M20-1h17" stroke="#fffdf6" stroke-width="4"/>
   <path d="M-8 17h9" stroke="#f06d49" stroke-width="5"/>`,
  cloud: `<path d="M-37 24a20 20 0 1 1 1-40 29 29 0 0 1 55-5 16 16 0 0 1 24 9 19 19 0 0 1-4 36z" fill="#fffdf6"/>
   <path d="M-27-13q6-18 22-15" stroke="#afc6c5" stroke-width="4"/>
   <path d="M0 8v24m-28 3V8h56v27" stroke="#2b817a" stroke-width="4"/>
   <rect x="-12" y="-7" width="24" height="23" rx="3" fill="#2b817a"/>
   <path d="m-6 5 4 4 8-10" stroke="#f8fbf4" stroke-width="3"/>
   <circle cy="35" cx="-28" r="6" fill="#304b59"/><circle cy="35" cx="28" r="6" fill="#304b59"/><circle cy="35" r="6" fill="#e44c2b"/>`,
  worker: `${[-36,-10,16].map((y) => `<g transform="translate(0 ${y})">
    <rect x="-45" width="90" height="22" rx="4" fill="#304b59"/>
    <path d="M-35 11h30" stroke="#9bd8c9" stroke-width="7" stroke-dasharray="1 6"/>
    <circle cx="34" cy="11" r="4" fill="#83dfc9"/><path d="M12 11h8" stroke="#fffdf6"/>
   </g>`).join("")}<circle cx="32" cy="23" r="20" fill="#fffdf6"/>
   <path d="M32 9v14l9 4" stroke-width="4" stroke="#2b817a"/><circle cx="32" cy="23" r="3" fill="#e44c2b"/>`,
  files: `<path fill="#304b59" d="M-49 32v-60q0-4 4-4h29l9 9h50q4 0 4 4v51z"/>
   <path fill="#d4deda" d="M-33-14v-11H25l10 10v16h-68z"/>
   <path fill="#fffdf6" d="M-25 0v-39h44l10 10V0zM19-39v10h10"/>
   <path d="M-15-28H8m-23 8h34" stroke="#85999d" stroke-width="3"/>
   <path fill="#2b817a" d="M-47 36q-3 0-3-3l-6-45H56l-7 45q0 3-3 3z"/>
   <rect x="-16" y="-3" width="32" height="13" rx="3" fill="#fffdf6"/><path d="M-9 3H9"/>`,
  person: `<path d="M-42 39Q-41 7 0 6q41 0 42 33z" fill="#2b817a"/>
   <path d="m-10 4 10 16L10 4" fill="#fffdf6"/>
   <path d="M-26 39V28m52 11V28M0 21v18"/>
   <circle cy="-16" r="23" fill="#f0cfac"/>
   <path fill="#304b59" d="M-23-12q-5-32 23-31 27 0 23 30-11-8-13-16-14 13-33 17z"/>
   <path d="M-9-11v2m18-2v2M-4-3q4 3 8 0"/>`,
};

interface Slot {
  x: number;
  y: number;
  width: number;
  row: number;
}

/** Balanced rows without the orphaned last item of a fixed-width grid. */
function rows(count: number, columns: number): number[] {
  const result: number[] = [];
  for (let left = count; left > 0;) {
    const row = Math.ceil(left / Math.ceil(left / columns));
    result.push(row);
    left -= row;
  }
  return result;
}

function arrangement(plan: Plan, width: number) {
  const numbered = plan.nodes.every((p) => p.number);
  const columns = width < 540 ? 3 : width < 740 ? 4 : 5;
  if (numbered) {
    const n = plan.nodes.length;
    // Leave room for a fork or a join in the centre of the drawing.
    const counts = n === 5 ? [2, 1, 2] : n === 7 ? [2, 3, 2] : n === 8 ? [3, 2, 3]
      : rows(n, n <= 9 ? 3 : Math.min(columns, 4));
    return { nodes: plan.nodes, counts, split: 0 };
  }
  const apps = plan.nodes.filter((p) => p.tier === 0 && p.shape !== "person" && p.members.length === 1).slice(0, 5);
  const project = plan.nodes.filter((p) => !apps.includes(p) && p.tier <= 1);
  const order: Shape[] = ["person", "processor", "terminal", "files", "worker"];
  project.sort((a, b) => order.indexOf(a.shape) - order.indexOf(b.shape));
  const data = plan.nodes.filter((p) => p.tier >= 2);
  // Wrap five launchers around the central processor on a phone. This
  // keeps the links above and below it clear of the other drawings.
  const hub = project.find((p) => p.shape === "processor");
  if (columns === 3 && hub && apps.length === 5) {
    const other = project.filter((p) => p !== hub);
    const nodes = [...apps.slice(0, 4), hub, apps[4], ...data, ...other];
    return { nodes, counts: [3, 3, ...rows(data.length, 3), ...rows(other.length, 3)], split: 0 };
  }
  if (hub) {
    project.splice(project.indexOf(hub), 1);
    project.splice(Math.floor(project.length / 2), 0, hub);
  }
  const top = rows(apps.length, columns);
  const counts = [...top, ...rows(project.length, columns), ...rows(data.length, columns)];
  const nodes = [...apps, ...project, ...data];
  if (counts.length > 4) return { nodes, counts: rows(nodes.length, columns), split: 0 };
  return { nodes, counts, split: project.length + data.length ? top.length : 0 };
}

/** Try pairwise swaps on a fixed reference grid so resizing the viewport
 * never reshuffles a journey. The starting point and tab order stay put. */
function untangle(cells: Slot[], width: number, nodes: Landmark[], plan: Plan) {
  const slots = cells.map((cell) => ({ x: 960 * cell.x / width, y: 200 * cell.row, width: 960 * cell.width / width, cell }));
  const index = new Map(nodes.map((n, i) => [n.id, i]));
  const paths = plan.edges.map((edge) => [index.get(edge.from)!, index.get(edge.to)!]);
  const initial = slots.slice();
  const unit = Math.min(...slots.map((p) => p.width));
  type Point = { x: number; y: number };
  const turns = (a: Point, b: Point, c: Point) => (b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y);
  const score = () => {
    let cost = slots.reduce((sum, p, i) => sum + (p === initial[i] ? 0 : unit / 3), 0);
    for (let i = 0; i < paths.length; ++i) {
      const [from, to] = paths[i];
      const a = slots[from], b = slots[to];
      const length = Math.hypot(b.x - a.x, b.y - a.y);
      cost += length + Math.max(0, a.y - b.y) / 2;
      for (const c of slots) {
        if (c === a || c === b) continue;
        if ((a.x - c.x) * (b.x - c.x) + (a.y - c.y) * (b.y - c.y) >= 0) continue;
        if (Math.abs(turns(a, b, c)) / length < 0.34 * unit) cost += 10000;
      }
      for (let j = 0; j < i; ++j) {
        const [k, l] = paths[j], c = slots[k], d = slots[l];
        if (turns(a, b, c) * turns(a, b, d) < 0 && turns(c, d, a) * turns(c, d, b) < 0) cost += 2000;
      }
    }
    return cost;
  };
  let best = score();
  for (let pass = 0; pass < 4; pass++) {
    let changed = false;
    for (let i = 1; i < slots.length; i++) for (let j = i + 1; j < slots.length; j++) {
      [slots[i], slots[j]] = [slots[j], slots[i]];
      const next = score();
      if (next < best - 1) {
        best = next;
        changed = true;
      } else [slots[i], slots[j]] = [slots[j], slots[i]];
    }
    if (!changed) break;
  }
  slots.forEach((s, i) => { cells[i] = s.cell; });
}

function connectors(plan: Plan, places: Map<string, Slot>, rowHeight: number, caption: number, compact: boolean) {
  const svg = s("svg", { class: "sheet-links", "aria-hidden": "true" });
  const journey = plan.nodes.some((p) => p.number);
  for (const edge of plan.edges) {
    const a = places.get(edge.from)!, b = places.get(edge.to)!;
    const dx = b.x - a.x, dy = b.y - a.y;
    const signX = Math.sign(dx), signY = Math.sign(dy);
    const reversed = plan.edges.some((e) => e.from === edge.to && e.to === edge.from);
    // Parallel arrows retain direction when a request has a sourced reply.
    const gap = reversed ? (compact ? 5 : 8) : 0;
    // Separate the bend from any straight connection using that column.
    const inset = journey && dy && Math.abs(dx) > 58 ? signX * (compact ? 10 : 18) : 0;
    const x1 = a.x - signY * gap + inset, x2 = b.x - signY * gap - inset;
    const y1 = a.y + signX * gap, y2 = b.y + signX * gap;
    let x = (x1 + x2) / 2, y = (y1 + y2) / 2;
    let angle = Math.atan2(dy, dx);
    let d = `M${x1} ${y1}L${x2} ${y2}`;
    const distance = Math.abs(a.row - b.row);
    if (distance > 1) {
      // A long connection goes around intervening landmarks. Use a
      // column boundary in the intermediate row and turn in each gutter.
      const middle = [...places.values()].filter((p) => p.row === a.row + signY);
      const first = y1 + signY * rowHeight / 2 + caption / 2;
      const last = y2 - signY * rowHeight / 2 + caption / 2;
      const cell = middle[0].width;
      if (middle.length > 1) x = Math.max(8, Math.min(cell * middle.length - 8, cell * Math.round(x / cell)));
      else if (Math.abs(x - middle[0].x) < cell / 5) x = cell * (x1 < middle[0].x ? .2 : .8);
      d = `M${x1} ${y1}V${first}H${x}V${last}H${x2}V${y2}`;
      y = (first + last) / 2;
      angle = signY * Math.PI / 2;
    } else if ((dx && dy && Math.abs(dx) > 58) || (!dy && Math.abs(dx) > a.width * 1.5)) {
      // Turn in the gutter below the upper label. Arrowheads sit on the
      // horizontal run, outside both the pictograms and the labels.
      const bend = Math.min(18, Math.abs(x2 - x1) / 5, rowHeight / 6);
      const turn = signY || (a.row === 0 ? 1 : -1);
      y += caption / 2 + (dy ? 0 : turn * (rowHeight / 2 - 10));
      if (!journey) x = x1 + signX * Math.min(34, Math.abs(dx) / 2);
      angle = dx > 0 ? 0 : Math.PI;
      d = `M${x1} ${y1}V${y - turn * bend}Q${x1} ${y} ${x1 + signX * bend} ${y}
        H${x2 - signX * bend}Q${x2} ${y} ${x2} ${y + (signY || -turn) * bend}V${y2}`;
    } else if (dy) {
      y += caption / 2;
      x += dx * caption / (2 * dy);
    }
    const size = compact ? 5 : 7;
    const arrow = s("path", {
      class: "sheet-arrow", d: `M-${size} -${size}L${size} 0 -${size} ${size}Z`,
      transform: `translate(${x} ${y}) rotate(${angle * 180 / Math.PI})`,
    });
    svg.append(s("g", {}, s("title", {}, edge.label),
      s("path", { d, "stroke-dasharray": edge.conditional ? "6 5" : null }), arrow));
  }
  return svg;
}

function landmark(node: Landmark, selected: boolean, select: (id: string) => void) {
  const picture = s("svg", {
    viewBox: "-70 -54 140 108", "aria-hidden": "true", fill: "none", stroke: "#243944",
    "stroke-width": 2, "stroke-linejoin": "round", "stroke-linecap": "round",
  });
  picture.innerHTML = drawings[node.shape];
  const count = node.members.length;
  const label = landmarkLabel(node);
  return h("button", {
    type: "button", class: "sheet-part", "data-id": node.id, "aria-label": label, title: label,
    "aria-pressed": String(selected), onclick: () => select(node.id),
  }, picture,
  count > 1 && h("span", { class: "sheet-count" }, count + " "),
  h("span", { class: "sheet-caption" },
    !!node.number && h("span", { class: "sheet-step" }, String(node.number).padStart(2, "0") + " "),
    h("span", { class: "sheet-name" }, node.label),
    node.detail && h("span", { class: "sheet-detail" }, " " + node.detail)));
}

const observers = new WeakMap<HTMLElement, ResizeObserver>();

export function releaseMap(host: HTMLElement) {
  observers.get(host)?.disconnect();
  observers.delete(host);
}

export function drawMap(host: HTMLElement, plan: Plan, select: (id: string) => void): void {
  releaseMap(host);
  const sheet = h("div", { class: "map-sheet", role: "group", "aria-label": "Repository map" });
  const buttons = new Map(plan.nodes.map((n) => [n.id, landmark(n, plan.selected === n.id, select)]));
  const paper = h("div", { class: "sheet-ink" });
  sheet.append(paper, ...buttons.values());
  host.replaceChildren(sheet);
  if (!plan.nodes.length) {
    sheet.append(h("p", { class: "sheet-empty" }, "No parts are visible in this view."));
    return;
  }

  const layout = () => {
    const width = sheet.clientWidth || 900, height = sheet.clientHeight || 640;
    const compact = width < 540;
    const { nodes, counts, split } = arrangement(plan, width);
    const details = nodes.some((n) => n.detail);
    const caption = (compact ? 32 : 39) + (details ? 15 : 0);
    const heading = split && !compact ? 18 : 0;
    const rowHeight = (height - 2 * heading) / counts.length;
    const slots = counts.flatMap((count, row) => {
      const cell = width / count;
      const y = rowHeight * (row + 0.5) - caption / 2 + heading * (row < split ? 1 : 2);
      return Array.from({ length: count }, (_, i) => ({ x: cell * (i + 0.5), y, width: cell, row }));
    });
    if (plan.edges.length && nodes.every((p) => p.number)) untangle(slots, width, nodes, plan);
    const places = new Map(nodes.map((n, i) => [n.id, slots[i]]));
    const hasLinks = !!plan.edges.length;
    for (const [id, button] of buttons) {
      const slot = places.get(id)!;
      const space = rowHeight - caption - (hasLinks ? (compact ? 18 : 30) : (compact ? 6 : 16));
      const size = Math.min(224, slot.width * (hasLinks ? 0.78 : 0.9), Math.max(48, space * 1.25));
      button.style.left = slot.x + "px";
      button.style.top = slot.y + "px";
      button.style.width = size + "px";
      button.style.setProperty("--label-width", Math.floor(slot.width - 7) + "px");
    }
    paper.replaceChildren();
    if (heading) {
      const line = h("div", { class: "sheet-zone" }, "Project");
      line.style.top = split * rowHeight + heading + "px";
      paper.append(h("div", { class: "sheet-zone" }, "Entry points"), line);
    }
    paper.append(connectors(plan, places, rowHeight, caption, compact));
  };
  layout();
  const observer = new ResizeObserver(() => {
    if (!sheet.isConnected) observer.disconnect();
    else layout();
  });
  observers.set(host, observer);
  observer.observe(sheet);
}
