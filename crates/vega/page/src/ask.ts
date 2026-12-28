import type { Desk } from "./cards.ts";
import { button, h, isField, part, redraw } from "./dom.ts";
import { blockWith, light } from "./passage.ts";
import { act } from "./server.ts";
import type { Exchange, Source } from "./types.ts";

const LONGEST_QUOTE = 600;
const SHOWN_QUOTE = 160;
const LETTERS_IN_A_LINE = 44;
const MOST_LINES = 16;
const NARROWEST = 320;
const WIDEST_SHARE = 0.45;
const NEAR_THE_END = 60;
const KEY_STEP = 20;

interface Subject {
  id: string;
  name: string;
  question: string;
}

export interface Reading {
  task: string;
  artifact: string;
  revision: number;
  kind: "plan" | "document";
  onPage: boolean;
  decisions: Subject[];
  next: string | null;
  propose: (id: string, text: string) => void;
}

interface Document {
  task: string;
  id: string;
}

let now: Reading | null = null;
let shell: Desk | null = null;
let asked: Exchange[] = [];
let open: Document | null = null;
let typedOn: Document | null = null;
let prepared = "";
let isOpen = false;
let tab: "text" | "pane" = "text";
let quoted = "";
let selected = "";
let isAsking = false;
let isDragging = false;
let hasWidth = false;
let followsTheEnd = true;
const comments = new Map<string, string>();
const costs = new Set<string>();
const onTheirWay = new Set<string>();

const stream = part("stream");
const question = part<HTMLTextAreaElement>("question");
const here = button("ask-here", () => openPane(selected), "Ask");
here.hidden = true;
here.addEventListener("mousedown", (event) => event.preventDefault());
part("review").append(here);

function same(a: Document | null, b: Document | null): boolean {
  return a?.task === b?.task && a?.id === b?.id;
}

function inOneLine(text: string): string {
  const line = text.replace(/\s+/g, " ").trim();
  return [...line].slice(0, LONGEST_QUOTE).join("");
}

function short(text: string): string {
  return text.length > SHOWN_QUOTE ? `${text.slice(0, SHOWN_QUOTE - 1)}…` : text;
}

export function isPaneOpen(): boolean {
  return isOpen && !!now;
}

export function leaveReader(): void {
  if (open) void act({ op: "leave", task: open.task, artifact: open.id });
  open = null;
  now = null;
  prepared = "";
  tab = "text";
  here.hidden = true;
  forgetIdlePassage();
}

function forgetIdlePassage(): void {
  if (!question.value.trim()) quoted = "";
}

function prepareReader(): void {
  if (!now) return;
  const { task, artifact, revision } = now;
  prepared = `${task}/${artifact}/${revision}`;
  void act({ op: "read", task, artifact, revision });
}

function openPane(about: string): void {
  if (!now) return;
  if (about) quoted = about;
  isOpen = true;
  tab = "pane";
  followsTheEnd = true;
  here.hidden = true;
  prepareReader();
  shell?.redraw();
  question.focus({ preventScroll: true });
}

export function closePane(): boolean {
  if (!isPaneOpen()) return false;
  isOpen = false;
  tab = "text";
  forgetIdlePassage();
  shell?.redraw();
  part("document").focus({ preventScroll: true });
  return true;
}

export function askButton(): HTMLElement | null {
  if (!now) return null;
  const press = button("ask-open", () => void (closePane() || openPane("")), "Ask", h("kbd", {}, "?"));
  press.setAttribute("aria-pressed", String(isPaneOpen()));
  return press;
}

export function askAboutDecision(asks: string): void {
  openPane(inOneLine(asks));
}

function decisionAsked(quote: string): Subject | undefined {
  return now?.decisions.find((one) => quote && inOneLine(one.question) === quote);
}

function cardOf(decision: string | null | undefined): HTMLElement | null {
  if (!decision) return null;
  return part("document").querySelector<HTMLElement>(`[data-decision="${CSS.escape(decision)}"]`);
}

function goTo(block: HTMLElement | null): void {
  tab = "text";
  drawFrame();
  if (block) light(block);
  else shell?.tell(`Revision ${now?.revision} does not show this passage.`);
}

function quoteButton(text: string, before: string, find: () => HTMLElement | null): HTMLElement {
  const shown = `${before}${short(text)}`;
  return now?.onPage ? h("div", { class: "quote" }, shown) : button("quote", () => goTo(find()), shown);
}

function placeOf({ part, quote, decision }: Source): HTMLElement | null {
  return part === "artifact" ? (blockWith(quote) ?? cardOf(decision)) : (cardOf(decision) ?? blockWith(quote));
}

function linesOf(text: string): number {
  const lines = text.split("\n").reduce((count, line) => count + 1 + Math.floor(line.length / LETTERS_IN_A_LINE), 0);
  return Math.min(MOST_LINES, lines + 1);
}

function commentBox(exchange: Exchange): HTMLElement {
  const { task, artifact, revision, quote, id } = exchange;
  const close = () => {
    comments.delete(id);
    drawStream();
  };
  const send = async (text: string) => {
    if (!text.trim() || onTheirWay.has(id)) return;
    onTheirWay.add(id);
    field.readOnly = true;
    const why = await act({ op: "comment", task, artifact, revision, exchange: id, quote, text });
    onTheirWay.delete(id);
    shell?.tell(why);
    if (!why) comments.delete(id);
    drawStream();
  };
  const field = h("textarea", { name: `comment-${id}`, "aria-label": `Your comment to ${task}` });
  field.value = comments.get(id) ?? "";
  field.rows = linesOf(field.value);
  field.readOnly = onTheirWay.has(id);
  field.addEventListener("input", () => comments.set(id, field.value));
  onKeys(field, () => void send(field.value), close);
  return h("div", { class: "comment" }, h("small", {}, `Comment to ${task} · read it, change it, then Enter`), field);
}

function onKeys(field: HTMLTextAreaElement, send: () => void, close: () => void): void {
  field.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      event.stopPropagation();
      close();
    } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
      event.preventDefault();
      send();
    }
  });
}

function answerOf(kind: string, exchange: Exchange): string {
  if (exchange.stage === "waiting") return exchange.answer || `Reading the ${kind}…`;
  if (exchange.stage === "silent") return `The ${kind} does not say. ${exchange.task}, who wrote it, may know.`;
  return exchange.answer;
}

function sourceOf(kind: string, { stage, source }: Exchange): Node | null {
  if (stage !== "said") return null;
  if (!source) return h("small", { class: "unsure" }, `Unsure: no passage of the ${kind} backs this answer.`);
  const from = { artifact: `the ${kind}`, decisions: "the decisions", changes: "what changed between revisions", brief: "the brief of the Task" };
  const before = `From ${from[source.part]}: `;
  const isShown = source.part === "artifact" || source.part === "decisions";
  return isShown ? quoteButton(source.quote, before, () => placeOf(source)) : h("div", { class: "quote" }, `${before}${source.quote}`);
}

function costOf({ usage }: Exchange): string {
  const n = (count: number) => count.toLocaleString("en-US");
  const dollars = (usage.microDollars / 1e6).toFixed(4);
  return `${n(usage.read)} tokens read, ${n(usage.cached)} of them from the cache; ${n(usage.written)} written. $${dollars} at list price; on a subscription it counts against your usage instead.`;
}

function draft(kind: string, exchange: Exchange): string {
  if (exchange.stage !== "said") return exchange.question;
  return `${exchange.question}\n\nA quick reader answered from the ${kind}: ${exchange.answer}`;
}

function whoAnswers(kind: string, { firstWordMs }: Exchange): string {
  const waited = firstWordMs === null ? "" : ` · first word ${(firstWordMs / 1000).toFixed(1)} s`;
  return `quick reader · this ${kind} only${waited}`;
}

function message(reading: Reading, exchange: Exchange): (Node | null | false | undefined)[] {
  const { id, stage, task, sent, quote, revision } = exchange;
  const { kind } = reading;
  return [
    h(
      "div",
      { class: "meta" },
      h("span", { class: `mark${sent ? "" : " private"}` }, sent ? `sent to ${task}` : "only you"),
      revision !== reading.revision && h("small", {}, `in revision ${revision}`),
    ),
    quote ? quoteButton(quote, "", () => cardOf(decisionAsked(quote)?.id) ?? blockWith(quote)) : null,
    h("div", { class: "mine" }, exchange.question),
    h(
      "div",
      { class: `answer ${stage}` },
      h("small", { class: "who" }),
      h("div", { class: "words", role: "status", "aria-busy": String(stage === "waiting") }),
    ),
    sourceOf(kind, exchange),
    costs.has(id) && h("small", {}, costOf(exchange)),
    sent && h("small", {}, "Its answer comes to the conversation."),
    comments.has(id) && commentBox(exchange),
  ];
}

function offers(reading: Reading, exchange: Exchange): (Node | false | undefined)[] {
  const { id, stage, task, sent, quote } = exchange;
  const { kind } = reading;
  const subject = decisionAsked(quote) ?? reading.decisions.find((one) => one.id === reading.next);
  const pass = () => {
    comments.set(id, draft(kind, exchange));
    drawStream();
    document.querySelector<HTMLTextAreaElement>(`textarea[name="comment-${CSS.escape(id)}"]`)?.focus();
  };
  const showCost = () => {
    if (!costs.delete(id)) costs.add(id);
    drawStream();
  };
  return [
    stage === "said" && subject && button("link", () => now?.propose(subject.id, exchange.answer), `Use as my own words for “${subject.name}”`),
    stage !== "waiting" && !sent && !comments.has(id) && button("link", pass, stage === "said" ? `Make it a comment to ${task}` : `Ask ${task}`),
    stage === "said" && button("link", showCost, "Cost"),
  ];
}

function emptyExchange(id: string): HTMLElement {
  const drop = () => void act({ op: "drop", exchange: id }).then((why) => shell?.tell(why));
  const acts = h("div", { class: "acts" }, h("div", { class: "offers" }), button("link", drop, "Drop"));
  return h("div", { class: "exchange", "data-exchange": id }, h("div", { class: "told" }), acts);
}

function drawAnswer(item: HTMLElement, kind: string, exchange: Exchange): void {
  const arrives = exchange.stage === "waiting" && exchange.answer !== "";
  const said = answerOf(kind, exchange);
  const who = whoAnswers(kind, exchange);
  redraw(item.querySelector<HTMLElement>(".who")!, who, () => [who]);
  redraw(item.querySelector<HTMLElement>(".words")!, [said, arrives], () => [said, arrives && h("i", { class: "cursor" })]);
}

function keepingTheKeyboard(item: HTMLElement, draw: () => void): void {
  const pressed = item.contains(document.activeElement) ? document.activeElement : null;
  draw();
  if (!(pressed instanceof HTMLButtonElement) || pressed.isConnected) return;
  const again = [...item.querySelectorAll("button")].find((one) => one.textContent === pressed.textContent);
  again?.focus({ preventScroll: true });
}

function drawStream(): void {
  if (!now) return;
  const reading = now;
  const items = new Map([...stream.children].map((item) => [(item as HTMLElement).dataset.exchange ?? "", item as HTMLElement]));
  const wanted = asked.map((exchange) => {
    const { id } = exchange;
    const item = items.get(id) ?? emptyExchange(id);
    const settled = exchange.stage === "waiting" ? { ...exchange, answer: "", firstWordMs: null } : exchange;
    const shows = [reading, settled, comments.has(id), costs.has(id), onTheirWay.has(id)];
    keepingTheKeyboard(item, () => {
      redraw(item.querySelector<HTMLElement>(".told")!, shows, () => message(reading, exchange));
      redraw(item.querySelector<HTMLElement>(".offers")!, shows, () => offers(reading, exchange));
    });
    drawAnswer(item, reading.kind, exchange);
    return item;
  });
  const none = h("p", { class: "dim" }, `Ask anything about this ${reading.kind}. What you ask stays with you until you make it a comment.`);
  const shown = wanted.length ? wanted : [none];
  for (const item of [...stream.children]) if (!shown.includes(item as HTMLElement)) item.remove();
  shown.forEach((item, place) => {
    if (stream.children[place] !== item) stream.insertBefore(item, stream.children[place] ?? null);
  });
  keepTheEnd();
}

function keepTheEnd(): void {
  if (followsTheEnd) stream.scrollTop = stream.scrollHeight;
}

function isAtTheEnd(): boolean {
  return stream.scrollHeight - stream.scrollTop - stream.clientHeight < NEAR_THE_END;
}

function drawFrame(): void {
  const shows = isPaneOpen();
  part("pane").hidden = !shows;
  if (shows) part("review").dataset.pane = tab;
  else delete part("review").dataset.pane;
  if (!now || !shows) return;
  const { kind, onPage } = now;
  const text = part("tab-text");
  text.textContent = onPage ? "Page" : kind === "plan" ? "Plan" : "Document";
  text.setAttribute("aria-pressed", String(tab === "text"));
  const pane = part("tab-pane");
  pane.textContent = asked.length ? `Ask · ${asked.length}` : "Ask";
  pane.setAttribute("aria-pressed", String(tab === "pane"));
  redraw(part("pane-top"), kind, () => {
    const close = button("link", closePane, "Close");
    close.setAttribute("aria-label", "Close the pane");
    return [h("b", {}, `About this ${kind}`), h("span", { class: "space" }), close];
  });
  question.placeholder = `Ask about this ${kind}`;
  question.setAttribute("aria-label", "Your question");
  const subject = decisionAsked(quoted);
  redraw(part("passage"), [quoted, subject?.name], () => {
    if (!quoted) return [];
    const forget = button("link", () => {
      quoted = "";
      drawFrame();
      question.focus({ preventScroll: true });
    }, "×");
    forget.setAttribute("aria-label", "Ask without this passage");
    return [h("span", {}, subject ? `about the decision “${subject.name}”` : `on “${short(quoted)}”`), forget];
  });
}

function setWidth(width: number): void {
  hasWidth = true;
  edge.setAttribute("aria-valuenow", String(width));
  edge.setAttribute("aria-valuemax", String(within(Infinity)));
  part("review").style.setProperty("--pane", `${width}px`);
}

function drawWidth(width: number | null): void {
  if (width !== null && !hasWidth) setWidth(width);
}

export function drawAsked(document: Document | undefined, reading: Reading | null, all: Exchange[], width: number | null, desk: Desk): void {
  const shown = document ? { task: document.task, id: document.id } : null;
  if (!same(shown, open)) {
    leaveReader();
    open = shown;
  }
  if (shown && !same(shown, typedOn)) {
    question.value = "";
    quoted = "";
    typedOn = shown;
  }
  now = reading ?? now;
  shell = desk;
  asked = all.filter((one) => one.task === now?.task && one.artifact === now.artifact);
  if (isPaneOpen() && now && prepared !== `${now.task}/${now.artifact}/${now.revision}`) prepareReader();
  drawWidth(width);
  drawFrame();
  if (isPaneOpen()) drawStream();
}

async function ask(): Promise<void> {
  const text = question.value;
  if (!now || !text.trim() || isAsking) return;
  const { task, artifact, revision } = now;
  const quote = quoted;
  isAsking = true;
  question.readOnly = true;
  followsTheEnd = true;
  const why = await act({ op: "ask", task, artifact, revision, quote, text });
  isAsking = false;
  question.readOnly = false;
  shell?.tell(why);
  if (why) return;
  question.value = "";
  quoted = "";
  followsTheEnd = true;
  drawFrame();
  drawStream();
}

function selection(): { quote: string; box: DOMRect } | null {
  const chosen = getSelection();
  const quote = inOneLine(chosen?.toString() ?? "");
  if (!chosen?.rangeCount || !quote) return null;
  const range = chosen.getRangeAt(0);
  return part("document").contains(range.startContainer) ? { quote, box: range.getBoundingClientRect() } : null;
}

function offerToAsk(): void {
  const found = now && !now.onPage ? selection() : null;
  const isNew = found && found.quote !== selected;
  selected = found?.quote ?? "";
  here.hidden = !found;
  if (!found) return;
  if (isNew) prepareReader();
  const frame = part("review").getBoundingClientRect();
  const above = found.box.top - frame.top - here.offsetHeight - 6;
  here.style.top = `${Math.max(part("document").offsetTop + 4, above)}px`;
  here.style.left = `${Math.min(Math.max(8, found.box.left - frame.left), frame.width - here.offsetWidth - 8)}px`;
}

export function askByKey(event: KeyboardEvent): boolean {
  if (event.key !== "?" || event.ctrlKey || event.metaKey || event.altKey || isField(event.target) || !now) return false;
  event.preventDefault();
  openPane((!now.onPage && selection()?.quote) || "");
  return true;
}

export function showText(): void {
  showTab("text");
}

function showTab(shown: typeof tab): void {
  tab = shown;
  drawFrame();
  if (tab === "pane") question.focus({ preventScroll: true });
}

function dragged(event: PointerEvent): number {
  const wanted = part("pane").getBoundingClientRect().right - event.clientX;
  return within(wanted);
}

function within(width: number): number {
  return Math.round(Math.max(NARROWEST, Math.min(width, innerWidth * WIDEST_SHARE)));
}

function keepWidth(width: number): void {
  setWidth(width);
  void act({ op: "pane", width }).then((why) => shell?.tell(why));
}

const edge = part("edge");
let wasDragged = false;
edge.addEventListener("pointerdown", (event) => {
  event.preventDefault();
  edge.setPointerCapture(event.pointerId);
  isDragging = true;
  wasDragged = false;
});
edge.addEventListener("pointermove", (event) => {
  if (!isDragging) return;
  wasDragged = true;
  setWidth(dragged(event));
});
edge.addEventListener("pointerup", (event) => {
  if (!isDragging) return;
  isDragging = false;
  if (wasDragged) keepWidth(dragged(event));
});
edge.addEventListener("keydown", (event) => {
  const step = { ArrowLeft: KEY_STEP, ArrowRight: -KEY_STEP }[event.key];
  if (!step) return;
  event.preventDefault();
  keepWidth(within(part("pane").offsetWidth + step));
});
edge.addEventListener("pointercancel", () => (isDragging = false));

stream.addEventListener("scroll", () => (followsTheEnd = isAtTheEnd()));
new ResizeObserver(keepTheEnd).observe(stream);
onKeys(question, () => void ask(), closePane);
part("tab-text").addEventListener("click", () => showTab("text"));
part("tab-pane").addEventListener("click", () => showTab("pane"));
part("document").addEventListener("mouseup", () => setTimeout(offerToAsk));
part("document").addEventListener("keyup", offerToAsk);
part("document").addEventListener("scroll", () => (here.hidden = true));
document.addEventListener("selectionchange", () => {
  if (getSelection()?.isCollapsed) here.hidden = true;
});
