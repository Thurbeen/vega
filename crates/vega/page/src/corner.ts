import { type Area, type Figure, type Point, type Star } from "./constellations.ts";
import { drawing, h, line, part, STAR, svg } from "./dom.ts";

const WIDE = 76;
const HIGH = 46;
const TARGET = 24;
const SMALLEST_TARGET = 12;

export interface Body {
  name: string;
  words: string;
  mark: string;
  glyph: () => SVGElement;
  open: () => void;
}

const loud = new Map<string, { mark: string; button: HTMLButtonElement }>();

function inSmall({ x, y }: Point, { width, height }: Area): Point {
  return { x: (x * WIDE) / width, y: (y * HIGH) / height };
}

function dot({ x, y }: Point, mark: string): SVGElement {
  return svg("circle", { class: mark, cx: x.toFixed(1), cy: y.toFixed(1), r: mark === "work" ? 1 : 0.75, opacity: mark === "asleep" ? 0.6 : 1 });
}

function buttonOf(body: Body): HTMLButtonElement {
  const kept = loud.get(body.name);
  if (kept?.mark === body.mark) return kept.button;
  const button = h("button", { type: "button", tabindex: "-1", class: body.mark, click: body.open }, body.glyph());
  loud.set(body.name, { mark: body.mark, button });
  return button;
}

function drawLoud(stars: Star[], bodies: Map<string, Body>, area: Area): void {
  const places = stars.map((star) => ({ body: bodies.get(star.name)!, ...inSmall(star, area) }));
  const buttons = places.map(({ body, x, y }) => {
    const apart = places.map((other) => (other.body === body ? TARGET : Math.hypot(other.x - x, other.y - y)));
    const button = buttonOf(body);
    button.title = body.words;
    button.setAttribute("aria-label", body.words);
    const target = Math.min(TARGET, ...apart);
    button.style.setProperty("--target", `${target.toFixed(1)}px`);
    button.inert = target < SMALLEST_TARGET;
    button.style.translate = `${x.toFixed(1)}px ${y.toFixed(1)}px`;
    return button;
  });
  for (const name of loud.keys()) if (!places.some(({ body }) => body.name === name)) loud.delete(name);
  const place = part("loud");
  if (buttons.some((button, at) => place.children[at] !== button) || place.children.length !== buttons.length) place.replaceChildren(...buttons);
}

export function drawCorner(figures: Figure[], bodies: Map<string, Body>, area: Area): void {
  const stars = figures.flatMap((figure) => figure.stars);
  const isLoud = ({ name }: Star) => ["you", "stuck"].includes(bodies.get(name)!.mark);
  const lines = figures.flatMap((figure) => figure.lines.map(({ ends: [from, to] }) => line([inSmall(from, area), inSmall(to, area)], {})));
  const quiet = stars.filter((star) => !isLoud(star)).map((star) => dot(inSmall(star, area), bodies.get(star.name)!.mark));
  const core = drawing("core", STAR);
  for (const [name, value] of Object.entries({ x: -8, y: -8, width: 16, height: 16 })) core.setAttribute(name, String(value));
  part("workers").replaceChildren(svg("svg", { viewBox: `${-WIDE / 2} ${-HIGH / 2} ${WIDE} ${HIGH}`, "aria-hidden": "true" }, svg("g", {}, ...lines), ...quiet, core));
  drawLoud(stars.filter(isLoud), bodies, area);
}

export function loudInCorner(name: string): HTMLButtonElement | undefined {
  return loud.get(name)?.button;
}
