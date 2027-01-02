import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { ASK, OPEN, TIME_TO_SEE, decision, htmlPlan, openCard, option, plan, said, vega } from "./support.mjs";

const PHONE = [390, 844];
const NARROW = [[360, 740], PHONE, [768, 1024]];
const DESKTOP = [1280, 800];
const PHONES = [[360, 740], PHONE, [430, 932], [740, 360], [844, 390], [932, 430]];
const TOUCH_TARGET = 44;
const ONE_LINE_AT_MOST = 46;
const SCENE = '<body style="margin:0;height:100vh;background:linear-gradient(#27496d,#e8a87c);font:16px/1.5 sans-serif;color:#fff"><p id="last" style="position:absolute;bottom:0;margin:0;padding:12px">The harbour at dusk, seen from the east pier.</p></body>';
const LONG_PAGE = `<body style="margin:0">${"<p>The harbour at dusk.</p>".repeat(90)}<p id="last">The east pier.</p></body>`;
const scrollPage = async (page, by) => (await (await page.locator("#page iframe").elementHandle()).contentFrame()).evaluate((by) => scrollBy(0, by), by);
const END_OF_CAPTION = "the numbers behind each of them.";
const SUMMARY = `how the readers of the yearly report are counted, with the three decisions that are still open and ${END_OF_CAPTION}`;
const choices = [option("A", "Everyone who opened the report this year"), option("B", "Only the people who exported it"), option("C", "Nobody until the team has said")];
const IDS = ["who-counts-as-a-reader", "when-the-count-starts", "where-the-numbers-show"];
const asked = plan("one", [decision(IDS[0], choices), decision(IDS[1]), decision(IDS[2])], { artifact: "plan", revision: 1 });
const shown = { ...htmlPlan, copies: [{ ...htmlPlan.copies[0], summary: SUMMARY }] };

const BANDS = { header: "#steps", asks: "#page > .asks", frame: "#page iframe", bar: "#page > .over", caption: "#page > .about:not(.asks)", send: "#done", field: "#conversation" };
const bar = (page) => page.locator("#page > .over");
const fold = (page) => bar(page).locator(".fold");
const caption = (page) => page.locator(BANDS.caption);
const outside = (page) => page.getByRole("link", { name: "Open in your browser" });
const line = (page) => page.evaluate((where) => document.querySelector(where).getBoundingClientRect().height, "#page > .over");
const send = (page) => page.getByRole("button", { name: /^Send \d/ });
const field = (page) => page.getByRole("textbox", { name: "Tell VEGA" });

async function onPage(t, [width, height], isTouch, { staysFolded, ...more } = {}, state = {}) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const opened = await vega(t, { plans: [asked], artifacts: [shown], ...state }, { body: SCENE, how, ...more });
  const { page } = opened;
  const open = page.getByRole("button", { name: OPEN });
  await (isTouch ? open.tap() : open.click());
  await page.frameLocator("#page iframe").locator("#last").waitFor({ state: "attached" });
  if (staysFolded) await fold(page).waitFor();
  else await openCard(page);
  await page.locator(`${BANDS.caption} a`).waitFor({ state: staysFolded ? "attached" : "visible" });
  await opened.settled();
  return opened;
}

const bands = (page) => page.evaluate((bands) => {
  const rect = (where) => {
    const { left, top, right, bottom, height } = document.querySelector(where).getBoundingClientRect();
    return { left, top, right, bottom, height };
  };
  const shown = Object.entries(bands).map(([name, where]) => [name, rect(where)]).filter(([, { height }]) => height > 1);
  return { shown: Object.fromEntries(shown), width: innerWidth, height: innerHeight, sideways: document.documentElement.scrollWidth - innerWidth };
}, BANDS);

const meet = (one, other) => one.left < other.right && other.left < one.right && one.top < other.bottom - 0.5 && other.top < one.bottom - 0.5;

function assertEachBandHasItsOwnRoom({ shown, width, height, sideways }, when) {
  const names = Object.keys(shown);
  assert.equal(sideways, 0, `the window scrolls sideways ${when}`);
  for (const name of names) {
    const { left, top, right, bottom } = shown[name];
    assert.ok(left >= -1 && top >= -1 && right <= width + 1 && bottom <= height + 1, `${name} leaves the window ${when}: ${JSON.stringify(shown[name])}`);
  }
  for (const [at, one] of names.entries()) for (const other of names.slice(at + 1)) assert.ok(!meet(shown[one], shown[other]), `${one} and ${other} meet ${when}: ${JSON.stringify([shown[one], shown[other]])}`);
  assert.ok(Math.abs(names.reduce((sum, name) => sum + shown[name].height, 0) - height) <= 2, `the bands fill the window ${when}: ${JSON.stringify(shown)}`);
}

const isEndOfCaptionSeen = (page) => caption(page).evaluate((place, words) => {
  const walker = document.createTreeWalker(place, NodeFilter.SHOW_TEXT);
  for (let text = walker.nextNode(); text; text = walker.nextNode()) {
    const at = text.textContent.indexOf(words);
    if (at < 0) continue;
    const range = document.createRange();
    range.setStart(text, at);
    range.setEnd(text, at + words.length);
    const end = range.getBoundingClientRect();
    for (let around = text.parentElement; around; around = around.parentElement) {
      const { left, top, right, bottom } = around.getBoundingClientRect();
      const cuts = getComputedStyle(around).overflow !== "visible";
      if (cuts && (end.left < left - 1 || end.right > right + 1 || end.top < top - 1 || end.bottom > bottom + 1)) return false;
    }
    return end.width > 0 && end.bottom <= innerHeight;
  }
  return false;
}, END_OF_CAPTION);

const steps = (page) => page.evaluate(() => {
  const box = (one) => {
    const { left, top, right, height } = one.getBoundingClientRect();
    return { left, top, right, height, isNow: one.classList.contains("now") };
  };
  const chips = [...document.querySelectorAll("#steps .group > .step")];
  const row = chips[0].parentElement;
  return { chips: chips.map(box), row: box(row), scrolls: row.scrollWidth > row.clientWidth, scrollbar: row.offsetHeight - row.clientHeight, width: innerWidth };
});

describe("a page on a phone has the room: the steps, the caption and the message field make way", { concurrency: 2 }, () => {
  for (const size of PHONES) {
    test(`at ${size.join("x")} one fixed row names the decision under a page, and nothing moves while you read`, async (t) => {
      const { page, settled } = await onPage(t, size, true, { staysFolded: true, body: LONG_PAGE });
      const atFirst = await bands(page);
      assert.deepEqual(Object.keys(atFirst.shown), ["header", "frame", "bar"]);
      assertEachBandHasItsOwnRoom(atFirst, "before the card is opened");
      assert.ok(await line(page) <= ONE_LINE_AT_MOST, `the row is ${await line(page)} high`);
      assert.match(await fold(page).innerText(), /^Decision 1 of 3/);
      for (const by of [300, -60, 100000, -100000]) {
        await scrollPage(page, by);
        await settled();
        assert.deepEqual(await bands(page), atFirst, `a bar moved after ${by}`);
      }
    });

    test(`at ${size.join("x")} a tap on the row opens the card with its choices and Send, and a second tap folds it`, async (t) => {
      const { page, settled } = await onPage(t, size, true, { staysFolded: true });
      const atFirst = await bands(page);
      await fold(page).tap();
      await settled();
      const open = await bands(page);
      assertEachBandHasItsOwnRoom(open, "with the card open");
      assert.ok(await bar(page).locator(".opt").first().isVisible());
      assert.ok(await send(page).isVisible());
      assert.ok(await outside(page).isVisible());
      const inSight = size[1] < 390 ? 1 : 2;
      const last = await bar(page).locator(".opt").nth(inSight - 1).boundingBox();
      assert.ok(last.y + last.height <= open.shown.bar.bottom, `choice ${inSight} is not in sight: ${JSON.stringify([last, open.shown.bar])}`);
      await fold(page).tap();
      await settled();
      assert.deepEqual(await bands(page), atFirst);
    });
  }

  test("the open card leads from one decision to the next, and folded it says when only Send is left", async (t) => {
    const { page, told, change } = await onPage(t, PHONE, true);
    const picks = {};
    for (const [nth, id] of IDS.entries()) {
      await bar(page).getByRole("button", { name: new RegExp(`^Decision ${nth + 1} of 3`), expanded: true }).waitFor();
      await page.waitForTimeout(TIME_TO_SEE);
      await bar(page).locator(".opt").first().tap();
      await told("pick", nth + 1);
      picks[id] = "A";
      change("one", () => ({ picks: { ...picks } }));
      if (nth === IDS.length - 1) break;
      await bar(page).locator(".next-open").waitFor();
      await page.waitForTimeout(TIME_TO_SEE);
      await bar(page).locator(".next-open").tap();
    }
    await page.locator("#done").getByText("All 3 answered.").waitFor();
    assert.doesNotMatch(await fold(page).innerText(), /Ready to send/);
    await fold(page).tap();
    assert.match(await fold(page).innerText(), /Ready to send/);
    assert.equal(await send(page).isVisible(), false);
    await fold(page).tap();
    await page.waitForTimeout(TIME_TO_SEE);
    await send(page).tap();
    await told("hold");
  });

  test("a plan that is opened with every answer given has its Send in sight", async (t) => {
    const answered = { ...asked, picks: Object.fromEntries(IDS.map((id) => [id, "A"])) };
    const { page } = await vega(t, { plans: [answered], artifacts: [shown] }, { body: SCENE, how: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true } });
    await page.getByRole("button", { name: OPEN }).tap();
    await send(page).waitFor();
  });

  for (const size of PHONES.filter(([width, height]) => width > height)) {
    test(`at ${size.join("x")} the steps stay in one row however long their names are, with the one that waits in sight`, async (t) => {
      const { page, change, until } = await onPage(t, size, true, { staysFolded: true });
      for (const nth of [0, 2]) {
        const step = page.locator("#steps .group > .step").nth(nth);
        change("one", () => ({ picks: Object.fromEntries(IDS.slice(0, nth).map((id) => [id, "A"])) }));
        await until("the step in sight", () => step.evaluate((one) => {
          const [mine, row] = [one, one.parentElement].map((place) => place.getBoundingClientRect());
          return mine.left >= row.left - 1 && mine.right <= row.right + 1;
        }));
        const { shown } = await bands(page);
        assert.ok(shown.header.height <= ONE_LINE_AT_MOST, `the head is ${shown.header.height} high`);
      }
      assert.ok(await page.locator("#steps .ask-open").isVisible());
      assert.ok(await page.locator("#steps .ends").isVisible());
    });
  }

  const other = plan("two", [decision("name")], { task: "another-worker", request: "Another" });
  const revised = Array.from({ length: 14 }, (_, at) => ({ ...shown.copies[0], revision: at + 1 }));
  const many = Array.from({ length: 14 }, (_, at) => decision(`decision-number-${at + 1}`, choices));
  for (const [what, state] of Object.entries({
    "another plan that waits": { plans: [asked, other] },
    "14 revisions": { plans: [{ ...asked, revision: 14 }, other], artifacts: [{ ...shown, revision: 14, copies: revised }] },
    "14 decisions": { plans: [{ ...asked, items: many }] },
  })) {
    test(`with ${what}, nothing in the head of a plan leaves a small window or lies under something else`, async (t) => {
      const { page, settled } = await onPage(t, [740, 360], true, { staysFolded: true }, state);
      for (const [width, height] of [[740, 360], [844, 390], [640, 360], [568, 320], [390, 450]]) {
        await page.setViewportSize({ width, height });
        await settled();
        const hidden = await page.locator("#steps").evaluate((head) => [".group > .step.now", ".ask-open", ".close"].filter((which) => {
          const one = head.querySelector(which);
          if (which.startsWith(".group")) one.scrollIntoView({ block: "nearest", inline: "nearest", behavior: "instant" });
          const { left, right, top, bottom } = one.getBoundingClientRect();
          const isIn = left >= -1 && right <= innerWidth + 1 && top >= 0 && bottom <= innerHeight;
          return !isIn || !one.contains(document.elementFromPoint((left + right) / 2, (top + bottom) / 2));
        }));
        assert.deepEqual(hidden, [], `at ${width}x${height}`);
      }
    });
  }

  test("a step pressed in the head opens the card of that decision", async (t) => {
    const { page } = await onPage(t, PHONE, true, { staysFolded: true });
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator("#steps .group > .step").nth(1).tap();
    await bar(page).getByRole("button", { name: /^Decision 2 of 3/, expanded: true }).waitFor();
    assert.ok(await bar(page).locator(".opt").first().isVisible());
  });

  test("a page that may reach the network says so over the folded row too, with its Stop", async (t) => {
    const { page, settled } = await onPage(t, PHONE, true, { staysFolded: true, asks: ["api.example.com"] });
    await page.getByRole("button", { name: "Once" }).tap();
    await page.getByText("It may reach api.example.com.").waitFor();
    await settled();
    assert.equal(await fold(page).getAttribute("aria-expanded"), "false");
    assert.ok(await page.getByText("It may reach api.example.com.").isVisible());
    assert.ok(await page.getByRole("button", { name: "Stop" }).isVisible());
    assertEachBandHasItsOwnRoom(await bands(page), "folded, with a page that may reach the network");
  });

  test("a written plan keeps its bar with Send where it is while you read", async (t) => {
    const artifacts = [{ ...htmlPlan, path: "plan.md", copies: [{ ...htmlPlan.copies[0], markdown: true }] }];
    const lines = Array.from({ length: 60 }, (_, nth) => said(`Berth ${nth + 1} is free until the tide turns.`));
    const documents = new Proxy({}, { get: () => [...lines, { kind: "decision", id: IDS[0] }] });
    const { page, settled } = await vega(t, { plans: [asked], artifacts }, { how: { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true }, documents, refuses: (act) => (act.op === "pick" ? "Fleet is away." : "") });
    await page.getByRole("button", { name: OPEN }).tap();
    await page.locator("#document p").first().waitFor();
    await settled();
    const atFirst = await page.locator("#done").boundingBox();
    assert.equal(await field(page).isVisible(), false);
    await page.locator("#document").evaluate((place) => place.scrollBy({ top: 400, behavior: "instant" }));
    await settled();
    assert.deepEqual(await page.locator("#done").boundingBox(), atFirst);
    await page.locator("#document .opt").first().scrollIntoViewIfNeeded();
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator("#document .opt").first().tap();
    await page.getByText("Fleet is away.").waitFor();
    assert.deepEqual(await page.locator("#done").boundingBox(), atFirst, "the refusal moves Send");
  });

  test("a plan that is answered in part opens folded too, at the decision that waits", async (t) => {
    const begun = { ...asked, picks: { [IDS[0]]: "A" } };
    const { page } = await onPage(t, PHONE, true, { staysFolded: true }, { plans: [begun] });
    assert.equal(await fold(page).getAttribute("aria-expanded"), "false");
    assert.match(await fold(page).innerText(), /^Decision 2 of 3/);
  });

  test("with the card folded, Send is in sight beside an open question, and the row never offers it while it cannot be pressed", async (t) => {
    const { page, change, until } = await onPage(t, PHONE, true);
    change("one", () => ({ picks: Object.fromEntries(IDS.map((id) => [id, "A"])) }));
    await page.locator("#done").getByText("All 3 answered.").waitFor();
    await fold(page).tap();
    assert.match(await fold(page).innerText(), /Ready to send/);
    await page.getByRole("button", { name: ASK }).tap();
    await page.locator("#pane").waitFor();
    assert.ok(await send(page).isVisible());
    change("one", () => ({ changing: true }));
    await until("the row to take its offer back", async () => !/Ready to send/.test(await fold(page).textContent()));
  });

  for (const size of [PHONE, [932, 430]]) {
    test(`at ${size.join("x")} a refusal moves no Send beside the pane, and the line about the page stays behind the row`, async (t) => {
      const { page, change, settled } = await onPage(t, size, true, { staysFolded: true, refuses: ({ op }) => (op === "ask" ? "The disk is full." : "") }, { reads: true });
      change("one", () => ({ picks: Object.fromEntries(IDS.map((id) => [id, "A"])) }));
      await settled();
      await page.getByRole("button", { name: ASK }).tap();
      await send(page).waitFor();
      await settled();
      assert.equal(await outside(page).isVisible(), false);
      const top = async () => (await page.locator("#done").boundingBox()).y;
      const before = await top();
      await page.locator("#question").fill("Why the north crane?");
      await page.keyboard.press("Enter");
      await page.locator("#notice").getByText("The disk is full.").waitFor();
      assert.equal(await top(), before);
    });
  }

  test("a tablet keeps the card beside the page while its keyboard is open", async (t) => {
    const { page, settled } = await onPage(t, [1280, 800], true);
    await page.setViewportSize({ width: 1280, height: 440 });
    await settled();
    const { shown } = await bands(page);
    assert.ok(shown.frame.height >= 150 && shown.frame.right <= shown.bar.left + 1, JSON.stringify(shown));
  });

  test("the page keeps 70% of a phone with its choices folded and 40% with them open", async (t) => {
    const { page, settled } = await onPage(t, PHONE, true);
    const open = await bands(page);
    assert.ok(open.shown.frame.height >= open.height * 0.4, `open, the page keeps ${open.shown.frame.height} of ${open.height}`);
    await fold(page).tap();
    await settled();
    const folded = await bands(page);
    assert.ok(folded.shown.frame.height >= folded.height * 0.7, `folded, the page keeps ${folded.shown.frame.height} of ${folded.height}`);
  });

  test("the steps are one row that scrolls in itself, each high enough to touch, and the step that waits is in view", async (t) => {
    const twoAnswered = { ...asked, picks: { [IDS[0]]: "A", [IDS[1]]: "A" } };
    const { page, change, until, settled } = await onPage(t, PHONE, true, {}, { plans: [twoAnswered] });
    const atFirst = await steps(page);
    assert.equal(new Set(atFirst.chips.map(({ top }) => top)).size, 1, `the steps wrap: ${JSON.stringify(atFirst.chips)}`);
    assert.ok(atFirst.scrolls && atFirst.scrollbar === 0, JSON.stringify(atFirst));
    assert.ok(atFirst.row.left >= 0 && atFirst.row.right <= atFirst.width, JSON.stringify(atFirst.row));
    for (const chip of atFirst.chips) assert.ok(chip.height >= TOUCH_TARGET, `a step is ${chip.height} high`);
    const isInView = ({ chips, row }) => chips.filter(({ isNow }) => isNow).every(({ left, right }) => left >= row.left - 1 && right <= row.right + 1);
    assert.equal(atFirst.chips.findIndex(({ isNow }) => isNow), 2);
    assert.ok(isInView(atFirst), JSON.stringify(atFirst));
    change("one", () => ({ picks: {} }));
    await until("the first step to wait", async () => (await steps(page)).chips[0].isNow);
    await settled();
    const later = await steps(page);
    assert.ok(isInView(later), JSON.stringify(later));
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator("#steps .group > .step").nth(1).tap();
    await bar(page).getByRole("button", { name: /^Decision 2 of 3/ }).waitFor();
  });

  test("the caption under a page on a phone is one line with its link whole, and a tap opens all of it", async (t) => {
    const { page, settled } = await onPage(t, PHONE, true);
    const { x, y, width, height } = await caption(page).boundingBox();
    assert.ok(height <= ONE_LINE_AT_MOST, `the caption is ${height} high`);
    assert.equal(await isEndOfCaptionSeen(page), false);
    assert.ok((await caption(page).ariaSnapshot()).includes(END_OF_CAPTION), "the whole caption is in the accessibility tree");
    const link = await outside(page).boundingBox();
    assert.ok(link.height >= TOUCH_TARGET && link.width >= TOUCH_TARGET, JSON.stringify(link));
    assert.ok(link.x >= x && link.x + link.width <= x + width && link.y >= y - 1 && link.y + link.height <= y + height + 1, JSON.stringify({ link, x, y, width, height }));
    assert.equal(await outside(page).evaluate((one) => one.getClientRects().length), 1);
    assert.equal(await page.evaluate(([x, y]) => !!document.elementFromPoint(x, y)?.closest("a"), [link.x + link.width / 2, link.y + link.height / 2]), true);
    await page.touchscreen.tap(x + 60, y + height / 2);
    await settled();
    assert.equal(await isEndOfCaptionSeen(page), true);
    assert.equal(await outside(page).isVisible(), true);
    assertEachBandHasItsOwnRoom(await bands(page), "with the caption open");
    await page.touchscreen.tap(x + 60, (await caption(page).boundingBox()).y + 16);
    await settled();
    assert.ok((await caption(page).boundingBox()).height <= ONE_LINE_AT_MOST);
  });

  test("the caption of a page that may reach the network stays whole on a phone, with its Stop", async (t) => {
    const { page, settled } = await onPage(t, PHONE, true, { asks: ["api.example.com"] });
    await page.getByRole("button", { name: "Once" }).tap();
    await page.getByText("It may reach api.example.com.").waitFor();
    await settled();
    assert.equal(await isEndOfCaptionSeen(page), true);
    assert.equal(await page.getByRole("button", { name: "Stop" }).isVisible(), true);
    assertEachBandHasItsOwnRoom(await bands(page), "with a page that may reach the network");
  });

  test("the caption under a page on a desktop shows all of its words at once", async (t) => {
    const { page } = await onPage(t, DESKTOP, false);
    assert.equal(await isEndOfCaptionSeen(page), true);
    assert.equal(await caption(page).locator("p").evaluate((line) => getComputedStyle(line).flexWrap), "wrap");
    assert.equal(await field(page).isVisible(), true);
    assert.equal(new Set((await steps(page)).chips.map(({ top }) => top)).size, 1);
  });

  test("the message field makes way for a page on a phone and is back when the page closes", async (t) => {
    const { page, settled } = await onPage(t, PHONE, true);
    assert.equal(await field(page).isVisible(), false);
    assert.equal(await page.getByRole("button", { name: "Add files" }).isVisible(), false);
    await page.locator("#steps .close").tap();
    await field(page).waitFor();
    await settled();
    const { y, height } = await field(page).boundingBox();
    assert.ok(y + height <= PHONE[1], "the field is in the window");
    await field(page).tap();
    await page.keyboard.insertText("make it faster");
    assert.equal(await field(page).inputValue(), "make it faster");
  });

  test("with the message field away, Ask opens its own field and sends a question", async (t) => {
    const { page, told } = await onPage(t, PHONE, true);
    assert.equal(await field(page).isVisible(), false);
    await page.getByRole("button", { name: ASK }).tap();
    await page.locator("#pane").waitFor();
    await page.locator("#question").tap();
    await page.keyboard.insertText("Who is a reader?");
    await page.keyboard.press("Enter");
    assert.equal((await told("ask")).text, "Who is a reader?");
  });

  test("with the message field away, an answer in one's own words is sent and a refusal is still read", async (t) => {
    const refuses = (act) => (act.op === "pick" ? "Fleet is away." : "");
    const { page, told } = await onPage(t, PHONE, true, { refuses });
    assert.equal(await field(page).isVisible(), false);
    await page.waitForTimeout(TIME_TO_SEE);
    const before = await bands(page);
    await bar(page).locator(".opt").nth(1).tap();
    const refusal = page.getByText("Fleet is away.");
    await refusal.waitFor();
    assert.deepEqual(await bands(page), before, "the refusal moves nothing");
    const { y, height } = await refusal.boundingBox();
    assert.ok(y >= 0 && y + height <= PHONE[1], "the refusal is in the window");
    await bar(page).locator("input.own").tap();
    await page.keyboard.insertText("the people of the finance team");
    await page.keyboard.press("Enter");
    assert.equal((await told("own")).text, "the people of the finance team");
  });

  for (const size of NARROW) {
    test(`every band has its own room at ${size.join("x")}, open and folded, and the window does not scroll sideways`, async (t) => {
      const { page, settled } = await onPage(t, size, true);
      const open = await bands(page);
      assertEachBandHasItsOwnRoom(open, "with the choices open");
      assert.ok(open.shown.caption.height <= ONE_LINE_AT_MOST, `the caption is ${open.shown.caption.height} high`);
      await fold(page).tap();
      await settled();
      const folded = await bands(page);
      assertEachBandHasItsOwnRoom(folded, "with the choices folded");
      assert.ok(folded.shown.frame.height > open.shown.frame.height);
    });
  }
});
