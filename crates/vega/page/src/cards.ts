import { besideItsSend, button, h, IS_TOUCH, letGoOf } from "./dom.ts";
import { besideItsLinks, linked } from "./links.ts";
import { act } from "./server.ts";
import type { Decision, Plan } from "./types.ts";

export const drafts = new Map<string, string>();
const settled = new Map<string, number>();
const SHORT = 3;
export const TIME_TO_SEE = 400;
let movedAt = -TIME_TO_SEE;
let changedAt = -TIME_TO_SEE;
export const WHAT_TO_CHANGE = `What should change?${IS_TOUCH ? "" : " Then Enter"}`;
export const THEN_ENTER = IS_TOUCH ? "" : ", then Enter";

export interface Desk {
  tell(why: string): void;
  stay(item: Decision): void;
  leadOn(item: Decision, given: string): void;
  next(plan: Plan, item: Decision): void;
  redraw(): void;
}

export function name(item: Decision): string {
  if (!/[a-z]/i.test(item.id) || item.id === "answer") {
    return item.question.length > 32 ? `${item.question.slice(0, 31)}…` : item.question;
  }
  const said = item.id.replace(/[-_.]+/g, " ").trim();
  return said.charAt(0).toUpperCase() + said.slice(1);
}

function given(answers: Record<string, string>, item: Decision): string | undefined {
  return Object.hasOwn(answers, item.id) ? answers[item.id] : undefined;
}

export function ownWordsOf(plan: Plan, item: Decision): string | undefined {
  return given(plan.own, item);
}

export function pickOf(plan: Plan, item: Decision): string | undefined {
  return given(plan.picks, item);
}

export function answer(plan: Plan, item: Decision): string | null {
  return ownWordsOf(plan, item) ?? pickOf(plan, item) ?? null;
}

export function answerInWords(plan: Plan, item: Decision): string {
  const own = ownWordsOf(plan, item);
  if (own) return `“${own}”`;
  const picked = item.options.find((option) => option.key === pickOf(plan, item));
  return picked ? `${picked.key} · ${picked.label}` : "";
}

export function answers(plan: Plan): Record<string, string> {
  return { ...plan.picks, ...plan.own };
}

export function whole(plan: Plan): boolean {
  return plan.items.every((item) => answer(plan, item) !== null);
}

export function isReview(plan: Plan): boolean {
  return plan.artifact !== "" || plan.items.length > SHORT;
}

export function timesSettled(plan: Plan, item: Decision): number {
  return settled.get(`${plan.key}/${item.id}`) ?? 0;
}

export function markChanged(): void {
  changedAt = performance.now();
}

export function markMoved(): void {
  movedAt = performance.now();
}

export function markStill(): void {
  movedAt = -TIME_TO_SEE;
}

export function isStill(): boolean {
  return performance.now() - movedAt >= TIME_TO_SEE;
}

function isRead(): boolean {
  return performance.now() - changedAt >= TIME_TO_SEE;
}

function ownWords(key: string, hint: string, desk: Desk, send: (text: string) => Promise<boolean>): HTMLInputElement {
  const input: HTMLInputElement = h("input", {
    class: "own",
    type: "text",
    name: key,
    autocomplete: "off",
    enterkeyhint: "send",
    placeholder: hint,
    "aria-label": "Your own answer",
    input: () => void drafts.set(key, input.value),
    keydown: (event) => {
      const { key: pressed, isComposing } = event as KeyboardEvent;
      if (pressed !== "Enter" || isComposing || !input.value.trim()) return;
      event.preventDefault();
      if (!isRead()) return;
      const text = input.value;
      drafts.set(key, text);
      void send(text).then((sent) => {
        if (sent && drafts.get(key) === text) drafts.delete(key);
        settled.set(key, (settled.get(key) ?? 0) + 1);
        desk.redraw();
      });
    },
  });
  input.value = drafts.get(key) ?? "";
  return input;
}

export function withUnsentWords(plan: Plan): Decision | undefined {
  return plan.items.find((item) => {
    const typed = drafts.get(`${plan.key}/${item.id}`)?.trim();
    return !!typed && typed !== ownWordsOf(plan, item);
  });
}

export function propose(plan: Plan, item: Decision, text: string): void {
  const key = `${plan.key}/${item.id}`;
  const typed = drafts.get(key)?.trim();
  drafts.set(key, typed ? `${typed} ${text}` : text);
  settled.set(key, (settled.get(key) ?? 0) + 1);
}

export function ownWordsBox(plan: Plan, item: Decision): HTMLInputElement | null {
  return document.querySelector(`#review input[name="${CSS.escape(`${plan.key}/${item.id}`)}"]`);
}

function option(key: string, on: boolean, recommended: boolean, label: string, then: string, pick: () => void, writes = false): HTMLElement {
  const press = button(
    `opt${key.length > 2 ? " wide" : ""}${on ? " on" : ""}`,
    (event) => {
      if (event.detail > 1) return;
      if (writes || (isRead() && isStill())) pick();
      else if (event.detail) letGoOf(event);
    },
    h("b", {}, key),
    h("span", {}, ...linked(label), recommended && h("span", { class: "rec" }, "recommended")),
    then && h("span", { class: "then" }, ...linked(then)),
  );
  return besideItsLinks(press);
}

async function settle(plan: Plan, item: Decision, how: { key: string } | { text: string }, desk: Desk): Promise<boolean> {
  const about = { plan: plan.key, version: plan.version, item: item.id };
  desk.stay(item);
  const why = await act("key" in how ? { op: "pick", ...about, ...how } : { op: "own", ...about, ...how });
  desk.tell(why);
  const isBoxUntouched = "key" in how || drafts.get(`${plan.key}/${item.id}`) === how.text;
  if (!why && isBoxUntouched) desk.leadOn(item, "key" in how ? how.key : how.text.trim());
  return !why;
}

export function nextOpen(plan: Plan, item: Decision): Decision | undefined {
  return plan.items.find((one) => one.id !== item.id && answer(plan, one) === null);
}

function stateLine(plan: Plan, item: Decision, said: string, desk: Desk): HTMLElement {
  const given = plan.sending ? `Sending: ${said}` : `Your answer: ${said}`;
  const press = button("link next-open", () => desk.next(plan, item), "Next decision");
  press.disabled = !said || !nextOpen(plan, item);
  return h("div", { class: "state" }, h("span", { class: "given" }, ...(said ? linked(given) : [])), plan.items.length > 1 && press);
}

export function decisionCard(plan: Plan, item: Decision, place: string, desk: Desk, ask?: () => void): HTMLElement {
  const picked = pickOf(plan, item);
  const said = answerInWords(plan, item);
  const card = h(
    "div",
    { class: `dec${said ? " answered" : ""}`, "data-decision": item.id, tabindex: "-1", role: "group", "aria-label": item.question },
    !plan.approves && h("div", { class: "who" }, h("span", {}, place)),
    h("div", { class: "q" }, ...linked(item.question)),
    ...item.options.map((o) =>
      option(o.key, picked === o.key, item.recommend === o.key, o.label, o.then ?? "", () =>
        void settle(plan, item, { key: o.key }, desk).then(() => desk.redraw()),
      ),
    ),
    item.reason && item.recommend && h("div", { class: "reason" }, ...linked(`Why ${item.recommend}: ${item.reason}`)),
    plan.approves && option("B", ownWordsOf(plan, item) !== undefined, false, "Revise", "", () => ownWordsBox(plan, item)?.focus(), true),
    besideItsSend(ownWords(`${plan.key}/${item.id}`, plan.approves ? WHAT_TO_CHANGE : `Or answer in your own words${THEN_ENTER}`, desk, (text) => settle(plan, item, { text }, desk))),
    stateLine(plan, item, said, desk),
    ask && button("link ask-decision", ask, "Ask about this decision"),
  );
  if (plan.changing) card.append(h("div", { class: "reason" }, `${plan.task} is changing this question. The new text comes in a moment.`));
  if (plan.sending || plan.changing) card.querySelectorAll("button").forEach((press) => (press.disabled = true));
  return card;
}

export function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}
