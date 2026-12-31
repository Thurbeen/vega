import { part } from "./dom.ts";

const MARKDOWN_ADDRESS = /\]\([^)]*\)/g;
const LIT_FOR = 1600;
const NOT_THE_TEXT = ".copy, .ask-decision, .pins, a > .target";

interface Letters {
  text: string;
  from: { node: Text; at: number }[];
}

function isLetter(sign: string): boolean {
  return /[\p{L}\p{N}]/u.test(sign);
}

function lettersOf(text: string): string {
  return [...text].filter(isLetter).join("").toLowerCase();
}

function lettersIn(place: HTMLElement): Letters {
  const walker = document.createTreeWalker(place, NodeFilter.SHOW_TEXT);
  const from: Letters["from"] = [];
  let text = "";
  while (walker.nextNode()) {
    const node = walker.currentNode as Text;
    if (node.parentElement?.closest(NOT_THE_TEXT)) continue;
    let at = 0;
    for (const sign of node.data) {
      if (isLetter(sign)) {
        const lower = sign.toLowerCase();
        text += lower;
        for (let unit = 0; unit < lower.length; unit += 1) from.push({ node, at });
      }
      at += sign.length;
    }
  }
  return { text, from };
}

function blockOf(place: HTMLElement, node: Node): HTMLElement | null {
  const inside = node.parentElement?.closest<HTMLElement>("p, li, h1, h2, h3, h4, tr, blockquote, .code, .flow, .dec") ?? null;
  return inside && place.contains(inside) ? inside : null;
}

export function finder(): (quote: string) => HTMLElement | null {
  const { text, from } = lettersIn(part("document"));
  const holding = (quote: string) => {
    const wanted = lettersOf(quote);
    const first = wanted ? from[text.indexOf(wanted)] : undefined;
    return first ? blockOf(part("document"), first.node) : null;
  };
  return (quote) => holding(quote) ?? holding(quote.replace(MARKDOWN_ADDRESS, "]"));
}

export function blockWith(quote: string): HTMLElement | null {
  return finder()(quote);
}

export function light(block: HTMLElement): void {
  block.scrollIntoView({ block: "center" });
  block.classList.add("lit");
  setTimeout(() => block.classList.remove("lit"), LIT_FOR);
}
