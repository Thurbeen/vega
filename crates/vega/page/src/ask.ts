import { followSpots, forgetPlace, frameAt, markPlaces, wayTo } from "./spots.ts";
import type { Desk } from "./cards.ts";
import { button, h, isField, part, redraw } from "./dom.ts";
import { linked } from "./links.ts";
import { blockWith, light } from "./passage.ts";
import { act } from "./server.ts";
import { drawPins } from "./pins.ts";
import type { Checkout, Copy, Exchange, Scope, Source, Thread } from "./types.ts";

const LONGEST_QUOTE = 600;
const SHOWN_QUOTE = 160;
const NARROWEST = 320;
const ROOM_FOR_THE_OFFER = 44;
const SEEN = {
  video: { from: "this one frame", only: "one frame, no motion, no sound", missing: "This frame" },
  img: { from: "the picture", only: "this picture only", missing: "The picture" },
};
const PANE_IS_A_TAB = "(max-width: 899px)";
const WIDEST_SHARE = 0.45;
const NEAR_THE_END = 60;
const KEY_STEP = 20;
const KINDS = ["plan", "document"];
const LONGEST_COMMENT = 4000;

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
  isLive: boolean;
  reads: boolean;
  checkout: Checkout | null;
  decisions: Subject[];
  next: string | null;
  propose: (id: string, text: string) => void;
  isWorkerGone: boolean;
}

interface Item {
  id: string;
  at: number;
  exchange?: Exchange;
  thread?: Thread;
}

type Answerer = "reader" | "repository" | "worker";
type Child = Node | string | null | false | undefined;

interface Document {
  task: string;
  id: string;
}

let now: Reading | null = null;
let places: Copy["places"] = null;
let copies: Copy[] = [];
let shell: Desk | null = null;
let asked: Exchange[] = [];
let threads: Thread[] = [];
let gone = new Set<string>();
let searched = 0;
let filter: "all" | "comments" = "all";
let chosen: Answerer = "reader";
let whom: Answerer = "reader";
let replyTo = "";
let open: Document | null = null;
let typedOn: Document | null = null;
let prepared = "";
let isOpen = false;
let tab: "text" | "pane" = "text";
let quoted = "";
let quotedIn = 0;
let selected = "";
let isAsking = false;
let isDragging = false;
let hasWidth = false;
let followsTheEnd = true;
let keptSize = "";
const costs = new Set<string>();
const onTheirWay = new Set<string>();

const stream = part("stream");
const question = part<HTMLTextAreaElement>("question");
const here = h("div", { class: "ask-here" });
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
  const signs = [...text];
  return signs.length > SHOWN_QUOTE ? `${signs.slice(0, SHOWN_QUOTE - 1).join("")}…` : text;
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

function placesIn(revision: number): Copy["places"] {
  return copies.find((copy) => copy.revision === revision)?.places ?? null;
}

function seenIn(revision: number): (typeof SEEN)["img"] | null {
  const shows = placesIn(revision);
  return shows && shows !== "audio" ? SEEN[shows] : null;
}

function forgetIdlePassage(): void {
  if (question.value.trim()) return;
  if (quoted && places) forgetPlace();
  quoted = "";
  replyTo = "";
}

function turnTo(wanted: Answerer): void {
  chosen = wanted;
  whom = wanted;
}

function hasRepository({ reads, checkout }: Reading): boolean {
  return reads && !!checkout && !checkout.elsewhere;
}

function settleWhom(reading: Reading): void {
  if (whom === "repository" && !hasRepository(reading)) turnTo("reader");
  if (!question.value.trim()) whom = reading.reads ? chosen : "worker";
  if (reading.isWorkerGone && whom === "worker") turnTo("reader");
}

function answerers({ reads, isWorkerGone }: Reading): Answerer[] {
  return [...(reads ? (["reader"] as const) : []), ...(isWorkerGone ? [] : (["worker"] as const))];
}

function scope(): Scope {
  return whom === "repository" ? "repository" : "artifact";
}

function whatIsRead({ task, artifact, revision }: Reading): string {
  return `${task}/${artifact}/${revision}/${scope()}`;
}

function prepareReader(): void {
  if (!now?.reads) return;
  const { task, artifact, revision } = now;
  prepared = whatIsRead(now);
  void act({ op: "read", task, artifact, revision, scope: scope() });
}

function openPane(about: string): void {
  if (!now) return;
  if (about && answerers(now).length) {
    quoted = about;
    quotedIn = now.revision;
    replyTo = "";
  }
  isOpen = true;
  tab = "pane";
  followsTheEnd = true;
  here.hidden = true;
  prepareReader();
  shell?.redraw();
  (question.hidden ? stream : question).focus({ preventScroll: true });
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
  const press = button("ask-open", () => void (closePane() || openPane("")), now.reads ? "Ask" : now.isWorkerGone ? "Comments" : "Comment", h("kbd", {}, "?"));
  press.setAttribute("aria-pressed", String(isPaneOpen()));
  return press;
}

export function askAboutDecision(asks: string): void {
  if (now?.reads) turnTo("reader");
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

function placeOfQuote(quote: string): HTMLElement | null {
  return cardOf(decisionAsked(quote)?.id) ?? blockWith(quote);
}

function quoteButton(text: string, before: string, find: () => HTMLElement | null, revision = now?.revision): HTMLElement {
  const shown = `${before}${short(text)}`;
  if (!now?.onPage) return button("quote", () => goTo(find()), shown);
  const showSpot = revision === now.revision ? wayTo(text) : null;
  const lead = () => {
    showText();
    showSpot?.();
  };
  return showSpot ? button("quote", lead, shown) : h("div", { class: "quote" }, ...linked(shown));
}

function placeOf({ part, quote, decision }: Source): HTMLElement | null {
  return part === "artifact" ? (blockWith(quote) ?? cardOf(decision)) : (cardOf(decision) ?? blockWith(quote));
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

function isFromRepository({ scope }: Exchange): boolean {
  return scope === "repository";
}

function answerOf(kind: string, exchange: Exchange): string {
  const looked = isFromRepository(exchange);
  if (exchange.stage === "waiting") return exchange.answer || (looked ? "Looking in the repository…" : `Reading the ${kind}…`);
  const seen = seenIn(exchange.revision);
  const whoKnows = (did: string) => (now?.isWorkerGone ? "" : ` ${exchange.task}, who ${did} it, may know.`);
  if (exchange.stage === "silent" && seen) return `${seen.missing} does not show it.${whoKnows("made")}`;
  if (exchange.stage === "silent") return `${looked ? `The reader found nothing on it in the ${kind} or the repository, and can miss what is there.` : `The ${kind} does not say.`}${whoKnows("wrote")}`;
  return exchange.answer;
}

function sourceOf(kind: string, exchange: Exchange): Node | null {
  const { stage, source } = exchange;
  if (stage !== "said" || seenIn(exchange.revision)) return null;
  const read = isFromRepository(exchange) ? `the ${kind} or the repository` : `the ${kind}`;
  if (!source) return h("small", { class: "unsure" }, `Unsure: no passage of ${read} backs this answer.`);
  const from = { artifact: `the ${kind}`, decisions: "the decisions", changes: "what changed between revisions", brief: "the brief of the Task", repository: source.place ?? "the repository" };
  const before = `From ${from[source.part]}: `;
  const isShown = source.part === "artifact" || source.part === "decisions";
  return isShown ? quoteButton(source.quote, before, () => placeOf(source)) : h("div", { class: "quote" }, ...linked(`${before}${source.quote}`));
}

function costOf({ usage, firstWordMs }: Exchange): string {
  const n = (count: number) => count.toLocaleString("en-US");
  const dollars = (usage.microDollars / 1e6).toFixed(4);
  const waited = firstWordMs === null ? "" : `First word after ${(firstWordMs / 1000).toFixed(1)} s. `;
  return `${waited}${n(usage.read)} tokens read, ${n(usage.cached)} of them from the cache; ${n(usage.written)} written. $${dollars} at list price; on a subscription it counts against your usage instead.`;
}

function bytesOf(text: string): number {
  return new TextEncoder().encode(text).length;
}

function fitting(text: string, room: number): string {
  if (bytesOf(text) <= room) return text;
  const signs = [...text];
  while (signs.length && bytesOf(signs.join("")) > room - bytesOf("…")) signs.pop();
  return `${signs.join("")}…`;
}

function asComment(kind: string, exchange: Exchange): string {
  if (exchange.stage !== "said") return exchange.question;
  const reader = isFromRepository(exchange) ? "A reader with the repository answered" : `A quick reader answered from ${seenIn(exchange.revision)?.from ?? `the ${kind}`}`;
  const before = `${exchange.question}\n\n${reader}: `;
  const room = LONGEST_COMMENT - bytesOf(before);
  return room > bytesOf("…") ? `${before}${fitting(exchange.answer, room)}` : exchange.question;
}

function whoAnswers(kind: string, exchange: Exchange): string {
  return isFromRepository(exchange) ? "repository reader · read only" : `quick reader · ${seenIn(exchange.revision)?.only ?? `this ${kind} only`}`;
}

function isGone(thread: Thread | undefined): boolean {
  return !!thread && thread.revision !== searched && searched === now?.revision && gone.has(thread.id);
}

function standing({ exchange, thread }: Item, task: string): string {
  if (!thread) return exchange?.sent ? `sent to ${task}` : "only you";
  const { id, state, settledIn } = thread;
  if (state === "settled") return `✓ ${id} · settled${settledIn ? ` · dealt with in r${settledIn}` : ""}`;
  if (isGone(thread)) return `${id} · ${state} · passage gone in r${now?.revision}`;
  return state === "open" ? `${id} · open · waits for ${task}` : `${id} · answered`;
}

function talk({ exchange, thread }: Item): Node[] {
  if (!thread) return [];
  const [first, ...later] = thread.said;
  const isTold = exchange && first && KINDS.some((kind) => inOneLine(first.text) === inOneLine(asComment(kind, exchange)));
  const said = isTold ? later : thread.said;
  return said.map(({ by, text }) =>
    by === "you"
      ? h("div", { class: "mine" }, ...linked(text))
      : h("div", { class: "answer worker" }, h("small", {}, `${thread.task} · who wrote it`), h("div", { class: "words" }, ...linked(text))),
  );
}

function message(reading: Reading, item: Item): Child[] {
  const { exchange, thread } = item;
  const { kind, task } = reading;
  const revision = (exchange ?? thread)?.revision;
  const quote = (exchange ?? thread)?.quote;
  const passage = quote ? quoteButton(quote, "", () => placeOfQuote(quote), revision) : null;
  passage?.classList.toggle("gone", isGone(thread));
  return [
    h(
      "div",
      { class: "meta" },
      h("span", { class: `mark ${thread?.state ?? (exchange?.sent ? "open" : "private")}` }, standing(item, task)),
      revision !== reading.revision && h("small", {}, `in revision ${revision}`),
    ),
    passage,
    exchange && h("div", { class: "mine" }, ...linked(exchange.question)),
    exchange &&
      h(
        "div",
        { class: `answer ${exchange.stage}` },
        h("small", { class: "who" }),
        h("div", { class: "words arriving", role: "status", "aria-busy": String(exchange.stage === "waiting") }),
      ),
    exchange && sourceOf(kind, exchange),
    exchange && costs.has(exchange.id) && h("small", {}, costOf(exchange)),
    ...talk(item),
  ];
}

async function makeComment(kind: string, exchange: Exchange): Promise<void> {
  const { id, task, artifact, revision, quote } = exchange;
  if (onTheirWay.has(id)) return;
  onTheirWay.add(id);
  const why = await act({ op: "comment", task, artifact, revision, exchange: id, quote, text: asComment(kind, exchange) });
  onTheirWay.delete(id);
  shell?.tell(why);
}

function lookInRepository({ task, artifact, revision, quote, question: text }: Exchange): void {
  followsTheEnd = true;
  void act({ op: "ask", task, artifact, revision, quote, text, scope: "repository" }).then((why) => shell?.tell(why));
}

function replyIn(thread: string): void {
  replyTo = thread;
  quoted = "";
  drawFrame();
  question.focus({ preventScroll: true });
}

function offers(reading: Reading, { exchange, thread }: Item): Child[] {
  const { kind, task } = reading;
  const subject = exchange && (decisionAsked(exchange.quote) ?? reading.decisions.find((one) => one.id === reading.next));
  const isPrivate = exchange && !exchange.sent && exchange.stage !== "waiting";
  const isSaid = exchange?.stage === "said";
  const mayLook = isPrivate && exchange.stage === "silent" && !isFromRepository(exchange) && hasRepository(reading) && exchange.revision === reading.revision;
  const showCost = (id: string) => {
    if (!costs.delete(id)) costs.add(id);
    drawStream();
  };
  return [
    isSaid && subject && button("link", () => now?.propose(subject.id, exchange.answer), `Use as my own words for “${subject.name}”`),
    mayLook && button("link", () => lookInRepository(exchange), "Look in the repository"),
    isPrivate && !reading.isWorkerGone && button("link", () => void makeComment(kind, exchange), isSaid ? `Make it a comment to ${task}` : `Ask ${task}`),
    thread && thread.state !== "open" && !reading.isWorkerGone && button("link", () => replyIn(thread.id), "Reply"),
    isSaid && button("link", () => showCost(exchange.id), "Cost"),
  ];
}

function emptyItem({ id, exchange }: Item): HTMLElement {
  const drop = () => void act({ op: "drop", exchange: id }).then((why) => shell?.tell(why));
  const acts = h("div", { class: "acts" }, h("div", { class: "offers" }), exchange && button("link drop", drop, "Drop"));
  return h("div", { class: "exchange", "data-exchange": id }, h("div", { class: "told" }), acts);
}

function drawAnswer(item: HTMLElement, kind: string, exchange: Exchange): void {
  const arrives = exchange.stage === "waiting" && exchange.answer !== "";
  const said = answerOf(kind, exchange);
  const who = whoAnswers(kind, exchange);
  redraw(item.querySelector<HTMLElement>(".who")!, who, () => [who]);
  redraw(item.querySelector<HTMLElement>(".arriving")!, [said, arrives], () => (arrives ? [said, h("i", { class: "cursor" })] : linked(said)));
}

function keepingTheKeyboard(item: HTMLElement, draw: () => void): void {
  const pressed = item.contains(document.activeElement) ? document.activeElement : null;
  draw();
  if (!(pressed instanceof HTMLButtonElement) || pressed.isConnected) return;
  const again = [...item.querySelectorAll("button")].find((one) => one.textContent === pressed.textContent);
  again?.focus({ preventScroll: true });
}

function items(): Item[] {
  const asComments = new Map(threads.map((one) => [one.id, one]));
  const questions = asked.map((exchange): Item => {
    const thread = asComments.get(exchange.thread);
    if (thread) asComments.delete(thread.id);
    return { id: exchange.id, at: exchange.asked / 1000, exchange, ...(thread && { thread }) };
  });
  const alone = [...asComments.values()].map((thread): Item => ({ id: thread.id, at: thread.opened, thread }));
  return [...questions, ...alone].sort((a, b) => a.at - b.at);
}

function drawItem(reading: Reading, item: Item, place: HTMLElement): void {
  const { id, exchange, thread } = item;
  const settled = exchange?.stage === "waiting" ? { ...exchange, answer: "", firstWordMs: null } : exchange;
  const shows = [reading, settled, thread, isGone(thread), costs.has(id)];
  keepingTheKeyboard(place, () => {
    redraw(place.querySelector<HTMLElement>(".told")!, shows, () => message(reading, item));
    redraw(place.querySelector<HTMLElement>(".offers")!, shows, () => offers(reading, item));
  });
  const drop = place.querySelector<HTMLElement>(".drop");
  if (drop) drop.hidden = !!thread;
  if (exchange) drawAnswer(place, reading.kind, exchange);
}

function drawStream(): void {
  if (!now) return;
  const reading = now;
  const before = new Map([...stream.children].map((place) => [(place as HTMLElement).dataset.exchange ?? "", place as HTMLElement]));
  const wanted = items().filter(({ thread }) => filter === "all" || thread);
  const drawn = wanted.map((item) => {
    const place = before.get(item.id) ?? emptyItem(item);
    drawItem(reading, item, place);
    return place;
  });
  const asks = reading.reads ? "Ask anything about" : "Comment on";
  const until = reading.isWorkerGone ? "What you ask stays with you." : reading.reads ? "What you ask stays with you until you make it a comment." : `${reading.task} answers here.`;
  const shown = drawn.length ? drawn : [h("p", { class: "dim" }, `${asks} this ${reading.kind}. ${until}`)];
  for (const place of [...stream.children]) if (!shown.includes(place as HTMLElement)) place.remove();
  shown.forEach((place, at) => {
    if (stream.children[at] !== place) stream.insertBefore(place, stream.children[at] ?? null);
  });
  keepTheEnd();
}

function openComment(id: string): void {
  isOpen = true;
  tab = "pane";
  filter = "all";
  here.hidden = true;
  followsTheEnd = false;
  shell?.redraw();
  const item = items().find(({ thread }) => thread?.id === id);
  const place = [...stream.children].find((one) => (one as HTMLElement).dataset.exchange === item?.id);
  if (place) light(place as HTMLElement);
  stream.focus({ preventScroll: true });
}

export function drawMarks(version: string | null): void {
  if (version === null || !now) return;
  const found = drawPins(version, threads, (quote) => cardOf(decisionAsked(quote)?.id), openComment);
  if (searched === now.revision && [...found].join() === [...gone].join()) return;
  gone = found;
  searched = now.revision;
  if (isPaneOpen()) drawStream();
}

function sizeOfStream(): string {
  return `${stream.clientWidth}×${stream.clientHeight}`;
}

function keepTheEnd(): void {
  keptSize = sizeOfStream();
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
  const count = items().length;
  pane.textContent = `${now.reads ? "Ask and comments" : "Comments"}${count ? ` · ${count}` : ""}`;
  pane.setAttribute("aria-pressed", String(tab === "pane"));
  if (!threads.length) filter = "all";
  const showOnly = (wanted: typeof filter) => () => {
    filter = wanted;
    drawFrame();
    drawStream();
  };
  redraw(part("pane-top"), [kind, threads.length, filter], () => {
    const close = button("link", closePane, "Close");
    close.setAttribute("aria-label", "Close the pane");
    const chips = h(
      "div",
      { class: "chips", role: "group", "aria-label": "What the stream shows" },
      choice("chip", filter === "all", showOnly("all"), "All"),
      choice("chip", filter === "comments", showOnly("comments"), `Comments ${threads.length}`),
    );
    return [h("b", {}, `About this ${kind}`), h("span", { class: "space" }), threads.length > 0 && chips, close];
  });
  drawDealt(now);
  drawQuestion(now);
}

function choice(kind: string, isChosen: boolean, press: () => void, ...children: Child[]): HTMLElement {
  const one = button(kind, press, ...children);
  one.setAttribute("aria-pressed", String(isChosen));
  return one;
}

function drawDealt({ revision }: Reading): void {
  const dealt = threads.filter((one) => one.settledIn === revision).map((one) => one.id);
  redraw(part("dealt"), [revision, dealt], () => [
    dealt.length > 0 && h("span", {}, h("b", {}, `Revision ${revision} dealt with ${dealt.length} comment${dealt.length === 1 ? "" : "s"}`), ` (${dealt.join(", ")}).`),
  ]);
}

function drawQuestion(reading: Reading): void {
  const { kind, task, reads, checkout, isWorkerGone } = reading;
  settleWhom(reading);
  const isComment = replyTo !== "" || whom === "worker";
  question.placeholder = replyTo ? `Reply to ${task}` : isComment ? `Comment to ${task}, kept in Fleet` : `Ask about this ${kind}`;
  question.setAttribute("aria-label", replyTo ? "Your reply" : isComment ? "Your comment" : "Your question");
  const asks = whom === "repository" ? `Enter asks. It reads ${checkout?.name}, and changes nothing.` : "Enter asks. It decides and changes nothing.";
  const isWaitedFor = isComment ? `Enter sends it to ${task} as a comment.` : asks;
  const isLeft = reads ? "Its worker is gone; the quick reader can still read it." : "Its worker is gone, so nobody can answer here.";
  part("hint").textContent = isWorkerGone ? isLeft : isWaitedFor;
  question.hidden = !answerers(reading).length;
  const subject = decisionAsked(quoted);
  const isOfAnother = wayTo(quoted) !== null && quotedIn !== reading.revision;
  redraw(part("passage"), [quoted, isOfAnother, subject?.name, replyTo], () => {
    if (!quoted && !replyTo) return [];
    const forget = button("link", () => {
      if (places) forgetPlace();
      quoted = "";
      replyTo = "";
      drawFrame();
      question.focus({ preventScroll: true });
    }, "×");
    forget.setAttribute("aria-label", replyTo ? "Do not reply" : "Ask without this passage");
    const about = subject ? `about the decision “${subject.name}”` : `on “${short(quoted)}”${isOfAnother ? ` in revision ${quotedIn}` : ""}`;
    return [h("span", {}, replyTo ? `reply in ${replyTo}` : about), forget];
  });
  const chooses = (wanted: Answerer) => () => {
    turnTo(wanted);
    if (wanted === "repository") prepareReader();
    drawFrame();
    question.focus({ preventScroll: true });
  };
  const hasOneChoice = isWorkerGone && !(reads && checkout);
  part("who").hidden = question.hidden || hasOneChoice || replyTo !== "" || (!reads && whom === "worker");
  redraw(part("who"), [kind, places, task, whom, reads, checkout, isWorkerGone], () => [
    choice("", whom === "reader", chooses("reader"), h("b", {}, "Quick reader"), h("br"), seenIn(reading.revision)?.only ?? `this ${kind} only`),
    reads && checkout && repositoryChoice(checkout, chooses("repository")),
    !isWorkerGone && choice("", whom === "worker", chooses("worker"), h("b", {}, task), h("br"), "a comment"),
  ]);
}

function repositoryChoice({ elsewhere }: Checkout, choose: () => void): HTMLElement {
  const one = choice("", whom === "repository", choose, h("b", {}, "Repository reader"), h("br"), elsewhere ? `on ${elsewhere}` : "read only");
  if (elsewhere) one.setAttribute("disabled", "");
  return one;
}

function setWidth(width: number): void {
  hasWidth = true;
  part("review").style.setProperty("--pane", `${width}px`);
  tellWidth();
}

function tellWidth(): void {
  edge.setAttribute("aria-valuenow", String(part("pane").offsetWidth));
  edge.setAttribute("aria-valuemax", String(within(Infinity)));
}

function drawWidth(width: number | null): void {
  if (width !== null && !hasWidth) setWidth(width);
}

export function drawAsked(document: (Document & { copies: Copy[]; gone?: boolean }) | undefined, reading: Reading | null, all: { asked: Exchange[]; threads: Thread[] }, width: number | null, desk: Desk): void {
  const shown = document ? { task: document.task, id: document.id } : null;
  if (!same(shown, open)) {
    leaveReader();
    open = shown;
  }
  if (shown && !same(shown, typedOn)) {
    question.value = "";
    quoted = "";
    replyTo = "";
    turnTo("reader");
    filter = "all";
    gone = new Set();
    typedOn = shown;
  }
  if (reading?.revision !== now?.revision) here.hidden = true;
  now = reading ?? (document?.gone ? null : now);
  if (document?.gone && !now) isOpen = false;
  if (now?.isWorkerGone) replyTo = "";
  copies = document?.copies ?? [];
  const kept = now && placesIn(now.revision);
  places = now?.isLive ? null : kept;
  if (now && kept) now = { ...now, reads: now.reads && !now.isLive && kept !== "audio", checkout: null };
  shell = desk;
  const isAbout = (one: Exchange | Thread) => one.task === now?.task && one.artifact === now.artifact;
  asked = all.asked.filter(isAbout);
  threads = all.threads.filter(isAbout);
  markPlaces(places ? threads.filter((one) => one.revision === now?.revision) : []);
  if (isPaneOpen() && now && whom !== "worker" && prepared !== whatIsRead(now)) prepareReader();
  drawWidth(width);
  drawFrame();
  if (isPaneOpen()) drawStream();
}

async function askAboutAPlace(text: string, { task, artifact, revision }: Reading): Promise<string> {
  if (quoted && quotedIn !== revision) return `This place is in revision ${quotedIn}. Open that revision to ask about it.`;
  const given = await frameAt(quoted);
  if (!given) return "VEGA got no picture of it. Your question was not sent.";
  return act({ op: "ask", scope: "artifact", task, artifact, revision, text, ...given });
}

function send(text: string, reading: Reading): Promise<string> {
  const { task, artifact, revision } = reading;
  if (replyTo) return act({ op: "reply", task, thread: replyTo, text });
  if (places && whom !== "worker") return askAboutAPlace(text, reading);
  const about = { task, artifact, revision, quote: quoted, text };
  return whom === "worker" ? act({ op: "comment", exchange: null, ...about, revision: wayTo(quoted) ? quotedIn : revision }) : act({ op: "ask", scope: scope(), ...about });
}

async function ask(): Promise<void> {
  const text = question.value;
  if (!now || !text.trim() || isAsking) return;
  isAsking = true;
  question.readOnly = true;
  followsTheEnd = true;
  if (whom !== "worker" && !replyTo) filter = "all";
  const sent = { quoted, replyTo };
  const why = await send(text, now);
  isAsking = false;
  question.readOnly = false;
  shell?.tell(why);
  if (why) return;
  question.value = "";
  here.hidden = true;
  if (quoted === sent.quoted) quoted = "";
  if (replyTo === sent.replyTo) replyTo = "";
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
  const canAnswer = now ? answerers(now) : [];
  here.hidden = !found || !canAnswer.length;
  if (!found || here.hidden) return;
  if (isNew) prepareReader();
  offer(found.box, canAnswer);
}

function offer(box: DOMRect, answerers: Answerer[]): void {
  here.hidden = false;
  const open = (wanted: Answerer) => () => {
    turnTo(wanted);
    openPane(selected);
  };
  redraw(here, answerers, () => answerers.map((one) => button("", open(one), one === "reader" ? "Ask" : "Comment")));
  const frame = part("review").getBoundingClientRect();
  const above = box.top - frame.top - here.offsetHeight - 6;
  here.style.top = `${Math.max(part("document").offsetTop + 4, above)}px`;
  here.style.left = `${Math.min(Math.max(8, box.left - frame.left), frame.width - here.offsetWidth - 8)}px`;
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
  here.hidden = true;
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
edge.addEventListener("focus", tellWidth);
edge.addEventListener("pointercancel", () => (isDragging = false));

stream.addEventListener("scroll", () => {
  if (sizeOfStream() === keptSize) followsTheEnd = isAtTheEnd();
});
new ResizeObserver(keepTheEnd).observe(stream);
onKeys(question, () => void ask(), closePane);
followSpots((anchor) => {
  if (!now?.onPage || !places || !answerers(now).length) return;
  selected = anchor;
  const isWriting = question.value.trim() !== "" || replyTo !== "";
  if (isWriting || matchMedia(PANE_IS_A_TAB).matches) {
    const { left, top } = part("page").getBoundingClientRect();
    return offer(new DOMRect(left, top + ROOM_FOR_THE_OFFER), answerers(now));
  }
  turnTo(now.isWorkerGone ? "reader" : "worker");
  openPane(anchor);
}, openComment);
part("tab-text").addEventListener("click", () => showTab("text"));
part("tab-pane").addEventListener("click", () => showTab("pane"));
part("document").addEventListener("mouseup", () => setTimeout(offerToAsk));
part("document").addEventListener("keyup", offerToAsk);
part("document").addEventListener("scroll", () => (here.hidden = true));
document.addEventListener("selectionchange", () => {
  if (getSelection()?.isCollapsed) here.hidden = true;
});
