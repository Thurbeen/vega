import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { OPEN, TIME_TO_SEE, decision, htmlPlan, option, plan, said, vega } from "./support.mjs";

const NARROW = [[360, 740], [390, 844], [768, 1024]];
const WIDE = [[1280, 800], [1920, 1080]];
const FOLDED_AT_MOST = 60;
const TOUCH_TARGET = 44;
const LONG_PAGE = `<body style="margin:0;font:16px/1.5 sans-serif">${Array.from({ length: 80 }, (_, n) => `<p>Line ${n + 1} of the page.</p>`).join("")}<p id="last" style="margin:0">The last line of the page.</p></body>`;
const choices = [option("A", "Everyone who opened the report this year"), option("B", "Only the people who exported it"), option("C", "Nobody until the team has said")];
const asked = plan("one", [decision("who-counts", choices), decision("when"), decision("where")], { artifact: "plan", revision: 1 });

const card = (page) => page.locator("#page > .over");
const fold = (page) => card(page).getByRole("button", { name: "Decision 1 of 3 · Who counts" });

async function onPage(t, [width, height], isTouch) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const opened = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { body: LONG_PAGE, how });
  const { page } = opened;
  const open = page.getByRole("button", { name: OPEN });
  await (isTouch ? open.tap() : open.click());
  await page.frameLocator("#page iframe").locator("#last").waitFor({ state: "attached" });
  await card(page).locator(".opt").first().waitFor();
  await opened.settled();
  return opened;
}

const rects = (page) => page.evaluate(() => {
  const rect = (where) => {
    const { left, top, right, bottom, width, height } = document.querySelector(where).getBoundingClientRect();
    return { left, top, right, bottom, width, height };
  };
  return { card: rect("#page > .over"), frame: rect("#page iframe"), view: rect("#page") };
});

const meet = (one, other) => one.left < other.right && other.left < one.right && one.top < other.bottom && other.top < one.bottom;

async function endOfPage(page) {
  const inner = page.frameLocator("#page iframe");
  await inner.locator("body").evaluate(() => scrollTo(0, document.documentElement.scrollHeight));
  const last = await inner.locator("#last").evaluate((line) => {
    const { top, bottom } = line.getBoundingClientRect();
    return { top, bottom, height: innerHeight, isAtEnd: Math.ceil(scrollY + innerHeight) >= document.documentElement.scrollHeight };
  });
  const isUncovered = await page.evaluate(({ top, bottom }) => {
    const frame = document.querySelector("#page iframe");
    const { left, right, top: above } = frame.getBoundingClientRect();
    const at = above + (top + bottom) / 2;
    return [left + 8, (left + right) / 2, right - 24].every((x) => document.elementFromPoint(x, at) === frame);
  }, last);
  return { last, isUncovered };
}

describe("the choices of a page take room beside or under it and never lie over it", { concurrency: 2 }, () => {
  for (const size of NARROW) {
    test(`under the page at ${size.join("x")}: the frame ends where the card begins and keeps its half`, async (t) => {
      const { page } = await onPage(t, size, true);
      const { card: over, frame, view } = await rects(page);
      assert.ok(!meet(over, frame), JSON.stringify({ over, frame }));
      assert.ok(frame.bottom <= over.top + 1, JSON.stringify({ over, frame }));
      assert.ok(frame.height >= view.height * 0.45, `the frame keeps ${frame.height} of ${view.height}`);
      assert.ok(over.bottom <= view.bottom + 1 && over.left >= view.left - 1 && over.right <= view.right + 1, JSON.stringify({ over, view }));
    });

    test(`under the page at ${size.join("x")}: the card folds to one line and opens again, and still answers`, async (t) => {
      const { page, told, settled } = await onPage(t, size, true);
      const open = await rects(page);
      assert.equal(await fold(page).getAttribute("aria-expanded"), "true");
      assert.ok((await fold(page).boundingBox()).height >= TOUCH_TARGET, "the fold is high enough to touch");
      await fold(page).tap();
      await settled();
      const folded = await rects(page);
      assert.equal(await fold(page).getAttribute("aria-expanded"), "false");
      assert.ok(folded.card.height <= FOLDED_AT_MOST, `folded it is ${folded.card.height} high`);
      assert.ok(folded.frame.height > open.frame.height, JSON.stringify({ open: open.frame, folded: folded.frame }));
      assert.ok(!meet(folded.card, folded.frame), JSON.stringify(folded));
      assert.equal(await card(page).locator(".opt").first().isVisible(), false);
      await fold(page).tap();
      await settled();
      assert.equal(await fold(page).getAttribute("aria-expanded"), "true");
      assert.deepEqual(await rects(page), open);
      await page.waitForTimeout(TIME_TO_SEE);
      await card(page).locator(".opt").nth(1).tap();
      assert.deepEqual(await told("pick"), { op: "pick", plan: "one", version: "v1", item: "who-counts", key: "B" });
      await card(page).getByRole("button", { name: "Next decision" }).tap();
      await card(page).getByRole("button", { name: "Decision 2 of 3 · When" }).waitFor();
      await page.waitForTimeout(TIME_TO_SEE);
      await card(page).locator("input.own").tap();
      await page.keyboard.insertText("on Monday");
      await page.keyboard.press("Enter");
      assert.equal((await told("own")).text, "on Monday");
      assert.equal(await card(page).locator("input.own").isVisible(), true);
    });
  }

  test("a reply that moves the bar under the page lets no press through until the bar is still", async (t) => {
    const { page, acts, show, told, until, settled } = await onPage(t, NARROW[0], true);
    await page.waitForTimeout(TIME_TO_SEE);
    const before = await rects(page);
    show({ busy: true, asking: "make the exports faster", answers: [{ id: 1, who: "vega", text: "Two started.", blocks: [said("Two workers started, and both of them write to the same table for now.")] }] });
    await until("the bar to move", async () => (await rects(page)).card.top !== before.card.top);
    await card(page).locator(".opt").nth(1).tap();
    const after = await rects(page);
    assert.ok(!meet(after.card, after.frame), JSON.stringify(after));
    await settled();
    assert.deepEqual(acts, []);
    await page.waitForTimeout(TIME_TO_SEE);
    await card(page).locator(".opt").nth(1).tap();
    assert.equal((await told("pick")).key, "B");
  });

  for (const size of WIDE) {
    test(`beside the page at ${size.join("x")}: the frame ends where the card begins and keeps most of the width`, async (t) => {
      const { page, told } = await onPage(t, size, false);
      const { card: over, frame, view } = await rects(page);
      assert.ok(!meet(over, frame), JSON.stringify({ over, frame }));
      assert.ok(frame.right <= over.left + 1, JSON.stringify({ over, frame }));
      assert.ok(frame.width >= view.width * 0.55, `the frame keeps ${frame.width} of ${view.width}`);
      assert.ok(over.width >= 380 && over.width <= 460, `the card is ${over.width} wide`);
      assert.equal(await card(page).getByRole("button", { name: /^Decision 1 of 3/ }).count(), 0);
      await page.waitForTimeout(TIME_TO_SEE);
      await card(page).locator(".opt").first().click();
      assert.equal((await told("pick")).key, "A");
    });
  }

  for (const [size, isTouch] of [...NARROW.map((size) => [size, true]), ...WIDE.map((size) => [size, false])]) {
    test(`the end of the page can be read at ${size.join("x")}`, async (t) => {
      const { page } = await onPage(t, size, isTouch);
      const { last, isUncovered } = await endOfPage(page);
      const { card: over, frame } = await rects(page);
      assert.ok(last.isAtEnd, "the page is at its end");
      assert.ok(last.top >= 0 && last.bottom <= last.height + 1, JSON.stringify(last));
      assert.ok(isUncovered, "nothing lies over the last line");
      assert.ok(!meet(over, frame), JSON.stringify({ over, frame }));
    });
  }
});
