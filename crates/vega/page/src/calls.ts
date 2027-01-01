import { answer, answerInWords, answers, count, drafts, isReview, ownWordsOf, pickOf, THEN_ENTER, WHAT_TO_CHANGE, whole } from "./cards.ts";
import { isField } from "./dom.ts";
import { type Action, act } from "./server.ts";
import type { AgentQuestion, Ask, Decision, Ended, Open, Permission, Plan, Removals, Said, Signing, State } from "./types.ts";

const LONG_LINE = 140;
const SHORT_WORDS = 60;
const FEW_LINES = 3;
const MOST_NAMED = 3;
const NAMES_THAT_FIT = 75;

const CHANGING = "The worker is changing this question. The new text comes in a moment.";

const LETTERS = "ABCDEFGHILMNPQRTUVWXYZ";

export interface Choice {
  key: string;
  label: string;
  then: string;
  recommended: boolean;
  on: boolean;
  writes?: boolean;
  take: () => void;
}

export interface Go {
  label: string;
  then: string;
  act: () => void;
}

export interface Link {
  label: string;
  href?: string;
  act?: () => void;
}

export interface Call {
  key: string;
  version: string;
  kind: "question" | "plan" | "permission" | "merge" | "stuck" | "trust";
  holds: number;
  isVega: boolean;
  from: string;
  worker: string;
  task: string;
  words: string;
  since: number | null;
  asks: string;
  question: string;
  context: string;
  code: string;
  choices: Choice[];
  reason: string;
  note: string;
  isClosed: boolean;
  go: Go | null;
  own: { draft: string; hint: string; take: (text: string) => void } | null;
  ask: { draft: string; send: (text: string) => Promise<string> } | null;
  asked: Said[];
  links: Link[];
}

export interface Table {
  take(call: string, from: string, said: string, actions: Action[]): void;
  write(call: string): void;
  show(open: Open): void;
  tell(why: string): void;
  redraw(): void;
  hasQuestion(draft: string): boolean;
  showQuestion(call: string): void;
}

interface Given {
  picked: string[];
  typed: string;
}

const steps = new Map<string, number>();
const given = new Map<string, Given[]>();
let opened = "";

const plain = { version: "", task: "", words: "", since: null, context: "", code: "", choices: [], reason: "", note: "", isClosed: false, go: null, own: null, ask: null, asked: [], links: [] };

function lettersOf(keys: string[]): string[] {
  const isLetter = (key: string) => key.length === 1 && LETTERS.includes(key);
  const free = [...LETTERS].filter((letter) => !keys.includes(letter));
  return keys.map((key) => (isLetter(key) ? key : (free.shift() ?? "")));
}

function headline(text: string, long = LONG_LINE): [string, string] {
  const [first = "", ...more] = text.trim().split("\n");
  const end = first.length > long ? first.search(/[.?!]\s/) + 1 : 0;
  const question = end > 0 ? first.slice(0, end) : first;
  return [question, [first.slice(question.length), ...more].join("\n").trim()];
}

function quoted(text: string): string {
  const signs = [...text];
  return `“${signs.length > SHORT_WORDS ? `${signs.slice(0, SHORT_WORDS - 1).join("")}…` : text}”`;
}

function stepping(key: string, at: number, total: number, isAnswered: boolean, table: Table): Link[] {
  const go = (to: number) => () => {
    steps.set(key, to);
    table.redraw();
  };
  return [
    ...(at > 0 ? [{ label: "Back", act: go(at - 1) }] : []),
    ...(isAnswered && at < total - 1 ? [{ label: "Next", act: go(at + 1) }] : []),
  ];
}

function behind(state: State, task: string, change: string, shown: string, table: Table): Link[] {
  const other = state.artifacts.findLast((artifact) => artifact.task === task && artifact.id !== shown);
  return [
    ...(change ? [{ label: "Its change", href: change }] : []),
    ...(other ? [{ label: "Its page", act: () => table.show({ what: "artifact", task, id: other.id }) }] : []),
  ];
}

function ofWorker(one: Plan | Ended): Pick<Call, "key" | "holds" | "isVega" | "from" | "worker" | "task" | "words" | "since"> {
  const worker = one.repository ? `${one.task} · ${one.repository}` : one.task;
  return { key: one.key, holds: one.holds, isVega: false, from: one.request, worker, task: one.task, words: one.words ?? "", since: one.since ?? null };
}

function wholePlan(state: State, plan: Plan, table: Table): Call {
  const total = plan.items.length;
  const done = plan.items.filter((item) => answer(plan, item) !== null).length;
  const advised = plan.items.every((item) => item.recommend) ? ", each with a recommendation" : "";
  const inside = `${count(total, "decision")} inside${advised}.`;
  const isPlan = plan.artifact !== "";
  return {
    ...plain,
    ...ofWorker(plan),
    version: plan.version,
    kind: isPlan ? "plan" : "question",
    asks: isPlan ? "has a plan to approve" : "asks",
    question: isPlan ? plan.title : `${count(total, "decision")} to take`,
    context: [isPlan ? "" : plan.intro, isPlan ? inside : "", done ? `${done} answered, not sent.` : ""].filter(Boolean).join("\n"),
    go: {
      label: isPlan ? "Open the plan" : "Open the decisions",
      then: "read it, ask about it, and answer there",
      act: () => table.show({ what: "plan", key: plan.key }),
    },
    links: behind(state, plan.task, plan.change, plan.artifact, table),
  };
}

function approval(state: State, plan: Plan, item: Decision, table: Table): Call {
  const about = { plan: plan.key, version: plan.version, item: item.id };
  const settle = (action: Action, said: string) => table.take(plan.key, plan.request, said, [action]);
  const own = ownWordsOf(plan, item);
  const choice = { then: "", recommended: false };
  const [approve] = item.options;
  const toRead = wholePlan(state, plan, table);
  const card = { ...toRead, context: item.question, go: toRead.go && { ...toRead.go, then: "" } };
  if (plan.changing) return { ...card, note: CHANGING };
  return {
    ...card,
    choices: [
      ...(approve ? [{ ...choice, key: "A", label: approve.label, on: pickOf(plan, item) === approve.key, take: () => settle({ op: "pick", ...about, key: approve.key }, quoted(approve.label)) }] : []),
      { ...choice, key: "B", label: "Revise", on: own !== undefined, writes: true, take: () => table.write(plan.key) },
    ],
    note: whole(plan) ? `Your answer: ${answerInWords(plan, item)}. It is not sent yet.` : "",
    own: { draft: `${plan.key}/${item.id}`, hint: WHAT_TO_CHANGE, take: (text) => settle({ op: "own", ...about, text }, quoted(text)) },
  };
}

function kindOf(plan: Plan, item: Decision): [Call["kind"], string] {
  if (/^gate-merge\b/.test(plan.question)) return ["merge", "asks for your go to merge"];
  if (/\(delete\)/i.test(item.question)) return ["permission", "asks to delete"];
  if (/\(permissions?\)/i.test(item.question)) return ["permission", "asks for a permission"];
  return ["question", "asks"];
}

function smallQuestion(state: State, plan: Plan, table: Table): Call | null {
  const open = plan.items.findIndex((item) => answer(plan, item) === null);
  const at = Math.min(steps.get(plan.key) ?? (open < 0 ? Infinity : open), plan.items.length - 1);
  const item = plan.items[at];
  if (!item) return null;
  const isLast = plan.items.every((one) => one === item || answer(plan, one) !== null);
  const about = { plan: plan.key, version: plan.version, item: item.id };
  const draft = `${plan.key}/${item.id}`;
  const unasked = () => plan.items.findIndex((one) => table.hasQuestion(`${plan.key}/${one.id}`));
  const goToTheQuestion = () => {
    table.tell("Your question to the worker is not sent yet. Send it, or empty its field.");
    if (isField(document.activeElement)) return table.redraw();
    steps.set(plan.key, unasked());
    table.showQuestion(plan.key);
  };
  const settle = (action: Action, said: string) => {
    steps.delete(plan.key);
    if (isLast && unasked() < 0) return table.take(plan.key, plan.request, said, [action]);
    void act(action).then((why) => {
      if (why && action.op === "own") drafts.set(draft, action.text);
      if (isLast && !why && unasked() >= 0) return goToTheQuestion();
      table.tell(why);
      table.redraw();
    });
  };
  const [kind, asks] = kindOf(plan, item);
  const [question, rest] = headline(item.question);
  const total = plan.items.length;
  const letters = lettersOf(item.options.map((option) => option.key));
  const picked = item.options.findIndex((option) => option.key === pickOf(plan, item) && ownWordsOf(plan, item) === undefined);
  const said = picked < 0 ? answerInWords(plan, item) : `${letters[picked]} · ${item.options[picked]?.label}`;
  const send: Action = { op: "send", plan: plan.key, version: plan.version, answers: answers(plan) };
  const advised = (key: string) => key === item.recommend;
  return {
    ...plain,
    ...ofWorker(plan),
    version: plan.version,
    kind,
    asks: total > 1 ? `${asks}, ${at + 1} of ${total}` : asks,
    question,
    context: [rest, plan.intro].filter(Boolean).join("\n\n"),
    choices: item.options
      .map((option, n) => ({
        key: letters[n] ?? "",
        label: option.label,
        then: option.then ?? "",
        recommended: advised(option.key),
        on: pickOf(plan, item) === option.key && ownWordsOf(plan, item) === undefined,
        take: () => settle({ op: "pick", ...about, key: option.key }, quoted(option.label)),
      }))
      .toSorted((a, b) => Number(b.recommended) - Number(a.recommended)),
    reason: item.recommend && item.reason ? `Why ${letters[item.options.findIndex((option) => advised(option.key))] ?? item.recommend}: ${item.reason}` : "",
    note: plan.changing
      ? CHANGING
      : said && `Your answer: ${said}. It is not sent yet.`,
    isClosed: plan.changing,
    go: whole(plan)
      ? { label: total > 1 ? "Send the answers" : "Send the answer", then: "", act: () => (unasked() < 0 ? table.take(plan.key, plan.request, quoted(said), [send]) : goToTheQuestion()) }
      : null,
    own: { draft, hint: `Your answer${THEN_ENTER}`, take: (text) => settle({ op: "own", ...about, text }, quoted(text)) },
    ask: plan.changing ? null : { draft, send: (text) => act({ op: "query", ...about, text }) },
    asked: plan.asked,
    links: [...stepping(plan.key, at, total, !!said, table), ...behind(state, plan.task, plan.change, "", table)],
  };
}

function permission(ask: Permission, table: Table): Call {
  const choice = (key: string, label: string, then: string, verdict: "once" | "always" | "deny"): Choice => ({
    key,
    label,
    then,
    recommended: false,
    on: false,
    take: () => table.take(ask.id, "VEGA", quoted(label), [{ op: "decide", id: ask.id, verdict }]),
  });
  return {
    ...plain,
    key: ask.id,
    kind: "permission",
    holds: Infinity,
    isVega: true,
    from: "VEGA",
    worker: "",
    asks: "asks for a permission",
    question: `May VEGA use ${ask.tool}?`,
    code: ask.detail,
    choices: [
      choice("A", "Allow it once", "", "once"),
      ...(ask.always ? [choice("B", ask.always, "the agent keeps this rule", "always")] : []),
      choice(ask.always ? "C" : "B", "Deny", "VEGA is told no and goes on", "deny"),
    ],
  };
}

function isReady({ picked, typed }: Given): boolean {
  return picked.length > 0 || typed !== "";
}

function agentQuestion(request: AgentQuestion, table: Table): Call | null {
  const all = given.get(request.id) ?? request.asks.map((): Given => ({ picked: [], typed: "" }));
  given.set(request.id, all);
  const open = all.findIndex((one) => !isReady(one));
  const total = request.asks.length;
  const at = Math.min(steps.get(request.id) ?? (open < 0 ? total - 1 : open), total - 1);
  const ask: Ask | undefined = request.asks[at];
  const mine = all[at];
  if (!ask || !mine) return null;
  const finish = (said: string) => {
    if (!isReady(mine)) return table.tell("Pick at least one, or write your own.");
    steps.delete(request.id);
    if (!all.every(isReady)) return table.redraw();
    steps.set(request.id, at);
    table.take(request.id, "VEGA", said, [{ op: "answer", id: request.id, answers: all.map((one) => ({ ...one })) }]);
  };
  const pick = (label: string, name: string) => () => {
    if (!ask.several) {
      Object.assign(mine, { picked: [label], typed: "" });
      return finish(quoted(name));
    }
    steps.set(request.id, at);
    mine.picked = mine.picked.includes(label) ? mine.picked.filter((one) => one !== label) : [...mine.picked, label];
    table.redraw();
  };
  const names = () => ask.options.filter((option) => mine.picked.includes(option.label)).map((option) => option.name);
  const [question, context] = headline(ask.question);
  return {
    ...plain,
    key: request.id,
    kind: "question",
    holds: Infinity,
    isVega: true,
    from: "VEGA",
    worker: "",
    asks: total > 1 ? `asks, ${at + 1} of ${total}` : "asks",
    question,
    context,
    choices: ask.options
      .map((option, n): Choice => ({
        key: LETTERS[n] ?? "",
        label: option.name,
        then: option.description,
        recommended: option.recommended,
        on: mine.picked.includes(option.label),
        take: pick(option.label, option.name),
      }))
      .toSorted((a, b) => Number(b.recommended) - Number(a.recommended)),
    go: ask.several ? { label: "Answer", then: "pick one or more", act: () => finish(quoted(names().join(", "))) } : null,
    own: {
      draft: `${request.id}/${at}`,
      hint: `Your answer${THEN_ENTER}`,
      take: (text) => {
        mine.typed = text;
        if (!ask.several) mine.picked = [];
        finish(quoted([...names(), text].join(", ")));
      },
    },
    links: [
      ...stepping(request.id, at, total, isReady(mine), table),
      { label: "Do not answer", act: () => table.take(request.id, "VEGA", "with no answer", [{ op: "answer", id: request.id, answers: null }]) },
    ],
  };
}

function stuck(state: State, ended: Ended, table: Table): Call {
  const about = ended.trust
    ? ended.trust.isGiven ? `${ended.task} waits for its start: its agent trusts ${ended.trust.name} now.` : `${ended.task} waits: ${ended.trust.agent} asks whether to trust ${ended.trust.folders.join(" and ") || ended.trust.name}.`
    : ended.outcome === "broken" ? `Fleet has a problem with the session of ${ended.task}.` : `${ended.task} ended as ${ended.outcome}.`;
  const aside: Action = { op: "aside", ended: ended.key };
  const tellVega = (said: string, text: string) => table.take(ended.key, ended.request, said, [aside, { op: "say", text: `${about} ${text}` }]);
  const [question, context] = headline(ended.summary || "It gave no reason.", 0);
  return {
    ...plain,
    ...ofWorker(ended),
    kind: "stuck",
    asks: ended.outcome === "failed" ? "has failed" : "is stuck",
    question,
    context,
    choices: [
      {
        key: "A",
        label: "Ask VEGA what to do",
        then: "VEGA reads why and suggests a next step",
        recommended: false,
        on: false,
        take: () => tellVega("“Ask VEGA what to do”", "Look at why and tell me what you suggest."),
      },
      {
        key: "B",
        label: "Set it aside",
        then: "it leaves the deck; Fleet keeps the Task",
        recommended: false,
        on: false,
        take: () => table.take(ended.key, ended.request, "“Set it aside”", [aside]),
      },
    ],
    own: { draft: ended.key, hint: `Tell VEGA what to do with it${THEN_ENTER}`, take: (text) => tellVega(quoted(text), text) },
    links: behind(state, ended.task, ended.change, "", table),
  };
}

function trusting(state: State, ended: Ended, asked: NonNullable<Ended["trust"]>, table: Table): Call {
  const now = (action: Action) => () => void act(action).then(table.tell);
  const choice = { recommended: false, on: false };
  const card = stuck(state, ended, table);
  const choices = [
    ...(asked.isGiven ? [{ ...choice, label: "Start it", then: "", take: now({ op: "trust", task: ended.task, grant: "" }) }] : []),
    ...(asked.grant ? [{ ...choice, label: "Trust it", then: "The worker goes on.", take: now({ op: "trust", task: ended.task, grant: asked.grant }) }] : []),
    ...(asked.hasSession ? [{ ...choice, label: "Open its session", then: "You answer there.", take: now({ op: "worker", task: ended.task, deed: "session" }) }] : []),
    ...card.choices,
  ];
  const numbered = choices.map((one, at) => ({ ...one, key: LETTERS[at]! }));
  if (asked.isGiven) return { ...card, kind: "question", asks: "waits for you to start it", question: `Its agent trusts ${asked.name} now.`, context: "", choices: numbered };
  const [named, their] = asked.folders.length > 1 ? [`these ${asked.folders.length} folders`, "their"] : [asked.name, "its"];
  return {
    ...card,
    kind: "trust",
    asks: "waits for you to trust its folder",
    question: asked.grant ? `Trust ${named}?` : `${asked.agent} asks whether to trust ${named}.`,
    context: `${asked.grant ? asked.agent : "It"} then reads ${their} settings and can run ${their} code without asking.`,
    code: [...asked.folders, asked.grant ? `Trust it saves this for good in ${asked.settings}` : ""].filter(Boolean).join("\n"),
    choices: numbered,
  };
}

function down(state: State, table: Table): Call {
  return {
    ...plain,
    key: "down",
    kind: "stuck",
    holds: Infinity,
    isVega: true,
    from: "VEGA",
    worker: "",
    asks: "has stopped",
    question: `The agent, ${state.name}, does not run.`,
    context: "Your workers are untouched.",
    go: { label: "Start it again", then: "", act: () => void act({ op: "start" }).then(table.tell) },
  };
}

function signedOut(state: State, signing: Signing, table: Table): Call {
  const press = (op: "signin" | "terminal" | "start") => () => void act({ op }).then(table.tell);
  const card = { ...down(state, table), asks: state.refusal ? "cannot start" : "is signed out", go: null };
  const isDone = { label: "I have signed in", act: press("start") };
  const notices = "VEGA notices when you are done.";
  if (signing === "browser") {
    const links = [{ label: "No browser opened, or it shows a code", act: press("terminal") }, isDone];
    return { ...card, question: "Finish in your browser.", context: notices, links };
  }
  if (signing === "terminal") {
    const links = [{ label: "Start again", act: press("signin") }, isDone];
    return { ...card, question: "Finish in the terminal window.", context: notices, code: "claude auth login", links };
  }
  return {
    ...card,
    question: state.refusal ? "Claude Code refuses this sign-in." : "Sign in to Claude Code again.",
    context: [signing === "failed" && "The sign-in did not finish.", state.refusal].filter(Boolean).join(" ") || "VEGA does not see your login.",
    go: { label: "Open the sign-in", then: "", act: press("signin") },
    links: [{ label: "In a terminal", act: press("terminal") }, isDone],
  };
}

function ofPlan(state: State, plan: Plan, table: Table): Call | null {
  const [item] = plan.items;
  if (plan.approves && item) return approval(state, plan, item, table);
  return isReview(plan) ? wholePlan(state, plan, table) : smallQuestion(state, plan, table);
}

function whoGoes(workers: string[]): string {
  const names = `${workers.slice(0, -1).join(", ")} and ${workers.at(-1)}`;
  return workers.length <= MOST_NAMED && names.length <= NAMES_THAT_FIT ? names : `${workers.length} finished workers`;
}

function removal({ version, workers, lines }: Removals, table: Table): Call {
  const [one, ...others] = workers;
  const isOne = !others.length;
  const more = opened === version ? 0 : Math.max(0, lines.length - FEW_LINES);
  const settle = (label: string, remove: boolean) => () => table.take("removal", "VEGA", quoted(label), [{ op: "removal", version, remove }]);
  const them = isOne ? "it" : "them";
  const showAll = () => {
    opened = version;
    table.redraw();
  };
  return {
    ...plain,
    key: "removal",
    version,
    kind: "question",
    holds: 0,
    isVega: true,
    from: "VEGA",
    worker: "",
    asks: "asks",
    question: isOne ? `Remove ${one}? It has work that is saved nowhere else.` : `Remove ${whoGoes(workers)}? They have work that is saved nowhere else.`,
    context: lines.slice(0, lines.length - more).join("\n"),
    choices: [
      { key: "A", label: `Keep ${them}`, then: "VEGA asks again only when something changes.", recommended: true, on: false, take: settle(`Keep ${them}`, false) },
      { key: "B", label: `Remove ${them}`, then: "Files that git ignores are gone for good. Fleet keeps the other files for a while, and the branch stays.", recommended: false, on: false, take: settle(`Remove ${them}`, true) },
    ],
    links: more ? [{ label: `and ${more} more ${more === 1 ? "line" : "lines"}`, act: showAll }] : [],
  };
}

export function callsOf(state: State, table: Table): Call[] {
  const ofVega = state.requests.map((ask) => (ask.kind === "permission" ? permission(ask, table) : agentQuestion(ask, table)));
  const ofPlans = state.plans.filter((plan) => !plan.sending).map((plan) => ofPlan(state, plan, table));
  const ofWorkers = [...ofPlans, ...state.ended.map((ended) => (ended.trust ? trusting(state, ended, ended.trust, table) : stuck(state, ended, table)))].filter((call) => call !== null);
  return [
    ...(state.agent === "down" ? [state.signing ? signedOut(state, state.signing, table) : down(state, table)] : []),
    ...ofVega.filter((call) => call !== null),
    ...ofWorkers.sort((a, b) => b.holds - a.holds),
    ...(state.removals ? [removal(state.removals, table)] : []),
  ];
}
