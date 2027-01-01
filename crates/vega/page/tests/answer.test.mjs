import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { said, three, vega, word } from "./support.mjs";

const PHONE = [390, 844];
const DESK = [1440, 900];
const TOUCH_TARGET = 44;
const MOST_OF_THE_WINDOW = 0.6;
const GROUND_LEFT_ABOVE = 40;
const LIMIT_BESIDE_A_CARD = 0.34;
const WIDEST_CARD = 560;
const READING_SIZE = 14.5;

const paragraphs = (from, count) => Array.from({ length: count }, (_, n) => said(`Paragraph ${from + n}: two workers started on the export, one on the table of jobs and one on the queue, and both report here when their checks have run.`));
const longAnswer = (id) => ({
  id, who: "vega", text: "x",
  blocks: [
    said(`Answer ${id}: the export is split in three parts, and each part has a worker of its own.`),
    { kind: "list", items: ["The table of jobs keeps a row per export.", "The queue hands a row to one worker at a time.", "The page shows how far each export is."].map((line) => [said(line)]) },
    ...paragraphs(1, 9),
    said(`The last line of answer ${id}.`),
  ],
});
const goesWhenDismissed = { refuses: (act, _acts, show) => (act.op === "dismiss" ? show({ answers: [] }) : undefined) ?? "" };

async function answered(t, state, [width, height], isTouch, more = {}) {
  const how = { viewport: { width, height }, colorScheme: "dark", ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const opened = await vega(t, state, { how, ...more });
  await opened.page.locator("#answer > div").first().waitFor();
  await opened.settled();
  return opened;
}

const seen = (page) => page.evaluate(() => {
  const plain = ({ left, top, right, bottom, width, height }) => ({ left, top, right, bottom, width, height });
  const rect = (one) => plain(one.getBoundingClientRect());
  const box = document.querySelector("#answer");
  const entries = [...box.children].map((entry) => {
    const close = entry.querySelector("button");
    const text = entry.querySelector(".said");
    const { left, top, width, height } = close.getBoundingClientRect();
    const { paddingLeft, paddingRight } = getComputedStyle(entry);
    const firstLine = document.createRange();
    firstLine.selectNodeContents(text.querySelector("p"));
    return {
      close: rect(close), text: rect(text), firstLine: plain(firstLine.getClientRects()[0]),
      innerWidth: entry.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight),
      isCloseOnTop: document.elementFromPoint(left + width / 2, top + height / 2) === close,
      closeSays: close.innerText,
    };
  });
  const { fontSize, color } = getComputedStyle(box.querySelector(".said"));
  return {
    box: rect(box), entries, field: rect(document.querySelector("#box")), deck: rect(document.querySelector("#deck")),
    window: { width: innerWidth, height: innerHeight }, textHeight: box.scrollHeight, scrolled: box.scrollTop,
    edge: getComputedStyle(box).maskImage, said: { fontSize: parseFloat(fontSize), color }, mainColor: getComputedStyle(document.body).color,
  };
});

async function scrollAnswer(opened, to) {
  await opened.page.locator("#answer").evaluate((box, to) => (box.scrollTop = to === "end" ? box.scrollHeight : to), to);
  await opened.settled();
}

const isInside = (inner, outer) => inner.left >= outer.left - 1 && inner.top >= outer.top - 1 && inner.right <= outer.right + 1 && inner.bottom <= outer.bottom + 1;
const meet = (one, other) => one.left < other.right && other.left < one.right && one.top < other.bottom && other.top < one.bottom;
const middle = ({ left, top, width, height }) => [left + width / 2, top + height / 2];

function assertInReach(now, entry, target = 0) {
  const { close, isCloseOnTop } = now.entries[entry];
  assert.ok(isInside(close, { left: 0, top: 0, right: now.window.width, bottom: now.window.height }), `the control is outside the window: ${JSON.stringify(close)}`);
  assert.ok(isInside(close, now.box), `the control is outside the card: ${JSON.stringify({ close, box: now.box })}`);
  assert.ok(isCloseOnTop, "something lies over the control");
  assert.ok(close.width >= target && close.height >= target, `the control is ${close.width} by ${close.height}`);
}

function assertFieldInView(now) {
  assert.ok(now.field.top >= now.box.bottom && now.field.bottom <= now.window.height, `the field is at ${JSON.stringify(now.field)}`);
}

describe("an answer of VEGA can be read to its end and put away from there", { concurrency: 2 }, () => {
  test("at the end of a long answer on a phone, Dismiss is in the card and a tap puts the answer away", async (t) => {
    const opened = await answered(t, { answers: [longAnswer(4)] }, PHONE, true, goesWhenDismissed);
    const { page, told, until } = opened;
    await scrollAnswer(opened, "end");
    const now = await seen(page);
    assert.ok(now.scrolled > 0, "the answer is long enough to scroll");
    assertInReach(now, 0, TOUCH_TARGET);
    assert.equal(now.entries[0].closeSays, "Dismiss");
    await page.touchscreen.tap(...middle(now.entries[0].close));
    assert.deepEqual(await told("dismiss"), { op: "dismiss", answer: 4 });
    await until("the answer to go", async () => !(await page.locator("#answer").isVisible()));
  });

  test("a long answer takes most of a phone and a short one only its text, and the field stays whole", async (t) => {
    const { page, show, settled } = await answered(t, { answers: [longAnswer(4)] }, PHONE, true);
    const long = await seen(page);
    assert.ok(long.textHeight > long.window.height, `the text is ${long.textHeight} high`);
    assert.ok(long.box.height >= long.window.height * MOST_OF_THE_WINDOW, `the card is ${long.box.height} of ${long.window.height}`);
    assert.ok(long.deck.height >= GROUND_LEFT_ABOVE && long.box.top >= long.deck.bottom, `the ground above is ${JSON.stringify(long.deck)}`);
    assertFieldInView(long);
    show({ answers: [{ id: 5, ...word("Two workers are on it.") }] });
    await page.getByText("Two workers are on it.").waitFor();
    await settled();
    const short = await seen(page);
    assert.ok(short.box.height <= short.entries[0].text.height + 24, `the card is ${short.box.height} for ${short.entries[0].text.height} of text`);
    assert.ok(short.entries[0].close.height >= TOUCH_TARGET, `the control is ${short.entries[0].close.height} high`);
    assertFieldInView(short);
  });

  test("the text takes the width of the card, in the size and colour of reading, and its first line is clear of Dismiss", async (t) => {
    const { page } = await answered(t, { answers: [longAnswer(4)] }, PHONE, true);
    const now = await seen(page);
    const [{ text, innerWidth, firstLine, close }] = now.entries;
    assert.ok(text.width >= innerWidth * 0.9, `the text is ${text.width} of ${innerWidth}`);
    assert.ok(!meet(firstLine, close), JSON.stringify({ firstLine, close }));
    assert.ok(now.said.fontSize >= READING_SIZE, `the text is ${now.said.fontSize} px`);
    assert.equal(now.said.color, now.mainColor);
  });

  test("the upper edge says when text is above it, and says nothing at the top", async (t) => {
    const opened = await answered(t, { answers: [longAnswer(4)] }, PHONE, true);
    assert.equal((await seen(opened.page)).edge, "none");
    await scrollAnswer(opened, 120);
    assert.match((await seen(opened.page)).edge, /gradient/);
    await scrollAnswer(opened, 0);
    assert.equal((await seen(opened.page)).edge, "none");
  });

  test("beside a card the answer keeps its limit, and every choice is in view and answers a tap", async (t) => {
    const { page, told } = await answered(t, { answers: [longAnswer(4)], plans: three }, PHONE, true);
    const now = await seen(page);
    assert.ok(now.box.height <= now.window.height * LIMIT_BESIDE_A_CARD + 1, `the answer is ${now.box.height} high`);
    assertFieldInView(now);
    const choices = await page.locator("#calls .call .choice").evaluateAll((all) => all.map((one) => {
      const { left, top, right, bottom, width, height } = one.getBoundingClientRect();
      return { left, top, right, bottom, width, height, isOnTop: one.contains(document.elementFromPoint(left + width / 2, top + height / 2)) };
    }));
    assert.ok(choices.length >= 2, `${choices.length} choices`);
    for (const choice of choices) {
      assert.ok(isInside(choice, { left: 0, top: 0, right: now.window.width, bottom: now.window.height }) && choice.isOnTop, JSON.stringify(choice));
    }
    await page.touchscreen.tap(...middle(choices.at(-1)));
    assert.equal((await told("hold")).actions[0].key, "B");
  });

  test("with two unread answers, the one being read has its Dismiss in reach", async (t) => {
    const opened = await answered(t, { answers: [longAnswer(3), longAnswer(7)] }, PHONE, true);
    const { page, told } = opened;
    const atTop = await seen(page);
    assertInReach(atTop, 0, TOUCH_TARGET);
    await scrollAnswer(opened, "end");
    const atEnd = await seen(page);
    assert.ok(atEnd.entries[1].text.top < atEnd.box.top, "the older answer is being read");
    assertInReach(atEnd, 1, TOUCH_TARGET);
    await page.touchscreen.tap(...middle(atEnd.entries[1].close));
    assert.deepEqual(await told("dismiss"), { op: "dismiss", answer: 3 });
  });

  test("in a wide window with a mouse the same holds, and the card is no wider than before", async (t) => {
    const opened = await answered(t, { answers: [longAnswer(4), longAnswer(9)] }, DESK, false, goesWhenDismissed);
    const { page, told, until } = opened;
    const atTop = await seen(page);
    assert.ok(atTop.box.height >= atTop.window.height * MOST_OF_THE_WINDOW, `the card is ${atTop.box.height} of ${atTop.window.height}`);
    assert.ok(atTop.box.width <= WIDEST_CARD, `the card is ${atTop.box.width} wide`);
    assert.ok(atTop.entries[0].text.width >= atTop.entries[0].innerWidth * 0.9, `the text is ${atTop.entries[0].text.width} of ${atTop.entries[0].innerWidth}`);
    assert.ok(!meet(atTop.entries[0].firstLine, atTop.entries[0].close), JSON.stringify(atTop.entries[0]));
    assert.equal(atTop.edge, "none");
    assertFieldInView(atTop);
    await scrollAnswer(opened, "end");
    const atEnd = await seen(page);
    assert.match(atEnd.edge, /gradient/);
    assertInReach(atEnd, 1);
    await page.mouse.click(...middle(atEnd.entries[1].close));
    assert.deepEqual(await told("dismiss"), { op: "dismiss", answer: 4 });
    await until("the answers to go", async () => !(await page.locator("#answer").isVisible()));
  });

  test("the list of commands stays in the window above a long answer", async (t) => {
    const { page, settled } = await answered(t, { answers: [longAnswer(4)] }, PHONE, true);
    await page.locator("#box").fill("/");
    await page.locator("#slash button").first().waitFor();
    await settled();
    const { top, bottom } = await page.locator("#slash").evaluate((one) => one.getBoundingClientRect().toJSON());
    assert.ok(top >= 0 && bottom <= PHONE[1], `the list spans ${top} to ${bottom}`);
    assert.equal(await page.locator("#slash button").first().evaluate((one) => { const { left, top } = one.getBoundingClientRect(); return document.elementFromPoint(left + 8, top + 8)?.closest("button") === one; }), true, "its first command can be pressed");
  });

  for (const [name, size, isTouch] of [["a phone", PHONE, true], ["a desktop", DESK, false]]) {
    test(`on ${name}, Copy of an answer that begins with code is clear of Dismiss`, async (t) => {
      const code = { id: 5, who: "vega", text: "x", blocks: [{ kind: "code", lang: "sh", text: "harbour count --walls 4" }, ...paragraphs(1, 2)] };
      const { page } = await answered(t, { answers: [code] }, size, isTouch);
      const isOnTop = await page.locator("#answer .copy").evaluate((one) => { const { left, top, width, height } = one.getBoundingClientRect(); return document.elementFromPoint(left + width / 2, top + height / 2) === one; });
      assert.equal(isOnTop, true, "Copy can be pressed");
    });
  }
});
