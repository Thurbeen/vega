import { type Area, type Figure, figuresOf, layAnew, type Point, type Star, type Tie } from "./constellations.ts";
import { type Body, drawCorner, loudInCorner } from "./corner.ts";
import { byRequest, countInWords, isInFront, markOf, stateOf, tieOf } from "./crew.ts";
import { button, drawing, h, isInSight, isSkyInSight, line, part, STAR, starOfVega, stretch, svg } from "./dom.ts";
import { clearTheAir, comeOut, leave, type Leaver, leaverOf } from "./moments.ts";
import { aimAnew, isStill } from "./motion.ts";
import type { Mark, Worker } from "./types.ts";

type Open = (worker: string) => void;

interface Session {
  worker: Worker;
  mark: Mark;
  button: HTMLButtonElement;
  open: () => void;
}

const GLOW: [string, number][] = [["0", 1], [".55", 0.6], ["1", 0]];
const CROWD = 25;
const PRESSING: Mark[] = ["you", "stuck"];
const SMALLEST: Area = { width: 232, height: 135 };

const sessions = new Map<string, Session>();
const sky = h("div", { id: "heavens", role: "group", "aria-label": "Workers" });
const title = h("span", { id: "session-name", "aria-hidden": "true" });
const disc = svg("svg", { class: "disc", "aria-hidden": "true" });
const vega = button("vega", openAllFrom, drawing("core", STAR));
sky.append(disc, vega);

let stars: Star[] = [];
let leavers: Leaver[] = [];
let greeted = new Set<string>();
let arranged = "";
let isMeasured = false;
let named: Element | null = null;
let lastReached: EventTarget | null = null;
let wayBack: (() => Element | undefined) | null = null;
let area: Area = { width: 580, height: 420 };
let openAll = () => {};
let figures: Figure[] = [];
let drawn = new Map<Tie, SVGElement>();

export function hasSessions(): boolean {
  return sessions.size > 0;
}

export function heavens(): HTMLElement[] {
  return [sky, title];
}

function showsName(name: string): boolean {
  return !!sessions.get(name)?.button.matches(".told, .you, .stuck");
}

function endsOf({ of, lead, ends, bare }: Tie): [Point, Point] {
  return [(showsName(lead) ? ends : bare)[0], (showsName(of) ? ends : bare)[1]];
}

function drawFigures(): void {
  const brightest = 0.1 * Math.min(1, CROWD / Math.max(1, stars.length));
  const light = GLOW.map(([offset, share]) => svg("stop", { offset, "stop-opacity": (brightest * share).toFixed(3) }));
  const glow = svg("radialGradient", { id: "glow" }, ...light);
  drawn = new Map(figures.flatMap(({ leash, lines }) => [leash, ...lines]).map((tie) => [tie, line(endsOf(tie), tie.lead ? { "data-of": tie.of } : { class: "leash", "data-of": tie.of })]));
  const art = figures.flatMap(({ centre, glow, leash, lines }) => [
    svg("circle", { cx: centre.x.toFixed(1), cy: centre.y.toFixed(1), r: glow.toFixed(0), fill: "url(#glow)" }),
    ...[leash, ...lines].map((tie) => drawn.get(tie)!),
  ]);
  disc.setAttribute("viewBox", `${-area.width / 2} ${-area.height / 2} ${area.width} ${area.height}`);
  disc.replaceChildren(svg("defs", {}, glow), ...art);
}

function put({ name, x, y, width, height, above, isNamed }: Star): void {
  const button = sessions.get(name)?.button;
  if (!button) return;
  button.style.transform = `translate(${x - width / 2}px, ${y - above}px)`;
  button.style.width = `${width}px`;
  button.style.height = `${height}px`;
  button.classList.toggle("bare", !isNamed);
}

export function placeSky(): void {
  fitSky();
  if (!isSkyInSight() || isStill()) clearTheAir();
  aimAnew();
}

function fitSky(): void {
  const { clientWidth: width, clientHeight: height } = sky;
  const isLarge = width >= SMALLEST.width && height >= SMALLEST.height;
  sky.classList.toggle("tiny", !isLarge);
  const isShown = isLarge || !!document.querySelector(".sign")?.getClientRects().length;
  document.body.classList.toggle("in-sky", isShown);
  if (!isLarge || (width === area.width && height === area.height)) return;
  area = { width, height };
  if (!isMeasured) layAnew();
  isMeasured = true;
  arrange();
}

function arrange(): void {
  const workers = [...sessions.values()].map(({ worker }) => worker);
  const leads = new Set(workers.map(({ leader }) => leader));
  const members = workers.map(({ name, request, leader, mark }) => ({ name, request, leader: sessions.has(leader) ? leader : "", isFirst: PRESSING.includes(mark) || leads.has(name) }));
  const shape = JSON.stringify([members, area]);
  if (shape !== arranged) {
    arranged = shape;
    figures = figuresOf(members, area);
    stars = figures.flatMap((figure) => figure.stars);
    drawFigures();
  }
  for (const [name, { button }] of sessions) button.classList.toggle("leads", leads.has(name));
  stars.forEach(put);
  const bodies = [...sessions].map(([name, { worker, mark, button, open }]): [string, Body] => [name, { name, mark, words: button.getAttribute("aria-label")!, glyph: () => markOf({ ...worker, mark }), open }]);
  drawCorner(figures, new Map(bodies), area);
}

function stops(): HTMLElement[] {
  return [...sky.querySelectorAll<HTMLElement>(".star")];
}

function stopAt(stop: HTMLElement | undefined): void {
  for (const one of stops()) one.tabIndex = one === stop ? 0 : -1;
}

function name(session: Element | null): void {
  named = session;
  title.textContent = (session instanceof HTMLElement && session.dataset.name) || "";
  const reached = [...sessions.values()].find(({ button }) => button === session)?.worker;
  const isNear = ({ name, leader }: Worker) => !!reached && (name === reached.name || name === reached.leader || leader === reached.name);
  for (const { button, worker } of sessions.values()) button.classList.toggle("told", isNear(worker));
  for (const [tie, tied] of drawn) stretch(tied, endsOf(tie));
}

function show({ button, worker, mark }: Session): void {
  const state = stateOf(worker);
  if (!button.classList.contains(mark)) button.replaceChildren(markOf({ ...worker, mark }), h("span", {}, worker.name));
  button.className = `star ${mark}`;
  button.dataset.name = `${worker.title} · ${state}${tieOf(worker)}`;
  button.setAttribute("aria-label", `${worker.title}, ${worker.name}: ${state}${tieOf(worker)}`);
}

function star(name: string, open: Open): HTMLButtonElement {
  const made = button("", ({ detail }) => {
    wayBack = detail ? null : () => sessions.get(name)?.button;
    open(name);
  });
  made.tabIndex = -1;
  return made;
}

export function returnToSession(isFromItsWorker: boolean): void {
  if (isFromItsWorker) focusOn(wayBack?.());
  wayBack = null;
}

function openAllFrom({ detail }: UIEvent): void {
  wayBack = detail ? null : starOfVega;
  openAll();
}

function focusOn(element: Element | undefined): void {
  if (element instanceof HTMLElement) element.focus({ preventScroll: true });
}

export function keepingTheStar(change: () => void): void {
  const focused = document.activeElement === document.body ? lastReached : document.activeElement;
  const isOnStar = focused === vega || focused === part("workers");
  change();
  if (!isOnStar) return;
  const star = starOfVega();
  const isCardShown = !!document.querySelector("#calls .call");
  if (isCardShown || !(star instanceof HTMLElement)) lastReached = null;
  else if (document.activeElement !== star) focusOn(star);
}

const isAwakeOrAsleep = (worker: Worker) => isInFront(worker) || worker.mark === "asleep";

function withTheirLeads(workers: Worker[]): Worker[] {
  const shown = new Set(workers.filter(isAwakeOrAsleep));
  for (const { leader } of shown) {
    const lead = workers.find(({ name }) => name === leader);
    if (lead) shown.add(lead);
  }
  return workers.filter((worker) => shown.has(worker));
}

export function drawSessions(workers: Worker[], open: Open): void {
  const before = [...sessions.keys()];
  const placeOf = ({ name }: Worker) => (before.includes(name) ? before.indexOf(name) : before.length);
  const shown = withTheirLeads(workers).sort((one, other) => placeOf(one) - placeOf(other));
  const running = new Map(byRequest(shown).flat().map((worker) => [worker.name, worker]));
  const isShown = isSkyInSight() && isInSight(sky);
  leavers = [];
  for (const [key, { button, worker }] of sessions) {
    if (running.has(key)) continue;
    const next = button === document.activeElement ? (button.nextElementSibling ?? button.previousElementSibling) : null;
    const leaver = isShown && !isStill() ? leaverOf(key, worker.request, button) : null;
    if (leaver) leavers.push(leaver);
    button.remove();
    sessions.delete(key);
    if (next instanceof HTMLElement) next.focus();
  }
  for (const [name, worker] of running) {
    const session = sessions.get(name) ?? { button: star(name, open), open: () => open(name) };
    sessions.delete(name);
    sessions.set(name, { ...session, worker, mark: isAwakeOrAsleep(worker) ? worker.mark : "asleep" });
  }
  sessions.forEach(show);
  arrange();
  [...sessions.values()].forEach(({ button }, at) => {
    const there = stops()[at];
    if (there !== button) sky.insertBefore(button, there ?? null);
  });
  const all = stops();
  stopAt(all.find((one) => one.tabIndex === 0) ?? all[0]);
  name(named?.isConnected ? named : null);
  const words = countInWords(workers);
  for (const star of [vega, part("workers")]) {
    star.title = words;
    star.setAttribute("aria-label", `Workers: ${words}`);
  }
}

function linesTo(name: string): Element[] {
  return [...disc.querySelectorAll<SVGElement>("line")].filter(({ dataset }) => dataset.of === name);
}

export function showMoments(isWatched: boolean, delay: number, tileOf: (request: string) => Element | undefined): void {
  if (isWatched && isSkyInSight()) {
    for (const star of stars) {
      const session = sessions.get(star.name);
      if (session && !greeted.has(star.name)) comeOut(session.button, linesTo(star.name), delay);
    }
    for (const leaver of leavers) leave(leaver, tileOf(leaver.request));
  }
  leavers = [];
  greeted = new Set(sessions.keys());
}

export function bodyOf(name: string): Element {
  return glyphOf(name) ?? starOfVega();
}

export function glyphOf(name: string): Element | null {
  const body = isSkyInSight() ? sessions.get(name)?.button : loudInCorner(name);
  return body && isInSight(body) ? body.querySelector(".glyph") : null;
}

function next(key: string, at: number, count: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (at + 1) % count;
  if (key === "ArrowLeft" || key === "ArrowUp") return (Math.max(at, 0) + count - 1) % count;
  if (key === "Home") return 0;
  return key === "End" ? count - 1 : null;
}

export function followSessions(showAll: () => void): void {
  openAll = showAll;
  const sessionAt = (target: EventTarget | null) => (target instanceof Element ? target.closest("#heavens .star") : null);
  part("workers").addEventListener("click", openAllFrom);
  document.addEventListener("focusin", ({ target }) => (lastReached = target));
  document.addEventListener("pointerdown", () => (lastReached = null), true);
  const size = new ResizeObserver(() => keepingTheStar(placeSky));
  for (const place of [sky, part("deck")]) size.observe(place);
  sky.addEventListener("pointerover", ({ target }) => name(sessionAt(target) ?? sessionAt(document.activeElement)));
  sky.addEventListener("pointerleave", () => name(sessionAt(document.activeElement)));
  sky.addEventListener("focusin", ({ target }) => {
    const session = sessionAt(target);
    if (session instanceof HTMLElement) stopAt(session);
    name(session);
  });
  sky.addEventListener("focusout", () => name(null));
  sky.addEventListener("keydown", (event) => {
    if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
    const all = stops();
    const to = next(event.key, all.indexOf(event.target as HTMLElement), all.length);
    if (to === null) return;
    event.preventDefault();
    event.stopPropagation();
    all[to]?.focus();
  });
}
