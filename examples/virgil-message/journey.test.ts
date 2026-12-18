import { expect, test } from "bun:test";
import { capability, correction, flow, locate, steps } from "./journey";

test("source inspection requires the named call at its pinned line", () => {
  for (const step of steps) {
    for (const anchor of [step, step.infra]) {
      if (!anchor) continue;
      const call = "\n".repeat(anchor.line - 1) + anchor.symbol + "()";
      expect(locate(anchor, call)).toBe(anchor.line);
      expect(() => locate(anchor, "\n" + call)).toThrow("Cannot verify");
      expect(() => locate(anchor, call.slice(0, -2))).toThrow("Cannot verify");
    }
  }
});

test("the proposed flow returns to Door before conditional publication", () => {
  const route = flow.steps.map(step => step.node);
  expect([...new Set(route)]).toEqual(capability.parts);
  expect(route.slice(-3)).toEqual(["postgres", "door", "edge"]);
  expect(steps.at(-1)?.gap).toBeTruthy();
  expect(capability.status).toBe("proposed");
  expect(correction.value).not.toBe(capability.purpose);
});
