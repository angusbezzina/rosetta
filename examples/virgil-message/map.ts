// A one-off field drawing of the five stops. The arrows share a fork at Door.
const drawings = [
  `<path fill="#88989e" d="M-11 18h22l3 13h-28z"/><path d="M-24 33h48"/>
   <rect x="-58" y="-41" width="116" height="65" rx="6" fill="#273d4b"/>
   <rect x="-52" y="-35" width="104" height="53" rx="2" fill="#fffdf6"/>
   <path fill="#307975" d="M-51-34h23v51h-23z"/><path stroke="#cef1d9" d="M-46-26h12m-12 6h8m-8 6h10"/>
   <rect x="-20" y="-28" width="34" height="10" rx="4" fill="#cfdbd9" stroke="none"/>
   <rect x="4" y="-13" width="40" height="10" rx="4" fill="#31877e" stroke="none"/>
   <path d="M-18 8h39"/><circle cx="38" cy="8" r="7" fill="#e44c2b" stroke="none"/><path stroke="#fff" d="M35 8h6m-3-3 3 3-3 3"/>
   <path d="M-36 36h72l6 7h-84z" fill="#fff"/><path d="M-28 39h56" stroke-dasharray="2 4"/>`,
  `<rect x="-50" y="-37" width="100" height="74" rx="7" fill="#2b817a"/>
   <path d="M-45-20h15m-15 40h15m60-40h15M30 20h15M-45 0h12m66 0h12" stroke="#b0e4cb"/>
   <path stroke="#e9c58a" stroke-width="7" stroke-dasharray="4 4" d="M-26-27h54m-54 54h54M-32-18v39m64-39v39"/>
   <rect x="-30" y="-24" width="60" height="48" rx="4" fill="#84979e"/>
   <rect x="-24" y="-18" width="48" height="36" rx="2" fill="#243846"/>
   <path d="M-10 -8v16M0-8v16M10-8v16" stroke="#7edaca" stroke-width="5"/>`,
  `<path fill="#294251" d="M-41 35v-69h82v69H19v-52h-38v52z"/>
   <path fill="#fffdf6" d="M-44-39h88v15h-88z"/>
   <path stroke="#73d9be" stroke-width="4" d="M-21 30v-45m42 45v-45"/>
   <path stroke="#95a7a7" d="M-36 6h8m-8 6h8m-8 6h8M28 6h8m-8 6h8m-8 6h8"/>
   <path stroke="#2b817a" stroke-width="4" d="M-8-32H8"/><path fill="#81969d" d="M-46 30h92v9h-92z"/>
   <path fill="#fffdf6" d="M-12-3h24v17h-24z"/><path stroke-width="1.5" d="M-12-3 0 6 12-3"/>`,
  `${[8, -12, -32].map(y => `<g transform="translate(0 ${y})">
      <path d="M-40 0v22a40 10 0 0 0 80 0V0z" fill="#304b59"/>
      <ellipse rx="40" ry="10" fill="#fffdf6"/><path d="M-35 7v16" stroke="#76979a" stroke-width="4"/>
      <path d="M12 16h13" stroke="#83dfc9" stroke-dasharray="2 4" stroke-width="3"/>
    </g>`).join("")}`,
  `<path fill="#d3dcd7" d="M-20 38 0-27l20 65z"/><path d="m-12 14 30 23m-6-23-30 23M-10 13h20M-27 38h54"/>
   <path d="M-23 5a33 33 0 0 1 0-46M23 5a33 33 0 0 0 0-46M-14-4a20 20 0 0 1 0-28M14-4a20 20 0 0 0 0-28" stroke="#29847b" stroke-width="5"/>
   <circle cy="-18" r="8" fill="#e44c2b"/><rect x="-23" y="31" width="46" height="10" rx="2" fill="#283c47"/>`,
];

export function mountMap(host: HTMLElement, labels: string[], select: (index:number) => void) {
  host.innerHTML = `<div class="territory">On device</div><div class="territory cloud">Cloud</div>
    <svg class="routes" aria-hidden="true" viewBox="0 0 800 560" preserveAspectRatio="none">
      <path d="M176 84H624V159Q624 189 594 189H430Q400 189 400 219V262"/>
      <path d="M400 262H208Q176 262 176 302V432"/>
      <path stroke-dasharray="6 5" d="M400 262H592Q624 262 624 302V432"/>
      <path class="arrows" d="M393 75l17 9-17 9z M525 180l-17 9 17 9z M167 348l9 17 9-17z M615 348l9 17 9-17z"/>
    </svg>`;
  const buttons = drawings.map((drawing, i) => {
    const button = document.createElement("button");
    const [x, y] = [[22, 15], [78, 15], [50, 47], [22, 77], [78, 77]][i];
    button.style.left = x + "%";
    button.style.top = y + "%";
    button.setAttribute("aria-label", `Step ${i + 1}, ${labels[i]}`);
    button.innerHTML = `<svg viewBox="-70 -54 140 108" aria-hidden="true" fill="none" stroke="#243944"
      stroke-width="2" stroke-linejoin="round" stroke-linecap="round">${drawing}</svg><span data-number="0${i + 1}"></span>`;
    button.querySelector("span")!.textContent = labels[i];
    button.onclick = () => select(i);
    host.append(button);
    return button;
  });
  return (index: number) => buttons.forEach((b, i) => b.setAttribute("aria-pressed", String(index === i)));
}
