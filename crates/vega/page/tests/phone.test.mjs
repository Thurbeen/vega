import assert from "node:assert/strict";
import { readFile, writeFile } from "node:fs/promises";
import { describe, test } from "node:test";
import { NoWay, ON_A_PHONE_ONLY, SCREENS } from "./screens.mjs";
import { ASK, said, vega, word } from "./support.mjs";

const LIST = new URL("phone-faults.json", import.meta.url);
const SIZES = ["360x640", "390x844", "844x390", "820x1180", "1180x820", "390x508", "844x190"];
const SIZES_OF_TARGETS = ["390x844", "1180x820"];
const SIZES_OF_A_PHONE = ["360x640", "390x844", "844x390", "390x508", "844x190"];
const PHONE = "390x844";
const WALKS = SIZES.flatMap((size) => Object.entries(SCREENS).filter(([screen]) => SIZES_OF_A_PHONE.includes(size) || !ON_A_PHONE_ONLY.has(screen)).map(([screen, open]) => [size, screen, open]));
const SHEETS = { session: "#crew", workers: "#crew", "workers-filtered": "#crew", worker: "#crew", earlier: "#earlier", result: "#thing" };
const found = new Set();
let walked = 0;

const touch = (size) => {
  const [width, height] = size.split("x").map(Number);
  return { how: { viewport: { width, height }, hasTouch: true, isMobile: true, reducedMotion: "reduce", colorScheme: "dark", locale: "en-US", timezoneId: "UTC" } };
};

const measure = (page, sheet) => page.evaluate((sheet) => {
  const PRESSABLE = "button, a[href], input, textarea, select, summary, [role=button], [tabindex='0']";
  const isShown = (el) => {
    const { width, height } = el.getBoundingClientRect();
    return width >= 1 && height >= 1 && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
  };
  const steady = (text) => text.trim().replace(/\s+/g, " ").replace(/\d+/g, "0");
  const nameOf = (el, withWords = true) => {
    if (el.id) return steady(`#${el.id}`);
    const near = el.parentElement?.closest("[id]");
    const role = el.getAttribute("role");
    const words = withWords ? steady(el.getAttribute("aria-label") || el.innerText || el.getAttribute("placeholder") || "").slice(0, 24) : "";
    const kind = [el.tagName.toLowerCase(), ...el.classList].join(".") + (role ? `[role=${role}]` : "");
    return steady([near ? `#${near.id}` : "", kind, words ? `"${words}"` : ""].filter(Boolean).join(" "));
  };
  const isWhole = (el) => {
    const box = el.getBoundingClientRect();
    const isInside = (frame) => box.left >= frame.left - 1 && box.top >= frame.top - 1 && box.right <= frame.right + 1 && box.bottom <= frame.bottom + 1;
    if (!isInside({ left: 0, top: 0, right: innerWidth, bottom: innerHeight })) return false;
    for (let above = el.parentElement; above; above = above.parentElement) {
      const { overflowX, overflowY } = getComputedStyle(above);
      if (`${overflowX} ${overflowY}` !== "visible visible" && !isInside(above.getBoundingClientRect())) return false;
    }
    return true;
  };
  const pressable = [...document.querySelectorAll(PRESSABLE)].filter((el) => isShown(el) && !el.disabled && !el.closest("[inert]"));
  const texts = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) if (node.textContent.trim()) texts.push(node.parentElement);
  const choices = [...document.querySelectorAll("#calls .call .choice")].filter(isShown).slice(0, 2);
  const field = document.activeElement?.matches("input, textarea") && isShown(document.activeElement) ? [document.activeElement] : [];
  const cover = sheet && document.querySelector(sheet);
  const isCovering = cover && isShown(cover) && cover.getBoundingClientRect().width >= innerWidth - 1 && cover.getBoundingClientRect().height >= innerHeight - 1;
  return {
    small: pressable.filter((el) => el.getBoundingClientRect().width < 44 || el.getBoundingClientRect().height < 44).map((el) => nameOf(el)),
    "input-zoom": pressable.filter((el) => el.matches("input, textarea") && parseFloat(getComputedStyle(el).fontSize) < 16).map((el) => nameOf(el)),
    "tiny-text": texts.filter((el) => isShown(el) && !el.closest("[inert]") && parseFloat(getComputedStyle(el).fontSize) < 12).map((el) => nameOf(el, false)),
    cut: [...choices, ...field, ...document.querySelectorAll("#page iframe")].filter((el) => !isShown(el) || !isWhole(el)).map((el) => nameOf(el)),
    "behind-sheet": isCovering ? pressable.filter((el) => !cover.contains(el)).map((el) => nameOf(el)) : [],
    isCovering: !!isCovering,
  };
}, sheet);

const kindsAt = (size) => [
  ...(SIZES_OF_TARGETS.includes(size) ? ["small", "input-zoom", "tiny-text"] : []),
  ...(SIZES_OF_A_PHONE.includes(size) ? ["cut"] : []),
  ...(size === PHONE ? ["behind-sheet"] : []),
];

describe("the screens of the window on a phone and a tablet", { concurrency: 4 }, () => {
  for (const [size, screen, open] of WALKS) {
    test(`${screen} at ${size}`, async (t) => {
      const { page, noWay } = await open(t, touch(size)).catch((why) => (why instanceof NoWay ? { noWay: why.message } : Promise.reject(why)));
      const seen = noWay ? null : await measure(page, SHEETS[screen]);
      if (seen && size === PHONE && SHEETS[screen]) assert.ok(seen.isCovering, `${SHEETS[screen]} covers the screen`);
      if (noWay) found.add(["no-way", screen, noWay, size].join("\t"));
      for (const kind of seen ? kindsAt(size) : []) for (const what of seen[kind]) found.add([kind, screen, what, size].join("\t"));
      walked += 1;
    });
  }
});

const pressedOn = (where) => async (page) => {
  const target = where(page).first();
  if (!(await target.isVisible())) return false;
  await target.tap();
  return true;
};
const withShortcut = (keys) => pressedOn((page) => page.locator(`[aria-keyshortcuts~="${keys}"]`));
const keys = (...names) => async (page) => {
  for (const name of names) await page.keyboard.press(name);
};
const sheetNamed = (name) => ({ page }) => page.locator(`dialog[open][aria-label="${name}"]`).isVisible();
const isThere = (where) => ({ page }) => page.locator(where).first().isVisible();
const isGone = (where) => async (opened) => !(await isThere(where)(opened));
const asksFor = (question) => async ({ page }) => (await page.locator("#calls h2").innerText()) === question;
const wasTold = (op) => async ({ acts }) => acts.some((act) => act.op === op);
const typedIn = (what) => async ({ page }) => what.test(await page.locator("#box").inputValue());
const inBox = (...then) => async (page) => {
  await page.locator("#box").tap();
  for (const step of then) await step(page);
  return true;
};
const answered = { answers: [{ id: 1, who: "vega", text: "Done.", blocks: [said("Done.")] }] };

const BY_KEY = {
  "the palette": { from: SCREENS.card, key: keys("Control+k"), tap: withShortcut("Control+K"), done: sheetNamed("Everything else") },
  "the keys": { from: SCREENS.card, key: keys("?"), tap: withShortcut("?"), done: sheetNamed("Keys") },
  "the workers": { from: SCREENS.card, key: keys("w"), tap: pressedOn((page) => page.locator("#workers")), done: isThere("#crew") },
  "Earlier": { from: SCREENS.quiet, key: keys("n"), tap: pressedOn((page) => page.locator("#to-earlier")), done: isThere("#earlier") },
  "the next card": { from: SCREENS.card, key: keys("ArrowRight"), tap: pressedOn((page) => page.locator("#place button").last()), done: asksFor("What about name?") },
  "the card before": { from: SCREENS.card, key: keys("ArrowLeft"), tap: pressedOn((page) => page.locator("#place button")), done: asksFor("What about link?") },
  "a card put aside": { from: SCREENS.card, key: keys("s"), tap: pressedOn((page) => page.getByRole("button", { name: "Not now" })), done: asksFor("What about name?") },
  "the cards brought back": { from: SCREENS.aside, key: keys("s"), tap: pressedOn((page) => page.getByRole("button", { name: "Waiting for you" })), done: isThere("#calls .call") },
  "an answer by its letter": { from: SCREENS.card, key: keys("b"), tap: pressedOn((page) => page.locator("#calls .choice").nth(1)), done: wasTold("hold") },
  "own words on a card": { from: SCREENS.card, key: keys("o"), tap: pressedOn((page) => page.getByRole("button", { name: "In your own words" })), done: isThere("#calls input.own") },
  "VEGA stopped": { from: SCREENS["card-full"], key: keys("Escape"), tap: pressedOn((page) => page.getByRole("button", { name: "Stop" })), done: wasTold("stop") },
  "an answer dismissed": { from: (t, on) => vega(t, answered, on), key: keys("Escape"), tap: pressedOn((page) => page.locator("#answer button")), done: wasTold("dismiss") },
  "the plan closed": { from: SCREENS.plan, key: keys("Escape"), tap: pressedOn((page) => page.locator("#steps .close")), done: isGone("#review") },
  "the pane opened": { from: SCREENS.plan, key: keys("?"), tap: pressedOn((page) => page.getByRole("button", { name: ASK })), done: isThere("#pane") },
  "the pane closed": { from: SCREENS.pane, key: keys("Escape"), tap: pressedOn((page) => page.getByRole("button", { name: "Close the pane" })), done: isGone("#pane") },
  "the workers closed": { from: SCREENS.workers, key: keys("Escape"), tap: pressedOn((page) => page.locator("#crew .head button")), done: isGone("#crew") },
  "Earlier closed": { from: SCREENS.earlier, key: keys("Escape"), tap: pressedOn((page) => page.locator("#earlier-close")), done: isGone("#earlier") },
  "a result closed": { from: SCREENS.result, key: keys("Escape"), tap: pressedOn((page) => page.locator("#thing .head button")), done: isGone("#thing") },
  "the keys closed": { from: SCREENS.keys, key: keys("Escape"), tap: (page) => page.touchscreen.tap(4, 4).then(() => true), done: isGone("dialog[open]") },
  "a command of the slash list": { from: SCREENS.slash, key: keys("ArrowDown", "Enter"), tap: pressedOn((page) => page.locator("#slash button").nth(1)), done: wasTold("say") },
  "the last message again": { from: (t, on) => vega(t, { log: [word("make it faster", "you")] }, on), key: inBox(keys("ArrowUp")), tap: withShortcut("ArrowUp"), done: typedIn(/faster/) },
  "a new line in a message": { from: SCREENS.quiet, key: inBox(keys("a", "Shift+Enter")), tap: inBox(keys("a", "Enter")), done: typedIn(/\n/) },
};

describe("what a key does, a finger does too", { concurrency: 4 }, () => {
  for (const [does, { from, key, tap, done }] of Object.entries(BY_KEY)) {
    test(does, async (t) => {
      const byKey = await from(t, touch(PHONE));
      await key(byKey.page);
      await byKey.until(`${does}, by key`, () => done(byKey));
      const byTap = await from(t, touch(PHONE));
      const isPressed = await tap(byTap.page);
      await byTap.settled();
      await byTap.settled();
      if (!isPressed || !(await done(byTap))) found.add(["key-only", "the window", does, PHONE].join("\t"));
      walked += 1;
    });
  }
});

const UNSURE = "?";
const listed = async () => {
  const list = JSON.parse(await readFile(LIST, "utf8"));
  return Object.entries(list).flatMap(([kind, screens]) =>
    Object.entries(screens).flatMap(([screen, faults]) => Object.entries(faults).flatMap(([what, sizes]) => sizes.split(" ").map((size) => [kind, screen, what, size].join("\t")))),
  );
};
const isUnsure = (fault) => fault.endsWith(UNSURE);
const sure = (fault) => (isUnsure(fault) ? fault.slice(0, -UNSURE.length) : fault);

const asList = (faults) => {
  const list = {};
  for (const [kind, screen, what, size] of [...faults].sort().map((fault) => fault.split("\t"))) {
    const sizes = ((list[kind] ??= {})[screen] ??= {})[what];
    list[kind][screen][what] = sizes ? `${sizes} ${size}` : size;
  }
  return `${JSON.stringify(list, null, 1)}\n`;
};

test("the faults on a phone are the listed ones: none is new, and none is listed that is gone", async (t) => {
  const all = WALKS.length + Object.keys(BY_KEY).length;
  if (walked !== all) return t.skip(`${walked} of ${all} walks were made`);
  const unsure = (await listed()).filter(isUnsure);
  const either = new Set(unsure.map(sure));
  if (process.env.VEGA_PHONE_FAULTS === "write") await writeFile(LIST, asList([...[...found].filter((fault) => !either.has(fault)), ...unsure]));
  const known = new Set((await listed()).map(sure));
  const readable = (faults) => faults.map((fault) => fault.split("\t").filter(Boolean).join(" · ")).join("\n");
  const isNew = [...found].filter((fault) => !known.has(fault)).sort();
  const isGone = [...known].filter((fault) => !found.has(fault) && !either.has(fault)).sort();
  assert.deepEqual({ new: readable(isNew), gone: readable(isGone) }, { new: "", gone: "" }, "tests/phone-faults.json lacks a fault that is new, or lists one that is gone");
});
