import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";
import { OPEN, TIME_TO_SEE, decision, htmlPlan, option, plan, reviewing, root, said, vega } from "./support.mjs";

const NARROW = [[360, 740], [390, 844], [768, 1024]];
const TALL_ENOUGH_FOR_THE_WHOLE_BAR = { width: 390, height: 1600 };
const WIDE = [[1280, 800], [1920, 1080]];
const FOLDED_AT_MOST = 60;
const TOUCH_TARGET = 44;
const LONG_PAGE = `<body style="margin:0;font:16px/1.5 sans-serif">${Array.from({ length: 80 }, (_, n) => `<p>Line ${n + 1} of the page.</p>`).join("")}<p id="last" style="margin:0">The last line of the page.</p></body>`;
const choices = [option("A", "Everyone who opened the report this year"), option("B", "Only the people who exported it"), option("C", "Nobody until the team has said")];
const asked = plan("one", [decision("who-counts", choices), decision("when"), decision("where")], { artifact: "plan", revision: 1 });

const card = (page) => page.locator("#page > .over");
const fold = (page) => card(page).getByRole("button", { name: "Decision 1 of 3 · Who counts" });

async function onPage(t, [width, height], isTouch, more = {}) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const opened = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { body: LONG_PAGE, how, ...more });
  const { page } = opened;
  const open = page.getByRole("button", { name: OPEN });
  await (isTouch ? open.tap() : open.click());
  await page.frameLocator("#page iframe").locator("#last").waitFor({ state: "attached" });
  await card(page).locator(".opt").first().waitFor();
  await opened.settled();
  return opened;
}

const PICTURE = '<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="800"><rect width="1600" height="800" fill="#345"/></svg>';
const HOLDER = '<!DOCTYPE html><meta name="viewport" content="width=device-width"><body style="margin:0"><iframe src="shown" style="display:block;width:100vw;height:100vh;border:0"></iframe>';
const SHOWN = { film: ["video", "demo.mp4"], picture: ["img", "shot.png"] };

async function onViewer(t, what, [width, height], isTouch) {
  const [tag, path] = SHOWN[what];
  const viewer = (await readFile(new URL("media.html", root), "utf8")).replaceAll("KIND", tag);
  const shown = { ...htmlPlan, title: "Demo", path, copies: [{ ...htmlPlan.copies[0], places: true }] };
  const before = (page) => page.route("**/worker/**", (route) => {
    const request = route.request();
    if (request.resourceType() !== "document") return route.fulfill({ contentType: "image/svg+xml", body: PICTURE });
    return route.fulfill({ contentType: "text/html", body: request.url().endsWith("/shown") ? viewer : HOLDER });
  });
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const opened = await vega(t, { plans: [asked], artifacts: [shown], reads: true }, { before, how });
  const open = opened.page.getByRole("button", { name: OPEN });
  await (isTouch ? open.tap() : open.click());
  const inViewer = opened.page.frameLocator("#page iframe").frameLocator("iframe");
  await inViewer.locator("#over").waitFor({ state: "attached" });
  await card(opened.page).locator(".opt").first().waitFor();
  await opened.settled();
  return { ...opened, inViewer };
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

  test("a line under the bar that comes late moves the bar and lets no press through until the bar is still", async (t) => {
    let letThrough;
    const isLate = new Promise((resolve) => (letThrough = resolve));
    const before = (page) => page.route("**/page/**", async (route) => {
      await isLate;
      await route.continue();
    });
    const how = { viewport: TALL_ENOUGH_FOR_THE_WHOLE_BAR, hasTouch: true, isMobile: true };
    const { page, acts, told, until, settled } = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { body: LONG_PAGE, how, before });
    await page.getByRole("button", { name: OPEN }).tap();
    await card(page).locator(".opt").first().waitFor();
    await page.waitForTimeout(TIME_TO_SEE);
    const early = await rects(page);
    letThrough();
    await until("the bar to move", async () => (await rects(page)).card.top !== early.card.top);
    await card(page).locator(".opt").nth(1).tap();
    await settled();
    assert.deepEqual(acts, []);
    await page.waitForTimeout(TIME_TO_SEE);
    await card(page).locator(".opt").nth(1).tap();
    assert.equal((await told("pick")).key, "B");
  });

  test("a press right after the one that unfolded the bar lands on no choice that came under the finger", async (t) => {
    const { page, acts, told, settled } = await onPage(t, NARROW[0], true);
    const choice = await card(page).locator(".opt").nth(1).boundingBox();
    const onChoice = [choice.x + choice.width / 2, choice.y + choice.height / 2];
    await fold(page).tap();
    await settled();
    await page.waitForTimeout(TIME_TO_SEE);
    const { x, y, height } = await fold(page).boundingBox();
    await page.touchscreen.tap(x + 30, y + height / 2);
    await page.touchscreen.tap(...onChoice);
    await settled();
    assert.equal(await fold(page).getAttribute("aria-expanded"), "true");
    assert.equal(await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest(".opt"), onChoice), true, "a choice came under the finger");
    assert.deepEqual(acts, []);
    await page.waitForTimeout(TIME_TO_SEE);
    await page.touchscreen.tap(...onChoice);
    assert.equal((await told("pick")).item, "who-counts");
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

  test("beside an open pane the page is too narrow for a column, and the card is a bar that folds", async (t) => {
    const { page, settled } = await onPage(t, [1100, 800], false);
    await card(page).getByRole("button", { name: "Ask about this decision" }).click();
    await page.locator("#pane").waitFor();
    await settled();
    const { card: over, frame, view } = await rects(page);
    assert.ok(view.width < 900, `the page is ${view.width} wide`);
    assert.ok(frame.bottom <= over.top + 1 && over.width >= 320, JSON.stringify({ over, frame }));
    assert.equal(await fold(page).isVisible(), true);
    await fold(page).click();
    assert.equal(await fold(page).getAttribute("aria-expanded"), "false");
    assert.ok((await rects(page)).card.height <= FOLDED_AT_MOST);
  });

  test("a line that a page asks with comes and goes above the frame and moves no choice beside it", async (t) => {
    const { page, settled } = await onPage(t, WIDE[0], false, { asks: ["api.example.com"] });
    const line = page.getByText("This page asks to reach api.example.com");
    await line.waitFor();
    const first = () => card(page).locator(".opt").first().boundingBox();
    const [withLine, framed] = [await first(), (await rects(page)).frame];
    await page.getByRole("button", { name: "No", exact: true }).click();
    await line.waitFor({ state: "detached" });
    await settled();
    assert.deepEqual(await first(), withLine);
    assert.ok((await rects(page)).frame.height > framed.height, "the frame took the room of the line");
  });

  test("the fold keeps the focus when the plan is drawn again", async (t) => {
    const { page, show, settled } = await onPage(t, NARROW[1], true);
    await fold(page).focus();
    show({ plans: [{ ...asked, picks: { when: "A" } }] });
    await card(page).locator(".opt").first().waitFor();
    await page.locator("#steps").getByText("✓ A · When").waitFor();
    await settled();
    assert.equal(await page.evaluate(() => document.activeElement?.className), "fold");
  });

  for (const what of Object.keys(SHOWN)) {
    for (const [size, isTouch] of [[NARROW[1], true], [WIDE[0], false]]) {
      test(`a ${what} in VEGA's viewer ends where the card begins at ${size.join("x")}`, async (t) => {
        const { page } = await onViewer(t, what, size, isTouch);
        const { card: over, frame, view } = await rects(page);
        assert.ok(!meet(over, frame), JSON.stringify({ over, frame }));
        assert.ok(isTouch ? frame.height >= view.height * 0.45 : frame.width >= view.width * 0.55, JSON.stringify({ frame, view }));
      });
    }
  }

  test("the offer to comment on a spot of a picture is not under the card on a phone", async (t) => {
    const { page, inViewer } = await onViewer(t, "picture", NARROW[1], true);
    await inViewer.locator("#over").tap();
    const offer = page.locator(".ask-here");
    await offer.getByRole("button", { name: "Comment" }).waitFor();
    const [{ x, y, width, height }, { card: over, frame }] = [await offer.boundingBox(), await rects(page)];
    const offered = { left: x, top: y, right: x + width, bottom: y + height };
    assert.ok(!meet(offered, over), JSON.stringify({ offered, over }));
    assert.ok(!meet(over, frame), JSON.stringify({ over, frame }));
    assert.equal(await page.evaluate(({ x, y }) => !!document.elementFromPoint(x, y)?.closest(".ask-here"), { x: x + 4, y: y + 4 }), true);
  });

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

const send = (page) => page.locator("#done .go-send");
const THEN_ENTER = "Or answer in your own words, then Enter";
const look = (page) => send(page).evaluate((press) => {
  const main = document.body.appendChild(document.createElement("i"));
  main.style.background = "var(--accent)";
  const colours = { background: getComputedStyle(press).backgroundColor, main: getComputedStyle(main).backgroundColor, opacity: getComputedStyle(press).opacity };
  main.remove();
  return { ...colours, isDisabled: press.hasAttribute("disabled") };
});

describe("the button that sends is the next step only when every decision has an answer", { concurrency: 2 }, () => {
  test("with none of three answered on a phone it is disabled and quiet, and with all three it is the main button and sends", async (t) => {
    const { page, told, settled } = await onPage(t, NARROW[1], true);
    assert.equal(await page.locator("#done .said > span:not(.later)").innerText(), "0 of 3 answered.");
    const open = await look(page);
    assert.equal(open.isDisabled, true);
    assert.notEqual(open.background, open.main, "it has the colour of the main button");
    assert.equal(open.opacity, "1", "its words are faded");
    for (const at of [1, 2, 3]) {
      await page.waitForTimeout(TIME_TO_SEE);
      await card(page).locator(".opt").first().tap();
      await told("pick", at);
      await settled();
      if (at < 3) await card(page).getByRole("button", { name: "Next decision" }).tap();
      if (at < 3) await card(page).getByRole("button", { name: new RegExp(`^Decision ${at + 1} of 3`) }).waitFor();
    }
    await page.locator("#done .go-send:enabled").waitFor();
    const done = await look(page);
    assert.equal(done.isDisabled, false);
    assert.equal(done.background, done.main);
    await page.waitForTimeout(TIME_TO_SEE);
    await send(page).tap();
    assert.deepEqual((await told("hold")).actions, [{ op: "send", plan: "one", version: "v1", answers: { "who-counts": "A", when: "A", where: "A" } }]);
  });

  test("a written plan at a desk has the same quiet button until its decision is answered", async (t) => {
    const { page, told, settled } = await reviewing(t);
    const open = await look(page);
    assert.equal(open.isDisabled, true);
    assert.notEqual(open.background, open.main, "it has the colour of the main button");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator("#review .opt").first().click();
    await told("pick");
    await page.locator("#done .go-send:enabled").waitFor();
    await settled();
    assert.equal((await look(page)).background, open.main);
  });

  test("the field for own words does not name Enter on a touch screen", async (t) => {
    const { page } = await onPage(t, NARROW[1], true);
    assert.equal(await card(page).locator("input.own").getAttribute("placeholder"), "Or answer in your own words");
  });

  test("the field for own words names Enter at a desk", async (t) => {
    const { page } = await onPage(t, WIDE[0], false);
    assert.equal(await card(page).locator("input.own").getAttribute("placeholder"), THEN_ENTER);
  });
});
