import assert from "node:assert/strict";
import { test } from "node:test";
import { crowd, member, three, vega } from "./support.mjs";

const PHONE = { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true };
const NARROW = { viewport: { width: 360, height: 640 }, hasTouch: true, isMobile: true };
const DESKTOP = { viewport: { width: 1440, height: 900 } };
const FEW = [member("harbour", "work"), member("lanterns", "you")];
const crew = (page) => page.locator("#crew");
const versions = (page) => page.locator("#crew .versions");
const open = async (t, { hash = "", how = PHONE, version = "0.68.0", workers = FEW } = {}) => {
  const opened = await vega(t, { version, workers }, { how, hash });
  await opened.page.keyboard.press("w");
  await crew(opened.page).waitFor();
  return opened;
};
const said = async (t, how) => (await open(t, how)).page.locator("#crew .versions").innerText();

test("the foot of the workers says the version of VEGA alone in a browser or a desktop window", async (t) => {
  assert.equal(await said(t, { how: DESKTOP }), "VEGA 0.68.0");
  assert.equal(await said(t, { how: PHONE }), "VEGA 0.68.0");
  assert.equal(await said(t, { version: "dev" }), "VEGA dev");
});

test("the app names its version in the address, and the foot of the workers says both", async (t) => {
  assert.equal(await said(t, { hash: "#app=0.68.0" }), "VEGA 0.68.0 · app 0.68.0");
  assert.equal(await said(t, { hash: "#app=0.69.0" }), "VEGA 0.68.0 · app 0.69.0", "a newer app is only named");
  assert.equal(await said(t, { hash: "#app=0.67.0", version: "dev" }), "VEGA dev · app 0.67.0", "a VEGA without a number is not compared");
});

test("an app older than VEGA is called so in words", async (t) => {
  assert.equal(await said(t, { hash: "#app=0.61.0" }), "VEGA 0.68.0 · app 0.61.0, older than VEGA");
  assert.equal(await said(t, { hash: "#app=0.9.12", version: "0.10.0" }), "VEGA 0.10.0 · app 0.9.12, older than VEGA", "numbers are compared, not letters");
  assert.equal(await said(t, { hash: "#app=1.0.0", version: "0.68.9" }), "VEGA 0.68.9 · app 1.0.0");
});

for (const hash of ["#app=", "#app=1.2", "#app=1..2", "#app=1.2.3-beta", "#app=1.2.3&more", "#app=0.61.0<b>x</b>", "#app=999999.1.1", "#other=0.61.0", "#APP=0.61.0", "#app=0.61.0#app=0.61.0"]) {
  test(`an address that ends in ${hash} names no app, and nothing of it is shown`, async (t) => {
    const { page } = await open(t, { hash });
    assert.equal(await versions(page).innerText(), "VEGA 0.68.0");
    const shown = await page.locator("body").innerText();
    assert.ok(!shown.includes("61") && !shown.includes("beta") && !/\bapp\b/.test(shown), shown);
  });
}

test("the line is whole at 360 px, wraps when it is long, is large enough to read and is nothing to press", async (t) => {
  const { page } = await open(t, { hash: "#app=0.61.0", how: NARROW, workers: [member("harbour", "work")] });
  const measured = () => versions(page).evaluate((line) => {
    const box = line.getBoundingClientRect();
    const sheet = line.closest("#crew");
    const style = getComputedStyle(line);
    const dim = sheet.appendChild(Object.assign(document.createElement("span"), { className: "dim" }));
    return {
      whole: box.left >= 0 && box.right <= innerWidth && line.scrollWidth <= line.clientWidth && style.textOverflow !== "ellipsis",
      lines: Math.round(box.height / parseFloat(style.lineHeight)),
      size: parseFloat(style.fontSize),
      sideways: [sheet, document.documentElement].map((one) => one.scrollWidth - one.clientWidth),
      pressed: !!line.closest("button, a, summary, [role=button], [tabindex='0']") || line.querySelectorAll("button, a, input, [tabindex]").length > 0 || style.cursor === "pointer",
      quiet: style.color === getComputedStyle(dim).color,
    };
  });
  assert.deepEqual(await measured(), { whole: true, lines: 1, size: 12, sideways: [0, 0], pressed: false, quiet: true });
  assert.equal(await versions(page).innerText(), "VEGA 0.68.0 · app 0.61.0, older than VEGA");
  const long = await open(t, { hash: "#app=0.61.0", how: NARROW, version: "0.68.0-rc.1+build.20270101.0123456789abcdef0123456789abcdef" });
  const wrapped = await versions(long.page).evaluate((line) => {
    const box = line.getBoundingClientRect();
    return { whole: box.left >= 0 && box.right <= innerWidth && line.scrollWidth <= line.clientWidth, lines: Math.round(box.height / parseFloat(getComputedStyle(line).lineHeight)), sideways: document.documentElement.scrollWidth - document.documentElement.clientWidth };
  });
  assert.ok(wrapped.whole && wrapped.lines > 1 && wrapped.sideways === 0, JSON.stringify(wrapped));
  assert.match(await versions(long.page).innerText(), /abcdef · app 0\.61\.0$/);
});

test("the line is the last of the list, and typing in the field neither redraws nor hides it", async (t) => {
  const { page, show, until } = await open(t, { hash: "#app=0.67.0", how: DESKTOP, workers: crowd(5, 5) });
  const line = await versions(page).elementHandle();
  assert.equal(await line.evaluate((one) => one === one.closest("#crew").lastElementChild && !one.closest(".rows")), true);
  await crew(page).getByRole("textbox", { name: "Find a Task", exact: true }).fill("s1-");
  assert.equal(await page.locator("#crew .worker:visible").count(), 5);
  await crew(page).getByRole("textbox", { name: "Find a Task", exact: true }).fill("zzz");
  await crew(page).getByText("No Task is named so.").waitFor();
  assert.deepEqual(await line.evaluate((one) => [one.isConnected, one.innerText]), [true, "VEGA 0.68.0 · app 0.67.0, older than VEGA"]);
  show({ version: "0.67.0" });
  await until("the version of a VEGA that started anew", async () => (await line.evaluate((one) => one.isConnected && one.innerText)) === "VEGA 0.67.0 · app 0.67.0");
});

test("the versions are in the list of the workers only, and an address with the app in it starts as any other", async (t) => {
  const { page } = await vega(t, { workers: FEW, plans: [three[0]] }, { how: PHONE, hash: "#app=0.61.0" });
  assert.equal(await page.locator("#calls h2").innerText(), "What about size?");
  assert.equal(await page.locator(".versions").count(), 0, "not on the main screen");
  assert.ok(!(await page.locator("body").innerText()).includes("0.61.0"));
  await page.locator("#workers").tap();
  assert.equal(await versions(page).innerText(), "VEGA 0.68.0 · app 0.61.0, older than VEGA");
  await page.locator("#crew .worker").first().tap();
  await crew(page).locator(".about").waitFor();
  assert.equal(await page.locator(".versions").count(), 0, "not on the sheet of one worker");
  await crew(page).getByText("‹ Workers").tap();
  assert.equal(await versions(page).innerText(), "VEGA 0.68.0 · app 0.61.0, older than VEGA");
  assert.equal(await page.evaluate(() => location.hash), "#app=0.61.0");
});
