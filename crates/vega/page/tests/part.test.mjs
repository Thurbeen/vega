import assert from "node:assert/strict";
import { test } from "node:test";
import { isInPart } from "./part.mjs";

test("the parts together hold every test, and no test is in two", () => {
  for (const parts of [1, 2, 3, 4]) {
    for (let nth = 0; nth < 50; nth += 1) {
      const holders = Array.from({ length: parts }, (_, at) => at + 1).filter((part) => isInPart(nth, part, parts));
      assert.equal(holders.length, 1, `test ${nth} of ${parts} parts is in ${holders}`);
    }
  }
});
