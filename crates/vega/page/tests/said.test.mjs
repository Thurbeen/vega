import assert from "node:assert/strict";
import { test } from "node:test";
import { ended, member, said, three, vega, word } from "./support.mjs";

const text = (words) => ({ kind: "text", text: words });
const row = (...cells) => cells.map((cell) => [text(cell)]);
const LANES = ["Pippin", "Russet", "Bramley", "Quince", "Medlar", "Damson", "Greengage", "Mirabelle"];
const baskets = { kind: "table", rows: [row("Orchard row", "Baskets"), ...LANES.map((name, at) => row(`${name} lane`, String(12 + at * 3)))] };
const towers = {
  kind: "table",
  rows: [
    row("Bell tower", "Who rings it", "When it is rung", "What the ringers say"),
    ...["North gate", "Old mill", "Harbour"].map((name) => row(`${name} tower`, "The ropes crew of the upper valley rings it every day.", "At dawn, and again when the last boat is in.", "The clapper is worn and should be turned before the winter fair begins.")),
  ],
};
const PARAGRAPHS = Array.from({ length: 7 }, (_, n) => `Paragraph ${n + 1}: the lantern keepers walked the harbour wall at dusk and counted every lamp twice, once going out and once coming back, and wrote the count in the almanac.`);
const steps = { kind: "list", items: ["Trim the wicks before the tide turns.", "Fill the oil from the blue cask.", "Ring the bell twice when the last lamp is lit."].map((line) => [said(line)]) };
const answer = (words, blocks) => ({ who: "vega", text: words, blocks });
const LAST = "Nothing needs you. The nets are mended and the almanac is printed.";
const CONVERSATION = [
  word("How many lamps are on the harbour wall?", "you"),
  word("Forty-two, counted twice."),
  word("Show me the baskets per orchard row.", "you"),
  answer("Here are the baskets of this week.", [said("Here are the baskets of this week."), baskets]),
  word("Tell me how the lantern keepers work, in full.", "you"),
  answer(PARAGRAPHS.join("\n\n"), [said(PARAGRAPHS[0]), steps, ...PARAGRAPHS.slice(1).map(said)]),
  word("Now count the bells of every tower in the valley.", "you"),
  word("Stopped.", "note"),
  word("Who rings the bells?", "you"),
  answer("One line per tower.", [said("One line per tower."), towers]),
  word("Thanks. Anything left for me?", "you"),
  word(LAST),
];

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const NARROW = { viewport: { width: 360, height: 740 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const sheet = (page) => page.locator("#earlier");
const lines = (page) => page.locator("#earlier-words > li");
const line = (page, words) => lines(page).filter({ hasText: words });
const box = async (where) => where.evaluate((one) => (({ left, right, top, bottom, width, height }) => ({ left, right, top, bottom, width, height }))(one.getBoundingClientRect()));
const look = (where) => where.evaluate((one) => (({ color, fontSize }) => ({ color, size: parseFloat(fontSize) }))(getComputedStyle(one)));
const tone = (page, name) => page.evaluate((name) => {
  const probe = document.body.appendChild(document.createElement("i"));
  probe.style.color = `var(${name})`;
  const { color } = getComputedStyle(probe);
  probe.remove();
  return color;
}, name);
const open = async (t, how = PHONE, more = {}) => {
  const opened = await vega(t, { log: CONVERSATION, ...more }, { how });
  if (how.hasTouch) await opened.page.locator("#to-earlier").tap();
  else await opened.page.keyboard.press("n");
  await sheet(opened.page).waitFor();
  return opened;
};

test("what was said reads as a chat: the oldest first, each message above its answer, with no click", async (t) => {
  const { page } = await open(t);
  assert.equal(await page.locator("#earlier-said").count(), 0);
  const spoken = (await lines(page).allInnerTexts()).map((words) => words.split("\n")[0]);
  assert.deepEqual(spoken.slice(0, 3), ["How many lamps are on the harbour wall?", "Forty-two, counted twice.", "Show me the baskets per orchard row."]);
  assert.deepEqual(spoken.slice(-2), ["Thanks. Anything left for me?", LAST]);
  assert.equal(await sheet(page).locator("#earlier-words details").count(), 0);
});

for (const [size, how] of Object.entries({ "390x844": PHONE, "1440x900": DESKTOP })) {
  test(`Earlier opens at the newest words, and stays there with the keyboard in it, at ${size}`, async (t) => {
    const { page, show, settled } = await open(t, how);
    assert.equal(await line(page, LAST).isVisible(), true);
    const [last, place] = [await box(line(page, LAST)), await box(sheet(page))];
    assert.ok(last.top >= place.top && last.bottom <= place.bottom, `the last answer is at ${last.top}–${last.bottom} in ${place.top}–${place.bottom}`);
    if (!how.hasTouch) assert.equal(await sheet(page).evaluate((one) => one.contains(document.activeElement)), true);
    show({ log: [...CONVERSATION, word("And tomorrow?", "you"), word("Tomorrow the bread is baked at five.")] });
    await settled();
    const next = await box(line(page, "Tomorrow the bread is baked at five."));
    assert.ok(next.bottom <= place.bottom, `the answer that came is at ${next.bottom} of ${place.bottom}`);
  });
}

test("an answer stands whole and once, in the tone and the size of what one reads", async (t) => {
  const { page } = await open(t);
  const words = await sheet(page).innerText();
  assert.equal(words.split("Paragraph 1: the lantern keepers").length - 1, 1);
  assert.equal(await sheet(page).getByText("Paragraph 7:").isVisible(), true);
  const written = await look(line(page, "Paragraph 7:").locator("p").last());
  assert.equal(written.color, await tone(page, "--text"));
  assert.ok(written.size >= 14.5, `an answer is ${written.size} px`);
  const inList = await look(line(page, "Paragraph 7:").locator("li p").first());
  assert.deepEqual(inList, written);
});

for (const [size, how] of Object.entries({ "390x844": PHONE, "1440x900": DESKTOP })) {
  test(`the person's message is told from an answer by its place and its shape, at ${size}`, async (t) => {
    const { page } = await open(t, how);
    const [mine, its, all] = [await box(line(page, "Thanks. Anything left for me?")), await box(line(page, LAST)), await box(page.locator("#earlier-words"))];
    assert.ok(mine.left > its.left + 20, `the message starts at ${mine.left}, the answer at ${its.left}`);
    assert.ok(Math.abs(mine.right - all.right) < 1, `the message ends at ${mine.right} of ${all.right}`);
    assert.ok(mine.width <= all.width * 0.86, `the message is ${mine.width} of ${all.width} wide`);
    const long = await box(line(page, "Now count the bells of every tower in the valley."));
    assert.ok(long.width <= all.width * 0.86, `a long message is ${long.width} of ${all.width} wide`);
    assert.notEqual(await line(page, "Thanks.").evaluate((one) => getComputedStyle(one).borderTopWidth), "0px");
    assert.ok(all.width <= 16 * 70 * 0.6, `the column is ${all.width} px wide`);
  });
}

test("a stopped message carries a quiet note, not a line shaped as an answer", async (t) => {
  const { page } = await open(t);
  const [note, mine, its] = [line(page, /^Stopped\.$/), line(page, "Now count the bells"), line(page, LAST)];
  const [noted, answered] = [await look(note), await look(its)];
  assert.ok(noted.size < answered.size, `the note is ${noted.size} px, an answer ${answered.size} px`);
  assert.equal(noted.color, await tone(page, "--muted"));
  const [at, above] = [await box(note), await box(mine)];
  assert.ok(Math.abs(at.right - above.right) < 1, `the note ends at ${at.right}, its message at ${above.right}`);
  assert.ok(at.top - above.bottom < 8, `the note is ${at.top - above.bottom} px under its message`);
});

test("a table is a tight box that scrolls inside itself, and the sheet never scrolls sideways at 360 px", async (t) => {
  const { page } = await open(t, NARROW);
  const sideways = (where) => where.evaluate((one) => one.scrollWidth - one.clientWidth);
  assert.equal(await sideways(sheet(page)), 0);
  const [small, wide] = [line(page, "Pippin lane").locator(".scroll"), line(page, "North gate tower").locator(".scroll")];
  assert.equal(await sideways(small), 0);
  assert.ok((await sideways(wide)) > 100, "the table of four columns scrolls in its box");
  assert.equal(await small.locator("td").first().evaluate((one) => getComputedStyle(one).padding), "6px 10px");
  const linesOf = (cell) => cell.evaluate((one) => {
    const words = document.createRange();
    words.selectNodeContents(one);
    return new Set([...words.getClientRects()].map(({ top }) => Math.round(top))).size;
  });
  assert.equal(await linesOf(small.locator("td").first()), 1);
  assert.equal(await linesOf(wide.locator("td").first()), 1, "“North gate tower” stands in one line");
  assert.ok((await box(small.locator("tr").nth(1))).height <= 34, "a row of short cells is tight");
  assert.ok((await box(small.locator("table"))).width < (await box(small)).width - 40, "a table of short cells is as wide as its words");
  const sentence = await box(wide.locator("td").nth(1));
  assert.ok(sentence.width <= 300, `a sentence in a cell is ${sentence.width} px wide`);
});

test("finished work is one folded line above the conversation, and nothing is said of it when there is none", async (t) => {
  const { page, show, settled } = await open(t);
  assert.equal(await sheet(page).getByText("Nothing is finished yet.").count(), 0);
  assert.equal(await page.locator("#earlier-work").innerText(), "");
  show({ finished: [ended("Hello world"), ended("Chart the harbour")] });
  await settled();
  const fold = page.locator("#earlier-work details");
  assert.equal(await fold.locator("summary").innerText(), "2 finished");
  assert.equal(await fold.evaluate((one) => one.open), false);
  await fold.locator("summary").tap();
  assert.equal(await page.getByRole("button", { name: "Hello world: done" }).isVisible(), true);
  show({ finished: [ended("Hello world"), ended("Chart the harbour"), ended("Mend the nets")] });
  await settled();
  assert.equal(await fold.locator("summary").innerText(), "3 finished");
  assert.equal(await fold.evaluate((one) => one.open), true);
  const [work, cleaned, words] = await Promise.all(["#earlier-work", "#earlier-cleaned", "#earlier-words"].map((id) => box(page.locator(id))));
  assert.ok(work.bottom <= cleaned.top && cleaned.bottom <= words.top, "finished work, then what was cleaned, then the conversation");
});

test("Earlier says that nothing is finished only when it has nothing else, and shows finished work unfolded then", async (t) => {
  const { page, show, settled } = await open(t, PHONE, { log: [] });
  assert.equal(await page.locator("#earlier-work").innerText(), "Nothing is finished yet.");
  show({ finished: [ended("Hello world")] });
  await settled();
  assert.equal(await page.locator("#earlier-work details").count(), 0);
  assert.equal(await page.getByRole("button", { name: "Hello world: done" }).isVisible(), true);
});

test("on a touch screen a sheet closes with Close, 44 px high, and says nothing of Esc", async (t) => {
  const { page } = await open(t, PHONE, { finished: [ended("Hello world")], workers: [member("nets", "work")], plans: [three[0]] });
  const close = (id) => page.locator(`${id} .head`).getByRole("button", { name: /^Close/ });
  const isRight = async (id) => {
    assert.equal(await close(id).innerText(), "Close", id);
    assert.ok((await box(close(id))).height >= 44, `${id}: ${(await box(close(id))).height} px`);
  };
  await isRight("#earlier");
  await page.locator("#earlier-work summary").tap();
  await page.getByRole("button", { name: "Hello world: done" }).tap();
  await isRight("#thing");
  await close("#thing").tap();
  await page.locator("#workers").tap();
  await isRight("#crew");
  await page.locator("#crew .worker").first().tap();
  await isRight("#crew");
});

test("with a keyboard a sheet still closes with Close · Esc", async (t) => {
  const { page } = await open(t, DESKTOP, { workers: [member("nets", "work")] });
  assert.equal(await page.locator("#earlier-close").innerText(), "Close · Esc");
  await page.keyboard.press("Escape");
  await page.keyboard.press("w");
  assert.equal(await page.locator("#crew .head").getByRole("button", { name: /^Close/ }).innerText(), "Close · Esc");
});

test("what VEGA asked, what it reported and what failed keep their place, each in its own shape", async (t) => {
  const log = [
    word("Paint the gate.", "you"),
    word("Which colour?\n→ Green\nWhich side?\n→ Both", "answer"),
    word("The gate is green on both sides."),
    word("The oil crew is done: two casks.", "report"),
    { who: "error", text: "The turn failed." },
  ];
  const { page } = await open(t, PHONE, { log });
  assert.deepEqual(await lines(page).allInnerTexts(), ["Paint the gate.", "Which colour?", "Green", "Which side?", "Both", "The gate is green on both sides.", "The oil crew is done: two casks.", "Error. The turn failed."]);
  const [mine, reply, asked, report, its] = await Promise.all(["Paint the gate.", /^Green$/, "Which colour?", "The oil crew", "The gate is green"].map((words) => box(line(page, words))));
  assert.ok(Math.abs(reply.right - mine.right) < 1 && reply.left > asked.left + 20, "the reply stands where the person's messages stand");
  assert.equal(asked.left, its.left);
  assert.equal(report.left, its.left);
  assert.deepEqual(await look(line(page, "The oil crew").locator("p")), await look(line(page, "The gate is green").locator("p")));
});

test("finished work that stands folded above the conversation is not looked at until its fold is opened", async (t) => {
  const { page, acts, told, settled } = await open(t, PHONE, { finished: [ended("Hello world", { opened: false })] });
  await settled();
  assert.deepEqual(acts.filter((act) => act.op === "looked").flatMap((act) => act.seen), [], "nothing of it was in view");
  await page.locator("#earlier-work details > summary").tap();
  const looked = await told("looked");
  assert.deepEqual(looked.seen.map((one) => one.request), ["Hello world"]);
});

test("What was cleaned, opened from Ctrl K, comes into view above a long conversation", async (t) => {
  const { page, settled } = await vega(t, { log: CONVERSATION }, { how: DESKTOP });
  await page.keyboard.press("Control+k");
  await page.keyboard.insertText("What was cleaned");
  await page.keyboard.press("Enter");
  await settled();
  const [fold, place] = [await box(page.locator("#earlier-cleaned > summary")), await box(sheet(page))];
  assert.equal(await page.locator("#earlier-cleaned").evaluate((one) => one.open), true);
  assert.ok(fold.top >= place.top && fold.bottom <= place.bottom, `What was cleaned is at ${fold.top}–${fold.bottom} in ${place.top}–${place.bottom}`);
});
