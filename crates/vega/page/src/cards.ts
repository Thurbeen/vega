import { button, h } from "./dom.ts";
import { act, planNow } from "./server.ts";
import type { AgentQuestion, Decision, Ended, Permission, Plan, State } from "./types.ts";

const drafts = new Map<string, string>();
const chosen = new Map<string, string[][]>();
const onTheirWay = new Set<string>();
const settled = new Map<string, number>();
const SHORT = 3;

export interface Desk {
  open(plan: Plan): void;
  tell(why: string): void;
  next(plan: Plan, item: Decision): void;
  redraw(): void;
}

export interface Waiting {
  key: string;
  holds: number;
  who: string;
  about: string;
  card: () => HTMLElement;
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

function ownWords(key: string, desk: Desk, send: (text: string) => Promise<boolean>): HTMLInputElement {
  const input: HTMLInputElement = h("input", {
    class: "own",
    type: "text",
    name: key,
    autocomplete: "off",
    placeholder: "Or answer in your own words, then Enter",
    "aria-label": "Your own answer",
    input: () => void drafts.set(key, input.value),
    keydown: (event) => {
      const { key: pressed, isComposing } = event as KeyboardEvent;
      if (pressed !== "Enter" || isComposing || !input.value.trim()) return;
      event.preventDefault();
      const text = input.value;
      drafts.delete(key);
      void send(text).then((sent) => {
        if (!sent && !drafts.has(key)) drafts.set(key, text);
        settled.set(key, (settled.get(key) ?? 0) + 1);
        desk.redraw();
      });
    },
  });
  input.value = drafts.get(key) ?? "";
  return input;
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

function option(key: string, on: boolean, recommended: boolean, label: string, then: string, pick: () => void) {
  return button(
    `opt${key.length > 2 ? " wide" : ""}${on ? " on" : ""}`,
    (event) => {
      if (event.detail <= 1) pick();
    },
    h("b", {}, key),
    h("span", {}, label, recommended && h("span", { class: "rec" }, "recommended")),
    then && h("span", { class: "then" }, then),
  );
}

function head(who: string, holds: number): HTMLElement {
  return h("div", { class: "who" }, h("span", {}, who), holds > 1 && h("span", { class: "holds" }, `holds ${holds} workers`));
}

function from(task: string, repository: string): string {
  return repository ? `${task} · ${repository}` : task;
}

export async function send(plan: Plan, desk: Desk): Promise<boolean> {
  const why = await act({ op: "send", plan: plan.key, version: plan.version, answers: answers(plan) });
  desk.tell(why);
  return !why;
}

async function sendIfWhole(plan: Plan, desk: Desk): Promise<void> {
  const now = await planNow(plan.key);
  if (now && whole(now) && !now.sending) await send(now, desk);
}

async function settle(plan: Plan, item: Decision, how: { key: string } | { text: string }, desk: Desk): Promise<boolean> {
  const about = { plan: plan.key, version: plan.version, item: item.id };
  onTheirWay.add(plan.key);
  const why = await act("key" in how ? { op: "pick", ...about, ...how } : { op: "own", ...about, ...how });
  desk.tell(why);
  if (!why && isReview(plan)) desk.next(plan, item);
  else if (!why) await sendIfWhole(plan, desk);
  onTheirWay.delete(plan.key);
  return !why;
}

export function decisionCard(plan: Plan, item: Decision, place: string, desk: Desk, ask?: () => void): HTMLElement {
  const picked = pickOf(plan, item);
  const said = answerInWords(plan, item);
  const card = h(
    "div",
    { class: `dec${said ? " answered" : ""}`, "data-decision": item.id },
    head(place || from(plan.task, plan.repository), place ? 1 : plan.holds),
    h("div", { class: "q" }, item.question),
    ...item.options.map((o) =>
      option(o.key, picked === o.key, item.recommend === o.key, o.label, o.then ?? "", () =>
        void settle(plan, item, { key: o.key }, desk).then(() => desk.redraw()),
      ),
    ),
    item.reason && item.recommend && h("div", { class: "reason" }, `Why ${item.recommend}: ${item.reason}`),
    ownWords(`${plan.key}/${item.id}`, desk, (text) => settle(plan, item, { text }, desk)),
    said && h("div", { class: "state" }, plan.sending ? `Sending: ${said}` : `Your answer: ${said}. You can change it until you send.`),
    ask && button("link ask-decision", ask, "Ask about this decision"),
  );
  if (plan.changing) card.append(h("div", { class: "reason" }, `${plan.task} is changing this question. The new text comes in a moment.`));
  if (plan.sending || plan.changing) card.querySelectorAll("button").forEach((press) => (press.disabled = true));
  return card;
}

function planCard(plan: Plan, desk: Desk): HTMLElement {
  const done = plan.items.filter((item) => answer(plan, item) !== null).length;
  const left = done ? `, ${done} answered, not sent` : "";
  return h(
    "div",
    { class: "dec" },
    head(from(plan.task, plan.repository), plan.holds),
    h("div", { class: "q" }, `A plan to review: ${plan.title}`),
    plan.intro && h("div", { class: "intro" }, plan.intro),
    button("opt go", () => desk.open(plan), `Review the plan · ${count(plan.items.length, "decision")}${left}`),
  );
}

export function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}

function smallCard(plan: Plan, desk: Desk): HTMLElement {
  const alone = plan.items.length === 1;
  const place = (item: Decision) => (alone ? "" : `${from(plan.task, plan.repository)} · ${name(item)}`);
  const unsent = whole(plan) && !plan.sending && !plan.changing && !onTheirWay.has(plan.key);
  return h(
    "div",
    {},
    plan.intro && h("div", { class: "intro" }, plan.intro),
    ...plan.items.map((item) => decisionCard(plan, item, place(item), desk)),
    unsent && button("opt go", () => void send(plan, desk), alone ? "Send the answer" : "Send the answers"),
  );
}

function permissionCard(ask: Permission, desk: Desk): HTMLElement {
  const decide = (verdict: "once" | "always" | "deny") => () =>
    void act({ op: "decide", id: ask.id, verdict }).then((why) => desk.tell(why));
  return h(
    "div",
    { class: "dec" },
    head("VEGA asks for a permission", 1),
    h("div", { class: "q" }, `May VEGA use ${ask.tool}?`),
    ask.detail && h("div", { class: "code" }, ask.detail),
    option("A", false, false, "Allow it once", "", decide("once")),
    ask.always && option("B", false, false, ask.always, "The agent keeps this rule.", decide("always")),
    option(ask.always ? "C" : "B", false, false, "Deny", "VEGA is told no and goes on.", decide("deny")),
  );
}

function questionCard(request: AgentQuestion, desk: Desk): HTMLElement {
  const picks = chosen.get(request.id) ?? request.asks.map(() => []);
  chosen.set(request.id, picks);
  const typed = (at: number) => drafts.get(`${request.id}/${at}`)?.trim() ?? "";
  const ready = () => request.asks.every((_, at) => picks[at]?.length || typed(at));
  const simple = request.asks.length === 1 && !request.asks[0]?.several;
  const reply = async (declined: boolean): Promise<boolean> => {
    const open = !declined && !ready();
    const all = request.asks.map((_, at) => ({ picked: picks[at] ?? [], typed: typed(at) }));
    const why = open ? "A question has no answer yet." : await act({ op: "answer", id: request.id, answers: declined ? null : all });
    desk.tell(why);
    return !why;
  };
  return h(
    "div",
    { class: "dec" },
    head("VEGA asks you", 1),
    ...request.asks.flatMap((ask, at) => [
      h("div", { class: "q" }, ask.question),
      ...ask.options.map((o, n) =>
        option(String.fromCharCode(65 + n), !!picks[at]?.includes(o.label), o.recommended, o.name, o.description, () => {
          const before = picks[at] ?? [];
          const others = ask.several ? before.filter((label) => label !== o.label) : [];
          picks[at] = before.includes(o.label) && ask.several ? others : [...others, o.label];
          if (!ask.several) drafts.delete(`${request.id}/${at}`);
          if (simple) void reply(false);
          else desk.redraw();
        }),
      ),
      ownWords(`${request.id}/${at}`, desk, async (text) => {
        drafts.set(`${request.id}/${at}`, text);
        if (!ask.several) picks[at] = [];
        return ready() ? reply(false) : false;
      }),
    ]),
    !simple && button("opt go", () => void reply(false), "Answer"),
    button("link", () => void reply(true), "Do not answer"),
  );
}

function endedCard(ended: Ended, desk: Desk): HTMLElement {
  const tell = (why: string) => desk.tell(why);
  const text = `${ended.task} ended as ${ended.outcome}. Look at why and tell me what you suggest.`;
  const aside = () => act({ op: "aside", ended: ended.key });
  return h(
    "div",
    { class: "dec" },
    head(from(ended.task, ended.repository), ended.holds),
    h("div", { class: "q" }, `This worker ended as ${ended.outcome}.`),
    ended.summary && h("div", {}, ended.summary),
    option("A", false, false, "Ask VEGA what to do", "VEGA reads why and suggests a next step.", () =>
      void act({ op: "say", text }).then(async (why) => tell(why || (await aside()))),
    ),
    option("B", false, false, "Set it aside", "It leaves this list. Fleet keeps the Task.", () => void aside().then(tell)),
  );
}

function downCard(state: State, desk: Desk): HTMLElement {
  return h(
    "div",
    { class: "dec" },
    head("VEGA", 1),
    h("div", { class: "q" }, `The agent, ${state.name}, does not run.`),
    h("div", {}, "The conversation says why. Your workers are untouched."),
    button("opt go", () => void act({ op: "start" }).then((why) => desk.tell(why)), "Start it again"),
  );
}

export function waiting(state: State, desk: Desk): Waiting[] {
  const requests = state.requests.map((ask): Waiting =>
    ask.kind === "permission"
      ? { key: ask.id, holds: Infinity, who: "VEGA", about: `asks for a permission: ${ask.tool}`, card: () => permissionCard(ask, desk) }
      : { key: ask.id, holds: Infinity, who: "VEGA", about: ask.asks[0]?.question ?? "asks you", card: () => questionCard(ask, desk) },
  );
  const down: Waiting[] =
    state.agent === "down" ? [{ key: "down", holds: Infinity, who: "VEGA", about: "the agent does not run", card: () => downCard(state, desk) }] : [];
  const plans = state.plans.map((plan): Waiting => ({
    key: plan.key,
    holds: plan.holds,
    who: plan.task,
    about: isReview(plan) ? `a plan to review, ${count(plan.items.length, "decision")}` : (plan.items[0]?.question ?? ""),
    card: () => (isReview(plan) ? planCard(plan, desk) : smallCard(plan, desk)),
  }));
  const ended = state.ended.map((one): Waiting => ({
    key: one.key,
    holds: one.holds,
    who: one.task,
    about: `ended as ${one.outcome}`,
    card: () => endedCard(one, desk),
  }));
  return [...down, ...requests, ...[...plans, ...ended].sort((a, b) => b.holds - a.holds)];
}
