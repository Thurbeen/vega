import assert from "node:assert/strict";
import { describe, test } from "node:test";
import { member, permission, stuck, vega } from "./support.mjs";

const PHONES = [[360, 740], [390, 844]];
const DESK = [1440, 900];
const TOUCH_TARGET = 44;
const WIDEST_CARD = 560;
const TALLEST_CODE = 180;
const SETTINGS = "/home/person/accounts/a-second-account/.claude.json";
const FOLDERS = ["/home/person/work/harbour-ledger/services/export-queue", "/home/person/work/harbour-ledger/packages/shared-invoice-templates"];
const trust = { agent: "Claude Code", name: "export-queue and shared-invoice-templates", folders: FOLDERS, settings: SETTINGS, grant: "settings\nkey", isGiven: false, hasSession: true };
const asksForTrust = { workers: [member("docs", "you")], ended: [stuck("docs", { outcome: "trust", summary: "", trust })] };

async function opened(t, state, [width, height], isTouch) {
  const how = { viewport: { width, height }, ...(isTouch ? { hasTouch: true, isMobile: true } : {}) };
  const window = await vega(t, state, { how });
  await window.page.locator("#calls .call .code").waitFor();
  await window.settled();
  return window;
}

const seen = (page) => page.evaluate(() => {
  const plain = ({ left, top, right, bottom, width, height }) => ({ left, top, right, bottom, width, height });
  const card = document.querySelector("#calls .call");
  const code = card.querySelector(".code");
  const letters = [];
  const walker = document.createTreeWalker(code, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    for (let at = 0; at < node.length; at += 1) {
      const one = document.createRange();
      one.setStart(node, at);
      one.setEnd(node, at + 1);
      letters.push({ letter: node.data[at], top: one.getBoundingClientRect().top });
    }
  }
  const inked = letters.map((one, at) => ({ ...one, at })).filter(({ letter }) => letter.trim());
  const lineStarts = inked.filter((one, nth) => nth > 0 && one.top > inked[nth - 1].top + 1).map(({ at }) => letters.slice(Math.max(0, at - 12), at + 1).map(({ letter }) => letter).join(""));
  const choices = [...card.querySelectorAll(".choice")].map((one) => {
    const box = one.getBoundingClientRect();
    return { ...plain(box), says: one.querySelector("b").innerText, then: one.querySelector("small")?.innerText ?? "", isOnTop: one.contains(document.elementFromPoint(box.left + box.width / 2, box.top + box.height / 2)) };
  });
  return {
    kind: card.dataset.kind, card: plain(card.getBoundingClientRect()), code: plain(code.getBoundingClientRect()), words: card.innerText, lineStarts, choices,
    sideways: [document.documentElement, card, code].filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.className || one.tagName),
    codeLimit: getComputedStyle(code).maxHeight, codeScrolls: code.scrollHeight > code.clientHeight + 1, window: { width: innerWidth, height: innerHeight },
  };
});

const isInside = (inner, outer) => inner.left >= outer.left - 1 && inner.top >= outer.top - 1 && inner.right <= outer.right + 1 && inner.bottom <= outer.bottom + 1;

describe("the card that asks whether to trust a folder", { concurrency: 2 }, () => {
  for (const phone of PHONES) {
    test(`at ${phone[0]} pixels two long paths break only after a slash, and nothing scrolls sideways`, async (t) => {
      const { page } = await opened(t, asksForTrust, phone, true);
      const now = await seen(page);
      assert.deepEqual(now.sideways, []);
      for (const folder of FOLDERS) assert.ok(now.words.includes(folder), `${folder} is whole`);
      assert.ok(now.lineStarts.length >= 2, "the paths are longer than a line");
      assert.deepEqual(now.lineStarts.filter((start) => !/[/\s].$/s.test(start)), [], "a line starts inside a part of a path");
    });

    test(`at ${phone[0]} pixels the card says what Trust it does, and every choice is a whole target in view`, async (t) => {
      const { page, told } = await opened(t, asksForTrust, phone, true);
      const now = await seen(page);
      assert.ok(now.words.includes(`Trust it saves this for good in ${SETTINGS}`), now.words);
      assert.ok(isInside(now.code, now.card), "what it does is on the card without scrolling");
      assert.deepEqual(now.choices.map(({ says }) => says), ["Trust it", "Open its session", "Ask VEGA what to do", "Set it aside"]);
      for (const choice of now.choices) {
        assert.ok(choice.height >= TOUCH_TARGET, `${choice.says} is ${choice.height} high`);
        assert.ok(isInside(choice, now.card) && isInside(choice, { left: 0, top: 0, right: now.window.width, bottom: now.window.height }), `${choice.says} is cut: ${JSON.stringify(choice)}`);
        assert.ok(choice.isOnTop, `something lies over ${choice.says}`);
      }
      const { left, top, width, height } = now.choices[0];
      await page.touchscreen.tap(left + width / 2, top + height / 2);
      assert.deepEqual(await told("trust"), { op: "trust", task: "docs", grant: "settings\nkey" });
    });
  }

  test("a folder that is an address stays an underlined link, and breaks only after a slash", async (t) => {
    const folders = ["https://forge.example/a-long-organisation-name/a-platform-group/one.git", "https://forge.example/acme/two.git"];
    const { page } = await opened(t, { ...asksForTrust, ended: [stuck("docs", { outcome: "trust", summary: "", trust: { ...trust, folders } })] }, PHONES[0], true);
    const links = await page.locator("#calls .call .code a").evaluateAll((all) => all.map((one) => ({ href: one.href, lines: [...one.querySelectorAll("span")].map((part) => getComputedStyle(part).textDecorationLine) })));
    assert.deepEqual(links.map(({ href }) => href), folders);
    assert.deepEqual(links.flatMap(({ lines }) => lines).filter((line) => line !== "underline"), []);
    const now = await seen(page);
    assert.deepEqual(now.sideways, []);
    assert.deepEqual(now.lineStarts.filter((start) => !/[/\s].$/s.test(start)), [], "a line starts inside a part of an address");
  });

  test("on a desk the card keeps its width, and says once that the trust lasts", async (t) => {
    const { page } = await opened(t, asksForTrust, DESK, false);
    const now = await seen(page);
    assert.equal(now.card.width, WIDEST_CARD);
    assert.deepEqual(now.sideways, []);
    assert.deepEqual(now.choices.map(({ then }) => then).slice(0, 2), ["The worker goes on.", "You answer there."]);
    assert.equal(now.words.match(/for good|lasts|Kept in/g).length, 1, now.words);
  });

  test("only this card shows its folders without a limit: a long command keeps its own scroll", async (t) => {
    const folders = Array.from({ length: 12 }, (_, n) => `/home/person/work/harbour-ledger/services/export-queue-${n}`);
    const many = { ...asksForTrust, ended: [stuck("docs", { outcome: "trust", summary: "", trust: { ...trust, folders } })] };
    const ofTrust = await seen((await opened(t, many, DESK, false)).page);
    assert.equal(ofTrust.kind, "trust");
    assert.ok(ofTrust.code.height > TALLEST_CODE && !ofTrust.codeScrolls, `the folders take ${ofTrust.code.height}`);
    const command = Array.from({ length: 30 }, (_, n) => `touch file-${n}`).join("\n");
    const ofCommand = await seen((await opened(t, { requests: [{ ...permission, detail: command }] }, DESK, false)).page);
    assert.equal(ofCommand.kind, "permission");
    assert.equal(ofCommand.codeLimit, `${TALLEST_CODE}px`);
    assert.ok(ofCommand.code.height <= TALLEST_CODE && ofCommand.codeScrolls, `the command takes ${ofCommand.code.height}`);
  });
});
