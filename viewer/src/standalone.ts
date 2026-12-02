// Entry point for `rosetta atlas export --html`: one file, no network, the
// 2D Map and the Outline only (E6.5).
import { mount } from "./app";
import type { Bundle } from "./model";

const data = document.getElementById("rosetta-bundle")?.textContent;
const root = document.getElementById("app") ?? document.body;
if (data) mount(root, JSON.parse(data) as Bundle, { city: false, remember: false });
else root.textContent = "This export has no atlas data.";
