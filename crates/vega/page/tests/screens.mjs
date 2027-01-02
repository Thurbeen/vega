import { ASK, OPEN, aFile, atWork, crowd, decision, ended, exchange, four, fullShelf, htmlPlan, login, long, member, option, permission, plan, reviewing, rows, running, said, sessions, setup, several, stuck, thread, three, vega, word } from "./support.mjs";

const LONG_WORDS = "Make the export of the yearly report faster, and tell me first what you would change before you change it. ";
const longAnswer = {
  busy: true, asking: "make the exports faster and tell me which of the three services is the slowest one today",
  answers: [{ id: 1, who: "vega", text: "x", blocks: Array.from({ length: 6 }, (_, n) => said(`Paragraph ${n}: two workers started on the export, one on the table and one on the queue, and both report here.`)) }],
};
const manyWorkers = [...running, ...Array.from({ length: 8 }, (_, n) => member(`w${n}`, "work", { request: `r${n % 3}`, title: `A rather long request title number ${n % 3} that wraps` }))];
const bigCard = plan("one", [{
  ...decision("size", [{ ...option("A", "Keep the old table for a month and copy the rows at night"), then: "it follows that the nightly job grows" }, option("B", "Drop it now"), option("C", "Ask the team first")]),
  question: "The export of large files takes nine minutes because jobs wait in one table. Which way should the worker take to make it faster without losing a row?", recommend: "A",
}], { intro: "About the export" });
const commands = ["plan", "raw", "clear", "compact", "model", "status", "review", "help"].map((name) => ({ name, about: `What ${name} does in a sentence that is not short` }));
const unsent = [{ card: "gone", said: "“A” · Request one", actions: [], why: "Fleet is away." }];
const told = [word("Hello"), word("make it faster", "you"), word("Done, two changes.")];
const made = [ended("Hello world"), ended("Export faster", { limits: ["Not tested on Windows."], changes: ["https://example.test/pull/4"] }), ...fullShelf];
const asked = { asked: [exchange()], threads: [thread()] };

const hasTouch = (page) => page.evaluate(() => navigator.maxTouchPoints > 0);
const press = async (page, target) => ((await hasTouch(page)) ? target.tap() : target.click());

const then = async (opening, ...steps) => {
  const opened = await opening;
  for (const step of steps) await step(opened.page);
  await opened.settled();
  return opened;
};
export class NoWay extends Error {}
const pressOn = (what, where) => (page) => press(page, where(page)).catch((cause) => Promise.reject(new NoWay(`no way to press ${what}`, { cause })));
const withTheCard = (isOpen) => async (page) => {
  const fold = page.locator("#page .over .fold");
  if (await fold.isVisible() && (await fold.getAttribute("aria-expanded")) !== String(isOpen)) await pressOn("the fold of the decision", () => fold)(page);
};
const type = (text) => (page) => page.keyboard.insertText(text);
const key = (name) => (page) => page.keyboard.press(name);
const box = (page) => page.locator("#box");
const workers = (page) => page.locator("#workers");
const askButton = (page) => page.getByRole("button", { name: ASK });

export const ON_A_PHONE_ONLY = new Set(["plan-page-folded"]);

export const SCREENS = {
  quiet: (t, on) => then(vega(t, { log: [word("Hello")], finished: [ended("Hello world")] }, on)),
  sky: (t, on) => then(vega(t, { workers: crowd(3, 2, 4, 1) }, on)),
  session: (t, on) => then(vega(t, { workers: crowd(3, 2, 4, 1) }, on), pressOn("a session", (page) => sessions(page).first())),
  card: (t, on) => then(vega(t, { plans: [bigCard, three[1], three[2]] }, on)),
  "card-full": (t, on) => then(vega(t, { ...longAnswer, plans: [bigCard, three[1]], workers: [atWork("a")], news: true, finished: fullShelf, unsent }, on)),
  "own-words": (t, on) => then(vega(t, { plans: [bigCard, three[1]] }, on), pressOn("In your own words", (page) => page.getByRole("button", { name: "In your own words" }))),
  aside: (t, on) => then(vega(t, { plans: [bigCard] }, on), pressOn("Not now", (page) => page.getByRole("button", { name: "Not now" }))),
  permission: (t, on) => then(vega(t, { requests: [permission, several] }, on)),
  stuck: (t, on) => then(vega(t, { ended: [stuck("csv")], plans: [three[0]] }, on)),
  typing: (t, on) => then(vega(t, { ...longAnswer, plans: [bigCard] }, on), pressOn("the message box", box), type(LONG_WORDS.repeat(3))),
  files: (t, on) => then(vega(t, {}, { ...on, takes: (name) => (name.includes("late") ? 500 : 200) }), (page) => page.locator("#chooser").setInputFiles(["login.png", "the report of the year.pdf", "clip.mp4", "late.txt"].map((name) => aFile(name))), (page) => page.locator(".file.failed").waitFor(), pressOn("the message box", box), type("Look at these")),
  slash: (t, on) => then(vega(t, { commands }, on), pressOn("the message box", box), type("/")),
  workers: (t, on) => then(vega(t, { workers: manyWorkers, plans: [three[0]] }, on), pressOn("the workers", workers)),
  "workers-filtered": (t, on) => then(vega(t, { workers: manyWorkers, plans: [three[0]] }, on), pressOn("the workers", workers), pressOn("the field of the workers", (page) => page.getByPlaceholder("Find a Task")), type("w1")),
  worker: (t, on) => then(vega(t, { workers: manyWorkers, plans: [three[0]] }, on), pressOn("the workers", workers), pressOn("a worker", (page) => rows(page).first())),
  settings: (t, on) => then(vega(t, { settings: { agent: "claude", agents: ["claude", "codex"], plans: "thurstack", address: "https://vega.example.net:8445" } }, on), pressOn("the settings", (page) => page.locator("#to-settings"))),
  earlier: (t, on) => then(vega(t, { log: told, finished: made }, on), pressOn("Earlier", (page) => page.locator("#to-earlier"))),
  result: (t, on) => then(vega(t, { news: true, finished: fullShelf }, on), pressOn("a result", (page) => page.locator("#shelf .tile").first())),
  plan: (t, on) => then(reviewing(t, {}, { ...long, ...on })),
  pane: (t, on) => then(reviewing(t, asked, { ...long, ...on }), pressOn("Ask", askButton)),
  "pane-typing": (t, on) => then(reviewing(t, asked, { ...long, ...on }), pressOn("Ask", askButton), pressOn("the question box", (page) => page.locator("#question")), type("And how long does the table keep the rows?")),
  "plan-page": (t, on) => then(vega(t, { plans: [plan("one", four, { artifact: "plan", revision: 1 })], artifacts: [htmlPlan] }, on), pressOn("Open the plan", (page) => page.getByRole("button", { name: OPEN })), (page) => page.locator("#page iframe").waitFor({ state: "attached" }), withTheCard(true)),
  "plan-page-folded": (t, on) => then(vega(t, { plans: [plan("one", four, { artifact: "plan", revision: 1 })], artifacts: [htmlPlan] }, on), pressOn("Open the plan", (page) => page.getByRole("button", { name: OPEN })), (page) => page.locator("#page iframe").waitFor({ state: "attached" }), withTheCard(false)),
  setup: (t, on) => then(vega(t, setup("person", { part: login }), on)),
  "setup-list": (t, on) => then(vega(t, setup("ask"), on)),
  keys: (t, on) => then(vega(t, { plans: three }, on), key("?")),
  palette: (t, on) => then(vega(t, { plans: three, workers: [atWork("a")] }, on), key("Control+k")),
};
