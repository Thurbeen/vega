import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import { describe, test } from "node:test";
import { OPEN, decision, htmlPlan, plan, root, vega } from "./support.mjs";

const WHITE = "rgb(255, 255, 255)";
const CLEAR = "rgba(0, 0, 0, 0)";
const DARK = { calm: false, theme: "dark" };
const LIGHT = { calm: false, theme: "light" };
const asked = plan("one", [decision("when")], { artifact: "plan", revision: 1 });
const film = { ...htmlPlan, title: "Demo", path: "demo.mp4", copies: [{ ...htmlPlan.copies[0], places: true }] };
const PICTURE = '<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="800"><rect width="1600" height="800" fill="#345"/></svg>';

const grounds = (page) => page.evaluate(() => ({
  frame: getComputedStyle(document.querySelector("#page iframe")).backgroundColor,
  window: getComputedStyle(document.body).backgroundColor,
}));

async function painted(page) {
  const { x, y, width, height } = await page.locator("#page iframe").boundingBox();
  const shot = await page.screenshot({ clip: { x: x + width / 2, y: y + height / 2, width: 1, height: 1 } });
  return page.evaluate(async (png) => {
    const canvas = new OffscreenCanvas(1, 1).getContext("2d");
    canvas.drawImage(await createImageBitmap(await (await fetch(`data:image/png;base64,${png}`)).blob()), 0, 0);
    return `rgb(${canvas.getImageData(0, 0, 1, 1).data.slice(0, 3).join(", ")})`;
  }, shot.toString("base64"));
}

const keepsLooks = (page) => page.addInitScript(() => {
  window.looks = [];
  addEventListener("message", ({ data }) => data?.vega === "look" && window.looks.push(data));
});

async function held(page, what) {
  let letThrough;
  const isLate = new Promise((resolve) => (letThrough = resolve));
  await page.route(what, async (route) => {
    await isLate;
    await route.fallback();
  });
  return letThrough;
}

const VIEWER = (await readFile(new URL("media.html", root), "utf8")).replaceAll("KIND", "video");
const OWN_PAGE = '<p id="own">The page of a worker</p>';

async function servesInItsHolder(page, shown) {
  const holder = (await readFile(new URL("holder.html", root), "utf8")).replace("SANDBOX", "allow-scripts allow-same-origin allow-forms").replace("ADDRESS", "shown");
  await page.route("**/worker/**", (route) => {
    const request = route.request();
    if (request.resourceType() === "eventsource") return route.fulfill({ contentType: "text/event-stream", body: "" });
    if (request.resourceType() !== "document") return route.fulfill({ contentType: "image/svg+xml", body: PICTURE });
    return route.fulfill({ contentType: "text/html", body: request.url().endsWith("/shown") ? shown : holder });
  });
}

async function onHeld(t, look, { how = {}, artifact = film, shown = VIEWER, sign = "#over" } = {}) {
  let letThrough;
  const before = async (page) => {
    await keepsLooks(page);
    await servesInItsHolder(page, shown);
    letThrough = await held(page, "**/worker/**/shown");
  };
  const opened = await vega(t, { plans: [asked], artifacts: [artifact], look }, { before, how });
  await opened.page.getByRole("button", { name: OPEN }).click();
  const holder = opened.page.frameLocator("#page iframe");
  const inside = holder.frameLocator("iframe");
  const worn = () => inside.locator("body").evaluate(() => ({
    looks: window.looks,
    scheme: document.documentElement.style.colorScheme,
    ground: getComputedStyle(document.body).backgroundColor,
  }));
  const arrive = async () => {
    letThrough();
    await inside.locator(sign).waitFor({ state: "attached" });
  };
  return { ...opened, holder, worn, arrive };
}

describe("the frame of a page wears the look of the window", { concurrency: 2 }, () => {
  test("in dark, the frame has the ground of the window while VEGA has not yet said where the page is", async (t) => {
    const before = (page) => held(page, "**/page/**");
    const { page } = await vega(t, { plans: [asked], artifacts: [htmlPlan], look: DARK }, { before });
    await page.getByRole("button", { name: OPEN }).click();
    await page.locator("#page iframe").waitFor({ state: "attached" });
    await page.waitForTimeout(300);
    const { frame, window } = await grounds(page);
    assert.notEqual(window, WHITE);
    assert.equal(frame, window);
    assert.equal(await painted(page), window);
  });

  test("in dark, the frame and its holder paint no white while the page inside is still on its way", async (t) => {
    const { page, holder, arrive } = await onHeld(t, DARK);
    await holder.locator("iframe").waitFor({ state: "attached" });
    await page.waitForTimeout(300);
    const { frame, window } = await grounds(page);
    assert.equal(frame, window);
    assert.equal(await holder.locator("iframe").evaluate((inner) => getComputedStyle(inner).backgroundColor), CLEAR);
    assert.equal(await holder.locator("body").evaluate((body) => getComputedStyle(body).backgroundColor), CLEAR);
    assert.equal(await painted(page), window);
    await arrive();
  });

  test("the viewer is told the theme and the ground of the window once it has loaded", async (t) => {
    const { page, worn, arrive, until } = await onHeld(t, DARK);
    await arrive();
    const { window } = await grounds(page);
    const seen = await until("a look in the viewer", async () => ((await worn()).looks.length ? worn() : null));
    assert.deepEqual(seen.looks, [{ vega: "look", theme: "dark", ground: window }]);
    assert.equal(seen.scheme, "dark");
    assert.equal(seen.ground, window);
  });

  test("a change of theme in the window is told to the viewer, whose ground follows", async (t) => {
    const { page, worn, arrive, until, show, change, settled } = await onHeld(t, DARK);
    await arrive();
    const dark = (await grounds(page)).window;
    await until("the dark look in the viewer", async () => (await worn()).ground === dark);
    change("one", () => ({ intro: "About the film" }));
    await settled();
    assert.equal((await worn()).looks.length, 1, "a state that keeps the theme tells nothing");
    show({ look: LIGHT });
    const seen = await until("the light look in the viewer", async () => ((await worn()).looks.length > 1 ? worn() : null));
    const light = (await grounds(page)).window;
    assert.notEqual(light, dark);
    assert.deepEqual(seen.looks.at(-1), { vega: "look", theme: "light", ground: light });
    assert.equal(seen.scheme, "light");
    assert.equal(seen.ground, light);
  });

  test("a theme that follows the system tells the viewer when the system changes", async (t) => {
    const { page, worn, arrive, until } = await onHeld(t, { calm: false, theme: "system" }, { how: { colorScheme: "light" } });
    await arrive();
    await until("the light look in the viewer", async () => (await worn()).looks.at(-1)?.theme === "light");
    await page.emulateMedia({ colorScheme: "dark" });
    const seen = await until("the dark look in the viewer", async () => ((await worn()).looks.at(-1)?.theme === "dark" ? worn() : null));
    assert.equal(seen.ground, (await grounds(page)).window);
  });

  for (const look of [LIGHT, DARK]) {
    test(`in ${look.theme}, a page of a worker that has loaded stands on white as before and may leave the look aside`, async (t) => {
      const { page, worn, arrive, until } = await onHeld(t, look, { artifact: htmlPlan, shown: OWN_PAGE, sign: "#own" });
      await arrive();
      await until("the frame to have loaded", () => page.evaluate(() => new Promise((seen) => setTimeout(() => seen(document.querySelector("#page iframe").contentWindow.length === 1), 300))));
      assert.equal((await grounds(page)).frame, WHITE);
      assert.equal(await painted(page), WHITE);
      const { scheme, ground } = await worn();
      assert.deepEqual({ scheme, ground }, { scheme: "", ground: CLEAR });
    });
  }
});
