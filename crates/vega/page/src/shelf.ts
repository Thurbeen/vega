import { button, h, part, redraw } from "./dom.ts";
import { inWords, type Shell, type Thing, thingOf, tile, wentWell } from "./things.ts";
import type { State } from "./types.ts";

const AT_MOST = 4;
const TIME_TO_SEE = 7000;

let known: Set<string> | null = null;
let ticking = "";

function nameOf({ request, at }: Thing): string {
  return `${request}\n${at}`;
}

function isTrivial({ look, limits }: Thing): boolean {
  return !look && !limits.length;
}

function noticeNewTrifles(things: Thing[], state: State, again: () => void): void {
  if (state.agent === "starting") return;
  const seen = known;
  known = new Set(things.map(nameOf));
  const fresh = seen && things.find((thing) => isTrivial(thing) && !seen.has(nameOf(thing)));
  if (!fresh) return;
  const mine = (ticking = nameOf(fresh));
  setTimeout(() => {
    if (ticking !== mine) return;
    ticking = "";
    again();
  }, TIME_TO_SEE);
}

export function drawShelf(state: State, shell: Shell & { redraw(): void }, showEarlier: () => void): void {
  const place = part("shelf");
  const things = state.finished.filter(wentWell).map((one) => thingOf(one, state));
  noticeNewTrifles(things, state, shell.redraw);
  const made = things.filter((thing) => !thing.opened && !isTrivial(thing)).sort((a, b) => Number(b.limits.length > 0) - Number(a.limits.length > 0));
  const shown = made.slice(0, AT_MOST);
  const more = made.length - shown.length;
  const trifle = shown.length ? undefined : things.find((thing) => nameOf(thing) === ticking);
  redraw(place, [shown.map((thing) => [inWords(thing), thing.look]), more, trifle && nameOf(trifle)], () => [
    ...shown.map((thing) => tile(thing, true, shell)),
    more > 0 && button("link", showEarlier, `and ${more} more`),
    trifle && h("span", { class: "trifle", role: "status" }, h("i", { class: "star" }), `${trifle.title}: ${trifle.ended}`),
  ]);
  place.hidden = !shown.length && !trifle;
}
