import { button, h, type Child } from "./dom.ts";
import { linkTo } from "./links.ts";
import { keyOf, openPage } from "./server.ts";
import type { Artifact, Finished, Made, Open, State } from "./types.ts";

const SETTLES_WITHIN = 1200;
const LOADS_WITHIN = 8000;
const LOOKS_EVERY = 250;
const RELEASE = /https:\/\/[^\s)>\]"'`]+\/releases\/tag\/([\w.+-]*\w)/g;

export interface Shell {
  show(open: Open): void;
  close(): void;
  tell(why: string): void;
}

type Look =
  | { kind: "release"; name: string; href: string }
  | { kind: "change"; name: string; href: string }
  | { kind: "page"; artifact: Artifact };

export interface Thing extends Finished {
  title: string;
  look: Look | null;
  isMade: boolean;
  others: { pages: Artifact[]; changes: string[] };
}

function numberOf(change: string): string {
  const [number] = change.match(/\d+(?=\D*$)/) ?? [];
  return number ? `#${number}` : "change";
}

function releaseOf({ results, changes }: Made): Look | null {
  const isItsOwn = (href: string) => !changes.length || changes.some((change) => change.startsWith(href.slice(0, href.indexOf("/releases/tag/") + 1)));
  const [href, name] = [...results.join("\n").matchAll(RELEASE)].find(([href]) => isItsOwn(href)) ?? [];
  return href && name ? { kind: "release", name: name.replace(/^v(?=\d)/, ""), href } : null;
}

function lookOf(one: Made, all: Artifact[]): Look | null {
  const pages = all.filter(({ task }) => one.tasks.includes(task));
  const release = releaseOf(one);
  if (release) return release;
  const made = pages.find(({ questions }) => !questions.length);
  if (made) return { kind: "page", artifact: made };
  const change = one.changes.at(-1);
  if (change) return { kind: "change", name: numberOf(change), href: change };
  return pages[0] ? { kind: "page", artifact: pages[0] } : null;
}

export function thingOf(one: Finished, state: State): Thing {
  const pages = state.artifacts.filter(({ task, copies, links }) => one.tasks.includes(task) && (copies.length > 0 || links.length > 0));
  const made = wentWell(one) ? null : lookOf(one.made, pages);
  const look = made ?? lookOf(one, pages);
  return {
    ...one,
    title: one.request.charAt(0).toUpperCase() + one.request.slice(1),
    look,
    isMade: wentWell(one) ? !!look || one.marked : !!made,
    others: {
      pages: pages.filter((page) => look?.kind !== "page" || page !== look.artifact),
      changes: one.changes.filter((change) => look?.kind !== "change" || change !== look.href),
    },
  };
}

export function wentWell({ ended }: Finished): boolean {
  return ended === "done" || ended === "nothing to do";
}

export function inWords(thing: Thing): string {
  const [result = ""] = thing.results;
  return [`${thing.title}: ${thing.ended}.`, result, ...thing.limits.map((limit) => `Limit: ${limit}`)].filter(Boolean).join(" ");
}

function isPicture(element: Element | null): boolean {
  return !!element?.closest(".picture");
}

export function keepFocusFromPictures(): void {
  let mine: HTMLElement | null = null;
  document.addEventListener("focusin", ({ target }) => {
    if (target instanceof HTMLElement && !isPicture(target)) mine = target;
  });
  document.addEventListener("focusout", () =>
    setTimeout(() => {
      if (document.activeElement === document.body) mine = null;
    }),
  );
  window.addEventListener("blur", () =>
    setTimeout(() => {
      const taken = document.activeElement;
      if (!(taken instanceof HTMLElement) || !isPicture(taken)) return;
      const back = mine;
      taken.blur();
      if (back?.isConnected) back.focus({ preventScroll: true });
    }),
  );
}

let last = Promise.resolve();

function load(frame: HTMLIFrameElement, key: string): Promise<void> {
  return new Promise((loaded) => {
    if (!frame.isConnected) return loaded();
    const end = () => {
      clearTimeout(late);
      clearInterval(watch);
      close();
      loaded();
    };
    const late = setTimeout(end, LOADS_WITHIN);
    const watch = setInterval(() => frame.isConnected || end(), LOOKS_EVERY);
    const close = openPage(
      key,
      "page-small",
      ({ url }) => {
        if (frame.src) return;
        const settled = () => {
          frame.classList.add("loaded");
          end();
        };
        frame.addEventListener("load", () => setTimeout(settled, SETTLES_WITHIN), { once: true });
        frame.src = url;
      },
      end,
    );
  });
}

function livePage(key: string): HTMLIFrameElement {
  const frame = h("iframe", { inert: true, tabindex: "-1", "aria-hidden": "true", referrerpolicy: "no-referrer", "data-page": key });
  last = last.then(() => load(frame, key));
  return frame;
}

function sketch(): HTMLElement {
  return h("i", { class: "sketch" }, h("i"), h("i"), h("i"), h("i"));
}

export function picture({ look, marked }: Thing, isLive = false): HTMLElement {
  const isMarked = marked ? " marked" : "";
  if (!look) return h("span", { class: `picture none${isMarked}` }, h("i", { class: "spark" }));
  if (look.kind !== "page") return h("span", { class: `picture ${look.kind}${isMarked}` }, h("b", {}, look.name));
  const { task, id, copies } = look.artifact;
  const copy = copies.at(-1);
  if (copy?.picture) {
    const image = h("img", { src: copy.url, alt: "", loading: "lazy" });
    image.addEventListener("error", () => image.remove());
    return h("span", { class: `picture page${isMarked}` }, sketch(), image);
  }
  const page = isLive && copy && !copy.markdown && livePage(keyOf(task, id, copy.revision));
  return h("span", { class: `picture page${isMarked}` }, sketch(), page);
}

export function tile(thing: Thing, isLive: boolean, shell: Shell): HTMLElement {
  const words = inWords(thing);
  const made = button("tile", () => shell.show({ what: "thing", request: thing.request }), picture(thing, isLive), h("span", {}, thing.title));
  made.title = words;
  made.setAttribute("aria-label", words);
  return made;
}

export function time(at: number): string {
  const when = new Date(at);
  const isToday = when.toDateString() === new Date().toDateString();
  return isToday
    ? when.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })
    : when.toLocaleDateString([], { day: "numeric", month: "short" });
}

export function outside(kind: string, href: string, words: string): HTMLElement {
  const link = linkTo(href, words, words) ?? h("span", {}, words);
  link.classList.add(kind);
  return link;
}

export function pageButton(kind: string, { task, id }: Artifact, words: string, shell: Shell): Child {
  return button(kind, () => shell.show({ what: "artifact", task, id }), words);
}
