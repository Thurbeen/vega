import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import path from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { until } from "./store.mjs";

const { chromium } = createRequire(new URL("../../crates/vega/page/package.json", import.meta.url))("playwright-core");

export const SIZE = { width: 1536, height: 744 };
const SCALE = 1.25;
const BAND = { width: 1920, height: 150 };
const FRAMES_IN_ONE_PROCESS = ["--disable-site-isolation-trials"];
const STEPS = 26;
const STEP = 18;
const KEY = 62;
const STANDS_STILL_FOR = 200;
const POINTER = "M0 0v25l6.4-5.8 4.3 9.8 4.4-1.9-4.3-9.6 8.7-.6z";

export class Screen {
  #shots;
  tooLong = [];
  #at = { x: SIZE.width * 0.7, y: SIZE.height * 0.62 };

  constructor(shots) {
    this.#shots = shots;
  }

  get isRecording() {
    return !!this.#shots;
  }

  async open() {
    this.browser = await chromium.launch({ executablePath: process.env.CHROME_BIN ?? "/usr/bin/chromium", args: ["--no-sandbox", "--hide-scrollbars", ...FRAMES_IN_ONE_PROCESS] });
    this.page = await this.browser.newPage({ viewport: SIZE, deviceScaleFactor: SCALE, colorScheme: "dark", reducedMotion: "no-preference", locale: "en-GB" });
    this.page.setDefaultTimeout(8000);
    this.cdp = await this.page.context().newCDPSession(this.page);
  }

  async show(address) {
    await this.page.goto(address);
    await this.page.waitForFunction(() => document.body.dataset.mode);
    await this.page.evaluate((shape) => {
      const pointer = document.createElementNS("http://www.w3.org/2000/svg", "svg");
      pointer.id = "film-pointer";
      pointer.setAttribute("viewBox", "-1 -1 22 32");
      Object.assign(pointer.style, { position: "fixed", left: "0", top: "0", width: "22px", height: "32px", zIndex: "2147483647", pointerEvents: "none", visibility: "hidden" });
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      for (const [name, value] of Object.entries({ d: shape, fill: "#fff", stroke: "#000", "stroke-width": "1.4" })) path.setAttribute(name, value);
      pointer.append(path);
      document.documentElement.append(pointer);
    }, POINTER);
  }

  async #moveTo(x, y) {
    this.#at = { x, y };
    await this.page.mouse.move(x, y);
    await this.page.evaluate(([x, y]) => Object.assign(document.getElementById("film-pointer").style, { visibility: "visible", transform: `translate(${x}px, ${y}px)` }), [x, y]);
  }

  async #standsStill(target) {
    await target.waitFor();
    let last = "";
    return until("a place to press that stands still in the window", async () => {
      const box = await target.boundingBox();
      const now = JSON.stringify(box);
      const isAtRest = now === last;
      last = now;
      if (box && isAtRest && box.y >= 0 && box.y + box.height <= SIZE.height) return box;
      await pause(STANDS_STILL_FOR);
      return null;
    });
  }

  async glide(target) {
    const { x, y, width, height } = await this.#standsStill(target);
    const [from, to] = [this.#at, { x: x + Math.min(width / 2, 180), y: y + height / 2 }];
    for (let step = 1; step <= STEPS; step += 1) {
      const eased = (1 - Math.cos((Math.PI * step) / STEPS)) / 2;
      await this.#moveTo(from.x + (to.x - from.x) * eased, from.y + (to.y - from.y) * eased);
      if (this.isRecording) await pause(STEP);
    }
  }

  async press(target) {
    await this.glide(target);
    await this.page.mouse.down();
    await this.page.mouse.up();
  }

  async type(words) {
    await this.page.keyboard.type(words, { delay: this.isRecording ? KEY : 0 });
  }

  async rest(seconds) {
    if (this.isRecording) await pause(seconds * 1000);
  }

  async shoot({ name, seconds }, act) {
    if (!this.isRecording) return act();
    const folder = path.join(this.#shots, name);
    mkdirSync(folder, { recursive: true });
    const frames = [];
    const keep = ({ data, metadata, sessionId }) => {
      const file = `${String(frames.length).padStart(5, "0")}.jpg`;
      writeFileSync(path.join(folder, file), Buffer.from(data, "base64"));
      frames.push({ file, at: metadata.timestamp });
      void this.cdp.send("Page.screencastFrameAck", { sessionId });
    };
    this.cdp.on("Page.screencastFrame", keep);
    const began = Date.now();
    await this.cdp.send("Page.startScreencast", { format: "jpeg", quality: 96, everyNthFrame: 1 });
    await act();
    const left = seconds * 1000 - (Date.now() - began);
    if (left < 0) this.tooLong.push(`the shot ${name} needs ${Math.ceil(-left)} ms more than its ${seconds} s`);
    else await pause(left);
    await this.cdp.send("Page.stopScreencast");
    this.cdp.off("Page.screencastFrame", keep);
    const start = began / 1000;
    const lasts = frames.map(({ at }, index) => (frames[index + 1]?.at ?? start + seconds) - (index ? at : Math.min(at, start)));
    const lines = frames.flatMap(({ file }, index) => [`file '${name}/${file}'`, `duration ${Math.max(lasts[index], 0.001).toFixed(4)}`]);
    writeFileSync(path.join(this.#shots, `${name}.txt`), `ffconcat version 1.0\n${lines.join("\n")}\nfile '${name}/${frames.at(-1).file}'\n`);
  }

  async draw(what, words, address) {
    const page = await this.browser.newPage({ viewport: what === "caption" ? BAND : { width: 1920, height: 930 } });
    await page.goto(address);
    await page.evaluate(([what, words]) => {
      document.body.dataset.draws = what;
      document.getElementById(what === "caption" ? "caption" : "version").textContent = words;
    }, [what, words]);
    return { page, picture: (file) => page.screenshot({ path: path.join(this.#shots, file) }) };
  }

  async close() {
    await this.browser?.close();
  }
}
