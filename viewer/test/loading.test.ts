import { test } from "node:test";
import assert from "node:assert/strict";
import { fetchBundle } from "../src/loading";
import { fixture } from "./helpers";

test("the loader reports progress until the first complete live revision", async (t) => {
  const b = fixture();
  const frames = [
    Response.json({ message: "Finding files", elapsed_ms: 0 }, { status: 202 }),
    Response.json({ message: "Linking", elapsed_ms: 1012 }, { status: 202 }),
    Response.json(b, { headers: { "x-rosetta-rev": "3" } }),
  ];
  const fetch = t.mock.method(globalThis, "fetch", async () => frames.shift()!);
  const messages: string[] = [];
  let delays = 0;
  const result = await fetchBundle(p => messages.push(p.message), async () => { delays++; });
  assert.deepEqual(result, { bundle: b, rev: 3 });
  assert.deepEqual(messages, ["Finding files", "Linking"]);
  assert.equal(delays, 2);
  assert.equal(fetch.mock.callCount(), 3);
});

test("an unsuccessful server response stops polling", async (t) => {
  const fetch = t.mock.method(globalThis, "fetch", async () => new Response(null, { status: 500 }));
  await assert.rejects(fetchBundle(() => assert.fail("error is not progress")), /HTTP 500/);
  assert.equal(fetch.mock.callCount(), 1);
});
