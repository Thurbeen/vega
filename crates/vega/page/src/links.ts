import { type Child, h } from "./dom.ts";

const ADDRESS = /\bhttps?:\/\/(?:(?!\]\()[^\s<>"'`“”‘’‹›…|\\])+/gi;
const ENDS_A_SENTENCE = ".,;:!?*_~";
const LOOKS_LIKE_AN_ADDRESS = /:\/\/|^[\w-]+(\.[\w-]+)+\//;
const WAS_CUT = /^(…|\.\.\.)/;
const PAIRS: Record<string, string> = { ")": "(", "]": "[", "}": "{" };

function withoutItsSentence(found: string): string {
  const signs = new Map<string, number>();
  const count = (sign: string) => signs.get(sign) ?? 0;
  for (const sign of found) signs.set(sign, count(sign) + 1);
  const closesNothing = (sign: string) => count(sign) > count(PAIRS[sign] ?? sign);
  let end = found.length;
  for (let last = found.charAt(end - 1); ENDS_A_SENTENCE.includes(last) || closesNothing(last); last = found.charAt(end - 1)) {
    signs.set(last, count(last) - 1);
    end -= 1;
  }
  return found.slice(0, end);
}

function webAddress(text: string): URL | null {
  const url = URL.canParse(text) ? new URL(text) : null;
  return url && ["http:", "https:"].includes(url.protocol) ? url : null;
}

function targetBeside(words: string, url: URL): string {
  if (url.username || url.password) return url.host;
  const isSaid = webAddress(words)?.href === url.href && words.toLowerCase().startsWith(url.origin);
  if (isSaid) return "";
  return LOOKS_LIKE_AN_ADDRESS.test(words) ? url.href : url.host;
}

export function linkTo(address: string, words: string, ...drawn: Child[]): HTMLElement | null {
  const url = webAddress(address);
  if (!url) return null;
  const target = targetBeside(words.trim(), url);
  return h(
    "a",
    { href: url.href, target: "_blank", rel: "noreferrer noopener", title: url.href },
    ...drawn,
    target && h("small", { class: "target" }, ` (${target})`),
  );
}

export function linked(text: string): (Node | string)[] {
  const parts: (Node | string)[] = [];
  let from = 0;
  for (const { 0: found, index } of text.matchAll(ADDRESS)) {
    const address = withoutItsSentence(found);
    const end = index + address.length;
    const link = WAS_CUT.test(text.slice(end, end + 3)) ? null : linkTo(address, address, address);
    if (!link) continue;
    parts.push(text.slice(from, index), link);
    from = end;
  }
  return [...parts, text.slice(from)].filter((part) => part !== "");
}

function wordsIn(place: Node): string {
  const texts = document.createTreeWalker(place, NodeFilter.SHOW_TEXT);
  const words: string[] = [];
  while (texts.nextNode()) words.push(texts.currentNode.textContent?.trim() ?? "");
  return words.join(" ");
}

export function besideItsLinks(press: HTMLButtonElement): HTMLElement {
  if (!press.querySelector("a")) return press;
  const card = h("div", { class: `${press.className} with-links` }, ...press.childNodes);
  press.className = "press";
  press.setAttribute("aria-label", wordsIn(card));
  card.prepend(press);
  return card;
}
