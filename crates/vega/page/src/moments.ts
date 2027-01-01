import type { Point } from "./constellations.ts";
import { h, starOfVega } from "./dom.ts";
import { centreOf, isStill } from "./motion.ts";

const COMES_OUT: KeyframeAnimationOptions = { id: "born", duration: 700, easing: "cubic-bezier(.2, .8, .2, 1)", fill: "backwards" };
const DRAWS: KeyframeAnimationOptions = { id: "drawn", duration: 500, easing: "ease-out", fill: "backwards" };
const GLOWS: KeyframeAnimationOptions = { id: "glows", pseudoElement: "::before", duration: 700, easing: "ease-in", fill: "backwards" };
const LEAVES: KeyframeAnimationOptions = { id: "drift", duration: 900, easing: "cubic-bezier(.5, 0, .8, .6)" };
const AWAY = 70;

export interface Leaver {
  name: string;
  request: string;
  picture: Element;
  size: number;
  light: number;
  at: Point;
}

export function leaverOf(name: string, request: string, star: Element): Leaver | null {
  const glyph = star.querySelector(".glyph");
  if (!glyph) return null;
  const { width, opacity, transform } = getComputedStyle(glyph);
  const picture = glyph.cloneNode(true) as SVGElement;
  picture.style.transform = transform;
  return { name, request, picture, size: parseFloat(width), light: Number(opacity), at: centreOf(glyph) };
}

export function comeOut(star: Element, lines: Element[], delay: number): void {
  const glyph = star.querySelector(".glyph");
  if (isStill() || !glyph) return;
  const [from, to] = [centreOf(starOfVega()), centreOf(glyph)];
  glyph.animate([{ transform: `translate(${from.x - to.x}px, ${from.y - to.y}px) scale(.2)`, opacity: 0 }, {}], { ...COMES_OUT, delay });
  star.animate([{ opacity: 0 }, {}], { ...GLOWS, delay });
  for (const line of lines) line.animate([{ opacity: 0 }, {}], { ...DRAWS, delay: delay + Number(COMES_OUT.duration) / 2 });
}

export function leave({ picture, size, light, at }: Leaver, tile: Element | undefined): void {
  if (isStill()) return;
  const vega = centreOf(starOfVega());
  const far = Math.hypot(at.x - vega.x, at.y - vega.y) || 1;
  const end = tile ? centreOf(tile) : { x: at.x + ((at.x - vega.x) / far) * AWAY, y: at.y + ((at.y - vega.y) / far) * AWAY };
  const ghost = h("div", { class: "leaves", "aria-hidden": "true" });
  Object.assign(ghost.style, { left: `${at.x - size / 2}px`, top: `${at.y - size / 2}px`, width: `${size}px`, height: `${size}px` });
  ghost.append(picture);
  document.body.append(ghost);
  const last = { transform: `translate(${end.x - at.x}px, ${end.y - at.y}px) scale(.5)`, opacity: tile ? light * 0.7 : 0 };
  ghost.animate([{ transform: "none", opacity: light }, last], LEAVES).onfinish = () => ghost.remove();
}

export function clearTheAir(): void {
  document.querySelectorAll("body > .leaves").forEach((ghost) => ghost.remove());
}
