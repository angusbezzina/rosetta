/** A disposable viewer shell. The pilot CLI still owns evidence, edits and undo. */
import { resolve } from "node:path";
import { revision } from "./journey";

const checkout = process.argv[2];
if (!checkout) throw new Error("Usage: bun serve.ts <prepared-checkout>");
const head = Bun.spawnSync(["git", "rev-parse", "HEAD"], { cwd: checkout });
if (head.stdout.toString().trim() !== revision) throw new Error("Prepare the pinned Virgil checkout first.");

const file = (path: string) => Bun.file(resolve(import.meta.dir, path));
const { outputs, success, logs } = await Bun.build({
  entrypoints: [resolve(import.meta.dir, "app.ts")],
  target: "browser",
});
if (!success) throw new AggregateError(logs);
const assets = new Map<string, Blob>([
  ["/", file("index.html")], ["/app.js", outputs[0]!],
  ["/style.css", file("style.css")], ["/cutaway.css", file("cutaway.css")],
  ["/sans.woff2", file("node_modules/@fontsource-variable/space-grotesk/files/space-grotesk-latin-wght-normal.woff2")],
  ["/mono.woff2", file("node_modules/@fontsource/ibm-plex-mono/files/ibm-plex-mono-latin-400-normal.woff2")],
]);

const binary = resolve(process.env.ROSETTA_BIN ?? resolve(import.meta.dir, "../../target/debug/rosetta"));
const cli = Bun.spawn([binary, "atlas", "open"], { cwd: checkout, stdout: "pipe", stderr: "inherit" });
process.on("exit", () => cli.kill());
for (const signal of ["SIGINT", "SIGTERM"] as const) process.on(signal, () => process.exit());
const { value } = await cli.stdout.getReader().read();
if (!value) throw new Error("Atlas exited before printing its loopback address.");
const atlas = new URL(new TextDecoder().decode(value).trim());

// Relay only this example's endpoints, preserving the CLI's origin and session checks.
const posts = new Set(["/evidence/read", "/curation/preview", "/curation/apply", "/curation/undo"]);
const server = Bun.serve({
  hostname: "127.0.0.1", port: 0, maxRequestBodySize: 65536,
  async fetch(request, server) {
    const path = new URL(request.url).pathname;
    const origin = request.headers.get("Origin");
    if (request.headers.get("Host") !== server.url.host || (origin && origin !== server.url.origin)) {
      return new Response("Local requests only", { status: 403 });
    }
    if (request.method === "GET") {
      if (path === "/atlas") return Response.redirect(atlas.href);
      if (path === "/session.json" || path === "/bundle.json") return fetch(new URL(path, atlas));
      const body = assets.get(path);
      if (body) return new Response(body, { headers: {
        "Cache-Control": "no-store",
        "Content-Security-Policy": "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'",
        "Referrer-Policy": "no-referrer",
      } });
    }
    if (request.method === "POST" && posts.has(path)) {
      const token = request.headers.get("X-Rosetta-Session");
      if (!token || origin !== server.url.origin || request.headers.get("Content-Type") !== "application/json") {
        return new Response("Local session required", { status: 403 });
      }
      return fetch(new URL(path, atlas), {
        method: "POST",
        headers: { Origin: atlas.origin, "Content-Type": "application/json", "X-Rosetta-Session": token },
        body: await request.arrayBuffer(),
      });
    }
    return new Response("Not found", { status: 404 });
  },
});
console.log("Message journey", server.url.href);
console.log("Original Atlas ", atlas.href);
await cli.exited;
server.stop(true);
