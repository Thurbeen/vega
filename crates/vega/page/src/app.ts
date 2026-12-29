import { askByKey, closePane, leaveReader } from "./ask.ts";
import { answer, answerInWords, answers, count, type Desk, ownWordsBox, withUnsentWords } from "./cards.ts";
import { ignoreInputMeantForAPage } from "./calm.ts";
import { type Command, commands, matching, ownCommand } from "./commands.ts";
import { calls, deckByKey, drawDeck, hearNoKeys, hearKeys, followSwipes, stopWriting, take } from "./deck.ts";
import { button, h, isField, part, redraw } from "./dom.ts";
import { drawReview, forget, goTo, leavePage, type Shell } from "./review.ts";
import { act, follow } from "./server.ts";
import { drawSetup, lost } from "./setup.ts";
import { drawTalk, lastWord } from "./talk.ts";
import type { Decision, Open, Plan, State } from "./types.ts";

const LONG_PASTE = 600;

const box = part<HTMLTextAreaElement>("box");
let state: State | null = null;
let open: Open = { what: "nothing" };
let pasted: string[] = [];
let heard = 0;

const OWN: Command[] = [{ name: "raw", about: "open this conversation in Claude's own screen", run: askWhy }];

const shell: Shell & Desk = {
  show(next) {
    open = next;
    forget();
    closePop();
    render();
    if (next.what === "talk") {
      part("talk").scrollTop = part("talk").scrollHeight;
      box.focus();
      return;
    }
    const plan = planOpen();
    const now = plan?.items.find((item) => answer(plan, item) === null);
    if (plan && now && plan.items.some((item) => answer(plan, item) !== null)) goTo(plan, now.id);
    part("document").focus({ preventScroll: true });
  },
  close() {
    open = { what: "nothing" };
    closePop();
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    render();
    hearKeys();
  },
  send(plan) {
    const [item] = plan.items;
    const unsent = withUnsentWords(plan);
    if (unsent) {
      goTo(plan, unsent.id);
      render();
      ownWordsBox(plan, unsent)?.focus();
      return shell.tell("Your words are not in the answer yet: press Enter, or empty the box.");
    }
    const said = plan.approves && item ? answerInWords(plan, item) : plan.items.length === 1 ? "1 decision" : `${plan.items.length} decisions`;
    const send = { op: "send", plan: plan.key, version: plan.version, answers: answers(plan) } as const;
    shell.close();
    void take(shell, plan.key, `${said} · ${plan.request}`, [send]);
  },
  tell(why) {
    const notice = part("notice");
    notice.textContent = why;
    notice.hidden = !why;
  },
  next: moveOn,
  redraw: render,
  pop(...children) {
    const pop = part("pop");
    pop.replaceChildren(...children);
    pop.hidden = false;
  },
};

function planOpen(): Plan | undefined {
  const { what } = open;
  return what === "plan" ? state?.plans.find((plan) => open.what === "plan" && plan.key === open.key) : undefined;
}

function moveOn(shown: Plan, item: Decision): void {
  const plan = state?.plans.find((one) => one.key === shown.key) ?? shown;
  const left = plan.items.find((one) => one.id !== item.id && answer(plan, one) === null);
  goTo(plan, left?.id ?? item.id);
  render();
}

function closePop(): void {
  part("pop").hidden = true;
}

function askWhy(said: string): void {
  const leave = (why: string) => {
    closePop();
    void act({ op: "raw", why }).then(shell.tell);
  };
  if (said) return leave(said);
  shell.pop(
    h("b", {}, "What do you miss here?"),
    h("small", { class: "dim" }, "The answer is kept in Fleet, on VEGA's own Task. Then Claude's own screen opens in its terminal."),
    ...["typing", "reading", "something else"].map((why) =>
      button("entry", () => leave(why), h("i", { class: "dot" }), h("span", {}, why.charAt(0).toUpperCase() + why.slice(1))),
    ),
  );
}

function showWorkers(): void {
  const now = state;
  if (!now) return;
  const names = [...new Set([...now.workers.map((worker) => worker.name), ...now.artifacts.map((artifact) => artifact.task)])];
  const rows = names.flatMap((name) => {
    const worker = now.workers.find((one) => one.name === name);
    const about = worker ? [worker.repository, worker.state].filter(Boolean).join(" · ") : "ended";
    const bad = now.ended.some((one) => one.task === name);
    return [
      h(
        "div",
        { class: "entry" },
        h("i", { class: `dot${bad ? " bad" : worker?.state === "asks" ? " waits" : ""}` }),
        h("span", {}, h("b", {}, name), " ", h("small", {}, about)),
        h("span", { class: "end" }, worker?.merges ?? ""),
      ),
      ...now.artifacts
        .filter((artifact) => artifact.task === name)
        .map((artifact) =>
          button(
            "entry",
            () => shell.show({ what: "artifact", task: artifact.task, id: artifact.id }),
            h("i"),
            h("span", {}, artifact.title),
            h("span", { class: "end" }, `r${artifact.revision} · open`),
          ),
        ),
    ];
  });
  shell.pop(...rows);
}

function isReviewing(): boolean {
  return open.what === "plan" || open.what === "artifact";
}

function mayBeTyping(): boolean {
  const active = document.activeElement;
  return (isField(active) || active instanceof HTMLIFrameElement) && active.checkVisibility();
}

function render(): void {
  const wasTyping = mayBeTyping();
  draw();
  if (wasTyping && !mayBeTyping()) hearNoKeys();
}

function draw(): void {
  if (!state) return;
  const others = calls(state, shell).filter((one) => open.what !== "plan" || one.key !== open.key);
  if (isReviewing() && !drawReview(state, open, others, shell)) open = { what: "nothing" };
  const reviewing = isReviewing();
  if (!reviewing) {
    leavePage();
    leaveReader();
  }
  document.body.dataset.mode = reviewing ? "review" : open.what === "talk" ? "talk" : "quiet";
  const { workers } = state;
  part("workers").textContent = count(workers.length, "worker");
  drawTalk(part("talk"), state);
  drawDeck(state, shell);
  drawToTalk(state);
  redraw(part("peek"), lastWord(state), () => [h("span", {}, state ? lastWord(state) : ""), h("b", {}, "Open the conversation")]);
  drawUnder();
}

function drawToTalk(now: State): void {
  const said = now.log.filter((entry) => entry.who === "vega" || entry.who === "error").length;
  if (open.what === "talk" || now.agent === "starting") heard = said;
  heard = Math.min(heard, said);
  part("to-talk").textContent = open.what === "talk" ? "Close · Esc" : said > heard ? "Conversation · new" : "Conversation";
}

function drawUnder(): void {
  if (!state) return;
  const said =
    state.agent === "raw"
      ? `The conversation is open in Claude's own screen: fleet attach ${state.task}. It comes back here when you leave it.`
      : state.agent === "starting"
        ? "VEGA is starting. You can type already."
        : state.fleetError
          ? `Fleet does not answer: ${state.fleetError}`
          : state.busy
            ? "VEGA is working. You can keep typing."
            : "";
  part("under").hidden = !said;
  part("working").textContent = said;
  part("stop").hidden = !state.busy;
  part("stop").textContent = open.what === "nothing" ? "Stop · Esc" : "Stop";
}

function drawChips(): void {
  part("chips").replaceChildren(
    ...pasted.map((text, at) =>
      button("", () => {
        pasted = pasted.filter((_, one) => one !== at);
        drawChips();
      }, `pasted text · ${count(text.split("\n").length, "line")}, sent whole ×`),
    ),
  );
}

function fit(): void {
  box.style.height = "";
  box.style.height = `${Math.min(168, box.scrollHeight + 2)}px`;
}

let marked = 0;

function offered(): Command[] {
  return matching(commands(state, OWN), box.value);
}

function drawSlash(): void {
  const list = offered();
  marked = Math.min(marked, Math.max(0, list.length - 1));
  part("slash").hidden = !list.length;
  part("slash").replaceChildren(
    ...list.map((command, at) =>
      button(at === marked ? "on" : "", () => run(command), h("b", {}, `/${command.name}`), h("span", {}, command.about)),
    ),
  );
}

function run(command: Command): void {
  if (command.run) {
    empty();
    command.run("");
  } else {
    void say(`/${command.name}`);
  }
}

function empty(): void {
  box.value = "";
  pasted = [];
  marked = 0;
  fit();
  drawChips();
  drawSlash();
}

async function say(typed: string): Promise<void> {
  const text = [typed.trim(), ...pasted].filter(Boolean).join("\n\n");
  if (!text) return;
  const kept = { typed, pasted };
  empty();
  if (open.what === "talk") part("talk").scrollTop = part("talk").scrollHeight;
  const why = await act({ op: "say", text });
  shell.tell(why);
  if (why && !box.value) {
    box.value = kept.typed;
    pasted = kept.pasted;
    fit();
    drawChips();
  }
}

box.addEventListener("input", () => {
  marked = 0;
  fit();
  drawSlash();
});
box.addEventListener("paste", (event) => {
  const text = event.clipboardData?.getData("text") ?? "";
  if (text.length <= LONG_PASTE) return;
  event.preventDefault();
  pasted.push(text);
  drawChips();
});
box.addEventListener("keydown", (event) => {
  const list = offered();
  if (event.isComposing) return;
  if (list.length && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
    event.preventDefault();
    marked = (marked + (event.key === "ArrowDown" ? 1 : list.length - 1)) % list.length;
    drawSlash();
  } else if (event.key === "ArrowUp" && !box.value) {
    event.preventDefault();
    box.value = state?.log.findLast((entry) => entry.who === "you")?.text ?? "";
    fit();
  } else if (event.key === "Enter" && !event.shiftKey) {
    event.preventDefault();
    const command = list[marked];
    const [ours, said] = ownCommand(OWN, box.value);
    if (command) run(command);
    else if (ours) {
      empty();
      ours(said);
    }
    else void say(box.value);
  }
});
ignoreInputMeantForAPage();
document.addEventListener("keydown", (event) => {
  const isPress = ["Enter", " "].includes(event.key) && event.target instanceof Element && !!event.target.closest("button, a");
  const woke = (isPress || event.key === "Escape" || event.key.startsWith("Arrow")) && hearKeys();
  if (askByKey(event)) return;
  const isDeck = open.what === "nothing" && part("pop").hidden && document.body.dataset.mode === "quiet";
  if (event.key === "/" && !isReviewing() && !isField(event.target)) {
    event.preventDefault();
    return box.focus();
  }
  if (isDeck && deckByKey(event, shell)) return;
  if (event.key !== "Escape") return;
  if (!part("pop").hidden) closePop();
  else if (stopWriting(shell)) return;
  else if (closePane()) return;
  else if (open.what !== "nothing") shell.close();
  else if (woke) return;
  else if (state?.busy) void act({ op: "stop" }).then(shell.tell);
  else box.blur();
});
document.addEventListener(
  "click",
  (event) => {
    if (event.target instanceof Node && !part("pop").contains(event.target)) closePop();
  },
  true,
);
part("workers").addEventListener("click", showWorkers);
part("peek").addEventListener("click", () => shell.show({ what: "talk" }));
part("to-talk").addEventListener("click", () => (open.what === "talk" ? shell.close() : shell.show({ what: "talk" })));
document.addEventListener("pointerdown", hearKeys, true);
followSwipes(shell);
part("stop").addEventListener("click", () => void act({ op: "stop" }).then(shell.tell));

follow(
  (now) => {
    if (now.setup) return drawSetup(now.setup);
    state = now;
    if (part("notice").dataset.lost) {
      delete part("notice").dataset.lost;
      shell.tell("");
    }
    render();
  },
  () => {
    if (document.body.dataset.mode === "setup") return lost();
    part("notice").dataset.lost = "yes";
    shell.tell("VEGA does not answer. This window waits for it.");
  },
);
