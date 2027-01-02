import { askByKey, closePane, leaveReader } from "./ask.ts";
import { answer, answerInWords, answers, count, type Desk, markMoved, markStill, nextOpen, ownWordsBox, withUnsentWords } from "./cards.ts";
import { draw as drawBlocks } from "./blocks.ts";
import { ignoreInputMeantForAPage } from "./calm.ts";
import { type Command, commands, matching, ownCommand } from "./commands.ts";
import { drawCrew, needsStart, stateOf } from "./crew.ts";
import { calls, deckByKey, deckDeeds, drawDeck, followPulls, forgetWhatOthersEntered, growBack, hearKeys, hearNoKeys, isKnown, stopWriting, take } from "./deck.ts";
import { button, followPresses, h, isField, isInSight, isPressing, part, redraw, starOfVega } from "./dom.ts";
import { drawCleaned, openCleaned } from "./cleaned.ts";
import { drawEarlier, drawThing, isFinishedWorkInView } from "./earlier.ts";
import { filesHere, forgetFiles, hasFiles, idsOfFiles, showWhatIsOpened, takeFiles } from "./files.ts";
import { linked } from "./links.ts";
import { flyName, play } from "./motion.ts";
import { drawReview, focusDecision, focusWayOn, followKeysInPlan, followPlaceOfCard, forget, goTo, leadOn, leavePage, openDecision, type Shell, stayAt } from "./review.ts";
import { act, follow } from "./server.ts";
import { drawSessions, followSessions, glyphOf, keepingTheStar, placeSky, returnToSession, showMoments } from "./sessions.ts";
import { drawSetup, lost } from "./setup.ts";
import { scatterStars, wear } from "./sky.ts";
import { drawSettings } from "./settings.ts";
import { drawShelf, tileOf } from "./shelf.ts";
import { type Deed, isPaletteKey, isSheetOpen, showKeys, showPalette, whenSheetCloses } from "./sheet.ts";
import { open as openTheDay } from "./sign.ts";
import { keepFocusFromPictures } from "./things.ts";
import type { Decision, Finished, Open, Plan, State } from "./types.ts";
import { tellWhenUsed } from "./used.ts";

const LONG_PASTE = 600;
const PAUSE_IN_TYPING = 1500;
const EXAMPLE = "Tell VEGA, for example: fix the login loop in my web shop";

const box = part<HTMLTextAreaElement>("box");
let told = "";
let lastKeyForPage = -PAUSE_IN_TYPING;
let state: State | null = null;
let open: Open = { what: "nothing" };
let pasted: string[] = [];

const OWN: Command[] = [{ name: "raw", about: "open this conversation in Claude's own screen", run: askWhy }];

const shell: Shell & Desk = {
  show(next) {
    open = next;
    forget();
    closePop();
    render();
    if (next.what === "earlier" || next.what === "settings" || next.what === "thing" || next.what === "crew") {
      return part(next.what).focus({ preventScroll: true });
    }
    const plan = planOpen();
    const now = plan?.items.find((item) => answer(plan, item) === null);
    if (plan && now && plan.items.some((item) => answer(plan, item) !== null)) goTo(plan, now.id);
    part("document").focus({ preventScroll: true });
  },
  close() {
    const isLeavingSettings = open.what === "settings";
    const isLeavingWorker = open.what === "crew" && part("crew").contains(document.activeElement);
    if (open.what === "plan" || open.what === "artifact") markStill();
    open = { what: "nothing" };
    closePop();
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    render();
    hearKeys();
    returnToSession(isLeavingWorker);
    if (isLeavingSettings) part("to-settings").focus({ preventScroll: true });
  },
  send(plan) {
    const [item] = plan.items;
    const unsent = withUnsentWords(plan);
    if (unsent) {
      openDecision(plan, unsent.id);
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
    told = why;
    if (!isPressing()) minding(showTold);
  },
  stay: (item) => stayAt(item.id),
  leadOn,
  next: moveOn,
  redraw: render,
  pop(...children) {
    const pop = part("pop");
    pop.replaceChildren(...children);
    pop.style.maxHeight = "";
    pop.hidden = false;
  },
};

function planOpen(): Plan | undefined {
  const { what } = open;
  return what === "plan" ? state?.plans.find((plan) => open.what === "plan" && plan.key === open.key) : undefined;
}

function moveOn(plan: Plan, item: Decision): void {
  const left = nextOpen(plan, item);
  if (left) openDecision(plan, left.id);
  render();
  if (left) focusDecision(left.id);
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

function showEarlier(): void {
  if (open.what === "earlier") shell.close();
  else shell.show({ what: "earlier" });
}

function showCleaned(): void {
  shell.show({ what: "earlier" });
  openCleaned();
}

function showSettings(): void {
  if (open.what === "settings") shell.close();
  else shell.show({ what: "settings" });
}

function showWorkers(): void {
  if (open.what === "crew") shell.close();
  else shell.show({ what: "crew", worker: null });
}

function isDeckShown(): boolean {
  return open.what === "nothing" && document.body.dataset.mode === "quiet";
}

function deeds(): Deed[] {
  return [
    ...(isDeckShown() ? deckDeeds(shell) : []),
    ...(isReviewing() ? [] : [{ name: "Workers", key: "W", run: showWorkers }]),
    { name: "Earlier: what was made and said", key: "N", run: () => shell.show({ what: "earlier" }) },
    { name: "Settings: look, new workers, clean up, phone", run: () => shell.show({ what: "settings" }) },
    { name: "What was cleaned", run: showCleaned },
    { name: "Keys", key: "?", run: showKeys },
    { name: "Open this conversation in Claude's own screen", run: () => askWhy("") },
  ];
}

function tasksNamed(typed: string): Deed[] {
  const workers = isReviewing() ? [] : (state?.workers ?? []);
  return workers.filter(({ name }) => name.toLowerCase().includes(typed.toLowerCase())).map((worker) => ({ name: `${worker.name} · ${stateOf(worker)}`, run: () => shell.show({ what: "crew", worker: worker.name }) }));
}

function isReviewing(): boolean {
  return open.what === "plan" || open.what === "artifact";
}

function mayBeTyping(): boolean {
  const active = document.activeElement;
  return (isField(active) || active instanceof HTMLIFrameElement) && active.checkVisibility();
}

function showTold(): void {
  const notice = part("notice");
  if (notice.dataset.told !== told) {
    notice.dataset.told = told;
    notice.replaceChildren(...(told ? [h("span", {}, ...linked(told)), button("link", readAll, "Read all")] : []));
  }
  fitNotice();
}

function fitNotice(): void {
  const [text, press] = part("notice").children;
  if (!text || !(press instanceof HTMLElement)) return;
  press.hidden = true;
  press.hidden = text.scrollHeight <= text.clientHeight + 1;
}

function isReadingAll(): boolean {
  const pop = part("pop");
  return !pop.hidden && !!pop.querySelector(".told");
}

function readAll(): void {
  shell.pop(h("p", { class: "told" }, ...linked(told)));
  const below = [part("sent"), part("done")].filter(isInSight).map((one) => one.getBoundingClientRect().top);
  const pop = part("pop");
  pop.style.maxHeight = `${Math.min(...below) - pop.getBoundingClientRect().top - 8}px`;
}

function placesOfAnswers(): string[] {
  return ["#calls .choice", "#review .opt"].map((answers) => {
    const inSight = [...document.querySelectorAll<HTMLElement>(answers)].filter(isInSight);
    return inSight.map((one) => Math.round(one.getBoundingClientRect().top)).join();
  });
}

function minding(change: () => void): void {
  const before = placesOfAnswers();
  change();
  const after = placesOfAnswers();
  if (before.some((place, at) => place && after[at] && place !== after[at])) markMoved();
}

function actInWindow(): void {
  hearKeys();
  lastKeyForPage = -PAUSE_IN_TYPING;
}

function isMeantForLostPage(event: KeyboardEvent): boolean {
  if (event.key === "Escape") lastKeyForPage = -PAUSE_IN_TYPING;
  const isShortcut = (event.ctrlKey || event.metaKey || event.altKey) && !event.getModifierState("AltGraph");
  const writes = event.key.length === 1 || ["Enter", "Tab"].includes(event.key) || event.key.startsWith("Arrow");
  const isWriting = writes && !isShortcut && !isField(event.target);
  const isMeant = isWriting && performance.now() - lastKeyForPage < PAUSE_IN_TYPING;
  if (isMeant) lastKeyForPage = performance.now();
  return isMeant;
}

function isForList(event: KeyboardEvent): boolean {
  return event.target instanceof HTMLSelectElement && event.key !== "Escape" && !event.ctrlKey && !event.metaKey;
}

function render(): void {
  if (isSheetOpen() || isPressing()) return;
  const wasInPage = document.activeElement instanceof HTMLIFrameElement;
  const wasTyping = mayBeTyping();
  minding(() => {
    keepingTheStar(draw);
    fitNotice();
  });
  if (wasTyping && !mayBeTyping()) hearNoKeys();
  if (wasInPage && !mayBeTyping()) lastKeyForPage = performance.now();
  const plan = planOpen();
  if (plan) focusWayOn(plan);
}

function draw(): void {
  if (!state) return;
  wear(state.look);
  const others = calls(state, shell).filter((one) => open.what !== "plan" || one.key !== open.key);
  if (isReviewing() && !drawReview(state, open, others, shell)) open = { what: "nothing" };
  const reviewing = isReviewing();
  if (!reviewing) {
    leavePage();
    leaveReader();
  }
  document.body.dataset.mode = reviewing ? "review" : "quiet";
  const { workers } = state;
  drawSessions(workers, (worker) => shell.show({ what: "crew", worker }));
  if (open.what === "thing" && !isFinished(state, open.request)) open = { what: "nothing" };
  drawCrew(state, open.what === "crew" ? open : null, shell);
  drawDeck(state, shell);
  drawEarlier(state, open.what === "earlier", shell);
  drawCleaned(state);
  drawSettings(state, open.what === "settings", showCleaned, shell);
  drawThing(state, open.what === "thing" ? open.request : null, shell);
  drawShelf(state, shell, showEarlier);
  part("to-earlier").classList.toggle("news", state.news);
  part("to-earlier").title = state.news ? "VEGA wrote something here" : "";
  drawStrip(state);
  drawAnswers(state);
  showWhatIsOpened(state.opens);
  const isNew = !workers.length && !state.finished.length && !state.log.length;
  box.placeholder = isNew ? EXAMPLE : "Tell VEGA";
  drawUnder();
  placeSky();
  growBack();
  sendOffTheNew(state);
  tellWhatYouSee(state);
}

let atWork: Set<string> | null = null;
let hasOrdered = false;
const NAME_ARRIVES_AFTER = 400;
const toldStuck = new Set<string>();

function tellStuck(stuck: string[]): void {
  for (const name of toldStuck) if (!stuck.includes(name)) toldStuck.delete(name);
  for (const name of stuck) {
    const glyph = open.what === "nothing" ? glyphOf(name) : null;
    if (toldStuck.has(name) || (atWork && !glyph)) continue;
    toldStuck.add(name);
    if (atWork && glyph) play(glyph, "alarm");
  }
}

function sendOffTheNew(now: State): void {
  if (!isKnown(now)) return;
  tellStuck(now.workers.filter(needsStart).map(({ name }) => name));
  const unfinished = now.workers.filter(({ mark, lead }) => !["done", "replaced"].includes(mark) && !lead);
  const started = atWork && unfinished.find(({ name, mark }) => mark !== "stuck" && !atWork?.has(name));
  const isNameFlying = !!started && hasOrdered && isInSight(starOfVega());
  if (isNameFlying) flyName(started.name, box);
  showMoments(!!atWork && open.what === "nothing", isNameFlying ? NAME_ARRIVES_AFTER : 0, tileOf);
  atWork = new Set(unfinished.map(({ name }) => name));
  hasOrdered ||= !!now.asking;
}

function isFinished({ finished }: State, request: string): boolean {
  return finished.some((one) => one.request === request);
}

let looked = "";

function tellWhatYouSee({ finished, news }: State): void {
  if (document.hidden) return;
  const earlier = open.what === "earlier";
  const isSeen = (one: Finished) => (open.what === "thing" ? one.request === open.request : earlier && !one.marked && isFinishedWorkInView());
  const seen = finished.filter((one) => !one.opened && isSeen(one)).map(({ request, at, limits }) => ({ request, at, limits }));
  const now = seen.length || (earlier && news) ? JSON.stringify([seen, earlier, news]) : "";
  if (now === looked) return;
  looked = now;
  if (now) void act({ op: "looked", seen, earlier }).then(shell.tell);
}

function isAsking(now: State): boolean {
  return now.asking !== "" || now.queued.length > 0;
}

function stop(): void {
  void act({ op: "stop" }).then(shell.tell);
}

function dismiss(answer: number): void {
  void act({ op: "dismiss", answer }).then(shell.tell);
}

function drawStrip(now: State): void {
  const { asking, queued, busy, stopping } = now;
  const line = (words: string, how: string) => h("div", {}, h("q", {}, ...linked(words)), h("span", {}, how));
  redraw(part("strip"), [asking, queued, busy, stopping], () => [
    asking && line(asking, stopping ? "VEGA is stopping" : "VEGA is working on it"),
    ...queued.map(({ text }) => line(text, "comes next")),
    asking && busy && button("link", stop, "Stop · Esc"),
  ]);
  part("strip").hidden = !isAsking(now);
}

function drawAnswers({ answers: shown }: State): void {
  redraw(part("answer"), shown, () =>
    shown.toReversed().map(({ id, who, text, blocks }) => {
      const words = blocks?.length ? drawBlocks(blocks, {}) : [h("p", {}, ...linked(text))];
      return h("div", {}, h("div", { class: `said ${who}` }, ...words), button("link", () => dismiss(id), "Dismiss"));
    }),
  );
  part("answer").hidden = !shown.length;
  markTextAbove();
}

function markTextAbove(): void {
  part("answer").classList.toggle("scrolled", part("answer").scrollTop > 0);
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
          : isReviewing()
            ? ""
            : state.away;
  part("under").hidden = !said;
  redraw(part("under"), said, () => linked(said));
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

function holdWords(isHeld: boolean): void {
  box.readOnly = part("chips").inert = isHeld;
}

function holdFiles(isHeld: boolean): void {
  part("files").inert = part<HTMLButtonElement>("attach").disabled = isHeld;
}

async function waitForFiles(): Promise<string> {
  holdWords(true);
  shell.tell("");
  const why = await filesHere();
  holdWords(false);
  return why;
}

async function say(typed: string): Promise<void> {
  if (box.readOnly) return;
  const text = [typed.trim(), ...pasted].filter(Boolean).join("\n\n");
  if (!text && !hasFiles()) return;
  const missing = hasFiles() ? await waitForFiles() : "";
  const files = idsOfFiles();
  if (missing || (!text && !files.length)) return shell.tell(missing);
  if (files.length) return sayWithFiles(text, files);
  const kept = { typed, pasted };
  empty();
  const why = await act({ op: "say", text });
  shell.tell(why);
  if (why && !box.value) {
    box.value = kept.typed;
    pasted = kept.pasted;
    fit();
    drawChips();
  }
}

async function sayWithFiles(text: string, files: string[]): Promise<void> {
  holdWords(true);
  holdFiles(true);
  const why = await act({ op: "say", text, files });
  holdWords(false);
  holdFiles(false);
  shell.tell(why);
  if (why) return;
  forgetFiles(files);
  empty();
}

box.addEventListener("input", () => {
  marked = 0;
  fit();
  drawSlash();
});
takeFiles((why) => shell.tell(why));
box.addEventListener("paste", (event) => {
  const text = event.clipboardData?.getData("text") ?? "";
  if (box.readOnly || event.defaultPrevented || text.length <= LONG_PASTE) return;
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
followPresses(() => {
  minding(showTold);
  render();
});
window.addEventListener("resize", () => {
  fitNotice();
  if (told && isReadingAll()) readAll();
});
followKeysInPlan();
followPlaceOfCard();
tellWhenUsed();
ignoreInputMeantForAPage();
document.addEventListener("visibilitychange", render);
keepFocusFromPictures();
document.addEventListener("keydown", (event) => {
  if (isSheetOpen() || isForList(event)) return;
  if (isMeantForLostPage(event)) return event.preventDefault();
  const isReady = !!state && document.body.dataset.mode !== "setup";
  if (isPaletteKey(event) && isReady) {
    event.preventDefault();
    return event.repeat ? undefined : showPalette(deeds(), tasksNamed);
  }
  const isPress = ["Enter", " "].includes(event.key) && event.target instanceof Element && !!event.target.closest("button, a");
  const woke = (isPress || event.key === "Escape" || event.key.startsWith("Arrow")) && hearKeys();
  if (askByKey(event)) return;
  const isDeck = isDeckShown() && part("pop").hidden;
  const hasModifier = event.ctrlKey || event.metaKey || event.altKey;
  const isOutside = !isField(event.target) && !isReviewing();
  const isPlain = isOutside && !hasModifier;
  const isSign = isOutside && (!hasModifier || event.getModifierState("AltGraph"));
  if (event.key === "/" && isSign) {
    event.preventDefault();
    return box.focus();
  }
  if (event.key === "?" && isSign && isReady) return event.repeat ? undefined : showKeys();
  if (isDeck && deckByKey(event, shell)) return;
  if (event.key.toLowerCase() === "w" && isPlain) return part("pop").hidden ? showWorkers() : closePop();
  if (event.key.toLowerCase() === "n" && isPlain && part("pop").hidden) return showEarlier();
  if (event.key !== "Escape" || event.repeat) return;
  if (!part("pop").hidden) closePop();
  else if (stopWriting(shell)) return;
  else if (closePane()) return;
  else if (open.what !== "nothing") shell.close();
  else if (woke) return;
  else if (state?.busy && state.asking) stop();
  else if (state?.answers.length) dismiss(Math.max(...state.answers.map(({ id }) => id)));
  else box.blur();
});
document.addEventListener(
  "click",
  (event) => {
    if (event.target instanceof Node && !part("pop").contains(event.target)) closePop();
  },
  true,
);
part("answer").addEventListener("scroll", markTextAbove);
part("earlier-work").addEventListener("toggle", render, true);
part("to-earlier").addEventListener("click", showEarlier);
part("to-settings").addEventListener("click", showSettings);
part("earlier-close").addEventListener("click", shell.close);
document.addEventListener("pointerdown", actInWindow, true);
followPulls(shell);
whenSheetCloses(render);
scatterStars();
followSessions(showWorkers);

follow(
  (now) => {
    if (now.setup) return drawSetup(now.setup);
    state = now;
    if (part("notice").dataset.lost) {
      delete part("notice").dataset.lost;
      shell.tell("");
    }
    render();
    if (isKnown(now)) openTheDay(now, !calls(now, shell).length);
  },
  () => {
    if (document.body.dataset.mode === "setup") return lost();
    forgetWhatOthersEntered();
    part("notice").dataset.lost = "yes";
    shell.tell("VEGA does not answer. This window waits for it.");
  },
);
