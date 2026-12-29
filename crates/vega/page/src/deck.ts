import { type Call, callsOf, type Choice, type Go, type Link, type Table } from "./calls.ts";
import { count, drafts } from "./cards.ts";
import { button, h, isField, part, redraw } from "./dom.ts";
import { type Action, act } from "./server.ts";
import type { State } from "./types.ts";

const SWIPE = 50;
const TIME_TO_SEE = 400;

type Shell = Omit<Table, "take">;

let order: string[] = [];
let top: string | null = null;
let returning: string | null = null;
let at = 0;
let changedAt = 0;
let shown: Call[] = [];
let writing: string | null = null;
let known: State | null = null;
let given: { card: string; draft: string; text: string } | null = null;
const leaving = new Map<string, "asked" | "taken">();

function tableOf(shell: Shell): Table {
  return { ...shell, take: (card, from, said, actions) => void take(shell, card, `${said} · ${from}`, actions) };
}

export function calls(state: State, shell: Shell): Call[] {
  const open = callsOf(state, tableOf(shell));
  const keys = open.map((call) => call.key);
  order = [...order.filter((key) => keys.includes(key)), ...keys.filter((key) => !order.includes(key))];
  return order
    .filter((key) => key !== state.held?.card && !leaving.has(key))
    .flatMap((key) => open.find((call) => call.key === key) ?? []);
}

function heardFrom(state: State): void {
  if (state === known) return;
  known = state;
  for (const [card, how] of leaving) if (how === "taken" || state.held?.card === card) leaving.delete(card);
  if (state.unsent && state.unsent.card === given?.card) giveBack();
}

function giveBack(): void {
  if (given && !drafts.has(given.draft)) drafts.set(given.draft, given.text);
  given = null;
}

export async function take(shell: Shell, card: string, said: string, actions: Action[]): Promise<void> {
  if (leaving.has(card)) return;
  leaving.set(card, "asked");
  slideAway(card);
  shell.redraw();
  const why = await act({ op: "hold", card, said, actions });
  shell.tell(why);
  if (why) {
    leaving.delete(card);
    giveBack();
  } else if (leaving.has(card)) {
    leaving.set(card, "taken");
  }
  shell.redraw();
}

function takeBack(shell: Shell, card: string): void {
  void act({ op: "undo", card }).then((why) => {
    shell.tell(why);
    if (why) return;
    returning = card;
    giveBack();
    shell.redraw();
  });
}

function slideAway(card: string): void {
  const old = part("calls").querySelector<HTMLElement>(".call");
  if (!old || top !== card || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  const ghost = old.cloneNode(true) as HTMLElement;
  ghost.classList.replace("rises", "slides");
  ghost.classList.add("slides");
  ghost.inert = true;
  ghost.addEventListener("animationend", () => ghost.remove());
  queueMicrotask(() => part("calls").append(ghost));
}

function step(by: number, shell: Shell): void {
  if (shown.length < 2) return;
  top = shown[(at + by + shown.length) % shown.length]?.key ?? null;
  writing = null;
  shell.redraw();
}

function later(shell: Shell): void {
  const call = shown[at];
  if (!call || shown.length < 2) return;
  if (at === shown.length - 1) at = 0;
  order = [...order.filter((key) => key !== call.key), call.key];
  top = null;
  writing = null;
  shell.redraw();
}

function write(call: Call, shell: Shell): void {
  writing = call.key;
  shell.redraw();
  part("calls").querySelector<HTMLInputElement>("input.own")?.focus();
}

function drawChoice(choice: Choice, isClosed: boolean): HTMLElement {
  const press = button(
    `choice${choice.recommended ? " advised" : ""}${choice.on ? " on" : ""}`,
    (event) => {
      if (event.detail <= 1) choice.take();
    },
    h("kbd", {}, choice.key),
    h("span", {}, h("b", {}, choice.label), choice.recommended && h("em", {}, "recommended"), choice.then && h("small", {}, choice.then)),
  );
  press.disabled = isClosed;
  return press;
}

function drawGo(go: Go, isClosed: boolean): HTMLElement {
  const press = button("choice advised go", go.act, h("kbd", {}, "Enter"), h("span", {}, h("b", {}, go.label), go.then && h("small", {}, go.then)));
  press.disabled = isClosed;
  return press;
}

function drawLink({ label, href, act: press }: Link): HTMLElement {
  return href ? h("a", { class: "link", href, target: "_blank", rel: "noreferrer noopener" }, label) : button("link", () => press?.(), label);
}

function ownWords(call: Call, own: NonNullable<Call["own"]>): HTMLInputElement {
  const input: HTMLInputElement = h("input", {
    class: "own",
    type: "text",
    name: own.draft,
    autocomplete: "off",
    placeholder: own.hint,
    "aria-label": "Your own answer",
    input: () => void drafts.set(own.draft, input.value),
    keydown: (event) => {
      const { key, isComposing } = event as KeyboardEvent;
      const text = input.value.trim();
      if (key !== "Enter" || isComposing || !text) return;
      event.preventDefault();
      drafts.delete(own.draft);
      writing = null;
      given = { card: call.key, draft: own.draft, text };
      own.take(text);
    },
  });
  input.value = drafts.get(own.draft) ?? "";
  input.disabled = call.isClosed && !input.value;
  return input;
}

function isWriting(call: Call): boolean {
  return !!call.own && (writing === call.key || !!drafts.get(call.own.draft)?.trim() || !call.choices.length);
}

function drawCall(call: Call, isAlone: boolean, shell: Shell): HTMLElement {
  const who = call.isVega ? [h("b", {}, call.from)] : ["The worker on ", h("b", {}, call.from)];
  const about = h("span", {}, ...who, ` ${call.asks}`);
  about.title = call.worker;
  return h(
    "article",
    { class: "call", "data-kind": call.kind },
    h("div", { class: "who" }, about, Number.isFinite(call.holds) && call.holds > 1 && h("span", { class: "holds" }, `holds ${count(call.holds, "worker")}`)),
    h("h2", {}, call.question),
    call.context && h("p", {}, call.context),
    call.code && h("div", { class: "code" }, call.code),
    ...call.choices.map((choice) => drawChoice(choice, call.isClosed)),
    call.reason && h("p", { class: "reason" }, call.reason),
    call.note && h("p", { class: "note" }, call.note),
    call.go && drawGo(call.go, call.isClosed),
    call.own && isWriting(call) && ownWords(call, call.own),
    h(
      "div",
      { class: "foot" },
      call.own && !isWriting(call) && button("link", () => write(call, shell), "In your own words · O"),
      ...call.links.map(drawLink),
      h("span", { class: "space" }),
      !isAlone && button("link", () => later(shell), "Later · S"),
    ),
  );
}

function drawSent(state: State, shell: Shell): Node[] {
  const { held, unsent } = state;
  return [
    ...(held ? [h("span", {}, `Answered ${held.said}. Sent in a moment. `, button("link", () => takeBack(shell, held.card), "Undo"))] : []),
    ...(unsent ? [h("span", { class: "unsent" }, `Not sent: ${unsent.said}. ${unsent.why} `, button("link", () => takeBack(shell, unsent.card), "Dismiss"))] : []),
  ];
}

function nothing(state: State): Node[] {
  const mark = document.querySelector("#top svg")?.cloneNode(true) as SVGElement;
  mark.setAttribute("aria-hidden", "true");
  const isKnown = state.agent !== "starting" && !state.fleetError;
  return [h("div", { class: "nothing" }, mark, isKnown && h("span", {}, "Nothing needs you."))];
}

export function drawDeck(state: State, shell: Shell): Call[] {
  heardFrom(state);
  const before = top;
  shown = calls(state, shell);
  if (shown.some((call) => call.key === returning)) {
    top = returning;
    returning = null;
  }
  const found = shown.findIndex((call) => call.key === top);
  at = found >= 0 ? found : at < shown.length ? at : 0;
  const call = shown[at];
  top = call?.key ?? null;
  const isAlone = shown.length < 2;
  const place = part("calls");
  redraw(place, [call, isAlone, call && isWriting(call), !call && [state.agent, !!state.fleetError]], () => (call ? [drawCall(call, isAlone, shell)] : nothing(state)));
  place.dataset.behind = String(Math.min(2, Math.max(0, shown.length - 1)));
  if (top !== before) {
    changedAt = performance.now();
    if (before) place.querySelector(".call:not(.slides)")?.classList.add("rises");
  }
  markTall();
  redraw(part("place"), [at, shown.length], () => {
    if (!call) return [];
    if (isAlone) return [h("span", {}, "the only one")];
    const arrow = (by: number, sign: string, name: string) => {
      const press = button("", () => step(by, shell), sign);
      press.setAttribute("aria-label", name);
      return press;
    };
    return [arrow(-1, "‹", "Previous"), h("span", {}, `${at + 1} of ${shown.length}`), arrow(1, "›", "Next")];
  });
  redraw(part("sent"), [state.held, state.unsent], () => drawSent(state, shell));
  return shown;
}

function markTall(): void {
  const card = part("calls").querySelector(".call:not(.slides)");
  card?.classList.toggle("tall", card.scrollHeight > card.clientHeight + 1);
}

export function stopWriting(shell: Shell): boolean {
  if (!isField(document.activeElement) || !part("calls").contains(document.activeElement)) return false;
  writing = null;
  document.activeElement.blur();
  shell.redraw();
  return true;
}

export function deckByKey(event: KeyboardEvent, shell: Shell): boolean {
  const call = shown[at];
  const { target } = event;
  if (!call || event.ctrlKey || event.metaKey || event.altKey || isField(target)) return false;
  const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
  const moves: Record<string, () => void> = {
    ArrowRight: () => step(1, shell),
    ArrowLeft: () => step(-1, shell),
    j: () => step(1, shell),
    k: () => step(-1, shell),
    s: () => later(shell),
    o: () => call.own && write(call, shell),
  };
  const move = moves[key];
  const isPressed = target instanceof Element && !!target.closest("button, a, summary");
  const answer = key === "Enter" ? (isPressed ? undefined : call.go?.act) : call.choices.find((choice) => choice.key.toLowerCase() === key)?.take;
  if (!move && !answer) return false;
  event.preventDefault();
  if (move) move();
  else if (!event.repeat && !call.isClosed && performance.now() - changedAt >= TIME_TO_SEE) answer?.();
  return true;
}

export function followSwipes(shell: Shell): void {
  const place = part("calls");
  let from: { x: number; y: number } | null = null;
  place.addEventListener("pointerdown", (event) => {
    from = event.pointerType === "mouse" || isField(event.target) ? null : { x: event.clientX, y: event.clientY };
  });
  place.addEventListener("pointercancel", () => (from = null));
  place.addEventListener("pointerup", (event) => {
    if (!from) return;
    const [x, y] = [event.clientX - from.x, event.clientY - from.y];
    from = null;
    if (Math.abs(x) > SWIPE && Math.abs(x) > Math.abs(y)) step(x < 0 ? 1 : -1, shell);
    else if (y < -SWIPE) later(shell);
  });
  new ResizeObserver(markTall).observe(place);
}
