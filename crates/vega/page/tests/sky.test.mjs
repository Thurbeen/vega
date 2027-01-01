import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { member, rows, sessions, vega } from "./support.mjs";

const SIZES = [[360, 740], [390, 844], [1440, 900]];
const TASKS = ["lantern-north", "lantern-count", "ferry-winter", "harbour", "moorings-of-the-old-harbour-wall", "nets", "orchard", "cartographer-of-the-outer-orchard", "ledger-import", "ledger-reconcile"];
const MARKS = ["work", "work", "waits", "you", "asleep", "work", "stuck"];
const STATES = { work: "at work", waits: "waits for checks", you: "waits for you", asleep: "asleep", stuck: "stuck" };
const many = (count) => Array.from({ length: count }, (_, at) => {
  const round = Math.floor(at / TASKS.length);
  const name = round ? `${TASKS[at % TASKS.length]}-${round + 1}` : TASKS[at];
  return member(name, MARKS[at % MARKS.length], { request: `r${Math.floor(at / 3)}`, title: `Request ${Math.floor(at / 3)}` });
});
const led = (workers, ties) => workers.map((one) => ({ ...one, leader: ties[one.name] ?? "" }));
const TIES = { "lantern-count": "lantern-north", "ferry-winter": "lantern-north", nets: "harbour", "ledger-import": "ledger-reconcile" };
const ten = led(many(10), TIES);
const on = ([width, height], more = {}) => ({ how: { viewport: { width, height }, hasTouch: width < 500, isMobile: width < 500, ...more } });

const look = (page) => page.evaluate(() => {
  const box = (one) => {
    const { left, top, right, bottom, width, height } = one.getBoundingClientRect();
    return { left, top, right, bottom, width, height, x: left + width / 2, y: top + height / 2 };
  };
  const seen = [...document.querySelectorAll("#heavens .star")].map((star) => {
    const name = star.querySelector("span");
    return {
      name: star.getAttribute("aria-label").split(/[,:] /)[1], button: box(star), glyph: box(star.querySelector(".glyph")),
      label: star.getAttribute("aria-label"), isShown: !!name?.checkVisibility({ opacityProperty: true }),
      words: name?.checkVisibility() ? { ...box(name), text: name.textContent, size: parseFloat(getComputedStyle(name).fontSize), light: Number(getComputedStyle(name).opacity) } : null,
    };
  });
  const lines = [...document.querySelectorAll("#heavens .disc line")].map((line) => {
    const end = (x, y) => new DOMPoint(line[x].baseVal.value, line[y].baseVal.value).matrixTransform(line.getScreenCTM());
    return { of: line.dataset.of, from: end("x1", "y1"), to: end("x2", "y2") };
  }).map(({ of, from, to }) => ({ of, from: [from.x, from.y], to: [to.x, to.y] }));
  return { seen, lines, vega: box(document.querySelector("#heavens .vega")), said: box(document.querySelector(".nothing > span:last-child")), wide: innerWidth };
});

const NEED_YOU = ["harbour", "orchard"];
const shownIn = ({ seen }) => seen.filter(({ isShown }) => isShown).map(({ name }) => name).sort();
const star = (page, name) => page.locator(`#heavens .star[aria-label*=" ${name}: "]`);
const placesIn = ({ seen, vega }) => ({ stars: seen.map(({ name, button, glyph: { x, y }, words }) => ({ name, button, glyph: [x, y].map((at) => Math.round(at * 100)), words: words && { left: words.left, top: words.top, right: words.right, bottom: words.bottom } })), vega });

const meets = (one, other) => one.left < other.right - 0.5 && other.left < one.right - 0.5 && one.top < other.bottom - 0.5 && other.top < one.bottom - 0.5;
const far = (one, other) => Math.hypot(one.x - other.x, one.y - other.y);

function linesReach({ seen, lines, vega }, workers) {
  const starOf = Object.fromEntries(seen.map((one) => [one.name, one]));
  const awayFrom = ({ x, y }, [endX, endY]) => Math.hypot(endX - x, endY - y);
  for (const { of, from, to } of lines) {
    const lead = starOf[workers.find(({ name }) => name === of).leader];
    if (!lead) assert.ok(awayFrom(vega, from) >= 30 && awayFrom(vega, from) <= 35, `the line of ${of} starts ${awayFrom(vega, from)} from VEGA`);
    for (const [end, { name, glyph, words, isShown }] of [[to, starOf[of]], ...(lead ? [[from, lead]] : [])]) {
      const gap = awayFrom(glyph, end);
      assert.ok(gap >= 10, `the line of ${of} ends ${gap} from the middle of ${name}, on its star`);
      if (!isShown) assert.ok(gap <= 14, `the line of ${of} ends ${gap} from the star of ${name}, whose name is not shown`);
      const passes = Array.from({ length: 41 }, (_, step) => [0, 1].map((axis) => from[axis] + ((to[axis] - from[axis]) * step) / 40));
      assert.ok(!isShown || !passes.some(([x, y]) => x > words.left + 2 && x < words.right - 2 && y > words.top + 3 && y < words.bottom - 3), `the line of ${of} runs through the name of ${name}`);
    }
  }
}

function tiesOf({ seen, lines, vega }) {
  const owner = ([x, y]) => {
    const near = [{ name: "VEGA", glyph: vega }, ...seen].map(({ name, glyph, words }) => {
      const onName = words && x >= words.left - 3 && x <= words.right + 3 && y >= words.top - 4 && y <= words.bottom + 4;
      return [onName ? 0 : Math.hypot(glyph.x - x, glyph.y - y), name];
    });
    return near.sort(([one], [other]) => one - other)[0][1];
  };
  return Object.fromEntries(lines.map(({ from, to }) => [owner(to), owner(from)]));
}

describe("the names in the sky", { concurrency: 4 }, () => {
  for (const size of SIZES) for (const count of [1, 3, 10, 17, 25]) test(`${count} workers at ${size.join(" by ")}: no name lies over a name or a star`, async (t) => {
    const workers = count === 10 ? ten : many(count);
    const { page } = await vega(t, { workers }, on(size));
    const sky = await look(page);
    const { seen, vega: middle, said, wide } = sky;
    assert.equal(seen.length, count);
    const named = seen.filter(({ words }) => words);
    t.diagnostic(`${named.length} of ${count} have room for their name`);
    assert.ok(named.length >= Math.min(count, 17), `${named.length} of ${count} have room for their name`);
    for (const { name, words, button } of named) {
      assert.equal(words.text, name);
      assert.ok(words.size >= 12 && button.width >= 43.9 && button.height >= 43.9, `${name}: ${words.size}px on ${button.width} by ${button.height}`);
      assert.ok(words.left >= 0 && words.right <= wide && words.bottom <= said.top + 1 && !meets(words, middle), `${name} is in the sky`);
    }
    for (const [at, one] of seen.entries()) {
      for (const other of seen.slice(at + 1)) {
        assert.ok(!meets(one.button, other.button), `${one.name} and ${other.name} share a place to press`);
        for (const [words, body] of [[one.words, other.words], [one.words, other.glyph], [other.words, one.glyph]]) assert.ok(!words || !body || !meets(words, body), `a name of ${one.name} and ${other.name} lies over the other`);
      }
    }
    assert.deepEqual(shownIn({ seen }), workers.filter(({ mark }) => ["you", "stuck"].includes(mark)).map(({ name }) => name).sort(), "the names of those that need you are shown, and no other");
    linesReach(sky, workers);
    assert.deepEqual(seen.map(({ label }) => label).sort(), workers.map(({ name, title, leader }) => `${title}, ${name}: ${STATES[workers.find((one) => one.name === name).mark]}${leader ? ` · follows ${leader}` : ""}`).sort());
  });

  for (const size of SIZES) test(`pointing at a star shows its name, the name of its lead and of those that follow it, at ${size.join(" by ")}`, async (t) => {
    const { page } = await vega(t, { workers: ten }, on(size));
    const first = await look(page);
    const still = placesIn(first);
    for (const { name, leader } of ten) {
      await star(page, name).hover();
      const sky = await look(page);
      const group = [name, leader, ...ten.filter((one) => one.leader === name).map((one) => one.name)].filter(Boolean);
      assert.deepEqual(shownIn(sky), [...new Set([...group, ...NEED_YOU])].sort(), `pointing at ${name}`);
      assert.deepEqual(placesIn(sky), still, `pointing at ${name} moves no star and no name`);
      linesReach(sky, ten);
      const shown = sky.seen.filter(({ isShown }) => isShown);
      for (const { name, words } of shown) assert.ok(words.left >= 0 && words.right <= sky.wide && words.bottom <= sky.said.top + 1 && !meets(words, sky.vega), `${name} is in the sky`);
      for (const one of shown) for (const other of sky.seen) assert.ok(one === other || (!meets(one.words, other.glyph) && !(other.isShown && meets(one.words, other.words))), `the name of ${one.name} lies over ${other.name}`);
    }
    await page.mouse.move(2, 2);
    const after = await look(page);
    assert.deepEqual(shownIn(after), NEED_YOU);
    assert.deepEqual(after.lines, first.lines, "the lines are back where they were");
  });

  test("reaching a star by key shows the same names as pointing at it", async (t) => {
    const { page } = await vega(t, { workers: ten });
    await page.locator("#heavens .vega").focus();
    await page.keyboard.press("Tab");
    assert.equal(await page.evaluate(() => document.activeElement.getAttribute("aria-label")), "Request 0, lantern-north: at work");
    assert.deepEqual(shownIn(await look(page)), ["ferry-winter", "harbour", "lantern-count", "lantern-north", "orchard"]);
    await page.keyboard.press("ArrowRight");
    assert.deepEqual(shownIn(await look(page)), ["harbour", "lantern-count", "lantern-north", "orchard"]);
    await page.keyboard.press("End");
    assert.deepEqual(shownIn(await look(page)), ["harbour", "ledger-import", "ledger-reconcile", "orchard"]);
    await page.keyboard.press("Tab");
    assert.deepEqual(shownIn(await look(page)), NEED_YOU);
  });

  test("a star that is pressed shows its name", async (t) => {
    const { page } = await vega(t, { workers: ten });
    const { seen } = await look(page);
    const { glyph } = seen.find(({ name }) => name === "moorings-of-the-old-harbour-wall");
    await page.mouse.move(glyph.x, glyph.y);
    await page.mouse.down();
    assert.deepEqual(shownIn(await look(page)), ["harbour", "moorings-of-the-old-harbour-wall", "orchard"]);
    assert.ok(await star(page, "moorings-of-the-old-harbour-wall").evaluate((one) => one.matches(":active")));
  });

  test("a name comes and goes in a short fade of its light alone, and at once with reduced motion", async (t) => {
    const fade = async (reducedMotion) => {
      const { page } = await vega(t, { workers: ten }, on([1440, 900], { reducedMotion }));
      return star(page, "nets").locator("span").evaluate((name) => {
        const { opacity, transitionProperty, transitionDuration } = getComputedStyle(name);
        return { opacity, transitionProperty, seconds: parseFloat(transitionDuration) };
      });
    };
    assert.deepEqual(await fade("reduce"), { opacity: "0", transitionProperty: "all", seconds: 0 });
    const moving = await fade("no-preference");
    assert.equal(moving.transitionProperty, "opacity");
    assert.ok(moving.seconds > 0 && moving.seconds <= 0.2, `${moving.seconds}s`);
  });

  test("a tap on a star, or on the place of its name, opens that worker at once, and the sheet says its name", async (t) => {
    const { page, until } = await vega(t, { workers: ten }, on([390, 844]));
    const { seen } = await look(page);
    for (const [at, { name, words, glyph, isShown }] of seen.slice(0, 4).entries()) {
      assert.equal(isShown, NEED_YOU.includes(name), `${name} before the tap`);
      const { x, y } = at % 2 ? words : glyph;
      await page.touchscreen.tap(x, y);
      assert.match(await page.locator("#crew .head b").innerText(), new RegExp(`^\\s*${name} says so`));
      assert.ok((await page.locator("#crew .about").innerText()).startsWith(`${name} · `), `the sheet of ${name} says its name`);
      await page.locator("#crew .head .link").click();
      await until("the sky", () => page.locator("#heavens").isVisible());
      assert.deepEqual(shownIn(await look(page)), NEED_YOU, `after ${name}`);
    }
  });

  test("a long touch on a star tells its name before the finger lifts", async (t) => {
    const { page } = await vega(t, { workers: ten }, on([390, 844]));
    const { seen } = await look(page);
    const { glyph } = seen.find(({ name }) => name === "nets");
    const touch = await page.context().newCDPSession(page);
    await touch.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: [{ x: glyph.x, y: glyph.y }] });
    await page.waitForTimeout(400);
    assert.deepEqual(shownIn(await look(page)), ["harbour", "nets", "orchard"]);
    assert.equal(await page.locator("#crew").isVisible(), false);
    await touch.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  });

  test("names that a low window took come back as it grows step by step", async (t) => {
    const { page, settled } = await vega(t, { workers: many(17) }, { how: { viewport: { width: 1180, height: 760 } } });
    const count = async () => (await look(page)).seen.filter(({ words }) => words).length;
    const to = async (height) => {
      await page.setViewportSize({ width: 400, height });
      await settled();
    };
    await to(460);
    assert.ok((await count()) < 17, "a low window takes some");
    for (let height = 480; height <= 760; height += 20) await to(height);
    assert.equal(await count(), 17);
  });

  test("a star without a name gets it when it leads, also in a full sky", async (t) => {
    const workers = many(25).map((one) => ({ ...one, mark: "work" }));
    const { page, show, settled } = await vega(t, { workers }, on([360, 640]));
    const bare = (await look(page)).seen.find(({ words }) => !words).name;
    show({ workers: led(workers, { [workers.find(({ name }) => name !== bare).name]: bare }) });
    await settled();
    assert.ok((await look(page)).seen.find(({ name }) => name === bare).words, `${bare} leads and has its name`);
  });

  test("a paused worker is dimmer than one at work, its name too", async (t) => {
    const { page } = await vega(t, { workers: [member("awake", "work"), member("paused", "asleep")] }, on([390, 844]));
    const seenOf = {};
    for (const name of ["awake", "paused"]) {
      await star(page, name).hover();
      seenOf[name] = (await look(page)).seen.find((one) => one.name === name);
    }
    assert.ok(seenOf.paused.words.light > 0 && seenOf.paused.words.light < seenOf.awake.words.light && seenOf.paused.glyph.width < seenOf.awake.glyph.width);
  });

  test("the sky stands still while workers work", async (t) => {
    const { page } = await vega(t, { workers: ten }, { ...on([1440, 900], { reducedMotion: "no-preference" }), before: (page) => page.clock.install() });
    const before = (await look(page)).seen.map(({ glyph }) => [glyph.x, glyph.y]);
    await page.clock.runFor(60_000);
    assert.deepEqual((await look(page)).seen.map(({ glyph }) => [glyph.x, glyph.y]), before);
  });
});

describe("who leads whom", { concurrency: 4 }, () => {
  for (const size of SIZES) for (const workers of [ten, led(many(17), TIES)]) test(`a follower is tied to its lead and stands further out, ${workers.length} workers at ${size.join(" by ")}`, async (t) => {
    const { page } = await vega(t, { workers }, on(size));
    const sky = await look(page);
    assert.deepEqual(tiesOf(sky), Object.fromEntries(workers.map(({ name, leader }) => [name, leader || "VEGA"])));
    const at = Object.fromEntries(sky.seen.map((one) => [one.name, one.glyph]));
    for (const [follower, lead] of Object.entries(TIES)) {
      assert.ok(far(at[follower], sky.vega) > far(at[lead], sky.vega), `${follower} stands further out than ${lead}`);
      assert.ok(far(at[follower], at[lead]) < 200, `${follower} is ${far(at[follower], at[lead])} from ${lead}`);
    }
    assert.ok(at["lantern-north"].width > at.nets.width, "a lead is one step larger");
    linesReach(sky, workers);
  });

  for (const colorScheme of ["light", "dark"]) test(`a tie is solid and as quiet as the dotted lines to VEGA, never red, ${colorScheme}`, async (t) => {
    const { page } = await vega(t, { workers: ten }, on([390, 844], { colorScheme }));
    const [tie, leash, stuck] = await page.evaluate(() => ["#heavens .disc line:not(.leash)", "#heavens .disc .leash", "#heavens .stuck .glyph path"].map((place) => {
      const { stroke, fill, strokeDasharray, opacity } = getComputedStyle(document.querySelector(place));
      return { stroke, fill, strokeDasharray, opacity: Number(opacity) };
    }));
    assert.equal(tie.stroke, leash.stroke);
    assert.ok(![stuck.fill, stuck.stroke].includes(tie.stroke), "red is for trouble");
    assert.equal(tie.strokeDasharray, "none");
    assert.notEqual(leash.strokeDasharray, "none");
    assert.ok(tie.opacity > leash.opacity);
  });

  test("workers of one request without a lead are each tied to VEGA", async (t) => {
    const { page } = await vega(t, { workers: many(3) });
    assert.deepEqual(new Set(Object.values(tiesOf(await look(page)))), new Set(["VEGA"]));
  });

  test("a lead that is done stays as a quiet star while a follower runs, and leaves after it", async (t) => {
    const workers = led([member("lead", "done"), member("helper", "work"), member("other", "work")], { helper: "lead" });
    const { page, show, until } = await vega(t, { workers });
    assert.equal(tiesOf(await look(page)).helper, "lead");
    assert.match(await page.locator('#heavens .star[aria-label*="lead: "]').getAttribute("class"), /asleep/);
    show({ workers: [workers[0], { ...workers[1], mark: "done" }, workers[2]] });
    await until("only the other", async () => (await sessions(page).count()) === 1);
  });

  test("a lead that is not in the list leaves its follower at VEGA", async (t) => {
    const { page } = await vega(t, { workers: led([member("helper", "work")], { helper: "gone" }) });
    assert.deepEqual(tiesOf(await look(page)), { helper: "VEGA" });
  });

  test("a worker that gets a lead moves to it, and the others stay", async (t) => {
    const workers = many(5);
    const { page, show, settled } = await vega(t, { workers });
    const places = async () => Object.fromEntries((await look(page)).seen.map(({ name, glyph }) => [name, [glyph.x, glyph.y].map(Math.round)]));
    const before = await places();
    show({ workers: led(workers, { nets: "harbour", "moorings-of-the-old-harbour-wall": "harbour" }) });
    await settled();
    const after = await places();
    for (const name of ["lantern-north", "lantern-count", "ferry-winter", "harbour"]) assert.deepEqual(after[name], before[name], name);
  });

  test("news that moves no star leaves the lines as they are, so a line goes on being drawn", async (t) => {
    const { page, show, until } = await vega(t, { workers: ten });
    await page.locator("#heavens .disc line").first().evaluate((one) => (one.dataset.mine = "yes"));
    show({ workers: ten.map((one) => (one.name === "nets" ? { ...one, mark: "waits" } : one)) });
    await until("the news", () => page.locator('#heavens .star.waits[aria-label*="nets: "]').count());
    assert.equal(await page.locator('#heavens .disc line[data-mine="yes"]').count(), 1);
  });

  test("the star, its words and the list say whom a worker follows", async (t) => {
    const { page } = await vega(t, { workers: ten });
    const star = page.locator('#heavens .star[aria-label*="nets: "]');
    assert.equal(await star.getAttribute("aria-label"), "Request 1, nets: at work · follows harbour");
    await star.hover();
    assert.equal(await page.locator("#session-name").innerText(), "Request 1 · at work · follows harbour");
    await page.keyboard.press("w");
    const nets = rows(page).filter({ hasText: "nets says so" });
    assert.match(await nets.innerText(), /at work · follows harbour/);
    assert.doesNotMatch(await rows(page).filter({ hasText: "harbour says so" }).innerText(), /follows/);
  });
});
