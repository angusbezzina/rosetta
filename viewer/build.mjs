// Build the viewer with esbuild.
//
//   dist/app.js, dist/app.css   the served app (ES modules; the 3D City is a
//                                separate chunk loaded only when it opens)
//   dist/standalone.js          the 2D Map alone, one script, for
//                                `rosetta atlas export --html`
//   --tests                      also bundle test/*.test.ts into dist-test/
import * as esbuild from "esbuild";
import { readdirSync, rmSync } from "node:fs";

const common = {
  bundle: true,
  minify: true,
  target: "es2022",
  legalComments: "none",
  logLevel: "warning",
};

rmSync("dist", { recursive: true, force: true });
await esbuild.build({
  ...common,
  entryPoints: { app: "src/main.ts" },
  outdir: "dist",
  format: "esm",
  splitting: true,
  chunkNames: "[name]-[hash]",
});
await esbuild.build({
  ...common,
  entryPoints: { standalone: "src/standalone.ts" },
  outdir: "dist",
  format: "iife",
});
await esbuild.build({
  ...common,
  entryPoints: { app: "src/styles.css" },
  outdir: "dist",
  // The lettering face travels inside the stylesheet: an export is one file.
  loader: { ".woff2": "dataurl" },
});

if (process.argv.includes("--tests")) {
  rmSync("dist-test", { recursive: true, force: true });
  const tests = readdirSync("test")
    .filter((f) => f.endsWith(".test.ts"))
    .map((f) => `test/${f}`);
  await esbuild.build({
    ...common,
    minify: false,
    entryPoints: tests,
    outdir: "dist-test",
    platform: "node",
    format: "esm",
    outExtension: { ".js": ".mjs" },
    packages: "external",
  });
}
