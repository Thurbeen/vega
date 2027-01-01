import { draw, words } from "./blocks.ts";
import { button, h, type Child, part, redraw } from "./dom.ts";
import { sentFiles } from "./files.ts";
import { linked } from "./links.ts";
import { outside, pageButton, picture, type Shell, type Thing, thingOf, tile, time, wentWell } from "./things.ts";
import type { Entry, State } from "./types.ts";

const ONE_LINE = 120;
const FEW = 5;

function firstLine(entry: Entry): string {
  const [first] = entry.blocks ?? [];
  const said = first && "spans" in first ? words(first.spans) : (entry.text.trim().split("\n")[0] ?? "");
  return said.length > ONE_LINE ? `${said.slice(0, ONE_LINE - 1)}…` : said;
}

function whole(entry: Entry): Node[] {
  return entry.blocks?.length ? draw(entry.blocks, {}) : [h("p", {}, ...linked(entry.text))];
}

function said(entry: Entry): HTMLElement {
  const line = firstLine(entry);
  const isWhole = line === entry.text.trim();
  const files = entry.files?.length ? [sentFiles(entry.files)] : [];
  return h("li", { "data-who": entry.who }, ...(isWhole ? linked(line) : [h("details", {}, h("summary", {}, line), ...whole(entry))]), ...files);
}

function line(thing: Thing, shell: Shell): HTMLElement {
  const words = h("span", {}, `${thing.title}: ${thing.ended}`);
  return button("past-line", () => shell.show({ what: "thing", request: thing.request }), words, thing.at > 0 && h("small", {}, time(thing.at)));
}

function fold(title: string, lines: Child[]): Child {
  return lines.length > 0 && h("details", {}, h("summary", {}, title), ...lines);
}

function openLines(place: HTMLElement): HTMLDetailsElement[] {
  return [...place.querySelectorAll<HTMLDetailsElement>("details[open]")];
}

function nameOf(line: HTMLDetailsElement): string {
  return line.querySelector("summary")?.firstChild?.textContent ?? "";
}

function redrawLines(place: HTMLElement, key: unknown, lines: () => Child[]): void {
  const wereOpen = new Set(openLines(place).map(nameOf));
  if (!redraw(place, key, lines)) return;
  for (const line of place.querySelectorAll("details")) line.open = wereOpen.has(nameOf(line));
}

function work(things: Thing[], shell: Shell): Child[] {
  if (!things.length) return [h("p", { class: "dim" }, "Nothing is finished yet.")];
  const made = things.filter((thing) => thing.isMade);
  const failed = made.filter((thing) => !wentWell(thing)).map((thing) => line(thing, shell));
  const lines = things.filter((thing) => !thing.isMade).map((thing) => line(thing, shell));
  return [
    made.length > 0 && h("div", { class: "tiles" }, ...made.map((thing) => tile(thing, false, shell))),
    ...failed,
    ...(lines.length > FEW ? [fold("Nothing to look at", lines)] : lines),
  ];
}

export function drawEarlier(state: State, isOpen: boolean, shell: Shell): void {
  part("earlier").hidden = !isOpen;
  if (!isOpen) return;
  const things = state.finished.map((one) => thingOf(one, state));
  redrawLines(part("earlier-work"), things, () => work(things, shell));
  redrawLines(part("earlier-words"), state.log, () => state.log.map(said).reverse());
  part("earlier-said").hidden = !state.log.length;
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
    h("div", { class: "head" }, h("b", {}, ...linked(thing.title)), button("link", shell.close, "Close · Esc")),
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
