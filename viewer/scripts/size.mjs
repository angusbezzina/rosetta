// The initial payload budget (E6.1): what the Map needs before anything
// else loads, gzipped, must stay under about 250 KB.
import { readFileSync } from "node:fs";
import { gzipSync } from "node:zlib";

const BUDGET = 250 * 1024;
const files = ["dist/app.js", "dist/app.css"];
let total = 0;
for (const f of files) {
  const n = gzipSync(readFileSync(f), { level: 9 }).length;
  total += n;
  console.log(`${f}: ${(n / 1024).toFixed(1)} KB gzipped`);
}
console.log(`initial load: ${(total / 1024).toFixed(1)} KB gzipped (budget ${BUDGET / 1024} KB)`);
if (total > BUDGET) {
  console.error("over budget");
  process.exit(1);
}
