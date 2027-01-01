import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { decision, option, plan, stuck, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const HOUR = 3_600_000;
const WORDS = "Get the harbour ready for winter: the grain ships come early this year, so look at the cranes first, then at the lanterns, and tell me before anything is taken apart or sent away for repair.";
const crane = { ...decision("crane", [option("A", "The north crane"), option("B", "The south crane")]), question: "Which crane is checked first?", recommend: "B", reason: "It lifts the grain." };
const asked = (more = {}) => plan("winter", [crane], { task: "crane-check", request: "Ready the harbour", words: WORDS, since: Date.now() - 2 * HOUR, ...more });

async function opened(t, state) {
  const window = await vega(t, state, { how: PHONE });
  await window.page.locator("#calls .call").waitFor();
  await window.settled();
  return window.page;
}

const top = (page, where) => page.locator(where).first().evaluate((one) => one.getBoundingClientRect().top);

describe("a card carries its own context", { concurrency: 2 }, () => {
  test("it names the worker, quotes the request with its age, and gives the advice before the choices", async (t) => {
    const page = await opened(t, { plans: [asked()] });
    assert.equal((await page.locator(".call .who").innerText()).trim(), "crane-check asks");
    assert.equal(await page.locator(".quoted small").innerText(), "The request · started 2 h ago");
    assert.ok(await top(page, ".quoted") < await top(page, ".call h2"));
    assert.ok(await top(page, ".call .reason") < await top(page, ".call .choice"));
  });

  test("a long request takes two lines until it is pressed", async (t) => {
    const page = await opened(t, { plans: [asked()] });
    const words = page.locator(".quoted q");
    const height = () => words.evaluate((one) => [one.clientHeight, one.scrollHeight, parseFloat(getComputedStyle(one).lineHeight)]);
    const [folded, whole, line] = await height();
    assert.ok(folded <= 2 * line + 1 && whole > folded, `${folded} of ${whole}`);
    await page.locator(".quoted summary").tap();
    const [open, all] = await height();
    assert.ok(open >= all && open > folded);
  });

  test("the quote dresses nothing else: the list of workers looks as before", async (t) => {
    const page = await opened(t, { plans: [asked()] });
    const fonts = await page.evaluate(() => {
      const probe = Object.assign(document.createElement("div"), { className: "request", innerHTML: "<small>at work</small>" });
      document.querySelector("#crew").append(probe);
      return [getComputedStyle(probe.firstChild).fontFamily, getComputedStyle(probe).fontFamily];
    });
    assert.equal(fonts[0], fonts[1]);
  });

  test("its age goes on while the card waits", async (t) => {
    const window = await vega(t, { plans: [asked()] }, { how: PHONE });
    await window.settled();
    await window.page.evaluate((later) => { const now = Date.now; Date.now = () => now() + later; }, 5 * HOUR);
    window.show({ news: true });
    await window.until("the age went on", async () => (await window.page.locator(".call details small").innerText()).endsWith("started 7 h ago"));
  });

  test("at a desk a click opens the request, also with several cards", async (t) => {
    const { page } = await vega(t, { plans: [asked(), plan("tide", [decision("tide")])] }, { how: { viewport: { width: 1280, height: 800 } } });
    await page.locator(".call summary").click();
    assert.ok(await page.locator(".call details").evaluate((one) => one.open));
  });

  test("a worker that is stuck shows the request it stopped on", async (t) => {
    const page = await opened(t, { ended: [stuck("lanterns", { words: WORDS, since: Date.now() - 50 * HOUR })] });
    assert.match(await page.locator(".quoted").innerText(), /started 2 days ago/);
  });

  test("without quoted words the card names the request as before, and quotes nothing", async (t) => {
    const page = await opened(t, { plans: [asked({ words: "", since: null })] });
    assert.equal((await page.locator(".call .who").innerText()).trim(), "The worker on Ready the harbour asks");
    assert.equal(await page.locator(".quoted").count(), 0);
  });
});
