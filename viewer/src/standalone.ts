// Entry point for `rosetta atlas export --html`: one file, no network, the
// software cutaway, Map and Outline (E6.5).
import { mountViewer } from "./explorer";
import type { Bundle } from "./model";

const data = document.getElementById("rosetta-bundle")?.textContent;
const root = document.getElementById("app") ?? document.body;
if (data) mountViewer(root, JSON.parse(data) as Bundle, { remember: false });
else root.textContent = "This export has no atlas data.";
