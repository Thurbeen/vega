import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const NARROW = { viewport: { width: 360, height: 640 }, hasTouch: true, isMobile: true };
const SIDEWAYS = { viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const TOUCH_TARGET = 44;
const settings = { agent: "claude", agents: ["claude", "codex"], plans: "thurstack", address: "https://vega.example.net:8445", isAddressBroken: false, trouble: "" };
const cleaning = { pace: "on", read: true, endsSessions: true, removesOutput: true, removesWorkers: true, whyNoWorkerGoes: null, done: [] };
const panel = (page) => page.locator("#settings");
const way = (page) => page.getByRole("button", { name: "Settings" });
const press = (page, group, name) => panel(page).getByRole("group", { name: group }).getByRole("button", { name, exact: true });
const field = (page, name) => panel(page).getByRole("combobox", { name });
const later = (within) => new Promise((done) => setTimeout(done, within));
const isOn = async (page, group, name) => (await press(page, group, name).getAttribute("aria-pressed")) === "true";

async function opened(t, { how = PHONE, state = {}, ...more } = {}) {
  const window = await vega(t, { settings, cleaning, ...state }, { how, ...more });
  await way(window.page).click();
  await panel(window.page).waitFor();
  return window;
}

describe("the settings panel", { concurrency: 2 }, () => {
  for (const how of [PHONE, NARROW, SIDEWAYS, DESKTOP]) {
    test(`at ${how.viewport.width}x${how.viewport.height} one press opens it, all of it can be reached, and nothing leaves the window`, async (t) => {
      const { page, told } = await opened(t, { how });
      await told("settings");
      const seen = await panel(page).evaluate((panel) => ({
        sideways: [panel, document.documentElement].map((one) => one.scrollWidth - one.clientWidth),
        controls: [...panel.querySelectorAll("button, select")].map((one) => {
          one.scrollIntoView({ block: "nearest", behavior: "instant" });
          const { left, right, top, bottom, height } = one.getBoundingClientRect();
          return { says: one.textContent, isIn: left >= 0 && right <= innerWidth + 1 && top >= -1 && bottom <= innerHeight + 1, height, top, bottom };
        }),
      }));
      assert.deepEqual(seen.sideways, [0, 0]);
      assert.equal(seen.controls.length, 12);
      for (const { says, isIn, height, top, bottom } of seen.controls) assert.ok(isIn && (how === DESKTOP || height >= TOUCH_TARGET), `${says}: ${top}–${bottom}, ${height} high`);
      await panel(page).getByRole("button", { name: /^Close/ }).click();
      assert.equal(await panel(page).isVisible(), false);
      assert.equal(await page.evaluate(() => document.activeElement.id), "to-settings");
    });
  }

  test("light or dark, and calm, are set by touch", async (t) => {
    const { page, told, until } = await opened(t);
    await press(page, "Colours", "Dark").tap();
    assert.deepEqual(await told("look"), { op: "look", theme: "dark" });
    await until("the dark colours", () => page.evaluate(() => document.documentElement.style.colorScheme === "dark"));
    assert.ok(await isOn(page, "Colours", "Dark"));
    await press(page, "Sky and motion", "Calm").tap();
    assert.deepEqual(await told("look", 2), { op: "look", calm: true });
    await until("dark and calm", async () => (await isOn(page, "Colours", "Dark")) && (await isOn(page, "Sky and motion", "Calm")));
  });

  test("the pace of cleaning is set here, with what it means, and the list of what was cleaned is one press away", async (t) => {
    const { page, told, until } = await opened(t, { how: DESKTOP });
    const means = panel(page).getByRole("status");
    assert.match(await means.innerText(), /ends after 10 minutes/);
    await press(page, "Finished workers", "Slower").click();
    assert.deepEqual(await told("clean"), { op: "clean", pace: "slower" });
    const spoken = await means.elementHandle();
    await until("what slower means", async () => /ends after 1 day/.test(await means.innerText()));
    assert.ok(await spoken.evaluate((one) => one.isConnected), "a screen reader follows one line");
    assert.ok(await press(page, "Finished workers", "Slower").evaluate((one) => one === document.activeElement), "the focus stays on the switch");
    await panel(page).getByRole("button", { name: "What was cleaned" }).click();
    await page.locator("#earlier").getByText("Nothing was cleaned yet.").waitFor();
    assert.equal(await page.locator("#earlier").getByRole("button", { name: "Slower" }).count(), 0, "the pace is set in one place");
  });

  test("the agent and the plans of new workers are chosen from what this computer has", async (t) => {
    const { page, told, show, settled } = await opened(t);
    const [agent, plans] = ["Agent", "Plans made with"].map((name) => field(page, name));
    assert.deepEqual(await agent.locator("option").allInnerTexts(), ["claude", "codex"]);
    await agent.selectOption("codex");
    assert.deepEqual(await told("workers"), { op: "workers", agent: "codex" });
    await plans.selectOption("plan-mode");
    assert.deepEqual(await told("plans"), { op: "plans", with: "plan-mode" });
    await panel(page).getByText("vega plan-mode on").waitFor();
    assert.equal(await agent.inputValue(), "codex");
    show({ settings: { ...settings, agent: "codex", plans: "skill:draw-a-plan" } });
    await settled();
    assert.equal(await agent.inputValue(), "codex");
    assert.equal(await plans.inputValue(), "skill:draw-a-plan", "what was typed in a terminal is shown and kept");
  });

  test("a value that cannot be saved says so beside it, and the old one stays", async (t) => {
    const { page, settled } = await opened(t, { refuses: ({ op }) => (["workers", "clean", "look"].includes(op) ? "The disk is full." : "") });
    const agent = field(page, "Agent");
    await agent.selectOption("codex");
    const refusals = panel(page).getByRole("alert").filter({ hasText: "The disk is full." });
    await refusals.waitFor();
    assert.equal(await agent.inputValue(), "claude");
    const [row, why] = await Promise.all([agent.boundingBox(), refusals.boundingBox()]);
    assert.ok(why.y >= row.y && why.y - row.y < 80, "it stands under its own row");
    await field(page, "Plans made with").selectOption("none");
    await settled();
    assert.equal(await refusals.count(), 1, "another setting that is saved does not take it away");
    await press(page, "Finished workers", "Off").tap();
    await refusals.nth(1).waitFor();
    assert.ok(await isOn(page, "Finished workers", "On"));
  });

  test("a refusal that comes after the panel is closed is told in the window", async (t) => {
    const { page } = await opened(t, { how: DESKTOP, refuses: async ({ op }) => (op === "workers" ? (await later(300), "The disk is full.") : "") });
    await field(page, "Agent").selectOption("codex");
    await panel(page).getByRole("button", { name: /^Close/ }).click();
    await page.locator("#notice").getByText("Agent: not saved. The disk is full.").waitFor();
  });

  test("a slow save shows what was chosen, whatever arrives meanwhile, and the last choice wins", async (t) => {
    const { page, acts, show, settled, until } = await opened(t, { refuses: async ({ op }) => (op === "workers" && (await later(500)), "") });
    const agent = field(page, "Agent");
    const node = await agent.elementHandle();
    await agent.selectOption("codex");
    show({ cleaning: { ...cleaning, pace: "slower" } });
    await settled();
    assert.equal(await agent.inputValue(), "codex");
    await agent.selectOption("claude");
    await until("both", () => acts.filter(({ op }) => op === "workers").length === 2);
    await later(700);
    assert.deepEqual(acts.filter(({ op }) => op === "workers").map((act) => act.agent), ["codex", "claude"]);
    assert.equal(await agent.inputValue(), "claude");
    assert.ok(await node.evaluate((one) => one.isConnected), "news does not close an open list");
  });

  test("dark and calm pressed one after the other are both kept", async (t) => {
    const { page, until } = await opened(t, { how: DESKTOP, refuses: async () => (await later(150), "") });
    await press(page, "Colours", "Dark").click();
    await press(page, "Sky and motion", "Calm").click();
    await later(500);
    await until("both", async () => (await isOn(page, "Colours", "Dark")) && (await isOn(page, "Sky and motion", "Calm")));
  });

  test("with the keyboard a list keeps the focus, and its letters open nothing else", async (t) => {
    const { page, told } = await opened(t, { how: DESKTOP, state: { settings: { ...settings, agents: ["claude", "codex", "qwen"] } } });
    const agent = field(page, "Agent");
    await agent.focus();
    await page.keyboard.press("ArrowDown");
    await told("workers");
    assert.ok(await agent.evaluate((one) => one === document.activeElement));
    await page.keyboard.type("qwn");
    assert.ok(await panel(page).isVisible());
    assert.equal(await page.locator("#pop").isVisible(), false);
    await page.keyboard.press("Escape");
    assert.equal(await panel(page).isVisible(), false);
  });

  test("when Fleet does not answer, the panel says why and keeps what it read", async (t) => {
    const { page, show, settled } = await opened(t, { state: { settings: { ...settings, agent: null, plans: null, agents: [], trouble: "the store is away" } } });
    assert.match(await panel(page).innerText(), /Fleet did not answer when VEGA last asked: the store is away/);
    assert.doesNotMatch(await panel(page).innerText(), /does not show VEGA's own Task/);
    show({ settings: { ...settings, trouble: "the store is away" } });
    await settled();
    assert.equal(await field(page, "Agent").inputValue(), "claude");
    assert.match(await panel(page).innerText(), /Fleet did not answer when VEGA last asked: the store is away/);
    show({ settings: { ...settings, address: null, isAddressBroken: true } });
    await settled();
    assert.match(await panel(page).innerText(), /VEGA cannot read the address it keeps/);
    assert.doesNotMatch(await panel(page).innerText(), /on this computer only/);
  });

  test("the address of the phone is there to read, and what counts only after a start says so", async (t) => {
    const { page, show, settled } = await opened(t);
    await panel(page).getByText("https://vega.example.net:8445").waitFor();
    assert.match(await panel(page).innerText(), /vega set address. It counts once VEGA starts again\./);
    show({ settings: { ...settings, address: null } });
    await settled();
    assert.match(await panel(page).innerText(), /opens on this computer only/);
    const inApp = await opened(t, { hash: "#app=0.68.0" });
    assert.match(await panel(inApp.page).innerText(), /on its first screen: go back to it\. Notices are in Android's settings/);
  });

  test("before the settings are read, and without a Task of its own, VEGA says so", async (t) => {
    const { page, show, settled } = await opened(t, { state: { settings: null } });
    assert.equal(await panel(page).getByText("VEGA reads this.").count(), 2);
    show({ settings: { ...settings, agent: null, plans: null } });
    await settled();
    assert.match(await panel(page).innerText(), /Fleet does not show VEGA's own Task/);
    assert.equal(await panel(page).getByRole("combobox").count(), 0);
  });

  test("a panel that stays open while VEGA starts again is filled again", async (t) => {
    const { page, show, told, settled, acts } = await opened(t);
    await told("settings");
    show({ settings: null });
    await told("settings", 2);
    show({ settings: null, asking: "Go" });
    await settled();
    assert.equal(acts.filter(({ op }) => op === "settings").length, 2, "it asks once");
    show({ settings });
    await field(page, "Agent").waitFor();
  });

  test("the first setup stands alone, whatever was open", async (t) => {
    const { page } = await opened(t);
    await page.evaluate(() => { document.body.dataset.mode = "setup"; });
    assert.equal(await panel(page).isVisible(), false);
  });
});
