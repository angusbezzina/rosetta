/** Exercise the unmodified local Atlas viewer. Captures include private source. */
import { existsSync, mkdirSync, realpathSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { chromium, type Browser } from "playwright-core";
import type { FocusedView } from "../../packages/atlas-viewer/src/types.ts";
import { capabilityId, flow, revision } from "./journey";

export function launchBrowser() {
  const executablePath = process.env.CHROME_PATH;
  return chromium.launch({
    ...(executablePath ? { executablePath } : { channel: "chrome" }),
    args: ["--enable-unsafe-swiftshader"],
  });
}

export function captureDirectory(path: string) {
  mkdirSync(path, { recursive: true, mode: 0o700 });
  const directory = realpathSync(path);
  for (let dir = directory; dir !== dirname(dir); dir = dirname(dir)) {
    if (existsSync(join(dir, ".git"))) throw new Error("Keep private captures outside Git checkouts.");
  }
  return directory;
}

async function rehearse(browser: Browser, url: URL, directory: string, width: number, height: number) {
  const page = await browser.newPage({ viewport: { width, height } });
  const capture = (step: string) => page.screenshot({ path: join(directory, `baseline-${width}-${step}.png`) });
  await page.goto(url.href);
  await page.locator("[data-atlas-id]").first().waitFor();
  await capture("overview");

  // The numbered flow is a separate view from the capability of the same name.
  await page.locator('[data-action="menu"]').click();
  await page.locator(`[data-view="${flow.id}"]`).click();
  const stations = page.locator(".virgil-atlas-canvas:not([hidden]) [data-atlas-id]");
  await stations.first().waitFor();
  const route = await stations.evaluateAll((nodes) => {
    const frame = document.querySelector("figure")!.getBoundingClientRect();
    const inFrame = nodes.filter((node) => {
      const box = node.getBoundingClientRect();
      return box.left >= frame.left && box.right <= frame.right && box.top >= frame.top && box.bottom <= frame.bottom;
    });
    return { parts: nodes.length, fullyInFrame: inFrame.length };
  });
  await capture("flow");

  // Observe the viewer's own responses while using the same controls as a reader.
  async function select(control: string, value: string): Promise<FocusedView> {
    const [response] = await Promise.all([
      page.waitForResponse((r) => new URL(r.url()).pathname === "/focus.json"),
      page.getByLabel(control).selectOption(value),
    ]);
    if (!response.ok()) throw new Error(`Atlas focus failed (${response.status()})`);
    await page.getByLabel("Detail level").waitFor();
    await page.locator("[data-atlas-id], .virgil-atlas-connection-intro").first().waitFor();
    return response.json();
  }

  const focus = await select("Explore a capability", capabilityId);
  const capability = focus.capabilities[0];
  if (capability?.id !== capabilityId || focus.snapshot.head !== revision) throw new Error("Expected the pinned Send a message capability");
  const part = focus.nodes.find((node) => node.id === capability.parts[0]);
  const target = capability.implementation.find((link) => link.part === part?.id);
  if (!part || !target?.symbol) throw new Error("Expected a responsible part and a named send target");
  const panel = page.locator(".rosetta-detail");
  const source = panel.locator(".rosetta-evidence").filter({ hasText: target.path }).first();
  const mode = await page.locator(".virgil-atlas-connection-list").isVisible() ? "list" : "diagram";
  const sourceInPanelAtCapability = await source.count() > 0;
  await capture("capability");

  const implementation = await select("Detail level", "implementation");
  if (implementation.query.level !== "implementation" || implementation.snapshot.fingerprint !== focus.snapshot.fingerprint) {
    throw new Error("Expected implementation on the same snapshot");
  }
  await capture("implementation");
  const openedPanel = !await panel.isVisible();
  if (openedPanel) await page.getByRole("button", { name: "Details & evidence" }).click();
  if (await panel.locator("h2").textContent() !== part.label) throw new Error("Selection changed across levels");
  const [read] = await Promise.all([
    page.waitForResponse("**/evidence/read"),
    source.locator("summary").click(),
  ]);
  if (!read.ok()) throw new Error(`Source preview failed (${read.status()})`);
  const preview = source.locator("pre").filter({ hasText: target.symbol });
  await preview.waitFor();
  await source.scrollIntoViewIfNeeded();
  await capture("source");

  // Measure the extra search needed after Open source, then reveal the named call.
  const evidence = await preview.evaluate((pre, symbol) => {
    const text = pre.textContent!;
    const offset = text.indexOf(symbol);
    const range = document.createRange();
    range.setStart(pre.firstChild!, offset);
    range.setEnd(pre.firstChild!, offset + symbol.length);
    const call = range.getBoundingClientRect();
    const frame = pre.getBoundingClientRect();
    const visible = call.top >= frame.top && call.bottom <= frame.bottom && call.right <= frame.right;
    pre.scrollTop += call.top - frame.top - frame.height / 2;
    pre.scrollLeft += call.left - frame.left - frame.width / 2;
    return { line: text.slice(0, offset).split("\n").length, initiallyVisible: visible };
  }, target.symbol);
  await capture("call");
  await page.close();
  return {
    width, height, snapshot: focus.snapshot.fingerprint, route, mode, part: part.label, status: capability.status,
    capability: { nodes: focus.nodes.length, edges: focus.edges.length, sourceInPanelAtCapability },
    implementation: { nodes: implementation.nodes.length, edges: implementation.edges.length,
      linksDrawn: implementation.implementation_links.length, linksOmitted: implementation.omissions.implementation_links_not_drawn },
    openedPanel, evidence,
  };
}

if (import.meta.main) {
  const [, , address, output] = process.argv;
  if (!address || !output) throw new Error("Usage: bun baseline.ts <atlas-open-url> <private-capture-dir>");
  const url = new URL(address);
  if (url.protocol !== "http:" || !["localhost", "127.0.0.1"].includes(url.hostname)) {
    throw new Error("Use the loopback URL from rosetta atlas open");
  }
  const directory = captureDirectory(output);
  const browser = await launchBrowser();
  try {
    const desktop = await rehearse(browser, url, directory, 1440, 900);
    const narrow = await rehearse(browser, url, directory, 390, 844);
    writeFileSync(join(directory, "baseline.json"), JSON.stringify({ desktop, narrow }, null, 2) + "\n");
  } finally {
    await browser.close();
  }
}
