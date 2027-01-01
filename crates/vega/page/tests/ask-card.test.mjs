import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { decision, member, plan, stuck, vega, worker, you } from "./support.mjs";

const PHONE = [390, 844];
const NARROW_PHONE = [360, 740];
const TO_THE_WORKER = "Your question to the worker";
const AN_ANSWER = "Your own answer";
const DESK = [1440, 900];
const TOUCH_TARGET = 44;
const HINT = "Your question to the worker, then Enter";
const WAITS = "Asked. No answer yet.";
const FREE = "Is the quay wall free tonight?";
const FROM_NINE = "Free from nine. The ferry leaves at eight.";

const options = [
  { key: "A", label: "The quay wall", then: "the crane unloads it before dawn" },
  { key: "B", label: "The outer mole", then: "lighters carry the grain in" },
];
const berth = (more = {}) => plan("berth", [{ id: "berth", question: "Which berth takes the grain ship tonight?", options }], { task: "pilot", request: "Unload the grain ship", ...more });
const word = plan("word", [{ id: "word", question: "What should the pilot tell the grain ship?", options: [] }], { task: "pilot", request: "Unload the grain ship" });
const ferry = plan("ferry", [{ id: "ask", question: "Should the ferry wait for the grain ship?", options }], { task: "pilot", request: "Moor the ferry" });
const tide = plan("tide", [{ id: "tide", question: "Sail with this tide?", options: [{ key: "A", label: "Sail" }, { key: "B", label: "Stay" }] }], { request: "Read the tide table" });
const crane = { id: "crane", kind: "permission", tool: "Bash", detail: "crane lower --hook 2 --onto quay-wall", always: null };
const lanterns = stuck("lanterns", { request: "Light the lanterns", summary: "The lantern store is locked." });
const folder = { agent: "Claude Code", name: "quay-wall", folders: ["/home/person/work/harbour-ledger/quay-wall"], settings: "/home/person/.claude.json", grant: "settings\nkey", isGiven: false, hasSession: true };
const lamps = { id: "lamps", kind: "question", asks: [{ header: "", question: "Which lanterns burn tonight?", several: false, options: [{ label: "pier", name: "The pier lanterns", recommended: false, description: "" }] }] };
const mooring = plan("mooring", [{ id: "go", question: "Moor the ferry at the quay wall?", options: [{ key: "approve", label: "Approve" }] }], { request: "Moor the ferry", approves: true, title: "The mooring plan", artifact: "plan", revision: 1 });
const soundings = plan("soundings", [decision("depth")], { request: "Sound the channel", artifact: "plan", revision: 1 });
const manifest = plan("manifest", ["hold", "crane", "lighter", "tally"].map((id) => decision(id)), { request: "Unload the grain ship" });
const sluice = plan("sluice", [{ id: "sluice", question: "Open the sluice gate (permission)?", options }], { request: "Flush the dock" });
const dredger = plan("dredger", [{ id: "go", question: "Merge the dredging change?", options }], { request: "Dredge the channel", question: "gate-merge" });
const longTalk = Array.from({ length: 8 }, (_, n) => (n % 2 ? worker(`The harbour master answers for the ${n}th time: the crane reaches every hold from the quay wall, and the lighters wait at the outer mole until the tide turns.`) : you(`And what about hold ${n + 1}, when the lanterns are not lit before the first hold opens?`)));

const WITHOUT_ASK = {
  "a plan to approve": { plans: [mooring] },
  "a plan to open": { plans: [soundings] },
  "many decisions to open": { plans: [manifest] },
  "a question that is being changed": { plans: [berth({ changing: true })] },
  "a permission of VEGA": { requests: [crane] },
  "a question of VEGA": { requests: [lamps] },
  "a stuck worker": { ended: [lanterns] },
  "a folder to trust": { workers: [member("lanterns", "you")], ended: [stuck("lanterns", { outcome: "trust", summary: "", trust: folder })] },
  "a sign-in": { agent: "down", signing: "browser" },
  "an agent that stopped": { agent: "down" },
};
const WITH_ASK = { "a question": { plans: [berth()] }, "a worker that asks for a permission": { plans: [sluice] }, "a worker that asks for the go to merge": { plans: [dredger] } };

async function opened(t, state, [width, height], isTouch, more = {}) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const window = await vega(t, state, { how, ...more });
  await window.page.locator("#calls .call").waitFor();
  await window.settled();
  return window;
}

const seen = (page) => page.evaluate(() => {
  const plain = ({ left, top, right, bottom, width, height }) => ({ left, top, right, bottom, width, height });
  const isShown = (one) => one.getClientRects().length > 0;
  const words = (one) => one.innerText.replace(/\s+/g, " ").trim();
  const placed = (one) => {
    const box = one.getBoundingClientRect();
    return { ...plain(box), says: words(one), isOnTop: one.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)) };
  };
  const all = (where) => [...document.querySelectorAll(where)].filter(isShown).map(placed);
  const card = document.querySelector("#calls .call");
  const field = card.querySelector("input.own");
  const said = [...card.querySelectorAll(".asked > :is(.mine, .answer)")].map((one) => ({
    ...plain(one.getBoundingClientRect()),
    by: one.matches(".mine") ? "you" : "worker",
    text: words(one.querySelector(".words") ?? one),
    from: one.querySelector("small")?.innerText ?? "",
    fromSize: one.querySelector("small") ? parseFloat(getComputedStyle(one.querySelector("small")).fontSize) : 0,
    textSize: parseFloat(getComputedStyle(one).fontSize),
  }));
  return {
    asks: card.querySelector("h2").innerText, card: plain(card.getBoundingClientRect()), scrolls: card.scrollHeight > card.clientHeight + 1,
    foot: all("#calls .call .foot :is(button, a)"), choices: all("#calls .call .choice"), said, waits: card.querySelector(".asked .waits")?.innerText ?? "",
    field: field && { ...plain(field.getBoundingClientRect()), hint: field.placeholder, name: field.getAttribute("aria-label"), value: field.value, isFocused: document.activeElement === field, label: [...(field.labels ?? [])].filter(isShown).map(words).join(" ") },
    place: document.querySelector("#place").innerText.replace(/\s+/g, " ").trim(), notice: document.querySelector("#notice").innerText, window: { width: innerWidth, height: innerHeight },
  };
});

const ask = (page) => page.getByRole("button", { name: "Ask", exact: true });
const ownWords = (page) => page.getByRole("button", { name: /^In your own words/ });
const waitingLine = (page) => page.getByRole("button", { name: /^Waiting for you/ });
const verbs = (now) => now.foot.map(({ says }) => says);
const talk = (now) => now.said.map(({ by, text }) => ({ by, text }));
const isInWindow = (box, { width, height }) => box.left >= -1 && box.top >= -1 && box.right <= width + 1 && box.bottom <= height + 1;

describe("a question to the worker before an answer", { concurrency: 2 }, () => {
  test("Ask sends the words to the worker at once, and the card stays up and says it waits", async (t) => {
    const window = await opened(t, { plans: [berth(), tide] }, DESK, false);
    await ask(window.page).click();
    await window.page.locator("#calls input.own").waitFor();
    const writing = await seen(window.page);
    assert.deepEqual([writing.field.hint, writing.field.name, writing.field.isFocused], [HINT, "Your question to the worker", true]);
    await window.page.keyboard.type(FREE);
    assert.equal((await seen(window.page)).field.label, TO_THE_WORKER, "a field with words in it does not say whom they go to");
    assert.equal(await window.page.getByRole("textbox", { name: TO_THE_WORKER, exact: true }).count(), 1);
    await window.page.keyboard.press("Enter");
    assert.deepEqual(await window.told("query"), { op: "query", plan: "berth", version: "v1", item: "berth", text: FREE });
    await window.page.locator("#calls .asked .waits").waitFor();
    await window.settled();
    const now = await seen(window.page);
    assert.equal(now.asks, "Which berth takes the grain ship tonight?");
    assert.deepEqual(talk(now), [you(FREE)]);
    assert.equal(now.waits, WAITS);
    assert.deepEqual([now.field?.value, now.field?.label, now.field?.isFocused], ["", TO_THE_WORKER, true], "the field is not ready for the next question");
    assert.deepEqual(verbs(now), ["Not now · S", "In your own words · O"]);
    assert.deepEqual([now.notice, await window.page.locator("#notice").getAttribute("role")], ["Asked pilot.", "status"]);
    await window.page.keyboard.press("Escape");
    assert.deepEqual(verbs(await seen(window.page)), ["Not now · S", "Ask", "In your own words · O"]);
    assert.equal(now.place, "‹ 1 of 2 ›", "asking put the card aside");
    assert.deepEqual(window.acts.map(({ op }) => op), ["query"], "asking answered, held or sent something else");
    assert.equal(await window.page.getByRole("button", { name: "Undo" }).count(), 0);
  });

  test("the reply of the worker stands under the choices, with the name of its Task in small", async (t) => {
    const window = await opened(t, { plans: [berth({ asked: [you(FREE)] })] }, DESK, false);
    assert.equal((await seen(window.page)).waits, WAITS);
    window.change("berth", (one) => ({ asked: [...one.asked, worker(FROM_NINE)] }));
    await window.page.locator("#calls .asked .answer").waitFor();
    const now = await seen(window.page);
    assert.deepEqual(talk(now), [you(FREE), worker(FROM_NINE)]);
    assert.equal(now.waits, "");
    const [mine, theirs] = now.said;
    assert.deepEqual([mine.from, theirs.from], ["You", "pilot"]);
    assert.ok(theirs.fromSize < theirs.textSize, `the name is ${theirs.fromSize} px beside words of ${theirs.textSize} px`);
    const lowest = Math.max(...now.choices.map(({ bottom }) => bottom));
    assert.ok(mine.top >= lowest && theirs.top >= mine.bottom, `the talk is not under the choices: ${JSON.stringify([lowest, mine.top, theirs.top])}`);
    assert.ok(now.foot[0].top >= theirs.bottom, "the foot row is not under the talk");
  });

  test("a card put aside comes back when its worker replies", async (t) => {
    const window = await opened(t, { plans: [berth({ asked: [you(FREE)] }), tide] }, PHONE, true);
    await window.page.getByRole("button", { name: "Not now" }).tap();
    await waitingLine(window.page).waitFor();
    assert.equal((await seen(window.page)).asks, "Sail with this tide?");
    window.change("tide", () => ({ intro: "The tide turns at four." }));
    await window.settled();
    assert.equal(await waitingLine(window.page).count(), 1, "another card brought it back");
    window.change("berth", (one) => ({ asked: [...one.asked, worker(FROM_NINE)] }));
    await window.until("the card with the reply is no longer aside", async () => (await waitingLine(window.page).count()) === 0);
    await window.page.getByRole("button", { name: "Next" }).tap();
    await window.page.locator("#calls .asked .answer").waitFor();
    assert.deepEqual(talk(await seen(window.page)), [you(FREE), worker(FROM_NINE)]);
  });

  for (const [kind, state] of Object.entries(WITHOUT_ASK)) {
    test(`${kind} offers no Ask`, async (t) => {
      const { page } = await opened(t, state, PHONE, true);
      const now = await seen(page);
      assert.ok(!verbs(now).includes("Ask"), `the foot row is ${verbs(now)}`);
      assert.equal(await ask(page).count(), 0);
    });
  }

  for (const [kind, state] of Object.entries(WITH_ASK)) {
    test(`on touch ${kind} has Ask between Not now and its own words, 44 px high and without a key`, async (t) => {
      const { page } = await opened(t, state, PHONE, true);
      const now = await seen(page);
      assert.deepEqual(verbs(now), ["Not now", "Ask", "In your own words"]);
      const asking = now.foot[1];
      assert.ok(asking.height >= TOUCH_TARGET && asking.width >= TOUCH_TARGET, `Ask is ${asking.width} by ${asking.height}`);
      assert.ok(asking.isOnTop && isInWindow(asking, now.window), `Ask is out of reach: ${JSON.stringify(asking)}`);
      assert.equal(new Set(now.foot.map(({ top }) => Math.round(top))).size, 1, "the verbs are not one row");
    });
  }

  test("a question mark still shows the keys, and Ask has no key of its own on the deck", async (t) => {
    const { page } = await opened(t, { plans: [berth()] }, DESK, false);
    assert.deepEqual(verbs(await seen(page)), ["Not now · S", "Ask", "In your own words · O"]);
    await page.keyboard.press("?");
    assert.equal(await page.locator("dialog[open]").getAttribute("aria-label"), "Keys");
    assert.equal(await page.locator("#calls input.own").count(), 0);
    await page.keyboard.press("Escape");
    await page.keyboard.press("Control+k");
    await page.keyboard.type("ask the worker");
    assert.match(await page.locator("dialog[open] [aria-selected=true]").innerText(), /^Ask the worker about this card/);
    await page.keyboard.press("Enter");
    await page.locator("#calls input.own").waitFor();
    assert.equal((await seen(page)).field.hint, HINT);
  });

  test("a long talk leaves every choice in reach by scrolling, and the foot row in view", async (t) => {
    const { page } = await opened(t, { plans: [berth({ asked: longTalk }), tide] }, PHONE, true);
    const card = page.locator("#calls .call");
    assert.ok((await seen(page)).scrolls, "the card is as tall as its talk");
    for (const scrolled of [0, 150, 100000]) {
      await card.evaluate((one, to) => one.scrollTo(0, to), scrolled);
      const now = await seen(page);
      assert.deepEqual(verbs(now), ["Not now", "Ask", "In your own words"]);
      for (const control of now.foot) {
        assert.ok(control.isOnTop && control.height >= TOUCH_TARGET, `scrolled to ${scrolled}, something lies over ${control.says}`);
        assert.ok(control.top >= now.card.top && control.bottom <= now.card.bottom + 1 && isInWindow(control, now.window), `scrolled to ${scrolled}, ${control.says} is out of view`);
      }
    }
    for (const nth of [0, 1]) {
      await card.locator(".choice").nth(nth).evaluate((choice) => choice.scrollIntoView({ block: "center" }));
      const now = await seen(page);
      const choice = now.choices[nth];
      assert.ok(choice.isOnTop && choice.top >= now.card.top && choice.bottom <= now.foot[0].top && isInWindow(choice, now.window), `${choice.says} cannot be reached: ${JSON.stringify(choice)}`);
    }
    await card.evaluate((one) => one.scrollTo(0, 100000));
    const last = (await seen(page)).said.at(-1);
    assert.ok(last.bottom <= (await seen(page)).foot[0].top + 1, "the foot row lies over the last word");
  });

  test("own words still answer, also after the field was open for a question", async (t) => {
    const window = await opened(t, { plans: [berth()] }, PHONE, true);
    await ask(window.page).tap();
    await window.page.locator("#calls input.own").waitFor();
    assert.deepEqual(verbs(await seen(window.page)), ["Not now", "In your own words"]);
    await ownWords(window.page).tap();
    await window.until("the field takes an answer", async () => (await seen(window.page)).field?.hint === "Your answer, then Enter");
    await window.page.keyboard.type("The");
    assert.equal((await seen(window.page)).field.label, AN_ANSWER);
    assert.equal(await window.page.getByRole("textbox", { name: AN_ANSWER, exact: true }).count(), 1);
    assert.deepEqual(verbs(await seen(window.page)), ["Not now", "Ask"]);
    await window.page.keyboard.type(" inner basin");
    await window.page.keyboard.press("Enter");
    assert.deepEqual((await window.told("hold")).actions, [{ op: "own", plan: "berth", version: "v1", item: "berth", text: "The inner basin" }]);
    assert.ok(!window.acts.some(({ op }) => op === "query"), "the answer went as a question");
  });

  test("a second question typed right after Enter goes to the worker too, and its letters pick nothing", async (t) => {
    const window = await opened(t, { plans: [berth(), tide] }, DESK, false);
    await ask(window.page).click();
    await window.page.keyboard.type(FREE);
    await window.page.keyboard.press("Enter");
    await window.page.keyboard.type("as before, or b?");
    await window.until("the first question is on the card", async () => (await seen(window.page)).said.length === 1);
    await window.settled();
    assert.deepEqual([(await seen(window.page)).field?.value, (await seen(window.page)).field?.isFocused], ["as before, or b?", true]);
    await window.page.keyboard.press("Enter");
    assert.equal((await window.told("query", 2)).text, "as before, or b?");
    await window.until("both questions are on the card", async () => (await seen(window.page)).said.length === 2);
    const now = await seen(window.page);
    assert.deepEqual(talk(now), [you(FREE), you("as before, or b?")]);
    assert.equal(now.place, "‹ 1 of 2 ›", "a letter put the card aside");
    assert.deepEqual(window.acts.map(({ op }) => op), ["query", "query"], "a letter of the question answered the card");
  });

  test("on a card without choices a question is never sent as the answer, also the one typed next", async (t) => {
    const window = await opened(t, { plans: [word] }, DESK, false);
    const before = await seen(window.page);
    assert.deepEqual([verbs(before), before.field.label], [["Not now · S", "Ask"], AN_ANSWER]);
    await ask(window.page).click();
    await window.until("the field takes a question", async () => (await seen(window.page)).field?.label === TO_THE_WORKER);
    await window.page.keyboard.type(FREE);
    await window.page.keyboard.press("Enter");
    await window.until("the question is on the card", async () => (await seen(window.page)).said.length === 1);
    await window.settled();
    assert.equal((await seen(window.page)).field.label, TO_THE_WORKER, "the field became the answer's under the cursor");
    await window.page.locator("#calls input.own").click();
    await window.page.keyboard.type("And the outer mole?");
    await window.page.keyboard.press("Enter");
    assert.equal((await window.told("query", 2)).text, "And the outer mole?");
    assert.deepEqual(window.acts.map(({ op }) => op), ["query", "query"], "a question went out as the answer");
    await window.page.keyboard.press("Escape");
    await window.until("the field takes the answer again", async () => (await seen(window.page)).field?.label === AN_ANSWER);
    assert.equal((await seen(window.page)).field.isFocused, false);
  });

  test("a question typed on a decision named ask stays a question", async (t) => {
    const window = await opened(t, { plans: [ferry] }, DESK, false);
    await ask(window.page).click();
    await window.page.keyboard.type(FREE);
    await window.page.keyboard.press("Escape");
    await window.settled();
    const now = await seen(window.page);
    assert.deepEqual([now.field?.value, now.field?.label, now.field?.hint], [FREE, TO_THE_WORKER, HINT]);
    await window.page.locator("#calls input.own").click();
    await window.page.keyboard.press("Enter");
    assert.deepEqual(await window.told("query"), { op: "query", plan: "ferry", version: "v1", item: "ask", text: FREE });
    assert.deepEqual(window.acts.map(({ op }) => op), ["query"]);
  });

  test("at 360 wide on touch the three verbs are whole, in reach and 44 px high", async (t) => {
    const { page } = await opened(t, { plans: [berth()] }, NARROW_PHONE, true);
    const now = await seen(page);
    assert.deepEqual(verbs(now), ["Not now", "Ask", "In your own words"]);
    for (const control of now.foot) {
      assert.ok(control.height >= TOUCH_TARGET && control.width >= TOUCH_TARGET, `${control.says} is ${control.width} by ${control.height}`);
      assert.ok(control.isOnTop && isInWindow(control, now.window) && control.left >= now.card.left && control.right <= now.card.right, `${control.says} is cut: ${JSON.stringify(control)}`);
    }
    const inARow = (a, b) => Math.abs(a.top - b.top) < 1;
    for (const [nth, control] of now.foot.entries()) for (const other of now.foot.slice(nth + 1)) assert.ok(inARow(control, other) ? control.right <= other.left : control.bottom <= other.top, `${control.says} lies over ${other.says}`);
  });

  test("words Fleet did not take stay in the field, and the reason is said", async (t) => {
    const refuses = (act) => (act.op === "query" ? "Fleet did not do it: fleet is away" : "");
    const window = await opened(t, { plans: [berth()] }, DESK, false, { refuses });
    await ask(window.page).click();
    await window.page.keyboard.type(FREE);
    await window.page.keyboard.press("Enter");
    await window.told("query");
    await window.until("the reason", async () => (await seen(window.page)).notice.includes("Fleet did not do it: fleet is away"));
    const now = await seen(window.page);
    assert.deepEqual([now.field?.value, now.field?.hint], [FREE, HINT]);
    assert.deepEqual([talk(now), now.waits], [[], ""]);
  });

  test("Escape closes the field of a question as it closes the one of own words", async (t) => {
    const { page } = await opened(t, { plans: [berth()] }, DESK, false);
    await ask(page).click();
    await page.locator("#calls input.own").waitFor();
    await page.keyboard.press("Escape");
    assert.equal(await page.locator("#calls input.own").count(), 0);
    assert.deepEqual(verbs(await seen(page)), ["Not now · S", "Ask", "In your own words · O"]);
  });
});
