// Build the viewer with esbuild.
//
//   dist/app.js, dist/app.css   served app with lazy 3D modules
//   dist/atlas-fonts.css        lettering loaded by the detailed Atlas
//   dist/standalone.js          offline viewer including the software cutaway
//   --tests                      also bundle test/*.test.ts into dist-test/
import * as esbuild from "esbuild";
import { readdirSync, rmSync } from "node:fs";

const common = {
  bundle: true,
  minify: true,
  target: "es2022",
  // Preserve Three's shader sources as escaped strings in checked-in bundles.
  supported: { "template-literal": false },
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
  entryPoints: { app: "src/viewer.css", "atlas-fonts": "src/atlas-fonts.css" },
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
