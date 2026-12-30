import { button, h, isInSight, type Kept, keepEach, part } from "./dom.ts";
import { play } from "./motion.ts";
import { inWords, type Shell, type Thing, thingOf, tile, wentWell } from "./things.ts";
import type { State } from "./types.ts";

const AT_MOST = 4;
const TIME_TO_SEE = 7000;

const known = new Set<string>();
const landed = new Set<string>();
let ticking = "";
const tiles = new Map<string, Element>();

export function tileOf(request: string): Element | undefined {
  return tiles.get(request);
}

function nameOf({ request, at }: Thing): string {
  return `${request}\n${at}`;
}

function isTrivial({ look, marked }: Thing): boolean {
  return !look && !marked;
}

function noticeNewTrifles(things: Thing[], again: () => void): void {
  const fresh = things.find((thing) => isTrivial(thing) && thing.at > performance.timeOrigin && !known.has(nameOf(thing)));
  for (const thing of things) known.add(nameOf(thing));
  if (!fresh) return;
  const mine = (ticking = nameOf(fresh));
  setTimeout(() => {
    if (ticking !== mine) return;
    ticking = "";
    again();
  }, TIME_TO_SEE);
}

function tick(trifle: Thing): HTMLElement {
  return h("span", { class: "trifle", role: "status" }, h("i", { class: "spark" }), h("span", {}, `${trifle.title}: ${trifle.ended}`));
}

export function drawShelf(state: State, shell: Shell & { redraw(): void }, showEarlier: () => void): void {
  const place = part("shelf");
  const things = state.finished.map((one) => thingOf(one, state));
  const well = things.filter(wentWell);
  noticeNewTrifles(well, shell.redraw);
  const made = things.filter((thing) => !thing.opened && thing.isMade).sort((a, b) => Number(b.marked) - Number(a.marked));
  const more = made.length - AT_MOST;
  const trifle = well.find((thing) => nameOf(thing) === ticking);
  const items: Kept[] = made.slice(0, AT_MOST).map((thing) => [[inWords(thing), thing.look, thing.marked, thing.at], () => tile(thing, true, shell)]);
  if (more > 0) items.push([more, () => button("link", showEarlier, `and ${more} more`)]);
  if (trifle) items.push([nameOf(trifle), () => tick(trifle)]);
  keepEach(place, items);
  place.hidden = !items.length;
  tiles.clear();
  if (!isInSight(place)) return;
  made.slice(0, AT_MOST).forEach((thing, at) => {
    const tile = place.children[at];
    if (tile) tiles.set(thing.request, tile);
    land(thing, tile);
  });
}

function land(thing: Thing, on: Element | undefined): void {
  if (thing.at <= performance.timeOrigin || landed.has(nameOf(thing)) || !(on instanceof HTMLElement)) return;
  landed.add(nameOf(thing));
  play(on, "land");
  const shown = on.querySelector<HTMLElement>(".picture");
  if (shown) play(shown, "lit");
}
