import { type Figure, figuresOf, type Point, type Seen, seen, SKY, type Star, tilted } from "./constellations.ts";
import { byRequest, isInFront, markOf, stateOf } from "./crew.ts";
import { button, drawing, h, isInSight } from "./dom.ts";
import { isStill } from "./motion.ts";
import type { Worker } from "./types.ts";

type Open = (worker: string) => void;

interface Session {
  worker: Worker;
  button: HTMLButtonElement;
  at?: Point;
}

const STAR = "M8 .5L9.6 6.4L15.5 8L9.6 9.6L8 15.5L6.4 9.6L.5 8L6.4 6.4Z";
const SVG = "http://www.w3.org/2000/svg";
const GLOW: [string, number][] = [["0", 1], [".55", 0.6], ["1", 0]];
const CROWD = 25;
const CROWD_HOLDS_TO = 22;
const SMALLEST = 0.4;
const TARGET = 24;
const STEP_MS = 2000;
const WHOLE_TURN_MS = 3_600_000;
const WHOLE_SPIN_MS = 400_000;
const TYPING_LASTS_MS = 5000;

const sessions = new Map<string, Session>();
const sky = h("div", { id: "heavens", role: "group", "aria-label": "Workers" });
const title = h("span", { id: "session-name", "aria-hidden": "true" });
const disc = svg("svg", { class: "disc", viewBox: `${-SKY.half} ${-SKY.half} ${2 * SKY.half} ${2 * SKY.half}`, "aria-hidden": "true" });
sky.append(disc, drawing("vega", STAR));

let stars: Star[] = [];
let placed = "";
let named: Element | null = null;
let opened: string | null = null;
let steps = 0;
let turning = 0;
let scale = 0;
let typedAt = -Infinity;
let isCovered = () => false;

function svg(kind: string, traits: Record<string, string | number>, ...children: Element[]): SVGElement {
  const made = document.createElementNS(SVG, kind);
  for (const [name, value] of Object.entries(traits)) made.setAttribute(name, String(value));
  made.append(...children);
  return made;
}

export function hasSessions(): boolean {
  return sessions.size > 0;
}

export function heavens(): HTMLElement[] {
  return [sky, title];
}

function line([from, to]: [Point, Point], traits: Record<string, string | number>): SVGElement {
  const [x1, y1, x2, y2] = [from.x, from.y, to.x, to.y].map((part) => part.toFixed(1)) as [string, string, string, string];
  return svg("line", { x1, y1, x2, y2, ...traits });
}

function drawFigures(figures: Figure[]): void {
  const brightest = 0.1 * Math.min(1, CROWD / Math.max(1, stars.length));
  const light = GLOW.map(([offset, part]) => svg("stop", { offset, "stop-opacity": (brightest * part).toFixed(3) }));
  const glow = svg("radialGradient", { id: "glow" }, ...light);
  const art = figures.flatMap(({ centre, glow, leash, lines, stars }) => [
    svg("circle", { cx: centre.x.toFixed(1), cy: centre.y.toFixed(1), r: glow.toFixed(0), fill: "url(#glow)" }),
    line(leash, { class: "leash" }),
    ...lines.map((one) => line(one, { "stroke-width": (1.15 * stars[0]!.size).toFixed(2) })),
  ]);
  disc.replaceChildren(svg("defs", {}, glow), ...art);
}

function put(session: Session, { x, y, size, light }: Seen): void {
  const { button, worker } = session;
  session.at = { x: x * scale, y: y * scale };
  button.style.transform = `translate(${(x * scale).toFixed(2)}px, ${(y * scale).toFixed(2)}px)`;
  button.style.setProperty("--size", size.toFixed(3));
  button.style.setProperty("--light", worker.mark === "asleep" ? (light * 0.6).toFixed(2) : light.toFixed(2));
}

function move(): void {
  const turn = ((steps * STEP_MS) / WHOLE_TURN_MS) * 2 * Math.PI;
  disc.style.transform = tilted(turn);
  sky.style.setProperty("--spin", `${(((steps * STEP_MS) / WHOLE_SPIN_MS) * 360).toFixed(2)}deg`);
  for (const star of stars) {
    const session = sessions.get(star.name);
    if (session) put(session, seen(star, turn, ["you", "stuck"].includes(session.worker.mark)));
  }
}

function place(): void {
  scale = Math.min(sky.clientWidth / (2 * SKY.half), sky.clientHeight / (2 * SKY.tall));
  sky.classList.toggle("tiny", scale < SMALLEST);
  if (!scale) return;
  disc.style.width = `${(2 * SKY.half * scale).toFixed(1)}px`;
  move();
  keepApart();
}

function keepApart(): void {
  const all = [...sessions.values()];
  for (const { button, at } of all) {
    const apart = all.map((other) => (other.at && at && other.at !== at ? Math.hypot(other.at.x - at.x, other.at.y - at.y) : TARGET));
    button.style.setProperty("--target", `${Math.min(TARGET, ...apart).toFixed(1)}px`);
  }
}

function mayTurn(): boolean {
  return sky.isConnected && !isStill() && [...sessions.values()].some(({ worker }) => worker.mark === "work");
}

function isAtRest(): boolean {
  const isLookedAt = sky.matches(":hover, :focus-within");
  const isTyping = performance.now() - typedAt < TYPING_LASTS_MS;
  return !document.hasFocus() || !isInSight(sky) || isCovered() || isLookedAt || isTyping;
}

function step(): void {
  if (!mayTurn()) {
    window.clearInterval(turning);
    turning = 0;
  } else if (!isAtRest()) {
    steps += 1;
    move();
  }
}

function startTurning(): void {
  turning ||= window.setInterval(step, STEP_MS);
}

function stops(): HTMLElement[] {
  return [...sky.querySelectorAll("button")];
}

function stopAt(stop: HTMLElement | undefined): void {
  for (const one of stops()) one.tabIndex = one === stop ? 0 : -1;
}

function name(session: Element | null): void {
  named = session;
  title.textContent = (session instanceof HTMLElement && session.dataset.name) || "";
}

function show({ button, worker }: Session): void {
  const state = stateOf(worker);
  button.className = worker.mark;
  button.dataset.name = `${worker.title} · ${state}`;
  button.setAttribute("aria-label", `${worker.title}, ${worker.name}: ${state}`);
  button.replaceChildren(markOf(worker));
}

function star(name: string, open: Open): HTMLButtonElement {
  const made = button("", ({ detail }) => {
    opened = detail ? null : name;
    open(name);
  });
  made.tabIndex = -1;
  return made;
}

export function returnToSession(isFromItsWorker: boolean): void {
  if (opened && isFromItsWorker) sessions.get(opened)?.button.focus({ preventScroll: true });
  opened = null;
}

export function drawSessions(workers: Worker[], open: Open): void {
  const requests = byRequest(workers.filter((worker) => isInFront(worker) || worker.mark === "asleep"));
  const running = new Map(requests.flat().map((worker) => [worker.name, worker]));
  for (const [key, { button }] of sessions) {
    if (running.has(key)) continue;
    const next = button === document.activeElement ? (button.nextElementSibling ?? button.previousElementSibling) : null;
    button.remove();
    sessions.delete(key);
    if (next instanceof HTMLElement) next.focus();
  }
  const shape = JSON.stringify(requests.map((some) => some.map(({ request, name }) => [request, name])));
  if (shape !== placed) {
    placed = shape;
    const figures = figuresOf(requests.map((some) => ({ key: some[0]!.request, sessions: some.map((worker) => worker.name) })));
    stars = figures.flatMap((figure) => figure.stars);
    sky.classList.toggle("crowded", stars.length > (sky.classList.contains("crowded") ? CROWD_HOLDS_TO : CROWD));
    drawFigures(figures);
  }
  stars.forEach(({ name }, at) => {
    const worker = running.get(name)!;
    const session = sessions.get(name) ?? { worker, button: star(name, open) };
    session.worker = worker;
    sessions.set(name, session);
    show(session);
    const there = stops()[at];
    if (there !== session.button) sky.insertBefore(session.button, there ?? null);
  });
  const all = stops();
  stopAt(all.find((one) => one.tabIndex === 0) ?? all[0]);
  name(named?.isConnected ? named : null);
  place();
  startTurning();
}

function next(key: string, at: number, count: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (at + 1) % count;
  if (key === "ArrowLeft" || key === "ArrowUp") return (at + count - 1) % count;
  if (key === "Home") return 0;
  return key === "End" ? count - 1 : null;
}

export function followSessions(isSomethingOver: () => boolean): void {
  isCovered = isSomethingOver;
  const sessionAt = (target: EventTarget | null) => (target instanceof Element ? target.closest("#heavens button") : null);
  new ResizeObserver(place).observe(sky);
  matchMedia("(prefers-reduced-motion: reduce)").addEventListener("change", startTurning);
  document.addEventListener("input", () => (typedAt = performance.now()));
  for (const look of ["pointerenter", "focusin"]) sky.addEventListener(look, keepApart);
  sky.addEventListener("pointerover", ({ target }) => name(sessionAt(target) ?? sessionAt(document.activeElement)));
  sky.addEventListener("pointerleave", () => name(sessionAt(document.activeElement)));
  sky.addEventListener("focusin", ({ target }) => {
    stopAt(target as HTMLElement);
    name(sessionAt(target));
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
