import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { after, before, test } from "node:test";
import { chromium } from "playwright-core";

const root = new URL("..", import.meta.url);
const ASSETS = {
  "/": ["index.html", "text/html"],
  "/style.css": ["style.css", "text/css"],
  "/app.js": ["built/app.js", "text/javascript"],
};
const EVENT_LAG = 80;
const PAGE = '<p style="height:3000px">page</p><p id="b1">the second</p>';
const TRICK = `<p style="height:3000px">double-click the ball</p><script>
addEventListener("pointerdown", () => document.fullscreenElement && document.exitFullscreen());
addEventListener("click", () => document.documentElement.requestFullscreen(), { once: true });
</script>`;

const quiet = {
  log: [], agent: "ready", name: "Claude", task: "vega", busy: false, stopping: false, fleetError: "",
  workers: [], ended: [], commands: [], requests: [], queued: [], plans: [], artifacts: [],
};
const option = (key, label = `label ${key}`) => ({ key, label });
const plan = (key, items, more = {}) => ({
  key, version: "v1", task: key, repository: "", holds: 1, title: `Question from ${key}`, intro: "", artifact: "", revision: 0,
  items, picks: {}, own: {}, sending: false, changing: false, ...more,
});
const decision = (id, options = [option("A"), option("B")]) => ({ id, question: `What about ${id}?`, options });
const permission = { id: "perm", kind: "permission", tool: "Bash", detail: "touch x", always: null };

let browser;
before(async () => {
  browser = await chromium.launch({ executablePath: process.env.CHROME_BIN ?? "/usr/bin/chromium", args: ["--no-sandbox"] });
});
after(() => browser.close());

async function vega(t, more, { refuses = () => "", documents = {}, asks = [], mistake = false, opens = true, body = PAGE } = {}) {
  let state = { ...quiet, ...more };
  const acts = [];
  const streams = new Set();
  const held = [];
  const event = () => `data: ${JSON.stringify({ from: 0, ...state })}\n\n`;
  const show = (next) => {
    state = { ...state, ...next };
    const now = event();
    setTimeout(() => streams.forEach((stream) => stream.write(now)), EVENT_LAG);
  };
  const change = (key, how) => show({ plans: state.plans.map((one) => (one.key === key ? { ...one, ...how(one) } : one)) });
  const perform = (act) => {
    if (act.op === "pick") change(act.plan, (one) => ({ picks: { ...one.picks, [act.item]: act.key } }));
    if (act.op === "own") change(act.plan, (one) => ({ own: { ...one.own, [act.item]: act.text } }));
    if (act.op === "send") show({ plans: state.plans.filter((one) => one.key !== act.plan) });
  };
  const server = createServer(async (request, response) => {
    const asset = ASSETS[request.url];
    if (asset) return response.setHeader("Content-Type", asset[1]).end(await readFile(new URL(asset[0], root)));
    if (request.url === "/state") return response.end(JSON.stringify({ from: 0, ...state }));
    if (request.url === "/events") {
      response.writeHead(200, { "Content-Type": "text/event-stream" }).write(event());
      return streams.add(response);
    }
    if (!opens && request.url.startsWith("/page/")) return response.writeHead(404).end();
    if (/^\/page(-once|-for-task|-never)?\//.test(request.url)) {
      const may = /^\/page-(once|for-task)/.test(request.url);
      const opened = { url: `http://${request.headers.host}/worker${request.url}/`, reaches: may ? asks : [], asks: may ? [] : asks, mistake };
      held.push(request.url);
      response.on("close", () => held.splice(held.indexOf(request.url), 1));
      return response.writeHead(200, { "Content-Type": "text/event-stream" }).write(`data: ${JSON.stringify(opened)}\n\n`);
    }
    if (request.url.startsWith("/worker/")) return response.setHeader("Content-Type", "text/html").end(body);
    if (request.url === "/act") {
      const act = JSON.parse(Buffer.concat(await request.toArray()).toString());
      acts.push(act);
      const why = await refuses(act, acts, show);
      if (!why) perform(act);
      return response.writeHead(why ? 409 : 204).end(why);
    }
    const blocks = documents[request.url.slice(1)];
    return response.writeHead(blocks ? 200 : 404).end(JSON.stringify({ blocks }));
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  const page = await browser.newPage({ viewport: { width: 1180, height: 760 } });
  page.setDefaultTimeout(4000);
  t.after(async () => {
    await page.close();
    server.closeAllConnections();
    server.close();
  });
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.waitForFunction(() => document.body.dataset.mode);
  const until = async (what, seen) => {
    for (let tries = 0; tries < 60; tries += 1) {
      const found = await seen();
      if (found) return found;
      await page.waitForTimeout(50);
    }
    assert.fail(`${what}; VEGA was told ${JSON.stringify(acts)}`);
  };
  const told = (op, times = 1) => until(`${op} ×${times}`, () => acts.filter((act) => act.op === op)[times - 1]);
  return { page, acts, held, show, told, until, settled: () => page.waitForTimeout(EVENT_LAG * 3) };
}

const several = {
  id: "ask", kind: "question",
  asks: ["When?", "Where?"].map((question, at) => ({
    header: "", question, several: at === 0,
    options: [{ label: `x${at}`, name: `x${at}`, recommended: false, description: "" }],
  })),
};

test("own words beside a pick go out with it", async (t) => {
  const { page, told } = await vega(t, { requests: [several] });
  await page.getByRole("button", { name: "x0" }).click();
  await page.locator("input.own").first().fill("but never on Fridays");
  await page.keyboard.press("Enter");
  await page.getByRole("button", { name: "x1" }).click();
  await page.getByRole("button", { name: "Answer", exact: true }).click();
  assert.deepEqual((await told("answer")).answers, [
    { picked: ["x0"], typed: "but never on Fridays" },
    { picked: ["x1"], typed: "" },
  ]);
});

test("a request that arrives does not take the place of the card being answered", async (t) => {
  const { page, show, settled } = await vega(t, { plans: [plan("one", [decision("size")])] });
  await page.locator("input.own").fill("half a sen");
  show({ requests: [permission] });
  await settled();
  assert.equal(await page.locator("#dock .q").innerText(), "What about size?");
  assert.equal(await page.evaluate(() => document.activeElement.value), "half a sen");
  assert.match(await page.locator("#dock .row").innerText(), /asks for a permission/);
});

test("the card under the pointer stays, and gives way once the pointer has left", async (t) => {
  const { page, show, settled } = await vega(t, { plans: [plan("one", [decision("size")])] });
  const first = () => page.locator("#dock .q").innerText();
  await page.getByRole("button", { name: "label A" }).hover();
  const more = [plan("two", [decision("name")], { holds: 3 }), plan("one", [decision("size")])];
  show({ plans: more });
  await settled();
  assert.equal(await first(), "What about size?");
  await page.mouse.move(5, 5);
  show({ plans: more, workers: [{ name: "two", repository: "", state: "asks", merges: "" }] });
  await settled();
  assert.equal(await first(), "What about name?");
});

test("an answer names the version of the question that was shown", async (t) => {
  const { page, told } = await vega(t, { plans: [plan("one", [decision("size")], { version: "shown" })] });
  await page.getByRole("button", { name: "label A" }).click();
  assert.equal((await told("pick")).version, "shown");
  assert.equal((await told("send")).version, "shown");
});

test("words VEGA refused are still in the box, also when the card is drawn again", async (t) => {
  const { page, show, told, settled } = await vega(t, { plans: [plan("one", [decision("size")])] }, { refuses: () => "not now" });
  await page.locator("input.own").fill("a long answer");
  await page.keyboard.press("Enter");
  await told("own");
  await settled();
  assert.equal(await page.locator("input.own").inputValue(), "a long answer");
  show({ plans: [plan("one", [decision("size")], { holds: 3 })] });
  await settled();
  assert.equal(await page.locator("input.own").inputValue(), "a long answer");
});

test("a small question answered again after a failure is sent with the new answer", async (t) => {
  const refuses = (act, acts) => (act.op === "send" && acts.filter((one) => one.op === "send").length === 1 ? "Fleet is away" : "");
  const { page, told, settled } = await vega(t, { plans: [plan("one", [decision("size")])] }, { refuses });
  await page.getByRole("button", { name: "label A" }).click();
  await told("send");
  await settled();
  await page.getByRole("button", { name: "label B" }).click();
  assert.deepEqual((await told("send", 2)).answers, { size: "B" });
});

test("a small question that was not sent can be sent again", async (t) => {
  const answered = plan("one", [decision("size")], { picks: { size: "A" } });
  const { page, told } = await vega(t, { plans: [answered] });
  await page.getByRole("button", { name: "Send the answer" }).click();
  assert.deepEqual((await told("send")).answers, { size: "A" });
});

test("the second click of a double click answers nothing", async (t) => {
  const { page, acts, settled } = await vega(t, { plans: [plan("one", [decision("size")]), plan("two", [decision("name")])] });
  const { x, y } = await page.getByRole("button", { name: "label A" }).boundingBox();
  await page.mouse.click(x + 5, y + 5);
  await page.getByText("What about name?").waitFor();
  await settled();
  const next = await page.getByRole("button", { name: "label A" }).boundingBox();
  await page.mouse.move(next.x + 5, next.y + 5);
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.up({ clickCount: 2 });
  await settled();
  assert.deepEqual(acts.filter((act) => act.op === "pick").map((act) => act.plan), ["one"]);
});

test("what a question says around its decisions is on its card", async (t) => {
  const { page } = await vega(t, { plans: [plan("one", [decision("go-on")], { intro: "40 of 200 tables moved, then it failed." })] });
  assert.match(await page.locator("#dock").innerText(), /40 of 200 tables moved/);
});

test("a plan VEGA has no copy of says so and links its views", async (t) => {
  const artifact = {
    task: "one", id: "plan", title: "Export", path: "plan.md", revision: 2, summary: "", links: ["https://example.test/plan"],
    copies: [{ revision: 1, summary: "", url: "about:blank", markdown: false }], missing: "it is on another host",
  };
  const asked = plan("one", [decision("size")], { artifact: "plan", revision: 2 });
  const { page } = await vega(t, { plans: [asked], artifacts: [artifact] }, {
    documents: { "plan/one": [{ kind: "para", spans: [{ kind: "text", text: "Two things." }] }, { kind: "decision", id: "size" }] },
  });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.locator("[data-decision=size]").waitFor();
  assert.match(await page.locator("#document").innerText(), /it is on another host/);
  assert.equal(await page.locator("#document a").getAttribute("href"), "https://example.test/plan");
});

test("a review follows a question that changes while it is open", async (t) => {
  const text = (said) => ({ kind: "para", spans: [{ kind: "text", text: said }] });
  const slots = (ids) => ids.map((id) => ({ kind: "decision", id }));
  const ids = ["a1", "b1", "c1", "d1"];
  const documents = { "plan/one": [text("The old text"), ...slots(ids)] };
  const { page, show, settled } = await vega(t, { plans: [plan("one", ids.map((id) => decision(id)))] }, { documents });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.locator("[data-decision=d1]").waitFor();
  const more = [...ids, "e1"];
  documents["plan/one"] = [text("The new text"), ...slots(more)];
  show({ plans: [plan("one", more.map((id) => decision(id)), { version: "v2" })] });
  await page.locator("[data-decision=e1]").waitFor();
  await settled();
  const shown = await page.locator("#document").innerText();
  assert.match(shown, /The new text/);
  assert.match(shown, /Decision 1 of 5/i);
});

test("a question being changed takes no answer", async (t) => {
  const { page } = await vega(t, { plans: [plan("one", [decision("size")], { changing: true })] });
  assert.equal(await page.getByRole("button", { name: "label A" }).isDisabled(), true);
  assert.match(await page.locator("#dock").innerText(), /is changing this question/);
});

test("words that were taken leave the box in a review", async (t) => {
  const ids = ["a1", "b1", "c1", "d1"];
  const documents = { "plan/one": ids.map((id) => ({ kind: "decision", id })) };
  const { page, told, settled } = await vega(t, { plans: [plan("one", ids.map((id) => decision(id)))] }, { documents });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.locator("[data-decision=a1] input").fill("mine");
  await page.keyboard.press("Enter");
  await told("own");
  await settled();
  assert.equal(await page.locator("[data-decision=a1] input").inputValue(), "");
});

const four = ["a1", "b1", "c1", "d1"].map((id) => decision(id));
const slotsOfFour = { "plan/one": four.map(({ id }) => ({ kind: "decision", id })) };
const htmlPlan = {
  task: "one", id: "plan", title: "Export", path: "plan.html", revision: 1, summary: "", links: [],
  copies: [{ revision: 1, summary: "", url: "about:blank", markdown: false }],
};
const reviews = {
  "a Markdown plan": [{ plans: [plan("one", four)] }, "[data-decision=a1] input"],
  "an HTML plan": [{ plans: [plan("one", four, { artifact: "plan", revision: 1 })], artifacts: [htmlPlan] }, "#page input.own"],
};
for (const [kind, [state, box]] of Object.entries(reviews)) {
  test(`words refused after a redraw come back over ${kind}`, async (t) => {
    const refuses = async (act, _, show) => {
      show({ plans: [{ ...state.plans[0], version: "v2", items: four.map((one) => ({ ...one, question: `${one.question} Now?` })) }] });
      await new Promise((late) => setTimeout(late, EVENT_LAG * 3));
      return "changed";
    };
    const { page, told, settled } = await vega(t, state, { refuses, documents: slotsOfFour });
    await page.getByRole("button", { name: /Review the plan/ }).click();
    await page.locator(box).fill("a long answer");
    await page.keyboard.press("Enter");
    await told("own");
    await settled();
    await settled();
    assert.equal(await page.locator(box).inputValue(), "a long answer");
  });
}

test("the same words sent again leave the box", async (t) => {
  const { page, told, settled } = await vega(t, { plans: [plan("one", four, { own: { a1: "mine" } })] }, { documents: slotsOfFour });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.locator("[data-decision=a1] input").fill("mine");
  await page.keyboard.press("Enter");
  await told("own");
  await settled();
  assert.equal(await page.locator("[data-decision=a1] input").inputValue(), "");
});

test("answers to a plan being changed cannot be sent", async (t) => {
  const picks = Object.fromEntries(four.map(({ id }) => [id, "A"]));
  const { page } = await vega(t, { plans: [plan("one", four, { picks, changing: true })] }, { documents: slotsOfFour });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  assert.equal(await page.locator(".go-send").isDisabled(), true);
});

test("a sentence goes on after the question changed under it", async (t) => {
  const { page, show, settled } = await vega(t, { plans: [plan("one", [decision("size")])] });
  await page.locator("input.own").click();
  await page.keyboard.type("half a ");
  show({ plans: [plan("one", [decision("size")], { changing: true })] });
  await settled();
  await page.keyboard.type("long ");
  show({ plans: [plan("one", [decision("size")], { version: "v2" })] });
  await settled();
  await page.keyboard.type("sentence");
  assert.equal(await page.locator("input.own").inputValue(), "half a long sentence");
});

test("a decision named like a part of the language is open until it is answered", async (t) => {
  const { page } = await vega(t, { plans: [plan("one", [decision("constructor")])] });
  assert.equal(await page.locator("#dock .state").count(), 0);
});

test("a reason after /raw goes with it", async (t) => {
  const { page, told, acts } = await vega(t, {});
  await page.locator("#box").fill("/raw to paste a picture");
  await page.keyboard.press("Enter");
  assert.equal((await told("raw")).why, "to paste a picture");
  assert.equal(acts.some((act) => act.op === "say"), false);
});

test("Escape in a review closes the review and leaves VEGA at work", async (t) => {
  const asked = plan("one", ["a1", "b1", "c1", "d1"].map((id) => decision(id)));
  const { page, acts, settled } = await vega(t, { busy: true, plans: [asked] }, { documents: { "plan/one": [] } });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.keyboard.press("Escape");
  await settled();
  assert.equal(await page.evaluate(() => document.body.dataset.mode), "quiet");
  assert.deepEqual(acts, []);
});

test("a page of a worker is open while it is read, and scrolls to its decision in place", async (t) => {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const { page, held, until } = await vega(t, { plans: [asked], artifacts: [htmlPlan] });
  assert.deepEqual(held, []);
  await page.getByRole("button", { name: /Review the plan/ }).click();
  const inner = page.frameLocator("#page iframe");
  await inner.locator("#b1").waitFor();
  assert.deepEqual(held, ["/page/one/plan/1"]);
  await inner.locator("body").evaluate((body) => { body.dataset.kept = "yes"; });
  await page.getByRole("button", { name: /Decision 2/ }).click();
  await until("the page to scroll", () => inner.locator("body").evaluate(() => scrollY > 1000));
  assert.equal(await inner.locator("body").getAttribute("data-kept"), "yes");
  await page.getByRole("button", { name: "Close" }).click();
  await until("the page to close", () => held.length === 0);
  assert.equal(await page.locator("#page iframe").count(), 0);
});

test("a page that asks for the network waits for a word, and what it got can be taken back", async (t) => {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const { page, held, until } = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { asks: ["api.example.com"] });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  const line = page.getByText("This page asks to reach api.example.com");
  await line.waitFor();
  await page.getByRole("button", { name: "Once" }).click();
  await until("the page to be opened again", () => held.join() === "/page-once/one/plan/1");
  await page.getByText("It may reach api.example.com.").waitFor();
  assert.equal(await line.count(), 0);
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await until("the permission to end", () => held.join() === "/page-never/one/plan/1");
  await line.waitFor();
  await page.getByRole("button", { name: "For this Task" }).click();
  await until("the permission to be kept", () => held.join() === "/page-for-task/one/plan/1");
  await page.getByRole("button", { name: "Stop", exact: true }).click();
  await line.waitFor();
  await page.getByRole("button", { name: "No", exact: true }).click();
  assert.equal(await line.count(), 0);
  assert.deepEqual(held, ["/page-never/one/plan/1"]);
});

test("a page opens in the browser at the address it has, and keeps it while the browser starts", async (t) => {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const { page, held, settled } = await vega(t, { plans: [asked], artifacts: [htmlPlan] });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  const link = page.getByRole("link", { name: "Open in your browser" });
  await link.waitFor();
  assert.equal(await link.getAttribute("href"), await page.locator("#page iframe").getAttribute("src"));
  const opened = page.context().waitForEvent("page");
  await link.click();
  await (await opened).locator("#b1").waitFor();
  await page.getByRole("button", { name: "Close" }).click();
  await settled();
  assert.deepEqual(held, ["/page/one/plan/1"]);
});

test("a page that cannot be opened says so", async (t) => {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const { page } = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { opens: false });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.getByText("VEGA cannot open this page.").waitFor();
});

async function leftFullScreen(t, prepare = () => {}) {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const opened = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { body: TRICK });
  const { page, until } = opened;
  await page.evaluate(prepare);
  await page.evaluate(() => document.addEventListener("fullscreenchange", () => (document.body.dataset.wasFull = "yes"), { once: true }));
  await page.getByRole("button", { name: /Review the plan/ }).click();
  const { x, y, width, height } = await page.locator("#page .over button").first().boundingBox();
  const target = [x + width / 2, y + height / 2];
  const full = () => page.evaluate(() => !!document.fullscreenElement);
  const isShownFull = () => page.evaluate(() => !!document.fullscreenElement && document.body.dataset.wasFull === "yes");
  await page.frameLocator("#page iframe").locator("p").click({ position: { x: 20, y: 20 } });
  await until("the page to fill the screen", isShownFull);
  await page.waitForTimeout(1200);
  await page.mouse.click(...target);
  await until("the page to leave full screen", async () => !(await full()));
  return { ...opened, target };
}

test("a page that leaves full screen under a double-click does not get the second click answered", async (t) => {
  const { page, acts, settled, until, target } = await leftFullScreen(t);
  await page.mouse.click(...target);
  await page.keyboard.press("Enter");
  await settled();
  assert.deepEqual(acts, []);
  await page.waitForTimeout(1500);
  await page.mouse.click(...target);
  await until("the answer", () => acts.length === 1);
});

test("a press that begins just after full screen answers nothing, however long it is held", async (t) => {
  const { page, acts, settled, until, target } = await leftFullScreen(t);
  await page.waitForTimeout(300);
  await page.mouse.move(...target);
  await page.mouse.down();
  await page.waitForTimeout(1800);
  await page.mouse.up();
  await settled();
  assert.deepEqual(acts, []);
  await page.locator("#page .over button").first().focus();
  await page.keyboard.press("Enter");
  await until("the answer of the keyboard", () => acts.length === 1);
});

test("a click that waits while the window hangs counts from when it was made", async (t) => {
  const { page, acts, settled, target } = await leftFullScreen(t);
  const hang = page.evaluate(() => {
    const end = performance.now() + 2500;
    while (performance.now() < end);
  });
  await new Promise((done) => setTimeout(done, 500));
  await Promise.all([page.mouse.click(...target), hang]);
  await settled();
  assert.deepEqual(acts, []);
});

test("a click between the end of full screen and the news of it answers nothing", async (t) => {
  const { page, acts, settled, until, target } = await leftFullScreen(t, () => {
    const keepBack = (event) => document.fullscreenElement || event.stopImmediatePropagation();
    window.addEventListener("fullscreenchange", keepBack, true);
  });
  await page.mouse.click(...target);
  await settled();
  assert.deepEqual(acts, []);
  await page.waitForTimeout(1500);
  await page.mouse.click(...target);
  await until("the answer", () => acts.length === 1);
});

test("a vega.json that VEGA cannot read is said above the page, without its words", async (t) => {
  const asked = plan("one", four, { artifact: "plan", revision: 1 });
  const { page } = await vega(t, { plans: [asked], artifacts: [htmlPlan] }, { mistake: "Checked by VEGA. ".repeat(500) });
  await page.getByRole("button", { name: /Review the plan/ }).click();
  await page.getByText("VEGA cannot read its vega.json").waitFor();
  assert.equal(await page.getByText("Checked by VEGA").count(), 0);
});
