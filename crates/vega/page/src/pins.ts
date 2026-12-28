import { button, h, part } from "./dom.ts";
import { finder } from "./passage.ts";
import type { Thread } from "./types.ts";

const STANDS_BESIDE = "p, li, h1, h2, h3, h4, blockquote, .dec";

let drawnFor = "";
let pins: HTMLElement[] = [];
let gone = new Set<string>();

export function numberOf(id: string): string {
  return id.replace(/^t-/, "");
}

function holderIn(block: HTMLElement): HTMLElement {
  const place = block instanceof HTMLTableRowElement ? (block.cells[block.cells.length - 1] ?? block) : block;
  const before = place.querySelector<HTMLElement>(":scope > .pins");
  if (before) return before;
  const holder = h("span", { class: `pins${block.matches(STANDS_BESIDE) ? "" : " inside"}` });
  place.classList.add("pinned");
  place.append(holder);
  return holder;
}

function pinOf({ id, state }: Thread, open: (id: string) => void): HTMLElement {
  const pin = button(`pin ${state}`, () => open(id), state === "settled" ? "✓" : numberOf(id));
  pin.dataset.thread = id;
  pin.setAttribute("aria-label", `Comment ${id}, ${state}`);
  return pin;
}

export function drawPins(version: string, threads: Thread[], cardAbout: (quote: string) => HTMLElement | null, open: (id: string) => void): Set<string> {
  const wanted = threads.filter((one) => one.quote);
  const key = JSON.stringify([version, wanted.map(({ id, quote, state }) => [id, quote, state])]);
  if (key === drawnFor && pins.every((pin) => pin.isConnected)) return gone;
  const held = document.activeElement?.closest<HTMLElement>(".pin")?.dataset.thread;
  drawnFor = key;
  part("document").querySelectorAll(".pins").forEach((holder) => holder.remove());
  pins = [];
  gone = new Set();
  const blockWith = finder();
  for (const thread of wanted) {
    const block = cardAbout(thread.quote) ?? blockWith(thread.quote);
    if (!block) {
      gone.add(thread.id);
      continue;
    }
    const pin = pinOf(thread, open);
    holderIn(block).append(pin);
    pins.push(pin);
  }
  pins.find((pin) => held && pin.dataset.thread === held)?.focus({ preventScroll: true });
  return gone;
}
