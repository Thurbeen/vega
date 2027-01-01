import assert from "node:assert/strict";
import { test } from "node:test";
import { TIME_TO_SEE, three, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const TWO = {
  version: "v1",
  workers: ["docs", "site"],
  lines: ["site · cache is ignored by git", "docs · draft.md is not committed", "site · film.mp4 is ignored by git", "site · 2 commits are on no remote", "docs · notes.txt is not committed"],
};
const ONE = { version: "v2", workers: ["docs"], lines: ["docs · notes.txt is not committed"] };
const card = (page) => page.locator("#calls .call");
const isRead = (page) => page.waitForTimeout(TIME_TO_SEE + 50);

test("one card asks about all finished workers with unsaved work, and Keep is recommended", async (t) => {
  const { page, show, settled } = await vega(t, { removals: TWO });
  const text = await card(page).innerText();
  assert.match(text, /VEGA asks\s+Remove docs and site\? They have work that is saved nowhere else\./);
  assert.match(text, /site · cache is ignored by git\s+docs · draft\.md is not committed\s+site · film\.mp4 is ignored by git/);
  assert.match(text, /Keep them\s*RECOMMENDED\s+VEGA asks again only when something changes\./i);
  assert.match(text, /Remove them\s+Files that git ignores are gone for good\. Fleet keeps the other files for a while, and the branch stays\./);
  assert.equal(await card(page).locator(".choice").count(), 2);
  assert.doesNotMatch(text, /own words/);
  show({ removals: ONE });
  await settled();
  assert.match(await card(page).innerText(), /Remove docs\? It has work that is saved nowhere else\.\s+docs · notes\.txt is not committed/);
  show({ removals: null });
  await settled();
  assert.equal(await card(page).count(), 0);
});

test("two or three workers are named in the question, more or longer ones are counted", async (t) => {
  const { page, show, settled } = await vega(t, { removals: TWO }, { how: PHONE });
  const long = ["the-export-of-all-invoices", "the-import-of-old-customers"];
  const asked = [
    [["docs", "site", "shop"], "Remove docs, site and shop?"],
    [long, `Remove ${long.join(" and ")}?`],
    [[...long, "the-search-of-the-web-shop"], "Remove 3 finished workers?"],
    [["a", "b", "c", "d"], "Remove 4 finished workers?"],
  ];
  for (const [workers, question] of asked) {
    show({ removals: { ...TWO, version: question, workers } });
    await settled();
    assert.ok((await card(page).innerText()).includes(question), question);
    const fits = await card(page).evaluate((one) => one.scrollWidth <= one.clientWidth && one.getBoundingClientRect().right <= innerWidth);
    assert.ok(fits, `${question} stays inside the card`);
    const last = await card(page).locator(".choice").last().boundingBox();
    assert.ok(last.y + last.height <= PHONE.viewport.height, `${question} leaves the answers on the screen`);
  }
});

test("the rest of a long list opens by touch, and the next list is short again", async (t) => {
  const { page, show, settled } = await vega(t, { removals: TWO }, { how: PHONE });
  assert.doesNotMatch(await card(page).innerText(), /notes\.txt/);
  await isRead(page);
  await card(page).getByRole("button", { name: "and 2 more lines" }).tap();
  await settled();
  assert.match(await card(page).innerText(), /site · 2 commits are on no remote\s+docs · notes\.txt is not committed/);
  assert.equal(await card(page).getByRole("button", { name: /more line/ }).count(), 0);
  show({ removals: { ...TWO, version: "v3" } });
  await settled();
  assert.equal(await card(page).getByRole("button", { name: "and 2 more lines" }).count(), 1);
});

test("Keep and Remove are held answers about exactly what was shown", async (t) => {
  for (const [key, remove, said] of [["a", false, "“Keep it” · VEGA"], ["b", true, "“Remove it” · VEGA"]]) {
    const { page, told } = await vega(t, { removals: ONE });
    await isRead(page);
    await page.keyboard.press(key);
    const held = await told("hold");
    assert.deepEqual([held.card, held.said, held.actions], ["removal", said, [{ op: "removal", version: "v2", remove }]]);
  }
});

test("what workers ask comes before what can be removed", async (t) => {
  const { page, settled } = await vega(t, { removals: ONE, plans: three });
  assert.doesNotMatch(await card(page).innerText(), /Remove docs/);
  await isRead(page);
  await page.keyboard.press("ArrowLeft");
  await settled();
  assert.match(await card(page).innerText(), /Remove docs/);
});
