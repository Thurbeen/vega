import { h, isField, part } from "./dom.ts";

export interface Deed {
  name: string;
  key?: string;
  run: () => void;
}

const KEYS = [
  ["A B C", "answer"],
  ["O", "your own words"],
  ["Enter", "open the plan"],
  ["← →", "previous, next"],
  ["S", "put aside"],
  ["/", "tell VEGA"],
  ["W", "workers"],
  ["N", "earlier"],
  ["Esc", "close, or stop VEGA"],
  ["Ctrl K", "everything else"],
  ["?", "these keys"],
] as const;

const sheet = part<HTMLDialogElement>("sheet");
let hearKey: (event: KeyboardEvent) => void = () => {};

let isPressedBeside = false;
let left: { field: HTMLInputElement | HTMLTextAreaElement; from: number | null; to: number | null } | null = null;
let onClosed: () => void = () => {};

function giveBack(): void {
  const { field, from, to } = left ?? {};
  left = null;
  field?.focus({ preventScroll: true });
  if (typeof from === "number") field?.setSelectionRange(from, to ?? from);
}

function shut(then?: () => void): void {
  sheet.close();
  giveBack();
  then?.();
  onClosed();
}

sheet.addEventListener("pointerdown", ({ target }) => (isPressedBeside = target === sheet));
sheet.addEventListener("click", ({ target }) => target === sheet && isPressedBeside && shut());
sheet.addEventListener("cancel", (event) => {
  event.preventDefault();
  shut();
});
sheet.addEventListener("keydown", (event) => {
  event.stopPropagation();
  const isEscape = event.key === "Escape" && !event.isComposing;
  if (!isEscape && !isPaletteKey(event)) return hearKey(event);
  event.preventDefault();
  if (isEscape || !event.repeat) shut();
});

export function whenSheetCloses(then: () => void): void {
  onClosed = then;
}

export function isSheetOpen(): boolean {
  return sheet.open;
}

export function isPaletteKey({ key, code, ctrlKey, metaKey, altKey, shiftKey }: KeyboardEvent): boolean {
  const isK = /^[a-z]$/i.test(key) ? key.toLowerCase() === "k" : code === "KeyK";
  return isK && (ctrlKey || metaKey) && !altKey && !shiftKey;
}

function open(label: string, inside: HTMLElement, hear: typeof hearKey): void {
  hearKey = hear;
  sheet.setAttribute("aria-label", label);
  sheet.replaceChildren(inside);
  const { activeElement: field } = document;
  if (isField(field)) {
    left = { field, from: field.selectionStart, to: field.selectionEnd };
    field.blur();
  }
  sheet.showModal();
}

export function showKeys(): void {
  const keys = KEYS.map(([key, does]) => h("span", {}, h("kbd", {}, key), does));
  open("Keys", h("div", { class: "keys", tabindex: "-1" }, ...keys), ({ key, repeat }) => key === "?" && !repeat && shut());
}

export function showPalette(deeds: Deed[], named: (typed: string) => Deed[]): void {
  let marked = 0;
  let found = deeds;
  const list = h("div", { id: "deeds", role: "listbox", "aria-label": "What the window can do, and Tasks" });
  const none = h("p", { role: "status" });
  const field = h("input", {
    type: "text", role: "combobox", autocomplete: "off", placeholder: "Everything else: type what you look for",
    "aria-label": "Search what the window can do, and Tasks", "aria-controls": list.id,
    input: () => mark(0),
  });
  const run = (deed: Deed | undefined) => {
    if (deed) shut(deed.run);
  };
  const mark = (at: number) => {
    const typed = field.value.trim();
    found = [...deeds.filter(({ name }) => name.toLowerCase().includes(typed.toLowerCase())), ...(typed ? named(typed) : [])];
    marked = found.length ? (at + found.length) % found.length : 0;
    const options = found.map((deed, place) =>
      h(
        "div",
        { id: `deed-${place}`, role: "option", "aria-selected": String(place === marked), click: () => run(deed) },
        h("span", {}, deed.name),
        deed.key && h("kbd", {}, deed.key),
      ),
    );
    list.replaceChildren(...options);
    none.textContent = options.length ? "" : "Nothing by that name.";
    field.setAttribute("aria-expanded", String(options.length > 0));
    field.setAttribute("aria-activedescendant", options.length ? `deed-${marked}` : "");
    options[marked]?.scrollIntoView({ block: "nearest" });
  };
  mark(0);
  open("Everything else", h("div", { class: "palette" }, field, list, none), (event) => {
    const moves: Record<string, () => void> = {
      ArrowDown: () => mark(marked + 1),
      ArrowUp: () => mark(marked - 1),
      Enter: () => run(found[marked]),
    };
    const move = moves[event.key];
    if (!move || event.isComposing) return;
    event.preventDefault();
    move();
  });
}
