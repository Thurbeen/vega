import { drafts } from "./cards.ts";
import { button, type Child, drawing, h, part, redraw } from "./dom.ts";
import { linked } from "./links.ts";
import { type Action, act, type Deed } from "./server.ts";
import { outside, pageButton, type Shell } from "./things.ts";
import type { Mark, Open, State, Worker } from "./types.ts";

const STAR = "M8 1L9.5 6.5L15 8L9.5 9.5L8 15L6.5 9.5L1 8L6.5 6.5Z";
const DIAMOND = "M8 2L14 8L8 14L2 8Z";
const TICK = "M3 8.5L6.5 12L13 4.5";
const RING = "M8 5A3 3 0 1 0 8 11A3 3 0 1 0 8 5Z";
const SHAPES: Record<Mark, string> = { you: DIAMOND, stuck: DIAMOND, work: STAR, waits: DIAMOND, done: TICK, replaced: RING, asleep: RING };
const WORDS: Record<Mark, string> = { you: "waits for you", stuck: "stuck", work: "at work", waits: "waits", done: "done", replaced: "replaced", asleep: "asleep" };
const MOST_PRESSING_FIRST: Mark[] = ["you", "stuck", "work", "waits", "done", "replaced", "asleep"];
const IN_THE_SKY: [Mark, string, string][] = [
  ["work", "at work", "at work"],
  ["stuck", "stuck", "stuck"],
  ["you", "waits for you", "wait for you"],
  ["waits", "waits", "wait"],
];

const DEEDS: Record<Deed, { label: string; doing: string; done: string }> = {
  again: { label: "Start it again", doing: "Starting it again…", done: "Started again." },
  pause: { label: "Pause", doing: "Asking Fleet to pause it…", done: "Fleet pauses it once it can. A message or Wake resumes it." },
  wake: { label: "Wake", doing: "Waking it…", done: "Awake." },
  session: { label: "Open its session", doing: "Opening a terminal…", done: "Its session opens in a terminal of yours. Ctrl+] leaves it, and the worker goes on." },
};

const FIND = "Find a Task";
const RELEASE = /^\d+\.\d+\.\d+$/;
const APP = /^#app=(\d{1,5}\.\d{1,5}\.\d{1,5})$/.exec(location.hash)?.[1] ?? "";
const FEW = 8;

const HANDED_TO_VEGA = { label: "Start it again", doing: "Telling VEGA…", done: "VEGA looks at why, and starts a new worker if this one cannot go on." };

type Table = Shell & { redraw(): void };
type Crew = Extract<Open, { what: "crew" }>;

interface Note {
  worker: string;
  words: string;
  how: "doing" | "done" | "refused";
}

let note: Note | null = null;
const unfolded = new Set<string>();

interface Finder {
  find: HTMLElement;
  field: HTMLInputElement;
  none: HTMLElement;
  rows: HTMLElement;
  versions: HTMLElement;
}

let finder: Finder | null = null;

function sought(): string {
  return finder?.field.value.trim().toLowerCase() ?? "";
}

function isOlder(one: string, other: string): boolean {
  const figures = (version: string) => version.split(".").map(Number);
  const theirs = figures(other);
  const [mine = 0, its = 0] = figures(one).map((figure, at) => [figure, theirs[at] ?? 0]).find(([ours, yours]) => ours !== yours) ?? [];
  return mine < its;
}

function versionsOf({ version }: State): string {
  if (!APP) return `VEGA ${version}`;
  return `VEGA ${version} · app ${APP}${RELEASE.test(version) && isOlder(APP, version) ? ", older than VEGA" : ""}`;
}

function isSought({ name, title, line }: Worker): boolean {
  return [name, title, line].some((words) => words.toLowerCase().includes(sought()));
}

function isStuck({ mark, aside }: Worker): boolean {
  return mark === "stuck" && !aside;
}

export function isInFront(worker: Worker): boolean {
  return isStuck(worker) || ["you", "work", "waits"].includes(worker.mark);
}

function byPressure(one: Worker, other: Worker): number {
  return MOST_PRESSING_FIRST.indexOf(one.mark) - MOST_PRESSING_FIRST.indexOf(other.mark);
}

export function countInWords(workers: Worker[]): string {
  const front = workers.filter(isInFront);
  const counts = IN_THE_SKY.flatMap(([mark, one, several]) => {
    const n = front.filter((worker) => worker.mark === mark).length;
    return n ? [`${n} ${n === 1 ? one : several}`] : [];
  });
  return counts.join(", ") || "none runs";
}

export function needsStart(worker: Worker): boolean {
  return isStuck(worker) && !worker.lead;
}

export function markOf({ mark }: Worker): SVGSVGElement {
  return drawing(`glyph ${mark}`, SHAPES[mark]);
}

export function stateOf({ mark, waits }: Worker): string {
  return waits ? `waits for ${waits}` : WORDS[mark];
}

export function tieOf({ leader }: Worker): string {
  return leader && ` · follows ${leader}`;
}

function row(worker: Worker, crew: Crew, shell: Shell): HTMLElement {
  const made = button("worker", () => look(worker.name, crew, shell), markOf(worker), h("b", {}, worker.name), h("small", { class: worker.mark }, stateOf(worker), h("i", {}, tieOf(worker))), h("span", {}, worker.line));
  made.dataset.key = worker.name;
  return made;
}

function fold(key: string, words: string, lines: () => Child[]): HTMLElement {
  const made = h("details", { open: !!sought() || unfolded.has(key) }, h("summary", { "data-key": key }, words), ...lines());
  if (!sought()) made.addEventListener("toggle", () => (made.open ? unfolded.add(key) : unfolded.delete(key)));
  return made;
}

function request(workers: Worker[], crew: Crew, shell: Shell): HTMLElement {
  const [first] = workers;
  const front = workers.filter(isInFront);
  const back = workers.filter((worker) => !isInFront(worker));
  const rows = (some: Worker[]) => some.map((worker) => row(worker, crew, shell));
  return h(
    "div",
    { class: "request" },
    h("div", { class: "title" }, h("h3", {}, ...linked(first?.title ?? "")), h("span", { class: "marks" }, ...(front.length ? front : back).map(markOf))),
    ...rows(front),
    ...(front.length && back.length ? [fold(`request ${first?.request}`, `${back.length} finished or asleep`, () => rows(back))] : rows(back)),
  );
}

export function byRequest(workers: Worker[]): Worker[][] {
  const requests = new Map<string, Worker[]>();
  for (const worker of workers) requests.set(worker.request, [...(requests.get(worker.request) ?? []), worker]);
  return [...requests.values()];
}

function finderOf(shell: Table): Finder {
  if (finder) return finder;
  const field = h("input", {
    name: "find",
    placeholder: FIND,
    "aria-label": FIND,
    autocomplete: "off",
    input: () => shell.redraw(),
    keydown: (event) => {
      if (!(event instanceof KeyboardEvent) || event.key !== "Escape" || event.isComposing || !field.value) return;
      event.stopPropagation();
      field.value = "";
      shell.redraw();
    },
  });
  const none = h("span", { class: "dim", role: "status" });
  finder = { field, none, find: h("div", { class: "find" }, field, none), rows: h("div", { class: "rows" }), versions: h("p", { class: "versions" }) };
  return finder;
}

function list({ workers }: State, crew: Crew, shell: Shell, none: HTMLElement): Child[] {
  const requests = byRequest(workers.filter(isSought).sort(byPressure));
  const live = requests.filter((some) => some.some(isInFront));
  const rest = requests.filter((some) => !some.some(isInFront));
  const draw = (some: Worker[][]) => some.map((one) => request(one, crew, shell));
  none.textContent = requests.length || !sought() ? "" : "No Task is named so.";
  return [
    live.length ? h("div", {}, ...draw(live)) : !sought() && h("div", {}, h("span", { class: "dim" }, "Nothing runs.")),
    rest.length > 0 && fold("rest", `${rest.length} ${rest.length === 1 ? "request" : "requests"} finished or asleep`, () => draw(rest)),
  ];
}

function drawList(state: State, crew: Crew, shell: Table): boolean {
  const place = part("crew");
  const { find, field, none, rows, versions } = finderOf(shell);
  versions.textContent = versionsOf(state);
  find.hidden = state.workers.length <= FEW;
  if (find.hidden) field.value = "";
  const isOpened = redraw(place, "list", () => [h("div", { class: "head" }, h("b", {}, "Workers"), button("link", shell.close, "Close · Esc")), find, rows, versions]);
  return redraw(rows, [state.workers, sought()], () => list(state, crew, shell, none)) || isOpened;
}

function look(worker: string | null, crew: Crew, shell: Shell): void {
  note = null;
  shell.show({ what: "crew", worker });
  if (!worker && crew.worker) focusOn(crew.worker);
}

function keyOf(place: HTMLElement): string {
  return place.dataset.key ?? place.innerText;
}

function focusOn(key: string): void {
  const places = part("crew").querySelectorAll<HTMLElement>("button, a, summary");
  const again = [...places].find((one) => keyOf(one) === key && one.checkVisibility()) ?? part("crew");
  again.focus({ preventScroll: true });
}

function deedsFor({ mark, paused, hasSession, handed }: Worker): Deed[] {
  const rests: Deed[] = paused ? ["wake"] : hasSession && !["done", "stuck", "replaced"].includes(mark) ? ["pause"] : [];
  return [...(mark !== "stuck" ? rests : handed ? [] : (["again"] as const)), ...(hasSession ? (["session"] as const) : [])];
}

async function ask(shell: Table, worker: string, action: Action, doing: string, done: string, taken = () => {}): Promise<void> {
  if (note?.how === "doing") return;
  const mine: Note = { worker, words: doing, how: "doing" };
  note = mine;
  shell.redraw();
  const why = await act(action);
  if (!why) taken();
  if (note === mine) note = { worker, words: why || done, how: why ? "refused" : "done" };
  else if (why) shell.tell(`${worker}: ${why}`);
  shell.redraw();
}

function field({ name }: Worker, shell: Table): HTMLInputElement {
  const key = `crew/${name}`;
  const tell = () => {
    const text = input.value.trim();
    if (!text) return;
    const forget = () => {
      if (drafts.get(key)?.trim() === text) drafts.delete(key);
    };
    void ask(shell, name, { op: "tell", task: name, text }, "Sending…", `Sent to this worker: ${text}`, forget);
  };
  const input = h("input", {
    name: key,
    placeholder: "Ask or tell this worker something",
    "aria-label": "Ask or tell this worker something",
    autocomplete: "off",
    input: () => void drafts.set(key, input.value),
    keydown: (event) => {
      if (!(event instanceof KeyboardEvent) || event.key !== "Enter" || event.isComposing) return;
      event.preventDefault();
      tell();
    },
  });
  input.value = drafts.get(key) ?? "";
  return input;
}

function linksOf(worker: Worker, { plans, artifacts, finished }: State, shell: Shell): Child[] {
  const plan = plans.find(({ task, artifact }) => task === worker.name && artifact);
  const pages = artifacts.filter(({ task, id }) => task === worker.name && id !== plan?.artifact);
  const result = finished.find(({ tasks }) => tasks.includes(worker.name));
  return [
    plan && button("link", () => shell.show({ what: "plan", key: plan.key }), "The plan"),
    ...pages.map((page) => pageButton("link", page, page.title, shell)),
    worker.change && outside("link", worker.change, "Its change"),
    result && button("link", () => shell.show({ what: "thing", request: result.request }), "The result"),
  ].filter(Boolean);
}

function fact(title: string, words: string): Child {
  return !!words && h("div", {}, h("dt", {}, title), h("dd", {}, ...linked(words)));
}

function sheet(worker: Worker, state: State, crew: Crew, shell: Table): Child[] {
  const { name, order, additions } = worker;
  const more = additions ? `and ${additions} ${additions === 1 ? "addition" : "additions"}` : "";
  const links = linksOf(worker, state, shell);
  const acts = deedsFor(worker).map((deed) => {
    const { label, doing: now, done } = worker.broken && deed === "again" ? HANDED_TO_VEGA : DEEDS[deed];
    const made = button(deed === "again" ? "first" : "", () => void ask(shell, name, { op: "worker", task: name, deed }, now, done), label);
    made.setAttribute("aria-disabled", String(note?.how === "doing"));
    return made;
  });
  return [
    h("div", { class: "head" }, h("b", {}, markOf(worker), " ", ...linked(worker.line)), button("link", shell.close, "Close · Esc")),
    button("link", () => look(null, crew, shell), "‹ Workers"),
    h("div", { class: "about" }, ...linked([name, stateOf(worker), worker.title, worker.repository, worker.merges].filter(Boolean).join(" · "))),
    h(
      "dl",
      {},
      fact("The request", [order, more].filter(Boolean).join("\n")),
      fact("Did last", worker.last === worker.line ? "" : worker.last),
      fact("Comes next", worker.next),
      links.length > 0 && h("div", {}, h("dt", {}, "Links"), h("dd", { class: "links" }, ...links)),
    ),
    field(worker, shell),
    note && h("p", { class: `note ${note.how}`, role: "status" }, ...linked(note.words)),
    acts.length > 0 && h("div", { class: "acts" }, ...acts),
  ];
}

export function drawCrew(state: State, crew: Crew | null, shell: Table): void {
  const place = part("crew");
  place.hidden = !crew;
  if (!crew) {
    note = null;
    unfolded.clear();
    if (finder) finder.field.value = "";
    if (finder) redraw(finder.rows, null, () => []);
    return void redraw(place, null, () => []);
  }
  const worker = state.workers.find(({ name }) => name === crew.worker);
  const held = document.activeElement;
  const key = held instanceof HTMLElement && place !== held && place.contains(held) ? keyOf(held) : "";
  const drawn = worker
    ? redraw(place, [worker, note, state.plans, state.artifacts, state.finished], () => sheet(worker, state, crew, shell))
    : drawList(state, crew, shell);
  if (drawn && key) focusOn(key);
}
