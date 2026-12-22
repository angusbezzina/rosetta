import { h, s } from "../dom";
import { landmarkLabel, tierTone, type Landmark, type Plan, type Shape } from "./plan";
import { lane, linkAttrs } from "./paths";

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
  centered?: boolean;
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

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface Zone extends Box {
  tier: number;
}

interface Grid {
  slots: Slot[];
  nodes: Landmark[];
  zones: Zone[];
  rowHeight: number;
}

/** Preserve step order and space for a fork or join on a numbered route. */
function journeyGrid(plan: Plan, width: number, height: number, caption: number): Grid {
  const n = plan.nodes.length;
  const counts = n === 5 ? [2, 1, 2] : n === 7 ? [2, 3, 2] : n === 8 ? [3, 2, 3]
    : rows(n, n <= 9 || width < 540 ? 3 : 4);
  const rowHeight = height / counts.length;
  const slots = counts.flatMap((count, row) => {
    const cell = width / count;
    const y = rowHeight * (row + 0.5) - caption / 2;
    return Array.from({ length: count }, (_, i) => ({ x: cell * (i + 0.5), y, width: cell, row }));
  });
  if (plan.edges.length && n <= 12) untangle(slots, width, plan.nodes, plan);
  return { nodes: plan.nodes, slots, zones: [], rowHeight };
}

/** Architecture bands keep tiers separate even when two small tiers
 * share a row. The source order within each tier matches the cutaway. */
function tierGrid(plan: Plan, width: number, height: number, caption: number): Grid {
  const limit = width < 540 ? 4 : width < 760 ? 5 : 7;
  const tiers = [...new Set(plan.nodes.map((n) => n.tier))].sort((a, b) => a - b);
  const bands: { groups: Landmark[][]; depth: number }[] = [];
  for (const tier of tiers) {
    const group = plan.nodes.filter((n) => n.tier === tier);
    const previous = bands.at(-1);
    const left = previous?.groups[0].length ?? 0;
    const pair = plan.lens === "infrastructure" ? tier === 2 : tier === (plan.tiers?.length ?? 4) - 1;
    const people = plan.lens === "flow" && tier === 1 && left === 1;
    if (previous && previous.groups.length === 1 &&
        (people || (pair && tiers.length > 3 && left + group.length <= limit))) {
      previous.groups.push(group);
      // The actor spans two rows. A third would put its outgoing
      // connections directly through the middle row of applications.
      previous.depth = people ? Math.min(2, Math.ceil(group.length / (limit - left))) : 1;
    } else {
      bands.push({ groups: [group], depth: Math.ceil(group.length / limit) });
    }
  }

  const nodes: Landmark[] = [], slots: Slot[] = [], zones: Zone[] = [];
  const rowHeight = height / bands.reduce((sum, b) => sum + b.depth, 0);
  let row = 0;
  for (const { groups, depth } of bands) {
    const total = groups.reduce((sum, group) => sum + Math.ceil(group.length / depth), 0);
    let left = 0;
    for (const group of groups) {
      const columns = Math.ceil(group.length / depth);
      const span = width * columns / total;
      zones.push({ tier: group[0].tier, x: left, y: rowHeight * row, w: span, h: rowHeight * depth });
      let offset = 0;
      for (const [line, count] of rows(group.length, columns).entries()) {
        const cell = span / count;
        const centered = depth > 1 && group.length === 1;
        const y = rowHeight * (row + (centered ? depth / 2 : line + 0.5)) - caption / 2;
        for (let i = 0; i < count; i++) {
          nodes.push(group[offset++]);
          slots.push({ row: row + line, x: left + cell * (i + 0.5), y, width: cell, centered });
        }
      }
      left += span;
    }
    row += depth;
  }
  return { nodes, slots, zones, rowHeight };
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

function overlaps(a: Box, b: Box) {
  return a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
}

/** Find an open vertical path between two gutters, including across
 * rows with unequal column widths. Keep clear of prior arrowheads. */
function openLane(preferred: number, start: number, end: number, width: number, occupied: Box[]) {
  const blockers = occupied.filter((b) => b.y < Math.max(start, end) - 5 && b.y + b.h > Math.min(start, end) + 5);
  let best = 8;
  for (let d = 0; d < width; d += 3) {
    for (const x of [preferred - d, preferred + d]) {
      if (x < 8 || x > width - 8) continue;
      if (blockers.every((b) => x < b.x - 5 || x > b.x + b.w + 5)) return x;
      if (blockers.every((b) => x < b.x || x > b.x + b.w)) best = x;
    }
  }
  return best;
}

// Round only as far as each adjacent segment allows, including when
// an endpoint lines up exactly with a lane between two columns.
function elbow(points: number[][]) {
  const towards = ([x, y]: number[], [a, b]: number[]) => {
    const t = Math.min(.45, 13 / Math.hypot(x - a, y - b));
    return [x + (a - x) * t, y + (b - y) * t];
  };
  let d = "M" + points[0];
  for (let i = 1; i < points.length - 1; i++) {
    const p = points[i];
    d += "L" + towards(p, points[i - 1]) + "Q" + p + " " + towards(p, points[i + 1]);
  }
  return d + "L" + points.at(-1);
}

// A hosting or delivery diagram often has several sources sharing the
// same destinations. Stagger overlapping runs within the row gutter.
function gutterOffsets(plan: Plan, places: Map<string, Slot>, compact: boolean) {
  const offsets = new Map<Plan["edges"][number], number>();
  if (plan.lens !== "infrastructure" && plan.lens !== "deployment") return offsets;
  const rows = new Map<number, { edge: Plan["edges"][number]; left: number; right: number }[]>();
  for (const edge of plan.edges) {
    const a = places.get(edge.from)!, b = places.get(edge.to)!;
    if (Math.abs(a.row - b.row) !== 1 || Math.abs(a.x - b.x) <= 58) continue;
    const row = Math.min(a.row, b.row);
    if (!rows.has(row)) rows.set(row, []);
    rows.get(row)!.push({ edge, left: Math.min(a.x, b.x), right: Math.max(a.x, b.x) });
  }
  for (const runs of rows.values()) {
    const ends: number[] = [];
    for (const run of runs.sort((a, b) => a.left - b.left || a.right - b.right)) {
      const free = ends.findIndex(x => x < run.left);
      const track = free === -1 ? ends.length : free;
      ends[track] = run.right;
      offsets.set(run.edge, track);
    }
    const middle = (ends.length - 1) / 2;
    const spacing = Math.min(13, (compact ? 6 : 11) / (middle || 1));
    for (const run of runs) offsets.set(run.edge, (offsets.get(run.edge)! - middle) * spacing);
  }
  return offsets;
}

function connectors(plan: Plan, places: Map<string, Slot>, rowHeight: number, caption: number,
  compact: boolean, bounds: Box, occupied: Box[]) {
  const svg = s("svg", { class: "sheet-links", role: "group", "aria-label": "Connection evidence" });
  const journey = plan.nodes.every((p) => p.number);
  const labels: { edge: Plan["edges"][number]; x: number; y: number; horizontal: boolean; focus: boolean; direction: number; bends: number[][] }[] = [];
  const offsets = journey ? null : gutterOffsets(plan, places, compact);
  const touches = (edge: Plan["edges"][number]) => plan.selected === edge.from || plan.selected === edge.to;
  // Draw the selected paths last so their direction remains visible
  // where several clients call a single service.
  for (const edge of [...plan.edges].sort((a, b) => Number(touches(a)) - Number(touches(b)))) {
    const a = places.get(edge.from)!, b = places.get(edge.to)!;
    const dx = b.x - a.x, dy = b.y - a.y;
    const signX = Math.sign(dx), signY = Math.sign(dy);
    // Separate directions, reads and writes, including in a crowded tier.
    const gap = lane(edge, plan.edges, compact ? 11 : 18);
    // Separate the bend from any straight connection using that column.
    const inset = journey && dy && Math.abs(dx) > 58 ? signX * (compact ? 10 : 18) : 0;
    const x1 = a.x - signY * gap + inset, x2 = b.x - signY * gap - inset;
    const y1 = a.y + signX * gap, y2 = b.y + signX * gap;
    const bends: number[][] = [];
    let x = (x1 + x2) / 2, y = (y1 + y2) / 2;
    let angle = Math.atan2(dy, dx);
    let d = `M${x1} ${y1}L${x2} ${y2}`;
    const distance = Math.abs(a.row - b.row);
    if (distance > 1) {
      // A long connection goes around intervening landmarks. Use a
      // column boundary in the intermediate row and turn in each gutter.
      const first = y1 + signY * rowHeight / 2 + caption / 2;
      const last = y2 - signY * rowHeight / 2 + caption / 2;
      x = openLane(x, first, last, bounds.w, occupied);
      d = elbow([[x1, y1], [x1, first], [x, first], [x, last], [x2, last], [x2, y2]]);
      y = (first + last) / 2;
      angle = signY * Math.PI / 2;
      bends.push([(x1 - x) / 2, first - y], [(x2 - x) / 2, last - y]);
    } else if ((dx && dy && Math.abs(dx) > 58) || (!dy && Math.abs(dx) > a.width * 1.5)) {
      // Turn in the gutter below the upper label. Arrowheads sit on the
      // horizontal run, outside both the pictograms and the labels.
      const turn = signY || (a.row === 0 && journey ? 1 : -1);
      y += caption / 2 + (dy ? offsets?.get(edge) ?? 0 : turn * (rowHeight / 2 - (journey ? 10 : 26)));
      if (a.centered || b.centered) y = (a.centered ? y1 : y2) + caption / 2;
      if (!journey) {
        // Mark the separate ends of a fork or join, not its shared stem.
        const fork = plan.edges.some((e) => e !== edge && e.from === edge.from &&
          Math.sign(places.get(e.to)!.x - a.x) === signX);
        const offset = signX * Math.min(32, Math.abs(dx) / 2);
        x = fork ? x2 - offset : x1 + offset;
      }
      angle = dx > 0 ? 0 : Math.PI;
      d = elbow([[x1, y1], [x1, y], [x2, y], [x2, y2]]);
      // A fan-out from one actor shares a trunk. Mark the individual
      // branches at the destination so every arrow names one endpoint.
      if (a.centered && dy && dx) {
        x = x2;
        y = a.y + caption / 2 + signY * (compact ? 9 : 11);
        angle = signY * Math.PI / 2;
      }
    } else if (dy) {
      y += caption / 2;
      x += dx * caption / (2 * dy);
    }
    const focus = touches(edge);
    const size = (compact ? 5 : 7) + Number(focus);
    const arrow = s("path", {
      class: "sheet-arrow", d: `M-${size} -${size}L${size} 0 -${size} ${size}Z`,
      transform: `translate(${x} ${y}) rotate(${angle * 180 / Math.PI})`,
    });
    svg.append(s("g", { class: "sheet-link" + (focus ? " is-focused" : ""), ...linkAttrs(edge) },
      s("title", {}, edge.label), s("path", { class: "path-hit", d }),
      s("path", { class: "shaft", d, "stroke-dasharray": edge.conditional ? "6 5" : null }), arrow));
    occupied.push({ x: x - size - 2, y: y - size - 2, w: size * 2 + 4, h: size * 2 + 4 });
    if (edge.verb) labels.push({ edge, x, y, focus, horizontal: Math.abs(Math.cos(angle)) > .7, direction: signX, bends });
  }
  // Reserve every arrowhead before placing verbs. A crowded link keeps
  // its full tooltip and accessible description even without a badge.
  const print = compact ? 10 : 11;
  const printed: { verb: string; x: number; y: number }[] = [];
  for (const { edge, x, y, horizontal, focus, direction, bends } of labels.reverse()) {
    const verb = edge.verb;
    if (!verb || verb.length > 22 || printed.some((other) => other.verb === verb &&
      Math.abs(other.y - y) < 32 && Math.abs(other.x - x) < (compact ? 185 : 320))) continue;
    const w = Math.ceil(verb.length * print * .61) + 10, h = print + 5;
    const side = w / 2 + (compact ? 10 : 13);
    const choices = horizontal ? [[side * direction, 0], [-side * direction, 0], [0, -16], [0, 16],
      [-side, -16], [side, -16], [-side, 16], [side, 16]]
      : [[side, 0], [-side, 0], [side, 12], [-side, 12], [side, -10], [-side, -10], ...bends];
    if (horizontal && (edge.relations?.length ?? 0) > 1) {
      for (const dist of [side + 24, side + 48]) {
        for (const offset of [-19, 19, -30, 30]) choices.push([-dist, offset], [dist, offset]);
      }
    }
    for (const [dx, dy] of choices) {
      const box = { x: x + dx - w / 2, y: y + dy - h / 2, w, h };
      if (box.x < 1 || box.x + w > bounds.w - 1 || box.y < 1 || box.y + h > bounds.h - 1) continue;
      if (occupied.some((b) => overlaps(box, b))) continue;
      printed.push({ verb, x, y });
      occupied.push({ x: box.x - 4, y: box.y - 2, w: box.w + 8, h: box.h + 4 });
      svg.append(s("g", { class: "sheet-verb" + (focus ? " is-focused" : ""), "aria-hidden": "true",
        "data-from": edge.from, "data-to": edge.to, "data-kind": edge.kind },
        horizontal && dx && dy ? s("line", { x1: x, y1: y, x2: x + dx, y2: y + dy, stroke: "currentColor", "stroke-width": 1 }) : null,
        s("rect", { x: box.x, y: box.y, width: w, height: h, rx: 4 }),
        s("text", { x: x + dx, y: y + dy + print * .34, "text-anchor": "middle", "font-size": print }, verb)));
      break;
    }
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
    type: "button", class: "sheet-part" + (node.muted ? " is-muted" : ""), "data-id": node.id, "aria-label": label, title: label,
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

export function drawMap(host: HTMLElement, plan: Plan, select: (id: string) => void, onResize?: () => void): void {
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

  const journey = plan.nodes.every((n) => n.number);
  const long = plan.nodes.length > 12;
  const dense = !journey && plan.nodes.length > 7;
  if (long || dense) {
    sheet.classList.add("scrollable");
    const bands = [...new Set(plan.nodes.map(n => n.tier))];
    const count = (limit: number) => bands.reduce((n, tier) =>
      n + Math.ceil(plan.nodes.filter(p => p.tier === tier).length / limit), 0);
    // Allow the dense tiers to scroll inside their own pane. This keeps
    // the rail and its step controls reachable on phone-sized screens.
    const rows = journey ? Math.ceil(plan.nodes.length / 3) : Math.max(4,
      count(4) - Number(bands.length > 3) - Number(plan.lens === "flow" && plan.nodes.filter(n => !n.tier).length === 1));
    sheet.style.setProperty("--phone-map", rows * (plan.nodes.some(n => n.detail) ? 117 : 105) + "px");
    sheet.style.setProperty("--wide-map", (journey ? rows : Math.max(4, count(7) - 1)) * 110 + "px");
  }
  const tierName = (tier: number) => plan.tiers?.[tier] ?? ["Entry points", "Compute", "Storage", "Integrations"][tier] ?? "";
  for (const node of plan.nodes) {
    const links = plan.edges.filter((e) => e.from === node.id || e.to === node.id);
    const tier = tierName(node.tier);
    const part = buttons.get(node.id)!;
    part.setAttribute("aria-description", [tier, ...links.map((e) => e.label)].filter(Boolean).join(". "));
    part.title = [tier, part.title].filter(Boolean).join(" · ");
  }
  const layout = () => {
    const width = sheet.clientWidth || 900, height = sheet.clientHeight || 640;
    const compact = width < 540;
    const details = plan.nodes.some((n) => n.detail);
    const labelHeight = (compact ? 32 : 39) + (details ? 15 : 0);
    const heading = journey ? 0 : compact ? 12 : 16;
    const caption = labelHeight - heading;
    const { nodes, slots, zones, rowHeight } = journey
      ? journeyGrid(plan, width, height, caption)
      : tierGrid(plan, width, height, caption);
    const places = new Map(nodes.map((n, i) => [n.id, slots[i]]));
    const occupied: Box[] = [];
    paper.replaceChildren();
    for (const { tier, x, y, w, h: height } of zones) {
      const label = tierName(tier);
      const badge = h("span", {}, label);
      const band = h("div", { class: "sheet-zone", "data-tier": tier, "data-tone": tierTone(plan, tier) }, badge);
      Object.assign(band.style, { left: x + "px", top: y + "px", width: w + "px", height: height + "px" });
      const cell = places.get(nodes.find((n) => n.tier === tier)!.id)!.width;
      const text = label.length * (compact ? 6.5 : 7.4);
      const padding = compact ? 8 : 12;
      const margin = cell / 2 - padding - 6;
      // Avoid putting the title under a vertical stroke through the
      // first column. Use the space between two columns if necessary.
      const offset = y > 0 && w > cell && text > margin ? cell - text / 2 - padding : 0;
      if (offset) badge.style.marginLeft = offset + "px";
      if (nodes.some((n) => n.id === plan.selected && n.tier === tier)) band.classList.add("is-focused");
      paper.append(band);
      occupied.push({ x: x + offset, y, w: Math.min(w, text + padding + 4), h: 22 });
    }
    const hasLinks = !!plan.edges.length;
    for (const [id, button] of buttons) {
      const slot = places.get(id)!;
      const branch = !journey && plan.lens === "flow" && slot.row === 0 && !slot.centered;
      const air = journey ? (compact ? 18 : 30) : branch ? (compact ? 39 : 42) : (compact ? 29 : 30);
      const space = rowHeight - labelHeight - (hasLinks ? air : air - 6);
      const size = Math.min(224, slot.width * (hasLinks ? .81 : .9), Math.max(40, space * 1.25));
      button.style.left = slot.x + "px";
      button.style.top = slot.y + "px";
      button.style.width = size + "px";
      button.classList.toggle("is-packed", !compact && slot.width < 186);
      button.style.setProperty("--label-width", Math.floor(slot.width - 7) + "px");
      const half = size * .4;
      occupied.push({ x: slot.x - size / 2, y: slot.y - half, w: size, h: half * 2 });
    }
    // Measure wrapped captions together after the placement writes.
    for (const [id, button] of buttons) {
      const slot = places.get(id)!;
      const half = parseFloat(button.style.width) * .4;
      const label = button.querySelector<HTMLElement>(".sheet-caption")!;
      const estimated = label.textContent!.length * (compact ? 6.5 : 8) + (compact ? 13 : 22);
      const w = label.offsetWidth || Math.min(slot.width - 6, estimated);
      const lines = estimated > w ? 2 : 1;
      const h = label.offsetHeight || lines * (compact ? 14 : 18) + (compact ? 8 : 12);
      occupied.push({ x: slot.x - w / 2, y: slot.y + half - 2, w, h: h + 2 });
      const detail = label.querySelector<HTMLElement>(".sheet-detail");
      if (detail) {
        const dw = detail.offsetWidth || Math.min(slot.width - 6, detail.textContent!.length * 7);
        occupied.push({ x: slot.x - dw / 2, y: slot.y + half + h, w: dw, h: 16 });
      }
    }
    const bounds = { x: 0, y: 0, w: width, h: height };
    paper.append(connectors(plan, places, rowHeight, caption, compact, bounds, occupied));
  };
  layout();
  const active = plan.selected && buttons.get(plan.selected);
  host.scrollTop = active ? Math.max(0, active.offsetTop - host.clientHeight / 2) : 0;
  const observer = new ResizeObserver(() => {
    if (!sheet.isConnected) observer.disconnect();
    else {
      layout();
      onResize?.();
    }
  });
  observers.set(host, observer);
  observer.observe(sheet);
}
