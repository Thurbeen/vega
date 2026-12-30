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

export function part<T extends HTMLElement = HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`the page has no #${id}`);
  return found as T;
}

export function isInSight(element: HTMLElement): boolean {
  return !document.hidden && element.getClientRects().length > 0;
}

export function isField(element: unknown): element is HTMLInputElement | HTMLTextAreaElement {
  return element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;
}

let pressed: "pointer" | "space" | null = null;

export function isPressing(): boolean {
  return pressed !== null;
}

export function followPresses(released: () => void): void {
  const isOnButton = ({ target }: Event) => target instanceof Element && !!target.closest("button, a, summary");
  const letGo = (by?: typeof pressed) => {
    if (!pressed || (by && by !== pressed)) return;
    pressed = null;
    window.setTimeout(released);
  };
  const listen = <K extends keyof WindowEventMap>(name: K, heard: (event: WindowEventMap[K]) => void) => window.addEventListener(name, heard, true);
  listen("pointerdown", (event) => {
    if (event.button === 0 && isOnButton(event)) pressed = "pointer";
  });
  listen("pointermove", ({ buttons }) => !buttons && letGo("pointer"));
  listen("pointerup", () => letGo("pointer"));
  listen("pointercancel", () => letGo("pointer"));
  listen("contextmenu", () => letGo("pointer"));
  listen("keydown", (event) => {
    if (event.key === " " && isOnButton(event)) pressed = "space";
  });
  listen("keyup", ({ key }) => key === " " && letGo("space"));
  listen("blur", ({ target }) => target === window && letGo());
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
