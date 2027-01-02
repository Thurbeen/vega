import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { after, before } from "node:test";
import { chromium } from "playwright-core";

export const root = new URL("..", import.meta.url);
export const ASSETS = {
  "/": ["index.html", "text/html"],
  "/style.css": ["style.css", "text/css"],
  "/app.js": ["built/app.js", "text/javascript"],
};

export const EVENT_LAG = 80;
export const PAGE = '<p style="height:3000px">page</p><p id="b1">the second</p>';
export const today = () => new Date().toLocaleDateString("sv");
export const quiet = {
  log: [], agent: "ready", name: "Claude", task: "vega", version: "0.68.0", busy: false, stopping: false, asking: "", answers: [], finished: [], news: false, fleetError: "", away: "",
  workers: [], ended: [], held: null, unsent: [], commands: [], requests: [], queued: [], plans: [], artifacts: [], opens: ["picture", "pdf", "text"], reads: true, asked: [], repositories: {}, threads: [], paneWidth: null,
  settings: null, look: { calm: false, theme: "system" }, cleaning: { pace: "on", read: true, endsSessions: true, removesOutput: true, done: [] },
};

export const option = (key, label = `label ${key}`) => ({ key, label });
export const plan = (key, items, more = {}) => ({
  key, version: "v1", task: key, request: `Request ${key}`, change: "", question: "gate", repository: "", holds: 1, title: `Question from ${key}`, intro: "", artifact: "", revision: 0,
  items, picks: {}, own: {}, asked: [], sending: false, changing: false, approves: false, ...more,
});

export const decision = (id, options = [option("A"), option("B")]) => ({ id, question: `What about ${id}?`, options });
export const permission = { id: "perm", kind: "permission", tool: "Bash", detail: "touch x", always: null };
export const TIME_TO_SEE = 450;
export const OPEN = /Open the (plan|decisions)/;
export const stuck = (task, more = {}) => ({
  key: `${task}.1`, task, request: `Request ${task}`, change: "", repository: "", outcome: "stuck", summary: `${task} needs a token.`, holds: 1, ...more,
});

export const member = (name, mark, more = {}) => ({
  name, mark, request: `Request ${name}`, title: `Request ${name}`, lead: "", leader: "", repository: "", merges: "", waits: mark === "waits" ? "checks" : "", line: `${name} says so`,
  order: `Do ${name}.`, additions: 0, last: "", next: "", change: "", broken: false, handed: false, paused: mark === "asleep", hasSession: !["done", "stuck"].includes(mark), aside: false, ...more,
});

export let browser;
before(async () => {
  browser = await chromium.launch({ executablePath: process.env.CHROME_BIN ?? "/usr/bin/chromium", args: ["--no-sandbox"] });
});
after(() => browser.close());

const PICTURE = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGNgYPj/HwADAgH/p+EPmQAAAABJRU5ErkJggg==", "base64");
const KINDS = { png: "picture", pdf: "pdf", txt: "text", svg: "text" };
export const aFile = (name, size = 2000) => ({ name, mimeType: "", buffer: name.endsWith(".png") ? PICTURE : Buffer.alloc(size, "a") });
export const attached = (name, id = name) => ({ id, name, size: 2000, kind: KINDS[name.split(".").pop()] ?? "other" });

export async function vega(t, more, { takes = () => 200, refuses = () => "", documents = {}, asks = [], mistake = false, opens = true, body = PAGE, how = {}, on = browser, live = null, policy = "", before = () => {}, host = "127.0.0.1", from = root, hash = "" } = {}) {
  let state = { ...quiet, opened: today(), ...more };
  const acts = [];
  const uses = [];
  const uploads = [];
  const streams = new Set();
  const held = [];
  const openPages = new Set();
  let pagesLeft = opens === true ? Infinity : Number(opens);
  const looked = [];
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
    if (act.op === "query") change(act.plan, (one) => ({ asked: [...one.asked, { by: "you", text: act.text }] }));
    if (act.op === "send") show({ plans: state.plans.filter((one) => one.key !== act.plan) });
    if (act.op === "hold") {
      state.held?.actions.forEach(perform);
      show({ held: { card: act.card, said: act.said, actions: act.actions }, unsent: [] });
    }
    if (act.op === "undo") show({ held: null, unsent: [] });
    if (act.op === "decide" || act.op === "answer") show({ requests: state.requests.filter((one) => one.id !== act.id) });
    if (act.op === "aside") show({ ended: state.ended.filter((one) => one.key !== act.ended) });
    if (act.op === "pane") show({ paneWidth: act.width });
    if (act.op === "clean") show({ cleaning: { ...state.cleaning, pace: act.pace } });
    if (act.op === "look") show({ look: { calm: act.calm ?? state.look.calm, theme: act.theme ?? state.look.theme } });
    if (act.op === "workers") show({ settings: { ...state.settings, agent: act.agent } });
    if (act.op === "plans") show({ settings: { ...state.settings, plans: act.with } });
  };
  const server = createServer(async (request, response) => {
    const asset = ASSETS[request.url];
    if (asset && policy) response.setHeader("Content-Security-Policy", policy);
    if (asset) return response.setHeader("Content-Type", asset[1]).end(await readFile(new URL(asset[0], from)));
    if (request.url === "/state") return response.end(JSON.stringify({ from: 0, ...state }));
    if (request.url === "/events") {
      response.writeHead(200, { "Content-Type": "text/event-stream" }).write(event());
      return streams.add(response);
    }
    if (request.url.startsWith("/live/") && live) {
      looked.push(request.url);
      const said = live();
      return typeof said === "string" ? response.writeHead(403).end(said) : response.end(JSON.stringify(said));
    }
    if (/^\/live-/.test(request.url)) {
      held.push(request.url);
      response.on("close", () => held.splice(held.indexOf(request.url), 1));
      const url = /^\/live-(once|for-task)/.test(request.url) ? `http://${request.headers.host}/worker${request.url}/` : "";
      return response.writeHead(200, { "Content-Type": "text/event-stream" }).write(`data: ${JSON.stringify({ url })}\n\n`);
    }
    if (request.url.startsWith("/page/") && (pagesLeft -= 1) < 0) return response.writeHead(404).end();
    if (/^\/page(-once|-for-task|-never|-small)?\//.test(request.url)) {
      const may = /^\/page-(once|for-task)/.test(request.url);
      const opened = { url: `http://${request.headers.host}/worker${request.url}/`, reaches: may ? asks : [], asks: may ? [] : asks, mistake };
      held.push(request.url);
      openPages.add(response);
      response.on("close", () => openPages.delete(response));
      response.on("close", () => held.splice(held.indexOf(request.url), 1));
      return response.writeHead(200, { "Content-Type": "text/event-stream" }).write(`retry: 50\ndata: ${JSON.stringify(opened)}\n\n`);
    }
    if (request.url.startsWith("/worker/")) return response.setHeader("Content-Type", "text/html").end(body);
    if (request.url === "/file") {
      const bytes = Buffer.concat(await request.toArray());
      const name = decodeURIComponent(request.headers["x-file-name"]);
      const status = await takes(name);
      uploads.push({ name, size: bytes.length, status });
      return response.writeHead(status).end(JSON.stringify({ ...attached(name), size: bytes.length }));
    }
    if (request.url.startsWith("/file/")) return request.url.endsWith(".png") ? response.setHeader("Content-Type", "image/png").end(PICTURE) : response.writeHead(404).end();
    if (request.url === "/act" && request.method !== "POST") return response.writeHead(404).end();
    if (request.url === "/act") {
      const act = JSON.parse(Buffer.concat(await request.toArray()).toString());
      if (act.op === "used") {
        uses.push(act);
        return response.writeHead(204).end();
      }
      acts.push(act);
      const why = await refuses(act, acts, show);
      if (!why) perform(act);
      return response.writeHead(why ? 409 : 204).end(why);
    }
    const blocks = documents[request.url.slice(1)];
    return response.writeHead(blocks ? 200 : 404).end(JSON.stringify({ blocks }));
  });
  await new Promise((ready) => server.listen(0, "127.0.0.1", ready));
  const page = await on.newPage({ viewport: { width: 1180, height: 760 }, reducedMotion: "reduce", ...how });
  page.setDefaultTimeout(4000);
  await before(page);
  t.after(async () => {
    await page.close();
    server.closeAllConnections();
    server.close();
  });
  await page.goto(`http://${host}:${server.address().port}/${hash}`);
  await page.waitForFunction(() => document.body.dataset.mode);
  if (await page.locator("#calls .call").count()) await page.waitForTimeout(TIME_TO_SEE);
  const until = async (what, seen, within = 3000) => {
    for (let tries = 0; tries < within / 50; tries += 1) {
      const found = await seen();
      if (found) return found;
      await page.waitForTimeout(50);
    }
    assert.fail(`${what}; VEGA was told ${JSON.stringify(acts)}`);
  };
  const told = (op, times = 1) => until(`${op} ×${times}`, () => acts.filter((act) => act.op === op)[times - 1]);
  const stop = () => {
    server.closeAllConnections();
    server.close();
  };
  const dropPages = () => openPages.forEach((response) => response.end());
  return { page, uploads, acts, uses, held, dropPages, looked, show, change, told, until, stop, settled: () => page.waitForTimeout(EVENT_LAG * 3) };
}

export const several = {
  id: "ask", kind: "question",
  asks: ["When?", "Where?"].map((question, at) => ({
    header: "", question, several: at === 0,
    options: [{ label: `x${at}`, name: `x${at}`, recommended: false, description: "" }],
  })),
};

export const three = [plan("one", [decision("size")]), plan("two", [decision("name")]), plan("three", [decision("link")])];
export const word = (text, who = "vega") => ({ who, text, blocks: [said(text)] });
export const ended = (request, more = {}) => ({ request, ended: "done", at: 0, tasks: [], opened: true, marked: !!more.limits?.length && !more.opened, results: [`${request} printed hello, exit code 0.`], limits: [], evidence: [], unchecked: [], changes: [], made: { tasks: [], results: [], changes: [] }, ...more });
export const fullShelf = [1, 2, 3, 4, 5].map((at) => ended(`Request ${at}`, { opened: false, changes: [`https://example.test/pull/${at}`] }));
export const htmlPlan = {
  task: "one", id: "plan", title: "Export", path: "plan.html", revision: 1, summary: "", links: [],
  copies: [{ revision: 1, summary: "", url: "about:blank", markdown: false }],
};

export const atWork = (name) => member(name, "work");
export const four = ["a1", "b1", "c1", "d1"].map((id) => decision(id));
export const said = (text) => ({ kind: "para", spans: [{ kind: "text", text }] });
export const written = {
  task: "one", id: "plan", title: "Export", path: "plan.md", revision: 2, summary: "", links: [],
  copies: [{ revision: 2, summary: "", url: "about:blank", markdown: true }],
};

export const plannedBlocks = [said("Large exports take nine minutes."), said("Jobs wait in a table."), { kind: "decision", id: "size" }];
export const planned = {
  plans: [plan("one", [decision("size")], { artifact: "plan", revision: 2 })], artifacts: [written],
};

export const usage = { read: 13870, cached: 0, written: 605, microDollars: 2377 };
export const exchange = (more = {}) => ({
  task: "one", artifact: "plan", revision: 2, id: "x1", quote: "wait in a table", question: "For how long?",
  stage: "said", answer: "At most an hour.", source: { part: "artifact", quote: "for at most an hour" }, usage, firstWordMs: 1300, sent: false, asked: 1_000_000, thread: "", ...more,
});

export const you = (text) => ({ by: "you", text });
export const worker = (text) => ({ by: "worker", text });
export const thread = (more = {}) => ({
  task: "one", artifact: "plan", id: "t-1", revision: 2, quote: "wait in a table", state: "open", settledIn: null, opened: 2_000,
  said: [you("Since when?")], ...more,
});

export async function reviewing(t, more = {}, how = {}) {
  const documents = new Proxy({}, { get: () => plannedBlocks });
  const opened = await vega(t, { ...planned, ...more }, { documents, ...how });
  await opened.page.getByRole("button", { name: OPEN }).click();
  await opened.page.getByText("Jobs wait in a table.").waitFor();
  return opened;
}

export const ASK = /^Ask\s*\?$/;
export const long = { documents: new Proxy({}, { get: () => [...Array.from({ length: 40 }, (_, n) => said(`Paragraph ${n} of the plan.`)), {
  kind: "para", spans: [{ kind: "text", text: "It stays " }, { kind: "strong", spans: [{ kind: "text", text: "for at most" }] }, { kind: "text", text: " an hour." }],
}, said("Jobs wait in a table."), { kind: "decision", id: "size" }] }) };

export const part = (name, title, state, by, more = {}) => ({ part: name, title, state, by, detail: `${title} detail`, command: `${title} command`, run: "", needed: true, ...more });
export const setup = (step, more = {}) => ({
  setup: {
    step, doing: null, part: null, why: "", next: null, plans: "",
    parts: [part("system", "System packages", "ok", "you"), part("agent", "An agent", "missing", "vega"), part("fleet", "Fleet", "missing", "vega", { command: "one script" }), part("tools", "tools", "missing", "vega", { command: "one script" }), part("sign-in", "Its sign-in", "missing", "you"), part("forge", "Forge access", "missing", "you", { needed: false })],
    ...more,
  },
});

export const login = part("sign-in", "Its sign-in", "missing", "you", { run: "claude auth login" });
export const rows = (page) => page.locator("#crew .worker:visible");
export const sessions = (page) => page.locator("#heavens .star");
export const running = [member("csv", "work", { request: "one", title: "Export" }), member("login", "stuck", { request: "two", title: "Login" }), member("docs", "waits", { request: "one", title: "Export" }), member("shop", "you", { request: "three", title: "Shop" })];
export const crowd = (...figures) => figures.flatMap((size, at) => Array.from({ length: size }, (_, k) => member(`s${at}-${k}`, "work", { request: `r${at}`, title: `Request ${at}` })));

export async function openCard(page) {
  const fold = page.locator("#page > .over > .fold");
  await fold.waitFor({ state: "attached" });
  if (await fold.isVisible() && (await fold.getAttribute("aria-expanded")) === "false") await fold.click();
  await page.locator("#page > .over .opt").first().waitFor();
}
