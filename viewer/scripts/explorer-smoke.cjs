// Optional real-browser checks against the actual embedded viewer and a
// deterministic local agent. Run from the repository root, see docs/viewer.md.
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const { resolve } = require("node:path");
const { pathToFileURL } = require("node:url");
const { chromium } = require(process.env.PLAYWRIGHT_CORE || "playwright-core");

async function smoke(browser, file) {
  const context = await browser.newContext({ viewport: { width: 1474, height: 770 }, reducedMotion: "reduce" });
  const page = await context.newPage();
  page.setDefaultTimeout(12000);
  const errors = [];
  page.on("pageerror", e => errors.push(e.message));
  const click = selector => page.locator(selector).first().click();
  const shot = async name => {
    if (process.env.CAPTURES) await page.screenshot({ path: resolve(process.env.CAPTURES, name + ".png") });
    const overflow = await page.evaluate(() => [document.documentElement,
      ...document.querySelectorAll(".ex-bar, .ex-toolbar, .ex-side, .ex-chat")].some(el => el.scrollWidth > el.clientWidth + 1));
    assert.equal(overflow, false, name);
  };
  await context.setOffline(true);
  await page.goto(pathToFileURL(resolve(file)).href);
  await page.waitForSelector(".ex-home");
  await page.locator("#ex-lens").press("ArrowRight");
  assert.equal(await page.locator(".ex-routes button").count(), 7);
  await shot("journeys");
  await click("[data-journey=desktop]");
  await click(".ex-actions .ex-primary");
  await click(".ex-neighbor.current");
  await click(".ex-side .ex-action");
  assert.equal(new URLSearchParams(new URL(page.url()).hash.slice(1)).get("step"), "1");
  for (const view of ["map", "world", "outline"]) {
    await click('[data-view="' + view + '"]');
    if (view === "world") await page.waitForSelector(".cutaway-label");
    for (const lens of ["structure","flow","infrastructure","deployment"]) {
      await click('[data-lens="' + lens + '"]');
      assert.equal(await page.locator(".ex-numbers [aria-current=step]").textContent(), "2");
      await shot(view + "-" + lens);
    }
  }
  await click("[data-lens=flow]");
  await click("[data-view=map]");
  await click(".sheet-link[role=button]");
  await click(".path-evidence li button");
  await page.waitForSelector(".ex-side [data-relation]");
  await page.goBack();
  await page.waitForSelector(".ex-actions");
  await click(".ask-open");
  await click(".ask-prompts button");
  await page.locator(".ex-chat").press("Escape");
  await click(".ask-open");
  assert.equal(await page.locator(".ask-user").count(), 1);
  await click("[aria-label=Minimize]");
  await click(".ex-side .ex-action");
  await click(".ex-filters .btn");
  await click(".ex-filters .ex-options summary");
  await click(".ex-filters .platform-choices .check");
  await page.keyboard.press("Escape");
  assert.match(await page.locator(".ex-filters .btn").innerText(), /Filters \(1\)/);
  await click(".ex-filters .btn");
  await click(".ex-filter-head button");
  await page.keyboard.press("Escape");
  for (const width of [1100, 881, 737, 390, 320]) {
    await page.setViewportSize({ width, height: width < 700 ? 844 : 670 });
    await shot("flows-" + width);
    await click("[data-journey=desktop]");
    await click(".ex-actions .ex-primary");
    await shot("next-" + width);
    await click(".ex-side .ex-action");
  }
  await context.close();

  const agent = resolve("crates/serve/tests/agent.py");
  const child = spawn(process.env.ROSETTA_BIN || "target/debug/rosetta",
    ["atlas", "serve", "fixtures/governed/repo", "--port", "0"],
    { env: { ...process.env, ROSETTA_CODEX: agent, ROSETTA_OPENCODE: agent }, stdio: ["ignore", "ignore", "pipe"] });
  try {
    const url = await new Promise((ok, fail) => {
      let log = "";
      const timer = setTimeout(() => fail(Error("No live server URL")), 30000);
      child.on("error", fail);
      child.on("exit", () => { clearTimeout(timer); fail(Error(log)); });
      child.stderr.on("data", chunk => {
        log += chunk;
        const match = log.match(/http:\/\/localhost:[0-9]+\//);
        if (match) { clearTimeout(timer); ok(match[0]); }
      });
    });
    const p = await browser.newPage();
    p.on("pageerror", e => errors.push(e.message));
    p.setDefaultTimeout(12000);
    await p.goto(url);
    await p.click(".ask-open");
    for (const provider of ["codex","opencode"]) {
      await p.selectOption(".ask-providers select", provider);
      await p.click(".ask-providers button");
      await p.fill(".ask-compose textarea", "Which service?");
      await p.click(".ask-send");
      await p.waitForSelector(".ask-links button");
      assert.equal(await p.locator(".ask-links button").count(), 1);
      assert.ok(!p.url().includes("service"));
      await p.fill(".ask-compose textarea", "Tell me more");
      await p.keyboard.press("Enter");
      await p.getByText("Turn 2.", {exact: false}).waitFor();
      await p.fill(".ask-compose textarea", "wait");
      await p.click(".ask-send");
      await p.click(".ask-stop");
      await p.getByText("Stopped", {exact: true}).waitFor();
      await p.locator(".ask-links button").first().click();
      assert.match(p.url(), /sel=/);
      await p.click(".ask-open");
      await p.click(".ask-providers button");
      await p.getByText("Choose a local agent").waitFor();
      assert.equal(await p.locator(".ask-user").count(), 0);
    }
    await p.close();
  } finally { child.kill(); }
  assert.deepEqual(errors, []);
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM, args: ["--enable-unsafe-swiftshader"] });
  try { await smoke(browser, process.argv[2]); }
  finally { await browser.close(); }
  console.log("Explorer offline and live smoke checks passed");
})().catch(err => { console.error(err); process.exitCode = 1; });
