import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { decision, plan, TIME_TO_SEE, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const berth = plan("ferry", [decision("berth")]);
const other = plan("tug", [decision("tide")]);
const said = (page) => page.locator("#sent .unsent");

async function typed(t, how, button, words, plans = [berth], more = {}) {
  const window = await vega(t, { plans }, { how, ...more });
  await window.page.getByRole("button", { name: button }).click();
  await window.page.locator("#calls input.own").fill(words);
  await window.page.waitForTimeout(TIME_TO_SEE);
  return window;
}

const both = plan("ferry", [decision("berth"), decision("tide")]);
const refused = (words) => ({ held: null, plans: [], unsent: [{ card: "ferry", said: `${words} · Request ferry`, why: "This question is no longer open." }] });

describe("a card that its worker takes away", { concurrency: 2 }, () => {
  for (const how of [PHONE, DESKTOP]) {
    for (const [what, button] of [["a question to the worker", /^Ask/], ["an answer in your own words", /In your own words/]]) {
      test(`at ${how.viewport.width} px, ${what} that was typed is still there to read`, async (t) => {
        const { page, show, settled, acts } = await typed(t, how, button, "the outer buoy");
        show({ plans: [] });
        await said(page).waitFor();
        assert.match(await said(page).innerText(), /^Not sent: “the outer buoy”\s+ferry no longer asks this\./);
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
    await settled();
    show({ held: null, plans: [{ ...berth, sending: true }] });
    await settled();
    show({ plans: [] });
    await settled();
    assert.equal(await said(page).count(), 0);
  });

  test("an answer that Fleet refuses because the question is closed is named once", async (t) => {
    const { page, told, show, settled } = await typed(t, DESKTOP, /In your own words/, "the outer buoy");
    await page.keyboard.press("Enter");
    await told("hold");
    await settled();
    show({ held: null, plans: [{ ...berth, sending: true }] });
    await settled();
    const unsent = [{ card: "ferry", said: "“the outer buoy” · Request ferry", why: "Fleet did not take the answers." }];
    show({ plans: [berth], unsent });
    await settled();
    show({ plans: [] });
    await settled();
    assert.equal(await said(page).count(), 1);
    await said(page).getByRole("button", { name: "Dismiss" }).click();
    await told("undo");
    await settled();
    assert.equal(await said(page).count(), 0);
  });

  test("words that wait for the other decisions of the card stay too", async (t) => {
    const { page, show, settled } = await vega(t, { plans: [both] }, { how: DESKTOP });
    await settled();
    show({ plans: [{ ...both, own: { berth: "the outer buoy" } }] });
    await settled();
    show({ plans: [] });
    await said(page).getByText("the outer buoy").waitFor();
    await said(page).getByRole("button", { name: "Dismiss" }).click();
    await settled();
    assert.equal(await said(page).count(), 0);
  });

  test("an answer refused after the close keeps the words its line cuts", async (t) => {
    const long = `Put it at the outer buoy, but only after ${"the harbour master ".repeat(4)}agrees.`;
    const { page, told, show, settled } = await typed(t, DESKTOP, /In your own words/, long);
    await page.keyboard.press("Enter");
    await told("hold");
    await settled();
    show({ plans: [] });
    await settled();
    show(refused(`“${long.slice(0, 59)}…”`));
    await said(page).getByText(long).waitFor();
  });

  test("a refused answer leaves the words of the other decision, also after its own Dismiss", async (t) => {
    const { page, told, show, settled } = await vega(t, { plans: [{ ...both, own: { berth: "the outer buoy" } }] }, { how: DESKTOP });
    await settled();
    await page.locator(".choice").first().click();
    await told("hold");
    await settled();
    show({ plans: [] });
    await settled();
    show(refused("“label A”"));
    await said(page).getByText("the outer buoy").waitFor();
    assert.equal(await said(page).count(), 2);
    await said(page).filter({ hasText: "label A" }).getByRole("button", { name: "Dismiss" }).click();
    await told("undo");
    await settled();
    assert.equal(await said(page).count(), 1);
    assert.match(await said(page).innerText(), /the outer buoy/);
  });

  test("all the words of one card are one line with one Dismiss", async (t) => {
    const { page, show, settled } = await typed(t, DESKTOP, /^Ask/, "How high is the tide?", [both]);
    show({ plans: [{ ...both, own: { berth: "the outer buoy" } }] });
    await settled();
    show({ plans: [] });
    await said(page).waitFor();
    assert.equal(await said(page).count(), 1);
    assert.match(await said(page).innerText(), /“the outer buoy”[^]*“How high is the tide\?”/);
  });

  test("a screen that was away says nothing about words it did not hold itself", async (t) => {
    const { page, show, settled } = await vega(t, { plans: [] }, { how: DESKTOP, before: (page) => page.addInitScript(() => {
      window.EventSource = class extends EventSource {
        constructor(...from) {
          super(...from);
          window.feed = this;
        }
      };
    }) });
    show({ plans: [{ ...both, own: { berth: "the outer buoy" } }] });
    await settled();
    await page.evaluate(() => window.feed.dispatchEvent(new Event("error")));
    show({ plans: [] });
    await settled();
    assert.equal(await said(page).count(), 0);
  });

  test("own words that another screen sent are not called back here", async (t) => {
    const { page, show, settled } = await vega(t, { plans: [berth] }, { how: DESKTOP });
    const answered = { ...berth, own: { berth: "the outer buoy" } };
    for (const next of [{ plans: [answered] }, { held: { card: "ferry", said: "“the outer buoy”", actions: [] } }, { held: null, plans: [{ ...answered, sending: true }] }, { plans: [] }]) {
      show(next);
      await settled();
    }
    assert.equal(await said(page).count(), 0);
  });

  test("own words that you take back after the question was closed stay", async (t) => {
    const { page, told, show, settled } = await typed(t, DESKTOP, /In your own words/, "the outer buoy");
    await page.keyboard.press("Enter");
    await told("hold");
    await settled();
    show({ plans: [] });
    await settled();
    assert.equal(await said(page).count(), 0);
    await page.getByRole("button", { name: "Undo" }).click();
    await said(page).getByText("the outer buoy").waitFor();
  });

  for (const [op, button] of [["hold", /In your own words/], ["query", /^Ask/]]) {
    test(`words of a refused ${op} stay when the close came first`, async (t) => {
      const refuses = async (act, _, show) => {
        if (act.op !== op) return "";
        show({ plans: [] });
        await new Promise((done) => setTimeout(done, 400));
        return "This question is no longer open.";
      };
      const { page } = await typed(t, DESKTOP, button, "the outer buoy", [berth], { refuses });
      await page.keyboard.press("Enter");
      await said(page).getByText("the outer buoy").waitFor();
    });
  }

  test("however long the words are, Dismiss is in sight", async (t) => {
    const { page, show } = await typed(t, { viewport: { width: 360, height: 640 }, hasTouch: true, isMobile: true }, /^Ask/, "How heavy is the load of grain? ".repeat(40));
    show({ plans: [] });
    await said(page).waitFor();
    const isSeen = await said(page).getByRole("button", { name: "Dismiss" }).evaluate((one) => {
      const { left, top, width, height } = one.getBoundingClientRect();
      return document.elementFromPoint(left + width / 2, top + height / 2) === one;
    });
    assert.ok(isSeen);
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
