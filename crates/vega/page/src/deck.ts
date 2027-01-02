import { type Call, callsOf, type Choice, type Go, type Link, type Table } from "./calls.ts";
import { count, drafts, isStill, THEN_ENTER, TIME_TO_SEE } from "./cards.ts";
import { besideItsSend, button, h, IS_TOUCH, isField, isInSight, letGoOf, part, redraw } from "./dom.ts";
import { besideItsLinks, linked } from "./links.ts";
import { callOff, fallBack, flyTo, growFrom, play, pull, toss } from "./motion.ts";
import { type Action, act } from "./server.ts";
import type { Deed } from "./sheet.ts";
import { bodyOf, hasSessions, heavens } from "./sessions.ts";
import { endOpening, sign } from "./sign.ts";
import { outside } from "./things.ts";
import type { Plan, State } from "./types.ts";

const LEAST_TEXT = 63;
const SWIPE = 50;
const SLACK = 4;
const ASIDE_IN_THIS_TAB = "vega.aside";

interface Pull {
  card: HTMLElement;
  pointer: number;
  x: number;
  y: number;
  isMoving: boolean;
}

type Shell = Omit<Table, "take" | "write" | "hasQuestion" | "showQuestion">;

let order: string[] = [];
const NONE = -1;
const aside = asideInThisTab();
const comesBackOnReload = new Set<string>();
let asideAsKept = JSON.stringify([...aside]);
let hasKnownCards = false;
let top: string | null = null;
let wanted: string[] = [];
let returning: string | null = null;
let at = 0;
let cardBack: { card: HTMLElement; task: string } | null = null;
let cameUpOnSkyAt = -Infinity;
let changedAt = 0;
let shown: Call[] = [];
type Words = "own" | "ask";
interface Asked {
  task: string;
  entered: string[];
}
interface Gone {
  card: string;
  task: string;
  texts: string[];
}
const ASK_HINT = `Your question to the worker${THEN_ENTER}`;
let writing: string | null = null;
let writes: Words = "own";
let talk: [card: string, said: number] = ["", 0];
const asking = new Set<string>();
const questions = new Map<string, string>();
let known: State | null = null;
let isDeaf = false;
let question = "";
const given = new Map<string, { draft: string; text: string }>();
const leaving = new Map<string, "asked" | "taken">();
const asks = new Map<string, Asked>();
const answered = new Map<string, Asked>();

function asideInThisTab(): Map<string, string> {
  try {
    return new Map(JSON.parse(sessionStorage.getItem(ASIDE_IN_THIS_TAB) ?? "[]") as [string, string][]);
  } catch {
    return new Map();
  }
}

function keepAside(): void {
  const toKeep = JSON.stringify([...aside].filter(([key]) => !comesBackOnReload.has(key)));
  if (toKeep === asideAsKept) return;
  asideAsKept = toKeep;
  try {
    sessionStorage.setItem(ASIDE_IN_THIS_TAB, toKeep);
  } catch {
    return;
  }
}

function waiting(): number {
  return shown.filter(({ key }) => aside.has(key)).length;
}

function withKey(verb: string, key: string): string {
  return IS_TOUCH ? verb : `${verb} · ${key}`;
}

function tableOf(shell: Shell): Table {
  return { ...shell, hasQuestion: (draft) => !!questions.get(draft)?.trim(), showQuestion: (card) => showQuestion(card, shell), write: (card) => write(card, shell), take: (card, from, said, actions) => void take(shell, card, `${said} · ${from}`, actions) };
}

export function calls(state: State, shell: Shell): Call[] {
  const open = callsOf(state, tableOf(shell));
  const keys = open.map((call) => call.key);
  const isNew = keys.filter((key) => !order.includes(key));
  order = [...order.filter((key) => keys.includes(key)), ...isNew.filter((key) => !aside.has(key)), ...isNew.filter((key) => aside.has(key))];
  return order
    .filter((key) => key !== state.held?.card && !leaving.has(key))
    .flatMap((key) => open.find((call) => call.key === key) ?? []);
}

function heardFrom(state: State): void {
  if (state === known) return;
  known = state;
  for (const { card } of state.unsent) {
    if (leaving.has(card)) continue;
    move(card, answered, asks);
    giveBack(card);
  }
  for (const [card, how] of leaving) if (how === "taken" || state.held?.card === card) leaving.delete(card);
}

function typedFor(card: string): [words: Map<string, string>, draft: string, text: string][] {
  const isItsOwn = (draft: string) => draft.startsWith(`${card}/`);
  return [drafts, questions].flatMap((words) => [...words].filter(([draft, text]) => isItsOwn(draft) && text.trim()).map(([draft, text]): [Map<string, string>, string, string] => [words, draft, text.trim()]));
}

function takenAway(state: State): Gone[] {
  if (!isKnown(state)) return [];
  const isOpen = ({ key, sending }: Plan) => key !== state.held?.card && !leaving.has(key) && !sending;
  for (const plan of state.plans) {
    if (isOpen(plan)) asks.set(plan.key, { task: plan.task, entered: Object.values(plan.own) });
    else if (asks.has(plan.key)) asks.set(plan.key, { task: plan.task, entered: [] });
  }
  return [...asks].filter(([card]) => !state.plans.some(({ key }) => key === card)).flatMap(([card, { task, entered }]) => {
    const names = state.unsent.filter((one) => one.card === card).map(({ said }) => said);
    const words = new Set([...entered, ...typedFor(card).map(([, , text]) => text)]);
    const texts = [...words].filter((text) => !names.some((said) => isNamedIn(said, text)));
    return texts.length ? [{ card, task, texts }] : [];
  });
}

function isNamedIn(said: string, text: string): boolean {
  return said.includes(`“${text}”`);
}

function forget(card: string, isMeant: (text: string) => boolean): void {
  for (const [words, draft, text] of typedFor(card)) if (isMeant(text)) words.delete(draft);
  const asked = asks.get(card);
  if (asked) asks.set(card, { ...asked, entered: asked.entered.filter((text) => !isMeant(text)) });
}

export function forgetWhatOthersEntered(): void {
  for (const known of [asks, answered]) for (const [card, asked] of known) known.set(card, { ...asked, entered: [] });
}

function move(card: string, from: Map<string, Asked>, to: Map<string, Asked>): void {
  const asked = from.get(card);
  if (asked) to.set(card, asked);
  from.delete(card);
}

function giveBack(card: string): void {
  const words = given.get(card);
  if (words && !drafts.has(words.draft)) drafts.set(words.draft, words.text);
  given.delete(card);
}

export function hearNoKeys(): void {
  isDeaf = true;
}

export function hearKeys(): boolean {
  const wasDeaf = isDeaf;
  isDeaf = false;
  return wasDeaf;
}

function isSeen(): boolean {
  return performance.now() - changedAt >= TIME_TO_SEE;
}

function deliberately(answer: () => void, writes = false): (event: UIEvent) => void {
  return (event) => {
    if (event.detail > 1) return;
    if (writes || (isSeen() && isStill())) return answer();
    if (!event.detail) return;
    letGoOf(event);
    hearNoKeys();
  };
}

export async function take(shell: Shell, card: string, said: string, actions: Action[]): Promise<void> {
  if (leaving.has(card)) return;
  leaving.set(card, "asked");
  move(card, asks, answered);
  given.delete(card);
  sendOff(card);
  shell.redraw();
  const why = await act({ op: "hold", card, said, actions });
  shell.tell(why);
  if (why) {
    leaving.delete(card);
    callOff(card);
    move(card, answered, asks);
    if (known?.held?.card !== returning) returning = card;
    giveBack(card);
  } else if (leaving.has(card)) {
    leaving.set(card, "taken");
  }
  shell.redraw();
}

function takeBack(shell: Shell, card: string, press: HTMLButtonElement): void {
  press.disabled = true;
  returning = card;
  const isUndo = known?.held?.card === card;
  const said = known?.unsent.find((one) => one.card === card)?.said ?? "";
  void act({ op: "undo", card }).then((why) => {
    shell.tell(why);
    if (why) {
      press.disabled = false;
      if (returning === card) returning = null;
      return;
    }
    if (isUndo) move(card, answered, asks);
    else if (!known?.plans.some(({ key }) => key === card)) forget(card, (text) => isNamedIn(said, text));
    giveBack(card);
    shell.redraw();
  });
}

function sendOff(card: string): void {
  const shownCard = part("calls").querySelector<HTMLElement>(".call");
  const task = shown[at]?.task ?? "";
  if (shownCard && top === card) flyTo(() => bodyOf(task), shownCard, card);
}

function others(by: number): string[] {
  const { length } = shown;
  return shown.slice(1).flatMap((_, n) => shown[(at + by * (n + 1) + length * length) % length]?.key ?? []);
}

function step(by: number, shell: Shell): void {
  if (shown.length < 2) return;
  wanted = others(by);
  leaveWords();
  shell.redraw();
}

function askedBy({ version, asks, question, context, asked }: Call): string {
  return JSON.stringify([version, asks, question, context, asked.length]);
}

function later(shell: Shell): void {
  const call = shown[at];
  if (!call) return;
  order = [...order.filter((key) => key !== call.key), call.key];
  aside.set(call.key, askedBy(call));
  if (call.isVega || !call.version) comesBackOnReload.add(call.key);
  wanted = others(1).filter((key) => !aside.has(key));
  leaveWords();
  shell.redraw();
}

function bringBack(shell: Shell): void {
  wanted = [...aside.keys()].slice(0, 1);
  aside.clear();
  shell.redraw();
}

function placeOfNext(): number {
  const found = shown.findIndex(({ key }) => key === top);
  const from = found >= 0 ? found : shown[at] ? at : 0;
  const after = [...shown.slice(from), ...shown.slice(0, from)].find(({ key }) => !aside.has(key));
  return after ? shown.indexOf(after) : NONE;
}

function leaveWords(): void {
  writing = null;
  part("calls").querySelector<HTMLInputElement>("input.own")?.blur();
}

function write(card: string, shell: Shell, how: Words = "own"): void {
  writing = card;
  writes = how;
  shell.redraw();
  const field = part("calls").querySelector<HTMLInputElement>("input.own");
  if (field && !field.disabled && shown[at]?.key === card) field.focus();
  else hearNoKeys();
}

function showQuestion(card: string, shell: Shell): void {
  changedAt = performance.now();
  write(card, shell, "ask");
}

function drawChoice(choice: Choice, isClosed: boolean): HTMLElement {
  const press = button(
    `choice${choice.recommended ? " advised" : ""}${choice.on ? " on" : ""}`,
    deliberately(choice.take, choice.writes),
    h("kbd", {}, choice.key),
    h("span", {}, h("b", {}, ...linked(choice.label)), choice.recommended && h("em", {}, "recommended"), choice.then && h("small", {}, ...linked(choice.then))),
  );
  press.disabled = isClosed;
  return besideItsLinks(press);
}

function drawGo(go: Go, isClosed: boolean): HTMLElement {
  const press = button("choice advised go", deliberately(go.act), h("kbd", {}, "Enter"), h("span", {}, h("b", {}, go.label), go.then && h("small", {}, go.then)));
  press.disabled = isClosed;
  return press;
}

function drawLink({ label, href, act: press }: Link): HTMLElement {
  return href ? outside("link", href, label) : button("link", deliberately(() => press?.()), label);
}

interface Field {
  card: string;
  kind: Words;
  words: Map<string, string>;
  draft: string;
  name: string;
  hint: string;
  label: string;
  enter: (text: string) => void;
}

function wordsField({ card, kind, words, draft, name, hint, label, enter }: Field): HTMLInputElement {
  const input: HTMLInputElement = h("input", {
    class: "own",
    type: "text",
    name,
    autocomplete: "off",
    enterkeyhint: "send",
    placeholder: hint,
    "aria-label": label,
    focus: () => {
      writing = card;
      writes = kind;
    },
    input: () => void words.set(draft, input.value),
    keydown: (event) => {
      const { key, isComposing, repeat } = event as KeyboardEvent;
      const text = input.value.trim();
      if (key !== "Enter" || isComposing || !text) return;
      event.preventDefault();
      if (!repeat && isSeen()) enter(text);
    },
  });
  input.value = words.get(draft) ?? "";
  return input;
}

function underItsName(field: HTMLInputElement): HTMLElement {
  return besideItsSend(field, h("label", { class: "says" }, h("span", {}, field.getAttribute("aria-label") ?? ""), field));
}

function ownWords(call: Call, own: NonNullable<Call["own"]>): HTMLInputElement {
  const enter = (text: string) => {
    drafts.delete(own.draft);
    writing = null;
    input.blur();
    own.take(text);
    given.set(call.key, { draft: own.draft, text });
  };
  const input = wordsField({ card: call.key, kind: "own", words: drafts, draft: own.draft, name: own.draft, hint: own.hint, label: "Your own answer", enter });
  input.disabled = call.isClosed && !input.value;
  return input;
}

function typeInQuestion(draft: string, text: string): void {
  if (text) questions.set(draft, text);
  else questions.delete(draft);
  const field = part("calls").querySelector<HTMLInputElement>(`input[name="${CSS.escape(nameOfQuestion(draft))}"]`);
  if (field) field.value = text;
}

function nameOfQuestion(draft: string): string {
  return `ask:${draft}`;
}

function questionToWorker(call: Call, ask: NonNullable<Call["ask"]>, shell: Shell): HTMLInputElement {
  const { draft } = ask;
  const enter = (text: string) => {
    if (asking.has(call.key)) return;
    asking.add(call.key);
    writing = call.key;
    writes = "ask";
    typeInQuestion(draft, "");
    void ask.send(text).then((why) => {
      asking.delete(call.key);
      if (why) typeInQuestion(draft, [text, questions.get(draft)?.trim()].filter(Boolean).join(" "));
      shell.tell(why || `Asked ${call.task}.`);
      shell.redraw();
    });
  };
  return wordsField({ card: call.key, kind: "ask", words: questions, draft, name: nameOfQuestion(draft), hint: ASK_HINT, label: "Your question to the worker", enter });
}

function fieldOf(call: Call): Words | null {
  if (writing === call.key && call[writes]) return writes;
  if (call.own && drafts.get(call.own.draft)?.trim()) return "own";
  if (call.ask && questions.get(call.ask.draft)?.trim()) return "ask";
  return call.own && !call.choices.length ? "own" : null;
}

function drawTalk({ asked, task }: Call): HTMLElement {
  const said = asked.map(({ by, text }) => h("div", { class: by === "you" ? "mine" : "answer worker" }, h("small", {}, by === "you" ? "You" : task), h("div", { class: "words" }, ...linked(text))));
  return h("div", { class: "asked" }, ...said, asked.at(-1)?.by === "you" && h("p", { class: "waits" }, "Asked. No answer yet."));
}

function inPartsOfAPath(drawn: Node | string): (Node | string)[] {
  if (typeof drawn === "string") return (drawn.match(/\/*[^\s/]+\/*|\s+|\/+/g) ?? []).map((part) => (part.trim() ? h("span", {}, part) : part));
  if (drawn instanceof Text) return inPartsOfAPath(drawn.data);
  if (drawn instanceof Element) drawn.replaceChildren(...[...drawn.childNodes].flatMap(inPartsOfAPath));
  return [drawn];
}

function ago(since: number): string {
  const minutes = Math.max(0, Math.floor((Date.now() - since) / 60_000));
  if (minutes < 60) return `${Math.max(1, minutes)} min ago`;
  const hours = Math.floor(minutes / 60);
  return hours < 48 ? `${hours} h ago` : `${Math.floor(hours / 24)} days ago`;
}

function nameOfRequest({ since }: Call): string {
  return since ? `The request · started ${ago(since)}` : "The request";
}

function drawRequest(call: Call): HTMLElement {
  return h("details", { class: "quoted" }, h("summary", {}, h("small", {}, nameOfRequest(call)), h("q", {}, call.words)));
}

function drawCall(call: Call, shell: Shell): HTMLElement {
  const who = call.isVega ? [h("b", {}, call.from)] : call.words ? [h("b", {}, call.task)] : ["The worker on ", h("b", {}, call.from)];
  const about = h("span", {}, ...who, ` ${call.asks}`);
  about.title = call.worker;
  const field = fieldOf(call);
  return h(
    "article",
    { class: "call", "data-kind": call.kind },
    h("div", { class: "who" }, about, Number.isFinite(call.holds) && call.holds > 1 && h("span", { class: "holds" }, `holds ${count(call.holds, "worker")}`)),
    call.words && drawRequest(call),
    h("h2", {}, ...linked(call.question)),
    call.context && h("p", {}, ...linked(call.context)),
    call.code && h("div", { class: "code" }, ...(call.kind === "trust" ? linked(call.code).flatMap(inPartsOfAPath) : linked(call.code))),
    call.reason && h("p", { class: "reason" }, ...linked(call.reason)),
    ...call.choices.map((choice) => drawChoice(choice, call.isClosed)),
    call.note && h("p", { class: "note" }, ...linked(call.note)),
    call.go && drawGo(call.go, call.isClosed),
    call.asked.length > 0 && drawTalk(call),
    field === "own" && call.own && (call.ask ? underItsName(ownWords(call, call.own)) : besideItsSend(ownWords(call, call.own))),
    field === "ask" && call.ask && underItsName(questionToWorker(call, call.ask, shell)),
    h(
      "div",
      { class: "foot" },
      button("link verb", () => later(shell), withKey("Not now", "S")),
      call.ask && field !== "ask" && button("link verb", () => write(call.key, shell, "ask"), "Ask"),
      call.own && !call.isClosed && field !== "own" && !call.choices.some((choice) => choice.writes) && button("link verb", () => write(call.key, shell), withKey("In your own words", "O")),
      ...call.links.map(drawLink),
    ),
  );
}

function drawSent(state: State, gone: Gone[], shell: Shell): Node[] {
  const { held, unsent } = state;
  const back = (card: string, name: string) => {
    const press = button("link", () => takeBack(shell, card, press), name);
    return press;
  };
  return [
    ...(held ? [h("span", {}, ...linked(`Answered ${held.said}. Sent in a moment. `), back(held.card, "Undo"))] : []),
    ...unsent.map(({ card, said, why }) => h("span", { class: "unsent" }, ...linked(`Not sent: ${said}. ${why} `), back(card, "Dismiss"))),
    ...gone.map(({ card, task, texts }) => {
      const dismiss = () => {
        forget(card, () => true);
        shell.redraw();
      };
      return h("span", { class: "unsent" }, "Not sent: ", h("span", { class: "typed" }, `${texts.map((text) => `“${text}”`).join(" ")} `), `${task} no longer asks this. `, button("link", dismiss, "Dismiss"));
    }),
  ];
}

function waitingLine(waits: number, isAllAside: boolean, shell: Shell): HTMLElement {
  const says = `Waiting for you · ${waits}`;
  const does = `Bring back the ${waits === 1 ? "card" : `${waits} cards`} put aside`;
  const line = button("link", () => bringBack(shell), says);
  line.title = isAllAside ? withKey(does, "S") : does;
  line.setAttribute("aria-label", `${says}. ${does}`);
  return line;
}

function nothing(): Node[] {
  return [h("div", { class: "nothing" }, ...(hasSessions() ? heavens() : [sign()]), !waiting() && h("span", { class: "rest" }, "Nothing needs you."))];
}

export function isKnown(state: State): boolean {
  return state.agent !== "starting" && !state.fleetError;
}

export function drawDeck(state: State, shell: Shell): Call[] {
  const isFirst = !known;
  heardFrom(state);
  const open = calls(state, shell);
  hasKnownCards ||= isKnown(state);
  if (hasKnownCards) for (const [key, asked] of aside) if (!open.some((call) => call.key === key && askedBy(call) === asked)) aside.delete(key);
  const next = wanted.find((key) => open.some((call) => call.key === key));
  if (next) aside.delete(next);
  top = next ?? top;
  wanted = [];
  const before = top;
  const isHere = (card: string | null) => shown.some((call) => call.key === card);
  const wasHere = isHere(returning);
  const waited = shown.length;
  shown = open;
  const back = isHere(returning) ? returning : null;
  if (back) {
    callOff(back);
    giveBack(back);
    aside.delete(back);
    if (!isTyping()) top = back;
  }
  if (state.held?.card !== returning) returning = null;
  keepAside();
  at = placeOfNext();
  const call = shown[at];
  const waits = waiting();
  top = call?.key ?? null;
  const isAlone = shown.length < 2;
  const place = part("calls");
  redraw(place, [call, call ? fieldOf(call) : [hasSessions(), waits > 0]], () => (call ? [drawCall(call, shell)] : nothing()));
  const age = place.querySelector(".quoted small");
  if (call && age) age.textContent = nameOfRequest(call);
  if (call) endOpening();
  else place.querySelector(".nothing > .rest")?.toggleAttribute("hidden", !isKnown(state));
  place.dataset.behind = String(call ? Math.min(2, shown.length - 1) : 0);
  const asked = JSON.stringify([call?.key, call?.version, call?.asks, call?.question]);
  if (asked !== question && isInSight(place)) {
    question = asked;
    changedAt = performance.now();
  }
  const card = place.querySelector<HTMLElement>(".call");
  if (card && back && top === back && !wasHere) cardBack = { card, task: call?.task ?? "" };
  else if (card && top !== before && !isFirst) play(card, before ? "rise" : "arrive");
  if (card && !before && !next && !back) cameUpOnSkyAt = performance.now();
  markTall();
  const said = call?.asked.length ?? 0;
  if (card && call && talk[0] === call.key && said > talk[1]) card.scrollTop = card.scrollHeight;
  talk = [call?.key ?? "", said];
  redraw(part("place"), [at, shown.length, waits], () => {
    const line = waits > 0 && waitingLine(waits, !call, shell);
    if (!call) return [line];
    if (isAlone) return [!IS_TOUCH && h("span", {}, "the only one")];
    const arrow = (by: number, sign: string, name: string) => {
      const press = button("", () => step(by, shell), sign);
      press.setAttribute("aria-label", name);
      return press;
    };
    return [arrow(-1, "‹", "Previous"), h("span", {}, `${at + 1} of ${shown.length}`), arrow(1, "›", "Next"), line];
  });
  if (waited && shown.length > waited && top === before) part("place").querySelectorAll("span").forEach((number) => play(number, "beat"));
  const gone = takenAway(state);
  redraw(part("sent"), [state.held, state.unsent, gone], () => drawSent(state, gone, shell));
  keepRoomOfUndo(!!state.held, top !== before);
  return shown;
}

function keepRoomOfUndo(isHeld: boolean, isAnotherCard: boolean): void {
  const sent = part("sent");
  if (isHeld || isAnotherCard) sent.style.removeProperty("--room");
  if (isHeld) sent.style.setProperty("--room", `${sent.offsetHeight}px`);
}

function leaveRoomForChoices(card: HTMLElement): void {
  const text = card.querySelector<HTMLElement>("h2 + p:not(.reason)");
  if (!text || !card.querySelector(".choice")) return;
  const read = text.scrollTop;
  text.style.maxHeight = "";
  const over = card.scrollHeight - card.clientHeight;
  if (over > 0) text.style.maxHeight = `${Math.max(LEAST_TEXT, text.offsetHeight - over)}px`;
  text.scrollTop = read;
}

export function growBack(): void {
  if (cardBack) growFrom(bodyOf(cardBack.task), cardBack.card);
  cardBack = null;
}

function markTall(): void {
  const card = part("calls").querySelector<HTMLElement>(".call");
  if (card) leaveRoomForChoices(card);
  card?.classList.toggle("tall", card.scrollHeight > card.clientHeight + 1);
}

function isTyping(): boolean {
  return isField(document.activeElement) && part("calls").contains(document.activeElement);
}

export function stopWriting(shell: Shell): boolean {
  const field = document.activeElement;
  if (!isTyping() || !isField(field)) return false;
  writing = null;
  field.blur();
  shell.redraw();
  return true;
}

export function deckByKey(event: KeyboardEvent, shell: Shell): boolean {
  const call = shown[at];
  const { target } = event;
  if (isDeaf || event.ctrlKey || event.metaKey || event.altKey || isField(target)) return false;
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  if (!call && (key !== "s" || !waiting())) return false;
  if (key === "s") {
    event.preventDefault();
    if (event.repeat || performance.now() - cameUpOnSkyAt < TIME_TO_SEE) return true;
    if (call) later(shell);
    else bringBack(shell);
    return true;
  }
  if (!call) return false;
  const moves: Record<string, () => void> = {
    ArrowRight: () => step(1, shell),
    ArrowLeft: () => step(-1, shell),
    j: () => step(1, shell),
    k: () => step(-1, shell),
    o: () => call.own && !call.isClosed && write(call.key, shell),
  };
  const move = moves[key];
  const isPressed = target instanceof Element && !!target.closest("button, a, summary");
  const choice = call.choices.find((one) => one.key.toLowerCase() === key);
  const answer = key === "Enter" ? (isPressed ? undefined : call.go?.act) : choice?.take;
  if (!move && !answer) return false;
  event.preventDefault();
  if (move) move();
  else if (!event.repeat && !call.isClosed && (choice?.writes || isSeen())) answer?.();
  return true;
}

function isOnScrollbar(card: HTMLElement, { target, offsetX }: PointerEvent): boolean {
  return target === card && (offsetX < 0 || offsetX >= card.clientWidth);
}

function held(event: PointerEvent): Pull | null {
  const { target, pointerType, pointerId: pointer, clientX: x, clientY: y } = event;
  if (!(target instanceof Element) || isField(target) || event.button > 0 || shown.length < 2) return null;
  const card = target.closest<HTMLElement>(".call");
  const isTaken = pointerType !== "touch" && target.closest("button, a, summary, .code");
  return card && !isTaken && !isOnScrollbar(card, event) ? { card, pointer, x, y, isMoving: false } : null;
}

export function followPulls(shell: Shell): void {
  const place = part("calls");
  let from: Pull | null = null;
  const letGo = () => {
    if (from) fallBack(from.card);
    from = null;
  };
  const isHeldBy = ({ pointerId }: PointerEvent) => from?.pointer === pointerId;
  place.addEventListener("pointerdown", (event) => {
    if (from && !isHeldBy(event)) return;
    letGo();
    from = held(event);
    if (from) place.setPointerCapture(event.pointerId);
  });
  place.addEventListener("pointermove", (event) => {
    if (!from || !isHeldBy(event)) return;
    if (!event.buttons || !from.card.isConnected) return letGo();
    const [x, y] = [event.clientX - from.x, event.clientY - from.y];
    if (!from.isMoving && Math.hypot(x, y) < SLACK) return;
    from.isMoving = true;
    pull(from.card, x, y);
  });
  place.addEventListener("lostpointercapture", (event) => isHeldBy(event) && letGo());
  place.addEventListener("pointerup", (event) => {
    if (!from || !isHeldBy(event)) return;
    const { card, isMoving } = from;
    const [x, y] = [event.clientX - from.x, event.clientY - from.y];
    const isSideways = Math.abs(x) > SWIPE && Math.abs(x) > Math.abs(y);
    if (!isMoving || !card.isConnected || (!isSideways && y >= -SWIPE)) return letGo();
    from = null;
    toss(card, x, y);
    if (isSideways) step(x < 0 ? 1 : -1, shell);
    else later(shell);
  });
  new ResizeObserver(markTall).observe(place);
}

export function deckDeeds(shell: Shell): Deed[] {
  const call = shown[at];
  const several = [
    { name: "Next call", key: "→", run: () => step(1, shell) },
    { name: "Previous call", key: "←", run: () => step(-1, shell) },
  ];
  const putAside = { name: "Not now: put this card aside", key: "S", run: () => later(shell) };
  const back = { name: "Waiting for you: bring back what is aside", key: "S", run: () => bringBack(shell) };
  const own = { name: "Answer in your own words", key: "O", run: () => call && write(call.key, shell) };
  const ask = { name: "Ask the worker about this card", run: () => call && write(call.key, shell, "ask") };
  return [...(call && shown.length > 1 ? several : []), ...(call ? [putAside] : waiting() ? [back] : []), ...(call?.ask ? [ask] : []), ...(call?.own && !call.isClosed ? [own] : [])];
}
