"use strict";
(() => {
  // src/dom.ts
  function h(tag, attributes = {}, ...children) {
    const element = document.createElement(tag);
    for (const [name3, value] of Object.entries(attributes)) {
      if (typeof value === "function") element.addEventListener(name3, value);
      else if (value === true) element.setAttribute(name3, "");
      else if (typeof value === "string") element.setAttribute(name3, value);
    }
    element.append(...children.filter((child) => !!child));
    return element;
  }
  function button(kind, act2, ...children) {
    return h("button", { type: "button", class: kind, click: (event) => act2(event) }, ...children);
  }
  function part(id) {
    const found = document.getElementById(id);
    if (!found) throw new Error(`the page has no #${id}`);
    return found;
  }
  function isField(element) {
    return element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;
  }
  var drawn = /* @__PURE__ */ new WeakMap();
  function redraw(place, key, draw2) {
    const now2 = JSON.stringify(key);
    if (drawn.get(place) === now2) return false;
    drawn.set(place, now2);
    keepTyping(place, () => place.replaceChildren(...draw2().filter((child) => !!child)));
    return true;
  }
  function keepTyping(place, draw2) {
    const active = document.activeElement;
    const typing = isField(active) && place.contains(active) ? active : null;
    const at = typing?.selectionStart ?? null;
    draw2();
    if (typing?.name && !typing.isConnected) {
      const again = [...place.querySelectorAll("input, textarea")].filter(isField).find((field) => field.name === typing.name);
      again?.focus({ preventScroll: true });
      if (at !== null) again?.setSelectionRange(at, at);
    }
  }

  // src/server.ts
  async function act(action) {
    try {
      const answer2 = await fetch("act", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(action)
      });
      return answer2.ok ? "" : (await answer2.text()).trim() || "VEGA refused this.";
    } catch {
      return "VEGA does not answer.";
    }
  }
  async function read(route) {
    try {
      const answer2 = await fetch(route);
      return answer2.ok ? await answer2.json() : null;
    } catch {
      return null;
    }
  }
  async function blocks(route) {
    return (await read(route))?.blocks ?? null;
  }
  async function planNow(key) {
    return (await read("state"))?.plans.find((plan) => plan.key === key);
  }
  function openPage(key, reach, shown3, refused) {
    const held = new EventSource(`${reach}/${key}`);
    held.onmessage = (event) => shown3(JSON.parse(event.data));
    held.onerror = () => {
      if (held.readyState === EventSource.CLOSED) refused();
    };
    return () => held.close();
  }
  function follow(seen, lost2) {
    let state2 = null;
    const events = new EventSource("events");
    events.onmessage = (event) => {
      const { from: from2, log, ...rest } = JSON.parse(event.data);
      state2 = { ...rest, log: [...state2?.log.slice(0, from2) ?? [], ...log] };
      seen(state2);
    };
    events.onerror = lost2;
  }

  // src/ask.ts
  var LONGEST_QUOTE = 600;
  var SHOWN_QUOTE = 90;
  var LETTERS_IN_A_LINE = 80;
  var MOST_LINES = 16;
  var now = null;
  var shell = null;
  var asked = [];
  var asking = null;
  var typed = "";
  var open = null;
  var typedOn = null;
  var selected = null;
  var comments = /* @__PURE__ */ new Map();
  var costs = /* @__PURE__ */ new Set();
  var followed = /* @__PURE__ */ new Set();
  var onTheirWay = /* @__PURE__ */ new Set();
  var here = button("ask-here", () => selected && openQuestion(selected), "Ask");
  here.hidden = true;
  here.addEventListener("mousedown", (event) => event.preventDefault());
  part("review").append(here);
  function same(a, b) {
    return a?.task === b?.task && a?.id === b?.id;
  }
  function leaveReader() {
    if (open) void act({ op: "leave", task: open.task, artifact: open.id });
    open = null;
    now = null;
    asking = null;
    here.hidden = true;
  }
  function blocksOf(place) {
    return [...place.children].filter((child) => child instanceof HTMLElement && !child.classList.contains("asked"));
  }
  function short(text) {
    return text.length > SHOWN_QUOTE ? `${text.slice(0, SHOWN_QUOTE - 1)}…` : text;
  }
  function about(reading2, quote) {
    return quote ? ["on ", h("q", {}, short(quote))] : [`about this ${reading2.kind}`];
  }
  function typesIn(field, keep, send2, close) {
    field.readOnly = onTheirWay.has(field.name);
    field.addEventListener("input", () => keep(field.value));
    const sendOnce = async () => {
      if (!field.value.trim() || onTheirWay.has(field.name)) return;
      onTheirWay.add(field.name);
      field.readOnly = true;
      await send2(field.value);
      onTheirWay.delete(field.name);
      drawAll();
    };
    field.addEventListener("keydown", (event) => {
      const { key, isComposing, shiftKey } = event;
      if (key === "Escape") {
        event.stopPropagation();
        close();
      } else if (key === "Enter" && !shiftKey && !isComposing) {
        event.preventDefault();
        void sendOnce();
      }
    });
    return field;
  }
  function questionBox(reading2, { at, quote }) {
    const send2 = async (text) => {
      const { task, artifact, revision: revision2 } = reading2;
      const why = await act({ op: "ask", task, artifact, revision: revision2, at, quote, text });
      shell?.tell(why);
      if (!why) closeQuestion();
    };
    const input = h("input", { type: "text", name: "ask", autocomplete: "off", "aria-label": "Your question", placeholder: "Ask, then Enter" });
    input.value = typed;
    typesIn(input, (text) => typed = text, send2, closeQuestion);
    return h(
      "div",
      { class: "ask" },
      h("small", {}, "Quick question ", ...about(reading2, quote), ` · a small reader that has only this ${reading2.kind}; not in Fleet's record`),
      input
    );
  }
  function linesOf(text) {
    const lines = text.split("\n").reduce((count2, line) => count2 + 1 + Math.floor(line.length / LETTERS_IN_A_LINE), 0);
    return Math.min(MOST_LINES, lines + 1);
  }
  function commentBox(reading2, exchange) {
    const { task, artifact, revision: revision2, quote, id } = exchange;
    const close = () => {
      comments.delete(id);
      drawAll();
    };
    const send2 = async (text) => {
      const why = await act({ op: "comment", task, artifact, revision: revision2, exchange: id, quote, text });
      shell?.tell(why);
      if (!why) close();
    };
    const field = h("textarea", { name: `comment-${id}`, "aria-label": `Your comment to ${task}` });
    field.value = comments.get(id) ?? "";
    field.rows = linesOf(field.value);
    typesIn(field, (text) => comments.set(id, text), send2, close);
    return h("div", { class: "comment" }, h("small", {}, `Comment to ${task} `, ...about(reading2, quote), " · read it, change it, then Enter"), field);
  }
  function answerOf(reading2, exchange) {
    if (exchange.stage === "waiting") return `Reading the ${reading2.kind}…`;
    if (exchange.stage === "silent") return `The ${reading2.kind} does not say. ${exchange.task}, who wrote it, may know.`;
    return exchange.answer;
  }
  function sourceOf(reading2, { stage, source }) {
    if (stage !== "said") return null;
    if (!source) return h("small", { class: "unsure" }, `Unsure: no passage of the ${reading2.kind} backs this answer.`);
    const from2 = { artifact: `the ${reading2.kind}`, decisions: "the decisions", changes: "what changed between revisions", brief: "the brief of the Task" };
    return h("small", {}, `From ${from2[source.part]}: `, h("q", {}, source.quote));
  }
  function costOf({ usage }) {
    const n = (count2) => count2.toLocaleString("en-US");
    const dollars = (usage.microDollars / 1e6).toFixed(4);
    return `${n(usage.read)} tokens read, ${n(usage.cached)} of them from the cache; ${n(usage.written)} written. $${dollars} at list price; on a subscription it counts against your usage instead.`;
  }
  function draft(reading2, exchange) {
    if (exchange.stage !== "said") return exchange.question;
    return `${exchange.question}

A quick reader answered from the ${reading2.kind}: ${exchange.answer}`;
  }
  function exchangeCard(reading2, exchange) {
    const { id, stage, task, sent } = exchange;
    const settled2 = stage !== "waiting";
    const { decision } = reading2;
    const pass = () => {
      comments.set(id, draft(reading2, exchange));
      drawAll();
      document.querySelector(`textarea[name="comment-${CSS.escape(id)}"]`)?.focus();
    };
    const showCost = () => {
      if (!costs.delete(id)) costs.add(id);
      drawAll();
    };
    return h(
      "div",
      { class: `ask ${stage}`, "data-exchange": id },
      h("small", {}, "Quick question ", ...about(reading2, exchange.quote), exchange.revision !== reading2.revision && ` · in revision ${exchange.revision}`),
      h("b", {}, exchange.question),
      h("div", { class: "answer", role: "status" }, answerOf(reading2, exchange)),
      sourceOf(reading2, exchange),
      costs.has(id) && h("small", {}, costOf(exchange)),
      sent && h("small", { class: "state" }, `Sent to ${task} as a comment. Its answer comes to the conversation.`),
      comments.has(id) && commentBox(reading2, exchange),
      h(
        "div",
        { class: "acts" },
        stage === "said" && decision && button("link", () => decision.propose(exchange.answer), `Use as my own words for “${decision.name}”`),
        settled2 && !sent && !comments.has(id) && button("link", pass, stage === "said" ? `Send as a comment to ${task}` : `Ask ${task}`),
        stage === "said" && button("link", showCost, "Cost"),
        button("link", () => void act({ op: "drop", exchange: id }).then((why) => shell?.tell(why)), "Drop")
      )
    );
  }
  function drawAt(place, reading2, at) {
    const mine = asked.filter((one) => at === null || one.at === at);
    const open3 = asking && (at === null || asking.at === at) ? asking : null;
    const key = [reading2, open3, mine, mine.map(({ id }) => [comments.has(id), costs.has(id)]), [...onTheirWay]];
    redraw(place, key, () => [...mine.map((one) => exchangeCard(reading2, one)), open3 && questionBox(reading2, open3)]);
  }
  function drawAll() {
    if (!now) return;
    if (now.onPage) {
      const ask = () => openQuestion({ at: 0, quote: "" });
      const offer = part("page").querySelector(".ask-about");
      if (offer && !offer.hasChildNodes()) offer.append(button("link", ask, "Ask about it"));
      const place = part("page").querySelector(".asked");
      if (place) drawAt(place, now, null);
      return;
    }
    const blocks2 = blocksOf(part("document"));
    const last = blocks2.length - 1;
    if (last < 0) return;
    const inside = (at) => Math.min(at, last);
    asked = asked.map((one) => ({ ...one, at: inside(one.at) }));
    asking = asking && { ...asking, at: inside(asking.at) };
    const wanted = /* @__PURE__ */ new Set([...asked.map((one) => one.at), ...asking ? [asking.at] : []]);
    for (const place of part("document").querySelectorAll(":scope > .asked")) {
      if (!wanted.has(Number(place.dataset.at))) place.remove();
    }
    for (const at of wanted) {
      const block = blocks2[at];
      let place = part("document").querySelector(`:scope > .asked[data-at="${at}"]`);
      if (!place && block) {
        place = h("div", { class: "asked", "data-at": String(at) });
        block.after(place);
      }
      if (place) drawAt(place, now, at);
    }
  }
  function drawAsked(document2, reading2, all2, desk) {
    const shown3 = document2 ? { task: document2.task, id: document2.id } : null;
    if (!same(shown3, open)) {
      leaveReader();
      open = shown3;
      here.hidden = true;
    }
    if (shown3 && !same(shown3, typedOn)) {
      typed = "";
      typedOn = shown3;
    }
    now = reading2;
    shell = desk;
    const mine = all2.filter((one) => one.task === now?.task && one.artifact === now.artifact);
    for (const { id, stage } of mine) if (stage === "waiting") followed.add(id);
    asked = mine.filter(({ id, revision: revision2 }) => revision2 === now?.revision || followed.has(id) || comments.has(id));
    drawAll();
  }
  function openQuestion(about2) {
    asking = about2;
    here.hidden = true;
    drawAll();
    const input = document.querySelector('#review input[name="ask"]');
    input?.focus({ preventScroll: true });
    input?.closest(".ask")?.scrollIntoView({ block: "nearest" });
  }
  function closeQuestion() {
    asking = null;
    typed = "";
    drawAll();
    part("document").focus({ preventScroll: true });
  }
  function blockInView() {
    const top2 = part("document").getBoundingClientRect().top;
    const at = blocksOf(part("document")).findIndex((block) => block.getBoundingClientRect().bottom > top2);
    return Math.max(0, at);
  }
  function selection() {
    const chosen2 = getSelection();
    const quote = chosen2?.toString().replace(/\s+/g, " ").trim().slice(0, LONGEST_QUOTE);
    if (!chosen2?.rangeCount || !quote) return null;
    const range = chosen2.getRangeAt(0);
    const at = blocksOf(part("document")).findIndex((block) => block.contains(range.startContainer));
    return at < 0 ? null : { at, quote, box: range.getBoundingClientRect() };
  }
  function offerToAsk() {
    const found = now && !now.onPage ? selection() : null;
    selected = found;
    here.hidden = !found;
    if (!found) return;
    const frame = part("review").getBoundingClientRect();
    const above = found.box.top - frame.top - here.offsetHeight - 6;
    here.style.top = `${Math.max(part("document").offsetTop + 4, above)}px`;
    here.style.left = `${Math.min(Math.max(8, found.box.left - frame.left), frame.width - here.offsetWidth - 8)}px`;
  }
  function askByKey(event) {
    const typing = isField(event.target);
    if (event.key !== "?" || event.ctrlKey || event.metaKey || event.altKey || typing || !now) return false;
    event.preventDefault();
    const found = now.onPage ? null : selection();
    openQuestion(found ? { at: found.at, quote: found.quote } : { at: now.onPage ? 0 : blockInView(), quote: "" });
    return true;
  }
  part("document").addEventListener("mouseup", () => setTimeout(offerToAsk));
  part("document").addEventListener("keyup", offerToAsk);
  part("document").addEventListener("scroll", () => here.hidden = true);
  document.addEventListener("selectionchange", () => {
    if (getSelection()?.isCollapsed) here.hidden = true;
  });

  // src/cards.ts
  var drafts = /* @__PURE__ */ new Map();
  var chosen = /* @__PURE__ */ new Map();
  var onTheirWay2 = /* @__PURE__ */ new Set();
  var settled = /* @__PURE__ */ new Map();
  var SHORT = 3;
  function name(item) {
    if (!/[a-z]/i.test(item.id) || item.id === "answer") {
      return item.question.length > 32 ? `${item.question.slice(0, 31)}…` : item.question;
    }
    const said = item.id.replace(/[-_.]+/g, " ").trim();
    return said.charAt(0).toUpperCase() + said.slice(1);
  }
  function given(answers2, item) {
    return Object.hasOwn(answers2, item.id) ? answers2[item.id] : void 0;
  }
  function ownWordsOf(plan, item) {
    return given(plan.own, item);
  }
  function pickOf(plan, item) {
    return given(plan.picks, item);
  }
  function answer(plan, item) {
    return ownWordsOf(plan, item) ?? pickOf(plan, item) ?? null;
  }
  function answerInWords(plan, item) {
    const own = ownWordsOf(plan, item);
    if (own) return `“${own}”`;
    const picked2 = item.options.find((option2) => option2.key === pickOf(plan, item));
    return picked2 ? `${picked2.key} · ${picked2.label}` : "";
  }
  function answers(plan) {
    return { ...plan.picks, ...plan.own };
  }
  function whole(plan) {
    return plan.items.every((item) => answer(plan, item) !== null);
  }
  function isReview(plan) {
    return plan.artifact !== "" || plan.items.length > SHORT;
  }
  function timesSettled(plan, item) {
    return settled.get(`${plan.key}/${item.id}`) ?? 0;
  }
  function ownWords(key, desk, send2) {
    const input = h("input", {
      class: "own",
      type: "text",
      name: key,
      autocomplete: "off",
      placeholder: "Or answer in your own words, then Enter",
      "aria-label": "Your own answer",
      input: () => void drafts.set(key, input.value),
      keydown: (event) => {
        const { key: pressed, isComposing } = event;
        if (pressed !== "Enter" || isComposing || !input.value.trim()) return;
        event.preventDefault();
        const text = input.value;
        drafts.delete(key);
        void send2(text).then((sent) => {
          if (!sent && !drafts.has(key)) drafts.set(key, text);
          settled.set(key, (settled.get(key) ?? 0) + 1);
          desk.redraw();
        });
      }
    });
    input.value = drafts.get(key) ?? "";
    return input;
  }
  function propose(plan, item, text) {
    const key = `${plan.key}/${item.id}`;
    const typed2 = drafts.get(key)?.trim();
    drafts.set(key, typed2 ? `${typed2} ${text}` : text);
    settled.set(key, (settled.get(key) ?? 0) + 1);
  }
  function ownWordsBox(plan, item) {
    return document.querySelector(`#review input[name="${CSS.escape(`${plan.key}/${item.id}`)}"]`);
  }
  function option(key, on, recommended, label, then, pick) {
    return button(
      `opt${key.length > 2 ? " wide" : ""}${on ? " on" : ""}`,
      (event) => {
        if (event.detail <= 1) pick();
      },
      h("b", {}, key),
      h("span", {}, label, recommended && h("span", { class: "rec" }, "recommended")),
      then && h("span", { class: "then" }, then)
    );
  }
  function head(who, holds) {
    return h("div", { class: "who" }, h("span", {}, who), holds > 1 && h("span", { class: "holds" }, `holds ${holds} workers`));
  }
  function from(task, repository) {
    return repository ? `${task} · ${repository}` : task;
  }
  async function send(plan, desk) {
    const why = await act({ op: "send", plan: plan.key, version: plan.version, answers: answers(plan) });
    desk.tell(why);
    return !why;
  }
  async function sendIfWhole(plan, desk) {
    const now2 = await planNow(plan.key);
    if (now2 && whole(now2) && !now2.sending) await send(now2, desk);
  }
  async function settle(plan, item, how, desk) {
    const about2 = { plan: plan.key, version: plan.version, item: item.id };
    onTheirWay2.add(plan.key);
    const why = await act("key" in how ? { op: "pick", ...about2, ...how } : { op: "own", ...about2, ...how });
    desk.tell(why);
    if (!why && isReview(plan)) desk.next(plan, item);
    else if (!why) await sendIfWhole(plan, desk);
    onTheirWay2.delete(plan.key);
    return !why;
  }
  function decisionCard(plan, item, place, desk) {
    const picked2 = pickOf(plan, item);
    const said = answerInWords(plan, item);
    const card = h(
      "div",
      { class: `dec${said ? " answered" : ""}`, "data-decision": item.id },
      head(place || from(plan.task, plan.repository), place ? 1 : plan.holds),
      h("div", { class: "q" }, item.question),
      ...item.options.map(
        (o) => option(
          o.key,
          picked2 === o.key,
          item.recommend === o.key,
          o.label,
          o.then ?? "",
          () => void settle(plan, item, { key: o.key }, desk).then(() => desk.redraw())
        )
      ),
      item.reason && item.recommend && h("div", { class: "reason" }, `Why ${item.recommend}: ${item.reason}`),
      ownWords(`${plan.key}/${item.id}`, desk, (text) => settle(plan, item, { text }, desk)),
      said && h("div", { class: "state" }, plan.sending ? `Sending: ${said}` : `Your answer: ${said}. You can change it until you send.`)
    );
    if (plan.changing) card.append(h("div", { class: "reason" }, `${plan.task} is changing this question. The new text comes in a moment.`));
    if (plan.sending || plan.changing) card.querySelectorAll("button").forEach((press2) => press2.disabled = true);
    return card;
  }
  function planCard(plan, desk) {
    const done = plan.items.filter((item) => answer(plan, item) !== null).length;
    const left = done ? `, ${done} answered, not sent` : "";
    return h(
      "div",
      { class: "dec" },
      head(from(plan.task, plan.repository), plan.holds),
      h("div", { class: "q" }, `A plan to review: ${plan.title}`),
      plan.intro && h("div", { class: "intro" }, plan.intro),
      button("opt go", () => desk.open(plan), `Review the plan · ${count(plan.items.length, "decision")}${left}`)
    );
  }
  function count(n, one) {
    return `${n} ${one}${n === 1 ? "" : "s"}`;
  }
  function smallCard(plan, desk) {
    const alone = plan.items.length === 1;
    const place = (item) => alone ? "" : `${from(plan.task, plan.repository)} · ${name(item)}`;
    const unsent = whole(plan) && !plan.sending && !plan.changing && !onTheirWay2.has(plan.key);
    return h(
      "div",
      {},
      plan.intro && h("div", { class: "intro" }, plan.intro),
      ...plan.items.map((item) => decisionCard(plan, item, place(item), desk)),
      unsent && button("opt go", () => void send(plan, desk), alone ? "Send the answer" : "Send the answers")
    );
  }
  function permissionCard(ask, desk) {
    const decide = (verdict) => () => void act({ op: "decide", id: ask.id, verdict }).then((why) => desk.tell(why));
    return h(
      "div",
      { class: "dec" },
      head("VEGA asks for a permission", 1),
      h("div", { class: "q" }, `May VEGA use ${ask.tool}?`),
      ask.detail && h("div", { class: "code" }, ask.detail),
      option("A", false, false, "Allow it once", "", decide("once")),
      ask.always && option("B", false, false, ask.always, "The agent keeps this rule.", decide("always")),
      option(ask.always ? "C" : "B", false, false, "Deny", "VEGA is told no and goes on.", decide("deny"))
    );
  }
  function questionCard(request, desk) {
    const picks = chosen.get(request.id) ?? request.asks.map(() => []);
    chosen.set(request.id, picks);
    const typed2 = (at) => drafts.get(`${request.id}/${at}`)?.trim() ?? "";
    const ready = () => request.asks.every((_, at) => picks[at]?.length || typed2(at));
    const simple = request.asks.length === 1 && !request.asks[0]?.several;
    const reply = async (declined) => {
      const open3 = !declined && !ready();
      const all2 = request.asks.map((_, at) => ({ picked: picks[at] ?? [], typed: typed2(at) }));
      const why = open3 ? "A question has no answer yet." : await act({ op: "answer", id: request.id, answers: declined ? null : all2 });
      desk.tell(why);
      return !why;
    };
    return h(
      "div",
      { class: "dec" },
      head("VEGA asks you", 1),
      ...request.asks.flatMap((ask, at) => [
        h("div", { class: "q" }, ask.question),
        ...ask.options.map(
          (o, n) => option(String.fromCharCode(65 + n), !!picks[at]?.includes(o.label), o.recommended, o.name, o.description, () => {
            const before = picks[at] ?? [];
            const others = ask.several ? before.filter((label) => label !== o.label) : [];
            picks[at] = before.includes(o.label) && ask.several ? others : [...others, o.label];
            if (!ask.several) drafts.delete(`${request.id}/${at}`);
            if (simple) void reply(false);
            else desk.redraw();
          })
        ),
        ownWords(`${request.id}/${at}`, desk, async (text) => {
          drafts.set(`${request.id}/${at}`, text);
          if (!ask.several) picks[at] = [];
          return ready() ? reply(false) : false;
        })
      ]),
      !simple && button("opt go", () => void reply(false), "Answer"),
      button("link", () => void reply(true), "Do not answer")
    );
  }
  function endedCard(ended, desk) {
    const tell2 = (why) => desk.tell(why);
    const text = `${ended.task} ended as ${ended.outcome}. Look at why and tell me what you suggest.`;
    const aside = () => act({ op: "aside", ended: ended.key });
    return h(
      "div",
      { class: "dec" },
      head(from(ended.task, ended.repository), ended.holds),
      h("div", { class: "q" }, `This worker ended as ${ended.outcome}.`),
      ended.summary && h("div", {}, ended.summary),
      option(
        "A",
        false,
        false,
        "Ask VEGA what to do",
        "VEGA reads why and suggests a next step.",
        () => void act({ op: "say", text }).then(async (why) => tell2(why || await aside()))
      ),
      option("B", false, false, "Set it aside", "It leaves this list. Fleet keeps the Task.", () => void aside().then(tell2))
    );
  }
  function downCard(state2, desk) {
    return h(
      "div",
      { class: "dec" },
      head("VEGA", 1),
      h("div", { class: "q" }, `The agent, ${state2.name}, does not run.`),
      h("div", {}, "The conversation says why. Your workers are untouched."),
      button("opt go", () => void act({ op: "start" }).then((why) => desk.tell(why)), "Start it again")
    );
  }
  function waiting(state2, desk) {
    const requests = state2.requests.map(
      (ask) => ask.kind === "permission" ? { key: ask.id, holds: Infinity, who: "VEGA", about: `asks for a permission: ${ask.tool}`, card: () => permissionCard(ask, desk) } : { key: ask.id, holds: Infinity, who: "VEGA", about: ask.asks[0]?.question ?? "asks you", card: () => questionCard(ask, desk) }
    );
    const down = state2.agent === "down" ? [{ key: "down", holds: Infinity, who: "VEGA", about: "the agent does not run", card: () => downCard(state2, desk) }] : [];
    const plans = state2.plans.map((plan) => ({
      key: plan.key,
      holds: plan.holds,
      who: plan.task,
      about: isReview(plan) ? `a plan to review, ${count(plan.items.length, "decision")}` : plan.items[0]?.question ?? "",
      card: () => isReview(plan) ? planCard(plan, desk) : smallCard(plan, desk)
    }));
    const ended = state2.ended.map((one) => ({
      key: one.key,
      holds: one.holds,
      who: one.task,
      about: `ended as ${one.outcome}`,
      card: () => endedCard(one, desk)
    }));
    return [...down, ...requests, ...[...plans, ...ended].sort((a, b) => b.holds - a.holds)];
  }

  // src/calm.ts
  var TICKS_OF_CALM = 10;
  var TICK = 100;
  var INPUTS = ["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "keydown", "keyup"];
  function sourceOf2(event) {
    const isPressedByKey = event.type === "click" && event.detail === 0;
    return isPressedByKey || event.type.startsWith("key") ? "keyboard" : "pointer";
  }
  function ignoreInputMeantForAPage() {
    let isPaused = false;
    let timer = 0;
    const ignoresPress = { keyboard: false, pointer: false };
    const pause = () => {
      window.clearTimeout(timer);
      isPaused = true;
      if (document.fullscreenElement) return;
      document.documentElement.toggleAttribute("data-calm", true);
      let ticks = TICKS_OF_CALM;
      const tick = () => {
        ticks -= 1;
        if (ticks > 0) {
          timer = window.setTimeout(tick, TICK);
          return;
        }
        isPaused = false;
        document.documentElement.toggleAttribute("data-calm", false);
      };
      timer = window.setTimeout(tick, TICK);
    };
    document.addEventListener("fullscreenchange", pause);
    for (const input of INPUTS) {
      window.addEventListener(
        input,
        (event) => {
          const source = sourceOf2(event);
          const isEarly = !!document.fullscreenElement || isPaused;
          if (input === "pointerdown" || input === "keydown") ignoresPress[source] = isEarly;
          if (!isEarly && !ignoresPress[source]) return;
          event.preventDefault();
          event.stopImmediatePropagation();
          if (isEarly) pause();
        },
        true
      );
    }
  }

  // src/commands.ts
  function commands(state2, own) {
    const offered2 = state2?.commands ?? [];
    return [...own, ...offered2.filter((command) => !own.some((ours) => ours.name === command.name))];
  }
  function matching(all2, typed2) {
    const asked3 = /^\/(\S*)$/.exec(typed2);
    return asked3 ? all2.filter((command) => command.name.startsWith(asked3[1] ?? "")) : [];
  }
  function ownCommand(own, typed2) {
    const [, name3, said = ""] = /^\/(\S+)\s+(.*)$/s.exec(typed2) ?? [];
    return [own.find((command) => command.name === name3)?.run, said.trim()];
  }

  // src/blocks.ts
  var HEADINGS = ["h1", "h2", "h3", "h4"];
  function words(spans) {
    return spans.map((span) => {
      if ("text" in span) return span.text;
      if ("spans" in span) return words(span.spans);
      return span.kind === "image" ? span.alt : " ";
    }).join("");
  }
  function picture(src, base) {
    if (!base || !URL.canParse(src, base)) return null;
    const found = new URL(src, base).href;
    return found.startsWith(new URL(".", base).href) ? found : null;
  }
  function link(span, around2) {
    const inside = inline(span.spans, around2);
    if (/^https?:/i.test(span.href)) {
      return h("a", { href: span.href, target: "_blank", rel: "noreferrer noopener", title: span.href }, ...inside);
    }
    const open3 = around2.open?.(span.href);
    return open3 ? button("link", open3, ...inside) : h("span", { title: span.href }, ...inside);
  }
  function inline(spans, around2) {
    return spans.map((span) => {
      switch (span.kind) {
        case "text":
          return document.createTextNode(span.text);
        case "code":
          return h("code", {}, span.text);
        case "strong":
          return h("strong", {}, ...inline(span.spans, around2));
        case "em":
          return h("em", {}, ...inline(span.spans, around2));
        case "struck":
          return h("s", {}, ...inline(span.spans, around2));
        case "link":
          return link(span, around2);
        case "image": {
          const src = picture(span.src, around2.base);
          return src ? h("img", { src, alt: span.alt }) : h("em", {}, span.alt || span.src);
        }
        case "break":
          return h("br");
      }
    });
  }
  async function copy(text) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      const kept = h("textarea", { "aria-hidden": "true" });
      kept.value = text;
      document.body.append(kept);
      kept.select();
      const copied = document.execCommand("copy");
      kept.remove();
      return copied;
    }
  }
  function code(text) {
    const press2 = button(
      "copy",
      () => void copy(text).then((done) => press2.textContent = done ? "Copied" : "Select and copy"),
      "Copy"
    );
    return h("div", { class: "code" }, text, press2);
  }
  var DRAWINGS = {
    heading: ({ level, spans }, around2) => h(HEADINGS[Math.min(level, HEADINGS.length) - 1] ?? "h4", {}, ...inline(spans, around2)),
    para: ({ spans }, around2) => {
      const [only] = spans;
      if (spans.length === 1 && only?.kind === "image" && picture(only.src, around2.base)) {
        return h("figure", {}, ...inline(spans, around2), only.alt && h("figcaption", {}, only.alt));
      }
      return h("p", {}, ...inline(spans, around2));
    },
    list: ({ start, items }, around2) => {
      const lines = items.map((item) => h("li", {}, ...draw(item, around2)));
      return start === void 0 ? h("ul", {}, ...lines) : h("ol", { start: String(start) }, ...lines);
    },
    quote: ({ blocks: blocks2 }, around2) => h("blockquote", {}, ...draw(blocks2, around2)),
    code: ({ text }) => code(text),
    table: ({ rows }, around2) => {
      const [head2 = [], ...body] = rows;
      const row2 = (cells, tag) => h("tr", {}, ...cells.map((cell) => h(tag, {}, ...inline(cell, around2))));
      const titled = head2.some((cell) => words(cell).trim());
      const pictures = body.length > 0 && body.flat().every(([only, more]) => only?.kind === "image" && !more);
      if (pictures) {
        const cells = body.flatMap((r) => r.map((cell, at) => h("div", {}, words(head2[at] ?? []), ...inline(cell, around2))));
        return h("div", { class: "pictures" }, ...cells);
      }
      return h("div", { class: "scroll" }, h("table", {}, titled && row2(head2, "th"), ...body.map((r) => row2(r, "td"))));
    },
    flow: ({ nodes }) => h("div", { class: "flow" }, ...nodes.flatMap((node, at) => [at > 0 && h("i", {}, "→"), h("span", {}, node)])),
    rule: () => h("hr"),
    decision: ({ id }, around2) => around2.decision?.(id) ?? document.createTextNode("")
  };
  function draw(blocks2, around2) {
    return blocks2.map((block) => DRAWINGS[block.kind](block, around2));
  }

  // src/review.ts
  var CHIPS = 3;
  var ABOVE = 140;
  var BROWSER_STARTS_WITHIN = 3e4;
  var read2 = /* @__PURE__ */ new Map();
  var current = null;
  var revision = null;
  var asked2 = null;
  var closePage = () => {
  };
  var latest = /* @__PURE__ */ Symbol("none");
  var shownIn = "";
  function forget() {
    current = null;
    revision = null;
  }
  function artifactOf(state2, open3, plan) {
    const [task, id] = open3.what === "artifact" ? [open3.task, open3.id] : [plan?.task, plan?.artifact];
    return state2.artifacts.find((artifact) => artifact.task === task && artifact.id === id);
  }
  function next(plan) {
    return plan.items.find((item) => answer(plan, item) === null);
  }
  function goTo(plan, id) {
    current = id;
    const slot = part("document").querySelector(`[data-slot="${CSS.escape(id)}"]`);
    if (slot) part("document").scrollTop = Math.max(0, slot.offsetTop - ABOVE);
    const frame = part("page").querySelector("iframe");
    if (frame?.src && plan.items.some((item) => item.id === id)) frame.src = `${frame.src.split("#")[0]}#${id}`;
  }
  function steps(plan, shell3, jump) {
    const now2 = next(plan);
    const mark = (item) => answer(plan, item) !== null ? "answered" : item === now2 ? "now" : "";
    if (plan.items.length <= CHIPS) {
      return plan.items.map((item, at) => {
        const own = ownWordsOf(plan, item) !== void 0;
        const done2 = answer(plan, item) !== null;
        const before = done2 ? `✓ ${own ? "yours" : pickOf(plan, item)}` : String(at + 1);
        return button(`step ${mark(item)}`, () => jump(item.id), `${before} · ${name(item)}`);
      });
    }
    const done = plan.items.filter((item) => answer(plan, item) !== null).length;
    const list2 = () => shell3.pop(
      h("b", {}, "In this plan"),
      ...plan.items.map((item, at) => {
        const said = answerInWords(plan, item);
        return button(
          "entry",
          () => jump(item.id),
          h("i", { class: said ? "dot" : "dot waits" }),
          h("span", {}, h("b", {}, `${at + 1} · ${name(item)}`), " ", h("small", {}, said || "open")),
          h("span", { class: "end" }, said ? "change" : "go")
        );
      })
    );
    const strip = plan.items.map((item, at) => {
      const press2 = button(mark(item), () => jump(item.id));
      press2.title = `${at + 1} · ${name(item)}`;
      press2.setAttribute("aria-label", `Decision ${at + 1}, ${name(item)}`);
      return press2;
    });
    return [
      h("span", { class: "marks" }, ...strip),
      h("span", {}, `${done} of ${plan.items.length} answered`),
      ...now2 ? [button("step now", () => jump(now2.id), `now ${plan.items.indexOf(now2) + 1} · ${name(now2)}`)] : [],
      button("link", list2, `all ${plan.items.length}`)
    ];
  }
  function after(others, shell3) {
    const [first] = others;
    if (!first) return null;
    const list2 = () => shell3.pop(
      h("b", {}, "After this plan, in order"),
      ...others.map(
        (one, at) => h(
          "div",
          { class: "entry" },
          h("i", { class: "dot waits" }),
          h("span", {}, h("b", {}, one.who), " ", h("small", {}, one.about)),
          h("span", { class: "end" }, [one.holds > 1 && Number.isFinite(one.holds) && `holds ${one.holds}`, at === 0 && "next"].filter(Boolean).join(" · "))
        )
      ),
      h("small", { class: "dim" }, "Ordered by how many workers each holds up, then as they reached VEGA. They open in the conversation when this plan is sent or closed.")
    );
    return button(
      "after",
      list2,
      h("small", {}, "after this plan"),
      h(
        "span",
        { class: "line" },
        h("span", { class: "text" }, h("b", {}, first.who), ` · ${first.about}`),
        others.length > 1 && h("u", {}, `and ${others.length - 1} more`)
      )
    );
  }
  function pageCopy(artifact, plan) {
    const wanted = revision ?? plan?.revision ?? artifact?.revision;
    return artifact?.copies.find((copy2) => !copy2.markdown && copy2.revision === wanted);
  }
  function revisions(artifact, now2, shell3) {
    const pages = artifact.copies.filter((copy2) => !copy2.markdown);
    if (pages.every((copy2) => copy2 === now2)) return [];
    return pages.map(
      (copy2) => button(`step ${copy2 === now2 ? "now" : ""}`, () => {
        revision = copy2.revision;
        shell3.redraw();
      }, `r${copy2.revision}`)
    );
  }
  function plain(path) {
    return path.replace(/^\.\//, "").replace(/#.*$/, "").replace(/(^|\/)index\.html$/, "").replace(/\/$/, "");
  }
  function around(state2, task, copy2, shell3) {
    return {
      ...copy2 ? { base: copy2.url } : {},
      open: (href) => {
        const path = plain(href);
        const found = path && state2.artifacts.find((artifact) => artifact.task === task && plain(artifact.path) === path);
        return found ? () => shell3.show({ what: "artifact", task, id: found.id }) : null;
      }
    };
  }
  function nothingToDraw(artifact) {
    if (!artifact) return [];
    const links = artifact.links.map((href) => h("p", {}, h("a", { href, target: "_blank", rel: "noreferrer noopener" }, href)));
    const nodes = [h("h1", {}, artifact.title)];
    if (artifact.missing) nodes.push(h("p", { class: "dim" }, `VEGA has no copy of it: ${artifact.missing}.`));
    if (links.length) nodes.push(h("p", {}, "It opens in your browser:"), ...links);
    return nodes;
  }
  function askedBy({ asks, mistake }, reopen) {
    if (mistake) return [h("p", {}, h("span", {}, "This page asks for the network, and VEGA cannot read its vega.json."))];
    if (!asks.length) return [];
    const no = button("link", () => no.parentElement?.remove(), "No");
    const what = h("span", {}, "This page asks to reach ", h("b", {}, asks.join(", ")));
    return [h("p", {}, what, button("link", () => reopen("page-once"), "Once"), button("link", () => reopen("page-for-task"), "For this Task"), no)];
  }
  function aboutPage({ url, reaches }, copy2, askAbout, reopen) {
    const outside = h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
    outside.addEventListener("click", () => {
      const close = closePage;
      closePage = () => void setTimeout(close, BROWSER_STARTS_WITHIN);
    });
    const own = "The worker's own page, in a frame that has no access to the window.";
    return [
      h("p", {}, h("span", {}, own, copy2.summary && ` r${copy2.revision}: ${copy2.summary}`), ...reaches.length ? [h("span", {}, `It may reach ${reaches.join(", ")}.`), button("link", () => reopen("page-never"), "Stop")] : [], askAbout, outside)
    ];
  }
  function drawPage(task, artifact, copy2, plan, item, shell3) {
    const place = part("page");
    if (!copy2) {
      leavePage();
      return;
    }
    if (place.querySelector("iframe")?.dataset.copy !== copy2.url) {
      const asking2 = h("div", { class: "about asks" });
      const askAbout = h("span", { class: "ask-about" });
      const about2 = h("div", { class: "about" }, h("p", {}, askAbout));
      const frame = h("iframe", { allow: "fullscreen", referrerpolicy: "no-referrer", title: "A page of a worker", "data-copy": copy2.url });
      const open3 = (reach) => {
        closePage();
        const mine = latest = Symbol(reach);
        closePage = openPage(`${task}/${artifact?.id}/${copy2.revision}`, reach, (opened) => {
          if (mine !== latest) return;
          frame.src = current ? `${opened.url}#${current}` : opened.url;
          asking2.replaceChildren(...askedBy(opened, open3));
          about2.replaceChildren(...aboutPage(opened, copy2, askAbout, open3));
        }, () => shell3.tell("VEGA cannot open this page. Close it and open it again."));
      };
      open3("page");
      place.replaceChildren(asking2, frame, h("div", { class: "asked" }), h("div", { class: "over" }), about2);
    }
    const over = place.querySelector(".over");
    if (over) redraw(over, [plan, item, plan && item && timesSettled(plan, item)], () => plan && item ? [decisionCard(plan, item, placeOf(plan, item), shell3)] : []);
  }
  function leavePage() {
    closePage();
    closePage = () => {
    };
    part("page").replaceChildren();
  }
  function placeOf(plan, item) {
    return `Decision ${plan.items.indexOf(item) + 1} of ${plan.items.length} · ${name(item)}`;
  }
  function reading(state2, plan, artifact, page, shell3) {
    const revision2 = page?.revision ?? plan?.revision ?? artifact?.revision;
    const copy2 = artifact?.copies.find((one) => one.revision === revision2);
    if (!state2.reads || !artifact || !copy2) return null;
    const item = plan && (next(plan) ?? plan.items.find((one) => one.id === current) ?? plan.items[0]);
    return {
      task: artifact.task,
      artifact: artifact.id,
      revision: copy2.revision,
      kind: plan ? "plan" : "document",
      onPage: !copy2.markdown,
      decision: plan && item && !plan.sending && !plan.changing ? {
        name: name(item),
        propose: (text) => {
          propose(plan, item, text);
          goTo(plan, item.id);
          shell3.redraw();
          ownWordsBox(plan, item)?.focus();
        }
      } : null
    };
  }
  function fetchBlocks(key, route, shell3) {
    if (!read2.has(key) && asked2 !== key) {
      asked2 = key;
      void blocks(route).then((found) => {
        asked2 = null;
        read2.clear();
        read2.set(key, found);
        shell3.redraw();
      });
    }
    return read2.get(key);
  }
  function drawReview(state2, open3, others, shell3) {
    const plan = open3.what === "plan" ? state2.plans.find((one) => one.key === open3.key) : void 0;
    const artifact = artifactOf(state2, open3, plan);
    if (!plan && !(open3.what === "artifact" && artifact)) return false;
    const task = plan?.task ?? artifact?.task ?? "";
    const copy2 = pageCopy(artifact, plan);
    const item = plan?.items.find((one) => one.id === current) ?? (plan && next(plan));
    const from2 = plan ? void 0 : state2.plans.find((one) => one.task === task && one.artifact !== artifact?.id);
    const jump = (id) => {
      if (!plan) return;
      goTo(plan, id);
      shell3.redraw();
    };
    redraw(part("steps"), [plan, artifact, open3, others.map(({ key: key2, about: about2 }) => [key2, about2]), copy2?.revision, from2?.key], () => [
      h("span", { class: "group" }, h("b", {}, task), plan ? `${artifact ? "plan" : "question"} ${plan.revision ? `r${plan.revision}` : ""}` : artifact?.title ?? ""),
      ...artifact ? revisions(artifact, copy2, shell3) : [],
      plan && h("span", { class: "group" }, ...steps(plan, shell3, jump)),
      h("span", { class: "space" }),
      after(others, shell3),
      from2 && button("link", () => shell3.show({ what: "plan", key: from2.key }), "Back to the plan"),
      button("link close", () => shell3.close(), "Close")
    ]);
    const done = plan && !next(plan) ? plan : void 0;
    redraw(part("done"), [done, others[0]?.who], () => {
      if (!done) return [];
      const total = count(done.items.length, "answer");
      const press2 = button("go-send", () => void send(done, shell3).then((sent) => sent && shell3.close()), done.sending ? "Sending" : `Send ${total}`);
      press2.disabled = done.sending || done.changing;
      const released = done.holds > 1 ? ` and the ${count(done.holds - 1, "worker")} it holds up` : "";
      const coming = others[0] ? ` Next for you: ${others[0].who}.` : " Nothing else waits.";
      return [h("span", {}, h("b", {}, `All ${done.items.length} answered.`), ` Sending lets ${done.task} go on${released}.${coming} You can still change an answer.`), press2];
    });
    const place = part("document");
    place.hidden = !!copy2;
    const asked3 = reading(state2, plan, artifact, copy2, shell3);
    keepTyping(part("page"), () => {
      drawPage(task, artifact, copy2, plan, item, shell3);
      if (copy2) drawAsked(artifact, asked3, state2.asked, shell3);
    });
    if (copy2) return true;
    const markdown = artifact?.copies.find((one) => one.markdown && one.revision === (plan ?? artifact).revision);
    const key = plan ? `${plan.key}/${plan.version}/${markdown?.url}` : `${task}/${artifact?.id}/${artifact?.revision}/${markdown?.url}`;
    const route = plan ? `plan/${plan.key}` : `document/${task}/${artifact?.id}`;
    const content = fetchBlocks(key, route, shell3);
    const where = plan ? plan.key : `${task}/${artifact?.id}`;
    const isLoading = content === void 0 && where === shownIn;
    const drawDocument = () => {
      const fresh = redraw(place, [key, content === void 0, content === null, markdown ? null : artifact], () => {
        if (content === void 0) return [];
        const slots = { ...around(state2, task, markdown, shell3), decision: (id) => h("div", { class: "slot", "data-slot": id }) };
        return [...markdown ? [] : nothingToDraw(artifact), ...draw(content ?? [], slots)];
      });
      if (fresh && where !== shownIn) place.scrollTop = 0;
      shownIn = where;
      for (const one of plan?.items ?? []) {
        const slot = place.querySelector(`[data-slot="${CSS.escape(one.id)}"]`);
        if (slot && plan) redraw(slot, [plan.sending, plan.changing, placeOf(plan, one), timesSettled(plan, one), one, pickOf(plan, one), ownWordsOf(plan, one)], () => [decisionCard(plan, one, placeOf(plan, one), shell3)]);
      }
    };
    keepTyping(place, () => {
      if (!isLoading) drawDocument();
      drawAsked(artifact, content ? asked3 : null, state2.asked, shell3);
    });
    return true;
  }

  // src/setup.ts
  var VEGA_ON_THIS_MACHINE = /^http:\/\/127\.0\.0\.1:\d+\//;
  var NAMES = {
    agent: "Claude Code, the agent",
    fleet: "Fleet, which runs the workers",
    tools: "Tools for the workers",
    store: "Fleet's store",
    service: "Fleet's service, to find your programs",
    adapter: "The link from VEGA to Claude Code",
    forge: "gh, to open pull requests",
    vega: "VEGA itself, a Task in Fleet"
  };
  var NO_ANSWER = "VEGA does not answer. This page waits for it.";
  var told = "";
  var toldOn = "";
  function name2(one) {
    return NAMES[one.part] ?? one.title;
  }
  function press(label, op = "install", kind = "go-send") {
    return button(kind, () => {
      tell("");
      void act({ op }).then(tell);
    }, label);
  }
  function signIn(signing, command) {
    if (signing === "terminal") {
      return [
        h("h1", {}, "Finish in the terminal window"),
        h("p", {}, "Claude Code runs there. Open its link, then paste the code there, not here."),
        h("p", { class: "dim" }, "No window? Run this in a terminal of yours:"),
        command,
        press("Start again", "signin", "link")
      ];
    }
    if (signing === "browser") {
      return [
        h("h1", {}, "Finish in your browser"),
        h("p", {}, "This page goes on by itself once Claude Code is signed in."),
        press("No browser opened, or it shows a code", "terminal", "link")
      ];
    }
    return [
      h("h1", {}, "Sign in with Claude Code"),
      h("p", {}, "Claude Code opens Anthropic's page in your browser. VEGA does not see your login."),
      press("Open Claude Code's sign-in", "signin"),
      h("p", { class: "dim" }, "Or run this in a terminal of yours:"),
      command
    ];
  }
  function lost() {
    tell(NO_ANSWER);
  }
  function tell(why) {
    told = why;
    part("setup-notice").textContent = why;
  }
  function list(setup) {
    const missing = setup.parts.filter((one) => one.by === "vega" && (one.state === "missing" || setup.step === "working"));
    return h("ul", {}, ...missing.map((one, at) => row(one, setup, missing.slice(0, at).some((before) => before.command === one.command))));
  }
  function row(one, { step, doing }, said) {
    const now2 = doing?.part === one.part;
    const state2 = now2 ? "installing" : one.state === "ok" ? "ready" : "";
    const dot = now2 ? "dot waits" : one.state === "ok" ? "dot" : "dot none";
    return h("li", {}, h("i", { class: dot }), h("span", {}, h("b", {}, name2(one)), step === "ask" && !said && h("small", {}, ["vega", "service"].includes(one.part) ? one.detail : one.command)), h("small", {}, state2));
  }
  function shown(setup) {
    const { step, part: named, why } = setup;
    if (step === "ask") {
      const asRoot = setup.parts.some((one) => one.part === "system" && one.state === "missing" && one.by === "vega");
      return [
        h("h1", {}, "VEGA needs a few things first"),
        h("p", {}, `It installs them in your home folder${asRoot ? ", and the system packages as the administrator you are" : ""}. What you already have stays as it is.`),
        list(setup),
        press("Set up")
      ];
    }
    if (step === "working") {
      return [h("h1", {}, "Setting up"), list(setup), h("p", { class: "dim" }, "You can close the window. It goes on where it stopped.")];
    }
    if (step === "person" && named) {
      const command = named.run ? code(named.run) : h("p", {}, named.command);
      const opens = ["system", "vega"].includes(named.part) && !!named.run;
      if (named.run === "claude auth login") return signIn(setup.signing, command);
      return [
        h("h1", {}, name2(named)),
        h("p", {}, named.detail),
        command,
        opens && press("Run it in a terminal", "terminal"),
        h("p", { class: "dim" }, `${named.run && !opens ? "Run it in a terminal of yours. " : ""}This page goes on by itself once it is done.`)
      ];
    }
    if (step === "failed") {
      return [
        h("h1", {}, named ? `${name2(named)}: this did not work` : "VEGA could not start"),
        h("p", {}, why),
        h("p", { class: "dim" }, "What is done stays done."),
        press("Try again")
      ];
    }
    return [h("h1", {}, "VEGA is starting"), h("p", {}, "The conversation opens here as soon as VEGA runs. Until then, thurbox can show its session with no status.")];
  }
  function drawSetup(setup) {
    document.body.dataset.mode = "setup";
    if (setup.next && VEGA_ON_THIS_MACHINE.test(setup.next)) return location.replace(setup.next);
    const now2 = `${setup.step} ${setup.part?.part ?? ""}`;
    if (told && (told === NO_ANSWER || now2 !== toldOn)) tell("");
    toldOn = now2;
    redraw(part("setup"), setup, () => [h("div", {}, ...shown(setup), h("p", { id: "setup-notice", role: "status" }, told))]);
  }

  // src/talk.ts
  var SHORT2 = 160;
  function folded(kind, first, rest) {
    return h(
      "div",
      { class: `ev ${kind}` },
      rest ? h("details", {}, h("summary", {}, first), h("pre", {}, rest)) : h("span", {}, first)
    );
  }
  function split(text) {
    const at = text.indexOf("\n");
    return at < 0 ? [text, ""] : [text.slice(0, at), text.slice(at + 1)];
  }
  function fromFleet(text) {
    const [title, message] = split(text);
    const first = split(message)[0];
    return first.length < message.length || first.length > SHORT2 ? folded("fleet", `${title} ${first.slice(0, SHORT2)}`, message) : folded("fleet", `${title} ${first}`, "");
  }
  function answered(text) {
    const [title, answers2] = split(text);
    const inline2 = `${title} ${answers2.replaceAll("\n", " · ")}`;
    return inline2.length <= SHORT2 ? folded("you", inline2, "") : folded("you", title, answers2);
  }
  function drawEntry(entry) {
    switch (entry.who) {
      case "you":
        return h("div", { class: "msg me" }, entry.text);
      case "vega":
      case "arriving":
        return h("div", { class: "msg" }, ...draw(entry.blocks ?? [], {}));
      case "answer":
        return answered(entry.text);
      case "tools": {
        const tools = entry.text.split("\n");
        const [only = ""] = tools;
        return tools.length === 1 ? folded("", only, "") : folded("", `${tools.length} tool calls`, tools.join("\n"));
      }
      case "note":
        return entry.text.startsWith("From Fleet:") ? fromFleet(entry.text) : folded("", ...split(entry.text));
      case "error":
        return folded("error", ...split(entry.text));
    }
  }
  var shown2 = [];
  function drawTalk(place, state2) {
    const atEnd = place.scrollHeight - place.scrollTop - place.clientHeight < 60;
    const wanted = state2.log.map((entry) => JSON.stringify(entry));
    let same2 = 0;
    while (same2 < shown2.length && shown2[same2]?.entry === wanted[same2]) same2 += 1;
    for (const { node } of shown2.slice(same2)) node.remove();
    place.querySelectorAll(".passing").forEach((node) => node.remove());
    const fresh = state2.log.slice(same2).map((entry, at) => ({ entry: wanted[same2 + at] ?? "", node: drawEntry(entry) }));
    shown2 = [...shown2.slice(0, same2), ...fresh];
    place.append(...fresh.map(({ node }) => node));
    if (state2.busy) {
      const working = state2.stopping ? "VEGA is stopping" : "VEGA is working";
      place.append(h("div", { class: "work passing" }, h("i"), working));
    }
    const when = state2.agent === "ready" ? "goes when VEGA has finished" : "goes when VEGA is ready";
    for (const { text } of state2.queued) {
      place.append(h("div", { class: "msg me passing" }, h("small", {}, `queued · ${when}`), text));
    }
    if (atEnd) place.scrollTop = place.scrollHeight;
  }
  function lastWord(state2) {
    const last = state2.log.findLast((entry) => entry.who !== "you" && entry.who !== "tools");
    const said = last?.blocks?.map((block) => "spans" in block ? words(block.spans) : "").join(" ");
    return (said?.trim() || (last?.text ?? "")).replace(/\s+/g, " ").slice(0, 300);
  }

  // src/app.ts
  var LONG_PASTE = 600;
  var ROWS = 3;
  var box = part("box");
  var state = null;
  var open2 = { what: "nothing" };
  var top = null;
  var shownFirst = null;
  var all = false;
  var pasted = [];
  var picked = 0;
  var known = null;
  var OWN = [{ name: "raw", about: "open this conversation in Claude's own screen", run: askWhy }];
  var shell2 = {
    open: (plan) => shell2.show({ what: "plan", key: plan.key }),
    show(next2) {
      open2 = next2;
      forget();
      closePop();
      render();
      const plan = planOpen();
      const now2 = plan?.items.find((item) => answer(plan, item) === null);
      if (plan && now2 && plan.items.some((item) => answer(plan, item) !== null)) goTo(plan, now2.id);
      part("document").focus({ preventScroll: true });
    },
    close() {
      open2 = { what: "nothing" };
      closePop();
      render();
      part("talk").scrollTop = part("talk").scrollHeight;
      box.focus();
    },
    tell(why) {
      const notice = part("notice");
      notice.textContent = why;
      notice.hidden = !why;
    },
    next: moveOn,
    redraw: () => render(true),
    pop(...children) {
      const pop = part("pop");
      pop.replaceChildren(...children);
      pop.hidden = false;
    }
  };
  function planOpen() {
    const { what } = open2;
    return what === "plan" ? state?.plans.find((plan) => open2.what === "plan" && plan.key === open2.key) : void 0;
  }
  function moveOn(shown3, item) {
    const plan = state?.plans.find((one) => one.key === shown3.key) ?? shown3;
    const left = plan.items.find((one) => one.id !== item.id && answer(plan, one) === null);
    goTo(plan, left?.id ?? item.id);
    render(true);
  }
  function closePop() {
    part("pop").hidden = true;
  }
  function askWhy(said) {
    const leave = (why) => {
      closePop();
      void act({ op: "raw", why }).then(shell2.tell);
    };
    if (said) return leave(said);
    shell2.pop(
      h("b", {}, "What do you miss here?"),
      h("small", { class: "dim" }, "The answer is kept in Fleet, on VEGA's own Task. Then Claude's own screen opens in its terminal."),
      ...["typing", "reading", "something else"].map(
        (why) => button("entry", () => leave(why), h("i", { class: "dot" }), h("span", {}, why.charAt(0).toUpperCase() + why.slice(1)))
      )
    );
  }
  function showWorkers() {
    const now2 = state;
    if (!now2) return;
    const names = [.../* @__PURE__ */ new Set([...now2.workers.map((worker) => worker.name), ...now2.artifacts.map((artifact) => artifact.task)])];
    const rows = names.flatMap((name3) => {
      const worker = now2.workers.find((one) => one.name === name3);
      const about2 = worker ? [worker.repository, worker.state].filter(Boolean).join(" · ") : "ended";
      const bad = now2.ended.some((one) => one.task === name3);
      return [
        h(
          "div",
          { class: "entry" },
          h("i", { class: `dot${bad ? " bad" : worker?.state === "asks" ? " waits" : ""}` }),
          h("span", {}, h("b", {}, name3), " ", h("small", {}, about2)),
          h("span", { class: "end" }, worker?.merges ?? "")
        ),
        ...now2.artifacts.filter((artifact) => artifact.task === name3).map(
          (artifact) => button(
            "entry",
            () => shell2.show({ what: "artifact", task: artifact.task, id: artifact.id }),
            h("i"),
            h("span", {}, artifact.title),
            h("span", { class: "end" }, `r${artifact.revision} · open`)
          )
        )
      ];
    });
    shell2.pop(...rows);
  }
  function drawDock() {
    if (!state) return;
    const wait = waiting(state, shell2);
    const inUse = part("dock").matches(":hover, :focus-within");
    const first = wait.find((one) => one.key === top) ?? (inUse ? wait.find((one) => one.key === shownFirst) : void 0) ?? wait[0];
    shownFirst = first?.key ?? null;
    const rest = wait.filter((one) => one !== first);
    const shown3 = all ? rest : rest.slice(0, ROWS);
    const before = known;
    known = new Set(wait.map((one) => one.key));
    redraw(part("dock"), [state.plans, state.ended, state.requests, state.agent === "down", first?.key, all, picked], () => {
      const card = first?.card();
      if (first && before && !before.has(first.key)) card?.classList.add("arrives");
      return [
        card,
        ...shown3.map(
          (one) => button("row", () => {
            top = one.key;
            render();
          }, h("b", {}, one.who), ` · ${one.about}`)
        ),
        rest.length > shown3.length && button("row", () => {
          all = true;
          render();
        }, `and ${rest.length - shown3.length} more wait`)
      ];
    });
  }
  function render(again = false) {
    if (!state) return;
    if (again) picked += 1;
    const others = waiting(state, shell2).filter((one) => open2.what !== "plan" || one.key !== open2.key);
    if (open2.what !== "nothing" && !drawReview(state, open2, others, shell2)) open2 = { what: "nothing" };
    const reviewing = open2.what !== "nothing";
    if (!reviewing) {
      leavePage();
      leaveReader();
    }
    document.body.dataset.mode = reviewing ? "review" : "quiet";
    const { workers } = state;
    part("workers").textContent = count(workers.length, "worker");
    drawTalk(part("talk"), state);
    drawDock();
    redraw(part("peek"), lastWord(state), () => [h("span", {}, state ? lastWord(state) : ""), h("b", {}, "Open the conversation")]);
    drawUnder();
  }
  function drawUnder() {
    if (!state) return;
    const said = state.agent === "raw" ? `The conversation is open in Claude's own screen: fleet attach ${state.task}. It comes back here when you leave it.` : state.agent === "starting" ? "VEGA is starting. You can type already." : state.fleetError ? `Fleet does not answer: ${state.fleetError}` : state.busy ? "VEGA is working. You can keep typing." : "";
    part("under").hidden = !said;
    part("working").textContent = said;
    part("stop").hidden = !state.busy;
    part("stop").textContent = open2.what === "nothing" ? "Stop · Esc" : "Stop";
  }
  function drawChips() {
    part("chips").replaceChildren(
      ...pasted.map(
        (text, at) => button("", () => {
          pasted = pasted.filter((_, one) => one !== at);
          drawChips();
        }, `pasted text · ${count(text.split("\n").length, "line")}, sent whole ×`)
      )
    );
  }
  function fit() {
    box.style.height = "";
    box.style.height = `${Math.min(168, box.scrollHeight + 2)}px`;
  }
  var marked = 0;
  function offered() {
    return matching(commands(state, OWN), box.value);
  }
  function drawSlash() {
    const list2 = offered();
    marked = Math.min(marked, Math.max(0, list2.length - 1));
    part("slash").hidden = !list2.length;
    part("slash").replaceChildren(
      ...list2.map(
        (command, at) => button(at === marked ? "on" : "", () => run(command), h("b", {}, `/${command.name}`), h("span", {}, command.about))
      )
    );
  }
  function run(command) {
    if (command.run) {
      empty();
      command.run("");
    } else {
      void say(`/${command.name}`);
    }
  }
  function empty() {
    box.value = "";
    pasted = [];
    marked = 0;
    fit();
    drawChips();
    drawSlash();
  }
  async function say(typed2) {
    const text = [typed2.trim(), ...pasted].filter(Boolean).join("\n\n");
    if (!text) return;
    const kept = { typed: typed2, pasted };
    empty();
    if (open2.what === "nothing") part("talk").scrollTop = part("talk").scrollHeight;
    const why = await act({ op: "say", text });
    shell2.tell(why);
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
    const list2 = offered();
    if (event.isComposing) return;
    if (list2.length && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      marked = (marked + (event.key === "ArrowDown" ? 1 : list2.length - 1)) % list2.length;
      drawSlash();
    } else if (event.key === "ArrowUp" && !box.value) {
      event.preventDefault();
      box.value = state?.log.findLast((entry) => entry.who === "you")?.text ?? "";
      fit();
    } else if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      const command = list2[marked];
      const [ours, said] = ownCommand(OWN, box.value);
      if (command) run(command);
      else if (ours) {
        empty();
        ours(said);
      } else void say(box.value);
    }
  });
  ignoreInputMeantForAPage();
  document.addEventListener("keydown", (event) => {
    if (askByKey(event)) return;
    if (event.key !== "Escape") return;
    if (!part("pop").hidden) closePop();
    else if (open2.what !== "nothing") shell2.close();
    else if (state?.busy) void act({ op: "stop" }).then(shell2.tell);
  });
  document.addEventListener(
    "click",
    (event) => {
      if (event.target instanceof Node && !part("pop").contains(event.target)) closePop();
    },
    true
  );
  part("workers").addEventListener("click", showWorkers);
  part("peek").addEventListener("click", () => shell2.close());
  part("stop").addEventListener("click", () => void act({ op: "stop" }).then(shell2.tell));
  follow(
    (now2) => {
      if (now2.setup) return drawSetup(now2.setup);
      const first = state === null;
      state = now2;
      if (part("notice").dataset.lost) {
        delete part("notice").dataset.lost;
        shell2.tell("");
      }
      render();
      if (first) box.focus();
    },
    () => {
      if (document.body.dataset.mode === "setup") return lost();
      part("notice").dataset.lost = "yes";
      shell2.tell("VEGA does not answer. This window waits for it.");
    }
  );
})();
