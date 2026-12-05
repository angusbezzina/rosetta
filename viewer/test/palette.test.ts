// Contrast checks for every encoding in both themes (E6.6).
import { test } from "node:test";
import assert from "node:assert/strict";
import { ARCHETYPES, ICON, THEMES, contrast } from "../src/palette";

for (const [name, t] of Object.entries(THEMES)) {
  test(`${name}: text meets 4.5:1 on cards, regions and the page`, () => {
    for (const bg of [t.surface, t.region, t.bg]) {
      assert.ok(contrast(t.fg, bg) >= 4.5, `fg on ${bg}: ${contrast(t.fg, bg).toFixed(2)}`);
      assert.ok(contrast(t.muted, bg) >= 4.5, `muted on ${bg}: ${contrast(t.muted, bg).toFixed(2)}`);
    }
  });
  test(`${name}: every archetype colour meets 3:1 on cards and regions`, () => {
    for (const a of ARCHETYPES) {
      for (const bg of [t.surface, t.region]) {
        const c = contrast(t.arch[a], bg);
        assert.ok(c >= 3, `${a} on ${bg}: ${c.toFixed(2)}`);
      }
    }
  });
  test(`${name}: edges and region outlines meet 3:1`, () => {
    assert.ok(contrast(t.edge, t.bg) >= 3);
    assert.ok(contrast(t.edge, t.region) >= 3);
    assert.ok(contrast(t.regionStroke, t.bg) >= 3, `region stroke ${contrast(t.regionStroke, t.bg).toFixed(2)}`);
    assert.ok(contrast(t.accent, t.surface) >= 3);
  });
}

test("every archetype has its own symbol", () => {
  const glyphs = new Set(ARCHETYPES.map((a) => JSON.stringify(ICON[a])));
  assert.equal(glyphs.size, ARCHETYPES.length);
});
