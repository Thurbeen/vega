import { setTimeout as pause } from "node:timers/promises";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import os from "node:os";
import path from "node:path";
import { Screen } from "./screen.mjs";
import { Store, until } from "./store.mjs";

const [root, shots] = process.argv.slice(2);
const story = JSON.parse(readFileSync(new URL("story.json", import.meta.url), "utf8"));
const CARD = new URL("pages/card.html", import.meta.url).href;
const PRIVATE = [os.hostname(), os.userInfo().username, os.homedir(), process.env.VEGA_FILM_OWNER, root].filter((word) => word?.length > 2);
const PLACES = /\/(?:home|Users|tmp|root)\/|\b\d{1,3}(?:\.\d{1,3}){3}\b|[\w.]+@[\w-]+\.\w+/;

const LOOKS_EVERY = 200;

const store = new Store(root, { isPaced: !!shots });
const screen = new Screen(shots);
const allShots = story.scenes.flatMap((scene) => scene.shots);
const shotOf = (name) => allShots.find((shot) => shot.name === name);
const requestOf = (name) => story.workers.find((worker) => worker.name === name).request;
const decisions = (list) => `\n\n\`\`\`decisions\n${JSON.stringify(list)}\n\`\`\``;

async function wordsOnScreen() {
  const read = () => [document.body.innerText, ...[...document.querySelectorAll("[title], [aria-label]")].flatMap((one) => [one.title, one.getAttribute("aria-label")])].join("\n");
  const all = await Promise.all(screen.page.frames().map((frame) => frame.evaluate(read).catch(() => "")));
  return all.join("\n");
}

function assertPublic(name, words) {
  for (const word of PRIVATE) assert.ok(!words.toLowerCase().includes(word.toLowerCase()), `the shot ${name} shows a private word`);
  assert.doesNotMatch(words, PLACES, `the shot ${name} shows a place of this computer`);
}

async function watchedWhile(act) {
  let isOver = false;
  const seen = [];
  const watching = (async () => {
    while (!isOver) {
      seen.push(await wordsOnScreen());
      await pause(LOOKS_EVERY);
    }
  })();
  try {
    await act();
  } finally {
    isOver = true;
    await watching;
  }
  return [...seen, await wordsOnScreen()].join("\n");
}

async function shoot(name, act) {
  assertPublic(name, await watchedWhile(() => screen.shoot(shotOf(name), act)));
  if (!screen.isRecording) await screen.page.screenshot({ path: path.join(root, `${name}.png`) });
  console.log(`ok  ${name}`);
}

async function tidied(place) {
  if (screen.isRecording) await place.waitFor({ state: "hidden" });
}

function asksForDecisions() {
  const { worker, title, file, question } = story.plan;
  store.hands(worker, file);
  store.declare(worker, { kind: "Artifact", id: "plan", type: "plan", title, revision: 1, source: { path: file, media: "text/markdown" }, questions: ["gate-plan-g1"] });
  store.declare(worker, { kind: "Question", id: "gate-plan-g1", text: question });
}

function asksToMerge() {
  const { worker, text, decision } = story.go;
  store.declare(worker, { kind: "Question", id: "gate-merge-g1", text: text + decisions([decision]) });
}

function handsOverThePage() {
  const { worker, title, file } = story.page;
  store.hands(worker, file);
  store.declare(worker, { kind: "Artifact", id: "page", type: "report", title, revision: 1, source: { path: file, media: "text/html" } });
}

async function film() {
  const address = await store.open();
  await screen.open();
  const { page } = screen;
  await screen.show(address);

  await shoot("sign", async () => {
    await page.locator(".sign, #heavens").first().waitFor();
  });

  await shoot("order", async () => {
    await screen.rest(0.4);
    await screen.press(page.locator("#box"));
    await screen.type(story.order);
    await screen.rest(0.5);
    await page.keyboard.press("Enter");
    await page.locator("#strip:not([hidden])").waitFor();
  });

  await shoot("sky", async () => {
    writeFileSync(store.cue, "");
    await until("four sessions in the sky", async () => (await page.locator("#heavens .star").count()) === story.workers.length);
    await page.locator("#answer").getByText(story.answer).waitFor();
    assert.equal(await page.locator("#heavens .disc line:not(.leash)").count(), story.workers.filter(({ lead }) => lead).length);
  });
  for (const { name, said, doing } of story.workers) {
    await store.startsWork(name);
    if (said) store.declare(name, { kind: "Comment", id: "found", text: said });
    store.doing(name, doing);
  }
  await page.locator("#answer").getByText("Dismiss").click();
  await page.locator("#answer").waitFor({ state: "hidden" });

  const watched = story.workers.find((worker) => worker.name === story.go.worker);
  const star = page.locator(`#heavens .star[data-name^="${watched.request}"]`);
  await shoot("worker", async () => {
    await screen.rest(0.4);
    await screen.glide(star);
    await screen.rest(0.8);
    await screen.press(star);
    await page.locator("#crew").getByText(watched.doing).waitFor();
    await page.locator("#crew").getByText(watched.said).waitFor();
  });
  await page.keyboard.press("Escape");
  await page.locator("#crew").waitFor({ state: "hidden" });

  const card = (words) => page.locator("#calls .call", { hasText: words });
  await shoot("card", async () => {
    asksForDecisions();
    await card(story.plan.title).waitFor();
    await screen.rest(1.6);
    await screen.glide(card(story.plan.title).locator(".go"));
  });
  await screen.press(card(story.plan.title).locator(".go"));
  const decision = (id) => page.locator(`#document [data-decision="${id}"]`);
  await decision("large-exports").waitFor();

  await shoot("plan", async () => {
    await screen.rest(1.6);
    await screen.press(decision("large-exports").locator(".opt").nth(1));
    await screen.rest(0.6);
    await screen.press(decision("large-exports").locator(".next-open"));
    await screen.rest(0.8);
    await screen.press(decision("old-export").locator(".opt").first());
    await page.locator(".go-send:enabled").waitFor();
  });
  await shoot("send", async () => {
    await screen.press(page.locator(".go-send:enabled"));
    await page.locator("#document").waitFor({ state: "hidden" });
  });
  await tidied(page.locator("#sent").getByText("Undo"));

  await shoot("go", async () => {
    asksToMerge();
    await card(story.go.decision.question).waitFor();
    await screen.rest(1.8);
    await screen.press(card(story.go.decision.question).locator(".choice").first());
    await page.locator("#sent").getByText("Undo").waitFor();
  });
  await store.answered(story.go.worker);
  store.ends(story.go.worker, story.results[story.go.worker]);
  await page.locator(".trifle").waitFor();
  await tidied(page.locator(".trifle"));

  const tile = page.locator("#shelf .tile");
  handsOverThePage();
  await shoot("shelf", async () => {
    for (const { name, request } of story.workers) if (request === requestOf(story.page.worker)) store.ends(name, story.results[name]);
    await tile.waitFor();
    await screen.glide(tile);
  });
  await screen.press(tile);
  const open = page.locator("#thing .main");
  await open.waitFor();

  await shoot("page", async () => {
    await screen.rest(0.8);
    await screen.press(open);
    const made = page.frameLocator("#page iframe").frameLocator("iframe");
    await made.locator("#export").waitFor();
    await screen.rest(0.8);
    await screen.press(made.locator("#export"));
    await made.getByText("orders.csv").waitFor();
  });
  await page.locator("#review").getByText("Close", { exact: true }).click();
  await page.locator("#review").waitFor({ state: "hidden" });
  if (await page.locator("#thing").isVisible()) await page.keyboard.press("Escape");
  await page.locator("#thing").waitFor({ state: "hidden" });

  await shoot("quiet", async () => {
    await page.getByText("Nothing needs you.").waitFor();
  });
}

const FRAMES_A_SECOND = 30;

function stamp(seconds) {
  return new Date(seconds * 1000).toISOString().slice(11, 23);
}

function captions() {
  let at = 0;
  const cues = allShots.map(({ seconds, caption }) => `${stamp(at)} --> ${stamp((at += seconds / story.speed))}\n${caption}\n`);
  return `WEBVTT\n\n${cues.join("\n")}`;
}

async function drawings() {
  writeFileSync(path.join(shots, "captions.vtt"), captions());
  writeFileSync(path.join(shots, "shots"), allShots.map(({ name, seconds }) => `${name} ${Math.round((seconds * FRAMES_A_SECOND) / story.speed)} ${story.speed}\n`).join(""));
  for (const { name, caption } of allShots) {
    const { page, picture } = await screen.draw("caption", caption, CARD);
    await picture(`${name}.caption.png`);
    await page.close();
  }
  const { page, picture } = await screen.draw("end", store.version(), CARD);
  await page.locator("#end img").evaluate((mark) => mark.decode());
  await picture("end.png");
}

try {
  await film();
  assert.deepEqual(screen.tooLong, []);
  if (screen.isRecording) await drawings();
} catch (why) {
  await screen.page?.screenshot({ path: path.join(root, "failed.png") }).catch(() => {});
  throw why;
} finally {
  await screen.close();
  store.close();
}
