import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const NARROW = { viewport: { width: 360, height: 640 }, hasTouch: true, isMobile: true };
const SIDEWAYS = { viewport: { width: 844, height: 390 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const TOUCH_TARGET = 44;
const settings = { agent: "claude", agents: ["claude", "codex"], plans: "thurstack", address: "https://vega.example.net:8445" };
const cleaning = { pace: "on", read: true, endsSessions: true, removesOutput: true, removesWorkers: true, whyNoWorkerGoes: null, done: [] };
const panel = (page) => page.locator("#settings");
const way = (page) => page.getByRole("button", { name: "Settings" });
const press = (page, group, name) => panel(page).getByRole("group", { name: group }).getByRole("button", { name, exact: true });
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
    const { page, told, change, until } = await opened(t);
    await press(page, "Colours", "Dark").tap();
    assert.deepEqual(await told("look"), { op: "look", calm: false, theme: "dark" });
    await until("the dark colours", () => isOn(page, "Colours", "Dark"));
    assert.equal(await page.evaluate(() => document.documentElement.style.colorScheme), "dark");
    await press(page, "Sky and motion", "Calm").tap();
    assert.deepEqual(await told("look", 2), { op: "look", calm: true, theme: "dark" });
    assert.ok(change);
  });

  test("the pace of cleaning is set here, with what it means, and the list of what was cleaned is one press away", async (t) => {
    const { page, told, until } = await opened(t, { how: DESKTOP });
    const means = panel(page).getByRole("status");
    assert.match(await means.innerText(), /ends after 10 minutes/);
    await press(page, "Finished workers", "Slower").click();
    assert.deepEqual(await told("clean"), { op: "clean", pace: "slower" });
    await until("what slower means", async () => /ends after 1 day/.test(await means.innerText()));
    assert.ok(await press(page, "Finished workers", "Slower").evaluate((one) => one === document.activeElement), "the focus stays on the switch");
    await panel(page).getByRole("button", { name: "What was cleaned" }).click();
    await page.locator("#earlier").getByText("Nothing was cleaned yet.").waitFor();
    assert.equal(await page.locator("#earlier").getByRole("button", { name: "Slower" }).count(), 0, "the pace is set in one place");
  });

  test("the agent and the plans of new workers are chosen from what this computer has", async (t) => {
    const { page, told, show, settled } = await opened(t);
    const agent = panel(page).getByRole("combobox", { name: "Agent" });
    const plans = panel(page).getByRole("combobox", { name: "Plans made with" });
    assert.deepEqual(await agent.locator("option").allInnerTexts(), ["claude", "codex"]);
    await agent.selectOption("codex");
    assert.deepEqual(await told("workers"), { op: "workers", agent: "codex" });
    await plans.selectOption("plan-mode");
    assert.deepEqual(await told("plans"), { op: "plans", with: "plan-mode" });
    show({ settings: { ...settings, agent: "codex", plans: "skill:draw-a-plan" } });
    await settled();
    assert.equal(await agent.inputValue(), "codex");
    assert.equal(await plans.inputValue(), "skill:draw-a-plan", "what was typed in a terminal is shown and kept");
  });

  test("a value that cannot be saved says so and the old one stays", async (t) => {
    const { page, settled } = await opened(t, { refuses: ({ op }) => (["workers", "clean", "look"].includes(op) ? "The disk is full." : "") });
    const agent = panel(page).getByRole("combobox", { name: "Agent" });
    await agent.selectOption("codex");
    const why = panel(page).getByRole("alert");
    await why.getByText("The disk is full.").waitFor();
    assert.equal(await agent.inputValue(), "claude");
    await press(page, "Finished workers", "Off").tap();
    await settled();
    assert.ok(await isOn(page, "Finished workers", "On"));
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
});
