import { button, h } from "./dom.ts";
import { linked, linkTo } from "./links.ts";
import type { Block, Span } from "./types.ts";

export interface Around {
  base?: string;
  open?: (path: string) => (() => void) | null;
  decision?: (id: string) => HTMLElement | null;
  isInLink?: boolean;
}

type Drawings = { [K in Block["kind"]]: (block: Extract<Block, { kind: K }>, around: Around) => Node };

const HEADINGS = ["h1", "h2", "h3", "h4"] as const;

export function words(spans: Span[]): string {
  return spans
    .map((span) => {
      if ("text" in span) return span.text;
      if ("spans" in span) return words(span.spans);
      return span.kind === "image" ? span.alt : " ";
    })
    .join("");
}

function picture(src: string, base: string | undefined): string | null {
  if (!base || !URL.canParse(src, base)) return null;
  const found = new URL(src, base).href;
  return found.startsWith(new URL(".", base).href) ? found : null;
}

function showsPicture(inside: (Node | string)[]): boolean {
  return inside.some((one) => one instanceof Element && (one.matches("img") || !!one.querySelector("img")));
}

function link(span: Extract<Span, { kind: "link" }>, around: Around): Node {
  const inside = inline(span.spans, { ...around, isInLink: true });
  const outside = linkTo(span.href, showsPicture(inside) ? "" : words(span.spans), ...inside);
  if (outside) return outside;
  const open = around.open?.(span.href);
  return open ? button("link", open, ...inside) : h("span", { title: span.href }, ...inside);
}

function text(said: string, { isInLink }: Around): (Node | string)[] {
  return isInLink ? [said] : linked(said);
}

function inline(spans: Span[], around: Around): (Node | string)[] {
  return spans.flatMap((span) => {
    switch (span.kind) {
      case "text":
        return text(span.text, around);
      case "code":
        return h("code", {}, ...text(span.text, around));
      case "strong":
        return h("strong", {}, ...inline(span.spans, around));
      case "em":
        return h("em", {}, ...inline(span.spans, around));
      case "struck":
        return h("s", {}, ...inline(span.spans, around));
      case "link":
        return link(span, around);
      case "image": {
        const src = picture(span.src, around.base);
        return src ? h("img", { src, alt: span.alt }) : h("em", {}, span.alt || span.src);
      }
      case "break":
        return h("br");
    }
  });
}

async function copy(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    const kept = h("textarea", { "aria-hidden": "true" });
    kept.value = text;
    document.body.append(kept);
    kept.select();
    const copied = document.execCommand("copy");
    kept.remove();
    return copied;
  }
}

export function code(text: string): HTMLElement {
  const press: HTMLButtonElement = button(
    "copy",
    () => void copy(text).then((done) => (press.textContent = done ? "Copied" : "Select and copy")),
    "Copy",
  );
  return h("div", { class: "code" }, ...linked(text), press);
}

const DRAWINGS: Drawings = {
  heading: ({ level, spans }, around) =>
    h(HEADINGS[Math.min(level, HEADINGS.length) - 1] ?? "h4", {}, ...inline(spans, around)),
  para: ({ spans }, around) => {
    const [only] = spans;
    if (spans.length === 1 && only?.kind === "image" && picture(only.src, around.base)) {
      return h("figure", {}, ...inline(spans, around), only.alt && h("figcaption", {}, only.alt));
    }
    return h("p", {}, ...inline(spans, around));
  },
  list: ({ start, items }, around) => {
    const lines = items.map((item) => h("li", {}, ...draw(item, around)));
    return start === undefined ? h("ul", {}, ...lines) : h("ol", { start: String(start) }, ...lines);
  },
  quote: ({ blocks }, around) => h("blockquote", {}, ...draw(blocks, around)),
  code: ({ text }) => code(text),
  table: ({ rows }, around) => {
    const [head = [], ...body] = rows;
    const row = (cells: Span[][], tag: "th" | "td") =>
      h("tr", {}, ...cells.map((cell) => h(tag, {}, ...inline(cell, around))));
    const titled = head.some((cell) => words(cell).trim());
    const pictures = body.length > 0 && body.flat().every(([only, more]) => only?.kind === "image" && !more);
    if (pictures) {
      const cells = body.flatMap((r) => r.map((cell, at) => h("div", {}, words(head[at] ?? []), ...inline(cell, around))));
      return h("div", { class: "pictures" }, ...cells);
    }
    return h("div", { class: "scroll" }, h("table", {}, titled && row(head, "th"), ...body.map((r) => row(r, "td"))));
  },
  flow: ({ nodes }) =>
    h("div", { class: "flow" }, ...nodes.flatMap((node, at) => [at > 0 && h("i", {}, "→"), h("span", {}, ...linked(node))])),
  rule: () => h("hr"),
  decision: ({ id }, around) => around.decision?.(id) ?? document.createTextNode(""),
};

export function draw(blocks: Block[], around: Around): Node[] {
  return blocks.map((block) => (DRAWINGS[block.kind] as (block: Block, around: Around) => Node)(block, around));
}
