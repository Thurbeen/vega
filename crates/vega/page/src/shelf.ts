import { button, h, type Kept, keepEach, part } from "./dom.ts";
import { play } from "./motion.ts";
import { inWords, type Shell, type Thing, thingOf, tile, wentWell } from "./things.ts";
import type { State } from "./types.ts";

const AT_MOST = 4;
const TIME_TO_SEE = 7000;

const known = new Set<string>();
let isFirst = true;
let ticking = "";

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
  const things = state.finished.filter(wentWell).map((one) => thingOf(one, state));
  const isNew = (thing: Thing) => !isFirst && !known.has(nameOf(thing));
  const landing = new Set(things.filter(isNew).map(nameOf));
  noticeNewTrifles(things, shell.redraw);
  isFirst = false;
  const made = things.filter((thing) => !thing.opened && !isTrivial(thing)).sort((a, b) => Number(b.marked) - Number(a.marked));
  const more = made.length - AT_MOST;
  const trifle = things.find((thing) => nameOf(thing) === ticking);
  const items: Kept[] = made.slice(0, AT_MOST).map((thing) => [[inWords(thing), thing.look, thing.marked, thing.at], () => tile(thing, true, shell)]);
  if (more > 0) items.push([more, () => button("link", showEarlier, `and ${more} more`)]);
  if (trifle) items.push([nameOf(trifle), () => tick(trifle)]);
  keepEach(place, items);
  place.hidden = !items.length;
  made.slice(0, AT_MOST).forEach((thing, at) => {
    const landed = place.children[at];
    if (!landing.has(nameOf(thing)) || !(landed instanceof HTMLElement)) return;
    play(landed, "land");
    const shown = landed.querySelector<HTMLElement>(".picture");
    if (shown) play(shown, "lit");
  });
}
