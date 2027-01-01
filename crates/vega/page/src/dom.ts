export type Child = Node | string | false | null | undefined;
type Attributes = Record<string, string | boolean | ((event: Event) => void) | undefined>;

export function h<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  attributes: Attributes = {},
  ...children: Child[]
): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  for (const [name, value] of Object.entries(attributes)) {
    if (typeof value === "function") element.addEventListener(name, value);
    else if (value === true) element.setAttribute(name, "");
    else if (typeof value === "string") element.setAttribute(name, value);
  }
  element.append(...children.filter((child): child is Node | string => !!child));
  return element;
}

export function drawing(kind: string, path: string): SVGSVGElement {
  const picture = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  picture.setAttribute("class", kind);
  picture.setAttribute("viewBox", "0 0 16 16");
  picture.setAttribute("aria-hidden", "true");
  const line = document.createElementNS("http://www.w3.org/2000/svg", "path");
  line.setAttribute("d", path);
  picture.append(line);
  return picture;
}

export function button(kind: string, act: (event: UIEvent) => void, ...children: Child[]): HTMLButtonElement {
  return h("button", { type: "button", class: kind, click: (event) => act(event as UIEvent) }, ...children);
}

export const IS_TOUCH = matchMedia("(pointer: coarse)").matches;

export function besideItsSend(field: HTMLInputElement, shown: HTMLElement = field): HTMLElement {
  const press = button("send", () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })), "Send");
  press.addEventListener("mousedown", (event) => event.preventDefault());
  return IS_TOUCH ? h("div", { class: "writes" }, shown, press) : shown;
}

export const CLOSE = IS_TOUCH ? "Close" : "Close · Esc";

export function letGoOf({ currentTarget }: Event): void {
  if (currentTarget instanceof HTMLElement) currentTarget.blur();
}

export function part<T extends HTMLElement = HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`the page has no #${id}`);
  return found as T;
}

export function isInSight(element: Element): boolean {
  return !document.hidden && element.getClientRects().length > 0;
}

export function isField(element: unknown): element is HTMLInputElement | HTMLTextAreaElement {
  return element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;
}

const CLICK_COMES_WITHIN = 100;
let pressed: "pointer" | "space" | null = null;

export function isPressing(): boolean {
  return pressed !== null;
}

export function followPresses(released: () => void): void {
  const isOnButton = ({ target }: Event) => target instanceof Element && !!target.closest("button, a, summary");
  let timer = 0;
  const hold = (by: typeof pressed) => {
    window.clearTimeout(timer);
    pressed = by;
    document.documentElement.toggleAttribute("data-pressed", by === "pointer");
  };
  const letGo = (by: typeof pressed) => {
    if (!pressed || by !== pressed) return;
    hold(null);
    window.setTimeout(released);
  };
  const awaitClick = (by: typeof pressed) => {
    if (!pressed || by !== pressed) return;
    window.clearTimeout(timer);
    timer = window.setTimeout(letGo, CLICK_COMES_WITHIN, by);
  };
  const listen = <K extends keyof WindowEventMap>(name: K, heard: (event: WindowEventMap[K]) => void) => window.addEventListener(name, heard, true);
  listen("pointerdown", (event) => {
    if (event.button === 0 && isOnButton(event)) hold("pointer");
  });
  listen("pointermove", ({ buttons, pointerType }) => !buttons && pointerType === "mouse" && awaitClick("pointer"));
  listen("pointerup", () => awaitClick("pointer"));
  listen("click", () => letGo(pressed));
  listen("pointercancel", () => letGo("pointer"));
  listen("contextmenu", () => letGo("pointer"));
  listen("keydown", (event) => {
    if (event.key === " " && !event.repeat && isOnButton(event)) hold("space");
  });
  listen("keyup", ({ key }) => key === " " && awaitClick("space"));
  listen("blur", ({ target }) => target === window && letGo(pressed));
}

const drawn = new WeakMap<Element, string>();

export function redraw(place: HTMLElement, key: unknown, draw: () => Child[]): boolean {
  const now = JSON.stringify(key);
  if (drawn.get(place) === now) return false;
  drawn.set(place, now);
  keepTyping(place, () => place.replaceChildren(...draw().filter((child): child is Node | string => !!child)));
  return true;
}

export type Kept = [key: unknown, make: () => HTMLElement];

const kept = new WeakMap<HTMLElement, Map<string, HTMLElement>>();

export function keepEach(place: HTMLElement, items: Kept[]): void {
  const before = kept.get(place) ?? new Map<string, HTMLElement>();
  const now = new Map<string, HTMLElement>();
  for (const [key, make] of items) {
    const name = JSON.stringify(key);
    now.set(name, before.get(name) ?? make());
  }
  kept.set(place, now);
  for (const [name, element] of before) if (!now.has(name)) element.remove();
  let next = place.firstChild;
  for (const element of now.values()) {
    if (element === next) next = next.nextSibling;
    else place.insertBefore(element, next);
  }
}

export function keepTyping(place: HTMLElement, draw: () => void): void {
  const active = document.activeElement;
  const typing = isField(active) && place.contains(active) ? active : null;
  const at = typing?.selectionStart ?? null;
  draw();
  if (typing?.name && !typing.isConnected) {
    const again = [...place.querySelectorAll("input, textarea")].filter(isField).find((field) => field.name === typing.name);
    again?.focus({ preventScroll: true });
    if (at !== null) again?.setSelectionRange(at, at);
  }
}

interface Spot {
  x: number;
  y: number;
}

export const STAR = "M8 .5L9.6 6.4L15.5 8L9.6 9.6L8 15.5L6.4 9.6L.5 8L6.4 6.4Z";
const SVG = "http://www.w3.org/2000/svg";

export function svg(kind: string, traits: Record<string, string | number>, ...children: Element[]): SVGElement {
  const made = document.createElementNS(SVG, kind);
  for (const [name, value] of Object.entries(traits)) made.setAttribute(name, String(value));
  made.append(...children);
  return made;
}

export function stretch(line: SVGElement, [from, to]: [Spot, Spot]): void {
  for (const [end, at] of Object.entries({ x1: from.x, y1: from.y, x2: to.x, y2: to.y })) line.setAttribute(end, at.toFixed(1));
}

export function line(ends: [Spot, Spot], traits: Record<string, string | number>): SVGElement {
  const made = svg("line", traits);
  stretch(made, ends);
  return made;
}

export function isSkyInSight(): boolean {
  return document.body.classList.contains("in-sky");
}

export function starOfVega(): Element {
  return (isSkyInSight() && document.querySelector("#heavens .vega, .sign .star path")) || part("workers");
}
