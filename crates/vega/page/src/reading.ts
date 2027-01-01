import { markMoved } from "./cards.ts";
import { part } from "./dom.ts";

const isOnPhone = matchMedia("(pointer: coarse) and (max-width: 640px), (pointer: coarse) and (max-height: 500px)");
const DELIBERATE = 24;
const END = 8;
const LEFT_TO_READ = 120;
const JUMP_LANDS_WITHIN = 1000;
const LEAVES_AGAIN_AFTER = 2000;
const BARS = "#page > .over, #page > .about:not(.asks, .live), #done, #line";

interface Scrolled {
  vega: "scrolled";
  by: number;
  below: number;
}

const tops = new WeakMap<Element, number>();
let gone = 0;
let jumpedAt = -Infinity;
let backSince = -Infinity;
let shown = "";

const isReading = () => document.body.hasAttribute("data-reading");
const bars = () => [...document.querySelectorAll<HTMLElement>(BARS)];

function setAside(isAside: boolean): void {
  gone = 0;
  if (isReading() === isAside) return;
  if (!isAside) backSince = performance.now();
  document.body.toggleAttribute("data-reading", isAside);
  markMoved();
}

export function bringBars(): void {
  setAside(false);
}

export function bringBarsForAJump(): void {
  jumpedAt = performance.now();
  bringBars();
}

export function bringBarsWhenChanged(...now: unknown[]): void {
  const next = JSON.stringify(now);
  if (next !== shown) bringBars();
  shown = next;
}

function read(by: number, below: number): void {
  const now = performance.now();
  if (!isOnPhone.matches || now - jumpedAt < JUMP_LANDS_WITHIN) return;
  gone = Math.sign(by) === Math.sign(gone) ? gone + by : by;
  if (below <= END || gone <= -DELIBERATE) return setAside(false);
  const inTheWay = bars();
  const room = inTheWay.reduce((sum, bar) => sum + bar.offsetHeight, 0);
  const isInUse = inTheWay.some((bar) => bar.contains(document.activeElement) && bar.querySelector("input, textarea") === document.activeElement);
  if (gone >= DELIBERATE && below > room + LEFT_TO_READ && !isInUse && now - backSince >= LEAVES_AGAIN_AFTER) setAside(true);
}

function isScrolled(data: unknown): data is Scrolled {
  const { vega, by, below } = (data ?? {}) as Partial<Scrolled>;
  return vega === "scrolled" && Number.isFinite(by) && Number.isFinite(below);
}

export function followReading(): void {
  document.addEventListener("scroll", ({ target }) => {
    if (!(target instanceof Element) || !target.matches("#document, #calls > .call")) return;
    const wasReading = isReading();
    const by = target.scrollTop - (tops.get(target) ?? 0);
    const below = target.scrollHeight - target.clientHeight - target.scrollTop;
    tops.set(target, target.scrollTop);
    if (by) read(by, below);
    if (wasReading && !isReading() && below <= END) target.scrollTop = target.scrollHeight;
  }, { capture: true, passive: true });
  addEventListener("message", ({ data, source }) => {
    const frame = part("page").querySelector<HTMLIFrameElement>("iframe[data-copy]");
    if (source && source === frame?.contentWindow && isScrolled(data)) read(data.by, data.below);
  });
}
