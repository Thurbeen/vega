import assert from "node:assert/strict";
import { test } from "node:test";
import { setup, three, vega } from "./support.mjs";

const withAClock = { before: (page) => page.clock.install() };
const A_PAUSE = 31_000;

test("the page tells VEGA that it is used, once in a while and not by itself", async (t) => {
  const { page, uses, until, settled } = await vega(t, { plans: three }, withAClock);
  await settled();
  assert.equal(uses.length, 0, "an open page alone is not in use");

  await page.keyboard.press("Shift");
  await until("a key", () => uses.length === 1);
  await page.mouse.move(40, 40);
  await page.mouse.wheel(0, 50);
  await settled();
  assert.equal(uses.length, 1, "more input right after is not told");

  for (const input of [() => page.mouse.move(90, 90), () => page.mouse.wheel(0, 50), () => page.mouse.down()]) {
    const before = uses.length;
    await page.clock.fastForward(A_PAUSE);
    await input();
    await until("input after a pause", () => uses.length === before + 1);
  }
  assert.deepEqual(uses[0], { op: "used" });
});

test("a page that is not in sight and the first screen are not in use", async (t) => {
  const first = await vega(t, setup("ask"));
  await first.page.keyboard.press("Shift");
  const hidden = await vega(t, { plans: three });
  await hidden.page.evaluate(() => Object.defineProperty(document, "hidden", { value: true }));
  await hidden.page.keyboard.press("Shift");
  await hidden.settled();
  assert.deepEqual([first.uses.length, hidden.uses.length], [0, 0]);
});
