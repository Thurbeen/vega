import { draw } from "./blocks.ts";
import { button, CLOSE, h, type Child, part, redraw } from "./dom.ts";
import { sentFiles } from "./files.ts";
import { linked } from "./links.ts";
import { outside, pageButton, picture, type Shell, type Thing, thingOf, tile, time, wentWell } from "./things.ts";
import type { Entry, State } from "./types.ts";

const FEW = 5;
const REPLY = "→ ";

part("earlier-close").textContent = CLOSE;

function told(who: string, ...inside: Child[]): HTMLElement {
  return h("li", { "data-who": who }, ...inside);
}

function asked(text: string): HTMLElement[] {
  return text.split("\n").map((line) => (line.startsWith(REPLY) ? told("you", ...linked(line.slice(REPLY.length))) : told("vega", ...linked(line))));
}

function said(entry: Entry): HTMLElement[] {
  if (entry.who === "answer") return asked(entry.text);
  const files = entry.files?.length ? [sentFiles(entry.files)] : [];
  const words = entry.blocks?.length ? draw(entry.blocks, {}) : linked(entry.text);
  return [told(entry.who, entry.who === "error" && h("b", {}, "Error. "), ...words, ...files)];
}

function line(thing: Thing, shell: Shell): HTMLElement {
  const words = h("span", {}, `${thing.title}: ${thing.ended}`);
  return button("past-line", () => shell.show({ what: "thing", request: thing.request }), words, thing.at > 0 && h("small", {}, time(thing.at)));
}

function fold(title: string, lines: Child[], kind = ""): Child {
  return lines.length > 0 && h("details", { class: kind }, h("summary", {}, title), ...lines);
}

export function isFinishedWorkInView(): boolean {
  return !part("earlier-work").querySelector("details.finished:not([open])");
}

function openLines(place: HTMLElement): HTMLDetailsElement[] {
  return [...place.querySelectorAll<HTMLDetailsElement>("details[open]")];
}

function nameOf(line: HTMLDetailsElement): string {
  return line.querySelector("summary")?.textContent?.replace(/\d+/g, "") ?? "";
}

function redrawLines(place: HTMLElement, key: unknown, lines: () => Child[]): void {
  const wereOpen = new Set(openLines(place).map(nameOf));
  if (!redraw(place, key, lines)) return;
  for (const line of place.querySelectorAll("details")) line.open = wereOpen.has(nameOf(line));
}

function work(things: Thing[], isFolded: boolean, shell: Shell): Child[] {
  const made = things.filter((thing) => thing.isMade);
  const failed = made.filter((thing) => !wentWell(thing)).map((thing) => line(thing, shell));
  const lines = things.filter((thing) => !thing.isMade).map((thing) => line(thing, shell));
  const all = [
    made.length > 0 && h("div", { class: "tiles" }, ...made.map((thing) => tile(thing, false, shell))),
    ...failed,
    ...(lines.length > FEW ? [fold("Nothing to look at", lines)] : lines),
  ];
  return isFolded ? [fold(`${things.length} finished`, things.length ? all : [], "finished")] : all;
}

function isAtEnd(place: HTMLElement): boolean {
  return place.scrollTop + place.clientHeight >= place.scrollHeight - 2;
}

export function drawEarlier(state: State, isOpen: boolean, shell: Shell): void {
  const place = part("earlier");
  const staysAtEnd = isOpen && (place.hidden || isAtEnd(place));
  place.hidden = !isOpen;
  if (!isOpen) return;
  const things = state.finished.map((one) => thingOf(one, state));
  const isSaid = state.log.length > 0;
  redrawLines(part("earlier-work"), [things, isSaid], () => (things.length || isSaid ? work(things, isSaid, shell) : [h("p", { class: "dim" }, "Nothing is finished yet.")]));
  redraw(part("earlier-words"), state.log, () => state.log.flatMap(said));
  part("earlier-words").hidden = !isSaid;
  if (staysAtEnd) place.scrollTop = place.scrollHeight;
}

function mainButton({ look }: Thing, shell: Shell): Child {
  if (!look) return false;
  if (look.kind === "release") return outside("main", look.href, "Open the release");
  if (look.kind === "change") return outside("main", look.href, "Open the change");
  const [link] = look.artifact.links;
  if (!look.artifact.live && look.artifact.copies.at(-1)?.picture) return pageButton("main", look.artifact, "Open the picture", shell);
  return look.artifact.copies.length || look.artifact.live || !link ? pageButton("main", look.artifact, "Open the page", shell) : outside("main", link, "Open the page");
}

function list(title: string, lines: string[]): Child {
  return fold(`${title} · ${lines.length}`, lines.length ? [h("ul", {}, ...lines.map((words) => h("li", {}, ...linked(words))))] : []);
}

function sheet(thing: Thing, shell: Shell): Child[] {
  const workers = thing.tasks.length > 1 ? `${thing.tasks.length} workers, one request` : "1 worker";
  const links = [
    ...thing.others.pages.map((page) => pageButton("link", page, page.title, shell)),
    ...thing.others.changes.map((change) => outside("link", change, "Its change")),
  ];
  return [
    h("div", { class: "head" }, h("b", {}, ...linked(thing.title)), button("link", shell.close, CLOSE)),
    thing.look && h("div", { class: "big" }, picture({ ...thing, marked: false }, true)),
    ...thing.limits.map((limit) => h("p", { class: "limit" }, h("b", {}, "Limit. "), ...linked(limit))),
    ...thing.results.map((result) => h("p", {}, ...linked(result))),
    mainButton(thing, shell),
    links.length > 0 && h("div", { class: "links" }, ...links),
    h("small", {}, [thing.ended, thing.at > 0 && time(thing.at), workers].filter(Boolean).join(" · ")),
    list("Evidence", thing.evidence),
    list("Not checked", thing.unchecked),
  ];
}

export function drawThing(state: State, request: string | null, shell: Shell): void {
  const place = part("thing");
  const one = state.finished.find((one) => one.request === request);
  place.hidden = !one;
  if (!one) return void redraw(place, null, () => []);
  const thing = { ...thingOf(one, state), opened: true, marked: false };
  redrawLines(place, thing, () => sheet(thing, shell));
}
