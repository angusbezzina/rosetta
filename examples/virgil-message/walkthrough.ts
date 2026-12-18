/** Rehearse on the disposable checkout only. Keep screenshots outside version control. */
import assert from "node:assert/strict";
import { existsSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { captureDirectory, launchBrowser } from "./baseline";
import { capability, correction, steps, type Anchor } from "./journey";

const [, , address, output] = process.argv;
if (!address || !output) throw new Error("Usage: bun walkthrough.ts <journey-url> <private-capture-dir>");
const url = new URL(address);
if (url.protocol !== "http:" || url.hostname !== "127.0.0.1") throw new Error("Use the local journey URL");
const directory = captureDirectory(output);
const browser = await launchBrowser();
try {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const errors: string[] = [];
  await context.route("**/*", route => {
    if (new URL(route.request().url()).origin === url.origin) return route.continue();
    errors.push("Unexpected external request");
    return route.abort();
  });
  const page = await context.newPage();
  page.on("pageerror", error => errors.push(error.message));
  const item = (query: string) => page.locator(query);
  const click = (query: string) => item(query).click();
  const slides: string[] = [];
  const shot = async (name: string) => {
    await page.evaluate(() => document.fonts.ready);
    assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    slides.push(name);
    await page.screenshot({ path: join(directory, name + ".png"), fullPage: true });
  };
  async function check(anchor: Anchor) {
    await item("#excerpt mark").filter({ hasText: anchor.symbol }).waitFor();
    assert.equal(await item("#path").textContent(), anchor.path + ":" + anchor.line);
  }
  await page.goto(url.href);
  await item("#choose").waitFor();
  const initial = await item("footer").textContent();
  assert.equal(await item("#purpose").textContent(), capability.purpose);
  assert(await item("#undo").isHidden(), "Start with a fresh session");
  await shot("01-start");
  await item("#choose").press("Enter");
  await item("#source summary").press("Enter");
  await check(steps[0]);
  await shot("02-send");
  await click("#next");
  await check(steps[1]);
  await shot("03-queue");
  await click("#plan button:nth-of-type(3)");
  await check(steps[2]);
  await shot("04-permission");
  await click("#solid");
  await item(".cutaway-label[aria-pressed=true]").filter({ hasText: steps[2].label }).waitFor();
  await check(steps[2]);
  for (const [key, name] of [["Home", "05-compact"], ["End", "06-peeled"]]) {
    await item("#peel").press(key);
    // Wait for the last eased pose even on a software-rendered WebGL device.
    await page.evaluate(async () => {
      for (let i = 0; i < 26; i++) await new Promise(requestAnimationFrame);
    });
    await shot(name);
  }
  assert.equal(await item("output").textContent(), "100%");
  await click(".cutaway-label:nth-of-type(4)");
  await check(steps[3]);
  await shot("07-save");
  await click("#infra");
  await check(steps[3].infra!);
  await shot("08-storage");
  await click("#next");
  await check(steps[4]);
  await item("#gap").waitFor();
  await item("#excerpt mark").scrollIntoViewIfNeeded();
  await shot("09-delivery");
  await click("#infra");
  await check(steps[4].infra!);
  await click("#flat");
  await check(steps[4].infra!);
  await click("#source summary");
  await click("#definition summary");
  await item("#meaning").waitFor();
  await shot("10-gap");
  await click("#definition summary");

  // An earlier tab must not show newer bytes as evidence for its old snapshot.
  const stale = await context.newPage();
  await stale.goto(page.url());
  await stale.locator("#gap").waitFor();
  await click("#proposal summary");
  await click("#preview");
  await item("#apply").waitFor();
  assert((await item("#review").innerText()).includes(correction.value));
  await shot("11-preview");
  await click("#apply");
  await item("#undo").waitFor();
  try {
    assert.equal(await item("#purpose").textContent(), correction.value);
    assert.notEqual(await item("footer").textContent(), initial);
    await shot("12-applied");
    const [response] = await Promise.all([
      stale.waitForResponse("**/evidence/read"), stale.locator("#source summary").click(),
    ]);
    assert.equal(response.status(), 409);
    await stale.locator("#excerpt").filter({ hasText: "refresh the view" }).waitFor();
    await stale.close();
  } finally {
    await click("#undo");
  }
  await item("#review").filter({ hasText: "restored" }).waitFor();
  assert.equal(await item("#purpose").textContent(), capability.purpose);
  assert.equal(await item("footer").textContent(), initial);
  await shot("13-restored");

  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 390, height: 844 });
  await click("#proposal summary");
  await click("#source summary");
  await check(steps[4]);
  await shot("14-narrow");
  await click("#solid");
  await item("#peel").press("Home");
  await shot("15-narrow-compact");
  await item("#peel").press("End");
  await shot("16-narrow-peeled");
  await page.addInitScript(() => {
    const get = HTMLCanvasElement.prototype.getContext;
    Object.defineProperty(HTMLCanvasElement.prototype, "getContext", {
      value(this: HTMLCanvasElement, kind: string) { return kind === "webgl2" ? null : get.call(this, kind); },
    });
  });
  await page.reload();
  await item("#hint.error").waitFor();
  await item("#plan [aria-pressed=true]").filter({ hasText: steps[4].label }).waitFor();
  await shot("17-fallback");
  assert.deepEqual(errors, []);
  // Plain HTML keeps the private review usable after the local server stops.
  const baseline = ["baseline-1440-flow", "baseline-390-flow", "baseline-1440-call"];
  const frames = [...baseline.filter(name => existsSync(join(directory, name + ".png"))), ...slides];
  writeFileSync(join(directory, "review.html"), `<!doctype html>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Virgil · Local message walkthrough</title>
<style>
body{background:#1b2a34;color:white;font:16px system-ui;margin:0}
nav{display:flex;align-items:center;justify-content:center;gap:1em;height:64px}
button{padding:.6em 1em;background:#fffef9;border:0;border-radius:5px;cursor:pointer}
img{max-width:100%;max-height:calc(100dvh - 68px);display:block;margin:auto}
img:active{max-height:none}
</style>
<nav><button id="prev">←</button><span id="caption"></span><button id="next">→</button></nav>
<img alt="Local Atlas screen">
<script>
const frames = ${JSON.stringify(frames)};
let index = 0;
function show(i) {
  index = (i + frames.length) % frames.length
  document.querySelector("img").src = frames[index] + ".png"
  document.querySelector("#caption").textContent = (index+1) + " / " + frames.length + " · " + frames[index].replace(/^..-/, "").replaceAll("-", " ")
}
document.querySelector("#next").onclick = () => show(index+1)
document.querySelector("#prev").onclick = () => show(index-1)
onkeydown = event => {
  if (event.key === "ArrowRight") show(index+1)
  if (event.key === "ArrowLeft") show(index-1)
}
show(0)
</script>`);
  await context.close();
  console.log("Verified seven anchors, focus, peel, correction, stale refusal, undo, narrow layout and 2D fallback.", initial);
} finally {
  await browser.close();
}
