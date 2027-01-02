import { h, isInSight, part, redraw } from "./dom.ts";
import { act } from "./server.ts";
import { time } from "./things.ts";
import type { Cleaning, State } from "./types.ts";

function list({ done, read }: Cleaning): HTMLElement {
  if (!done) return h("p", {}, read ? "What was cleaned cannot be read now." : "VEGA reads what was cleaned.");
  if (!done.length) return h("p", {}, "Nothing was cleaned yet.");
  return h("ul", {}, ...done.map(({ task, what, at }) => h("li", {}, `${task}: ${what} `, h("small", {}, time(at)))));
}

let wasShown = false;

function readWhenShown(): void {
  const fold = part<HTMLDetailsElement>("earlier-cleaned");
  const isShown = fold.open && isInSight(fold);
  if (isShown && !wasShown) void askToRead();
  wasShown = isShown;
}

async function askToRead(): Promise<void> {
  const refused = await act({ op: "cleaned" });
  if (refused) wasShown = false;
}

part("earlier-cleaned").addEventListener("toggle", readWhenShown);

export function drawCleaned({ cleaning }: State): void {
  readWhenShown();
  redraw(part("cleaned-list"), [cleaning.done, cleaning.read], () => [list(cleaning)]);
}

export function openCleaned(): void {
  const place = part<HTMLDetailsElement>("earlier-cleaned");
  place.open = true;
  place.querySelector("summary")?.focus({ preventScroll: true });
  place.scrollIntoView({ block: "nearest" });
}
