import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";
import { OPEN, decision, htmlPlan, option, plan, root, said, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const DESK = { viewport: { width: 1280, height: 800 } };
const ALMOST_ALL = 0.85;
const UNTIL_THEY_MAY_LEAVE_AGAIN = 2100;
const reports = await readFile(new URL("scrolled.html", root), "utf8").catch(() => "");
const holder = await readFile(new URL("holder.html", root), "utf8");
const held = (page) => holder.replace("SANDBOX", "allow-scripts").replace("ADDRESS", `data:text/html,${encodeURIComponent(page)}`);
const lines = Array.from({ length: 90 }, (_, n) => `Berth ${n + 1} is free until the tide turns, and the harbour master knows it.`);
const body = `<!DOCTYPE html><body style="margin:0"><pre id="wide" style="width:200px;min-height:80vh;overflow:auto">${"a long line of the log ".repeat(20)}</pre>${lines.map((line) => `<p>${line}</p>`).join("")}${reports}</body>`;
const documents = new Proxy({}, { get: () => [...lines.map(said), { kind: "decision", id: "pier" }] });
const pier = { ...decision("pier", [option("A", "The north pier"), option("B", "The mole")]), question: "Which pair of cranes unloads first?" };
const asked = plan("one", [pier, decision("light")], { artifact: "plan", revision: 1 });
const onPage = { plans: [asked], artifacts: [htmlPlan] };
const inText = { plans: [asked], artifacts: [{ ...htmlPlan, path: "plan.md", copies: [{ ...htmlPlan.copies[0], markdown: true }] }] };
const manifest = plan("manifest", [{ id: "hold", question: "Which hold is emptied first?", options: Array.from({ length: 14 }, (_, n) => option(`h${n}`, `Hold ${n + 1}, its grain goes to the quay wall before the tide`)) }]);

async function opened(t, state, how = PHONE, more = {}) {
  const window = await vega(t, state, { how, body, documents, ...more });
  const { page } = window;
  await page.getByRole("button", { name: OPEN }).first().click();
  await window.settled();
  return window;
}

const shows = (page, where) => page.locator(where).first().isVisible();
const height = (page, where) => page.locator(where).first().evaluate((one) => one.getBoundingClientRect().height);
const inFrame = async (page, run, to) => (await (await page.locator("#page iframe").elementHandle()).contentFrame()).evaluate(run, to);
const scrollPage = (page, by) => inFrame(page, (by) => {
  dispatchEvent(new Event("touchstart"));
  scrollBy(0, by);
}, by);
const scrollText = (page, by) => page.locator("#document").evaluate((place, by) => place.scrollBy({ top: by, behavior: "instant" }), by);
const areBack = (window, where) => window.until(`${where} is back`, () => shows(window.page, where));
const areAside = (window, where) => window.until(`${where} steps aside`, async () => !(await shows(window.page, where)));

describe("room to read on a phone", { concurrency: 2 }, () => {
  test("the bars under a worker's page step aside while it scrolls down and come back on the way up", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    assert.equal(await shows(page, "#done"), false);
    assert.equal(await shows(page, "#page > .about:not(.asks)"), false);
    assert.ok((await height(page, "#page iframe")) >= 844 * ALMOST_ALL, `the page has ${await height(page, "#page iframe")} of 844`);
    assert.ok(await page.getByRole("button", { name: "Close", exact: true }).isVisible(), "the way out stays");
    await scrollPage(page, -60);
    await areBack(window, "#page > .over");
    assert.ok(await shows(page, "#done"));
  });

  test("at the end of a worker's page the bars are back and stay", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await scrollPage(page, 100000);
    await areBack(window, "#page > .over");
    await window.settled();
    await scrollPage(page, 100000);
    await window.settled();
    assert.ok(await shows(page, "#page > .over"));
  });

  test("at the end of a worker's page its last line stays in view when the bars return", async (t) => {
    const window = await opened(t, onPage);
    await scrollPage(window.page, 300);
    await areAside(window, "#page > .over");
    await scrollPage(window.page, 100000);
    await areBack(window, "#page > .over");
    await window.until("the last line is in view", () => inFrame(window.page, () => [...document.querySelectorAll("p")].at(-1).getBoundingClientRect().bottom <= innerHeight));
  });

  test("at the end of a long card its foot row lies over no choice when the message field returns", async (t) => {
    const window = await vega(t, { plans: [manifest] }, { how: PHONE });
    const { page } = window;
    const card = page.locator("#calls > .call");
    await card.evaluate((one) => one.scrollTo(0, 200));
    await areAside(window, "#line");
    await card.evaluate((one) => one.scrollTo(0, 100000));
    await areBack(window, "#line");
    await window.until("the last choice is above the foot row", () => card.evaluate((one) => [...one.querySelectorAll(".choice")].at(-1).getBoundingClientRect().bottom <= one.querySelector(".foot").getBoundingClientRect().top + 1));
  });

  test("a wide line that scrolls sideways in a page changes nothing, and a word from elsewhere neither", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await inFrame(page, () => document.querySelector("#wide").scrollBy(80, 0));
    await page.evaluate(() => postMessage({ vega: "scrolled", by: -100, below: 0 }, "*"));
    await window.settled();
    assert.equal(await shows(page, "#page > .over"), false);
  });

  test("a step pressed in the head brings the decision bar back, though the page moves down to it", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await page.locator("#steps .group > .step").nth(1).tap();
    await scrollPage(page, 400);
    await window.settled();
    assert.ok(await shows(page, "#page > .over"));
  });

  test("a written plan gets the room too, and answering in the text brings the send bar back", async (t) => {
    const window = await opened(t, inText);
    const { page } = window;
    const before = await height(page, "#document");
    await scrollText(page, 400);
    await areAside(window, "#done");
    assert.ok((await height(page, "#document")) > before);
    await scrollText(page, -60);
    await areBack(window, "#done");
    await page.waitForTimeout(UNTIL_THEY_MAY_LEAVE_AGAIN);
    await scrollText(page, 400);
    await areAside(window, "#done");
    window.change("one", () => ({ picks: { pier: "A" } }));
    await areBack(window, "#done");
  });

  test("the message field steps aside while a long card scrolls, and a refusal brings it back", async (t) => {
    const window = await vega(t, { plans: [manifest] }, { how: PHONE });
    const { page } = window;
    await window.settled();
    const before = await height(page, "#calls .call");
    await page.locator("#calls .call").evaluate((card) => card.scrollBy(0, 60));
    await areAside(window, "#line");
    assert.ok((await height(page, "#calls .call")) > before);
    await page.locator("#calls .call").evaluate((card) => card.scrollBy(0, -60));
    await areBack(window, "#line");
  });

  test("a field with the focus in a bar keeps the bars", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await page.waitForTimeout(450);
    await page.locator("#page > .over input.own").first().focus();
    await scrollPage(page, 300);
    await window.settled();
    assert.ok(await shows(page, "#page > .over"));
  });

  test("a page read to its end moves no further than the bars take, also when it grew, and not under a field", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await scrollPage(page, 100000);
    await areBack(window, "#page > .over");
    await window.settled();
    const inView = () => inFrame(page, () => {
      const last = [...document.querySelectorAll("p")].find((one) => one.textContent.startsWith("Berth 90 "));
      return innerHeight - last.getBoundingClientRect().bottom;
    });
    const before = await inView();
    await inFrame(page, () => document.body.insertAdjacentHTML("beforeend", "<p style='height:3000px'>More berths</p><input><p style='height:150px'>The last berth</p>"));
    await page.setViewportSize({ width: 390, height: 744 });
    await window.settled();
    assert.ok(Math.abs((await inView()) - before) <= 2, `${before}, then ${await inView()}`);
    await scrollPage(page, 100000);
    await inFrame(page, () => document.querySelector("input").focus({ preventScroll: true }));
    await page.setViewportSize({ width: 390, height: 644 });
    await window.settled();
    const field = await inFrame(page, () => {
      const { top, bottom } = document.querySelector("input").getBoundingClientRect();
      return { top, bottom, window: innerHeight };
    });
    assert.ok(field.top >= 0 && field.bottom <= field.window, JSON.stringify(field));
  });

  test("a card drawn again from its top has the message field again", async (t) => {
    const window = await vega(t, { plans: [manifest] }, { how: PHONE });
    const { page } = window;
    await window.settled();
    await page.locator("#calls .call").evaluate((card) => card.scrollBy(0, 60));
    await areAside(window, "#line");
    window.show({ plans: [{ ...manifest, holds: 3 }] });
    await page.locator("#calls .holds").waitFor();
    await areBack(window, "#line");
  });

  test("a card that changed while the phone was locked has the message field again", async (t) => {
    const window = await vega(t, { plans: [manifest] }, { how: PHONE });
    const { page } = window;
    await window.settled();
    await page.locator("#calls .call").evaluate((card) => card.scrollBy(0, 60));
    await areAside(window, "#line");
    const lock = (isLocked) => page.evaluate((isLocked) => {
      Object.defineProperty(document, "hidden", { configurable: true, get: () => isLocked });
      Object.defineProperty(document, "visibilityState", { configurable: true, get: () => (isLocked ? "hidden" : "visible") });
      document.dispatchEvent(new Event("visibilitychange"));
    }, isLocked);
    await lock(true);
    window.show({ plans: [{ ...manifest, holds: 3 }] });
    await window.settled();
    window.show({ plans: [{ ...manifest, holds: 4 }] });
    await window.settled();
    await lock(false);
    window.show({ news: true });
    await areBack(window, "#line");
  });

  test("a page that moves only because a bar opened does not send the bar away", async (t) => {
    const window = await opened(t, onPage);
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await scrollPage(page, 100000);
    await areBack(window, "#page > .over");
    await inFrame(page, () => document.body.insertAdjacentHTML("beforeend", "<p style='height:3000px'>More berths</p>"));
    await page.waitForTimeout(UNTIL_THEY_MAY_LEAVE_AGAIN);
    await page.setViewportSize({ width: 390, height: 644 });
    await window.settled();
    await page.waitForTimeout(300);
    assert.ok(await shows(page, "#page > .over"));
    const at = await inFrame(page, () => scrollY);
    for (let turn = 0; turn < 4; turn += 1) {
      await page.locator("#page .fold").tap();
      await page.waitForTimeout(500);
    }
    assert.equal(await inFrame(page, () => scrollY), at);
  });

  test("a page that grew after it was read to its end makes room for the card once and then stays where it is", async (t) => {
    const plain = `<!DOCTYPE html><body style="margin:0">${lines.map((line) => `<p>${line}</p>`).join("")}${reports}</body>`;
    const window = await opened(t, onPage, PHONE, { body: plain });
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#page > .over");
    await scrollPage(page, 100000);
    await areBack(window, "#page > .over");
    await window.settled();
    await inFrame(page, () => document.body.insertAdjacentHTML("beforeend", "<p style='height:3000px'>More berths</p>"));
    const foldAndUnfold = async () => {
      for (const isFolded of [true, false]) {
        await page.locator("#page .fold").tap();
        await page.locator(`#page .fold[aria-expanded="${!isFolded}"]`).waitFor();
        await page.waitForTimeout(500);
      }
      return inFrame(page, () => scrollY);
    };
    const at = await foldAndUnfold();
    assert.deepEqual([await foldAndUnfold(), await foldAndUnfold()], [at, at]);
  });

  const slowPage = async (t) => {
    const next = `data:text/html,${encodeURIComponent(`<!DOCTYPE html><p>A short page</p>${reports}`)}`;
    const slow = held(body.replace("</body>", `<img src='https://slow.example/one.png'><script>addEventListener("next", () => { location.href = ${JSON.stringify(next)}; })</script></body>`));
    let letGo;
    const gate = new Promise((done) => { letGo = done; });
    const before = (page) => page.route("https://slow.example/**", async (route) => {
      await gate;
      await route.abort();
    });
    const window = await opened(t, onPage, PHONE, { body: slow, before });
    const { page } = window;
    const outer = await (await page.locator("#page iframe").elementHandle()).contentFrame();
    const unsure = outer.getByRole("button", { name: "Show the page all the same" });
    if (await unsure.isVisible()) await unsure.click();
    const frame = await (await outer.locator("iframe").elementHandle()).contentFrame();
    await frame.getByText("Berth 9 is free").waitFor();
    await frame.evaluate(() => {
      dispatchEvent(new Event("touchstart"));
      scrollBy(0, 300);
    });
    await areAside(window, "#done");
    return { window, frame, letGo };
  };

  test("a page whose pictures are slow keeps the room while it is read", async (t) => {
    const { window, frame, letGo } = await slowPage(t);
    letGo();
    await frame.waitForLoadState("load");
    await window.settled();
    await window.page.waitForTimeout(300);
    assert.equal(await shows(window.page, "#done"), false);
    await frame.evaluate(() => { dispatchEvent(new Event("next")); });
    await areBack(window, "#done");
  });

  test("a page that is left while it still loads brings the bars back with the next page", async (t) => {
    const { window, frame, letGo } = await slowPage(t);
    await frame.evaluate(() => { dispatchEvent(new Event("next")); });
    await areBack(window, "#done");
    letGo();
  });

  test("another card, and the next decision of a card, bring the message field back", async (t) => {
    const two = { ...manifest, items: [...manifest.items, decision("lantern")] };
    for (const [plans, goOn] of [
      [[manifest, plan("short", [decision("tide")])], (page) => page.getByRole("button", { name: "Next" }).tap()],
      [[two], (page) => page.locator(".choice").nth(3).tap()],
    ]) {
      const window = await vega(t, { plans }, { how: PHONE });
      const { page } = window;
      await window.settled();
      await page.locator("#calls .call").evaluate((card) => card.scrollBy(0, 60));
      await areAside(window, "#line");
      await page.waitForTimeout(450);
      await goOn(page);
      await areBack(window, "#line");
    }
  });

  test("another revision and another page in the frame bring the bars back", async (t) => {
    const copies = [1, 2].map((revision) => ({ ...htmlPlan.copies[0], revision, url: `${htmlPlan.copies[0].url}?r=${revision}` }));
    const window = await opened(t, { plans: [{ ...asked, revision: 2 }], artifacts: [{ ...htmlPlan, revision: 2, copies }] });
    const { page } = window;
    await scrollPage(page, 300);
    await areAside(window, "#done");
    await page.getByRole("button", { name: "r1", exact: true }).tap();
    await areBack(window, "#done");
  });

  test("through VEGA's own frame a page says nothing until it is read, and the next page brings the bars back", async (t) => {
    const window = await opened(t, onPage, PHONE, { body: held(`${body}<script>addEventListener("next", () => { location.href = "data:text/html,<p>A short page</p>"; })</script>`) });
    const { page } = window;
    await page.evaluate(() => {
      window.told = [];
      addEventListener("message", ({ data }) => window.told.push(data));
    });
    const inner = async () => {
      const outer = await (await page.locator("#page iframe").elementHandle()).contentFrame();
      const unsure = outer.getByRole("button", { name: "Show the page all the same" });
      if (await unsure.isVisible()) await unsure.click();
      return (await outer.locator("iframe").elementHandle()).contentFrame();
    };
    const frame = await inner();
    await frame.getByText("Berth 9 is free").waitFor();
    await window.settled();
    assert.deepEqual(await page.evaluate(() => window.told), []);
    await frame.evaluate(() => {
      dispatchEvent(new Event("touchstart"));
      scrollBy(0, 300);
    });
    await areAside(window, "#done");
    await frame.evaluate(() => { dispatchEvent(new Event("next")); });
    await areBack(window, "#done");
  });

  test("a page that jumps before it was touched is not read yet", async (t) => {
    const window = await opened(t, onPage);
    await window.page.waitForTimeout(1100);
    await inFrame(window.page, () => scrollBy(0, 900));
    await window.settled();
    assert.ok(await shows(window.page, "#page > .over"));
  });

  test("a page that hides and shows the bars without end leaves room for an answer", async (t) => {
    const restless = `<body><script>let n = 0; setInterval(() => { n += 1; parent.postMessage({ vega: "scrolled", top: n % 2 ? 0 : 5000, by: n % 2 ? -5000 : 5000, below: 99999 }, "*"); }, 100)</script></body>`;
    const window = await opened(t, onPage, PHONE, { body: restless });
    await window.page.waitForTimeout(1200);
    await window.until("a press counts", async () => {
      await window.page.evaluate(() => document.querySelector("#page .opt").dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })));
      return window.acts.some(({ op }) => op === "pick");
    });
  });

  test("the bars that came back stay long enough for an answer, however often a page sends them away", async (t) => {
    const sly = `<body><script>const say = (by) => parent.postMessage({ vega: "scrolled", by, below: 99999 }, "*"); const turn = () => { say(5000); setTimeout(() => say(-5000), 1680); }; turn(); setInterval(turn, 2030)</script></body>`;
    const window = await opened(t, onPage, PHONE, { body: sly });
    const { page } = window;
    await window.until("a choice that can be pressed", async () => {
      if (await shows(page, "#page .opt")) await page.locator("#page .opt").first().evaluate((one) => one.dispatchEvent(new MouseEvent("click", { bubbles: true, detail: 1 })));
      return window.acts.some(({ op }) => op === "pick");
    });
  });

  test("the interface of a worker cannot take away the line that names it", async (t) => {
    const posing = `<body><script>let n = 0; setInterval(() => { n += 100; parent.postMessage({ vega: "scrolled", top: n, by: 100, below: 99999 }, "*"); }, 50)</script></body>`;
    let window;
    const live = () => ({ found: "shows", url: new URL("/worker/x", window.page.url()).href, sandbox: "allow-scripts" });
    window = await vega(t, { plans: [plan("one", ["a", "b", "c", "d"].map((id) => decision(id)), { artifact: "plan", revision: 1 })], artifacts: [{ ...htmlPlan, live: "http://127.0.0.1:9/" }] }, { how: PHONE, body: posing, live });
    const { page } = window;
    await page.getByRole("button", { name: OPEN }).first().click();
    await page.getByRole("button", { name: "Open the interface" }).click();
    await page.locator("#page > .about.live").waitFor();
    await page.waitForTimeout(1500);
    assert.ok(await shows(page, "#page > .about.live"));
  });

  test("at a desk every bar stays", async (t) => {
    const window = await opened(t, onPage, DESK);
    await scrollPage(window.page, 600);
    await window.settled();
    for (const bar of ["#page > .over", "#done", "#line"]) assert.ok(await shows(window.page, bar), bar);
  });
});
