import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { TIME_TO_SEE, decision, option, plan, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const DESK = { viewport: { width: 1280, height: 800 } };
const TOUCH_TARGET = 44;
const berth = plan("berth", [{ ...decision("berth", [option("A", "The quay wall"), option("B", "The mole")]), question: "Which berth takes the grain ship?" }]);
const tide = plan("tide", [{ ...decision("tide", [option("A", "Sail"), option("B", "Stay")]), question: "Sail with this tide?" }]);
const word = plan("word", [{ id: "word", question: "What should the pilot tell the ship?", options: [] }]);
const both = plan("both", [{ ...decision("crane"), question: "Which crane lowers first?" }, { ...decision("light"), question: "Which lantern burns all night?" }]);

async function opened(t, plans, how = PHONE) {
  const window = await vega(t, { plans }, { how });
  await window.page.locator("#calls .call").waitFor();
  await window.settled();
  return window;
}

const box = (page, where) => page.locator(where).first().evaluate((one) => {
  const { top, bottom, width, height } = one.getBoundingClientRect();
  return { top, bottom, width, height };
});
const field = (page) => page.locator("#calls input.own");
const send = (page) => page.getByRole("button", { name: "Send", exact: true });
const press = (page, name) => page.getByRole("button", { name, exact: true }).tap();

describe("what the thumb reaches on a phone", { concurrency: 2 }, () => {
  test("Undo stands between the card and the message field, and the next card keeps still when it goes", async (t) => {
    const window = await opened(t, [berth, tide]);
    const { page } = window;
    await page.locator(".choice").first().tap();
    await page.getByRole("button", { name: "Undo" }).waitFor();
    await window.settled();
    const undo = await box(page, "#sent button");
    const card = await box(page, "#calls .call");
    assert.ok(undo.top >= card.bottom && undo.bottom <= (await box(page, "#line")).top, JSON.stringify({ undo, card }));
    assert.ok(undo.height >= TOUCH_TARGET && undo.width >= TOUCH_TARGET);
    window.show({ held: null, plans: [tide] });
    await window.until("Undo to go", async () => !(await page.getByRole("button", { name: "Undo" }).count()));
    assert.deepEqual(await box(page, "#calls .call"), card);
  });

  test("own words are sent by a button that comes with the first word", async (t) => {
    const { page, told } = await opened(t, [berth]);
    await press(page, "In your own words");
    await field(page).waitFor();
    assert.doesNotMatch(await field(page).getAttribute("placeholder"), /Enter/);
    assert.equal(await send(page).isVisible(), false);
    await page.keyboard.insertText("the outer buoy");
    await page.waitForTimeout(TIME_TO_SEE);
    assert.ok((await box(page, "#calls .send")).height >= TOUCH_TARGET);
    await send(page).tap();
    assert.equal((await told("hold")).actions[0].text, "the outer buoy");
  });

  test("a question to the worker is sent by the same button, and the field stays open for the next", async (t) => {
    const { page, told } = await opened(t, [berth]);
    await press(page, "Ask");
    await field(page).waitFor();
    await page.keyboard.insertText("How deep is it?");
    await page.waitForTimeout(TIME_TO_SEE);
    await send(page).tap();
    assert.equal((await told("query")).text, "How deep is it?");
    await page.getByText("Asked. No answer yet.").waitFor();
    assert.equal(await field(page).inputValue(), "");
    assert.ok(await page.evaluate(() => document.activeElement.matches("#calls input.own")), "the keyboard stays up");
  });

  test("own words in a plan are sent by the button too", async (t) => {
    const written = { task: "both", id: "plan", title: "Lanterns", path: "plan.md", revision: 1, summary: "", links: [], copies: [{ revision: 1, summary: "", url: "about:blank", markdown: true }] };
    const documents = new Proxy({}, { get: () => both.items.map(({ id }) => ({ kind: "decision", id })) });
    const window = await vega(t, { plans: [{ ...both, artifact: "plan", revision: 1 }], artifacts: [written] }, { how: PHONE, documents });
    const { page, told } = window;
    await page.getByRole("button", { name: /Open the plan/ }).tap();
    const own = page.locator("#document input.own").first();
    await own.tap();
    await page.keyboard.insertText("the one at the pier");
    await page.waitForTimeout(TIME_TO_SEE);
    await send(page).first().tap();
    assert.equal((await told("own")).text, "the one at the pier");
  });

  test("at a desk there is no Send, and the field names Enter", async (t) => {
    const { page } = await opened(t, [berth], DESK);
    await page.keyboard.press("o");
    await field(page).waitFor();
    assert.match(await field(page).getAttribute("placeholder"), /Enter/);
    await page.keyboard.insertText("the outer buoy");
    assert.equal(await send(page).isVisible(), false);
  });
});

describe("a question to the worker stays what and where it was typed", { concurrency: 2 }, () => {
  test("emptied and typed again after the field was left, it is still a question", async (t) => {
    const window = await opened(t, [word], DESK);
    const { page, acts } = window;
    await page.getByRole("button", { name: "Ask", exact: true }).click();
    await page.keyboard.insertText("Which ship");
    await page.keyboard.press("Escape");
    await field(page).click();
    await field(page).fill("");
    window.show({ plans: [{ ...word, holds: 3 }] });
    await window.settled();
    assert.equal(await field(page).getAttribute("aria-label"), "Your question to the worker");
    await field(page).fill("Which pilot?");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.keyboard.press("Enter");
    await window.until("the question to go", () => acts.some(({ op }) => op === "query"));
    assert.equal(acts.some(({ op }) => op === "hold" || op === "own"), false);
  });

  for (const [name, plans] of [["the only decision", [berth]], ["the last of two decisions", [both]]]) {
    test(`typed and not sent, it is not lost when ${name} is answered`, async (t) => {
      const window = await opened(t, plans, DESK);
      const { page, acts } = window;
      const [one] = plans;
      await page.getByRole("button", { name: "Ask", exact: true }).click();
      await page.keyboard.insertText("How heavy is the load?");
      await page.keyboard.press("Escape");
      for (const { id, question } of one.items) {
        await page.locator("#calls h2", { hasText: question }).waitFor();
        await page.waitForTimeout(TIME_TO_SEE);
        await page.locator(".choice").first().click();
        await window.until("the choice", async () => acts.some(({ op, item }) => op === "pick" && item === id));
      }
      await window.until("a word about the question", async () => /question to the worker is not sent/.test(await page.locator("#notice").innerText()));
      await page.locator("#calls h2", { hasText: one.items[0].question }).waitFor();
      assert.equal(await field(page).inputValue(), "How heavy is the load?");
      assert.deepEqual(acts.filter(({ op }) => op === "hold"), []);
      assert.equal(acts.filter(({ op }) => op === "pick").length, one.items.length);
      await field(page).fill("");
      await page.waitForTimeout(TIME_TO_SEE);
      await page.getByRole("button", { name: /Send the answers?$/ }).click();
      assert.equal((await window.told("hold")).actions[0].op, "send");
    });
  }

  test("typed beside own words that are not sent either, it is the question that is shown", async (t) => {
    const { page, acts, until } = await opened(t, [berth], DESK);
    const type = async (button, words) => {
      await page.getByRole("button", { name: button }).click();
      await page.keyboard.insertText(words);
      await page.keyboard.press("Escape");
      await page.waitForTimeout(TIME_TO_SEE);
    };
    await type(/^Ask$/, "How heavy is the load?");
    await type(/In your own words/, "the outer buoy");
    await page.locator(".choice").first().click();
    await until("the question in view", async () => (await field(page).inputValue()) === "How heavy is the load?");
    assert.ok(await page.evaluate(() => document.activeElement.matches("#calls input.own")), "the question has the focus");
    assert.equal(acts.some(({ op }) => op === "hold"), false);
  });

  test("typed and not sent, it takes no words that are meant for VEGA while the answer is on its way", async (t) => {
    const { page, acts } = await opened(t, [berth], DESK);
    await page.getByRole("button", { name: "Ask", exact: true }).click();
    await page.keyboard.insertText("How heavy is the load?");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.route("**/act", async (route) => {
      await new Promise((done) => setTimeout(done, 700));
      await route.continue();
    });
    await page.locator(".choice").first().click();
    const line = page.locator("#line textarea, #line input").first();
    await line.click();
    await page.keyboard.type("please stop the export", { delay: 60 });
    assert.equal(await line.inputValue(), "please stop the export");
    assert.match(await page.locator("#notice").innerText(), /question to the worker is not sent/);
    assert.equal(acts.some(({ op }) => op === "hold" || op === "query"), false);
  });

  test("typed and not sent, a second Enter does not send it", async (t) => {
    const { page, acts, until } = await opened(t, [berth], DESK);
    await page.getByRole("button", { name: "Ask", exact: true }).click();
    await page.keyboard.insertText("How heavy is the load?");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator(".choice").first().click();
    await until("the question in view", () => page.evaluate(() => document.activeElement.matches("#calls input.own")));
    await page.keyboard.press("Escape");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.keyboard.down("Enter");
    await page.keyboard.down("Enter");
    await page.keyboard.up("Enter");
    await page.keyboard.press("Enter");
    await page.waitForTimeout(200);
    assert.equal(acts.some(({ op }) => op === "query" || op === "hold"), false);
    await page.waitForTimeout(TIME_TO_SEE);
    await page.keyboard.press("Enter");
    await until("the question to go", () => acts.some(({ op }) => op === "query"));
  });

  test("typed on one of two decisions, it goes with that one and not with the one in view", async (t) => {
    const window = await opened(t, [both], DESK);
    const { page, told } = window;
    await page.getByRole("button", { name: "Ask", exact: true }).click();
    await page.keyboard.insertText("How heavy is the load?");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(TIME_TO_SEE);
    await page.locator(".choice").first().click();
    await window.until("the second decision", async () => (await page.locator("#calls h2").innerText()).startsWith("Which lantern"));
    await window.settled();
    assert.notEqual(await field(page).inputValue().catch(() => ""), "How heavy is the load?");
    await page.getByRole("button", { name: /Back|Decision 1|previous/i }).first().click();
    await page.locator("#calls h2", { hasText: "Which crane" }).waitFor();
    await window.settled();
    assert.equal(await field(page).inputValue(), "How heavy is the load?");
    await field(page).click();
    await page.waitForTimeout(TIME_TO_SEE);
    await page.keyboard.press("Enter");
    assert.equal((await told("query")).item, "crane");
  });
});
