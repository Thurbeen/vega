import { h, starOfVega } from "./dom.ts";

const EASE = "cubic-bezier(.2, .8, .2, 1)";
const MOTIONS = {
  rise: [[{ offset: 0, transform: "translateY(14px) scale(.96)", opacity: 0.4 }], 260, EASE],
  arrive: [
    [
      { offset: 0, transform: "translateY(40px) scale(.94)", opacity: 0, boxShadow: "0 0 0 0 var(--glow)" },
      { offset: 0.6, boxShadow: "0 0 60px 6px var(--glow)" },
    ],
    500,
    EASE,
  ],
  beat: [[{ offset: 0, transform: "none" }, { offset: 0.4, transform: "scale(1.35)", color: "var(--amber)" }], 500, EASE],
  return: [[{ offset: 0, transform: "scale(.05)", opacity: 0 }], 340, EASE],
  flare: [[{ offset: 0.3, scale: 1.7, filter: "drop-shadow(0 0 9px currentColor)" }], 600, "ease-out"],
  alarm: [[1, 3, 5].map((sixth) => ({ offset: sixth / 6, scale: 1.9 })).flatMap((high, beat) => (beat ? [{ offset: beat / 3, scale: 1 }, high] : [high])), 1350, "ease-in-out"],
  land: [[{ offset: 0, transform: "translateY(-22px)", opacity: 0 }, { offset: 0.7, transform: "translateY(2px)", opacity: 1 }], 550, EASE],
  lit: [[{ offset: 0, boxShadow: "0 0 0 2px var(--amber), 0 0 22px var(--glow)" }, { offset: 0.4, boxShadow: "0 0 0 2px var(--amber), 0 0 22px var(--glow)" }], 1400, "ease-out"],
} satisfies Record<string, [Keyframe[], number, string]>;
const WHOLE_FLIGHT = 460;
const SHORTEST_FLIGHT = 160;
const FLIGHT: KeyframeAnimationOptions = { id: "flight", duration: WHOLE_FLIGHT, easing: "cubic-bezier(.5, 0, .6, 1)" };

interface Flight {
  aim: () => void;
  callOff: () => void;
}

const inTheAir = new Map<string, Flight>();

export function isStill(): boolean {
  return document.body.dataset.look === "calm" || matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function centreOf(element: Element): { x: number; y: number } {
  const { left, top, width, height } = element.getBoundingClientRect();
  return { x: left + width / 2, y: top + height / 2 };
}

export function play(element: Element, name: keyof typeof MOTIONS): void {
  if (isStill()) return;
  const [frames, duration, easing] = MOTIONS[name];
  element.animate(frames.map((frame) => ({ ...frame, easing })), { id: name, duration });
}

function ghostOf(card: HTMLElement): HTMLElement {
  const { left, top, width, height } = card.getBoundingClientRect();
  const ghost = card.cloneNode(true) as HTMLElement;
  ghost.className = "call flies";
  ghost.inert = true;
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, { left: `${left}px`, top: `${top}px`, width: `${width}px`, height: `${height}px` });
  const [question, flying] = [card, ghost].map((one) => one.querySelector("h2"));
  if (question && flying) flying.style.fontSize = getComputedStyle(question).fontSize;
  document.body.append(ghost);
  ghost.scrollTop = card.scrollTop;
  return ghost;
}

function pulled(x: number, y: number): string {
  return `translate(${x}px, ${Math.min(0, y)}px) rotate(${x / 45}deg)`;
}

export function pull(card: HTMLElement, x: number, y: number): void {
  if (!isStill()) card.style.transform = pulled(x, y);
}

export function fallBack(card: HTMLElement): void {
  const { transform } = card.style;
  card.style.transform = "";
  if (transform && !isStill()) card.animate([{ offset: 0, transform }], { id: "fall", duration: 200, easing: EASE });
}

export function toss(card: HTMLElement, x: number, y: number): void {
  card.style.transform = "";
  if (isStill()) return;
  const ghost = ghostOf(card);
  const frames = [{ transform: pulled(x, y) }, { transform: pulled(x * 3, y * 3), opacity: 0 }];
  ghost.animate(frames, { id: "toss", duration: 240, easing: "ease-out" }).onfinish = () => ghost.remove();
}

export function flyTo(target: () => Element, card: HTMLElement, key: string): void {
  if (!isStill()) fly(ghostOf(card), key, target);
}

export function flyName(name: string, from: HTMLElement): void {
  if (isStill()) return;
  const { left, top } = from.getBoundingClientRect();
  const ghost = h("div", { class: "name flies", "aria-hidden": "true" }, name);
  Object.assign(ghost.style, { left: `${left + 10}px`, top: `${top + 6}px` });
  document.body.append(ghost);
  fly(ghost, `name ${name}`, starOfVega);
}

function fly(ghost: HTMLElement, key: string, target: () => Element): void {
  const from = centreOf(ghost);
  let end = target();
  const land = () => {
    inTheAir.delete(key);
    ghost.remove();
    play(end, "flare");
  };
  const wayTo = (to: Element): [number, number] => {
    const { x, y } = centreOf(to);
    return [x - from.x, y - from.y];
  };
  const [x, y] = wayTo(end);
  let flight = ghost.animate(
    [
      { transform: "none", opacity: 1 },
      { transform: `translate(${x * 0.25}px, ${y * 0.5 - 26}px) scale(.55) rotate(5deg)`, opacity: 0.9, offset: 0.45 },
      landing(x, y),
    ],
    FLIGHT,
  );
  flight.onfinish = land;
  const aim = () => {
    if (end === target()) return;
    end = target();
    const { transform, opacity } = getComputedStyle(ghost);
    const duration = Math.max(SHORTEST_FLIGHT, WHOLE_FLIGHT - Number(flight.currentTime));
    flight.cancel();
    flight = ghost.animate([{ transform, opacity }, landing(...wayTo(end))], { ...FLIGHT, duration });
    flight.onfinish = land;
  };
  const callOff = () => {
    flight.cancel();
    ghost.remove();
  };
  inTheAir.set(key, { aim, callOff });
}

function landing(x: number, y: number): Keyframe {
  return { transform: `translate(${x}px, ${y}px) scale(.03)`, opacity: 0.2 };
}

export function aimAnew(): void {
  for (const { aim } of inTheAir.values()) aim();
}

export function callOff(key: string): void {
  inTheAir.get(key)?.callOff();
  inTheAir.delete(key);
}

export function growFrom(source: Element, card: HTMLElement): void {
  const { left, top } = card.getBoundingClientRect();
  const { x, y } = centreOf(source);
  card.style.transformOrigin = `${x - left}px ${y - top}px`;
  play(card, "return");
}
