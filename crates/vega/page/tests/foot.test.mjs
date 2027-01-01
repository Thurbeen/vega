import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { member, plan, stuck, vega } from "./support.mjs";

const PHONES = [[360, 740], [390, 844]];
const PHONE = [390, 844];
const PHONE_WITH_KEYBOARD = [390, 500];
const DESK = [1440, 900];
const TOUCH_TARGET = 44;
const FARTHEST_FROM_THE_FIELD = 40;
const NEAR = 4;
const ON_THE_DESK_BEFORE = { card: { left: 440, top: 163, width: 560, height: 418 }, choices: [286, 361, 437], field: { top: 843 } };

const berth = plan("berth", [{
  id: "berth", question: "Which berth takes the grain ship tonight?", recommend: "A", reason: "The crane reaches every hold from there.",
  options: [
    { key: "A", label: "The quay wall", then: "the crane unloads it before dawn" },
    { key: "B", label: "The outer mole", then: "lighters carry the grain in" },
    { key: "C", label: "Wait for the tide", then: "the ship anchors until morning" },
  ],
}], { request: "Unload the grain ship" });
const crane = { id: "crane", kind: "permission", tool: "Bash", detail: "crane lower --hook 2 --onto quay-wall", always: null };
const lanterns = stuck("lanterns", { request: "Light the lanterns", summary: "The lantern store is locked.\nThe worker has no key to it." });
const folder = { agent: "Claude Code", name: "quay-wall", folders: ["/home/person/work/harbour-ledger/quay-wall"], settings: "/home/person/.claude.json", grant: "settings\nkey", isGiven: false, hasSession: true };
const lamps = {
  id: "lamps", kind: "question",
  asks: [
    { header: "", question: "Which lanterns burn tonight?", several: true, options: [{ label: "pier", name: "The pier lanterns", recommended: false, description: "" }] },
    { header: "", question: "Where does the crane rest?", several: false, options: [{ label: "wall", name: "At the quay wall", recommended: false, description: "" }] },
  ],
};
const mooring = plan("mooring", [{ id: "go", question: "Moor the ferry at the quay wall?", options: [{ key: "approve", label: "Approve" }] }], { request: "Moor the ferry", approves: true, title: "The mooring plan" });
const tide = plan("tide", [{ id: "tide", question: "Sail with this tide?", options: [{ key: "A", label: "Sail" }, { key: "B", label: "Stay" }] }], { request: "Read the tide table", change: "https://forge.example/harbour/ledger/pull/4" });
const waiting = { plans: [berth, tide], ended: [lanterns] };
const manifest = plan("manifest", [{
  id: "manifest", question: "Which holds does the crane empty first?",
  options: Array.from({ length: 9 }, (_, n) => ({ key: `h${n}`, label: `Hold ${n + 1}`, then: "its grain goes to the quay wall" })),
}], { request: "Unload the grain ship", intro: "The harbour master wants the lanterns lit before the first hold opens. ".repeat(6) });

const LABELS = ["The quay wall", "The outer mole", "Wait for the tide"];
const VERBS = ["Not now", "In your own words"];
const KINDS = {
  "a question": [{ plans: [berth] }, VERBS],
  "a question with a change": [{ plans: [tide] }, [...VERBS, "Its change"]],
  "a permission": [{ requests: [crane] }, ["Not now"]],
  "a stuck worker": [{ ended: [lanterns] }, VERBS],
  "a folder to trust": [{ workers: [member("lanterns", "you")], ended: [stuck("lanterns", { outcome: "trust", summary: "", trust: folder })] }, VERBS],
  "a sign-in": [{ agent: "down", signing: "browser" }, ["Not now", "No browser opened, or it shows a code", "I have signed in"]],
  "one question of several": [{ requests: [lamps] }, [...VERBS, "Do not answer"]],
  "a plan to approve": [{ plans: [mooring] }, ["Not now"]],
  "an agent that stopped": [{ agent: "down" }, ["Not now"]],
};

async function opened(t, state, [width, height], isTouch, more = {}) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}), ...more };
  const window = await vega(t, state, { how });
  await window.page.locator("#calls .call").waitFor();
  await window.settled();
  return window;
}

const seen = (page) => page.evaluate(() => {
  const plain = ({ left, top, right, bottom, width, height }) => ({ left, top, right, bottom, width, height });
  const isShown = (one) => one.getClientRects().length > 0;
  const pressable = (one) => {
    const box = one.getBoundingClientRect();
    const isOnTop = one.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2));
    return { ...plain(box), says: one.getAttribute("aria-label") || one.innerText.replace(/\s+/g, " ").trim(), isOnTop };
  };
  const all = (where) => [...document.querySelectorAll(where)].filter(isShown).map(pressable);
  const card = document.querySelector("#calls .call");
  const deck = [card, ...document.querySelectorAll("#place > *")].filter((one) => one && isShown(one)).map((one) => one.getBoundingClientRect().bottom);
  const own = document.querySelector("#calls input.own");
  return {
    asks: card?.querySelector("h2").innerText ?? "", card: card ? plain(card.getBoundingClientRect()) : null, scrolls: card ? card.scrollHeight > card.clientHeight + 1 : false,
    foot: all("#calls .call .foot :is(button, a)"), choices: all("#calls .call .choice"), pager: all("#place button"), place: document.querySelector("#place").innerText.replace(/\s+/g, " ").trim(),
    sent: all("#sent button"), sky: document.querySelector("#calls .nothing")?.innerText ?? "", field: plain(document.querySelector("#box").getBoundingClientRect()),
    deckEnds: Math.max(...deck), own: own && { ...plain(own.getBoundingClientRect()), isFocused: document.activeElement === own },
    window: { width: innerWidth, height: innerHeight },
  };
});

const isInWindow = (box, { width, height }) => box.left >= -1 && box.top >= -1 && box.right <= width + 1 && box.bottom <= height + 1;
const named = (controls, name) => controls.find(({ says }) => says.startsWith(name));
const waitingLine = (page) => page.getByRole("button", { name: /^Waiting for you/ });
const asked = (page, question) => page.locator("#calls h2", { hasText: question }).waitFor();

async function notNow(window, then) {
  await window.page.getByRole("button", { name: "Not now" }).tap();
  await asked(window.page, then);
  await window.settled();
}

describe("the verbs at the foot of a card", { concurrency: 2 }, () => {
  for (const phone of PHONES) {
    test(`at ${phone.join("x")} on touch the deck rests on the message field, with no empty band under it`, async (t) => {
      for (const state of [waiting, { plans: [berth] }]) {
        const { page } = await opened(t, state, phone, true);
        const now = await seen(page);
        const gap = now.field.top - now.deckEnds;
        assert.ok(gap >= 0 && gap <= FARTHEST_FROM_THE_FIELD, `${gap} px lie between the deck and the field`);
        assert.ok(now.card.top >= 0 && now.choices.every((choice) => isInWindow(choice, now.window)), "the card is cut");
      }
    });
  }

  for (const [kind, [state, verbs]] of Object.entries(KINDS)) {
    test(`on touch ${kind} has its foot row in one order, 44 px high, with no key letters`, async (t) => {
      const { page } = await opened(t, state, PHONE, true);
      const now = await seen(page);
      assert.deepEqual(now.foot.map(({ says }) => says.replace(/ \(.*\)$/, "")), verbs);
      for (const control of now.foot) {
        assert.ok(control.height >= TOUCH_TARGET, `${control.says} is ${control.height} high`);
        assert.ok(control.isOnTop && isInWindow(control, now.window), `${control.says} is out of reach: ${JSON.stringify(control)}`);
      }
      const tops = new Set(now.foot.map(({ top }) => Math.round(top)));
      if (verbs.length <= 2) assert.equal(tops.size, 1, "the verbs are one row");
    });
  }

  test("with a fine pointer the verbs keep their key letters, in the same order", async (t) => {
    const { page } = await opened(t, { plans: [berth] }, DESK, false);
    assert.deepEqual((await seen(page)).foot.map(({ says }) => says), ["Not now · S", "In your own words · O"]);
  });

  test("on a desk the card, its choices and the field stay where they were", async (t) => {
    const { page } = await opened(t, waiting, DESK, false);
    const now = await seen(page);
    const { card, choices, field } = ON_THE_DESK_BEFORE;
    for (const side of ["left", "top", "width", "height"]) assert.ok(Math.abs(now.card[side] - card[side]) <= NEAR, `the card's ${side} is ${now.card[side]}, and was ${card[side]}`);
    assert.deepEqual(now.choices.map(({ top }) => Math.abs(top - choices.shift()) <= NEAR), [true, true, true], JSON.stringify(now.choices.map(({ top }) => top)));
    assert.ok(Math.abs(now.field.top - field.top) <= NEAR, `the field is at ${now.field.top}`);
    assert.equal(now.place, "‹ 1 of 3 ›");
  });

  test("Not now puts a card aside, and one line says how many wait while another card is up", async (t) => {
    const window = await opened(t, waiting, PHONE, true);
    assert.equal(await waitingLine(window.page).count(), 0, "nothing waits at first");
    const { asks } = await seen(window.page);
    await window.page.getByRole("button", { name: "Not now" }).tap();
    await waitingLine(window.page).waitFor();
    await window.settled();
    const now = await seen(window.page);
    assert.notEqual(now.asks, asks);
    assert.equal(named(now.pager, "Waiting").says, "Waiting for you · 1");
    for (const control of now.pager) assert.ok(control.height >= TOUCH_TARGET && control.width >= TOUCH_TARGET && control.isOnTop, `${control.says} is ${control.width} by ${control.height}`);
    assert.deepEqual(now.pager.map(({ says }) => says), ["Previous", "Next", "Waiting for you · 1"]);
    assert.ok(now.field.top - now.deckEnds <= FARTHEST_FROM_THE_FIELD, "the line leaves a band under the deck");
  });

  test("a tap on the line brings all back, the one put aside first on top", async (t) => {
    const window = await opened(t, { plans: [berth, tide, mooring] }, PHONE, true);
    await notNow(window, "Sail with this tide?");
    await notNow(window, "1 decision to take");
    assert.equal((await seen(window.page)).place, "‹ 1 of 3 › Waiting for you · 2");
    await waitingLine(window.page).tap();
    await asked(window.page, "Which berth takes the grain ship tonight?");
    assert.equal((await seen(window.page)).place.replace(/\d of/, "n of"), "‹ n of 3 ›");
  });

  test("when every card is aside the same line is under the sky, and S brings them back", async (t) => {
    const window = await opened(t, { plans: [berth] }, DESK, false);
    await window.page.keyboard.press("s");
    await waitingLine(window.page).waitFor();
    const now = await seen(window.page);
    assert.equal(now.place, "Waiting for you · 1");
    assert.doesNotMatch(now.sky, /Put aside|Nothing needs you/);
    await window.page.waitForTimeout(500);
    await window.page.keyboard.press("s");
    await asked(window.page, "Which berth takes the grain ship tonight?");
    assert.equal(await waitingLine(window.page).count(), 0);
  });

  test("what is aside stays aside when the page loads again, and a card that changed comes back", async (t) => {
    const window = await opened(t, waiting, PHONE, true);
    const first = (await seen(window.page)).asks;
    await window.page.getByRole("button", { name: "Not now" }).tap();
    await waitingLine(window.page).waitFor();
    const second = (await seen(window.page)).asks;
    await window.page.reload();
    await window.page.locator("#calls .call").waitFor();
    await window.settled();
    const again = await seen(window.page);
    assert.equal(again.asks, second, "the card put aside is on top again");
    assert.equal(named(again.pager, "Waiting")?.says, "Waiting for you · 1");
    assert.equal(first, "Which berth takes the grain ship tonight?");
    window.change("berth", () => ({ version: "v2" }));
    await window.until("the changed card is no longer aside", async () => (await waitingLine(window.page).count()) === 0);
  });

  test("a card taller than the room scrolls inside itself, and its foot row stays in view", async (t) => {
    const { page } = await opened(t, { plans: [manifest, tide] }, PHONE, true);
    const atRest = await seen(page);
    assert.ok(atRest.scrolls, "the card is as tall as its text");
    assert.ok(atRest.field.top - atRest.deckEnds <= FARTHEST_FROM_THE_FIELD);
    for (const scrolled of [0, 120, 100000]) {
      await page.locator("#calls .call").evaluate((card, to) => card.scrollTo(0, to), scrolled);
      const now = await seen(page);
      assert.deepEqual(now.foot.map(({ says }) => says), VERBS);
      for (const control of now.foot) {
        assert.ok(control.isOnTop && control.height >= TOUCH_TARGET, `scrolled to ${scrolled}, something lies over ${control.says}`);
        assert.ok(control.top >= now.card.top && control.bottom <= now.card.bottom + 1 && isInWindow(control, now.window), `scrolled to ${scrolled}, ${control.says} is out of view`);
      }
    }
    await page.locator("#calls .call").evaluate((card) => card.scrollTo(0, 0));
    await page.getByRole("button", { name: "In your own words" }).tap();
    await page.locator("#calls input.own").waitFor();
    const writing = await seen(page);
    assert.ok(writing.own.isFocused && writing.own.top >= writing.card.top && writing.own.bottom <= writing.foot[0].top, `the foot row lies over the field: ${JSON.stringify([writing.own, writing.foot[0]])}`);
  });

  test("a choice still answers in one tap, and Undo is 44 px high", async (t) => {
    const window = await opened(t, waiting, PHONE, true);
    const { choices } = await seen(window.page);
    assert.deepEqual(choices.map(({ says }) => LABELS.find((label) => says.includes(label))), LABELS);
    await window.page.touchscreen.tap(choices[0].left + choices[0].width / 2, choices[0].top + choices[0].height / 2);
    assert.deepEqual((await window.told("hold")).actions, [{ op: "pick", plan: "berth", version: "v1", item: "berth", key: "A" }]);
    await window.page.getByRole("button", { name: "Undo" }).waitFor();
    await window.settled();
    const now = await seen(window.page);
    const undo = named(now.sent, "Undo");
    assert.ok(undo.height >= TOUCH_TARGET && undo.width >= TOUCH_TARGET && undo.isOnTop, `Undo is ${undo.width} by ${undo.height}`);
    assert.ok(isInWindow(undo, now.window) && now.field.top - now.deckEnds <= FARTHEST_FROM_THE_FIELD, "Undo pushes the deck off the field");
    await window.page.getByRole("button", { name: "Undo" }).tap();
    assert.equal((await window.told("undo")).card, "berth");
  });

  test("Dismiss on an answer that was not sent is 44 px high on touch", async (t) => {
    const unsent = [{ card: "gone", said: "“The quay wall” · Unload the grain ship", actions: [], why: "Fleet is away." }];
    const { page } = await opened(t, { ...waiting, unsent }, PHONE, true);
    const now = await seen(page);
    const dismiss = named(now.sent, "Dismiss");
    assert.ok(dismiss.height >= TOUCH_TARGET && dismiss.width >= TOUCH_TARGET && dismiss.isOnTop, `Dismiss is ${dismiss.width} by ${dismiss.height}`);
    assert.ok(isInWindow(dismiss, now.window));
  });

  test("a single card says nothing under itself on touch, and says it is the only one on a desk", async (t) => {
    assert.equal((await seen((await opened(t, { plans: [berth] }, PHONE, true)).page)).place, "");
    assert.equal((await seen((await opened(t, { plans: [berth] }, DESK, false)).page)).place, "the only one");
  });

  test("with the keyboard up, the field for own words is in view and the foot row is too", async (t) => {
    const { page } = await opened(t, waiting, PHONE_WITH_KEYBOARD, true);
    await page.getByRole("button", { name: "In your own words" }).tap();
    await page.locator("#calls input.own").waitFor();
    const now = await seen(page);
    assert.ok(now.own.isFocused && isInWindow(now.own, now.window) && now.own.top >= now.card.top && now.own.bottom <= now.card.bottom, JSON.stringify(now.own));
    assert.deepEqual(now.foot.map(({ says }) => says), ["Not now"]);
    assert.ok(now.foot[0].isOnTop && isInWindow(now.foot[0], now.window) && now.foot[0].top >= now.own.bottom - 1, JSON.stringify(now.foot));
  });
});
