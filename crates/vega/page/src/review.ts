import { type Reading, askAboutDecision, askButton, drawAsked, drawMarks, isPaneOpen, showText } from "./ask.ts";
import { type Around, draw } from "./blocks.ts";
import type { Call } from "./calls.ts";
import { answer, answerInWords, count, decisionCard, type Desk, isReview, isStill, markChanged, markMoved, name, nextOpen, ownWordsBox, ownWordsOf, pickOf, propose, TIME_TO_SEE, timesSettled } from "./cards.ts";
import { button, h, isField, keepTyping, part, redraw } from "./dom.ts";
import { linked } from "./links.ts";
import { drawInterface, isInterface } from "./live.ts";
import { HERE, isElsewhere } from "./place.ts";
import { blocks, keyOf, type Opened, openPage, type Reach } from "./server.ts";
import type { Artifact, Block, Copy, Decision, Open, Plan, State } from "./types.ts";

const CHIPS = 3;
const ABOVE = 140;
const EDGE = 16;
const BROWSER_STARTS_WITHIN = 30_000;

const read = new Map<string, Block[] | null>();
let current: string | null = null;
let revision: number | null = null;
let asked: string | null = null;
let closePage = () => {};
let latest = Symbol("none");
let shownIn = "";
let question = "";
let onCard: string | null = null;
const isOnPhone = matchMedia("(pointer: coarse) and (max-width: 640px), (pointer: coarse) and (max-height: 500px) and (max-width: 1000px)");
let isFolded = isOnPhone.matches;
let sendable = "";
let sendableAt = 0;
let answeredFrom: Element | null = null;
let answered: { id: string; given: string } | null = null;

export interface Shell extends Desk {
  show(open: Open): void;
  close(): void;
  send(plan: Plan): void;
  pop(...children: Node[]): void;
}

export function forget(): void {
  current = null;
  onCard = null;
  isFolded = isOnPhone.matches;
  revision = null;
  answered = null;
}

function artifactOf(state: State, open: Open, plan: Plan | undefined): Artifact | undefined {
  const [task, id] = open.what === "artifact" ? [open.task, open.id] : [plan?.task, plan?.artifact];
  return state.artifacts.find((artifact) => artifact.task === task && artifact.id === id);
}

function next(plan: Plan): Decision | undefined {
  return plan.items.find((item) => answer(plan, item) === null);
}

export function stayAt(id: string): void {
  current = id;
  answered = null;
  answeredFrom = document.activeElement;
}

export function leadOn(item: Decision, given: string): void {
  answered = { id: item.id, given };
}

export function focusWayOn(plan: Plan): void {
  const item = plan.items.find(({ id }) => id === answered?.id);
  if (!item || answer(plan, item) !== answered?.given) return;
  answered = null;
  if (!isStillWhereAnswered()) return;
  const wayOn = nextOpen(plan, item) ? `${inDecision(item.id)} .next-open` : "#done .said";
  document.querySelector<HTMLElement>(wayOn)?.focus({ preventScroll: true });
}

function isStillWhereAnswered(): boolean {
  const active = document.activeElement;
  if (isField(active)) return isField(answeredFrom) && active.name === answeredFrom.name && !active.value;
  return active === document.body || active === answeredFrom;
}

const inDecision = (id: string) => `#review [data-decision="${CSS.escape(id)}"]`;

export function focusDecision(id: string): void {
  document.querySelector<HTMLElement>(inDecision(id))?.focus({ preventScroll: true });
}

export function followKeysInPlan(): void {
  document.addEventListener("keydown", (event) => {
    const pressed = event.target instanceof Element ? event.target.closest<HTMLElement>("#review button, #review input") : null;
    const hasModifier = event.ctrlKey || event.metaKey || event.altKey || event.shiftKey;
    const leadsOn = event.key === "ArrowRight" && !hasModifier && !!pressed?.matches(".next-open");
    if (!pressed || !(leadsOn || (event.key === "Enter" && event.repeat))) return;
    event.preventDefault();
    event.stopPropagation();
    if (leadsOn && !event.repeat) pressed.click();
  }, true);
}

export function openDecision(plan: Plan, id: string): void {
  isFolded = false;
  goTo(plan, id);
}

export function goTo(plan: Plan, id: string): void {
  current = id;
  answered = null;
  const place = part("document");
  const slot = place.querySelector<HTMLElement>(`[data-slot="${CSS.escape(id)}"]`);
  if (slot) {
    const isInView = slot.offsetTop >= place.scrollTop && slot.offsetTop + slot.offsetHeight <= place.scrollTop + place.clientHeight;
    const above = Math.max(EDGE, Math.min(ABOVE, place.clientHeight - slot.offsetHeight - EDGE));
    if (!isInView) {
      markMoved();
      place.scrollTop = slot.offsetTop - above;
    }
  }
  const frame = part("page").querySelector("iframe");
  if (frame?.src && plan.items.some((item) => item.id === id)) frame.src = `${frame.src.split("#")[0]}#${id}`;
}

function nowStep(plan: Plan, now: Decision | undefined, jump: (id: string) => void): Node {
  const labels = plan.items.map((item, at) => `now ${at + 1} · ${name(item)}`);
  const shown = now ? plan.items.indexOf(now) : 0;
  const press = button(`step now${now ? "" : " gone"}`, () => now && jump(now.id), withRoomFor(labels[shown] ?? "", labels));
  press.disabled = !now;
  return press;
}

function withRoomFor(shown: string, others: string[]): HTMLElement {
  return h("span", { class: "roomy" }, h("span", {}, shown), ...others.map((other) => h("span", { class: "room", "data-room": other })));
}

function steps(plan: Plan, shell: Shell, jump: (id: string) => void): Node[] {
  const now = next(plan);
  const mark = (item: Decision) => (answer(plan, item) !== null ? "answered" : item === now ? "now" : "");
  if (plan.items.length <= CHIPS) {
    return plan.items.map((item, at) => {
      const own = ownWordsOf(plan, item) !== undefined;
      const done = answer(plan, item) !== null;
      const before = done ? `✓ ${own ? "yours" : pickOf(plan, item)}` : String(at + 1);
      const marks = [String(at + 1), "✓ yours", ...item.options.map(({ key }) => `✓ ${key}`)];
      return button(`step ${mark(item)}`, () => jump(item.id), withRoomFor(`${before} · ${name(item)}`, marks.map((one) => `${one} · ${name(item)}`)));
    });
  }
  const done = plan.items.filter((item) => answer(plan, item) !== null).length;
  const list = () =>
    shell.pop(
      h("b", {}, "In this plan"),
      ...plan.items.map((item, at) => {
        const said = answerInWords(plan, item);
        return button(
          "entry",
          () => jump(item.id),
          h("i", { class: said ? "dot" : "dot waits" }),
          h("span", {}, h("b", {}, `${at + 1} · ${name(item)}`), " ", h("small", {}, said || "open")),
          h("span", { class: "end" }, said ? "change" : "go"),
        );
      }),
    );
  const strip = plan.items.map((item, at) => {
    const press = button(mark(item), () => jump(item.id));
    press.title = `${at + 1} · ${name(item)}`;
    press.setAttribute("aria-label", `Decision ${at + 1}, ${name(item)}`);
    return press;
  });
  return [
    h("span", { class: "marks" }, ...strip),
    withRoomFor(`${done} of ${plan.items.length} answered`, plan.items.map((_, at) => `${at + 1} of ${plan.items.length} answered`)),
    nowStep(plan, now, jump),
    button("link", list, `all ${plan.items.length}`),
  ];
}

function after(others: Call[], shell: Shell): Node | null {
  const [first] = others;
  if (!first) return null;
  const list = () =>
    shell.pop(
      h("b", {}, "After this plan, in order"),
      ...others.map((one, at) =>
        h(
          "div",
          { class: "entry" },
          h("i", { class: "dot waits" }),
          h("span", {}, h("b", {}, one.from), " ", h("small", {}, ...linked(one.question))),
          h("span", { class: "end" }, [one.holds > 1 && Number.isFinite(one.holds) && `holds ${one.holds}`, at === 0 && "next"].filter(Boolean).join(" · ")),
        ),
      ),
      h("small", { class: "dim" }, "In the order of the deck. They are there when this plan is sent or closed."),
    );
  return button(
    "after",
    list,
    h("small", {}, "after this plan"),
    h(
      "span",
      { class: "line" },
      h("span", { class: "text" }, h("b", {}, first.from), ` · ${first.question}`),
      others.length > 1 && h("u", {}, `and ${others.length - 1} more`),
    ),
  );
}

function pageCopy(artifact: Artifact | undefined, plan: Plan | undefined): Copy | undefined {
  const wanted = revision ?? plan?.revision ?? artifact?.revision;
  return artifact?.copies.find((copy) => !copy.markdown && copy.revision === wanted);
}

function revisions(artifact: Artifact, now: Copy | undefined, offersLive: boolean, shell: Shell): Node[] {
  const isLive = offersLive && revision === null;
  const isOffered = (copy: Copy) => !copy.markdown || (offersLive && copy.revision === artifact.revision);
  const pages = artifact.copies.filter(isOffered);
  if (pages.every((copy) => copy === now) && !(offersLive && pages.length)) return [];
  const step = (isNow: boolean, wanted: number | null, words: string) =>
    button(`step ${isNow ? "now" : ""}`, () => {
      revision = wanted;
      shell.redraw();
    }, words);
  const shown = now?.revision ?? artifact.revision;
  return [
    ...pages.map((copy) => step(!isLive && copy.revision === shown, copy.revision, `r${copy.revision}`)),
    offersLive && step(isLive, null, "live"),
  ].filter((node) => node !== false);
}

function plain(path: string): string {
  return path.replace(/^\.\//, "").replace(/#.*$/, "").replace(/(^|\/)index\.html$/, "").replace(/\/$/, "");
}

function around(state: State, task: string, copy: Copy | undefined, shell: Shell): Around {
  return {
    ...(copy ? { base: copy.url } : {}),
    open: (href) => {
      const path = plain(href);
      const found = path && state.artifacts.find((artifact) => artifact.task === task && plain(artifact.path) === path);
      return found ? () => shell.show({ what: "artifact", task, id: found.id }) : null;
    },
  };
}

const inBrowser = (href: string) => h("p", {}, h("a", { href, target: "_blank", rel: "noreferrer noopener" }, href));

function nothingToDraw(artifact: Artifact | undefined): Node[] {
  if (!artifact) return [];
  const links = artifact.links.map(inBrowser);
  const nodes: Node[] = [h("h1", {}, artifact.title)];
  if (artifact.missing) nodes.push(h("p", { class: "dim" }, `VEGA has no copy of it: ${artifact.missing}.`));
  if (links.length) nodes.push(h("p", {}, "It opens in your browser:"), ...links);
  return nodes;
}

function askedBy({ asks, mistake }: Opened, reopen: (reach: Reach) => void): Node[] {
  if (mistake) return [h("p", {}, h("span", {}, "This page asks for the network, and VEGA cannot read its vega.json."))];
  if (!asks.length) return [];
  const no = button("link", () => no.parentElement?.remove(), "No");
  const what = h("span", {}, "This page asks to reach ", h("b", {}, asks.join(", ")));
  return [h("p", {}, what, button("link", () => reopen("page-once"), "Once"), button("link", () => reopen("page-for-task"), "For this Task"), no)];
}

function aboutPage({ url, reaches }: Opened, copy: Copy, reopen: (reach: Reach) => void): Node[] {
  const outside = h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
  outside.addEventListener("click", () => {
    const close = closePage;
    closePage = () => void setTimeout(close, BROWSER_STARTS_WITHIN);
  });
  const words = ["The worker's own page, in a frame that has no access to the window.", ...(copy.summary ? linked(` r${copy.revision}: ${copy.summary}`) : [])];
  if (!reaches.length) return [h("p", {}, h("details", {}, h("summary", {}, ...words)), outside)];
  return [h("p", {}, h("span", {}, ...words), h("span", {}, `It may reach ${reaches.join(", ")}.`), button("link", () => reopen("page-never"), "Stop"), outside)];
}

const NAMES_OF_THIS_MACHINE = /^((.+\.)?localhost\.?|0\.0\.0\.0|127(\.\d+){3}|\[::1?\]|\[::ffff:7f[\da-f]{2}:[\da-f]+\])$/;
const HOW_TO_SET_IT = "https://github.com/Thurbeen/vega/blob/main/docs/agent.md#pages-of-workers-on-another-device";

const opensFromHere = (href: string) => URL.canParse(href) && !(isElsewhere() && NAMES_OF_THIS_MACHINE.test(new URL(href).hostname));

function notShown(artifact: Artifact | undefined, copy: Copy, away: string): HTMLElement {
  const links = copy.revision === artifact?.revision ? artifact.links.filter(opensFromHere) : [];
  if (links.length) return h("div", { class: "missing" }, h("h2", {}, "This page opens in your browser"), h("p", {}, "VEGA cannot show its copy here. The worker serves the page itself:"), ...links.map(inBrowser));
  if (isElsewhere() && new URL(copy.url).hostname === HERE) {
    if (away) return h("div", { class: "missing" }, h("h2", {}, "This page cannot show on this device yet"), h("p", {}, away));
    return h("div", { class: "missing" }, h("h2", {}, "This page cannot show on this device yet"), h("p", {}, "Pages of workers need an address of their own, and VEGA has none in use. On the machine VEGA runs on, give your ", h("b", {}, "vega set address"), " command again with ", h("b", {}, "--pages"), ", then start VEGA again. ", h("a", { href: HOW_TO_SET_IT, target: "_blank", rel: "noreferrer noopener" }, "How to set it")));
  }
  return h("div", { class: "missing" }, h("h2", {}, "VEGA cannot open this page"), h("p", {}, "Close it and open it again."));
}

function drawPage(task: string, artifact: Artifact | undefined, copy: Copy | undefined, plan: Plan | undefined, item: Decision | undefined, canAsk: boolean, away: string, shell: Shell): void {
  const place = part("page");
  if (!copy) {
    leavePage();
    return;
  }
  if (place.querySelector("iframe")?.dataset.copy !== copy.url) {
    const asking = h("div", { class: "about asks" });
    const about = h("div", { class: "about" });
    const frame = h("iframe", { allow: "fullscreen", referrerpolicy: "no-referrer", title: "A page of a worker", "data-copy": copy.url });
    const open = (reach: Reach) => {
      closePage();
      const mine = (latest = Symbol(reach));
      closePage = openPage(keyOf(task, artifact?.id ?? "", copy.revision), reach, (opened) => {
        if (mine !== latest) return;
        frame.src = current ? `${opened.url}#${current}` : opened.url;
        asking.replaceChildren(...askedBy(opened, open));
        about.replaceChildren(...aboutPage(opened, copy, open));
      }, () => {
        if (mine !== latest) return;
        const wasShown = frame.hasAttribute("src");
        frame.hidden = !wasShown;
        about.replaceChildren();
        asking.replaceChildren(wasShown ? h("p", {}, "VEGA let go of this page. Close it and open it again to go on.") : notShown(artifact, copy, away));
      });
    };
    open("page");
    place.replaceChildren(asking, frame, h("div", { class: "over" }), about);
    sizesAroundCard.observe(frame);
  }
  const over = place.querySelector<HTMLElement>(".over");
  if (!over) return;
  const hadFocus = document.activeElement?.matches("#page > .over > .fold");
  redraw(over, [plan, item, plan && item && timesSettled(plan, item)], () => {
    if (!plan || !item) return [];
    const which = placeOf(plan, item);
    return [foldOf(which, !next(plan) && !plan.sending && !plan.changing), decisionCard(plan, item, which, shell, asksAbout(item, canAsk))];
  });
  showFold(over);
  if (hadFocus) over.querySelector<HTMLElement>(".fold")?.focus({ preventScroll: true });
}

function foldOf(place: string, isReady: boolean): HTMLElement {
  return button("fold", ({ currentTarget }) => {
    isFolded = !isFolded;
    markMoved();
    if (currentTarget instanceof HTMLElement && currentTarget.parentElement) showFold(currentTarget.parentElement);
  }, h("span", {}, place), isReady && h("b", { class: "ready" }, "Ready to send"));
}

function showFold(over: HTMLElement): void {
  over.classList.toggle("folded", isFolded);
  over.querySelector(".fold")?.setAttribute("aria-expanded", String(!isFolded));
}

export function leavePage(): void {
  closePage();
  closePage = () => {};
  part("page").replaceChildren();
}

function asksAbout(item: Decision, canAsk: boolean): (() => void) | undefined {
  return canAsk ? () => askAboutDecision(item.question) : undefined;
}

function placeOf(plan: Plan, item: Decision): string {
  return `Decision ${plan.items.indexOf(item) + 1} of ${plan.items.length} · ${name(item)}`;
}

function reading(state: State, plan: Plan | undefined, artifact: Artifact | undefined, page: Copy | undefined, isLive: boolean, shell: Shell): Reading | null {
  const revision = page?.revision ?? plan?.revision ?? artifact?.revision;
  const copy = artifact?.copies.find((one) => one.revision === revision);
  if (!artifact || !revision) return null;
  const isWorkerGone = !!artifact.gone;
  const reads = state.reads && !!copy;
  const isOnIt = (one: { task: string; artifact: string }) => one.task === artifact.task && one.artifact === artifact.id;
  const hasTalk = state.threads.some(isOnIt) || state.asked.some(isOnIt);
  if (isWorkerGone && !hasTalk && (!reads || copy?.places === "audio")) return null;
  const item = plan && (next(plan) ?? plan.items.find((one) => one.id === current) ?? plan.items[0]);
  return {
    task: artifact.task,
    artifact: artifact.id,
    revision,
    kind: plan ? "plan" : "document",
    onPage: isLive || !copy?.markdown,
    isLive,
    reads,
    isWorkerGone,
    checkout: state.repositories[artifact.task] ?? null,
    decisions: plan && !plan.sending && !plan.changing ? plan.items.map((one) => ({ id: one.id, name: name(one), question: one.question })) : [],
    next: item?.id ?? null,
    propose: (id, text) => {
      const wanted = plan?.items.find((one) => one.id === id);
      if (!plan || !wanted) return;
      propose(plan, wanted, text);
      showText();
      openDecision(plan, id);
      shell.redraw();
      ownWordsBox(plan, wanted)?.focus();
    },
  };
}

function fetchBlocks(key: string, route: string, shell: Shell): Block[] | null | undefined {
  if (!read.has(key) && asked !== key) {
    asked = key;
    void blocks(route).then((found) => {
      asked = null;
      read.clear();
      read.set(key, found);
      shell.redraw();
    });
  }
  return read.get(key);
}

let topOfCard: number | undefined;
const sizesAroundCard = new ResizeObserver(() => {
  const now = part("page").querySelector(".over")?.getBoundingClientRect().top;
  if (now !== undefined && topOfCard !== undefined && now !== topOfCard) markMoved();
  topOfCard = now;
});

export function followPlaceOfCard(): void {
  sizesAroundCard.observe(part("page"));
}

function markWhatIsNew(plan: Plan, item: Decision | undefined): void {
  if (document.hidden) return;
  const asks = JSON.stringify([plan.key, plan.version, item?.id]);
  if (asks !== question) {
    question = asks;
    markChanged();
  }
  const sends = next(plan) ? "" : `${plan.key}/${plan.version}`;
  if (sends !== sendable) sendableAt = performance.now();
  sendable = sends;
}

function sendBar(plan: Plan, after: Call | undefined, shell: Shell): Node[] {
  const isDone = !next(plan);
  const total = plan.items.length;
  const answered = plan.items.filter((item) => answer(plan, item) !== null).length;
  const press = button("go-send", (event) => {
    if (event.detail <= 1 && isStill() && performance.now() - sendableAt >= TIME_TO_SEE) shell.send(plan);
  }, plan.sending ? "Sending" : `Send ${count(total, "answer")}`);
  press.disabled = !isDone || plan.sending || plan.changing;
  const released = plan.holds > 1 ? ` and the ${count(plan.holds - 1, "worker")} it holds up` : "";
  const coming = after ? ` Next for you: ${after.from}.` : " Nothing else waits.";
  const whenDone = h("span", { class: isDone ? "" : "later" }, h("b", {}, `All ${total} answered.`), h("span", { class: "why" }, ` Sending lets ${plan.task} go on${released}.${coming} You can still change an answer.`));
  const now = !isDone && h("span", {}, h("b", {}, `${answered} of ${total} answered.`));
  return [h("div", { class: "said", tabindex: "-1" }, whenDone, now), press];
}

export function drawReview(state: State, open: Open, others: Call[], shell: Shell): boolean {
  const plan = open.what === "plan" ? state.plans.find((one) => one.key === open.key) : undefined;
  const artifact = artifactOf(state, open, plan);
  if (!plan && !(open.what === "artifact" && artifact)) return false;
  const task = plan?.task ?? artifact?.task ?? "";
  const live = !plan && revision === null && isInterface(artifact) ? artifact : null;
  const copy = live ? undefined : pageCopy(artifact, plan);
  const item = plan?.items.find((one) => one.id === current) ?? (plan && (next(plan) ?? plan.items.find((one) => one.id === onCard)));
  onCard = item?.id ?? null;
  if (plan) markWhatIsNew(plan, copy ? item : undefined);
  const from = plan ? undefined : state.plans.find((one) => one.task === task && (isInterface(artifact) || one.artifact !== artifact?.id) && isReview(one));
  const jump = (id: string) => {
    if (!plan) return;
    openDecision(plan, id);
    shell.redraw();
  };

  const asked = reading(state, plan, artifact, copy, !!live, shell);
  drawAsked(artifact, asked, state, state.paneWidth, shell);
  const hasNewSteps = redraw(part("steps"), [plan, artifact, open, others.map(({ key, question }) => [key, question]), copy?.revision, revision, !!live, from?.key, asked?.reads, !!asked, isPaneOpen()], () => [
    h("span", { class: "group" }, h("b", {}, task), plan ? `${artifact ? "plan" : "question"} ${plan.revision ? `r${plan.revision}` : ""}` : (artifact?.title ?? "")),
    ...(artifact ? revisions(artifact, copy, !plan && isInterface(artifact), shell) : []),
    plan && h("span", { class: "group" }, ...steps(plan, shell, jump)),
    h("span", { class: "space" }),
    after(others, shell),
    plan && isInterface(artifact) && button("link", () => shell.show({ what: "artifact", task, id: artifact.id }), "Open the interface"),
    from && button("link", () => shell.show({ what: "plan", key: from.key }), "Back to the plan"),
    h("span", { class: "ends" }, askButton(), button("link close", () => shell.close(), "Close")),
  ]);
  if (hasNewSteps) requestAnimationFrame(() => part("steps").querySelector(".group > .step.now")?.scrollIntoView({ block: "nearest", inline: "nearest" }));

  redraw(part("done"), [plan, others[0]?.from], () => (plan ? sendBar(plan, others[0], shell) : []));

  const place = part("document");
  place.hidden = !!copy || !!live;
  if (live) {
    keepTyping(part("page"), () => drawInterface(live, leavePage, (close) => { closePage = close; }));
    drawMarks(null);
    return true;
  }
  keepTyping(part("page"), () => drawPage(task, artifact, copy, plan, item, !!asked, state.away, shell));
  if (copy) {
    drawMarks(null);
    return true;
  }

  const markdown = artifact?.copies.find((one) => one.markdown && one.revision === (plan ?? artifact).revision);
  const key = plan ? `${plan.key}/${plan.version}/${markdown?.url}` : `${task}/${artifact?.id}/${artifact?.revision}/${markdown?.url}`;
  const route = plan ? `plan/${keyOf(plan.key)}` : `document/${keyOf(task, artifact?.id ?? "")}`;
  const content = fetchBlocks(key, route, shell);
  const where = plan ? plan.key : `${task}/${artifact?.id}`;
  const isLoading = content === undefined && where === shownIn;
  const drawDocument = () => {
    const fresh = redraw(place, [key, content === undefined, content === null, markdown ? null : artifact], () => {
      if (content === undefined) return [];
      const slots: Around = { ...around(state, task, markdown, shell), decision: (id) => h("div", { class: "slot", "data-slot": id }) };
      return [...(markdown ? [] : nothingToDraw(artifact)), ...draw(content ?? [], slots)];
    });
    if (fresh) markChanged();
    if (fresh && where !== shownIn) place.scrollTop = 0;
    shownIn = where;
    for (const one of plan?.items ?? []) {
      const slot = place.querySelector<HTMLElement>(`[data-slot="${CSS.escape(one.id)}"]`);
      if (slot && plan) redraw(slot, [plan.sending, plan.changing, placeOf(plan, one), timesSettled(plan, one), one, pickOf(plan, one), ownWordsOf(plan, one), nextOpen(plan, one)?.id, !!asked], () => [decisionCard(plan, one, placeOf(plan, one), shell, asksAbout(one, !!asked))]);
    }
  };
  keepTyping(place, () => {
    if (!isLoading) drawDocument();
  });
  drawMarks(markdown && content ? key : null);
  return true;
}
