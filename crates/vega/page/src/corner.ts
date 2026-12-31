import { type Figure, seen, SKY, type Star, tilted } from "./constellations.ts";
import { drawing, h, line, part, STAR, svg } from "./dom.ts";

const WIDE = 76;
const HIGH = 46;
const SCALE = WIDE / (2 * SKY.half);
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

function dot(star: Star, mark: string, turn: number): SVGElement {
  const { x, y, size, light } = seen(star, turn, false);
  const r = (mark === "work" ? 1 : 0.75) * size;
  return svg("circle", { class: mark, cx: (x * SCALE).toFixed(1), cy: (y * SCALE).toFixed(1), r: r.toFixed(2), opacity: light.toFixed(2) });
}

function buttonOf(body: Body): HTMLButtonElement {
  const kept = loud.get(body.name);
  if (kept?.mark === body.mark) return kept.button;
  const button = h("button", { type: "button", tabindex: "-1", class: body.mark, click: body.open }, body.glyph());
  loud.set(body.name, { mark: body.mark, button });
  return button;
}

function drawLoud(stars: Star[], bodies: Map<string, Body>, turn: number): void {
  const places = stars.map((star) => ({ body: bodies.get(star.name)!, ...seen(star, turn, true) }));
  const buttons = places.map(({ body, x, y }) => {
    const apart = places.map((other) => (other.body === body ? TARGET : Math.hypot(other.x - x, other.y - y) * SCALE));
    const button = buttonOf(body);
    button.title = body.words;
    button.setAttribute("aria-label", body.words);
    const target = Math.min(TARGET, ...apart);
    button.style.setProperty("--target", `${target.toFixed(1)}px`);
    button.inert = target < SMALLEST_TARGET;
    button.style.translate = `${(x * SCALE).toFixed(1)}px ${(y * SCALE).toFixed(1)}px`;
    return button;
  });
  for (const name of loud.keys()) if (!places.some(({ body }) => body.name === name)) loud.delete(name);
  const place = part("loud");
  if (buttons.some((button, at) => place.children[at] !== button) || place.children.length !== buttons.length) place.replaceChildren(...buttons);
}

export function drawCorner(figures: Figure[], bodies: Map<string, Body>, turn: number): void {
  const stars = figures.flatMap((figure) => figure.stars);
  const isLoud = ({ name }: Star) => ["you", "stuck"].includes(bodies.get(name)!.mark);
  const art = figures.flatMap(({ centre, glow, lines }) => [svg("circle", { class: "glow", cx: centre.x.toFixed(1), cy: centre.y.toFixed(1), r: glow.toFixed(0) }), ...lines.map((one) => line(one, {}))]);
  const disc = svg("g", {}, ...art);
  disc.style.transform = `scale(${SCALE.toFixed(4)}) ${tilted(turn)}`;
  const quiet = stars.filter((star) => !isLoud(star)).map((star) => dot(star, bodies.get(star.name)!.mark, turn));
  const core = drawing("core", STAR);
  for (const [name, value] of Object.entries({ x: -8, y: -8, width: 16, height: 16 })) core.setAttribute(name, String(value));
  part("workers").replaceChildren(svg("svg", { viewBox: `${-WIDE / 2} ${-HIGH / 2} ${WIDE} ${HIGH}`, "aria-hidden": "true" }, disc, ...quiet, core));
  drawLoud(stars.filter(isLoud), bodies, turn);
}

export function loudInCorner(name: string): HTMLButtonElement | undefined {
  return loud.get(name)?.button;
}
