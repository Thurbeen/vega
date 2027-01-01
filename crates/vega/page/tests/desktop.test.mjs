import assert from "node:assert/strict";
import { resolve } from "node:path";
import { describe, test } from "node:test";
import { pathToFileURL } from "node:url";
import { ON_A_PHONE_ONLY, SCREENS } from "./screens.mjs";
import { root } from "./support.mjs";

const SIZES = ["1180x760", "1600x900"];
const before = process.env.VEGA_BASE_PAGE;
const skip = before ? false : "VEGA_BASE_PAGE names no copy of the page as it was";

const picture = async (t, open, size, from) => {
  const [width, height] = size.split("x").map(Number);
  const { page } = await open(t, { from, how: { viewport: { width, height }, reducedMotion: "reduce", colorScheme: "dark" } });
  return page.screenshot({ animations: "disabled", caret: "hide" });
};

describe("the window on a desktop looks as it did before the change", { skip, concurrency: 4 }, () => {
  const was = pathToFileURL(`${resolve(before ?? ".")}/`);
  for (const size of SIZES) {
    for (const [screen, open] of Object.entries(SCREENS).filter(([screen]) => !ON_A_PHONE_ONLY.has(screen))) {
      test(`${screen} at ${size}`, async (t) => {
        const [then, now] = [await picture(t, open, size, was), await picture(t, open, size, root)];
        assert.ok(then.equals(now), `${screen} at ${size} is drawn differently`);
      });
    }
  }
});
