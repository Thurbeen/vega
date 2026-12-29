import { draw, words } from "./blocks.ts";
import { button, h, type Child, part, redraw } from "./dom.ts";
import type { Entry, Finished, Open, State } from "./types.ts";

const ONE_LINE = 120;

interface Shell {
  show(open: Open): void;
  close(): void;
}

function firstLine(entry: Entry): string {
  const [first] = entry.blocks ?? [];
  const said = first && "spans" in first ? words(first.spans) : (entry.text.trim().split("\n")[0] ?? "");
  return said.length > ONE_LINE ? `${said.slice(0, ONE_LINE - 1)}…` : said;
}

function whole(entry: Entry): Node[] {
  return entry.blocks?.length ? draw(entry.blocks, {}) : [h("p", {}, entry.text)];
}

function said(entry: Entry): HTMLElement {
  const line = firstLine(entry);
  const isWhole = line === entry.text.trim();
  return h("li", { "data-who": entry.who }, isWhole ? line : h("details", {}, h("summary", {}, line), ...whole(entry)));
}

function titled(request: string): string {
  return request.charAt(0).toUpperCase() + request.slice(1);
}

function time(at: number): string {
  const when = new Date(at);
  const isToday = when.toDateString() === new Date().toDateString();
  return isToday
    ? when.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : when.toLocaleDateString([], { day: "numeric", month: "short" });
}

function links(one: Finished, state: State, shell: Shell): Child[] {
  const pages = state.artifacts.filter((artifact) => one.tasks.includes(artifact.task));
  return [
    ...pages.map(({ task, id, title }) => button("link", () => shell.show({ what: "artifact", task, id }), title)),
    ...one.changes.map((href) => h("a", { class: "link", href, target: "_blank", rel: "noreferrer noopener" }, "Its change")),
  ];
}

function finished(one: Finished, state: State, shell: Shell): HTMLElement {
  return h(
    "details",
    { class: "finished" },
    h("summary", {}, h("span", {}, `${titled(one.request)}: ${one.ended}`), one.at > 0 && h("small", {}, time(one.at))),
    ...one.results.map((result) => h("p", {}, result)),
    h("div", { class: "links" }, ...links(one, state, shell)),
  );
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

export function drawEarlier(state: State, isOpen: boolean, shell: Shell): void {
  const place = part("earlier");
  place.hidden = !isOpen;
  if (!isOpen) return;
  redrawLines(part("earlier-work"), [state.finished, state.artifacts], () =>
    state.finished.length ? state.finished.map((one) => finished(one, state, shell)) : [h("p", { class: "dim" }, "Nothing is finished yet.")],
  );
  redrawLines(part("earlier-words"), state.log, () => state.log.map(said).reverse());
  part("earlier-said").hidden = !state.log.length;
}
