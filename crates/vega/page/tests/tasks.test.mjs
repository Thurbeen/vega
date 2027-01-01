import assert from "node:assert/strict";
import { test } from "node:test";
import { member, reviewing, rows, three, vega } from "./support.mjs";

export const LONG_NAME = "cartographer-of-the-outer-orchard-".repeat(4).slice(0, 120);
const REQUESTS = [
  ["Chart the harbour", ["harbour", "work"], ["moorings", "waits"], ["tide-tables", "done", "Printed the almanac"]],
  ["Light the lanterns", ["lanterns", "you"], ["wicks", "work"], ["oil", "asleep"]],
  ["Balance the ledgers", ["ledgers", "stuck"], ["receipts", "work"], ["abacus", "done"]],
  ["Mend the nets", ["nets", "work"], ["floats", "work"], ["knots", "work"]],
  ["Bake the bread", ["ovens", "done"], ["flour", "done"], ["crusts", "asleep"]],
  ["Tune the bells", ["bells", "done"], ["ropes", "done"], ["clappers", "done"]],
  ["Map the orchard", ["orchard", "work"], ["ladders", "waits"], [LONG_NAME, "work", "Draws the far rows"]],
  ["Sweep the chimneys", ["chimneys", "asleep"], ["brushes", "done"], ["soot", "done"]],
];
export const TASKS = REQUESTS.flatMap(([title, ...some]) => some.map(([name, mark, line = `Works on ${name.slice(0, 12)}`]) => member(name, mark, { request: title, title, line })));
const NAMES = TASKS.map(({ name }) => name);
const IN_FRONT = ["lanterns", "ledgers", "harbour", "wicks", "receipts", "nets", "floats", "knots", "orchard", LONG_NAME, "moorings", "ladders"];

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const crew = (page) => page.locator("#crew");
const finder = (page) => crew(page).getByRole("textbox", { name: "Find a Task", exact: true });
const named = (page) => rows(page).locator("b").allInnerTexts();
const titles = (page) => page.locator("#crew h3:visible").allInnerTexts();
const folds = (page) => page.locator("#crew details").evaluateAll((all) => all.map((one) => `${one.querySelector("summary").innerText}: ${one.open}`));
const isFocused = (where) => where.evaluate((one) => one === document.activeElement);
const options = (page) => page.locator("dialog[open] [role=option]").allInnerTexts();
const open = async (t, how, more = {}) => {
  const opened = await vega(t, { workers: TASKS, ...more }, { how });
  await opened.page.keyboard.press("w");
  await crew(opened.page).waitFor();
  return opened;
};

for (const [size, how] of Object.entries({ "390x844": PHONE, "1440x900": DESKTOP })) {
  test(`every row of the workers says the name of its Task, and a long one is cut in one line, at ${size}`, async (t) => {
    const { page } = await open(t, how);
    assert.deepEqual((await named(page)).sort(), [...IN_FRONT].sort());
    for (const fold of await page.locator("#crew summary").all()) await fold.click();
    assert.deepEqual((await named(page)).sort(), [...NAMES].sort());
    const texts = await rows(page).allInnerTexts();
    for (const [at, { name, mark }] of TASKS.entries()) {
      const row = texts.find((text) => text.startsWith(`${name}\n`));
      assert.ok(row, `${name} leads a row`);
      assert.ok(row.indexOf(name) < row.indexOf(mark === "work" ? "at work" : mark === "you" ? "waits for you" : mark), `row ${at} names the Task before its state: ${row}`);
    }
    assert.deepEqual(await rows(page).evaluateAll((all) => all.filter((row) => row.title).length), 0, "the name is said once");
    const long = crew(page).getByRole("button", { name: LONG_NAME });
    assert.equal(await long.count(), 1, "the whole name is the accessible one");
    const cut = await long.locator("b").evaluate((name) => ({ wide: name.scrollWidth, shown: name.clientWidth, tall: name.getBoundingClientRect().height, line: parseFloat(getComputedStyle(name).lineHeight), ends: getComputedStyle(name).textOverflow }));
    assert.ok(cut.wide > cut.shown && cut.ends === "ellipsis", `the long name is cut: ${JSON.stringify(cut)}`);
    assert.ok(cut.tall < cut.line * 1.5, `in one line: ${JSON.stringify(cut)}`);
    const sideways = await page.evaluate(() => [document.querySelector("#crew"), document.documentElement].map((one) => one.scrollWidth - one.clientWidth));
    assert.deepEqual(sideways, [0, 0], "nothing scrolls sideways");
  });
}

test("typing in the field leaves the Tasks that match, opens their fold and hides the other requests", async (t) => {
  const { page } = await open(t, DESKTOP);
  await page.getByText("1 finished or asleep").nth(1).click();
  const before = { rows: await rows(page).allInnerTexts(), titles: await titles(page), folds: await folds(page) };
  assert.equal(await finder(page).getAttribute("placeholder"), "Find a Task");
  const status = await page.locator("#crew [role=status]").elementHandle();
  await finder(page).fill("   ");
  assert.deepEqual({ rows: await rows(page).allInnerTexts(), titles: await titles(page), folds: await folds(page) }, before, "spaces are no search");
  await finder(page).fill("tide");
  assert.deepEqual(await named(page), ["tide-tables"], "a Task in a fold, by its name");
  assert.deepEqual(await titles(page), ["Chart the harbour"]);
  await finder(page).fill("ALMANAC");
  assert.deepEqual(await named(page), ["tide-tables"], "by its line, whatever the case");
  await finder(page).fill("the bells");
  assert.deepEqual(await named(page), ["bells", "ropes", "clappers"], "by the title of its request, in the fold of the finished requests");
  assert.deepEqual(await titles(page), ["Tune the bells"]);
  assert.equal(await crew(page).getByText("Nothing runs.").count(), 0);
  await finder(page).fill("zzz");
  assert.deepEqual([await named(page), await titles(page)], [[], []]);
  assert.equal(await crew(page).getByRole("status").innerText(), "No Task is named so.");
  assert.equal(await status.evaluate((one) => one.isConnected && one.innerText), "No Task is named so.", "one element says it, and its text changes");
  await finder(page).fill("");
  assert.deepEqual({ rows: await rows(page).allInnerTexts(), titles: await titles(page), folds: await folds(page) }, before, "the list is as it was");
  assert.equal(await crew(page).getByText("No Task is named so.").count(), 0);
});

test("the field is there for more than eight workers only", async (t) => {
  const { page, show, until } = await open(t, DESKTOP, { workers: TASKS.slice(0, 8) });
  assert.equal(await rows(page).first().isVisible(), true);
  assert.equal(await finder(page).count(), 0);
  show({ workers: TASKS.slice(0, 9) });
  await until("the field", () => finder(page).isVisible());
});

test("on a phone the field is large enough for a finger, and opening the workers does not bring the keyboard", async (t) => {
  const { page } = await vega(t, { workers: TASKS, plans: [three[0]] }, { how: PHONE });
  await page.locator("#workers").tap();
  await finder(page).waitFor();
  assert.equal(await isFocused(finder(page)), false);
  assert.equal(await isFocused(crew(page)), true);
  const { height, text } = await finder(page).evaluate((field) => ({ height: field.getBoundingClientRect().height, text: getComputedStyle(field).fontSize }));
  assert.ok(height >= 44, `${height} px high`);
  assert.equal(text, "16px");
});

test("Escape empties the field first, and closes the workers from an empty field", async (t) => {
  const { page } = await open(t, PHONE);
  await finder(page).tap();
  await page.keyboard.type("nets");
  assert.deepEqual(await named(page), ["nets", "floats", "knots"]);
  assert.equal(await isFocused(finder(page)), true, "typing goes on in the field");
  await page.keyboard.press("Escape");
  assert.equal(await finder(page).inputValue(), "");
  assert.equal(await isFocused(finder(page)), true);
  assert.equal((await named(page)).length, IN_FRONT.length);
  await page.keyboard.press("Escape");
  assert.equal(await crew(page).isVisible(), false);
  await page.keyboard.press("w");
  assert.equal(await finder(page).inputValue(), "");
});

test("Ctrl K finds a Task by its name, after what the window can do, and opens its worker", async (t) => {
  const { page, acts } = await vega(t, { workers: TASKS }, { how: DESKTOP });
  const isTask = (option) => option.includes(" · ");
  await page.keyboard.press("Control+k");
  assert.deepEqual((await options(page)).filter(isTask), [], "no Task before a word is typed");
  const field = page.locator("dialog[open] input");
  await field.fill("k");
  const found = await options(page);
  const firstTask = found.findIndex(isTask);
  assert.ok(firstTask > 0 && found.slice(firstTask).every(isTask), `what the window can do comes first: ${found}`);
  assert.ok(found.includes("wicks · at work") && found.some((one) => one.startsWith("Workers")), `${found}`);
  assert.equal(await page.getByRole("combobox", { name: /Tasks/ }).count(), 1, "the field says that it finds Tasks");
  assert.equal(await page.getByRole("listbox", { name: /Tasks/ }).count(), 1);
  await field.fill("the LANT");
  assert.deepEqual(await options(page), [], "a Task is listed for its name alone, which the entry shows");
  await field.fill("Wick");
  assert.deepEqual(await options(page), ["wicks · at work"]);
  await page.keyboard.press("Enter");
  assert.equal(await page.locator("dialog[open]").count(), 0);
  assert.match(await crew(page).locator(".about").innerText(), /^wicks · at work · Light the lanterns/);
  assert.equal(await isFocused(crew(page)), true, "the keyboard is in the worker");
  await crew(page).getByText("‹ Workers").click();
  assert.equal((await named(page)).length, IN_FRONT.length, "the list behind it is whole");
  assert.deepEqual(acts, []);
});

test("the list narrows while an Android keyboard or an IME still composes the word", async (t) => {
  const { page } = await open(t, PHONE);
  await finder(page).tap();
  const keyboard = await page.context().newCDPSession(page);
  await keyboard.send("Input.imeSetComposition", { text: "net", selectionStart: 3, selectionEnd: 3 });
  assert.equal(await finder(page).inputValue(), "net");
  assert.deepEqual(await named(page), ["nets", "floats", "knots"]);
});

test("news of the workers leaves the field as it is: the same element, its words and the keyboard in it", async (t) => {
  const { page, show, until } = await open(t, DESKTOP);
  const field = await finder(page).elementHandle();
  await field.focus();
  await page.keyboard.type("net");
  show({ workers: TASKS.map((one) => (one.name === "knots" ? { ...one, line: "Ties the last one" } : one)) });
  await until("the news", () => crew(page).getByText("Ties the last one").isVisible());
  assert.deepEqual(await field.evaluate((one) => [one.isConnected, one.value, one === document.activeElement]), [true, "net", true]);
  await page.keyboard.type("s");
  assert.deepEqual(await named(page), ["nets", "floats", "knots"]);
});

test("a search is still there after a look at one of the workers it found", async (t) => {
  const { page } = await open(t, DESKTOP);
  await finder(page).fill("nets");
  await rows(page).nth(1).click();
  assert.match(await crew(page).locator(".about").innerText(), /^floats · at work/);
  await crew(page).getByText("‹ Workers").click();
  assert.equal(await finder(page).inputValue(), "nets");
  assert.deepEqual(await named(page), ["nets", "floats", "knots"]);
});

test("Ctrl K lists no Task while a plan is open", async (t) => {
  const { page } = await reviewing(t, { workers: TASKS });
  await page.keyboard.press("Control+k");
  await page.locator("dialog[open] input").fill("wicks");
  assert.deepEqual(await options(page), []);
  await page.locator("dialog[open]").getByText("Nothing by that name.").waitFor();
});
