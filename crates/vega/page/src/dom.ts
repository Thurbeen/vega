type Child = Node | string | false | null | undefined;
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

export function button(kind: string, act: (event: UIEvent) => void, ...children: Child[]): HTMLButtonElement {
  return h("button", { type: "button", class: kind, click: (event) => act(event as UIEvent) }, ...children);
}

export function part<T extends HTMLElement = HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`the page has no #${id}`);
  return found as T;
}

const drawn = new WeakMap<Element, string>();

export function redraw(place: HTMLElement, key: unknown, draw: () => Child[]): boolean {
  const now = JSON.stringify(key);
  if (drawn.get(place) === now) return false;
  drawn.set(place, now);
  const active = document.activeElement;
  const typing = active instanceof HTMLInputElement && place.contains(active) ? active : null;
  const at = typing?.selectionStart ?? null;
  place.replaceChildren(...draw().filter((child): child is Node | string => !!child));
  if (typing?.name) {
    const again = place.querySelector<HTMLInputElement>(`input[name="${CSS.escape(typing.name)}"]`);
    again?.focus({ preventScroll: true });
    if (at !== null) again?.setSelectionRange(at, at);
  }
  return true;
}
