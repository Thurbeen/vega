import { markMoved } from "./cards.ts";
import { part } from "./dom.ts";

const isOnPhone = matchMedia("(pointer: coarse) and (max-width: 640px), (pointer: coarse) and (max-height: 500px)");
const DELIBERATE = 24;
const END = 8;
const LEFT_TO_READ = 120;
const JUMP_LANDS_WITHIN = 1000;
const BARS = "#page > .over, #page > .about:not(.asks), #done, #line";

interface Scrolled {
  vega: "scrolled";
  top: number;
  below: number;
}

let place: unknown = null;
let at = 0;
let gone = 0;
let jumpedAt = -Infinity;
let shown = "";

const bars = () => [...document.querySelectorAll<HTMLElement>(BARS)];

function setAside(isAside: boolean): void {
  gone = 0;
  if (document.body.hasAttribute("data-reading") === isAside) return;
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

function read(where: unknown, top: number, below: number): void {
  const by = top - (where === place ? at : 0);
  place = where;
  at = top;
  if (!isOnPhone.matches || performance.now() - jumpedAt < JUMP_LANDS_WITHIN) return;
  gone = Math.sign(by) === Math.sign(gone) ? gone + by : by;
  if (below <= END || gone <= -DELIBERATE) return setAside(false);
  const inTheWay = bars();
  const room = inTheWay.reduce((sum, bar) => sum + bar.offsetHeight, 0);
  const isInUse = inTheWay.some((bar) => bar.contains(document.activeElement) && bar.querySelector("input, textarea") === document.activeElement);
  if (gone >= DELIBERATE && below > room + LEFT_TO_READ && !isInUse) setAside(true);
}

function isScrolled(data: unknown): data is Scrolled {
  const { vega, top, below } = (data ?? {}) as Partial<Scrolled>;
  return vega === "scrolled" && Number.isFinite(top) && Number.isFinite(below);
}

export function followReading(): void {
  document.addEventListener("scroll", ({ target }) => {
    if (!(target instanceof Element) || !target.matches("#document, #calls > .call")) return;
    read(target, target.scrollTop, target.scrollHeight - target.clientHeight - target.scrollTop);
  }, { capture: true, passive: true });
  addEventListener("message", ({ data, source }) => {
    const frame = part("page").querySelector("iframe");
    if (source && source === frame?.contentWindow && isScrolled(data)) read(frame, data.top, data.below);
  });
}
