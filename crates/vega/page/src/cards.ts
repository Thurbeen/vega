import { button, h } from "./dom.ts";
import { act } from "./server.ts";
import type { AgentQuestion, Decision, Ended, Permission, Plan, State } from "./types.ts";

const drafts = new Map<string, string>();
const chosen = new Map<string, string[][]>();
const SHORT = 3;

export interface Desk {
  open(plan: Plan): void;
  tell(why: string): void;
  answered(plan: Plan, item: Decision): void;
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

export function answer(plan: Plan, item: Decision): string | null {
  return plan.own[item.id] ?? plan.picks[item.id] ?? null;
}

export function answerInWords(plan: Plan, item: Decision): string {
  const own = plan.own[item.id];
  if (own) return `“${own}”`;
  const picked = item.options.find((option) => option.key === plan.picks[item.id]);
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

function ownWords(key: string, send: (text: string) => void): HTMLInputElement {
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
      send(input.value);
      drafts.delete(key);
    },
  });
  input.value = drafts.get(key) ?? "";
  return input;
}

function option(key: string, on: boolean, recommended: boolean, label: string, then: string, pick: () => void) {
  return button(
    `opt${key.length > 2 ? " wide" : ""}${on ? " on" : ""}`,
    pick,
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
  const why = await act({ op: "send", plan: plan.key, answers: answers(plan) });
  desk.tell(why);
  return !why;
}

async function settle(plan: Plan, item: Decision, how: { key: string } | { text: string }, desk: Desk): Promise<void> {
  const why =
    "key" in how
      ? await act({ op: "pick", plan: plan.key, item: item.id, key: how.key })
      : await act({ op: "own", plan: plan.key, item: item.id, text: how.text });
  desk.tell(why);
  if (!why) desk.answered(plan, item);
}

export function decisionCard(plan: Plan, item: Decision, place: string, desk: Desk): HTMLElement {
  const picked = plan.picks[item.id];
  const said = answerInWords(plan, item);
  const card = h(
    "div",
    { class: `dec${said ? " answered" : ""}`, "data-decision": item.id },
    head(place || from(plan.task, plan.repository), place ? 1 : plan.holds),
    h("div", { class: "q" }, item.question),
    ...item.options.map((o) =>
      option(o.key, picked === o.key, item.recommend === o.key, o.label, o.then ?? "", () =>
        void settle(plan, item, { key: o.key }, desk),
      ),
    ),
    item.reason && item.recommend && h("div", { class: "reason" }, `Why ${item.recommend}: ${item.reason}`),
    ownWords(`${plan.key}/${item.id}`, (text) => void settle(plan, item, { text }, desk)),
    said && h("div", { class: "state" }, plan.sending ? `Sending: ${said}` : `Your answer: ${said}. You can change it until you send.`),
  );
  if (plan.sending) card.querySelectorAll<HTMLButtonElement | HTMLInputElement>("button, input").forEach((e) => (e.disabled = true));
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
    button("opt go", () => desk.open(plan), `Review the plan · ${count(plan.items.length, "decision")}${left}`),
  );
}

export function count(n: number, one: string): string {
  return `${n} ${one}${n === 1 ? "" : "s"}`;
}

function smallCard(plan: Plan, desk: Desk): HTMLElement {
  const [only] = plan.items;
  if (only && plan.items.length === 1) return decisionCard(plan, only, "", desk);
  return h("div", {}, ...plan.items.map((item) => decisionCard(plan, item, `${from(plan.task, plan.repository)} · ${name(item)}`, desk)));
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
  const reply = (declined: boolean) => {
    if (!declined && !ready()) return desk.tell("A question has no answer yet.");
    const all = request.asks.map((_, at) => ({ picked: picks[at] ?? [], typed: typed(at) }));
    void act({ op: "answer", id: request.id, answers: declined ? null : all }).then((why) => desk.tell(why));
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
          if (simple) reply(false);
          else desk.redraw();
        }),
      ),
      ownWords(`${request.id}/${at}`, (text) => {
        drafts.set(`${request.id}/${at}`, text);
        if (!ask.several) picks[at] = [];
        if (ready()) reply(false);
      }),
    ]),
    !simple && button("opt go", () => reply(false), "Answer"),
    button("link", () => reply(true), "Do not answer"),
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
