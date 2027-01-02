import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { decision, plan, TIME_TO_SEE, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const berth = plan("ferry", [decision("berth")]);
const other = plan("tug", [decision("tide")]);
const said = (page) => page.locator("#sent .unsent");

async function typed(t, how, button, words, plans = [berth]) {
  const window = await vega(t, { plans }, { how });
  await window.page.getByRole("button", { name: button }).click();
  await window.page.locator("#calls input.own").fill(words);
  await window.page.waitForTimeout(TIME_TO_SEE);
  return window;
}

describe("a card that its worker takes away", { concurrency: 2 }, () => {
  for (const how of [PHONE, DESKTOP]) {
    for (const [what, button] of [["a question to the worker", /^Ask/], ["an answer in your own words", /In your own words/]]) {
      test(`at ${how.viewport.width} px, ${what} that was typed is still there to read`, async (t) => {
        const { page, show, settled, acts } = await typed(t, how, button, "the outer buoy");
        show({ plans: [] });
        await said(page).waitFor();
        assert.match(await said(page).innerText(), /^Not sent: “the outer buoy”\. ferry no longer asks this\./);
        assert.equal(await page.locator("#calls .call").count(), 0);
        const { x, width } = await said(page).boundingBox();
        assert.ok(x >= 0 && x + width <= how.viewport.width);
        await said(page).getByRole("button", { name: "Dismiss" }).click();
        await settled();
        assert.equal(await said(page).count(), 0);
        assert.deepEqual(acts.filter(({ op }) => op !== "opened"), []);
      });
    }
  }

  test("nothing is said when nothing was typed", async (t) => {
    const { page, show, settled } = await vega(t, { plans: [berth, other] }, { how: DESKTOP });
    show({ plans: [other] });
    await settled();
    assert.equal(await said(page).count(), 0);
    assert.equal(await page.locator("#calls .call").count(), 1);
  });

  test("words beside the choice you made are not called back", async (t) => {
    const { page, told, show, settled } = await typed(t, DESKTOP, /In your own words/, "the outer buoy");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator(".choice").first().click();
    await told("hold");
    show({ plans: [], held: null });
    await settled();
    assert.equal(await said(page).count(), 0);
  });

  test("a card that comes back has its words in its field again", async (t) => {
    const { page, show } = await typed(t, DESKTOP, /^Ask/, "How heavy is the load?");
    show({ plans: [] });
    await said(page).waitFor();
    show({ plans: [berth] });
    await page.locator("#calls input.own").waitFor();
    assert.equal(await page.locator("#calls input.own").inputValue(), "How heavy is the load?");
    assert.equal(await said(page).count(), 0);
  });
});
