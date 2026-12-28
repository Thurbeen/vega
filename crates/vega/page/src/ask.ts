import type { Desk } from "./cards.ts";
import { button, h, isField, part, redraw } from "./dom.ts";
import { act } from "./server.ts";
import type { Exchange } from "./types.ts";

const LONGEST_QUOTE = 600;
const SHOWN_QUOTE = 90;
const LETTERS_IN_A_LINE = 80;
const MOST_LINES = 16;

export interface Reading {
  task: string;
  artifact: string;
  revision: number;
  kind: "plan" | "document";
  onPage: boolean;
  decision: { name: string; propose: (text: string) => void } | null;
}

interface Document {
  task: string;
  id: string;
}

interface Asking {
  at: number;
  quote: string;
}

let now: Reading | null = null;
let shell: Desk | null = null;
let asked: Exchange[] = [];
let asking: Asking | null = null;
let typed = "";
let open: Document | null = null;
let typedOn: Document | null = null;
let selected: Asking | null = null;
const comments = new Map<string, string>();
const costs = new Set<string>();
const followed = new Set<string>();
const onTheirWay = new Set<string>();

const here = button("ask-here", () => selected && openQuestion(selected), "Ask");
here.hidden = true;
here.addEventListener("mousedown", (event) => event.preventDefault());
part("review").append(here);

function same(a: Document | null, b: Document | null): boolean {
  return a?.task === b?.task && a?.id === b?.id;
}

export function leaveReader(): void {
  if (open) void act({ op: "leave", task: open.task, artifact: open.id });
  open = null;
  now = null;
  asking = null;
  here.hidden = true;
}

function blocksOf(place: HTMLElement): HTMLElement[] {
  return [...place.children].filter((child): child is HTMLElement => child instanceof HTMLElement && !child.classList.contains("asked"));
}

function short(text: string): string {
  return text.length > SHOWN_QUOTE ? `${text.slice(0, SHOWN_QUOTE - 1)}…` : text;
}

function about(reading: Reading, quote: string): (Node | string)[] {
  return quote ? ["on ", h("q", {}, short(quote))] : [`about this ${reading.kind}`];
}

function typesIn<T extends HTMLInputElement | HTMLTextAreaElement>(field: T, keep: (text: string) => void, send: (text: string) => Promise<void>, close: () => void): T {
  field.readOnly = onTheirWay.has(field.name);
  field.addEventListener("input", () => keep(field.value));
  const sendOnce = async () => {
    if (!field.value.trim() || onTheirWay.has(field.name)) return;
    onTheirWay.add(field.name);
    field.readOnly = true;
    await send(field.value);
    onTheirWay.delete(field.name);
    drawAll();
  };
  field.addEventListener("keydown", (event) => {
    const { key, isComposing, shiftKey } = event as KeyboardEvent;
    if (key === "Escape") {
      event.stopPropagation();
      close();
    } else if (key === "Enter" && !shiftKey && !isComposing) {
      event.preventDefault();
      void sendOnce();
    }
  });
  return field;
}

function questionBox(reading: Reading, { at, quote }: Asking): HTMLElement {
  const send = async (text: string) => {
    const { task, artifact, revision } = reading;
    const why = await act({ op: "ask", task, artifact, revision, at, quote, text });
    shell?.tell(why);
    if (!why) closeQuestion();
  };
  const input = h("input", { type: "text", name: "ask", autocomplete: "off", "aria-label": "Your question", placeholder: "Ask, then Enter" });
  input.value = typed;
  typesIn(input, (text) => (typed = text), send, closeQuestion);
  return h(
    "div",
    { class: "ask" },
    h("small", {}, "Quick question ", ...about(reading, quote), ` · a small reader that has only this ${reading.kind}; not in Fleet's record`),
    input,
  );
}

function linesOf(text: string): number {
  const lines = text.split("\n").reduce((count, line) => count + 1 + Math.floor(line.length / LETTERS_IN_A_LINE), 0);
  return Math.min(MOST_LINES, lines + 1);
}

function commentBox(reading: Reading, exchange: Exchange): HTMLElement {
  const { task, artifact, revision, quote, id } = exchange;
  const close = () => {
    comments.delete(id);
    drawAll();
  };
  const send = async (text: string) => {
    const why = await act({ op: "comment", task, artifact, revision, exchange: id, quote, text });
    shell?.tell(why);
    if (!why) close();
  };
  const field = h("textarea", { name: `comment-${id}`, "aria-label": `Your comment to ${task}` });
  field.value = comments.get(id) ?? "";
  field.rows = linesOf(field.value);
  typesIn(field, (text) => comments.set(id, text), send, close);
  return h("div", { class: "comment" }, h("small", {}, `Comment to ${task} `, ...about(reading, quote), " · read it, change it, then Enter"), field);
}

function answerOf(reading: Reading, exchange: Exchange): string {
  if (exchange.stage === "waiting") return `Reading the ${reading.kind}…`;
  if (exchange.stage === "silent") return `The ${reading.kind} does not say. ${exchange.task}, who wrote it, may know.`;
  return exchange.answer;
}

function sourceOf(reading: Reading, { stage, source }: Exchange): Node | null {
  if (stage !== "said") return null;
  if (!source) return h("small", { class: "unsure" }, `Unsure: no passage of the ${reading.kind} backs this answer.`);
  const from = { artifact: `the ${reading.kind}`, decisions: "the decisions", changes: "what changed between revisions", brief: "the brief of the Task" };
  return h("small", {}, `From ${from[source.part]}: `, h("q", {}, source.quote));
}

function costOf({ usage }: Exchange): string {
  const n = (count: number) => count.toLocaleString("en-US");
  const dollars = (usage.microDollars / 1e6).toFixed(4);
  return `${n(usage.read)} tokens read, ${n(usage.cached)} of them from the cache; ${n(usage.written)} written. $${dollars} at list price; on a subscription it counts against your usage instead.`;
}

function draft(reading: Reading, exchange: Exchange): string {
  if (exchange.stage !== "said") return exchange.question;
  return `${exchange.question}\n\nA quick reader answered from the ${reading.kind}: ${exchange.answer}`;
}

function exchangeCard(reading: Reading, exchange: Exchange): HTMLElement {
  const { id, stage, task, sent } = exchange;
  const settled = stage !== "waiting";
  const { decision } = reading;
  const pass = () => {
    comments.set(id, draft(reading, exchange));
    drawAll();
    document.querySelector<HTMLTextAreaElement>(`textarea[name="comment-${CSS.escape(id)}"]`)?.focus();
  };
  const showCost = () => {
    if (!costs.delete(id)) costs.add(id);
    drawAll();
  };
  return h(
    "div",
    { class: `ask ${stage}`, "data-exchange": id },
    h("small", {}, "Quick question ", ...about(reading, exchange.quote), exchange.revision !== reading.revision && ` · in revision ${exchange.revision}`),
    h("b", {}, exchange.question),
    h("div", { class: "answer", role: "status" }, answerOf(reading, exchange)),
    sourceOf(reading, exchange),
    costs.has(id) && h("small", {}, costOf(exchange)),
    sent && h("small", { class: "state" }, `Sent to ${task} as a comment. Its answer comes to the conversation.`),
    comments.has(id) && commentBox(reading, exchange),
    h(
      "div",
      { class: "acts" },
      stage === "said" && decision && button("link", () => decision.propose(exchange.answer), `Use as my own words for “${decision.name}”`),
      settled && !sent && !comments.has(id) && button("link", pass, stage === "said" ? `Send as a comment to ${task}` : `Ask ${task}`),
      stage === "said" && button("link", showCost, "Cost"),
      button("link", () => void act({ op: "drop", exchange: id }).then((why) => shell?.tell(why)), "Drop"),
    ),
  );
}

function drawAt(place: HTMLElement, reading: Reading, at: number | null): void {
  const mine = asked.filter((one) => at === null || one.at === at);
  const open = asking && (at === null || asking.at === at) ? asking : null;
  const key = [reading, open, mine, mine.map(({ id }) => [comments.has(id), costs.has(id)]), [...onTheirWay]];
  redraw(place, key, () => [...mine.map((one) => exchangeCard(reading, one)), open && questionBox(reading, open)]);
}

function drawAll(): void {
  if (!now) return;
  if (now.onPage) {
    const ask = () => openQuestion({ at: 0, quote: "" });
    const line = part("page").querySelector<HTMLElement>(".about");
    if (line && !line.querySelector("button")) line.append(" ", button("link", ask, "Ask about it"));
    const place = part("page").querySelector<HTMLElement>(".asked");
    if (place) drawAt(place, now, null);
    return;
  }
  const blocks = blocksOf(part("document"));
  const last = blocks.length - 1;
  if (last < 0) return;
  const inside = (at: number) => Math.min(at, last);
  asked = asked.map((one) => ({ ...one, at: inside(one.at) }));
  asking = asking && { ...asking, at: inside(asking.at) };
  const wanted = new Set([...asked.map((one) => one.at), ...(asking ? [asking.at] : [])]);
  for (const place of part("document").querySelectorAll<HTMLElement>(":scope > .asked")) {
    if (!wanted.has(Number(place.dataset.at))) place.remove();
  }
  for (const at of wanted) {
    const block = blocks[at];
    let place = part("document").querySelector<HTMLElement>(`:scope > .asked[data-at="${at}"]`);
    if (!place && block) {
      place = h("div", { class: "asked", "data-at": String(at) });
      block.after(place);
    }
    if (place) drawAt(place, now, at);
  }
}

export function drawAsked(document: Document | undefined, reading: Reading | null, all: Exchange[], desk: Desk): void {
  const shown = document ? { task: document.task, id: document.id } : null;
  if (!same(shown, open)) {
    leaveReader();
    open = shown;
    here.hidden = true;
  }
  if (shown && !same(shown, typedOn)) {
    typed = "";
    typedOn = shown;
  }
  now = reading;
  shell = desk;
  const mine = all.filter((one) => one.task === now?.task && one.artifact === now.artifact);
  for (const { id, stage } of mine) if (stage === "waiting") followed.add(id);
  asked = mine.filter(({ id, revision }) => revision === now?.revision || followed.has(id) || comments.has(id));
  drawAll();
}

function openQuestion(about: Asking): void {
  asking = about;
  here.hidden = true;
  drawAll();
  const input = document.querySelector<HTMLInputElement>('#review input[name="ask"]');
  input?.focus({ preventScroll: true });
  input?.closest(".ask")?.scrollIntoView({ block: "nearest" });
}

function closeQuestion(): void {
  asking = null;
  typed = "";
  drawAll();
  part("document").focus({ preventScroll: true });
}

function blockInView(): number {
  const top = part("document").getBoundingClientRect().top;
  const at = blocksOf(part("document")).findIndex((block) => block.getBoundingClientRect().bottom > top);
  return Math.max(0, at);
}

function selection(): (Asking & { box: DOMRect }) | null {
  const chosen = getSelection();
  const quote = chosen?.toString().replace(/\s+/g, " ").trim().slice(0, LONGEST_QUOTE);
  if (!chosen?.rangeCount || !quote) return null;
  const range = chosen.getRangeAt(0);
  const at = blocksOf(part("document")).findIndex((block) => block.contains(range.startContainer));
  return at < 0 ? null : { at, quote, box: range.getBoundingClientRect() };
}

function offerToAsk(): void {
  const found = now && !now.onPage ? selection() : null;
  selected = found;
  here.hidden = !found;
  if (!found) return;
  const frame = part("review").getBoundingClientRect();
  const above = found.box.top - frame.top - here.offsetHeight - 6;
  here.style.top = `${Math.max(part("document").offsetTop + 4, above)}px`;
  here.style.left = `${Math.min(Math.max(8, found.box.left - frame.left), frame.width - here.offsetWidth - 8)}px`;
}

export function askByKey(event: KeyboardEvent): boolean {
  const typing = isField(event.target);
  if (event.key !== "?" || event.ctrlKey || event.metaKey || event.altKey || typing || !now) return false;
  event.preventDefault();
  const found = now.onPage ? null : selection();
  openQuestion(found ? { at: found.at, quote: found.quote } : { at: now.onPage ? 0 : blockInView(), quote: "" });
  return true;
}

part("document").addEventListener("mouseup", () => setTimeout(offerToAsk));
part("document").addEventListener("keyup", offerToAsk);
part("document").addEventListener("scroll", () => (here.hidden = true));
document.addEventListener("selectionchange", () => {
  if (getSelection()?.isCollapsed) here.hidden = true;
});
