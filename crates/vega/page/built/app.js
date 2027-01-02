"use strict";
(() => {
  // src/dom.ts
  function h(tag, attributes = {}, ...children) {
    const element = document.createElement(tag);
    for (const [name4, value] of Object.entries(attributes)) {
      if (typeof value === "function") element.addEventListener(name4, value);
      else if (value === true) element.setAttribute(name4, "");
      else if (typeof value === "string") element.setAttribute(name4, value);
    }
    element.append(...children.filter((child) => !!child));
    return element;
  }
  function drawing(kind, path) {
    const picture3 = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    picture3.setAttribute("class", kind);
    picture3.setAttribute("viewBox", "0 0 16 16");
    picture3.setAttribute("aria-hidden", "true");
    const line3 = document.createElementNS("http://www.w3.org/2000/svg", "path");
    line3.setAttribute("d", path);
    picture3.append(line3);
    return picture3;
  }
  function button(kind, act2, ...children) {
    return h("button", { type: "button", class: kind, click: (event) => act2(event) }, ...children);
  }
  var IS_TOUCH = matchMedia("(pointer: coarse)").matches;
  function besideItsSend(field2, shown3 = field2) {
    const press2 = button("send", () => field2.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })), "Send");
    press2.addEventListener("mousedown", (event) => event.preventDefault());
    return IS_TOUCH ? h("div", { class: "writes" }, shown3, press2) : shown3;
  }
  var CLOSE = IS_TOUCH ? "Close" : "Close · Esc";
  function letGoOf({ currentTarget }) {
    if (currentTarget instanceof HTMLElement) currentTarget.blur();
  }
  function part(id) {
    const found = document.getElementById(id);
    if (!found) throw new Error(`the page has no #${id}`);
    return found;
  }
  function isInSight(element) {
    return !document.hidden && element.getClientRects().length > 0;
  }
  function isField(element) {
    return element instanceof HTMLInputElement || element instanceof HTMLTextAreaElement;
  }
  var CLICK_COMES_WITHIN = 100;
  var pressed = null;
  function isPressing() {
    return pressed !== null;
  }
  function followPresses(released) {
    const isOnButton = ({ target }) => target instanceof Element && !!target.closest("button, a, summary");
    let timer = 0;
    const hold2 = (by) => {
      window.clearTimeout(timer);
      pressed = by;
      document.documentElement.toggleAttribute("data-pressed", by === "pointer");
    };
    const letGo = (by) => {
      if (!pressed || by !== pressed) return;
      hold2(null);
      window.setTimeout(released);
    };
    const awaitClick = (by) => {
      if (!pressed || by !== pressed) return;
      window.clearTimeout(timer);
      timer = window.setTimeout(letGo, CLICK_COMES_WITHIN, by);
    };
    const listen = (name4, heard) => window.addEventListener(name4, heard, true);
    listen("pointerdown", (event) => {
      if (event.button === 0 && isOnButton(event)) hold2("pointer");
    });
    listen("pointermove", ({ buttons, pointerType }) => !buttons && pointerType === "mouse" && awaitClick("pointer"));
    listen("pointerup", () => awaitClick("pointer"));
    listen("click", () => letGo(pressed));
    listen("pointercancel", () => letGo("pointer"));
    listen("contextmenu", () => letGo("pointer"));
    listen("keydown", (event) => {
      if (event.key === " " && !event.repeat && isOnButton(event)) hold2("space");
    });
    listen("keyup", ({ key }) => key === " " && awaitClick("space"));
    listen("blur", ({ target }) => target === window && letGo(pressed));
  }
  var drawn = /* @__PURE__ */ new WeakMap();
  function redraw(place2, key, draw4) {
    const now2 = JSON.stringify(key);
    if (drawn.get(place2) === now2) return false;
    drawn.set(place2, now2);
    keepTyping(place2, () => place2.replaceChildren(...draw4().filter((child) => !!child)));
    return true;
  }
  var kept = /* @__PURE__ */ new WeakMap();
  function keepEach(place2, items2) {
    const before = kept.get(place2) ?? /* @__PURE__ */ new Map();
    const now2 = /* @__PURE__ */ new Map();
    for (const [key, make] of items2) {
      const name4 = JSON.stringify(key);
      now2.set(name4, before.get(name4) ?? make());
    }
    kept.set(place2, now2);
    for (const [name4, element] of before) if (!now2.has(name4)) element.remove();
    let next3 = place2.firstChild;
    for (const element of now2.values()) {
      if (element === next3) next3 = next3.nextSibling;
      else place2.insertBefore(element, next3);
    }
  }
  function keepTyping(place2, draw4) {
    const active = document.activeElement;
    const typing = isField(active) && place2.contains(active) ? active : null;
    const at2 = typing?.selectionStart ?? null;
    draw4();
    if (typing?.name && !typing.isConnected) {
      const again = [...place2.querySelectorAll("input, textarea")].filter(isField).find((field2) => field2.name === typing.name);
      again?.focus({ preventScroll: true });
      if (at2 !== null) again?.setSelectionRange(at2, at2);
    }
  }
  var STAR = "M8 .5L9.6 6.4L15.5 8L9.6 9.6L8 15.5L6.4 9.6L.5 8L6.4 6.4Z";
  var SVG = "http://www.w3.org/2000/svg";
  function svg(kind, traits, ...children) {
    const made = document.createElementNS(SVG, kind);
    for (const [name4, value] of Object.entries(traits)) made.setAttribute(name4, String(value));
    made.append(...children);
    return made;
  }
  function stretch(line3, [from, to]) {
    for (const [end, at2] of Object.entries({ x1: from.x, y1: from.y, x2: to.x, y2: to.y })) line3.setAttribute(end, at2.toFixed(1));
  }
  function line(ends, traits) {
    const made = svg("line", traits);
    stretch(made, ends);
    return made;
  }
  function isSkyInSight() {
    return document.body.classList.contains("in-sky");
  }
  function starOfVega() {
    return isSkyInSight() && document.querySelector("#heavens .vega, .sign .star path") || part("workers");
  }

  // src/spots.ts
  var MOMENT = "at (?:(\\d+):)?(\\d+):([0-5]\\d)";
  var SHARE = "(100|\\d{1,2})%";
  var SPOT = `spot ${SHARE} · ${SHARE}`;
  var ANCHOR = new RegExp(`^(?:${MOMENT}(?:, ${SPOT})?|${SPOT})$`);
  var LONGEST = 100 * 3600;
  function isWithin(value, most) {
    return typeof value === "number" && value >= 0 && value <= most;
  }
  function clock(seconds) {
    const [hours, minutes, rest] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, Math.floor(seconds) % 60];
    const two = (value) => String(value).padStart(2, "0");
    return hours ? `${hours}:${two(minutes)}:${two(rest)}` : `${minutes}:${two(rest)}`;
  }
  function anchorOf(told4) {
    if (typeof told4 !== "object" || told4 === null) return "";
    const { vega: vega2, at: at2, x, y } = told4;
    if (vega2 !== "spot") return "";
    const hasMoment = at2 !== void 0;
    const hasSpot = x !== void 0 || y !== void 0;
    if (hasMoment && !isWithin(at2, LONGEST)) return "";
    if (hasSpot && !(isWithin(x, 1) && isWithin(y, 1))) return "";
    const share = (value) => Math.round(Number(value) * 100);
    return [hasMoment && `at ${clock(Number(at2))}`, hasSpot && `spot ${share(x)}% · ${share(y)}%`].filter(Boolean).join(", ");
  }
  function spotOf(anchor) {
    const [found, hours, minutes, seconds, ofMomentX, ofMomentY, x = ofMomentX, y = ofMomentY] = ANCHOR.exec(anchor) ?? [];
    if (!found) return null;
    return {
      ...minutes === void 0 ? {} : { at: Number(hours ?? 0) * 3600 + Number(minutes) * 60 + Number(seconds) },
      ...x === void 0 ? {} : { x: Number(x) / 100, y: Number(y) / 100 }
    };
  }
  function frame() {
    return part("page").querySelector("iframe");
  }
  function wayTo(anchor) {
    const spot = spotOf(anchor);
    return spot ? () => frame()?.contentWindow?.[0]?.postMessage({ vega: "show", ...spot }, "*") : null;
  }
  function forgetPlace() {
    frame()?.contentWindow?.[0]?.postMessage({ vega: "show" }, "*");
  }
  var PICTURE = /^data:image\/jpeg;base64,([A-Za-z0-9+/]+={0,2})$/;
  var ANSWERS_WITHIN = 5e3;
  var frames = 0;
  function frameAt(quote) {
    const viewer = frame()?.contentWindow?.[0];
    if (!viewer) return Promise.resolve(null);
    const id = `frame-${++frames}`;
    return new Promise((given4) => {
      const end = (found) => {
        clearTimeout(late);
        removeEventListener("message", hear);
        given4(found);
      };
      const hear = ({ source, data }) => {
        if (source !== viewer || data?.vega !== "frame" || data.id !== id) return;
        const picture3 = PICTURE.exec(String(data.picture))?.[1];
        end(picture3 ? { quote: quote || anchorOf({ vega: "spot", at: data.at }), picture: picture3 } : null);
      };
      const late = setTimeout(() => end(null), ANSWERS_WITHIN);
      addEventListener("message", hear);
      viewer.postMessage({ vega: "look at", id, ...spotOf(quote) }, "*");
    });
  }
  var marks = [];
  function sendMarks() {
    frame()?.contentWindow?.[0]?.postMessage({ vega: "marks", marks }, "*");
  }
  function markPlaces(threads2) {
    const found = threads2.flatMap(({ id, state: state2, quote }) => {
      const spot = spotOf(quote);
      return spot ? [{ id, state: state2, ...spot }] : [];
    });
    if (JSON.stringify(found) === JSON.stringify(marks)) return;
    marks = found;
    sendMarks();
  }
  function followSpots(chosen2, open5) {
    addEventListener("message", ({ source, data }) => {
      const held2 = frame();
      if (!held2?.contentWindow || source !== held2.contentWindow[0]) return;
      if (data?.vega === "ready" && marks.length) sendMarks();
      if (document.activeElement !== held2) return;
      if (data?.vega === "open comment" && marks.some(({ id }) => id === data.id)) open5(data.id);
      const anchor = anchorOf(data);
      if (anchor) chosen2(anchor);
    });
  }

  // src/links.ts
  var ADDRESS = /\bhttps?:\/\/(?:(?!\]\()[^\s<>"'`“”‘’‹›…|\\])+/gi;
  var ENDS_A_SENTENCE = ".,;:!?*_~";
  var LOOKS_LIKE_AN_ADDRESS = /:\/\/|^[\w-]+(\.[\w-]+)+\//;
  var WAS_CUT = /^(…|\.\.\.)/;
  var PAIRS = { ")": "(", "]": "[", "}": "{" };
  function withoutItsSentence(found) {
    const signs = /* @__PURE__ */ new Map();
    const count2 = (sign2) => signs.get(sign2) ?? 0;
    for (const sign2 of found) signs.set(sign2, count2(sign2) + 1);
    const closesNothing = (sign2) => count2(sign2) > count2(PAIRS[sign2] ?? sign2);
    let end = found.length;
    for (let last2 = found.charAt(end - 1); ENDS_A_SENTENCE.includes(last2) || closesNothing(last2); last2 = found.charAt(end - 1)) {
      signs.set(last2, count2(last2) - 1);
      end -= 1;
    }
    return found.slice(0, end);
  }
  function webAddress(text2) {
    const url = URL.canParse(text2) ? new URL(text2) : null;
    return url && ["http:", "https:"].includes(url.protocol) ? url : null;
  }
  function targetBeside(words3, url) {
    if (url.username || url.password) return url.host;
    const isSaid = webAddress(words3)?.href === url.href && words3.toLowerCase().startsWith(url.origin);
    if (isSaid) return "";
    return LOOKS_LIKE_AN_ADDRESS.test(words3) ? url.href : url.host;
  }
  function linkTo(address, words3, ...drawn3) {
    const url = webAddress(address);
    if (!url) return null;
    const target = targetBeside(words3.trim(), url);
    return h(
      "a",
      { href: url.href, target: "_blank", rel: "noreferrer noopener", title: url.href },
      ...drawn3,
      target && h("small", { class: "target" }, ` (${target})`)
    );
  }
  function linked(text2) {
    const parts = [];
    let from = 0;
    for (const { 0: found, index } of text2.matchAll(ADDRESS)) {
      const address = withoutItsSentence(found);
      const end = index + address.length;
      const link2 = WAS_CUT.test(text2.slice(end, end + 3)) ? null : linkTo(address, address, address);
      if (!link2) continue;
      parts.push(text2.slice(from, index), link2);
      from = end;
    }
    return [...parts, text2.slice(from)].filter((part2) => part2 !== "");
  }
  function wordsIn(place2) {
    const texts = document.createTreeWalker(place2, NodeFilter.SHOW_TEXT);
    const words3 = [];
    while (texts.nextNode()) words3.push(texts.currentNode.textContent?.trim() ?? "");
    return words3.join(" ");
  }
  function besideItsLinks(press2) {
    if (!press2.querySelector("a")) return press2;
    const card = h("div", { class: `${press2.className} with-links` }, ...press2.childNodes);
    press2.className = "press";
    press2.setAttribute("aria-label", wordsIn(card));
    card.prepend(press2);
    return card;
  }

  // src/passage.ts
  var MARKDOWN_ADDRESS = /\]\([^)]*\)/g;
  var LIT_FOR = 1600;
  var NOT_THE_TEXT = ".copy, .ask-decision, .pins, a > .target";
  function isLetter(sign2) {
    return /[\p{L}\p{N}]/u.test(sign2);
  }
  function lettersOf(text2) {
    return [...text2].filter(isLetter).join("").toLowerCase();
  }
  function lettersIn(place2) {
    const walker = document.createTreeWalker(place2, NodeFilter.SHOW_TEXT);
    const from = [];
    let text2 = "";
    while (walker.nextNode()) {
      const node = walker.currentNode;
      if (node.parentElement?.closest(NOT_THE_TEXT)) continue;
      let at2 = 0;
      for (const sign2 of node.data) {
        if (isLetter(sign2)) {
          const lower = sign2.toLowerCase();
          text2 += lower;
          for (let unit = 0; unit < lower.length; unit += 1) from.push({ node, at: at2 });
        }
        at2 += sign2.length;
      }
    }
    return { text: text2, from };
  }
  function blockOf(place2, node) {
    const inside = node.parentElement?.closest("p, li, h1, h2, h3, h4, tr, blockquote, .code, .flow, .dec") ?? null;
    return inside && place2.contains(inside) ? inside : null;
  }
  function finder() {
    const { text: text2, from } = lettersIn(part("document"));
    const holding = (quote) => {
      const wanted2 = lettersOf(quote);
      const first = wanted2 ? from[text2.indexOf(wanted2)] : void 0;
      return first ? blockOf(part("document"), first.node) : null;
    };
    return (quote) => holding(quote) ?? holding(quote.replace(MARKDOWN_ADDRESS, "]"));
  }
  function blockWith(quote) {
    return finder()(quote);
  }
  function light(block) {
    block.scrollIntoView({ block: "center" });
    block.classList.add("lit");
    setTimeout(() => block.classList.remove("lit"), LIT_FOR);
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
  function keyOf(...names) {
    return names.map(encodeURIComponent).join("/");
  }
  async function blocks(route) {
    return (await read(route))?.blocks ?? null;
  }
  async function openInterface(key) {
    try {
      const answer2 = await fetch(`live/${key}`);
      return answer2.ok ? await answer2.json() : { found: "refused", why: (await answer2.text()).trim() };
    } catch {
      return { found: "refused", why: "VEGA does not answer." };
    }
  }
  function openPage(key, reach, shown3, refused) {
    return hold(`${reach}/${key}`, shown3, refused);
  }
  function openOutside(key, host, yes, shown3, refused) {
    return hold(`${yes}/${key}/${host}`, shown3, refused);
  }
  function hold(route, shown3, refused) {
    const held2 = new EventSource(route);
    held2.onmessage = (event) => shown3(JSON.parse(event.data));
    held2.onerror = () => {
      if (held2.readyState === EventSource.CLOSED) refused();
    };
    return () => held2.close();
  }
  function follow(seen, lost2) {
    let state2 = null;
    const events = new EventSource("events");
    events.onmessage = (event) => {
      const { from, log, ...rest } = JSON.parse(event.data);
      state2 = { ...rest, log: [...state2?.log.slice(0, from) ?? [], ...log] };
      seen(state2);
    };
    events.onerror = lost2;
  }

  // src/pins.ts
  var STANDS_BESIDE = "p, li, h1, h2, h3, h4, blockquote, .dec";
  var drawnFor = "";
  var pins = [];
  var gone = /* @__PURE__ */ new Set();
  function numberOf(id) {
    return id.replace(/^t-/, "");
  }
  function holderIn(block) {
    const place2 = block instanceof HTMLTableRowElement ? block.cells[block.cells.length - 1] ?? block : block;
    const before = place2.querySelector(":scope > .pins");
    if (before) return before;
    const holder = h("span", { class: `pins${block.matches(STANDS_BESIDE) ? "" : " inside"}` });
    place2.classList.add("pinned");
    place2.append(holder);
    return holder;
  }
  function pinOf({ id, state: state2 }, open5) {
    const pin = button(`pin ${state2}`, () => open5(id), state2 === "settled" ? "✓" : numberOf(id));
    pin.dataset.thread = id;
    pin.setAttribute("aria-label", `Comment ${id}, ${state2}`);
    return pin;
  }
  function drawPins(version, threads2, cardAbout, open5) {
    const wanted2 = threads2.filter((one) => one.quote);
    const key = JSON.stringify([version, wanted2.map(({ id, quote, state: state2 }) => [id, quote, state2])]);
    if (key === drawnFor && pins.every((pin) => pin.isConnected)) return gone;
    const held2 = document.activeElement?.closest(".pin")?.dataset.thread;
    drawnFor = key;
    part("document").querySelectorAll(".pins").forEach((holder) => holder.remove());
    pins = [];
    gone = /* @__PURE__ */ new Set();
    const blockWith2 = finder();
    for (const thread of wanted2) {
      const block = cardAbout(thread.quote) ?? blockWith2(thread.quote);
      if (!block) {
        gone.add(thread.id);
        continue;
      }
      const pin = pinOf(thread, open5);
      holderIn(block).append(pin);
      pins.push(pin);
    }
    pins.find((pin) => held2 && pin.dataset.thread === held2)?.focus({ preventScroll: true });
    return gone;
  }

  // src/ask.ts
  var LONGEST_QUOTE = 600;
  var SHOWN_QUOTE = 160;
  var NARROWEST = 320;
  var ROOM_FOR_THE_OFFER = 44;
  var SEEN = {
    video: { from: "this one frame", only: "one frame, no motion, no sound", missing: "This frame" },
    img: { from: "the picture", only: "this picture only", missing: "The picture" }
  };
  var PANE_IS_A_TAB = "(max-width: 899px)";
  var WIDEST_SHARE = 0.45;
  var NEAR_THE_END = 60;
  var KEY_STEP = 20;
  var KINDS = ["plan", "document"];
  var LONGEST_COMMENT = 4e3;
  var now = null;
  var places = null;
  var copies = [];
  var shell = null;
  var asked = [];
  var threads = [];
  var gone2 = /* @__PURE__ */ new Set();
  var searched = 0;
  var filter = "all";
  var chosen = "reader";
  var whom = "reader";
  var replyTo = "";
  var open = null;
  var typedOn = null;
  var prepared = "";
  var isOpen = false;
  var tab = "text";
  var quoted = "";
  var quotedIn = 0;
  var selected = "";
  var isAsking = false;
  var isDragging = false;
  var hasWidth = false;
  var followsTheEnd = true;
  var keptSize = "";
  var costs = /* @__PURE__ */ new Set();
  var onTheirWay = /* @__PURE__ */ new Set();
  var stream = part("stream");
  var question = part("question");
  var here = h("div", { class: "ask-here" });
  here.hidden = true;
  here.addEventListener("mousedown", (event) => event.preventDefault());
  part("review").append(here);
  function same(a, b) {
    return a?.task === b?.task && a?.id === b?.id;
  }
  function inOneLine(text2) {
    const line3 = text2.replace(/\s+/g, " ").trim();
    return [...line3].slice(0, LONGEST_QUOTE).join("");
  }
  function short(text2) {
    const signs = [...text2];
    return signs.length > SHOWN_QUOTE ? `${signs.slice(0, SHOWN_QUOTE - 1).join("")}…` : text2;
  }
  function isPaneOpen() {
    return isOpen && !!now;
  }
  function leaveReader() {
    if (open) void act({ op: "leave", task: open.task, artifact: open.id });
    open = null;
    now = null;
    prepared = "";
    tab = "text";
    here.hidden = true;
    forgetIdlePassage();
  }
  function placesIn(revision2) {
    return copies.find((copy2) => copy2.revision === revision2)?.places ?? null;
  }
  function seenIn(revision2) {
    const shows = placesIn(revision2);
    return shows && shows !== "audio" ? SEEN[shows] : null;
  }
  function forgetIdlePassage() {
    if (question.value.trim()) return;
    if (quoted && places) forgetPlace();
    quoted = "";
    replyTo = "";
  }
  function turnTo(wanted2) {
    chosen = wanted2;
    whom = wanted2;
  }
  function hasRepository({ reads, checkout }) {
    return reads && !!checkout && !checkout.elsewhere;
  }
  function settleWhom(reading2) {
    if (whom === "repository" && !hasRepository(reading2)) turnTo("reader");
    if (!question.value.trim()) whom = reading2.reads ? chosen : "worker";
    if (reading2.isWorkerGone && whom === "worker") turnTo("reader");
  }
  function answerers({ reads, isWorkerGone }) {
    return [...reads ? ["reader"] : [], ...isWorkerGone ? [] : ["worker"]];
  }
  function scope() {
    return whom === "repository" ? "repository" : "artifact";
  }
  function whatIsRead({ task, artifact, revision: revision2 }) {
    return `${task}/${artifact}/${revision2}/${scope()}`;
  }
  function prepareReader() {
    if (!now?.reads) return;
    const { task, artifact, revision: revision2 } = now;
    prepared = whatIsRead(now);
    void act({ op: "read", task, artifact, revision: revision2, scope: scope() });
  }
  function openPane(about) {
    if (!now) return;
    if (about && answerers(now).length) {
      quoted = about;
      quotedIn = now.revision;
      replyTo = "";
    }
    isOpen = true;
    tab = "pane";
    followsTheEnd = true;
    here.hidden = true;
    prepareReader();
    shell?.redraw();
    (question.hidden ? stream : question).focus({ preventScroll: true });
  }
  function closePane() {
    if (!isPaneOpen()) return false;
    isOpen = false;
    tab = "text";
    forgetIdlePassage();
    shell?.redraw();
    part("document").focus({ preventScroll: true });
    return true;
  }
  function askButton() {
    if (!now) return null;
    const press2 = button("ask-open", () => void (closePane() || openPane("")), now.reads ? "Ask" : now.isWorkerGone ? "Comments" : "Comment", h("kbd", {}, "?"));
    press2.setAttribute("aria-pressed", String(isPaneOpen()));
    return press2;
  }
  function askAboutDecision(asks2) {
    if (now?.reads) turnTo("reader");
    openPane(inOneLine(asks2));
  }
  function decisionAsked(quote) {
    return now?.decisions.find((one) => quote && inOneLine(one.question) === quote);
  }
  function cardOf(decision) {
    if (!decision) return null;
    return part("document").querySelector(`[data-decision="${CSS.escape(decision)}"]`);
  }
  function goTo(block) {
    tab = "text";
    drawFrame();
    if (block) light(block);
    else shell?.tell(`Revision ${now?.revision} does not show this passage.`);
  }
  function placeOfQuote(quote) {
    return cardOf(decisionAsked(quote)?.id) ?? blockWith(quote);
  }
  function quoteButton(text2, before, find, revision2 = now?.revision) {
    const shown3 = `${before}${short(text2)}`;
    if (!now?.onPage) return button("quote", () => goTo(find()), shown3);
    const showSpot = revision2 === now.revision ? wayTo(text2) : null;
    const lead = () => {
      showText();
      showSpot?.();
    };
    return showSpot ? button("quote", lead, shown3) : h("div", { class: "quote" }, ...linked(shown3));
  }
  function placeOf({ part: part2, quote, decision }) {
    return part2 === "artifact" ? blockWith(quote) ?? cardOf(decision) : cardOf(decision) ?? blockWith(quote);
  }
  function onKeys(field2, send2, close) {
    field2.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        close();
      } else if (event.key === "Enter" && !event.shiftKey && !event.isComposing) {
        event.preventDefault();
        send2();
      }
    });
  }
  function isFromRepository({ scope: scope2 }) {
    return scope2 === "repository";
  }
  function answerOf(kind, exchange) {
    const looked2 = isFromRepository(exchange);
    if (exchange.stage === "waiting") return exchange.answer || (looked2 ? "Looking in the repository…" : `Reading the ${kind}…`);
    const seen = seenIn(exchange.revision);
    const whoKnows = (did) => now?.isWorkerGone ? "" : ` ${exchange.task}, who ${did} it, may know.`;
    if (exchange.stage === "silent" && seen) return `${seen.missing} does not show it.${whoKnows("made")}`;
    if (exchange.stage === "silent") return `${looked2 ? `The reader found nothing on it in the ${kind} or the repository, and can miss what is there.` : `The ${kind} does not say.`}${whoKnows("wrote")}`;
    return exchange.answer;
  }
  function sourceOf(kind, exchange) {
    const { stage, source } = exchange;
    if (stage !== "said" || seenIn(exchange.revision)) return null;
    const read3 = isFromRepository(exchange) ? `the ${kind} or the repository` : `the ${kind}`;
    if (!source) return h("small", { class: "unsure" }, `Unsure: no passage of ${read3} backs this answer.`);
    const from = { artifact: `the ${kind}`, decisions: "the decisions", changes: "what changed between revisions", brief: "the brief of the Task", repository: source.place ?? "the repository" };
    const before = `From ${from[source.part]}: `;
    const isShown = source.part === "artifact" || source.part === "decisions";
    return isShown ? quoteButton(source.quote, before, () => placeOf(source)) : h("div", { class: "quote" }, ...linked(`${before}${source.quote}`));
  }
  function costOf({ usage, firstWordMs }) {
    const n = (count2) => count2.toLocaleString("en-US");
    const dollars = (usage.microDollars / 1e6).toFixed(4);
    const waited = firstWordMs === null ? "" : `First word after ${(firstWordMs / 1e3).toFixed(1)} s. `;
    return `${waited}${n(usage.read)} tokens read, ${n(usage.cached)} of them from the cache; ${n(usage.written)} written. $${dollars} at list price; on a subscription it counts against your usage instead.`;
  }
  function bytesOf(text2) {
    return new TextEncoder().encode(text2).length;
  }
  function fitting(text2, room) {
    if (bytesOf(text2) <= room) return text2;
    const signs = [...text2];
    while (signs.length && bytesOf(signs.join("")) > room - bytesOf("…")) signs.pop();
    return `${signs.join("")}…`;
  }
  function asComment(kind, exchange) {
    if (exchange.stage !== "said") return exchange.question;
    const reader = isFromRepository(exchange) ? "A reader with the repository answered" : `A quick reader answered from ${seenIn(exchange.revision)?.from ?? `the ${kind}`}`;
    const before = `${exchange.question}

${reader}: `;
    const room = LONGEST_COMMENT - bytesOf(before);
    return room > bytesOf("…") ? `${before}${fitting(exchange.answer, room)}` : exchange.question;
  }
  function whoAnswers(kind, exchange) {
    return isFromRepository(exchange) ? "repository reader · read only" : `quick reader · ${seenIn(exchange.revision)?.only ?? `this ${kind} only`}`;
  }
  function isGone(thread) {
    return !!thread && thread.revision !== searched && searched === now?.revision && gone2.has(thread.id);
  }
  function standing({ exchange, thread }, task) {
    if (!thread) return exchange?.sent ? `sent to ${task}` : "only you";
    const { id, state: state2, settledIn } = thread;
    if (state2 === "settled") return `✓ ${id} · settled${settledIn ? ` · dealt with in r${settledIn}` : ""}`;
    if (isGone(thread)) return `${id} · ${state2} · passage gone in r${now?.revision}`;
    return state2 === "open" ? `${id} · open · waits for ${task}` : `${id} · answered`;
  }
  function talk({ exchange, thread }) {
    if (!thread) return [];
    const [first, ...later2] = thread.said;
    const isTold = exchange && first && KINDS.some((kind) => inOneLine(first.text) === inOneLine(asComment(kind, exchange)));
    const said2 = isTold ? later2 : thread.said;
    return said2.map(
      ({ by, text: text2 }) => by === "you" ? h("div", { class: "mine" }, ...linked(text2)) : h("div", { class: "answer worker" }, h("small", {}, `${thread.task} · who wrote it`), h("div", { class: "words" }, ...linked(text2)))
    );
  }
  function message(reading2, item) {
    const { exchange, thread } = item;
    const { kind, task } = reading2;
    const revision2 = (exchange ?? thread)?.revision;
    const quote = (exchange ?? thread)?.quote;
    const passage = quote ? quoteButton(quote, "", () => placeOfQuote(quote), revision2) : null;
    passage?.classList.toggle("gone", isGone(thread));
    return [
      h(
        "div",
        { class: "meta" },
        h("span", { class: `mark ${thread?.state ?? (exchange?.sent ? "open" : "private")}` }, standing(item, task)),
        revision2 !== reading2.revision && h("small", {}, `in revision ${revision2}`)
      ),
      passage,
      exchange && h("div", { class: "mine" }, ...linked(exchange.question)),
      exchange && h(
        "div",
        { class: `answer ${exchange.stage}` },
        h("small", { class: "who" }),
        h("div", { class: "words arriving", role: "status", "aria-busy": String(exchange.stage === "waiting") })
      ),
      exchange && sourceOf(kind, exchange),
      exchange && costs.has(exchange.id) && h("small", {}, costOf(exchange)),
      ...talk(item)
    ];
  }
  async function makeComment(kind, exchange) {
    const { id, task, artifact, revision: revision2, quote } = exchange;
    if (onTheirWay.has(id)) return;
    onTheirWay.add(id);
    const why = await act({ op: "comment", task, artifact, revision: revision2, exchange: id, quote, text: asComment(kind, exchange) });
    onTheirWay.delete(id);
    shell?.tell(why);
  }
  function lookInRepository({ task, artifact, revision: revision2, quote, question: text2 }) {
    followsTheEnd = true;
    void act({ op: "ask", task, artifact, revision: revision2, quote, text: text2, scope: "repository" }).then((why) => shell?.tell(why));
  }
  function replyIn(thread) {
    replyTo = thread;
    quoted = "";
    drawFrame();
    question.focus({ preventScroll: true });
  }
  function offers(reading2, { exchange, thread }) {
    const { kind, task } = reading2;
    const subject = exchange && (decisionAsked(exchange.quote) ?? reading2.decisions.find((one) => one.id === reading2.next));
    const isPrivate = exchange && !exchange.sent && exchange.stage !== "waiting";
    const isSaid = exchange?.stage === "said";
    const mayLook = isPrivate && exchange.stage === "silent" && !isFromRepository(exchange) && hasRepository(reading2) && exchange.revision === reading2.revision;
    const showCost = (id) => {
      if (!costs.delete(id)) costs.add(id);
      drawStream();
    };
    return [
      isSaid && subject && button("link", () => now?.propose(subject.id, exchange.answer), `Use as my own words for “${subject.name}”`),
      mayLook && button("link", () => lookInRepository(exchange), "Look in the repository"),
      isPrivate && !reading2.isWorkerGone && button("link", () => void makeComment(kind, exchange), isSaid ? `Make it a comment to ${task}` : `Ask ${task}`),
      thread && thread.state !== "open" && !reading2.isWorkerGone && button("link", () => replyIn(thread.id), "Reply"),
      isSaid && button("link", () => showCost(exchange.id), "Cost")
    ];
  }
  function emptyItem({ id, exchange }) {
    const drop = () => void act({ op: "drop", exchange: id }).then((why) => shell?.tell(why));
    const acts = h("div", { class: "acts" }, h("div", { class: "offers" }), exchange && button("link drop", drop, "Drop"));
    return h("div", { class: "exchange", "data-exchange": id }, h("div", { class: "told" }), acts);
  }
  function drawAnswer(item, kind, exchange) {
    const arrives = exchange.stage === "waiting" && exchange.answer !== "";
    const said2 = answerOf(kind, exchange);
    const who = whoAnswers(kind, exchange);
    redraw(item.querySelector(".who"), who, () => [who]);
    redraw(item.querySelector(".arriving"), [said2, arrives], () => arrives ? [said2, h("i", { class: "cursor" })] : linked(said2));
  }
  function keepingTheKeyboard(item, draw4) {
    const pressed2 = item.contains(document.activeElement) ? document.activeElement : null;
    draw4();
    if (!(pressed2 instanceof HTMLButtonElement) || pressed2.isConnected) return;
    const again = [...item.querySelectorAll("button")].find((one) => one.textContent === pressed2.textContent);
    again?.focus({ preventScroll: true });
  }
  function items() {
    const asComments = new Map(threads.map((one) => [one.id, one]));
    const questions2 = asked.map((exchange) => {
      const thread = asComments.get(exchange.thread);
      if (thread) asComments.delete(thread.id);
      return { id: exchange.id, at: exchange.asked / 1e3, exchange, ...thread && { thread } };
    });
    const alone = [...asComments.values()].map((thread) => ({ id: thread.id, at: thread.opened, thread }));
    return [...questions2, ...alone].sort((a, b) => a.at - b.at);
  }
  function drawItem(reading2, item, place2) {
    const { id, exchange, thread } = item;
    const settled2 = exchange?.stage === "waiting" ? { ...exchange, answer: "", firstWordMs: null } : exchange;
    const shows = [reading2, settled2, thread, isGone(thread), costs.has(id)];
    keepingTheKeyboard(place2, () => {
      redraw(place2.querySelector(".told"), shows, () => message(reading2, item));
      redraw(place2.querySelector(".offers"), shows, () => offers(reading2, item));
    });
    const drop = place2.querySelector(".drop");
    if (drop) drop.hidden = !!thread;
    if (exchange) drawAnswer(place2, reading2.kind, exchange);
  }
  function drawStream() {
    if (!now) return;
    const reading2 = now;
    const before = new Map([...stream.children].map((place2) => [place2.dataset.exchange ?? "", place2]));
    const wanted2 = items().filter(({ thread }) => filter === "all" || thread);
    const drawn3 = wanted2.map((item) => {
      const place2 = before.get(item.id) ?? emptyItem(item);
      drawItem(reading2, item, place2);
      return place2;
    });
    const asks2 = reading2.reads ? "Ask anything about" : "Comment on";
    const until = reading2.isWorkerGone ? "What you ask stays with you." : reading2.reads ? "What you ask stays with you until you make it a comment." : `${reading2.task} answers here.`;
    const shown3 = drawn3.length ? drawn3 : [h("p", { class: "dim" }, `${asks2} this ${reading2.kind}. ${until}`)];
    for (const place2 of [...stream.children]) if (!shown3.includes(place2)) place2.remove();
    shown3.forEach((place2, at2) => {
      if (stream.children[at2] !== place2) stream.insertBefore(place2, stream.children[at2] ?? null);
    });
    keepTheEnd();
  }
  function openComment(id) {
    isOpen = true;
    tab = "pane";
    filter = "all";
    here.hidden = true;
    followsTheEnd = false;
    shell?.redraw();
    const item = items().find(({ thread }) => thread?.id === id);
    const place2 = [...stream.children].find((one) => one.dataset.exchange === item?.id);
    if (place2) light(place2);
    stream.focus({ preventScroll: true });
  }
  function drawMarks(version) {
    if (version === null || !now) return;
    const found = drawPins(version, threads, (quote) => cardOf(decisionAsked(quote)?.id), openComment);
    if (searched === now.revision && [...found].join() === [...gone2].join()) return;
    gone2 = found;
    searched = now.revision;
    if (isPaneOpen()) drawStream();
  }
  function sizeOfStream() {
    return `${stream.clientWidth}×${stream.clientHeight}`;
  }
  function keepTheEnd() {
    keptSize = sizeOfStream();
    if (followsTheEnd) stream.scrollTop = stream.scrollHeight;
  }
  function isAtTheEnd() {
    return stream.scrollHeight - stream.scrollTop - stream.clientHeight < NEAR_THE_END;
  }
  function drawFrame() {
    const shows = isPaneOpen();
    part("pane").hidden = !shows;
    if (shows) part("review").dataset.pane = tab;
    else delete part("review").dataset.pane;
    if (!now || !shows) return;
    const { kind, onPage } = now;
    const text2 = part("tab-text");
    text2.textContent = onPage ? "Page" : kind === "plan" ? "Plan" : "Document";
    text2.setAttribute("aria-pressed", String(tab === "text"));
    const pane = part("tab-pane");
    const count2 = items().length;
    pane.textContent = `${now.reads ? "Ask and comments" : "Comments"}${count2 ? ` · ${count2}` : ""}`;
    pane.setAttribute("aria-pressed", String(tab === "pane"));
    if (!threads.length) filter = "all";
    const showOnly = (wanted2) => () => {
      filter = wanted2;
      drawFrame();
      drawStream();
    };
    redraw(part("pane-top"), [kind, threads.length, filter], () => {
      const close = button("link", closePane, "Close");
      close.setAttribute("aria-label", "Close the pane");
      const chips = h(
        "div",
        { class: "chips", role: "group", "aria-label": "What the stream shows" },
        choice("chip", filter === "all", showOnly("all"), "All"),
        choice("chip", filter === "comments", showOnly("comments"), `Comments ${threads.length}`)
      );
      return [h("b", {}, `About this ${kind}`), h("span", { class: "space" }), threads.length > 0 && chips, close];
    });
    drawDealt(now);
    drawQuestion(now);
  }
  function choice(kind, isChosen, press2, ...children) {
    const one = button(kind, press2, ...children);
    one.setAttribute("aria-pressed", String(isChosen));
    return one;
  }
  function drawDealt({ revision: revision2 }) {
    const dealt = threads.filter((one) => one.settledIn === revision2).map((one) => one.id);
    redraw(part("dealt"), [revision2, dealt], () => [
      dealt.length > 0 && h("span", {}, h("b", {}, `Revision ${revision2} dealt with ${dealt.length} comment${dealt.length === 1 ? "" : "s"}`), ` (${dealt.join(", ")}).`)
    ]);
  }
  function drawQuestion(reading2) {
    const { kind, task, reads, checkout, isWorkerGone } = reading2;
    settleWhom(reading2);
    const isComment = replyTo !== "" || whom === "worker";
    question.placeholder = replyTo ? `Reply to ${task}` : isComment ? `Comment to ${task}, kept in Fleet` : `Ask about this ${kind}`;
    question.setAttribute("aria-label", replyTo ? "Your reply" : isComment ? "Your comment" : "Your question");
    const asks2 = whom === "repository" ? `Enter asks. It reads ${checkout?.name}, and changes nothing.` : "Enter asks. It decides and changes nothing.";
    const isWaitedFor = isComment ? `Enter sends it to ${task} as a comment.` : asks2;
    const isLeft = reads ? "Its worker is gone; the quick reader can still read it." : "Its worker is gone, so nobody can answer here.";
    part("hint").textContent = isWorkerGone ? isLeft : isWaitedFor;
    question.hidden = !answerers(reading2).length;
    const subject = decisionAsked(quoted);
    const isOfAnother = wayTo(quoted) !== null && quotedIn !== reading2.revision;
    redraw(part("passage"), [quoted, isOfAnother, subject?.name, replyTo], () => {
      if (!quoted && !replyTo) return [];
      const forget3 = button("link", () => {
        if (places) forgetPlace();
        quoted = "";
        replyTo = "";
        drawFrame();
        question.focus({ preventScroll: true });
      }, "×");
      forget3.setAttribute("aria-label", replyTo ? "Do not reply" : "Ask without this passage");
      const about = subject ? `about the decision “${subject.name}”` : `on “${short(quoted)}”${isOfAnother ? ` in revision ${quotedIn}` : ""}`;
      return [h("span", {}, replyTo ? `reply in ${replyTo}` : about), forget3];
    });
    const chooses = (wanted2) => () => {
      turnTo(wanted2);
      if (wanted2 === "repository") prepareReader();
      drawFrame();
      question.focus({ preventScroll: true });
    };
    const hasOneChoice = isWorkerGone && !(reads && checkout);
    part("who").hidden = question.hidden || hasOneChoice || replyTo !== "" || !reads && whom === "worker";
    redraw(part("who"), [kind, places, task, whom, reads, checkout, isWorkerGone], () => [
      choice("", whom === "reader", chooses("reader"), h("b", {}, "Quick reader"), h("br"), seenIn(reading2.revision)?.only ?? `this ${kind} only`),
      reads && checkout && repositoryChoice(checkout, chooses("repository")),
      !isWorkerGone && choice("", whom === "worker", chooses("worker"), h("b", {}, task), h("br"), "a comment")
    ]);
  }
  function repositoryChoice({ elsewhere }, choose) {
    const one = choice("", whom === "repository", choose, h("b", {}, "Repository reader"), h("br"), elsewhere ? `on ${elsewhere}` : "read only");
    if (elsewhere) one.setAttribute("disabled", "");
    return one;
  }
  function setWidth(width) {
    hasWidth = true;
    part("review").style.setProperty("--pane", `${width}px`);
    tellWidth();
  }
  function tellWidth() {
    edge.setAttribute("aria-valuenow", String(part("pane").offsetWidth));
    edge.setAttribute("aria-valuemax", String(within(Infinity)));
  }
  function drawWidth(width) {
    if (width !== null && !hasWidth) setWidth(width);
  }
  function drawAsked(document2, reading2, all, width, desk) {
    const shown3 = document2 ? { task: document2.task, id: document2.id } : null;
    if (!same(shown3, open)) {
      leaveReader();
      open = shown3;
    }
    if (shown3 && !same(shown3, typedOn)) {
      question.value = "";
      quoted = "";
      replyTo = "";
      turnTo("reader");
      filter = "all";
      gone2 = /* @__PURE__ */ new Set();
      typedOn = shown3;
    }
    if (reading2?.revision !== now?.revision) here.hidden = true;
    now = reading2 ?? (document2?.gone ? null : now);
    if (document2?.gone && !now) isOpen = false;
    if (now?.isWorkerGone) replyTo = "";
    copies = document2?.copies ?? [];
    const kept3 = now && placesIn(now.revision);
    places = now?.isLive ? null : kept3;
    if (now && kept3) now = { ...now, reads: now.reads && !now.isLive && kept3 !== "audio", checkout: null };
    shell = desk;
    const isAbout = (one) => one.task === now?.task && one.artifact === now.artifact;
    asked = all.asked.filter(isAbout);
    threads = all.threads.filter(isAbout);
    markPlaces(places ? threads.filter((one) => one.revision === now?.revision) : []);
    if (isPaneOpen() && now && whom !== "worker" && prepared !== whatIsRead(now)) prepareReader();
    drawWidth(width);
    drawFrame();
    if (isPaneOpen()) drawStream();
  }
  async function askAboutAPlace(text2, { task, artifact, revision: revision2 }) {
    if (quoted && quotedIn !== revision2) return `This place is in revision ${quotedIn}. Open that revision to ask about it.`;
    const given4 = await frameAt(quoted);
    if (!given4) return "VEGA got no picture of it. Your question was not sent.";
    return act({ op: "ask", scope: "artifact", task, artifact, revision: revision2, text: text2, ...given4 });
  }
  function send(text2, reading2) {
    const { task, artifact, revision: revision2 } = reading2;
    if (replyTo) return act({ op: "reply", task, thread: replyTo, text: text2 });
    if (places && whom !== "worker") return askAboutAPlace(text2, reading2);
    const about = { task, artifact, revision: revision2, quote: quoted, text: text2 };
    return whom === "worker" ? act({ op: "comment", exchange: null, ...about, revision: wayTo(quoted) ? quotedIn : revision2 }) : act({ op: "ask", scope: scope(), ...about });
  }
  async function ask() {
    const text2 = question.value;
    if (!now || !text2.trim() || isAsking) return;
    isAsking = true;
    question.readOnly = true;
    followsTheEnd = true;
    if (whom !== "worker" && !replyTo) filter = "all";
    const sent = { quoted, replyTo };
    const why = await send(text2, now);
    isAsking = false;
    question.readOnly = false;
    shell?.tell(why);
    if (why) return;
    question.value = "";
    here.hidden = true;
    if (quoted === sent.quoted) quoted = "";
    if (replyTo === sent.replyTo) replyTo = "";
    followsTheEnd = true;
    drawFrame();
    drawStream();
  }
  function selection() {
    const chosen2 = getSelection();
    const quote = inOneLine(chosen2?.toString() ?? "");
    if (!chosen2?.rangeCount || !quote) return null;
    const range = chosen2.getRangeAt(0);
    return part("document").contains(range.startContainer) ? { quote, box: range.getBoundingClientRect() } : null;
  }
  function offerToAsk() {
    const found = now && !now.onPage ? selection() : null;
    const isNew = found && found.quote !== selected;
    selected = found?.quote ?? "";
    const canAnswer = now ? answerers(now) : [];
    here.hidden = !found || !canAnswer.length;
    if (!found || here.hidden) return;
    if (isNew) prepareReader();
    offer(found.box, canAnswer);
  }
  function offer(box2, answerers2) {
    here.hidden = false;
    const open5 = (wanted2) => () => {
      turnTo(wanted2);
      openPane(selected);
    };
    redraw(here, answerers2, () => answerers2.map((one) => button("", open5(one), one === "reader" ? "Ask" : "Comment")));
    const frame2 = part("review").getBoundingClientRect();
    const above = box2.top - frame2.top - here.offsetHeight - 6;
    here.style.top = `${Math.max(part("document").offsetTop + 4, above)}px`;
    here.style.left = `${Math.min(Math.max(8, box2.left - frame2.left), frame2.width - here.offsetWidth - 8)}px`;
  }
  function askByKey(event) {
    if (event.key !== "?" || event.ctrlKey || event.metaKey || event.altKey || isField(event.target) || !now) return false;
    event.preventDefault();
    openPane(!now.onPage && selection()?.quote || "");
    return true;
  }
  function showText() {
    showTab("text");
  }
  function showTab(shown3) {
    tab = shown3;
    here.hidden = true;
    drawFrame();
    if (tab === "pane") question.focus({ preventScroll: true });
  }
  function dragged(event) {
    const wanted2 = part("pane").getBoundingClientRect().right - event.clientX;
    return within(wanted2);
  }
  function within(width) {
    return Math.round(Math.max(NARROWEST, Math.min(width, innerWidth * WIDEST_SHARE)));
  }
  function keepWidth(width) {
    setWidth(width);
    void act({ op: "pane", width }).then((why) => shell?.tell(why));
  }
  var edge = part("edge");
  var wasDragged = false;
  edge.addEventListener("pointerdown", (event) => {
    event.preventDefault();
    edge.setPointerCapture(event.pointerId);
    isDragging = true;
    wasDragged = false;
  });
  edge.addEventListener("pointermove", (event) => {
    if (!isDragging) return;
    wasDragged = true;
    setWidth(dragged(event));
  });
  edge.addEventListener("pointerup", (event) => {
    if (!isDragging) return;
    isDragging = false;
    if (wasDragged) keepWidth(dragged(event));
  });
  edge.addEventListener("keydown", (event) => {
    const step2 = { ArrowLeft: KEY_STEP, ArrowRight: -KEY_STEP }[event.key];
    if (!step2) return;
    event.preventDefault();
    keepWidth(within(part("pane").offsetWidth + step2));
  });
  edge.addEventListener("focus", tellWidth);
  edge.addEventListener("pointercancel", () => isDragging = false);
  stream.addEventListener("scroll", () => {
    if (sizeOfStream() === keptSize) followsTheEnd = isAtTheEnd();
  });
  new ResizeObserver(keepTheEnd).observe(stream);
  onKeys(question, () => void ask(), closePane);
  followSpots((anchor) => {
    if (!now?.onPage || !places || !answerers(now).length) return;
    selected = anchor;
    const isWriting = question.value.trim() !== "" || replyTo !== "";
    if (isWriting || matchMedia(PANE_IS_A_TAB).matches) {
      const { left: left2, top: top2 } = part("page").getBoundingClientRect();
      return offer(new DOMRect(left2, top2 + ROOM_FOR_THE_OFFER), answerers(now));
    }
    turnTo(now.isWorkerGone ? "reader" : "worker");
    openPane(anchor);
  }, openComment);
  part("tab-text").addEventListener("click", () => showTab("text"));
  part("tab-pane").addEventListener("click", () => showTab("pane"));
  part("document").addEventListener("mouseup", () => setTimeout(offerToAsk));
  part("document").addEventListener("keyup", offerToAsk);
  part("document").addEventListener("scroll", () => here.hidden = true);
  document.addEventListener("selectionchange", () => {
    if (getSelection()?.isCollapsed) here.hidden = true;
  });

  // src/cards.ts
  var drafts = /* @__PURE__ */ new Map();
  var settled = /* @__PURE__ */ new Map();
  var SHORT = 3;
  var TIME_TO_SEE = 400;
  var movedAt = -TIME_TO_SEE;
  var changedAt = -TIME_TO_SEE;
  var WHAT_TO_CHANGE = `What should change?${IS_TOUCH ? "" : " Then Enter"}`;
  var THEN_ENTER = IS_TOUCH ? "" : ", then Enter";
  function name(item) {
    if (!/[a-z]/i.test(item.id) || item.id === "answer") {
      return item.question.length > 32 ? `${item.question.slice(0, 31)}…` : item.question;
    }
    const said2 = item.id.replace(/[-_.]+/g, " ").trim();
    return said2.charAt(0).toUpperCase() + said2.slice(1);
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
    const picked = item.options.find((option2) => option2.key === pickOf(plan, item));
    return picked ? `${picked.key} · ${picked.label}` : "";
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
  function markChanged() {
    changedAt = performance.now();
  }
  function markMoved() {
    movedAt = performance.now();
  }
  function markStill() {
    movedAt = -TIME_TO_SEE;
  }
  function isStill() {
    return performance.now() - movedAt >= TIME_TO_SEE;
  }
  function isRead() {
    return performance.now() - changedAt >= TIME_TO_SEE;
  }
  function ownWords(key, hint, desk, send2) {
    const input = h("input", {
      class: "own",
      type: "text",
      name: key,
      autocomplete: "off",
      enterkeyhint: "send",
      placeholder: hint,
      "aria-label": "Your own answer",
      input: () => void drafts.set(key, input.value),
      keydown: (event) => {
        const { key: pressed2, isComposing } = event;
        if (pressed2 !== "Enter" || isComposing || !input.value.trim()) return;
        event.preventDefault();
        if (!isRead()) return;
        const text2 = input.value;
        drafts.set(key, text2);
        void send2(text2).then((sent) => {
          if (sent && drafts.get(key) === text2) drafts.delete(key);
          settled.set(key, (settled.get(key) ?? 0) + 1);
          desk.redraw();
        });
      }
    });
    input.value = drafts.get(key) ?? "";
    return input;
  }
  function withUnsentWords(plan) {
    return plan.items.find((item) => {
      const typed = drafts.get(`${plan.key}/${item.id}`)?.trim();
      return !!typed && typed !== ownWordsOf(plan, item);
    });
  }
  function propose(plan, item, text2) {
    const key = `${plan.key}/${item.id}`;
    const typed = drafts.get(key)?.trim();
    drafts.set(key, typed ? `${typed} ${text2}` : text2);
    settled.set(key, (settled.get(key) ?? 0) + 1);
  }
  function ownWordsBox(plan, item) {
    return document.querySelector(`#review input[name="${CSS.escape(`${plan.key}/${item.id}`)}"]`);
  }
  function option(key, on, recommended, label, then, pick, writes2 = false) {
    const press2 = button(
      `opt${key.length > 2 ? " wide" : ""}${on ? " on" : ""}`,
      (event) => {
        if (event.detail > 1) return;
        if (writes2 || isRead() && isStill()) pick();
        else if (event.detail) letGoOf(event);
      },
      h("b", {}, key),
      h("span", {}, ...linked(label), recommended && h("span", { class: "rec" }, "recommended")),
      then && h("span", { class: "then" }, ...linked(then))
    );
    return besideItsLinks(press2);
  }
  async function settle(plan, item, how, desk) {
    const about = { plan: plan.key, version: plan.version, item: item.id };
    desk.stay(item);
    const why = await act("key" in how ? { op: "pick", ...about, ...how } : { op: "own", ...about, ...how });
    desk.tell(why);
    const isBoxUntouched = "key" in how || drafts.get(`${plan.key}/${item.id}`) === how.text;
    if (!why && isBoxUntouched) desk.leadOn(item, "key" in how ? how.key : how.text.trim());
    return !why;
  }
  function nextOpen(plan, item) {
    return plan.items.find((one) => one.id !== item.id && answer(plan, one) === null);
  }
  function stateLine(plan, item, said2, desk) {
    const given4 = plan.sending ? `Sending: ${said2}` : `Your answer: ${said2}`;
    const press2 = button("link next-open", () => desk.next(plan, item), "Next decision");
    press2.disabled = !said2 || !nextOpen(plan, item);
    return h("div", { class: "state" }, h("span", { class: "given" }, ...said2 ? linked(given4) : []), plan.items.length > 1 && press2);
  }
  function decisionCard(plan, item, place2, desk, ask3) {
    const picked = pickOf(plan, item);
    const said2 = answerInWords(plan, item);
    const card = h(
      "div",
      { class: `dec${said2 ? " answered" : ""}`, "data-decision": item.id, tabindex: "-1", role: "group", "aria-label": item.question },
      !plan.approves && h("div", { class: "who" }, h("span", {}, place2)),
      h("div", { class: "q" }, ...linked(item.question)),
      ...item.options.map(
        (o) => option(
          o.key,
          picked === o.key,
          item.recommend === o.key,
          o.label,
          o.then ?? "",
          () => void settle(plan, item, { key: o.key }, desk).then(() => desk.redraw())
        )
      ),
      item.reason && item.recommend && h("div", { class: "reason" }, ...linked(`Why ${item.recommend}: ${item.reason}`)),
      plan.approves && option("B", ownWordsOf(plan, item) !== void 0, false, "Revise", "", () => ownWordsBox(plan, item)?.focus(), true),
      besideItsSend(ownWords(`${plan.key}/${item.id}`, plan.approves ? WHAT_TO_CHANGE : `Or answer in your own words${THEN_ENTER}`, desk, (text2) => settle(plan, item, { text: text2 }, desk))),
      stateLine(plan, item, said2, desk),
      ask3 && button("link ask-decision", ask3, "Ask about this decision")
    );
    if (plan.changing) card.append(h("div", { class: "reason" }, `${plan.task} is changing this question. The new text comes in a moment.`));
    if (plan.sending || plan.changing) card.querySelectorAll("button").forEach((press2) => press2.disabled = true);
    return card;
  }
  function count(n, one) {
    return `${n} ${one}${n === 1 ? "" : "s"}`;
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
  function showsPicture(inside) {
    return inside.some((one) => one instanceof Element && (one.matches("img") || !!one.querySelector("img")));
  }
  function link(span, around2) {
    const inside = inline(span.spans, { ...around2, isInLink: true });
    const outside3 = linkTo(span.href, showsPicture(inside) ? "" : words(span.spans), ...inside);
    if (outside3) return outside3;
    const open5 = around2.open?.(span.href);
    return open5 ? button("link", open5, ...inside) : h("span", { title: span.href }, ...inside);
  }
  function text(said2, { isInLink }) {
    return isInLink ? [said2] : linked(said2);
  }
  function inline(spans, around2) {
    return spans.flatMap((span) => {
      switch (span.kind) {
        case "text":
          return text(span.text, around2);
        case "code":
          return h("code", {}, ...text(span.text, around2));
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
  async function copy(text2) {
    try {
      await navigator.clipboard.writeText(text2);
      return true;
    } catch {
      const kept3 = h("textarea", { "aria-hidden": "true" });
      kept3.value = text2;
      document.body.append(kept3);
      kept3.select();
      const copied = document.execCommand("copy");
      kept3.remove();
      return copied;
    }
  }
  function code(text2) {
    const press2 = button(
      "copy",
      () => void copy(text2).then((done) => press2.textContent = done ? "Copied" : "Select and copy"),
      "Copy"
    );
    return h("div", { class: "code" }, ...linked(text2), press2);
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
    list: ({ start, items: items2 }, around2) => {
      const lines = items2.map((item) => h("li", {}, ...draw(item, around2)));
      return start === void 0 ? h("ul", {}, ...lines) : h("ol", { start: String(start) }, ...lines);
    },
    quote: ({ blocks: blocks2 }, around2) => h("blockquote", {}, ...draw(blocks2, around2)),
    code: ({ text: text2 }) => code(text2),
    table: ({ rows }, around2) => {
      const [head = [], ...body] = rows;
      const row3 = (cells, tag) => h("tr", {}, ...cells.map((cell) => h(tag, {}, ...inline(cell, around2))));
      const titled = head.some((cell) => words(cell).trim());
      const pictures = body.length > 0 && body.flat().every(([only, more]) => only?.kind === "image" && !more);
      if (pictures) {
        const cells = body.flatMap((r) => r.map((cell, at2) => h("div", {}, words(head[at2] ?? []), ...inline(cell, around2))));
        return h("div", { class: "pictures" }, ...cells);
      }
      return h("div", { class: "scroll" }, h("table", {}, titled && row3(head, "th"), ...body.map((r) => row3(r, "td"))));
    },
    flow: ({ nodes }) => h("div", { class: "flow" }, ...nodes.flatMap((node, at2) => [at2 > 0 && h("i", {}, "→"), h("span", {}, ...linked(node))])),
    rule: () => h("hr"),
    decision: ({ id }, around2) => around2.decision?.(id) ?? document.createTextNode("")
  };
  function draw(blocks2, around2) {
    return blocks2.map((block) => DRAWINGS[block.kind](block, around2));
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
      const tick2 = () => {
        ticks -= 1;
        if (ticks > 0) {
          timer = window.setTimeout(tick2, TICK);
          return;
        }
        isPaused = false;
        document.documentElement.toggleAttribute("data-calm", false);
      };
      timer = window.setTimeout(tick2, TICK);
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
  function matching(all, typed) {
    const asked5 = /^\/(\S*)$/.exec(typed);
    return asked5 ? all.filter((command) => command.name.startsWith(asked5[1] ?? "")) : [];
  }
  function ownCommand(own, typed) {
    const [, name4, said2 = ""] = /^\/(\S+)\s+(.*)$/s.exec(typed) ?? [];
    return [own.find((command) => command.name === name4)?.run, said2.trim()];
  }

  // src/things.ts
  var SETTLES_WITHIN = 1200;
  var LOADS_WITHIN = 8e3;
  var LOOKS_EVERY = 250;
  var RELEASE = /https:\/\/[^\s)>\]"'`]+\/releases\/tag\/([\w.+-]*\w)/g;
  function numberOf2(change) {
    const [number] = change.match(/\d+(?=\D*$)/) ?? [];
    return number ? `#${number}` : "change";
  }
  function releaseOf({ results, changes }) {
    const isItsOwn = (href2) => !changes.length || changes.some((change) => change.startsWith(href2.slice(0, href2.indexOf("/releases/tag/") + 1)));
    const [href, name4] = [...results.join("\n").matchAll(RELEASE)].find(([href2]) => isItsOwn(href2)) ?? [];
    return href && name4 ? { kind: "release", name: name4.replace(/^v(?=\d)/, ""), href } : null;
  }
  function lookOf(one, all) {
    const pages = all.filter(({ task }) => one.tasks.includes(task));
    const release = releaseOf(one);
    if (release) return release;
    const made = pages.find(({ questions: questions2 }) => !questions2.length);
    if (made) return { kind: "page", artifact: made };
    const change = one.changes.at(-1);
    if (change) return { kind: "change", name: numberOf2(change), href: change };
    return pages[0] ? { kind: "page", artifact: pages[0] } : null;
  }
  function thingOf(one, state2) {
    const pages = state2.artifacts.filter(({ task, copies: copies2, links }) => one.tasks.includes(task) && (copies2.length > 0 || links.length > 0));
    const made = wentWell(one) ? null : lookOf(one.made, pages);
    const look2 = made ?? lookOf(one, pages);
    return {
      ...one,
      title: one.request.charAt(0).toUpperCase() + one.request.slice(1),
      look: look2,
      isMade: wentWell(one) ? !!look2 || one.marked : !!made,
      others: {
        pages: pages.filter((page) => look2?.kind !== "page" || page !== look2.artifact),
        changes: one.changes.filter((change) => look2?.kind !== "change" || change !== look2.href)
      }
    };
  }
  function wentWell({ ended }) {
    return ended === "done" || ended === "nothing to do";
  }
  function inWords(thing) {
    const [result = ""] = thing.results;
    return [`${thing.title}: ${thing.ended}.`, result, ...thing.limits.map((limit) => `Limit: ${limit}`)].filter(Boolean).join(" ");
  }
  function isPicture(element) {
    return !!element?.closest(".picture");
  }
  function keepFocusFromPictures() {
    let mine = null;
    document.addEventListener("focusin", ({ target }) => {
      if (target instanceof HTMLElement && !isPicture(target)) mine = target;
    });
    document.addEventListener(
      "focusout",
      () => setTimeout(() => {
        if (document.activeElement === document.body) mine = null;
      })
    );
    window.addEventListener(
      "blur",
      () => setTimeout(() => {
        const taken = document.activeElement;
        if (!(taken instanceof HTMLElement) || !isPicture(taken)) return;
        const back = mine;
        taken.blur();
        if (back?.isConnected) back.focus({ preventScroll: true });
      })
    );
  }
  var last = Promise.resolve();
  function load(frame2, key) {
    return new Promise((loaded) => {
      if (!frame2.isConnected) return loaded();
      const end = () => {
        clearTimeout(late);
        clearInterval(watch);
        close();
        loaded();
      };
      const late = setTimeout(end, LOADS_WITHIN);
      const watch = setInterval(() => frame2.isConnected || end(), LOOKS_EVERY);
      const close = openPage(
        key,
        "page-small",
        ({ url }) => {
          if (frame2.src) return;
          const settled2 = () => {
            frame2.classList.add("loaded");
            end();
          };
          frame2.addEventListener("load", () => setTimeout(settled2, SETTLES_WITHIN), { once: true });
          frame2.src = url;
        },
        end
      );
    });
  }
  function livePage(key) {
    const frame2 = h("iframe", { inert: true, tabindex: "-1", "aria-hidden": "true", referrerpolicy: "no-referrer", "data-page": key });
    last = last.then(() => load(frame2, key));
    return frame2;
  }
  function sketch() {
    return h("i", { class: "sketch" }, h("i"), h("i"), h("i"), h("i"));
  }
  function picture2({ look: look2, marked: marked2 }, isLive = false) {
    const isMarked = marked2 ? " marked" : "";
    if (!look2) return h("span", { class: `picture none${isMarked}` }, h("i", { class: "spark" }));
    if (look2.kind !== "page") return h("span", { class: `picture ${look2.kind}${isMarked}` }, h("b", {}, look2.name));
    const { task, id, copies: copies2 } = look2.artifact;
    const copy2 = copies2.at(-1);
    if (copy2?.picture) {
      const image = h("img", { src: copy2.url, alt: "", loading: "lazy" });
      image.addEventListener("error", () => image.remove());
      return h("span", { class: `picture page${isMarked}` }, sketch(), image);
    }
    const page = isLive && copy2 && !copy2.markdown && livePage(keyOf(task, id, copy2.revision));
    return h("span", { class: `picture page${isMarked}` }, sketch(), page);
  }
  function tile(thing, isLive, shell3) {
    const words3 = inWords(thing);
    const made = button("tile", () => shell3.show({ what: "thing", request: thing.request }), picture2(thing, isLive), h("span", {}, thing.title));
    made.title = words3;
    made.setAttribute("aria-label", words3);
    return made;
  }
  function time(at2) {
    const when = new Date(at2);
    const isToday = when.toDateString() === (/* @__PURE__ */ new Date()).toDateString();
    return isToday ? when.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : when.toLocaleDateString([], { day: "numeric", month: "short" });
  }
  function outside(kind, href, words3) {
    const link2 = linkTo(href, words3, words3) ?? h("span", {}, words3);
    link2.classList.add(kind);
    return link2;
  }
  function pageButton(kind, { task, id }, words3, shell3) {
    return button(kind, () => shell3.show({ what: "artifact", task, id }), words3);
  }

  // src/crew.ts
  var STAR2 = "M8 1L9.5 6.5L15 8L9.5 9.5L8 15L6.5 9.5L1 8L6.5 6.5Z";
  var DIAMOND = "M8 2L14 8L8 14L2 8Z";
  var TICK2 = "M3 8.5L6.5 12L13 4.5";
  var RING = "M8 5A3 3 0 1 0 8 11A3 3 0 1 0 8 5Z";
  var SHAPES = { you: DIAMOND, stuck: DIAMOND, work: STAR2, waits: DIAMOND, done: TICK2, replaced: RING, asleep: RING };
  var WORDS = { you: "waits for you", stuck: "stuck", work: "at work", waits: "waits", done: "done", replaced: "replaced", asleep: "asleep" };
  var MOST_PRESSING_FIRST = ["you", "stuck", "work", "waits", "done", "replaced", "asleep"];
  var IN_THE_SKY = [
    ["work", "at work", "at work"],
    ["stuck", "stuck", "stuck"],
    ["you", "waits for you", "wait for you"],
    ["waits", "waits", "wait"]
  ];
  var DEEDS = {
    again: { label: "Start it again", doing: "Starting it again…", done: "Started again." },
    pause: { label: "Pause", doing: "Asking Fleet to pause it…", done: "Fleet pauses it once it can. A message or Wake resumes it." },
    wake: { label: "Wake", doing: "Waking it…", done: "Awake." },
    session: { label: "Open its session", doing: "Opening a terminal…", done: "Its session opens in a terminal of yours. Ctrl+] leaves it, and the worker goes on." }
  };
  var FIND = "Find a Task";
  var FEW = 8;
  var HANDED_TO_VEGA = { label: "Start it again", doing: "Telling VEGA…", done: "VEGA looks at why, and starts a new worker if this one cannot go on." };
  var note = null;
  var unfolded = /* @__PURE__ */ new Set();
  var finder2 = null;
  function sought() {
    return finder2?.field.value.trim().toLowerCase() ?? "";
  }
  function isSought({ name: name4, title: title2, line: line3 }) {
    return [name4, title2, line3].some((words3) => words3.toLowerCase().includes(sought()));
  }
  function isStuck({ mark, aside: aside2 }) {
    return mark === "stuck" && !aside2;
  }
  function isInFront(worker) {
    return isStuck(worker) || ["you", "work", "waits"].includes(worker.mark);
  }
  function byPressure(one, other) {
    return MOST_PRESSING_FIRST.indexOf(one.mark) - MOST_PRESSING_FIRST.indexOf(other.mark);
  }
  function countInWords(workers) {
    const front = workers.filter(isInFront);
    const counts = IN_THE_SKY.flatMap(([mark, one, several]) => {
      const n = front.filter((worker) => worker.mark === mark).length;
      return n ? [`${n} ${n === 1 ? one : several}`] : [];
    });
    return counts.join(", ") || "none runs";
  }
  function needsStart(worker) {
    return isStuck(worker) && !worker.lead;
  }
  function markOf({ mark }) {
    return drawing(`glyph ${mark}`, SHAPES[mark]);
  }
  function stateOf({ mark, waits }) {
    return waits ? `waits for ${waits}` : WORDS[mark];
  }
  function tieOf({ leader }) {
    return leader && ` · follows ${leader}`;
  }
  function row(worker, crew, shell3) {
    const made = button("worker", () => look(worker.name, crew, shell3), markOf(worker), h("b", {}, worker.name), h("small", { class: worker.mark }, stateOf(worker), h("i", {}, tieOf(worker))), h("span", {}, worker.line));
    made.dataset.key = worker.name;
    return made;
  }
  function fold(key, words3, lines) {
    const made = h("details", { open: !!sought() || unfolded.has(key) }, h("summary", { "data-key": key }, words3), ...lines());
    if (!sought()) made.addEventListener("toggle", () => made.open ? unfolded.add(key) : unfolded.delete(key));
    return made;
  }
  function request(workers, crew, shell3) {
    const [first] = workers;
    const front = workers.filter(isInFront);
    const back = workers.filter((worker) => !isInFront(worker));
    const rows = (some) => some.map((worker) => row(worker, crew, shell3));
    return h(
      "div",
      { class: "request" },
      h("div", { class: "title" }, h("h3", {}, ...linked(first?.title ?? "")), h("span", { class: "marks" }, ...(front.length ? front : back).map(markOf))),
      ...rows(front),
      ...front.length && back.length ? [fold(`request ${first?.request}`, `${back.length} finished or asleep`, () => rows(back))] : rows(back)
    );
  }
  function byRequest(workers) {
    const requests = /* @__PURE__ */ new Map();
    for (const worker of workers) requests.set(worker.request, [...requests.get(worker.request) ?? [], worker]);
    return [...requests.values()];
  }
  function finderOf(shell3) {
    if (finder2) return finder2;
    const field2 = h("input", {
      name: "find",
      placeholder: FIND,
      "aria-label": FIND,
      autocomplete: "off",
      input: () => shell3.redraw(),
      keydown: (event) => {
        if (!(event instanceof KeyboardEvent) || event.key !== "Escape" || event.isComposing || !field2.value) return;
        event.stopPropagation();
        field2.value = "";
        shell3.redraw();
      }
    });
    const none = h("span", { class: "dim", role: "status" });
    finder2 = { field: field2, none, find: h("div", { class: "find" }, field2, none), rows: h("div", { class: "rows" }) };
    return finder2;
  }
  function list({ workers }, crew, shell3, none) {
    const requests = byRequest(workers.filter(isSought).sort(byPressure));
    const live = requests.filter((some) => some.some(isInFront));
    const rest = requests.filter((some) => !some.some(isInFront));
    const draw4 = (some) => some.map((one) => request(one, crew, shell3));
    none.textContent = requests.length || !sought() ? "" : "No Task is named so.";
    return [
      live.length ? h("div", {}, ...draw4(live)) : !sought() && h("div", {}, h("span", { class: "dim" }, "Nothing runs.")),
      rest.length > 0 && fold("rest", `${rest.length} ${rest.length === 1 ? "request" : "requests"} finished or asleep`, () => draw4(rest))
    ];
  }
  function drawList(state2, crew, shell3) {
    const place2 = part("crew");
    const { find, field: field2, none, rows } = finderOf(shell3);
    find.hidden = state2.workers.length <= FEW;
    if (find.hidden) field2.value = "";
    const isOpened = redraw(place2, "list", () => [h("div", { class: "head" }, h("b", {}, "Workers"), button("link", shell3.close, CLOSE)), find, rows]);
    return redraw(rows, [state2.workers, sought()], () => list(state2, crew, shell3, none)) || isOpened;
  }
  function look(worker, crew, shell3) {
    note = null;
    shell3.show({ what: "crew", worker });
    if (!worker && crew.worker) focusOn(crew.worker);
  }
  function keyOf2(place2) {
    return place2.dataset.key ?? place2.innerText;
  }
  function focusOn(key) {
    const places2 = part("crew").querySelectorAll("button, a, summary");
    const again = [...places2].find((one) => keyOf2(one) === key && one.checkVisibility()) ?? part("crew");
    again.focus({ preventScroll: true });
  }
  function deedsFor({ mark, paused, hasSession, handed }) {
    const rests = paused ? ["wake"] : hasSession && !["done", "stuck", "replaced"].includes(mark) ? ["pause"] : [];
    return [...mark !== "stuck" ? rests : handed ? [] : ["again"], ...hasSession ? ["session"] : []];
  }
  async function ask2(shell3, worker, action, doing, done, taken = () => {
  }) {
    if (note?.how === "doing") return;
    const mine = { worker, words: doing, how: "doing" };
    note = mine;
    shell3.redraw();
    const why = await act(action);
    if (!why) taken();
    if (note === mine) note = { worker, words: why || done, how: why ? "refused" : "done" };
    else if (why) shell3.tell(`${worker}: ${why}`);
    shell3.redraw();
  }
  function field({ name: name4 }, shell3) {
    const key = `crew/${name4}`;
    const tell4 = () => {
      const text2 = input.value.trim();
      if (!text2) return;
      const forget3 = () => {
        if (drafts.get(key)?.trim() === text2) drafts.delete(key);
      };
      void ask2(shell3, name4, { op: "tell", task: name4, text: text2 }, "Sending…", `Sent to this worker: ${text2}`, forget3);
    };
    const input = h("input", {
      name: key,
      placeholder: "Ask or tell this worker something",
      "aria-label": "Ask or tell this worker something",
      autocomplete: "off",
      input: () => void drafts.set(key, input.value),
      keydown: (event) => {
        if (!(event instanceof KeyboardEvent) || event.key !== "Enter" || event.isComposing) return;
        event.preventDefault();
        tell4();
      }
    });
    input.value = drafts.get(key) ?? "";
    return input;
  }
  function linksOf(worker, { plans, artifacts, finished: finished2 }, shell3) {
    const plan = plans.find(({ task, artifact }) => task === worker.name && artifact);
    const pages = artifacts.filter(({ task, id }) => task === worker.name && id !== plan?.artifact);
    const result = finished2.find(({ tasks }) => tasks.includes(worker.name));
    return [
      plan && button("link", () => shell3.show({ what: "plan", key: plan.key }), "The plan"),
      ...pages.map((page) => pageButton("link", page, page.title, shell3)),
      worker.change && outside("link", worker.change, "Its change"),
      result && button("link", () => shell3.show({ what: "thing", request: result.request }), "The result")
    ].filter(Boolean);
  }
  function fact(title2, words3) {
    return !!words3 && h("div", {}, h("dt", {}, title2), h("dd", {}, ...linked(words3)));
  }
  function sheet(worker, state2, crew, shell3) {
    const { name: name4, order: order2, additions } = worker;
    const more = additions ? `and ${additions} ${additions === 1 ? "addition" : "additions"}` : "";
    const links = linksOf(worker, state2, shell3);
    const acts = deedsFor(worker).map((deed) => {
      const { label, doing: now2, done } = worker.broken && deed === "again" ? HANDED_TO_VEGA : DEEDS[deed];
      const made = button(deed === "again" ? "first" : "", () => void ask2(shell3, name4, { op: "worker", task: name4, deed }, now2, done), label);
      made.setAttribute("aria-disabled", String(note?.how === "doing"));
      return made;
    });
    return [
      h("div", { class: "head" }, h("b", {}, markOf(worker), " ", ...linked(worker.line)), button("link", shell3.close, CLOSE)),
      button("link", () => look(null, crew, shell3), "‹ Workers"),
      h("div", { class: "about" }, ...linked([name4, stateOf(worker), worker.title, worker.repository, worker.merges].filter(Boolean).join(" · "))),
      h(
        "dl",
        {},
        fact("The request", [order2, more].filter(Boolean).join("\n")),
        fact("Did last", worker.last === worker.line ? "" : worker.last),
        fact("Comes next", worker.next),
        links.length > 0 && h("div", {}, h("dt", {}, "Links"), h("dd", { class: "links" }, ...links))
      ),
      field(worker, shell3),
      note && h("p", { class: `note ${note.how}`, role: "status" }, ...linked(note.words)),
      acts.length > 0 && h("div", { class: "acts" }, ...acts)
    ];
  }
  function drawCrew(state2, crew, shell3) {
    const place2 = part("crew");
    place2.hidden = !crew;
    if (!crew) {
      note = null;
      unfolded.clear();
      if (finder2) finder2.field.value = "";
      if (finder2) redraw(finder2.rows, null, () => []);
      return void redraw(place2, null, () => []);
    }
    const worker = state2.workers.find(({ name: name4 }) => name4 === crew.worker);
    const held2 = document.activeElement;
    const key = held2 instanceof HTMLElement && place2 !== held2 && place2.contains(held2) ? keyOf2(held2) : "";
    const drawn3 = worker ? redraw(place2, [worker, note, state2.plans, state2.artifacts, state2.finished], () => sheet(worker, state2, crew, shell3)) : drawList(state2, crew, shell3);
    if (drawn3 && key) focusOn(key);
  }

  // src/calls.ts
  var LONG_LINE = 140;
  var SHORT_WORDS = 60;
  var FEW_LINES = 3;
  var MOST_NAMED = 3;
  var NAMES_THAT_FIT = 75;
  var CHANGING = "The worker is changing this question. The new text comes in a moment.";
  var LETTERS = "ABCDEFGHILMNPQRTUVWXYZ";
  var steps = /* @__PURE__ */ new Map();
  var given2 = /* @__PURE__ */ new Map();
  var opened = "";
  var plain = { version: "", task: "", words: "", since: null, context: "", code: "", choices: [], reason: "", note: "", isClosed: false, go: null, own: null, ask: null, asked: [], links: [] };
  function lettersOf2(keys) {
    const isLetter2 = (key) => key.length === 1 && LETTERS.includes(key);
    const free = [...LETTERS].filter((letter) => !keys.includes(letter));
    return keys.map((key) => isLetter2(key) ? key : free.shift() ?? "");
  }
  function headline(text2, long = LONG_LINE) {
    const [first = "", ...more] = text2.trim().split("\n");
    const end = first.length > long ? first.search(/[.?!]\s/) + 1 : 0;
    const question4 = end > 0 ? first.slice(0, end) : first;
    return [question4, [first.slice(question4.length), ...more].join("\n").trim()];
  }
  function quoted2(text2) {
    const signs = [...text2];
    return `“${signs.length > SHORT_WORDS ? `${signs.slice(0, SHORT_WORDS - 1).join("")}…` : text2}”`;
  }
  function stepping(key, at2, total, isAnswered, table) {
    const go = (to) => () => {
      steps.set(key, to);
      table.redraw();
    };
    return [
      ...at2 > 0 ? [{ label: "Back", act: go(at2 - 1) }] : [],
      ...isAnswered && at2 < total - 1 ? [{ label: "Next", act: go(at2 + 1) }] : []
    ];
  }
  function behind(state2, task, change, shown3, table) {
    const other = state2.artifacts.findLast((artifact) => artifact.task === task && artifact.id !== shown3);
    return [
      ...change ? [{ label: "Its change", href: change }] : [],
      ...other ? [{ label: "Its page", act: () => table.show({ what: "artifact", task, id: other.id }) }] : []
    ];
  }
  function ofWorker(one) {
    const worker = one.repository ? `${one.task} · ${one.repository}` : one.task;
    return { key: one.key, holds: one.holds, isVega: false, from: one.request, worker, task: one.task, words: one.words ?? "", since: one.since ?? null };
  }
  function wholePlan(state2, plan, table) {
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
        act: () => table.show({ what: "plan", key: plan.key })
      },
      links: behind(state2, plan.task, plan.change, plan.artifact, table)
    };
  }
  function approval(state2, plan, item, table) {
    const about = { plan: plan.key, version: plan.version, item: item.id };
    const settle3 = (action, said2) => table.take(plan.key, plan.request, said2, [action]);
    const own = ownWordsOf(plan, item);
    const choice2 = { then: "", recommended: false };
    const [approve] = item.options;
    const toRead = wholePlan(state2, plan, table);
    const card = { ...toRead, context: item.question, go: toRead.go && { ...toRead.go, then: "" } };
    if (plan.changing) return { ...card, note: CHANGING };
    return {
      ...card,
      choices: [
        ...approve ? [{ ...choice2, key: "A", label: approve.label, on: pickOf(plan, item) === approve.key, take: () => settle3({ op: "pick", ...about, key: approve.key }, quoted2(approve.label)) }] : [],
        { ...choice2, key: "B", label: "Revise", on: own !== void 0, writes: true, take: () => table.write(plan.key) }
      ],
      note: whole(plan) ? `Your answer: ${answerInWords(plan, item)}. It is not sent yet.` : "",
      own: { draft: `${plan.key}/${item.id}`, hint: WHAT_TO_CHANGE, take: (text2) => settle3({ op: "own", ...about, text: text2 }, quoted2(text2)) }
    };
  }
  function kindOf(plan, item) {
    if (/^gate-merge\b/.test(plan.question)) return ["merge", "asks for your go to merge"];
    if (/\(delete\)/i.test(item.question)) return ["permission", "asks to delete"];
    if (/\(permissions?\)/i.test(item.question)) return ["permission", "asks for a permission"];
    return ["question", "asks"];
  }
  function smallQuestion(state2, plan, table) {
    const open5 = plan.items.findIndex((item2) => answer(plan, item2) === null);
    const at2 = Math.min(steps.get(plan.key) ?? (open5 < 0 ? Infinity : open5), plan.items.length - 1);
    const item = plan.items[at2];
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
    const settle3 = (action, said3) => {
      steps.delete(plan.key);
      if (isLast && unasked() < 0) return table.take(plan.key, plan.request, said3, [action]);
      void act(action).then((why) => {
        if (why && action.op === "own") drafts.set(draft, action.text);
        if (isLast && !why && unasked() >= 0) return goToTheQuestion();
        table.tell(why);
        table.redraw();
      });
    };
    const [kind, asks2] = kindOf(plan, item);
    const [question4, rest] = headline(item.question);
    const total = plan.items.length;
    const letters = lettersOf2(item.options.map((option2) => option2.key));
    const picked = item.options.findIndex((option2) => option2.key === pickOf(plan, item) && ownWordsOf(plan, item) === void 0);
    const said2 = picked < 0 ? answerInWords(plan, item) : `${letters[picked]} · ${item.options[picked]?.label}`;
    const send2 = { op: "send", plan: plan.key, version: plan.version, answers: answers(plan) };
    const advised = (key) => key === item.recommend;
    return {
      ...plain,
      ...ofWorker(plan),
      version: plan.version,
      kind,
      asks: total > 1 ? `${asks2}, ${at2 + 1} of ${total}` : asks2,
      question: question4,
      context: [rest, plan.intro].filter(Boolean).join("\n\n"),
      choices: item.options.map((option2, n) => ({
        key: letters[n] ?? "",
        label: option2.label,
        then: option2.then ?? "",
        recommended: advised(option2.key),
        on: pickOf(plan, item) === option2.key && ownWordsOf(plan, item) === void 0,
        take: () => settle3({ op: "pick", ...about, key: option2.key }, quoted2(option2.label))
      })).toSorted((a, b) => Number(b.recommended) - Number(a.recommended)),
      reason: item.recommend && item.reason ? `Why ${letters[item.options.findIndex((option2) => advised(option2.key))] ?? item.recommend}: ${item.reason}` : "",
      note: plan.changing ? CHANGING : said2 && `Your answer: ${said2}. It is not sent yet.`,
      isClosed: plan.changing,
      go: whole(plan) ? { label: total > 1 ? "Send the answers" : "Send the answer", then: "", act: () => unasked() < 0 ? table.take(plan.key, plan.request, quoted2(said2), [send2]) : goToTheQuestion() } : null,
      own: { draft, hint: `Your answer${THEN_ENTER}`, take: (text2) => settle3({ op: "own", ...about, text: text2 }, quoted2(text2)) },
      ask: plan.changing ? null : { draft, send: (text2) => act({ op: "query", ...about, text: text2 }) },
      asked: plan.asked,
      links: [...stepping(plan.key, at2, total, !!said2, table), ...behind(state2, plan.task, plan.change, "", table)]
    };
  }
  function permission(ask3, table) {
    const choice2 = (key, label, then, verdict) => ({
      key,
      label,
      then,
      recommended: false,
      on: false,
      take: () => table.take(ask3.id, "VEGA", quoted2(label), [{ op: "decide", id: ask3.id, verdict }])
    });
    return {
      ...plain,
      key: ask3.id,
      kind: "permission",
      holds: Infinity,
      isVega: true,
      from: "VEGA",
      worker: "",
      asks: "asks for a permission",
      question: `May VEGA use ${ask3.tool}?`,
      code: ask3.detail,
      choices: [
        choice2("A", "Allow it once", "", "once"),
        ...ask3.always ? [choice2("B", ask3.always, "the agent keeps this rule", "always")] : [],
        choice2(ask3.always ? "C" : "B", "Deny", "VEGA is told no and goes on", "deny")
      ]
    };
  }
  function isReady({ picked, typed }) {
    return picked.length > 0 || typed !== "";
  }
  function agentQuestion(request2, table) {
    const all = given2.get(request2.id) ?? request2.asks.map(() => ({ picked: [], typed: "" }));
    given2.set(request2.id, all);
    const open5 = all.findIndex((one) => !isReady(one));
    const total = request2.asks.length;
    const at2 = Math.min(steps.get(request2.id) ?? (open5 < 0 ? total - 1 : open5), total - 1);
    const ask3 = request2.asks[at2];
    const mine = all[at2];
    if (!ask3 || !mine) return null;
    const finish2 = (said2) => {
      if (!isReady(mine)) return table.tell("Pick at least one, or write your own.");
      steps.delete(request2.id);
      if (!all.every(isReady)) return table.redraw();
      steps.set(request2.id, at2);
      table.take(request2.id, "VEGA", said2, [{ op: "answer", id: request2.id, answers: all.map((one) => ({ ...one })) }]);
    };
    const pick = (label, name4) => () => {
      if (!ask3.several) {
        Object.assign(mine, { picked: [label], typed: "" });
        return finish2(quoted2(name4));
      }
      steps.set(request2.id, at2);
      mine.picked = mine.picked.includes(label) ? mine.picked.filter((one) => one !== label) : [...mine.picked, label];
      table.redraw();
    };
    const names = () => ask3.options.filter((option2) => mine.picked.includes(option2.label)).map((option2) => option2.name);
    const [question4, context] = headline(ask3.question);
    return {
      ...plain,
      key: request2.id,
      kind: "question",
      holds: Infinity,
      isVega: true,
      from: "VEGA",
      worker: "",
      asks: total > 1 ? `asks, ${at2 + 1} of ${total}` : "asks",
      question: question4,
      context,
      choices: ask3.options.map((option2, n) => ({
        key: LETTERS[n] ?? "",
        label: option2.name,
        then: option2.description,
        recommended: option2.recommended,
        on: mine.picked.includes(option2.label),
        take: pick(option2.label, option2.name)
      })).toSorted((a, b) => Number(b.recommended) - Number(a.recommended)),
      go: ask3.several ? { label: "Answer", then: "pick one or more", act: () => finish2(quoted2(names().join(", "))) } : null,
      own: {
        draft: `${request2.id}/${at2}`,
        hint: `Your answer${THEN_ENTER}`,
        take: (text2) => {
          mine.typed = text2;
          if (!ask3.several) mine.picked = [];
          finish2(quoted2([...names(), text2].join(", ")));
        }
      },
      links: [
        ...stepping(request2.id, at2, total, isReady(mine), table),
        { label: "Do not answer", act: () => table.take(request2.id, "VEGA", "with no answer", [{ op: "answer", id: request2.id, answers: null }]) }
      ]
    };
  }
  function stuck(state2, ended, table) {
    const about = ended.trust ? ended.trust.isGiven ? `${ended.task} waits for its start: its agent trusts ${ended.trust.name} now.` : `${ended.task} waits: ${ended.trust.agent} asks whether to trust ${ended.trust.folders.join(" and ") || ended.trust.name}.` : ended.outcome === "broken" ? `Fleet has a problem with the session of ${ended.task}.` : `${ended.task} ended as ${ended.outcome}.`;
    const aside2 = { op: "aside", ended: ended.key };
    const tellVega = (said2, text2) => table.take(ended.key, ended.request, said2, [aside2, { op: "say", text: `${about} ${text2}` }]);
    const [question4, context] = headline(ended.summary || "It gave no reason.", 0);
    return {
      ...plain,
      ...ofWorker(ended),
      kind: "stuck",
      asks: ended.outcome === "failed" ? "has failed" : "is stuck",
      question: question4,
      context,
      choices: [
        {
          key: "A",
          label: "Ask VEGA what to do",
          then: "VEGA reads why and suggests a next step",
          recommended: false,
          on: false,
          take: () => tellVega("“Ask VEGA what to do”", "Look at why and tell me what you suggest.")
        },
        {
          key: "B",
          label: "Set it aside",
          then: "it leaves the deck; Fleet keeps the Task",
          recommended: false,
          on: false,
          take: () => table.take(ended.key, ended.request, "“Set it aside”", [aside2])
        }
      ],
      own: { draft: ended.key, hint: `Tell VEGA what to do with it${THEN_ENTER}`, take: (text2) => tellVega(quoted2(text2), text2) },
      links: behind(state2, ended.task, ended.change, "", table)
    };
  }
  function trusting(state2, ended, asked5, table) {
    const now2 = (action) => () => void act(action).then(table.tell);
    const choice2 = { recommended: false, on: false };
    const card = stuck(state2, ended, table);
    const choices = [
      ...asked5.isGiven ? [{ ...choice2, label: "Start it", then: "", take: now2({ op: "trust", task: ended.task, grant: "" }) }] : [],
      ...asked5.grant ? [{ ...choice2, label: "Trust it", then: "The worker goes on.", take: now2({ op: "trust", task: ended.task, grant: asked5.grant }) }] : [],
      ...asked5.hasSession ? [{ ...choice2, label: "Open its session", then: "You answer there.", take: now2({ op: "worker", task: ended.task, deed: "session" }) }] : [],
      ...card.choices
    ];
    const numbered = choices.map((one, at2) => ({ ...one, key: LETTERS[at2] }));
    if (asked5.isGiven) return { ...card, kind: "question", asks: "waits for you to start it", question: `Its agent trusts ${asked5.name} now.`, context: "", choices: numbered };
    const [named2, their] = asked5.folders.length > 1 ? [`these ${asked5.folders.length} folders`, "their"] : [asked5.name, "its"];
    return {
      ...card,
      kind: "trust",
      asks: "waits for you to trust its folder",
      question: asked5.grant ? `Trust ${named2}?` : `${asked5.agent} asks whether to trust ${named2}.`,
      context: `${asked5.grant ? asked5.agent : "It"} then reads ${their} settings and can run ${their} code without asking.`,
      code: [...asked5.folders, asked5.grant ? `Trust it saves this for good in ${asked5.settings}` : ""].filter(Boolean).join("\n"),
      choices: numbered
    };
  }
  function down(state2, table) {
    return {
      ...plain,
      key: "down",
      kind: "stuck",
      holds: Infinity,
      isVega: true,
      from: "VEGA",
      worker: "",
      asks: "has stopped",
      question: `The agent, ${state2.name}, does not run.`,
      context: "Your workers are untouched.",
      go: { label: "Start it again", then: "", act: () => void act({ op: "start" }).then(table.tell) }
    };
  }
  function signedOut(state2, signing, table) {
    const press2 = (op) => () => void act({ op }).then(table.tell);
    const card = { ...down(state2, table), asks: state2.refusal ? "cannot start" : "is signed out", go: null };
    const isDone = { label: "I have signed in", act: press2("start") };
    const notices = "VEGA notices when you are done.";
    if (signing === "browser") {
      const links = [{ label: "No browser opened, or it shows a code", act: press2("terminal") }, isDone];
      return { ...card, question: "Finish in your browser.", context: notices, links };
    }
    if (signing === "terminal") {
      const links = [{ label: "Start again", act: press2("signin") }, isDone];
      return { ...card, question: "Finish in the terminal window.", context: notices, code: "claude auth login", links };
    }
    return {
      ...card,
      question: state2.refusal ? "Claude Code refuses this sign-in." : "Sign in to Claude Code again.",
      context: [signing === "failed" && "The sign-in did not finish.", state2.refusal].filter(Boolean).join(" ") || "VEGA does not see your login.",
      go: { label: "Open the sign-in", then: "", act: press2("signin") },
      links: [{ label: "In a terminal", act: press2("terminal") }, isDone]
    };
  }
  function ofPlan(state2, plan, table) {
    const [item] = plan.items;
    if (plan.approves && item) return approval(state2, plan, item, table);
    return isReview(plan) ? wholePlan(state2, plan, table) : smallQuestion(state2, plan, table);
  }
  function whoGoes(workers) {
    const names = `${workers.slice(0, -1).join(", ")} and ${workers.at(-1)}`;
    return workers.length <= MOST_NAMED && names.length <= NAMES_THAT_FIT ? names : `${workers.length} finished workers`;
  }
  function removal({ version, workers, lines }, table) {
    const [one, ...others2] = workers;
    const isOne = !others2.length;
    const more = opened === version ? 0 : Math.max(0, lines.length - FEW_LINES);
    const settle3 = (label, remove) => () => table.take("removal", "VEGA", quoted2(label), [{ op: "removal", version, remove }]);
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
        { key: "A", label: `Keep ${them}`, then: "VEGA asks again only when something changes.", recommended: true, on: false, take: settle3(`Keep ${them}`, false) },
        { key: "B", label: `Remove ${them}`, then: "Files that git ignores are gone for good. Fleet keeps the other files for a while, and the branch stays.", recommended: false, on: false, take: settle3(`Remove ${them}`, true) }
      ],
      links: more ? [{ label: `and ${more} more ${more === 1 ? "line" : "lines"}`, act: showAll }] : []
    };
  }
  function callsOf(state2, table) {
    const ofVega = state2.requests.map((ask3) => ask3.kind === "permission" ? permission(ask3, table) : agentQuestion(ask3, table));
    const ofPlans = state2.plans.filter((plan) => !plan.sending).map((plan) => ofPlan(state2, plan, table));
    const ofWorkers = [...ofPlans, ...state2.ended.map((ended) => ended.trust ? trusting(state2, ended, ended.trust, table) : stuck(state2, ended, table))].filter((call) => call !== null);
    return [
      ...state2.agent === "down" ? [state2.signing ? signedOut(state2, state2.signing, table) : down(state2, table)] : [],
      ...ofVega.filter((call) => call !== null),
      ...ofWorkers.sort((a, b) => b.holds - a.holds),
      ...state2.removals ? [removal(state2.removals, table)] : []
    ];
  }

  // src/motion.ts
  var EASE = "cubic-bezier(.2, .8, .2, 1)";
  var MOTIONS = {
    rise: [[{ offset: 0, transform: "translateY(14px) scale(.96)", opacity: 0.4 }], 260, EASE],
    arrive: [
      [
        { offset: 0, transform: "translateY(40px) scale(.94)", opacity: 0, boxShadow: "0 0 0 0 var(--glow)" },
        { offset: 0.6, boxShadow: "0 0 60px 6px var(--glow)" }
      ],
      500,
      EASE
    ],
    beat: [[{ offset: 0, transform: "none" }, { offset: 0.4, transform: "scale(1.35)", color: "var(--amber)" }], 500, EASE],
    return: [[{ offset: 0, transform: "scale(.05)", opacity: 0 }], 340, EASE],
    flare: [[{ offset: 0.3, scale: 1.7, filter: "drop-shadow(0 0 9px currentColor)" }], 600, "ease-out"],
    alarm: [[1, 3, 5].map((sixth) => ({ offset: sixth / 6, scale: 1.9 })).flatMap((high, beat) => beat ? [{ offset: beat / 3, scale: 1 }, high] : [high]), 1350, "ease-in-out"],
    land: [[{ offset: 0, transform: "translateY(-22px)", opacity: 0 }, { offset: 0.7, transform: "translateY(2px)", opacity: 1 }], 550, EASE],
    lit: [[{ offset: 0, boxShadow: "0 0 0 2px var(--amber), 0 0 22px var(--glow)" }, { offset: 0.4, boxShadow: "0 0 0 2px var(--amber), 0 0 22px var(--glow)" }], 1400, "ease-out"]
  };
  var WHOLE_FLIGHT = 460;
  var SHORTEST_FLIGHT = 160;
  var FLIGHT = { id: "flight", duration: WHOLE_FLIGHT, easing: "cubic-bezier(.5, 0, .6, 1)" };
  var inTheAir = /* @__PURE__ */ new Map();
  function isStill2() {
    return document.body.dataset.look === "calm" || matchMedia("(prefers-reduced-motion: reduce)").matches;
  }
  function centreOf(element) {
    const { left: left2, top: top2, width, height } = element.getBoundingClientRect();
    return { x: left2 + width / 2, y: top2 + height / 2 };
  }
  function play(element, name4) {
    if (isStill2()) return;
    const [frames2, duration, easing] = MOTIONS[name4];
    element.animate(frames2.map((frame2) => ({ ...frame2, easing })), { id: name4, duration });
  }
  function ghostOf(card) {
    const { left: left2, top: top2, width, height } = card.getBoundingClientRect();
    const ghost = card.cloneNode(true);
    ghost.className = "call flies";
    ghost.inert = true;
    ghost.setAttribute("aria-hidden", "true");
    Object.assign(ghost.style, { left: `${left2}px`, top: `${top2}px`, width: `${width}px`, height: `${height}px` });
    const [question4, flying] = [card, ghost].map((one) => one.querySelector("h2"));
    if (question4 && flying) flying.style.fontSize = getComputedStyle(question4).fontSize;
    document.body.append(ghost);
    ghost.scrollTop = card.scrollTop;
    return ghost;
  }
  function pulled(x, y) {
    return `translate(${x}px, ${Math.min(0, y)}px) rotate(${x / 45}deg)`;
  }
  function pull(card, x, y) {
    if (!isStill2()) card.style.transform = pulled(x, y);
  }
  function fallBack(card) {
    const { transform } = card.style;
    card.style.transform = "";
    if (transform && !isStill2()) card.animate([{ offset: 0, transform }], { id: "fall", duration: 200, easing: EASE });
  }
  function toss(card, x, y) {
    card.style.transform = "";
    if (isStill2()) return;
    const ghost = ghostOf(card);
    const frames2 = [{ transform: pulled(x, y) }, { transform: pulled(x * 3, y * 3), opacity: 0 }];
    ghost.animate(frames2, { id: "toss", duration: 240, easing: "ease-out" }).onfinish = () => ghost.remove();
  }
  function flyTo(target, card, key) {
    if (!isStill2()) fly(ghostOf(card), key, target);
  }
  function flyName(name4, from) {
    if (isStill2()) return;
    const { left: left2, top: top2 } = from.getBoundingClientRect();
    const ghost = h("div", { class: "name flies", "aria-hidden": "true" }, name4);
    Object.assign(ghost.style, { left: `${left2 + 10}px`, top: `${top2 + 6}px` });
    document.body.append(ghost);
    fly(ghost, `name ${name4}`, starOfVega);
  }
  function fly(ghost, key, target) {
    const from = centreOf(ghost);
    let end = target();
    const land2 = () => {
      inTheAir.delete(key);
      ghost.remove();
      play(end, "flare");
    };
    const wayTo2 = (to) => {
      const { x: x2, y: y2 } = centreOf(to);
      return [x2 - from.x, y2 - from.y];
    };
    const [x, y] = wayTo2(end);
    let flight = ghost.animate(
      [
        { transform: "none", opacity: 1 },
        { transform: `translate(${x * 0.25}px, ${y * 0.5 - 26}px) scale(.55) rotate(5deg)`, opacity: 0.9, offset: 0.45 },
        landing(x, y)
      ],
      FLIGHT
    );
    flight.onfinish = land2;
    const aim = () => {
      if (end === target()) return;
      end = target();
      const { transform, opacity } = getComputedStyle(ghost);
      const duration = Math.max(SHORTEST_FLIGHT, WHOLE_FLIGHT - Number(flight.currentTime));
      flight.cancel();
      flight = ghost.animate([{ transform, opacity }, landing(...wayTo2(end))], { ...FLIGHT, duration });
      flight.onfinish = land2;
    };
    const callOff2 = () => {
      flight.cancel();
      ghost.remove();
    };
    inTheAir.set(key, { aim, callOff: callOff2 });
  }
  function landing(x, y) {
    return { transform: `translate(${x}px, ${y}px) scale(.03)`, opacity: 0.2 };
  }
  function aimAnew() {
    for (const { aim } of inTheAir.values()) aim();
  }
  function callOff(key) {
    inTheAir.get(key)?.callOff();
    inTheAir.delete(key);
  }
  function growFrom(source, card) {
    const { left: left2, top: top2 } = card.getBoundingClientRect();
    const { x, y } = centreOf(source);
    card.style.transformOrigin = `${x - left2}px ${y - top2}px`;
    play(card, "return");
  }

  // src/constellations.ts
  var TARGET = 44;
  var ABOVE = 15;
  var NAME_TOP = 11;
  var NAME_BOTTOM = 29;
  var LETTER = 7.3;
  var GLYPH = 12;
  var CELL = 10;
  var EVEN = 190;
  var REACH = 120;
  var REACH_OF_EACH = 12;
  var CROSSES = 170;
  var TURNS_BACK = 400;
  var STEPS = [
    { gap: 30, widest: 170, even: 0.6 },
    { gap: 20, widest: 150, even: 0.6 },
    { gap: 12, widest: 132, even: 0.5 },
    { gap: 6, widest: 112, even: 0.3 },
    { gap: 3, widest: 96, even: 0 },
    { gap: 2, widest: 82, even: -0.3 }
  ];
  var CROWDED = { gap: 2, widest: 82, even: -0.3, isLoose: true };
  var TIGHTEST = STEPS.length - 1;
  var BARE = [44, 28, 16];
  var SMALL = BARE[1];
  var ORIGIN = { x: 0, y: 0 };
  var VEGA = { name: "", leader: "", x: 0, y: 0, width: 56, height: 56, above: 28, isNamed: false };
  var kept2 = /* @__PURE__ */ new Map();
  var keptStep = 0;
  var keptArea = { width: 0, height: 0 };
  function distance(one, other) {
    return Math.hypot(one.x - other.x, one.y - other.y);
  }
  function isInside({ x, y, width, height, above }, area2) {
    return Math.abs(x) + width / 2 <= area2.width / 2 && y - above >= -area2.height / 2 && y - above + height <= area2.height / 2;
  }
  function covers({ x, y, width, isNamed }, point) {
    const isOnName = isNamed && Math.abs(point.x - x) <= width / 2 && point.y >= y + NAME_TOP && point.y <= y + NAME_BOTTOM;
    return isOnName || Math.hypot(point.x - x, point.y - y) <= GLYPH;
  }
  function along([from, to], share) {
    return { x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share };
  }
  function passesBy([from, to], { x, y, width }) {
    const across = Math.max(GLYPH, width / 2);
    return Math.max(from.x, to.x) < x - across || Math.min(from.x, to.x) > x + across || Math.max(from.y, to.y) < y - GLYPH || Math.min(from.y, to.y) > y + NAME_BOTTOM;
  }
  function crosses(line3, star2) {
    if (passesBy(line3, star2)) return false;
    const pieces = Math.ceil(distance(...line3) / 6);
    for (let at2 = 1; at2 < pieces; at2 += 1) if (covers(star2, along(line3, at2 / pieces))) return true;
    return false;
  }
  function outside2(from, to) {
    const whole2 = distance(from, to) || 1;
    let far = 0;
    for (let at2 = 0; at2 < whole2 / 2; at2 += 1) if (covers(from, along([from, to], at2 / whole2))) far = at2 + 1;
    return along([from, to], far / whole2);
  }
  function unnamed(star2) {
    return { ...star2, isNamed: false };
  }
  function headingOf(word) {
    let seed = 7;
    for (const letter of word) seed = (seed * 31 + letter.charCodeAt(0)) % 2147483647;
    return seed % 360 / 180 * Math.PI;
  }
  function boxOf({ name: name4, leader }, width, isNamed) {
    const size = isNamed ? { width: Math.min(width, Math.max(TARGET, Math.ceil(name4.length * LETTER) + 4)), height: TARGET, above: ABOVE } : { width, height: width, above: width / 2 };
    return { name: name4, leader, x: 0, y: 0, isNamed, ...size };
  }
  function pullOf(member, members, placed, area2, { even, isLoose }) {
    const leader = placed.get(member.leader);
    if (leader) {
      const far = distance(leader, ORIGIN);
      const reach = isLoose ? Infinity : REACH + REACH_OF_EACH * members.filter(({ leader: leader2 }) => leader2 === member.leader).length;
      return (at2) => {
        const away = distance(at2, leader);
        return away > reach ? Infinity : away + (distance(at2, ORIGIN) > far ? 0 : TURNS_BACK);
      };
    }
    const first = members.find(({ name: name4, request: request2 }) => request2 === member.request && name4 !== member.name && placed.has(name4));
    const mate = first && placed.get(first.name);
    if (mate) return (at2) => distance(at2, mate);
    const want = members.some(({ leader: leader2 }) => leader2 === member.name) ? 0.42 : 0.6;
    const heading = headingOf(member.request);
    const others2 = [...placed.values()];
    return (at2) => {
      const [across, down2] = [at2.x / (area2.width / 2), at2.y / (area2.height / 2)];
      const turn = Math.abs(Math.atan2(down2, across) - heading) % (2 * Math.PI);
      const near = Math.min(EVEN, ...others2.map((other) => distance(at2, other)));
      return Math.abs(Math.hypot(across, down2) - want) * 200 - near * even + Math.min(turn, 2 * Math.PI - turn) * 10;
    };
  }
  function freeCells(box2, others2, area2, gap) {
    const [columns, rows] = [Math.floor((area2.width - box2.width) / 2 / CELL), Math.floor((area2.height - box2.height) / 2 / CELL)];
    const middle = box2.above - box2.height / 2;
    const wide = 2 * columns + 1;
    const taken = new Uint8Array(Math.max(0, wide * (2 * rows + 1)));
    for (const other of others2) {
      const across = (box2.width + other.width) / 2 + gap;
      const down2 = (box2.height + other.height) / 2 + gap;
      const y = other.y - other.above + other.height / 2;
      const [left2, right] = [Math.max(-columns, Math.floor((other.x - across) / CELL) + 1), Math.min(columns, Math.ceil((other.x + across) / CELL) - 1)];
      const [top2, bottom] = [Math.max(-rows, Math.floor((y - down2) / CELL) + 1), Math.min(rows, Math.ceil((y + down2) / CELL) - 1)];
      for (let row3 = top2; row3 <= bottom && left2 <= right; row3 += 1) taken.fill(1, (row3 + rows) * wide + left2 + columns, (row3 + rows) * wide + right + columns + 1);
    }
    const free = [];
    taken.forEach((isTaken, at2) => isTaken || free.push({ x: (at2 % wide - columns) * CELL, y: (Math.floor(at2 / wide) - rows) * CELL + middle }));
    return free;
  }
  function spotFor(member, box2, members, placed, area2, step2) {
    const pull2 = pullOf(member, members, placed, area2, step2);
    const others2 = [...placed.values()];
    const from = placed.get(member.leader) ?? ORIGIN;
    const lines = others2.map((star2) => [placed.get(star2.leader) ?? ORIGIN, star2]);
    let best = null;
    let least = Infinity;
    for (const at2 of freeCells(box2, [VEGA, ...others2], area2, step2.gap)) {
      let cost = pull2(at2);
      if (cost >= least) continue;
      const star2 = { ...box2, ...at2 };
      const line3 = [from, star2];
      for (const other of others2) if (other.name !== member.leader && crosses(line3, other)) cost += CROSSES;
      for (const one of lines) if (cost < least && crosses(one, star2)) cost += CROSSES;
      if (cost < least) [best, least] = [star2, cost];
    }
    return best;
  }
  function inOrder(members) {
    const followers = (of) => members.filter(({ leader }) => leader === of).flatMap((one) => [one, ...followers(one.name)]);
    const trees = members.filter(({ leader }) => !leader).map((root) => [root, ...followers(root.name)]);
    const sizeOf = (request2) => trees.filter(([root]) => root.request === request2).flat().length;
    const at2 = (request2) => trees.findIndex(([root]) => root.request === request2);
    return trees.toSorted(([{ request: one }], [{ request: other }]) => sizeOf(other) - sizeOf(one) || at2(one) - at2(other)).flat();
  }
  function stays(member, star2, placed, area2) {
    if (!star2 || !isInside(star2, area2) || member.isFirst && !star2.isNamed) return false;
    return !member.leader || star2.leader === member.leader && placed.has(member.leader);
  }
  function attempt(members, area2, step2, before, named2, bare) {
    const boxes = new Map(members.map((member) => [member.name, boxOf(member, named2.has(member.name) ? step2.widest : bare, named2.has(member.name))]));
    const filled = [VEGA, ...boxes.values()].reduce((sum, { width, height }) => sum + (width + step2.gap) * (height + step2.gap), 0);
    if (filled > area2.width * area2.height) return null;
    const placed = /* @__PURE__ */ new Map();
    const order2 = inOrder(members);
    for (const member of order2) {
      const star2 = before.get(member.name);
      if (star2 && stays(member, star2, placed, area2)) placed.set(member.name, { ...star2, leader: member.leader });
    }
    for (const member of order2) {
      if (placed.has(member.name)) continue;
      const spot = spotFor(member, boxes.get(member.name), members, placed, area2, step2);
      if (!spot) return null;
      placed.set(member.name, spot);
    }
    return placed;
  }
  function crowded(members, area2) {
    const first = members.filter(({ isFirst }) => isFirst);
    const order2 = [...first, ...members.filter(({ isFirst }) => !isFirst)].map(({ name: name4 }) => name4);
    const withNames = (many, bare) => attempt(members, area2, CROWDED, /* @__PURE__ */ new Map(), new Set(order2.slice(0, many)), bare);
    let best = null;
    let most = -1;
    for (const bare of BARE) {
      let [low, high] = [0, members.length + 1];
      while (low < high) {
        const many = Math.floor((low + high) / 2);
        const placed = withNames(many, bare);
        if (!placed) high = many;
        else {
          if (many > most) [best, most] = [placed, many];
          low = many + 1;
        }
      }
      if (best && most >= first.length) break;
    }
    return best ?? new Map(members.map((member) => [member.name, boxOf(member, BARE.at(-1), false)]));
  }
  function namesIn(placed) {
    return [...placed.values()].filter(({ isNamed }) => isNamed).length;
  }
  function place(members, area2) {
    const everyone = new Set(members.map(({ name: name4 }) => name4));
    const fresh = (step2) => attempt(members, area2, STEPS[step2], /* @__PURE__ */ new Map(), everyone, TARGET);
    const hasMoreRoom = area2.width * area2.height > keptArea.width * keptArea.height || [...kept2.keys()].some((name4) => !everyone.has(name4));
    const isCrowded = keptStep > TIGHTEST;
    for (let step2 = 0; hasMoreRoom && step2 < keptStep - (isCrowded ? 0 : 1); step2 += 1) {
      const looser = fresh(step2);
      if (looser) return settle2(looser, step2, area2);
    }
    const named2 = isCrowded ? new Set(members.filter(({ isFirst }) => isFirst).map(({ name: name4 }) => name4)) : everyone;
    const same2 = kept2.size > 0 && attempt(members, area2, STEPS[keptStep] ?? CROWDED, kept2, named2, SMALL);
    const anew = same2 && isCrowded && hasMoreRoom ? crowded(members, area2) : null;
    if (same2) return settle2(anew && namesIn(anew) > namesIn(same2) ? anew : same2, keptStep, area2);
    for (let step2 = kept2.size ? keptStep : 0; step2 <= TIGHTEST; step2 += 1) {
      const tighter = fresh(step2);
      if (tighter) return settle2(tighter, step2, area2);
    }
    return settle2(crowded(members, area2), TIGHTEST + 1, area2);
  }
  function layAnew() {
    settle2(/* @__PURE__ */ new Map(), 0, { width: 0, height: 0 });
  }
  function settle2(placed, step2, area2) {
    [kept2, keptStep, keptArea] = [placed, step2, area2];
    return placed;
  }
  function figureOf(stars2, placed) {
    const [root] = stars2;
    const centre = { x: stars2.reduce((sum, { x }) => sum + x, 0) / stars2.length, y: stars2.reduce((sum, { y }) => sum + y, 0) / stars2.length };
    const lines = stars2.slice(1).map((star2) => {
      const leader = placed.get(star2.leader);
      return { of: star2.name, lead: leader.name, ends: [outside2(leader, star2), outside2(star2, leader)], bare: [outside2(unnamed(leader), star2), outside2(unnamed(star2), leader)] };
    });
    const atVega = along([ORIGIN, root], Math.min(1, 34 / (distance(ORIGIN, root) || 1)));
    return {
      centre,
      glow: Math.max(26, ...stars2.map((star2) => distance(star2, centre))) + 34,
      leash: { of: root.name, lead: "", ends: [atVega, outside2(root, ORIGIN)], bare: [atVega, outside2(unnamed(root), ORIGIN)] },
      lines,
      stars: stars2
    };
  }
  function figuresOf(members, area2) {
    const placed = place(members, area2);
    const treeOf = (name4) => [placed.get(name4), ...members.filter(({ leader }) => leader === name4).flatMap((one) => treeOf(one.name))];
    return members.filter(({ leader }) => !leader).map(({ name: name4 }) => figureOf(treeOf(name4), placed));
  }

  // src/corner.ts
  var WIDE = 76;
  var HIGH = 46;
  var TARGET2 = 24;
  var SMALLEST_TARGET = 12;
  var loud = /* @__PURE__ */ new Map();
  function inSmall({ x, y }, { width, height }) {
    return { x: x * WIDE / width, y: y * HIGH / height };
  }
  function dot({ x, y }, mark) {
    return svg("circle", { class: mark, cx: x.toFixed(1), cy: y.toFixed(1), r: mark === "work" ? 1 : 0.75, opacity: mark === "asleep" ? 0.6 : 1 });
  }
  function buttonOf(body) {
    const kept3 = loud.get(body.name);
    if (kept3?.mark === body.mark) return kept3.button;
    const button2 = h("button", { type: "button", tabindex: "-1", class: body.mark, click: body.open }, body.glyph());
    loud.set(body.name, { mark: body.mark, button: button2 });
    return button2;
  }
  function drawLoud(stars2, bodies, area2) {
    const places2 = stars2.map((star2) => ({ body: bodies.get(star2.name), ...inSmall(star2, area2) }));
    const buttons = places2.map(({ body, x, y }) => {
      const apart = places2.map((other) => other.body === body ? TARGET2 : Math.hypot(other.x - x, other.y - y));
      const button2 = buttonOf(body);
      button2.title = body.words;
      button2.setAttribute("aria-label", body.words);
      const target = Math.min(TARGET2, ...apart);
      button2.style.setProperty("--target", `${target.toFixed(1)}px`);
      button2.inert = target < SMALLEST_TARGET;
      button2.style.translate = `${x.toFixed(1)}px ${y.toFixed(1)}px`;
      return button2;
    });
    for (const name4 of loud.keys()) if (!places2.some(({ body }) => body.name === name4)) loud.delete(name4);
    const place2 = part("loud");
    if (buttons.some((button2, at2) => place2.children[at2] !== button2) || place2.children.length !== buttons.length) place2.replaceChildren(...buttons);
  }
  function drawCorner(figures2, bodies, area2) {
    const stars2 = figures2.flatMap((figure) => figure.stars);
    const isLoud = ({ name: name4 }) => ["you", "stuck"].includes(bodies.get(name4).mark);
    const lines = figures2.flatMap((figure) => figure.lines.map(({ ends: [from, to] }) => line([inSmall(from, area2), inSmall(to, area2)], {})));
    const quiet = stars2.filter((star2) => !isLoud(star2)).map((star2) => dot(inSmall(star2, area2), bodies.get(star2.name).mark));
    const core = drawing("core", STAR);
    for (const [name4, value] of Object.entries({ x: -8, y: -8, width: 16, height: 16 })) core.setAttribute(name4, String(value));
    part("workers").replaceChildren(svg("svg", { viewBox: `${-WIDE / 2} ${-HIGH / 2} ${WIDE} ${HIGH}`, "aria-hidden": "true" }, svg("g", {}, ...lines), ...quiet, core));
    drawLoud(stars2.filter(isLoud), bodies, area2);
  }
  function loudInCorner(name4) {
    return loud.get(name4)?.button;
  }

  // src/moments.ts
  var COMES_OUT = { id: "born", duration: 700, easing: "cubic-bezier(.2, .8, .2, 1)", fill: "backwards" };
  var DRAWS = { id: "drawn", duration: 500, easing: "ease-out", fill: "backwards" };
  var GLOWS = { id: "glows", pseudoElement: "::before", duration: 700, easing: "ease-in", fill: "backwards" };
  var LEAVES = { id: "drift", duration: 900, easing: "cubic-bezier(.5, 0, .8, .6)" };
  var AWAY = 70;
  function leaverOf(name4, request2, star2) {
    const glyph = star2.querySelector(".glyph");
    if (!glyph) return null;
    const { width, opacity, transform } = getComputedStyle(glyph);
    const picture3 = glyph.cloneNode(true);
    picture3.style.transform = transform;
    return { name: name4, request: request2, picture: picture3, size: parseFloat(width), light: Number(opacity), at: centreOf(glyph) };
  }
  function comeOut(star2, lines, delay) {
    const glyph = star2.querySelector(".glyph");
    if (isStill2() || !glyph) return;
    const [from, to] = [centreOf(starOfVega()), centreOf(glyph)];
    glyph.animate([{ transform: `translate(${from.x - to.x}px, ${from.y - to.y}px) scale(.2)`, opacity: 0 }, {}], { ...COMES_OUT, delay });
    star2.animate([{ opacity: 0 }, {}], { ...GLOWS, delay });
    for (const line3 of lines) line3.animate([{ opacity: 0 }, {}], { ...DRAWS, delay: delay + Number(COMES_OUT.duration) / 2 });
  }
  function leave({ picture: picture3, size, light: light2, at: at2 }, tile2) {
    if (isStill2()) return;
    const vega2 = centreOf(starOfVega());
    const far = Math.hypot(at2.x - vega2.x, at2.y - vega2.y) || 1;
    const end = tile2 ? centreOf(tile2) : { x: at2.x + (at2.x - vega2.x) / far * AWAY, y: at2.y + (at2.y - vega2.y) / far * AWAY };
    const ghost = h("div", { class: "leaves", "aria-hidden": "true" });
    Object.assign(ghost.style, { left: `${at2.x - size / 2}px`, top: `${at2.y - size / 2}px`, width: `${size}px`, height: `${size}px` });
    ghost.append(picture3);
    document.body.append(ghost);
    const last2 = { transform: `translate(${end.x - at2.x}px, ${end.y - at2.y}px) scale(.5)`, opacity: tile2 ? light2 * 0.7 : 0 };
    ghost.animate([{ transform: "none", opacity: light2 }, last2], LEAVES).onfinish = () => ghost.remove();
  }
  function clearTheAir() {
    document.querySelectorAll("body > .leaves").forEach((ghost) => ghost.remove());
  }

  // src/sessions.ts
  var GLOW = [["0", 1], [".55", 0.6], ["1", 0]];
  var CROWD = 25;
  var PRESSING = ["you", "stuck"];
  var SMALLEST = { width: 232, height: 135 };
  var sessions = /* @__PURE__ */ new Map();
  var sky = h("div", { id: "heavens", role: "group", "aria-label": "Workers" });
  var title = h("span", { id: "session-name", "aria-hidden": "true" });
  var disc = svg("svg", { class: "disc", "aria-hidden": "true" });
  var vega = button("vega", openAllFrom, drawing("core", STAR));
  sky.append(disc, vega);
  var stars = [];
  var leavers = [];
  var greeted = /* @__PURE__ */ new Set();
  var arranged = "";
  var isMeasured = false;
  var named = null;
  var lastReached = null;
  var wayBack = null;
  var area = { width: 580, height: 420 };
  var openAll = () => {
  };
  var figures = [];
  var drawn2 = /* @__PURE__ */ new Map();
  function hasSessions() {
    return sessions.size > 0;
  }
  function heavens() {
    return [sky, title];
  }
  function showsName(name4) {
    return !!sessions.get(name4)?.button.matches(".told, .you, .stuck");
  }
  function endsOf({ of, lead, ends, bare }) {
    return [(showsName(lead) ? ends : bare)[0], (showsName(of) ? ends : bare)[1]];
  }
  function drawFigures() {
    const brightest = 0.1 * Math.min(1, CROWD / Math.max(1, stars.length));
    const light2 = GLOW.map(([offset, share]) => svg("stop", { offset, "stop-opacity": (brightest * share).toFixed(3) }));
    const glow = svg("radialGradient", { id: "glow" }, ...light2);
    drawn2 = new Map(figures.flatMap(({ leash, lines }) => [leash, ...lines]).map((tie) => [tie, line(endsOf(tie), tie.lead ? { "data-of": tie.of } : { class: "leash", "data-of": tie.of })]));
    const art = figures.flatMap(({ centre, glow: glow2, leash, lines }) => [
      svg("circle", { cx: centre.x.toFixed(1), cy: centre.y.toFixed(1), r: glow2.toFixed(0), fill: "url(#glow)" }),
      ...[leash, ...lines].map((tie) => drawn2.get(tie))
    ]);
    disc.setAttribute("viewBox", `${-area.width / 2} ${-area.height / 2} ${area.width} ${area.height}`);
    disc.replaceChildren(svg("defs", {}, glow), ...art);
  }
  function put({ name: name4, x, y, width, height, above, isNamed }) {
    const button2 = sessions.get(name4)?.button;
    if (!button2) return;
    button2.style.transform = `translate(${x - width / 2}px, ${y - above}px)`;
    button2.style.width = `${width}px`;
    button2.style.height = `${height}px`;
    button2.classList.toggle("bare", !isNamed);
  }
  function placeSky() {
    fitSky();
    if (!isSkyInSight() || isStill2()) clearTheAir();
    aimAnew();
  }
  function fitSky() {
    const { clientWidth: width, clientHeight: height } = sky;
    const isLarge = width >= SMALLEST.width && height >= SMALLEST.height;
    sky.classList.toggle("tiny", !isLarge);
    const isShown = isLarge || !!document.querySelector(".sign")?.getClientRects().length;
    document.body.classList.toggle("in-sky", isShown);
    if (!isLarge || width === area.width && height === area.height) return;
    area = { width, height };
    if (!isMeasured) layAnew();
    isMeasured = true;
    arrange();
  }
  function arrange() {
    const workers = [...sessions.values()].map(({ worker }) => worker);
    const leads = new Set(workers.map(({ leader }) => leader));
    const members = workers.map(({ name: name4, request: request2, leader, mark }) => ({ name: name4, request: request2, leader: sessions.has(leader) ? leader : "", isFirst: PRESSING.includes(mark) || leads.has(name4) }));
    const shape = JSON.stringify([members, area]);
    if (shape !== arranged) {
      arranged = shape;
      figures = figuresOf(members, area);
      stars = figures.flatMap((figure) => figure.stars);
      drawFigures();
    }
    for (const [name4, { button: button2 }] of sessions) button2.classList.toggle("leads", leads.has(name4));
    stars.forEach(put);
    const bodies = [...sessions].map(([name4, { worker, mark, button: button2, open: open5 }]) => [name4, { name: name4, mark, words: button2.getAttribute("aria-label"), glyph: () => markOf({ ...worker, mark }), open: open5 }]);
    drawCorner(figures, new Map(bodies), area);
  }
  function stops() {
    return [...sky.querySelectorAll(".star")];
  }
  function stopAt(stop2) {
    for (const one of stops()) one.tabIndex = one === stop2 ? 0 : -1;
  }
  function name2(session) {
    named = session;
    title.textContent = session instanceof HTMLElement && session.dataset.name || "";
    const reached = [...sessions.values()].find(({ button: button2 }) => button2 === session)?.worker;
    const isNear = ({ name: name4, leader }) => !!reached && (name4 === reached.name || name4 === reached.leader || leader === reached.name);
    for (const { button: button2, worker } of sessions.values()) button2.classList.toggle("told", isNear(worker));
    for (const [tie, tied] of drawn2) stretch(tied, endsOf(tie));
  }
  function show({ button: button2, worker, mark }) {
    const state2 = stateOf(worker);
    if (!button2.classList.contains(mark)) button2.replaceChildren(markOf({ ...worker, mark }), h("span", {}, worker.name));
    button2.className = `star ${mark}`;
    button2.dataset.name = `${worker.title} · ${state2}${tieOf(worker)}`;
    button2.setAttribute("aria-label", `${worker.title}, ${worker.name}: ${state2}${tieOf(worker)}`);
  }
  function star(name4, open5) {
    const made = button("", ({ detail }) => {
      wayBack = detail ? null : () => sessions.get(name4)?.button;
      open5(name4);
    });
    made.tabIndex = -1;
    return made;
  }
  function returnToSession(isFromItsWorker) {
    if (isFromItsWorker) focusOn2(wayBack?.());
    wayBack = null;
  }
  function openAllFrom({ detail }) {
    wayBack = detail ? null : starOfVega;
    openAll();
  }
  function focusOn2(element) {
    if (element instanceof HTMLElement) element.focus({ preventScroll: true });
  }
  function keepingTheStar(change) {
    const focused = document.activeElement === document.body ? lastReached : document.activeElement;
    const isOnStar = focused === vega || focused === part("workers");
    change();
    if (!isOnStar) return;
    const star2 = starOfVega();
    const isCardShown = !!document.querySelector("#calls .call");
    if (isCardShown || !(star2 instanceof HTMLElement)) lastReached = null;
    else if (document.activeElement !== star2) focusOn2(star2);
  }
  var isAwakeOrAsleep = (worker) => isInFront(worker) || worker.mark === "asleep";
  function withTheirLeads(workers) {
    const shown3 = new Set(workers.filter(isAwakeOrAsleep));
    for (const { leader } of shown3) {
      const lead = workers.find(({ name: name4 }) => name4 === leader);
      if (lead) shown3.add(lead);
    }
    return workers.filter((worker) => shown3.has(worker));
  }
  function drawSessions(workers, open5) {
    const before = [...sessions.keys()];
    const placeOf3 = ({ name: name4 }) => before.includes(name4) ? before.indexOf(name4) : before.length;
    const shown3 = withTheirLeads(workers).sort((one, other) => placeOf3(one) - placeOf3(other));
    const running = new Map(byRequest(shown3).flat().map((worker) => [worker.name, worker]));
    const isShown = isSkyInSight() && isInSight(sky);
    leavers = [];
    for (const [key, { button: button2, worker }] of sessions) {
      if (running.has(key)) continue;
      const next3 = button2 === document.activeElement ? button2.nextElementSibling ?? button2.previousElementSibling : null;
      const leaver = isShown && !isStill2() ? leaverOf(key, worker.request, button2) : null;
      if (leaver) leavers.push(leaver);
      button2.remove();
      sessions.delete(key);
      if (next3 instanceof HTMLElement) next3.focus();
    }
    for (const [name4, worker] of running) {
      const session = sessions.get(name4) ?? { button: star(name4, open5), open: () => open5(name4) };
      sessions.delete(name4);
      sessions.set(name4, { ...session, worker, mark: isAwakeOrAsleep(worker) ? worker.mark : "asleep" });
    }
    sessions.forEach(show);
    arrange();
    [...sessions.values()].forEach(({ button: button2 }, at2) => {
      const there = stops()[at2];
      if (there !== button2) sky.insertBefore(button2, there ?? null);
    });
    const all = stops();
    stopAt(all.find((one) => one.tabIndex === 0) ?? all[0]);
    name2(named?.isConnected ? named : null);
    const words3 = countInWords(workers);
    for (const star2 of [vega, part("workers")]) {
      star2.title = words3;
      star2.setAttribute("aria-label", `Workers: ${words3}`);
    }
  }
  function linesTo(name4) {
    return [...disc.querySelectorAll("line")].filter(({ dataset }) => dataset.of === name4);
  }
  function showMoments(isWatched, delay, tileOf2) {
    if (isWatched && isSkyInSight()) {
      for (const star2 of stars) {
        const session = sessions.get(star2.name);
        if (session && !greeted.has(star2.name)) comeOut(session.button, linesTo(star2.name), delay);
      }
      for (const leaver of leavers) leave(leaver, tileOf2(leaver.request));
    }
    leavers = [];
    greeted = new Set(sessions.keys());
  }
  function bodyOf(name4) {
    return glyphOf(name4) ?? starOfVega();
  }
  function glyphOf(name4) {
    const body = isSkyInSight() ? sessions.get(name4)?.button : loudInCorner(name4);
    return body && isInSight(body) ? body.querySelector(".glyph") : null;
  }
  function next(key, at2, count2) {
    if (key === "ArrowRight" || key === "ArrowDown") return (at2 + 1) % count2;
    if (key === "ArrowLeft" || key === "ArrowUp") return (Math.max(at2, 0) + count2 - 1) % count2;
    if (key === "Home") return 0;
    return key === "End" ? count2 - 1 : null;
  }
  function followSessions(showAll) {
    openAll = showAll;
    const sessionAt = (target) => target instanceof Element ? target.closest("#heavens .star") : null;
    part("workers").addEventListener("click", openAllFrom);
    document.addEventListener("focusin", ({ target }) => lastReached = target);
    document.addEventListener("pointerdown", () => lastReached = null, true);
    const size = new ResizeObserver(() => keepingTheStar(placeSky));
    for (const place2 of [sky, part("deck")]) size.observe(place2);
    sky.addEventListener("pointerover", ({ target }) => name2(sessionAt(target) ?? sessionAt(document.activeElement)));
    sky.addEventListener("pointerleave", () => name2(sessionAt(document.activeElement)));
    sky.addEventListener("focusin", ({ target }) => {
      const session = sessionAt(target);
      if (session instanceof HTMLElement) stopAt(session);
      name2(session);
    });
    sky.addEventListener("focusout", () => name2(null));
    sky.addEventListener("keydown", (event) => {
      if (event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return;
      const all = stops();
      const to = next(event.key, all.indexOf(event.target), all.length);
      if (to === null) return;
      event.preventDefault();
      event.stopPropagation();
      all[to]?.focus();
    });
  }

  // src/sign.ts
  var WHOLE_OPENING = 2200;
  var isOpen2 = false;
  var isInUse = false;
  function constellation(isPart, kind) {
    const drawing2 = document.querySelector("#top svg")?.cloneNode(true);
    drawing2.querySelector("rect")?.remove();
    drawing2.querySelectorAll("path").forEach((path, at2) => !isPart(path, at2) && path.remove());
    drawing2.setAttribute("viewBox", "8 6 47 52");
    drawing2.setAttribute("class", kind);
    return drawing2;
  }
  function sign() {
    const isStar = (_, at2) => at2 === 1;
    const lines = constellation((path, at2) => !isStar(path, at2), "lines");
    lines.querySelector("path")?.setAttribute("pathLength", "1");
    const whole2 = h("div", { class: "sign", "aria-hidden": "true" });
    whole2.append(lines, constellation(isStar, "star"));
    return whole2;
  }
  function use() {
    isInUse = true;
    endOpening();
  }
  for (const input of ["keydown", "pointerdown"]) document.addEventListener(input, use, { capture: true, once: true });
  function endOpening() {
    document.body.classList.remove("opening");
  }
  function open2(state2, isEmpty) {
    if (isOpen2) return;
    isOpen2 = true;
    const day = (/* @__PURE__ */ new Date()).toLocaleDateString("sv");
    if (state2.opened === day) return;
    void act({ op: "opened", day });
    if (isInUse || !isEmpty || isStill2()) return;
    document.body.classList.add("opening");
    window.setTimeout(endOpening, WHOLE_OPENING);
  }

  // src/deck.ts
  var LEAST_TEXT = 63;
  var SWIPE = 50;
  var SLACK = 4;
  var ASIDE_IN_THIS_TAB = "vega.aside";
  var order = [];
  var NONE = -1;
  var aside = asideInThisTab();
  var comesBackOnReload = /* @__PURE__ */ new Set();
  var asideAsKept = JSON.stringify([...aside]);
  var hasKnownCards = false;
  var top = null;
  var wanted = [];
  var returning = null;
  var at = 0;
  var cardBack = null;
  var cameUpOnSkyAt = -Infinity;
  var changedAt2 = 0;
  var shown = [];
  var ASK_HINT = `Your question to the worker${THEN_ENTER}`;
  var writing = null;
  var writes = "own";
  var talk2 = ["", 0];
  var asking = /* @__PURE__ */ new Set();
  var questions = /* @__PURE__ */ new Map();
  var known = null;
  var isDeaf = false;
  var question2 = "";
  var given3 = /* @__PURE__ */ new Map();
  var leaving = /* @__PURE__ */ new Map();
  var asks = /* @__PURE__ */ new Map();
  var answered = /* @__PURE__ */ new Map();
  function asideInThisTab() {
    try {
      return new Map(JSON.parse(sessionStorage.getItem(ASIDE_IN_THIS_TAB) ?? "[]"));
    } catch {
      return /* @__PURE__ */ new Map();
    }
  }
  function keepAside() {
    const toKeep = JSON.stringify([...aside].filter(([key]) => !comesBackOnReload.has(key)));
    if (toKeep === asideAsKept) return;
    asideAsKept = toKeep;
    try {
      sessionStorage.setItem(ASIDE_IN_THIS_TAB, toKeep);
    } catch {
      return;
    }
  }
  function waiting() {
    return shown.filter(({ key }) => aside.has(key)).length;
  }
  function withKey(verb, key) {
    return IS_TOUCH ? verb : `${verb} · ${key}`;
  }
  function tableOf(shell3) {
    return { ...shell3, hasQuestion: (draft) => !!questions.get(draft)?.trim(), showQuestion: (card) => showQuestion(card, shell3), write: (card) => write(card, shell3), take: (card, from, said2, actions) => void take(shell3, card, `${said2} · ${from}`, actions) };
  }
  function calls(state2, shell3) {
    const open5 = callsOf(state2, tableOf(shell3));
    const keys = open5.map((call) => call.key);
    const isNew = keys.filter((key) => !order.includes(key));
    order = [...order.filter((key) => keys.includes(key)), ...isNew.filter((key) => !aside.has(key)), ...isNew.filter((key) => aside.has(key))];
    return order.filter((key) => key !== state2.held?.card && !leaving.has(key)).flatMap((key) => open5.find((call) => call.key === key) ?? []);
  }
  function heardFrom(state2) {
    if (state2 === known) return;
    known = state2;
    for (const { card } of state2.unsent) {
      if (leaving.has(card)) continue;
      move(card, answered, asks);
      giveBack(card);
    }
    for (const [card, how] of leaving) if (how === "taken" || state2.held?.card === card) leaving.delete(card);
  }
  function typedFor(card) {
    const isItsOwn = (draft) => draft.startsWith(`${card}/`);
    return [drafts, questions].flatMap((words3) => [...words3].filter(([draft, text2]) => isItsOwn(draft) && text2.trim()).map(([draft, text2]) => [words3, draft, text2.trim()]));
  }
  function takenAway(state2) {
    if (!isKnown(state2)) return [];
    const isOpen4 = ({ key, sending }) => key !== state2.held?.card && !leaving.has(key) && !sending;
    for (const plan of state2.plans) {
      if (isOpen4(plan)) asks.set(plan.key, { task: plan.task, entered: Object.values(plan.own) });
      else if (asks.has(plan.key)) asks.set(plan.key, { task: plan.task, entered: [] });
    }
    return [...asks].filter(([card]) => !state2.plans.some(({ key }) => key === card)).flatMap(([card, { task, entered }]) => {
      const names = state2.unsent.filter((one) => one.card === card).map(({ said: said2 }) => said2);
      const words3 = /* @__PURE__ */ new Set([...entered, ...typedFor(card).map(([, , text2]) => text2)]);
      const texts = [...words3].filter((text2) => !names.some((said2) => isNamedIn(said2, text2)));
      return texts.length ? [{ card, task, texts }] : [];
    });
  }
  function isNamedIn(said2, text2) {
    return said2.includes(`“${text2}”`);
  }
  function forget(card, isMeant) {
    for (const [words3, draft, text2] of typedFor(card)) if (isMeant(text2)) words3.delete(draft);
    const asked5 = asks.get(card);
    if (asked5) asks.set(card, { ...asked5, entered: asked5.entered.filter((text2) => !isMeant(text2)) });
  }
  function forgetWhatOthersEntered() {
    for (const known3 of [asks, answered]) for (const [card, asked5] of known3) known3.set(card, { ...asked5, entered: [] });
  }
  function move(card, from, to) {
    const asked5 = from.get(card);
    if (asked5) to.set(card, asked5);
    from.delete(card);
  }
  function giveBack(card) {
    const words3 = given3.get(card);
    if (words3 && !drafts.has(words3.draft)) drafts.set(words3.draft, words3.text);
    given3.delete(card);
  }
  function hearNoKeys() {
    isDeaf = true;
  }
  function hearKeys() {
    const wasDeaf = isDeaf;
    isDeaf = false;
    return wasDeaf;
  }
  function isSeen() {
    return performance.now() - changedAt2 >= TIME_TO_SEE;
  }
  function deliberately(answer2, writes2 = false) {
    return (event) => {
      if (event.detail > 1) return;
      if (writes2 || isSeen() && isStill()) return answer2();
      if (!event.detail) return;
      letGoOf(event);
      hearNoKeys();
    };
  }
  async function take(shell3, card, said2, actions) {
    if (leaving.has(card)) return;
    leaving.set(card, "asked");
    move(card, asks, answered);
    given3.delete(card);
    sendOff(card);
    shell3.redraw();
    const why = await act({ op: "hold", card, said: said2, actions });
    shell3.tell(why);
    if (why) {
      leaving.delete(card);
      callOff(card);
      move(card, answered, asks);
      if (known?.held?.card !== returning) returning = card;
      giveBack(card);
    } else if (leaving.has(card)) {
      leaving.set(card, "taken");
    }
    shell3.redraw();
  }
  function takeBack(shell3, card, press2) {
    press2.disabled = true;
    returning = card;
    const isUndo = known?.held?.card === card;
    const said2 = known?.unsent.find((one) => one.card === card)?.said ?? "";
    void act({ op: "undo", card }).then((why) => {
      shell3.tell(why);
      if (why) {
        press2.disabled = false;
        if (returning === card) returning = null;
        return;
      }
      if (isUndo) move(card, answered, asks);
      else if (!known?.plans.some(({ key }) => key === card)) forget(card, (text2) => isNamedIn(said2, text2));
      giveBack(card);
      shell3.redraw();
    });
  }
  function sendOff(card) {
    const shownCard = part("calls").querySelector(".call");
    const task = shown[at]?.task ?? "";
    if (shownCard && top === card) flyTo(() => bodyOf(task), shownCard, card);
  }
  function others(by) {
    const { length } = shown;
    return shown.slice(1).flatMap((_, n) => shown[(at + by * (n + 1) + length * length) % length]?.key ?? []);
  }
  function step(by, shell3) {
    if (shown.length < 2) return;
    wanted = others(by);
    leaveWords();
    shell3.redraw();
  }
  function askedBy({ version, asks: asks2, question: question4, context, asked: asked5 }) {
    return JSON.stringify([version, asks2, question4, context, asked5.length]);
  }
  function later(shell3) {
    const call = shown[at];
    if (!call) return;
    order = [...order.filter((key) => key !== call.key), call.key];
    aside.set(call.key, askedBy(call));
    if (call.isVega || !call.version) comesBackOnReload.add(call.key);
    wanted = others(1).filter((key) => !aside.has(key));
    leaveWords();
    shell3.redraw();
  }
  function bringBack(shell3) {
    wanted = [...aside.keys()].slice(0, 1);
    aside.clear();
    shell3.redraw();
  }
  function placeOfNext() {
    const found = shown.findIndex(({ key }) => key === top);
    const from = found >= 0 ? found : shown[at] ? at : 0;
    const after2 = [...shown.slice(from), ...shown.slice(0, from)].find(({ key }) => !aside.has(key));
    return after2 ? shown.indexOf(after2) : NONE;
  }
  function leaveWords() {
    writing = null;
    part("calls").querySelector("input.own")?.blur();
  }
  function write(card, shell3, how = "own") {
    writing = card;
    writes = how;
    shell3.redraw();
    const field2 = part("calls").querySelector("input.own");
    if (field2 && !field2.disabled && shown[at]?.key === card) field2.focus();
    else hearNoKeys();
  }
  function showQuestion(card, shell3) {
    changedAt2 = performance.now();
    write(card, shell3, "ask");
  }
  function drawChoice(choice2, isClosed) {
    const press2 = button(
      `choice${choice2.recommended ? " advised" : ""}${choice2.on ? " on" : ""}`,
      deliberately(choice2.take, choice2.writes),
      h("kbd", {}, choice2.key),
      h("span", {}, h("b", {}, ...linked(choice2.label)), choice2.recommended && h("em", {}, "recommended"), choice2.then && h("small", {}, ...linked(choice2.then)))
    );
    press2.disabled = isClosed;
    return besideItsLinks(press2);
  }
  function drawGo(go, isClosed) {
    const press2 = button("choice advised go", deliberately(go.act), h("kbd", {}, "Enter"), h("span", {}, h("b", {}, go.label), go.then && h("small", {}, go.then)));
    press2.disabled = isClosed;
    return press2;
  }
  function drawLink({ label, href, act: press2 }) {
    return href ? outside("link", href, label) : button("link", deliberately(() => press2?.()), label);
  }
  function wordsField({ card, kind, words: words3, draft, name: name4, hint, label, enter }) {
    const input = h("input", {
      class: "own",
      type: "text",
      name: name4,
      autocomplete: "off",
      enterkeyhint: "send",
      placeholder: hint,
      "aria-label": label,
      focus: () => {
        writing = card;
        writes = kind;
      },
      input: () => void words3.set(draft, input.value),
      keydown: (event) => {
        const { key, isComposing, repeat } = event;
        const text2 = input.value.trim();
        if (key !== "Enter" || isComposing || !text2) return;
        event.preventDefault();
        if (!repeat && isSeen()) enter(text2);
      }
    });
    input.value = words3.get(draft) ?? "";
    return input;
  }
  function underItsName(field2) {
    return besideItsSend(field2, h("label", { class: "says" }, h("span", {}, field2.getAttribute("aria-label") ?? ""), field2));
  }
  function ownWords2(call, own) {
    const enter = (text2) => {
      drafts.delete(own.draft);
      writing = null;
      input.blur();
      own.take(text2);
      given3.set(call.key, { draft: own.draft, text: text2 });
    };
    const input = wordsField({ card: call.key, kind: "own", words: drafts, draft: own.draft, name: own.draft, hint: own.hint, label: "Your own answer", enter });
    input.disabled = call.isClosed && !input.value;
    return input;
  }
  function typeInQuestion(draft, text2) {
    if (text2) questions.set(draft, text2);
    else questions.delete(draft);
    const field2 = part("calls").querySelector(`input[name="${CSS.escape(nameOfQuestion(draft))}"]`);
    if (field2) field2.value = text2;
  }
  function nameOfQuestion(draft) {
    return `ask:${draft}`;
  }
  function questionToWorker(call, ask3, shell3) {
    const { draft } = ask3;
    const enter = (text2) => {
      if (asking.has(call.key)) return;
      asking.add(call.key);
      writing = call.key;
      writes = "ask";
      typeInQuestion(draft, "");
      void ask3.send(text2).then((why) => {
        asking.delete(call.key);
        if (why) typeInQuestion(draft, [text2, questions.get(draft)?.trim()].filter(Boolean).join(" "));
        shell3.tell(why || `Asked ${call.task}.`);
        shell3.redraw();
      });
    };
    return wordsField({ card: call.key, kind: "ask", words: questions, draft, name: nameOfQuestion(draft), hint: ASK_HINT, label: "Your question to the worker", enter });
  }
  function fieldOf(call) {
    if (writing === call.key && call[writes]) return writes;
    if (call.own && drafts.get(call.own.draft)?.trim()) return "own";
    if (call.ask && questions.get(call.ask.draft)?.trim()) return "ask";
    return call.own && !call.choices.length ? "own" : null;
  }
  function drawTalk({ asked: asked5, task }) {
    const said2 = asked5.map(({ by, text: text2 }) => h("div", { class: by === "you" ? "mine" : "answer worker" }, h("small", {}, by === "you" ? "You" : task), h("div", { class: "words" }, ...linked(text2))));
    return h("div", { class: "asked" }, ...said2, asked5.at(-1)?.by === "you" && h("p", { class: "waits" }, "Asked. No answer yet."));
  }
  function inPartsOfAPath(drawn3) {
    if (typeof drawn3 === "string") return (drawn3.match(/\/*[^\s/]+\/*|\s+|\/+/g) ?? []).map((part2) => part2.trim() ? h("span", {}, part2) : part2);
    if (drawn3 instanceof Text) return inPartsOfAPath(drawn3.data);
    if (drawn3 instanceof Element) drawn3.replaceChildren(...[...drawn3.childNodes].flatMap(inPartsOfAPath));
    return [drawn3];
  }
  function ago(since) {
    const minutes = Math.max(0, Math.floor((Date.now() - since) / 6e4));
    if (minutes < 60) return `${Math.max(1, minutes)} min ago`;
    const hours = Math.floor(minutes / 60);
    return hours < 48 ? `${hours} h ago` : `${Math.floor(hours / 24)} days ago`;
  }
  function nameOfRequest({ since }) {
    return since ? `The request · started ${ago(since)}` : "The request";
  }
  function drawRequest(call) {
    return h("details", { class: "quoted" }, h("summary", {}, h("small", {}, nameOfRequest(call)), h("q", {}, call.words)));
  }
  function drawCall(call, shell3) {
    const who = call.isVega ? [h("b", {}, call.from)] : call.words ? [h("b", {}, call.task)] : ["The worker on ", h("b", {}, call.from)];
    const about = h("span", {}, ...who, ` ${call.asks}`);
    about.title = call.worker;
    const field2 = fieldOf(call);
    return h(
      "article",
      { class: "call", "data-kind": call.kind },
      h("div", { class: "who" }, about, Number.isFinite(call.holds) && call.holds > 1 && h("span", { class: "holds" }, `holds ${count(call.holds, "worker")}`)),
      call.words && drawRequest(call),
      h("h2", {}, ...linked(call.question)),
      call.context && h("p", {}, ...linked(call.context)),
      call.code && h("div", { class: "code" }, ...call.kind === "trust" ? linked(call.code).flatMap(inPartsOfAPath) : linked(call.code)),
      call.reason && h("p", { class: "reason" }, ...linked(call.reason)),
      ...call.choices.map((choice2) => drawChoice(choice2, call.isClosed)),
      call.note && h("p", { class: "note" }, ...linked(call.note)),
      call.go && drawGo(call.go, call.isClosed),
      call.asked.length > 0 && drawTalk(call),
      field2 === "own" && call.own && (call.ask ? underItsName(ownWords2(call, call.own)) : besideItsSend(ownWords2(call, call.own))),
      field2 === "ask" && call.ask && underItsName(questionToWorker(call, call.ask, shell3)),
      h(
        "div",
        { class: "foot" },
        button("link verb", () => later(shell3), withKey("Not now", "S")),
        call.ask && field2 !== "ask" && button("link verb", () => write(call.key, shell3, "ask"), "Ask"),
        call.own && !call.isClosed && field2 !== "own" && !call.choices.some((choice2) => choice2.writes) && button("link verb", () => write(call.key, shell3), withKey("In your own words", "O")),
        ...call.links.map(drawLink)
      )
    );
  }
  function drawSent(state2, gone3, shell3) {
    const { held: held2, unsent } = state2;
    const back = (card, name4) => {
      const press2 = button("link", () => takeBack(shell3, card, press2), name4);
      return press2;
    };
    return [
      ...held2 ? [h("span", {}, ...linked(`Answered ${held2.said}. Sent in a moment. `), back(held2.card, "Undo"))] : [],
      ...unsent.map(({ card, said: said2, why }) => h("span", { class: "unsent" }, ...linked(`Not sent: ${said2}. ${why} `), back(card, "Dismiss"))),
      ...gone3.map(({ card, task, texts }) => {
        const dismiss2 = () => {
          forget(card, () => true);
          shell3.redraw();
        };
        return h("span", { class: "unsent" }, "Not sent: ", h("span", { class: "typed" }, `${texts.map((text2) => `“${text2}”`).join(" ")} `), `${task} no longer asks this. `, button("link", dismiss2, "Dismiss"));
      })
    ];
  }
  function waitingLine(waits, isAllAside, shell3) {
    const says = `Waiting for you · ${waits}`;
    const does = `Bring back the ${waits === 1 ? "card" : `${waits} cards`} put aside`;
    const line3 = button("link", () => bringBack(shell3), says);
    line3.title = isAllAside ? withKey(does, "S") : does;
    line3.setAttribute("aria-label", `${says}. ${does}`);
    return line3;
  }
  function nothing() {
    return [h("div", { class: "nothing" }, ...hasSessions() ? heavens() : [sign()], !waiting() && h("span", { class: "rest" }, "Nothing needs you."))];
  }
  function isKnown(state2) {
    return state2.agent !== "starting" && !state2.fleetError;
  }
  function drawDeck(state2, shell3) {
    const isFirst = !known;
    heardFrom(state2);
    const open5 = calls(state2, shell3);
    hasKnownCards ||= isKnown(state2);
    if (hasKnownCards) {
      for (const [key, asked6] of aside) if (!open5.some((call2) => call2.key === key && askedBy(call2) === asked6)) aside.delete(key);
    }
    const next3 = wanted.find((key) => open5.some((call2) => call2.key === key));
    if (next3) aside.delete(next3);
    top = next3 ?? top;
    wanted = [];
    const before = top;
    const isHere = (card2) => shown.some((call2) => call2.key === card2);
    const wasHere = isHere(returning);
    const waited = shown.length;
    shown = open5;
    const back = isHere(returning) ? returning : null;
    if (back) {
      callOff(back);
      giveBack(back);
      aside.delete(back);
      if (!isTyping()) top = back;
    }
    if (state2.held?.card !== returning) returning = null;
    keepAside();
    at = placeOfNext();
    const call = shown[at];
    const waits = waiting();
    top = call?.key ?? null;
    const isAlone = shown.length < 2;
    const place2 = part("calls");
    redraw(place2, [call, call ? fieldOf(call) : [hasSessions(), waits > 0]], () => call ? [drawCall(call, shell3)] : nothing());
    const age = place2.querySelector(".quoted small");
    if (call && age) age.textContent = nameOfRequest(call);
    if (call) endOpening();
    else place2.querySelector(".nothing > .rest")?.toggleAttribute("hidden", !isKnown(state2));
    place2.dataset.behind = String(call ? Math.min(2, shown.length - 1) : 0);
    const asked5 = JSON.stringify([call?.key, call?.version, call?.asks, call?.question]);
    if (asked5 !== question2 && isInSight(place2)) {
      question2 = asked5;
      changedAt2 = performance.now();
    }
    const card = place2.querySelector(".call");
    if (card && back && top === back && !wasHere) cardBack = { card, task: call?.task ?? "" };
    else if (card && top !== before && !isFirst) play(card, before ? "rise" : "arrive");
    if (card && !before && !next3 && !back) cameUpOnSkyAt = performance.now();
    markTall();
    const said2 = call?.asked.length ?? 0;
    if (card && call && talk2[0] === call.key && said2 > talk2[1]) card.scrollTop = card.scrollHeight;
    talk2 = [call?.key ?? "", said2];
    redraw(part("place"), [at, shown.length, waits], () => {
      const line3 = waits > 0 && waitingLine(waits, !call, shell3);
      if (!call) return [line3];
      if (isAlone) return [!IS_TOUCH && h("span", {}, "the only one")];
      const arrow = (by, sign2, name4) => {
        const press2 = button("", () => step(by, shell3), sign2);
        press2.setAttribute("aria-label", name4);
        return press2;
      };
      return [arrow(-1, "‹", "Previous"), h("span", {}, `${at + 1} of ${shown.length}`), arrow(1, "›", "Next"), line3];
    });
    if (waited && shown.length > waited && top === before) part("place").querySelectorAll("span").forEach((number) => play(number, "beat"));
    const gone3 = takenAway(state2);
    redraw(part("sent"), [state2.held, state2.unsent, gone3], () => drawSent(state2, gone3, shell3));
    keepRoomOfUndo(!!state2.held, top !== before);
    return shown;
  }
  function keepRoomOfUndo(isHeld, isAnotherCard) {
    const sent = part("sent");
    if (isHeld || isAnotherCard) sent.style.removeProperty("--room");
    if (isHeld) sent.style.setProperty("--room", `${sent.offsetHeight}px`);
  }
  function leaveRoomForChoices(card) {
    const text2 = card.querySelector("h2 + p:not(.reason)");
    if (!text2 || !card.querySelector(".choice")) return;
    const read3 = text2.scrollTop;
    text2.style.maxHeight = "";
    const over = card.scrollHeight - card.clientHeight;
    if (over > 0) text2.style.maxHeight = `${Math.max(LEAST_TEXT, text2.offsetHeight - over)}px`;
    text2.scrollTop = read3;
  }
  function growBack() {
    if (cardBack) growFrom(bodyOf(cardBack.task), cardBack.card);
    cardBack = null;
  }
  function markTall() {
    const card = part("calls").querySelector(".call");
    if (card) leaveRoomForChoices(card);
    card?.classList.toggle("tall", card.scrollHeight > card.clientHeight + 1);
  }
  function isTyping() {
    return isField(document.activeElement) && part("calls").contains(document.activeElement);
  }
  function stopWriting(shell3) {
    const field2 = document.activeElement;
    if (!isTyping() || !isField(field2)) return false;
    writing = null;
    field2.blur();
    shell3.redraw();
    return true;
  }
  function deckByKey(event, shell3) {
    const call = shown[at];
    const { target } = event;
    if (isDeaf || event.ctrlKey || event.metaKey || event.altKey || isField(target)) return false;
    const key = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    if (!call && (key !== "s" || !waiting())) return false;
    if (key === "s") {
      event.preventDefault();
      if (event.repeat || performance.now() - cameUpOnSkyAt < TIME_TO_SEE) return true;
      if (call) later(shell3);
      else bringBack(shell3);
      return true;
    }
    if (!call) return false;
    const moves = {
      ArrowRight: () => step(1, shell3),
      ArrowLeft: () => step(-1, shell3),
      j: () => step(1, shell3),
      k: () => step(-1, shell3),
      o: () => call.own && !call.isClosed && write(call.key, shell3)
    };
    const move2 = moves[key];
    const isPressed = target instanceof Element && !!target.closest("button, a, summary");
    const choice2 = call.choices.find((one) => one.key.toLowerCase() === key);
    const answer2 = key === "Enter" ? isPressed ? void 0 : call.go?.act : choice2?.take;
    if (!move2 && !answer2) return false;
    event.preventDefault();
    if (move2) move2();
    else if (!event.repeat && !call.isClosed && (choice2?.writes || isSeen())) answer2?.();
    return true;
  }
  function isOnScrollbar(card, { target, offsetX }) {
    return target === card && (offsetX < 0 || offsetX >= card.clientWidth);
  }
  function held(event) {
    const { target, pointerType, pointerId: pointer, clientX: x, clientY: y } = event;
    if (!(target instanceof Element) || isField(target) || event.button > 0 || shown.length < 2) return null;
    const card = target.closest(".call");
    const isTaken = pointerType !== "touch" && target.closest("button, a, summary, .code");
    return card && !isTaken && !isOnScrollbar(card, event) ? { card, pointer, x, y, isMoving: false } : null;
  }
  function followPulls(shell3) {
    const place2 = part("calls");
    let from = null;
    const letGo = () => {
      if (from) fallBack(from.card);
      from = null;
    };
    const isHeldBy = ({ pointerId }) => from?.pointer === pointerId;
    place2.addEventListener("pointerdown", (event) => {
      if (from && !isHeldBy(event)) return;
      letGo();
      from = held(event);
      if (from) place2.setPointerCapture(event.pointerId);
    });
    place2.addEventListener("pointermove", (event) => {
      if (!from || !isHeldBy(event)) return;
      if (!event.buttons || !from.card.isConnected) return letGo();
      const [x, y] = [event.clientX - from.x, event.clientY - from.y];
      if (!from.isMoving && Math.hypot(x, y) < SLACK) return;
      from.isMoving = true;
      pull(from.card, x, y);
    });
    place2.addEventListener("lostpointercapture", (event) => isHeldBy(event) && letGo());
    place2.addEventListener("pointerup", (event) => {
      if (!from || !isHeldBy(event)) return;
      const { card, isMoving } = from;
      const [x, y] = [event.clientX - from.x, event.clientY - from.y];
      const isSideways = Math.abs(x) > SWIPE && Math.abs(x) > Math.abs(y);
      if (!isMoving || !card.isConnected || !isSideways && y >= -SWIPE) return letGo();
      from = null;
      toss(card, x, y);
      if (isSideways) step(x < 0 ? 1 : -1, shell3);
      else later(shell3);
    });
    new ResizeObserver(markTall).observe(place2);
  }
  function deckDeeds(shell3) {
    const call = shown[at];
    const several = [
      { name: "Next call", key: "→", run: () => step(1, shell3) },
      { name: "Previous call", key: "←", run: () => step(-1, shell3) }
    ];
    const putAside = { name: "Not now: put this card aside", key: "S", run: () => later(shell3) };
    const back = { name: "Waiting for you: bring back what is aside", key: "S", run: () => bringBack(shell3) };
    const own = { name: "Answer in your own words", key: "O", run: () => call && write(call.key, shell3) };
    const ask3 = { name: "Ask the worker about this card", run: () => call && write(call.key, shell3, "ask") };
    return [...call && shown.length > 1 ? several : [], ...call ? [putAside] : waiting() ? [back] : [], ...call?.ask ? [ask3] : [], ...call?.own && !call.isClosed ? [own] : []];
  }

  // src/cleaned.ts
  function list2({ done, read: read3 }) {
    if (!done) return h("p", {}, read3 ? "What was cleaned cannot be read now." : "VEGA reads what was cleaned.");
    if (!done.length) return h("p", {}, "Nothing was cleaned yet.");
    return h("ul", {}, ...done.map(({ task, what, at: at2 }) => h("li", {}, `${task}: ${what} `, h("small", {}, time(at2)))));
  }
  var wasShown = false;
  function readWhenShown() {
    const fold3 = part("earlier-cleaned");
    const isShown = fold3.open && isInSight(fold3);
    if (isShown && !wasShown) void askToRead();
    wasShown = isShown;
  }
  async function askToRead() {
    const refused = await act({ op: "cleaned" });
    if (refused) wasShown = false;
  }
  part("earlier-cleaned").addEventListener("toggle", readWhenShown);
  function drawCleaned({ cleaning }) {
    readWhenShown();
    redraw(part("cleaned-list"), [cleaning.done, cleaning.read], () => [list2(cleaning)]);
  }
  function openCleaned() {
    const place2 = part("earlier-cleaned");
    place2.open = true;
    place2.querySelector("summary")?.focus({ preventScroll: true });
    place2.scrollIntoView({ block: "nearest" });
  }

  // src/files.ts
  var MOST = 10;
  var MB = 1 << 20;
  var LARGEST_MB = 50;
  var LONGEST_ENDING = 4;
  var LONGEST_NAME = 200;
  var PAPERCLIP = "M13.6 7.6l-5.5 5.5a3.3 3.3 0 0 1-4.7-4.7l5.8-5.8a2.2 2.2 0 0 1 3.1 3.1l-5.7 5.7a1.1 1.1 0 0 1-1.6-1.6l5.2-5.2";
  var added = [];
  var opens = [];
  var tell = () => {
  };
  function inBytes(size) {
    if (size < 1e3) return `${size} B`;
    return size < MB ? `${Math.ceil(size / 1024)} KB` : `${(size / MB).toFixed(size < 10 * MB ? 1 : 0)} MB`;
  }
  function endingOf(name4) {
    const ending = name4.includes(".") ? name4.split(".").pop() ?? "" : "";
    return ending.length > 0 && ending.length <= LONGEST_ENDING ? ending.toUpperCase() : "";
  }
  function sheetOf(name4) {
    return h("i", { "aria-hidden": "true" }, endingOf(name4) || drawing("", "M4 1.5h5l3 3v10H4zM9 1.5v3h3"));
  }
  function smallPicture({ id, name: name4, kind }) {
    if (kind !== "picture") return sheetOf(name4);
    const picture3 = h("img", { src: `file/${id}/${encodeURIComponent(name4)}`, alt: "", decoding: "async" });
    picture3.addEventListener("error", () => picture3.replaceWith(sheetOf(name4)));
    return picture3;
  }
  function sentFiles(files) {
    return h("div", { class: "files" }, ...files.map((file) => h("span", { class: "file", title: file.name }, smallPicture(file), h("span", { class: "name" }, file.name))));
  }
  function aboutIt({ stage, sent, file, attached }) {
    if (stage === "failed") return "Try again";
    if (stage === "arriving") return `${Math.floor(100 * sent / Math.max(1, file.size))}% of ${inBytes(file.size)}`;
    const isOpened = !attached || opens.includes(attached.kind);
    return isOpened ? inBytes(file.size) : `${inBytes(file.size)} · VEGA passes it on unread`;
  }
  function drawOne(one) {
    const { file, stage, attached } = one;
    const words3 = h("span", { class: "words" }, h("span", { class: "name" }, file.name), h("small", {}, aboutIt(one)));
    const shown3 = [attached ? smallPicture(attached) : sheetOf(file.name), words3];
    const body = stage === "failed" ? button("again", () => upload(one), ...shown3) : h("span", { class: "again" }, ...shown3);
    const out = button("out", () => takeOut(one), "×");
    out.setAttribute("aria-label", `Take out ${file.name}`);
    return h("div", { class: `file ${stage}`, title: file.name }, body, out);
  }
  function draw2() {
    part("files").hidden = !added.length;
    part("files").replaceChildren(...added.map(drawOne));
  }
  function bringIntoSight(one) {
    part("files").children[added.indexOf(one)]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
  function drawProgress(one) {
    const words3 = part("files").children[added.indexOf(one)]?.querySelector("small");
    if (words3) words3.textContent = aboutIt(one);
  }
  function upload(one) {
    const request2 = new XMLHttpRequest();
    Object.assign(one, { stage: "arriving", sent: 0, request: request2 });
    one.settled = new Promise((settled2) => {
      request2.upload.addEventListener("progress", ({ loaded }) => {
        one.sent = loaded;
        drawProgress(one);
      });
      request2.addEventListener("loadend", () => {
        const isHere = request2.status === 200;
        one.stage = isHere ? "here" : "failed";
        one.attached = isHere ? JSON.parse(request2.responseText) : null;
        if (added.includes(one)) {
          if (!isHere) tell(didNotArrive([one]));
          draw2();
          if (!isHere) bringIntoSight(one);
        }
        settled2();
      });
    });
    request2.open("POST", "file");
    request2.setRequestHeader("Content-Type", "application/octet-stream");
    request2.setRequestHeader("X-File-Name", encodeURIComponent(sendable(one.file.name)));
    request2.send(one.file);
    draw2();
  }
  function sendable(name4) {
    return [...name4].slice(-LONGEST_NAME).join("").replace(new RegExp("\\p{Surrogate}", "gu"), "_");
  }
  function didNotArrive(failed) {
    return `${failed.map(({ file }) => file.name).join(", ")} did not arrive.`;
  }
  function takeOut(one) {
    added = added.filter((other) => other !== one);
    one.request?.abort();
    if (one.attached) void act({ op: "detach", file: one.attached.id });
    draw2();
    part("box").focus();
  }
  function add(files) {
    const all = [...files];
    const large = all.filter(({ size }) => size > LARGEST_MB * MB);
    const fitting2 = all.filter((file) => !large.includes(file));
    const room = MOST - added.length;
    const why = large.map(({ name: name4, size }) => `${name4} is ${inBytes(size)}. VEGA takes files up to ${LARGEST_MB} MB.`);
    if (fitting2.length > room) why.push(`A message holds up to ${MOST} files.`);
    tell(why.join(" "));
    for (const file of fitting2.slice(0, Math.max(0, room))) {
      const one = { file, stage: "arriving", sent: 0, attached: null, request: null, settled: Promise.resolve() };
      added.push(one);
      upload(one);
    }
  }
  function hasFiles() {
    return added.length > 0;
  }
  async function filesHere() {
    added.filter(({ stage }) => stage === "failed").forEach(upload);
    while (added.some(({ stage }) => stage === "arriving")) await Promise.all(added.map(({ settled: settled2 }) => settled2));
    const failed = added.filter(({ stage }) => stage === "failed");
    return failed.length ? didNotArrive(failed) : "";
  }
  function idsOfFiles() {
    return added.flatMap(({ attached }) => attached ? [attached.id] : []);
  }
  function forgetFiles(ids) {
    added = added.filter(({ attached }) => !attached || !ids.includes(attached.id));
    draw2();
  }
  function showWhatIsOpened(kinds) {
    if (kinds.join() === opens.join()) return;
    opens = kinds;
    draw2();
  }
  function decoded(name4) {
    try {
      return decodeURIComponent(name4);
    } catch {
      return name4;
    }
  }
  function isOnlyNames(text2, files) {
    const names = [...files].map(({ name: name4 }) => name4);
    const lasts = text2.split(/[\r\n]+/).filter(Boolean).map((line3) => line3.split(/[/\\]/).pop() ?? "");
    return lasts.every((last2) => names.includes(last2) || names.includes(decoded(last2)));
  }
  function carriesFiles(event) {
    return !!event.dataTransfer?.types.includes("Files") && document.body.dataset.mode !== "setup";
  }
  function hasAFolder({ items: items2 }) {
    return [...items2].some((item) => item.webkitGetAsEntry()?.isDirectory);
  }
  function takeFiles(says) {
    tell = says;
    const chooser = part("chooser");
    const box2 = part("box");
    const isOver = (is) => box2.classList.toggle("over", is);
    part("attach").append(drawing("", PAPERCLIP));
    part("attach").addEventListener("click", () => chooser.click());
    chooser.addEventListener("change", () => {
      add(chooser.files ?? []);
      chooser.value = "";
      box2.focus();
    });
    box2.addEventListener("paste", (event) => {
      const { clipboardData: pasted2 } = event;
      if (!pasted2?.files.length || !isOnlyNames(pasted2.getData("text"), pasted2.files)) return;
      event.preventDefault();
      add(pasted2.files);
    });
    document.addEventListener("dragover", (event) => {
      if (!carriesFiles(event)) return;
      event.preventDefault();
      isOver(true);
    });
    document.addEventListener("dragleave", (event) => !event.relatedTarget && isOver(false));
    document.addEventListener("drop", (event) => {
      if (!carriesFiles(event) || !event.dataTransfer) return;
      event.preventDefault();
      isOver(false);
      if (hasAFolder(event.dataTransfer)) return tell("VEGA takes files, not a folder.");
      add(event.dataTransfer.files);
      box2.focus();
    });
  }

  // src/earlier.ts
  var FEW2 = 5;
  var REPLY = "→ ";
  part("earlier-close").textContent = CLOSE;
  function told(who, ...inside) {
    return h("li", { "data-who": who }, ...inside);
  }
  function asked2(text2) {
    return text2.split("\n").map((line3) => line3.startsWith(REPLY) ? told("you", ...linked(line3.slice(REPLY.length))) : told("vega", ...linked(line3)));
  }
  function said(entry) {
    if (entry.who === "answer") return asked2(entry.text);
    const files = entry.files?.length ? [sentFiles(entry.files)] : [];
    const words3 = entry.blocks?.length ? draw(entry.blocks, {}) : linked(entry.text);
    return [told(entry.who, entry.who === "error" && h("b", {}, "Error. "), ...words3, ...files)];
  }
  function line2(thing, shell3) {
    const words3 = h("span", {}, `${thing.title}: ${thing.ended}`);
    return button("past-line", () => shell3.show({ what: "thing", request: thing.request }), words3, thing.at > 0 && h("small", {}, time(thing.at)));
  }
  function fold2(title2, lines, kind = "") {
    return lines.length > 0 && h("details", { class: kind }, h("summary", {}, title2), ...lines);
  }
  function isFinishedWorkInView() {
    return !part("earlier-work").querySelector("details.finished:not([open])");
  }
  function openLines(place2) {
    return [...place2.querySelectorAll("details[open]")];
  }
  function nameOf(line3) {
    return line3.querySelector("summary")?.textContent?.replace(/\d+/g, "") ?? "";
  }
  function redrawLines(place2, key, lines) {
    const wereOpen = new Set(openLines(place2).map(nameOf));
    if (!redraw(place2, key, lines)) return;
    for (const line3 of place2.querySelectorAll("details")) line3.open = wereOpen.has(nameOf(line3));
  }
  function work(things, isFolded2, shell3) {
    const made = things.filter((thing) => thing.isMade);
    const failed = made.filter((thing) => !wentWell(thing)).map((thing) => line2(thing, shell3));
    const lines = things.filter((thing) => !thing.isMade).map((thing) => line2(thing, shell3));
    const all = [
      made.length > 0 && h("div", { class: "tiles" }, ...made.map((thing) => tile(thing, false, shell3))),
      ...failed,
      ...lines.length > FEW2 ? [fold2("Nothing to look at", lines)] : lines
    ];
    return isFolded2 ? [fold2(`${things.length} finished`, things.length ? all : [], "finished")] : all;
  }
  function isAtEnd(place2) {
    return place2.scrollTop + place2.clientHeight >= place2.scrollHeight - 2;
  }
  function drawEarlier(state2, isOpen4, shell3) {
    const place2 = part("earlier");
    const staysAtEnd = isOpen4 && (place2.hidden || isAtEnd(place2));
    place2.hidden = !isOpen4;
    if (!isOpen4) return;
    const things = state2.finished.map((one) => thingOf(one, state2));
    const isSaid = state2.log.length > 0;
    redrawLines(part("earlier-work"), [things, isSaid], () => things.length || isSaid ? work(things, isSaid, shell3) : [h("p", { class: "dim" }, "Nothing is finished yet.")]);
    redraw(part("earlier-words"), state2.log, () => state2.log.flatMap(said));
    part("earlier-words").hidden = !isSaid;
    if (staysAtEnd) place2.scrollTop = place2.scrollHeight;
  }
  function mainButton({ look: look2 }, shell3) {
    if (!look2) return false;
    if (look2.kind === "release") return outside("main", look2.href, "Open the release");
    if (look2.kind === "change") return outside("main", look2.href, "Open the change");
    const [link2] = look2.artifact.links;
    if (!look2.artifact.live && look2.artifact.copies.at(-1)?.picture) return pageButton("main", look2.artifact, "Open the picture", shell3);
    return look2.artifact.copies.length || look2.artifact.live || !link2 ? pageButton("main", look2.artifact, "Open the page", shell3) : outside("main", link2, "Open the page");
  }
  function list3(title2, lines) {
    return fold2(`${title2} · ${lines.length}`, lines.length ? [h("ul", {}, ...lines.map((words3) => h("li", {}, ...linked(words3))))] : []);
  }
  function sheet2(thing, shell3) {
    const workers = thing.tasks.length > 1 ? `${thing.tasks.length} workers, one request` : "1 worker";
    const links = [
      ...thing.others.pages.map((page) => pageButton("link", page, page.title, shell3)),
      ...thing.others.changes.map((change) => outside("link", change, "Its change"))
    ];
    return [
      h("div", { class: "head" }, h("b", {}, ...linked(thing.title)), button("link", shell3.close, CLOSE)),
      thing.look && h("div", { class: "big" }, picture2({ ...thing, marked: false }, true)),
      ...thing.limits.map((limit) => h("p", { class: "limit" }, h("b", {}, "Limit. "), ...linked(limit))),
      ...thing.results.map((result) => h("p", {}, ...linked(result))),
      mainButton(thing, shell3),
      links.length > 0 && h("div", { class: "links" }, ...links),
      h("small", {}, [thing.ended, thing.at > 0 && time(thing.at), workers].filter(Boolean).join(" · ")),
      list3("Evidence", thing.evidence),
      list3("Not checked", thing.unchecked)
    ];
  }
  function drawThing(state2, request2, shell3) {
    const place2 = part("thing");
    const one = state2.finished.find((one2) => one2.request === request2);
    place2.hidden = !one;
    if (!one) return void redraw(place2, null, () => []);
    const thing = { ...thingOf(one, state2), opened: true, marked: false };
    redrawLines(place2, thing, () => sheet2(thing, shell3));
  }

  // src/place.ts
  var HERE = "127.0.0.1";
  var isElsewhere = () => ![HERE, "localhost"].includes(location.hostname);
  var isLinuxWebKit = () => /Linux/.test(navigator.userAgent) && /AppleWebKit/.test(navigator.userAgent) && !/Chrom/.test(navigator.userAgent);

  // src/live.ts
  var LOOKS_AGAIN = { outside: 0, silent: 3e3, forbids: 15e3, leaves: 15e3, refused: 3e3 };
  var words2 = {
    silent: {
      title: "Its server does not answer",
      why: (host) => `VEGA asked ${host} and got nothing.`,
      ask: "Ask its worker",
      message: (url) => `VEGA cannot show your interface: ${url} does not answer. Start its server again at this address, detached from your session, and keep what I entered.`
    },
    forbids: {
      title: "Its server forbids a frame",
      why: () => "It opens in your browser as it is. To show it here, its server allows http://127.0.0.1:* in frame-ancestors and sends no X-Frame-Options.",
      ask: "Ask its worker to allow it",
      message: (url) => `VEGA cannot show your interface: ${url} forbids to be framed. Allow http://127.0.0.1:* in frame-ancestors and send no X-Frame-Options.`
    },
    leaves: {
      title: "Its server leads to another address",
      why: (host) => `VEGA shows only ${host}, and its server redirects to somewhere else.`,
      ask: "Ask its worker to stay there",
      message: (url) => `VEGA cannot show your interface: ${url} redirects to another address. Redirect to a path alone, such as /app, and never to localhost.`
    }
  };
  var SANDBOX = "allow-scripts allow-same-origin allow-forms";
  var AGAIN = "Ask again";
  var asked3 = /* @__PURE__ */ new Map();
  var current = null;
  function isInterface(artifact) {
    return !!artifact?.live;
  }
  function inBrowser(url) {
    return h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
  }
  function tell2({ task, id }, text2) {
    return act({ op: "comment", task, artifact: id, revision: current?.revision ?? 0, exchange: null, quote: "", text: text2 });
  }
  async function finish(artifact, url) {
    const text2 = `I am done with your interface at ${url}. Stop its server, and keep the files it saved.`;
    const revision2 = current?.revision ?? 0;
    return await tell2(artifact, text2) || act({ op: "finish", task: artifact.task, artifact: artifact.id, revision: revision2 });
  }
  function doneWithIt(artifact, url) {
    const refusal = h("span", { class: "refusal", role: "status" });
    const press2 = button("link", async () => {
      press2.disabled = true;
      refusal.textContent = await finish(artifact, url);
      press2.disabled = false;
    }, "Done with it");
    return [refusal, press2];
  }
  function whose(artifact, url, more = "", ...ways) {
    const { task } = artifact;
    const rest = `, served at ${new URL(url).host}. Live, not a copy. It reaches what a browser tab reaches, but not this window, and nothing in it is an answer to VEGA.${more}`;
    return h("p", {}, h("span", {}, h("b", {}, `The interface of worker ${task}`), rest), ...ways, ...doneWithIt(artifact, url), inBrowser(url));
  }
  function atAnotherAddress(artifact, url, why, ...ways) {
    return h("div", { class: "missing", "data-found": "outside" }, h("h2", {}, "This interface is at another address"), h("p", {}, why), h("div", { class: "ways" }, ...ways, inBrowser(url), ...doneWithIt(artifact, url)));
  }
  function onceSeen(press2) {
    press2.disabled = true;
    setTimeout(() => {
      press2.disabled = false;
    }, TIME_TO_SEE);
    return press2;
  }
  function drawOutside(about, artifact, url, keep) {
    const { host } = new URL(url);
    if (isLinuxWebKit()) {
      about.replaceChildren(atAnotherAddress(artifact, url, `This window shows nothing from ${host}. Your browser does.`));
      return;
    }
    if (location.hostname === "localhost") {
      about.replaceChildren(openedAtLocalhost("An interface at another address shows only in a window at 127.0.0.1."));
      return;
    }
    let close = () => {
    };
    let last2 = /* @__PURE__ */ Symbol();
    const open5 = (yes) => {
      close();
      const mine = last2 = Symbol(yes);
      const place2 = about.parentElement;
      const clear = () => place2?.querySelector("iframe")?.remove();
      close = openOutside(keyOf(artifact.task, artifact.id), host, yes, (opened2) => {
        if (mine !== last2 || !about.isConnected) return;
        clear();
        if (opened2.url) {
          about.replaceChildren(whose(artifact, url, " If it stays empty, its server forbids the frame. Stop ends all that this Task may reach.", button("link", () => open5("live-never"), "Stop")));
          about.after(framed(opened2.url, SANDBOX));
          return;
        }
        const why = `VEGA has not contacted ${host}. Shown here, it reaches what a browser tab reaches, but not this window.`;
        about.replaceChildren(atAnotherAddress(artifact, url, why, onceSeen(button("main", () => open5("live-once"), "Show it once")), onceSeen(button("main", () => open5("live-for-task"), "For this Task"))));
      }, () => {
        if (mine !== last2 || !about.isConnected) return;
        clear();
        about.replaceChildren(atAnotherAddress(artifact, url, "VEGA cannot show it now. Close it and open it again."));
      });
      keep(close);
    };
    open5("live-as-allowed");
  }
  function framed(url, sandbox) {
    return h("iframe", { src: url, sandbox, allow: "fullscreen", referrerpolicy: "no-referrer", title: "The interface of a worker" });
  }
  function openedAtLocalhost(why) {
    const there = new URL(location.href);
    there.hostname = "127.0.0.1";
    return h("div", { class: "missing", "data-found": "forbids" }, h("h2", {}, "This window is open at localhost"), h("p", {}, why), h("div", { class: "ways" }, h("a", { href: there.href }, "Open it at 127.0.0.1")));
  }
  function missing(artifact, found, url) {
    const { task, id } = artifact;
    if (found === "forbids" && location.hostname === "localhost") return openedAtLocalhost("The server of this interface allows only a window at 127.0.0.1.");
    const { title: title2, why, ask: ask3, message: message2 } = words2[found];
    const text2 = message2(url);
    const isAsked = `Asked ${task}. The interface comes here when it can be shown.`;
    const key = `${task}/${id}`;
    const wasAsked = asked3.get(key) === text2;
    const note2 = h("p", { class: "note", role: "status" }, wasAsked && isAsked);
    const press2 = button("main", async ({ detail }) => {
      if (detail > 1) return;
      press2.disabled = true;
      const refused = await tell2(artifact, text2);
      press2.disabled = false;
      if (!refused) {
        asked3.set(key, text2);
        press2.textContent = AGAIN;
      }
      note2.textContent = refused || isAsked;
    }, wasAsked ? AGAIN : ask3);
    return h("div", { class: "missing", "data-found": found }, h("h2", {}, title2), h("p", {}, why(new URL(url).host)), h("div", { class: "ways" }, press2, inBrowser(url), ...doneWithIt(artifact, url)), note2);
  }
  function drawAnswer2(place2, artifact, answer2, keep) {
    if (answer2.found === "refused") {
      const opensElsewhere = artifact.live.startsWith("https:");
      place2.replaceChildren(h("p", {}, h("span", {}, ...linked(answer2.why)), opensElsewhere && inBrowser(artifact.live)));
    } else if (answer2.found === "outside") {
      drawOutside(place2, artifact, answer2.url, keep);
    } else if (answer2.found === "shows") {
      asked3.delete(`${artifact.task}/${artifact.id}`);
      place2.replaceChildren(whose(artifact, answer2.url));
      place2.after(framed(answer2.url, answer2.sandbox));
    } else if (place2.querySelector(".missing")?.dataset.found !== answer2.found) {
      place2.replaceChildren(missing(artifact, answer2.found, answer2.url));
    }
  }
  async function resume(artifact) {
    const text2 = `I opened your interface at ${artifact.live} again. Keep its server running, or start it again at this address, detached from your session.`;
    return await tell2(artifact, text2) || act({ op: "resume", task: artifact.task, artifact: artifact.id });
  }
  function finished(artifact) {
    const { task } = artifact;
    const note2 = h("p", { class: "note", role: "status" });
    const open5 = button("main", async () => {
      open5.disabled = true;
      note2.textContent = await resume(artifact);
      open5.disabled = false;
    }, "Open it again");
    return h("div", { class: "missing" }, h("h2", {}, "You are done with it"), h("p", {}, `${task} was told to stop its server. The files it saved stay.`), h("div", { class: "ways" }, !isElsewhere() && open5), note2);
  }
  function drawInterface(artifact, leavePage2, keep) {
    current = artifact;
    const place2 = part("page");
    const key = keyOf(artifact.task, artifact.id);
    const shown3 = `${key} ${artifact.live} ${!!artifact.done}`;
    if (place2.querySelector(".live")?.dataset.shown === shown3) return;
    leavePage2();
    const about = h("div", { class: "about live", "data-shown": shown3 });
    place2.replaceChildren(about);
    if (artifact.done) {
      about.replaceChildren(finished(artifact));
      return;
    }
    const look2 = async () => {
      const answer2 = await openInterface(key);
      if (!about.isConnected) return;
      drawAnswer2(about, artifact, answer2, keep);
      if (answer2.found !== "shows" && answer2.found !== "outside") setTimeout(() => about.isConnected && void look2(), LOOKS_AGAIN[answer2.found]);
    };
    void look2();
  }

  // src/review.ts
  var CHIPS = 3;
  var ABOVE2 = 140;
  var EDGE = 16;
  var BROWSER_STARTS_WITHIN = 3e4;
  var read2 = /* @__PURE__ */ new Map();
  var current2 = null;
  var revision = null;
  var asked4 = null;
  var closePage = () => {
  };
  var latest = /* @__PURE__ */ Symbol("none");
  var shownIn = "";
  var question3 = "";
  var onCard = null;
  var isOnPhone = matchMedia("(pointer: coarse) and (max-width: 640px), (pointer: coarse) and (max-height: 500px) and (max-width: 1000px)");
  var isFolded = isOnPhone.matches;
  var sendable2 = "";
  var sendableAt = 0;
  var answeredFrom = null;
  var answered2 = null;
  function forget2() {
    current2 = null;
    onCard = null;
    isFolded = isOnPhone.matches;
    revision = null;
    answered2 = null;
  }
  function artifactOf(state2, open5, plan) {
    const [task, id] = open5.what === "artifact" ? [open5.task, open5.id] : [plan?.task, plan?.artifact];
    return state2.artifacts.find((artifact) => artifact.task === task && artifact.id === id);
  }
  function next2(plan) {
    return plan.items.find((item) => answer(plan, item) === null);
  }
  function stayAt(id) {
    current2 = id;
    answered2 = null;
    answeredFrom = document.activeElement;
  }
  function leadOn(item, given4) {
    answered2 = { id: item.id, given: given4 };
  }
  function focusWayOn(plan) {
    const item = plan.items.find(({ id }) => id === answered2?.id);
    if (!item || answer(plan, item) !== answered2?.given) return;
    answered2 = null;
    if (!isStillWhereAnswered()) return;
    const wayOn = nextOpen(plan, item) ? `${inDecision(item.id)} .next-open` : "#done .said";
    document.querySelector(wayOn)?.focus({ preventScroll: true });
  }
  function isStillWhereAnswered() {
    const active = document.activeElement;
    if (isField(active)) return isField(answeredFrom) && active.name === answeredFrom.name && !active.value;
    return active === document.body || active === answeredFrom;
  }
  var inDecision = (id) => `#review [data-decision="${CSS.escape(id)}"]`;
  function focusDecision(id) {
    document.querySelector(inDecision(id))?.focus({ preventScroll: true });
  }
  function followKeysInPlan() {
    document.addEventListener("keydown", (event) => {
      const pressed2 = event.target instanceof Element ? event.target.closest("#review button, #review input") : null;
      const hasModifier = event.ctrlKey || event.metaKey || event.altKey || event.shiftKey;
      const leadsOn = event.key === "ArrowRight" && !hasModifier && !!pressed2?.matches(".next-open");
      if (!pressed2 || !(leadsOn || event.key === "Enter" && event.repeat)) return;
      event.preventDefault();
      event.stopPropagation();
      if (leadsOn && !event.repeat) pressed2.click();
    }, true);
  }
  function openDecision(plan, id) {
    isFolded = false;
    goTo2(plan, id);
  }
  function goTo2(plan, id) {
    current2 = id;
    answered2 = null;
    const place2 = part("document");
    const slot = place2.querySelector(`[data-slot="${CSS.escape(id)}"]`);
    if (slot) {
      const isInView = slot.offsetTop >= place2.scrollTop && slot.offsetTop + slot.offsetHeight <= place2.scrollTop + place2.clientHeight;
      const above = Math.max(EDGE, Math.min(ABOVE2, place2.clientHeight - slot.offsetHeight - EDGE));
      if (!isInView) {
        markMoved();
        place2.scrollTop = slot.offsetTop - above;
      }
    }
    const frame2 = part("page").querySelector("iframe");
    if (frame2?.src && plan.items.some((item) => item.id === id)) frame2.src = `${frame2.src.split("#")[0]}#${id}`;
  }
  function nowStep(plan, now2, jump) {
    const labels = plan.items.map((item, at2) => `now ${at2 + 1} · ${name(item)}`);
    const shown3 = now2 ? plan.items.indexOf(now2) : 0;
    const press2 = button(`step now${now2 ? "" : " gone"}`, () => now2 && jump(now2.id), withRoomFor(labels[shown3] ?? "", labels));
    press2.disabled = !now2;
    return press2;
  }
  function withRoomFor(shown3, others2) {
    return h("span", { class: "roomy" }, h("span", {}, shown3), ...others2.map((other) => h("span", { class: "room", "data-room": other })));
  }
  function steps2(plan, shell3, jump) {
    const now2 = next2(plan);
    const mark = (item) => answer(plan, item) !== null ? "answered" : item === now2 ? "now" : "";
    if (plan.items.length <= CHIPS) {
      return plan.items.map((item, at2) => {
        const own = ownWordsOf(plan, item) !== void 0;
        const done2 = answer(plan, item) !== null;
        const before = done2 ? `✓ ${own ? "yours" : pickOf(plan, item)}` : String(at2 + 1);
        const marks2 = [String(at2 + 1), "✓ yours", ...item.options.map(({ key }) => `✓ ${key}`)];
        return button(`step ${mark(item)}`, () => jump(item.id), withRoomFor(`${before} · ${name(item)}`, marks2.map((one) => `${one} · ${name(item)}`)));
      });
    }
    const done = plan.items.filter((item) => answer(plan, item) !== null).length;
    const list6 = () => shell3.pop(
      h("b", {}, "In this plan"),
      ...plan.items.map((item, at2) => {
        const said2 = answerInWords(plan, item);
        return button(
          "entry",
          () => jump(item.id),
          h("i", { class: said2 ? "dot" : "dot waits" }),
          h("span", {}, h("b", {}, `${at2 + 1} · ${name(item)}`), " ", h("small", {}, said2 || "open")),
          h("span", { class: "end" }, said2 ? "change" : "go")
        );
      })
    );
    const strip = plan.items.map((item, at2) => {
      const press2 = button(mark(item), () => jump(item.id));
      press2.title = `${at2 + 1} · ${name(item)}`;
      press2.setAttribute("aria-label", `Decision ${at2 + 1}, ${name(item)}`);
      return press2;
    });
    return [
      h("span", { class: "marks" }, ...strip),
      withRoomFor(`${done} of ${plan.items.length} answered`, plan.items.map((_, at2) => `${at2 + 1} of ${plan.items.length} answered`)),
      nowStep(plan, now2, jump),
      button("link", list6, `all ${plan.items.length}`)
    ];
  }
  function after(others2, shell3) {
    const [first] = others2;
    if (!first) return null;
    const list6 = () => shell3.pop(
      h("b", {}, "After this plan, in order"),
      ...others2.map(
        (one, at2) => h(
          "div",
          { class: "entry" },
          h("i", { class: "dot waits" }),
          h("span", {}, h("b", {}, one.from), " ", h("small", {}, ...linked(one.question))),
          h("span", { class: "end" }, [one.holds > 1 && Number.isFinite(one.holds) && `holds ${one.holds}`, at2 === 0 && "next"].filter(Boolean).join(" · "))
        )
      ),
      h("small", { class: "dim" }, "In the order of the deck. They are there when this plan is sent or closed.")
    );
    return button(
      "after",
      list6,
      h("small", {}, "after this plan"),
      h(
        "span",
        { class: "line" },
        h("span", { class: "text" }, h("b", {}, first.from), ` · ${first.question}`),
        others2.length > 1 && h("u", {}, `and ${others2.length - 1} more`)
      )
    );
  }
  function pageCopy(artifact, plan) {
    const wanted2 = revision ?? plan?.revision ?? artifact?.revision;
    return artifact?.copies.find((copy2) => !copy2.markdown && copy2.revision === wanted2);
  }
  function revisions(artifact, now2, offersLive, shell3) {
    const isLive = offersLive && revision === null;
    const isOffered = (copy2) => !copy2.markdown || offersLive && copy2.revision === artifact.revision;
    const pages = artifact.copies.filter(isOffered);
    if (pages.every((copy2) => copy2 === now2) && !(offersLive && pages.length)) return [];
    const step2 = (isNow, wanted2, words3) => button(`step ${isNow ? "now" : ""}`, () => {
      revision = wanted2;
      shell3.redraw();
    }, words3);
    const shown3 = now2?.revision ?? artifact.revision;
    return [
      ...pages.map((copy2) => step2(!isLive && copy2.revision === shown3, copy2.revision, `r${copy2.revision}`)),
      offersLive && step2(isLive, null, "live")
    ].filter((node) => node !== false);
  }
  function plain2(path) {
    return path.replace(/^\.\//, "").replace(/#.*$/, "").replace(/(^|\/)index\.html$/, "").replace(/\/$/, "");
  }
  function around(state2, task, copy2, shell3) {
    return {
      ...copy2 ? { base: copy2.url } : {},
      open: (href) => {
        const path = plain2(href);
        const found = path && state2.artifacts.find((artifact) => artifact.task === task && plain2(artifact.path) === path);
        return found ? () => shell3.show({ what: "artifact", task, id: found.id }) : null;
      }
    };
  }
  var inBrowser2 = (href) => h("p", {}, h("a", { href, target: "_blank", rel: "noreferrer noopener" }, href));
  function nothingToDraw(artifact) {
    if (!artifact) return [];
    const links = artifact.links.map(inBrowser2);
    const nodes = [h("h1", {}, artifact.title)];
    if (artifact.missing) nodes.push(h("p", { class: "dim" }, `VEGA has no copy of it: ${artifact.missing}.`));
    if (links.length) nodes.push(h("p", {}, "It opens in your browser:"), ...links);
    return nodes;
  }
  function askedBy2({ asks: asks2, mistake }, reopen) {
    if (mistake) return [h("p", {}, h("span", {}, "This page asks for the network, and VEGA cannot read its vega.json."))];
    if (!asks2.length) return [];
    const no = button("link", () => no.parentElement?.remove(), "No");
    const what = h("span", {}, "This page asks to reach ", h("b", {}, asks2.join(", ")));
    return [h("p", {}, what, button("link", () => reopen("page-once"), "Once"), button("link", () => reopen("page-for-task"), "For this Task"), no)];
  }
  function aboutPage({ url, reaches }, copy2, reopen) {
    const outside3 = h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
    outside3.addEventListener("click", () => {
      const close = closePage;
      closePage = () => void setTimeout(close, BROWSER_STARTS_WITHIN);
    });
    const words3 = ["The worker's own page, in a frame that has no access to the window.", ...copy2.summary ? linked(` r${copy2.revision}: ${copy2.summary}`) : []];
    if (!reaches.length) return [h("p", {}, h("details", {}, h("summary", {}, ...words3)), outside3)];
    return [h("p", {}, h("span", {}, ...words3), h("span", {}, `It may reach ${reaches.join(", ")}.`), button("link", () => reopen("page-never"), "Stop"), outside3)];
  }
  var NAMES_OF_THIS_MACHINE = /^((.+\.)?localhost\.?|0\.0\.0\.0|127(\.\d+){3}|\[::1?\]|\[::ffff:7f[\da-f]{2}:[\da-f]+\])$/;
  var HOW_TO_SET_IT = "https://github.com/Thurbeen/vega/blob/main/docs/agent.md#pages-of-workers-on-another-device";
  var opensFromHere = (href) => URL.canParse(href) && !(isElsewhere() && NAMES_OF_THIS_MACHINE.test(new URL(href).hostname));
  function notShown(artifact, copy2, away) {
    const links = copy2.revision === artifact?.revision ? artifact.links.filter(opensFromHere) : [];
    if (links.length) return h("div", { class: "missing" }, h("h2", {}, "This page opens in your browser"), h("p", {}, "VEGA cannot show its copy here. The worker serves the page itself:"), ...links.map(inBrowser2));
    if (isElsewhere() && new URL(copy2.url).hostname === HERE) {
      if (away) return h("div", { class: "missing" }, h("h2", {}, "This page cannot show on this device yet"), h("p", {}, away));
      return h("div", { class: "missing" }, h("h2", {}, "This page cannot show on this device yet"), h("p", {}, "Pages of workers need an address of their own, and VEGA has none in use. On the machine VEGA runs on, give your ", h("b", {}, "vega set address"), " command again with ", h("b", {}, "--pages"), ", then start VEGA again. ", h("a", { href: HOW_TO_SET_IT, target: "_blank", rel: "noreferrer noopener" }, "How to set it")));
    }
    return h("div", { class: "missing" }, h("h2", {}, "VEGA cannot open this page"), h("p", {}, "Close it and open it again."));
  }
  function drawPage(task, artifact, copy2, plan, item, canAsk, away, shell3) {
    const place2 = part("page");
    if (!copy2) {
      leavePage();
      return;
    }
    if (place2.querySelector("iframe")?.dataset.copy !== copy2.url) {
      const asking2 = h("div", { class: "about asks" });
      const about = h("div", { class: "about" });
      const frame2 = h("iframe", { allow: "fullscreen", referrerpolicy: "no-referrer", title: "A page of a worker", "data-copy": copy2.url });
      const open5 = (reach) => {
        closePage();
        const mine = latest = Symbol(reach);
        closePage = openPage(keyOf(task, artifact?.id ?? "", copy2.revision), reach, (opened2) => {
          if (mine !== latest) return;
          frame2.src = current2 ? `${opened2.url}#${current2}` : opened2.url;
          asking2.replaceChildren(...askedBy2(opened2, open5));
          about.replaceChildren(...aboutPage(opened2, copy2, open5));
        }, () => {
          if (mine !== latest) return;
          const wasShown2 = frame2.hasAttribute("src");
          frame2.hidden = !wasShown2;
          about.replaceChildren();
          asking2.replaceChildren(wasShown2 ? h("p", {}, "VEGA let go of this page. Close it and open it again to go on.") : notShown(artifact, copy2, away));
        });
      };
      open5("page");
      place2.replaceChildren(asking2, frame2, h("div", { class: "over" }), about);
      sizesAroundCard.observe(frame2);
    }
    const over = place2.querySelector(".over");
    if (!over) return;
    const hadFocus = document.activeElement?.matches("#page > .over > .fold");
    redraw(over, [plan, item, plan && item && timesSettled(plan, item)], () => {
      if (!plan || !item) return [];
      const which = placeOf2(plan, item);
      return [foldOf(which, !next2(plan) && !plan.sending && !plan.changing), decisionCard(plan, item, which, shell3, asksAbout(item, canAsk))];
    });
    showFold(over);
    if (hadFocus) over.querySelector(".fold")?.focus({ preventScroll: true });
  }
  function foldOf(place2, isReady2) {
    return button("fold", ({ currentTarget }) => {
      isFolded = !isFolded;
      markMoved();
      if (currentTarget instanceof HTMLElement && currentTarget.parentElement) showFold(currentTarget.parentElement);
    }, h("span", {}, place2), isReady2 && h("b", { class: "ready" }, "Ready to send"));
  }
  function showFold(over) {
    over.classList.toggle("folded", isFolded);
    over.querySelector(".fold")?.setAttribute("aria-expanded", String(!isFolded));
  }
  function leavePage() {
    closePage();
    closePage = () => {
    };
    part("page").replaceChildren();
  }
  function asksAbout(item, canAsk) {
    return canAsk ? () => askAboutDecision(item.question) : void 0;
  }
  function placeOf2(plan, item) {
    return `Decision ${plan.items.indexOf(item) + 1} of ${plan.items.length} · ${name(item)}`;
  }
  function reading(state2, plan, artifact, page, isLive, shell3) {
    const revision2 = page?.revision ?? plan?.revision ?? artifact?.revision;
    const copy2 = artifact?.copies.find((one) => one.revision === revision2);
    if (!artifact || !revision2) return null;
    const isWorkerGone = !!artifact.gone;
    const reads = state2.reads && !!copy2;
    const isOnIt = (one) => one.task === artifact.task && one.artifact === artifact.id;
    const hasTalk = state2.threads.some(isOnIt) || state2.asked.some(isOnIt);
    if (isWorkerGone && !hasTalk && (!reads || copy2?.places === "audio")) return null;
    const item = plan && (next2(plan) ?? plan.items.find((one) => one.id === current2) ?? plan.items[0]);
    return {
      task: artifact.task,
      artifact: artifact.id,
      revision: revision2,
      kind: plan ? "plan" : "document",
      onPage: isLive || !copy2?.markdown,
      isLive,
      reads,
      isWorkerGone,
      checkout: state2.repositories[artifact.task] ?? null,
      decisions: plan && !plan.sending && !plan.changing ? plan.items.map((one) => ({ id: one.id, name: name(one), question: one.question })) : [],
      next: item?.id ?? null,
      propose: (id, text2) => {
        const wanted2 = plan?.items.find((one) => one.id === id);
        if (!plan || !wanted2) return;
        propose(plan, wanted2, text2);
        showText();
        openDecision(plan, id);
        shell3.redraw();
        ownWordsBox(plan, wanted2)?.focus();
      }
    };
  }
  function fetchBlocks(key, route, shell3) {
    if (!read2.has(key) && asked4 !== key) {
      asked4 = key;
      void blocks(route).then((found) => {
        asked4 = null;
        read2.clear();
        read2.set(key, found);
        shell3.redraw();
      });
    }
    return read2.get(key);
  }
  var topOfCard;
  var sizesAroundCard = new ResizeObserver(() => {
    const now2 = part("page").querySelector(".over")?.getBoundingClientRect().top;
    if (now2 !== void 0 && topOfCard !== void 0 && now2 !== topOfCard) markMoved();
    topOfCard = now2;
  });
  function followPlaceOfCard() {
    sizesAroundCard.observe(part("page"));
  }
  function markWhatIsNew(plan, item) {
    if (document.hidden) return;
    const asks2 = JSON.stringify([plan.key, plan.version, item?.id]);
    if (asks2 !== question3) {
      question3 = asks2;
      markChanged();
    }
    const sends = next2(plan) ? "" : `${plan.key}/${plan.version}`;
    if (sends !== sendable2) sendableAt = performance.now();
    sendable2 = sends;
  }
  function sendBar(plan, after2, shell3) {
    const isDone = !next2(plan);
    const total = plan.items.length;
    const answered3 = plan.items.filter((item) => answer(plan, item) !== null).length;
    const press2 = button("go-send", (event) => {
      if (event.detail <= 1 && isStill() && performance.now() - sendableAt >= TIME_TO_SEE) shell3.send(plan);
    }, plan.sending ? "Sending" : `Send ${count(total, "answer")}`);
    press2.disabled = !isDone || plan.sending || plan.changing;
    const released = plan.holds > 1 ? ` and the ${count(plan.holds - 1, "worker")} it holds up` : "";
    const coming = after2 ? ` Next for you: ${after2.from}.` : " Nothing else waits.";
    const whenDone = h("span", { class: isDone ? "" : "later" }, h("b", {}, `All ${total} answered.`), h("span", { class: "why" }, ` Sending lets ${plan.task} go on${released}.${coming} You can still change an answer.`));
    const now2 = !isDone && h("span", {}, h("b", {}, `${answered3} of ${total} answered.`));
    return [h("div", { class: "said", tabindex: "-1" }, whenDone, now2), press2];
  }
  function drawReview(state2, open5, others2, shell3) {
    const plan = open5.what === "plan" ? state2.plans.find((one) => one.key === open5.key) : void 0;
    const artifact = artifactOf(state2, open5, plan);
    if (!plan && !(open5.what === "artifact" && artifact)) return false;
    const task = plan?.task ?? artifact?.task ?? "";
    const live = !plan && revision === null && isInterface(artifact) ? artifact : null;
    const copy2 = live ? void 0 : pageCopy(artifact, plan);
    const item = plan?.items.find((one) => one.id === current2) ?? (plan && (next2(plan) ?? plan.items.find((one) => one.id === onCard)));
    onCard = item?.id ?? null;
    if (plan) markWhatIsNew(plan, copy2 ? item : void 0);
    const from = plan ? void 0 : state2.plans.find((one) => one.task === task && (isInterface(artifact) || one.artifact !== artifact?.id) && isReview(one));
    const jump = (id) => {
      if (!plan) return;
      openDecision(plan, id);
      shell3.redraw();
    };
    const asked5 = reading(state2, plan, artifact, copy2, !!live, shell3);
    drawAsked(artifact, asked5, state2, state2.paneWidth, shell3);
    const hasNewSteps = redraw(part("steps"), [plan, artifact, open5, others2.map(({ key: key2, question: question4 }) => [key2, question4]), copy2?.revision, revision, !!live, from?.key, asked5?.reads, !!asked5, isPaneOpen()], () => [
      h("span", { class: "group" }, h("b", {}, task), plan ? `${artifact ? "plan" : "question"} ${plan.revision ? `r${plan.revision}` : ""}` : artifact?.title ?? ""),
      ...artifact ? revisions(artifact, copy2, !plan && isInterface(artifact), shell3) : [],
      plan && h("span", { class: "group" }, ...steps2(plan, shell3, jump)),
      h("span", { class: "space" }),
      after(others2, shell3),
      plan && isInterface(artifact) && button("link", () => shell3.show({ what: "artifact", task, id: artifact.id }), "Open the interface"),
      from && button("link", () => shell3.show({ what: "plan", key: from.key }), "Back to the plan"),
      h("span", { class: "ends" }, askButton(), button("link close", () => shell3.close(), "Close"))
    ]);
    if (hasNewSteps) requestAnimationFrame(() => part("steps").querySelector(".group > .step.now")?.scrollIntoView({ block: "nearest", inline: "nearest" }));
    redraw(part("done"), [plan, others2[0]?.from], () => plan ? sendBar(plan, others2[0], shell3) : []);
    const place2 = part("document");
    place2.hidden = !!copy2 || !!live;
    if (live) {
      keepTyping(part("page"), () => drawInterface(live, leavePage, (close) => {
        closePage = close;
      }));
      drawMarks(null);
      return true;
    }
    keepTyping(part("page"), () => drawPage(task, artifact, copy2, plan, item, !!asked5, state2.away, shell3));
    if (copy2) {
      drawMarks(null);
      return true;
    }
    const markdown = artifact?.copies.find((one) => one.markdown && one.revision === (plan ?? artifact).revision);
    const key = plan ? `${plan.key}/${plan.version}/${markdown?.url}` : `${task}/${artifact?.id}/${artifact?.revision}/${markdown?.url}`;
    const route = plan ? `plan/${keyOf(plan.key)}` : `document/${keyOf(task, artifact?.id ?? "")}`;
    const content = fetchBlocks(key, route, shell3);
    const where = plan ? plan.key : `${task}/${artifact?.id}`;
    const isLoading = content === void 0 && where === shownIn;
    const drawDocument = () => {
      const fresh = redraw(place2, [key, content === void 0, content === null, markdown ? null : artifact], () => {
        if (content === void 0) return [];
        const slots = { ...around(state2, task, markdown, shell3), decision: (id) => h("div", { class: "slot", "data-slot": id }) };
        return [...markdown ? [] : nothingToDraw(artifact), ...draw(content ?? [], slots)];
      });
      if (fresh) markChanged();
      if (fresh && where !== shownIn) place2.scrollTop = 0;
      shownIn = where;
      for (const one of plan?.items ?? []) {
        const slot = place2.querySelector(`[data-slot="${CSS.escape(one.id)}"]`);
        if (slot && plan) redraw(slot, [plan.sending, plan.changing, placeOf2(plan, one), timesSettled(plan, one), one, pickOf(plan, one), ownWordsOf(plan, one), nextOpen(plan, one)?.id, !!asked5], () => [decisionCard(plan, one, placeOf2(plan, one), shell3, asksAbout(one, !!asked5))]);
      }
    };
    keepTyping(place2, () => {
      if (!isLoading) drawDocument();
    });
    drawMarks(markdown && content ? key : null);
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
  var told2 = "";
  var toldOn = "";
  function name3(one) {
    return NAMES[one.part] ?? one.title;
  }
  function press(label, op = "install", kind = "go-send") {
    return button(kind, () => {
      tell3("");
      void act({ op }).then(tell3);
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
      signing === "failed" && h("p", {}, "The sign-in did not finish."),
      h("p", {}, "Claude Code opens Anthropic's page in your browser. VEGA does not see your login."),
      press("Open Claude Code's sign-in", "signin"),
      h("p", { class: "dim" }, "Or run this in a terminal of yours:"),
      command
    ];
  }
  function lost() {
    tell3(NO_ANSWER);
  }
  function tell3(why) {
    told2 = why;
    part("setup-notice").replaceChildren(...linked(why));
  }
  function list4(setup) {
    const missing2 = setup.parts.filter((one) => one.by === "vega" && (one.state === "missing" || setup.step === "working"));
    return h("ul", {}, ...missing2.map((one, at2) => row2(one, setup, missing2.slice(0, at2).some((before) => before.command === one.command))));
  }
  function row2(one, { step: step2, doing }, said2) {
    const now2 = doing?.part === one.part;
    const state2 = now2 ? "installing" : one.state === "ok" ? "ready" : "";
    const dot2 = now2 ? "dot waits" : one.state === "ok" ? "dot" : "dot none";
    return h("li", {}, h("i", { class: dot2 }), h("span", {}, h("b", {}, name3(one)), step2 === "ask" && !said2 && h("small", {}, ["vega", "service"].includes(one.part) ? one.detail : one.command)), h("small", {}, state2));
  }
  function shown2(setup) {
    const { step: step2, part: named2, why } = setup;
    if (step2 === "ask") {
      const system = setup.parts.find((one) => one.part === "system" && one.state === "missing" && one.by === "vega");
      const how = system?.command.startsWith("brew ") ? "with Homebrew" : "as the administrator you are";
      return [
        h("h1", {}, "VEGA needs a few things first"),
        h("p", {}, `It installs them in your home folder${system ? `, and the system packages ${how}` : ""}. What you already have stays as it is.`),
        list4(setup),
        press("Set up")
      ];
    }
    if (step2 === "working") {
      return [h("h1", {}, "Setting up"), list4(setup), h("p", { class: "dim" }, "You can close the window. It goes on where it stopped.")];
    }
    if (step2 === "person" && named2) {
      const command = named2.run ? code(named2.run) : h("p", {}, ...linked(named2.command));
      const opens2 = ["system", "vega"].includes(named2.part) && !!named2.run;
      if (named2.run === "claude auth login") return signIn(setup.signing, command);
      return [
        h("h1", {}, name3(named2)),
        h("p", {}, ...linked(named2.detail)),
        command,
        opens2 && press("Run it in a terminal", "terminal"),
        h("p", { class: "dim" }, `${named2.run && !opens2 ? "Run it in a terminal of yours. " : ""}This page goes on by itself once it is done.`)
      ];
    }
    if (step2 === "failed") {
      return [
        h("h1", {}, named2 ? `${name3(named2)}: this did not work` : "VEGA could not start"),
        h("p", {}, ...linked(why)),
        h("p", { class: "dim" }, "What is done stays done."),
        press("Try again")
      ];
    }
    const [plans] = setup.plans.split(" To use ");
    return [
      h("h1", {}, "VEGA is starting"),
      h("p", {}, "VEGA opens here as soon as it runs. Until then, thurbox can show its session with no status."),
      !!plans && h("p", { class: "dim" }, plans)
    ];
  }
  function drawSetup(setup) {
    document.body.dataset.mode = "setup";
    if (setup.next && VEGA_ON_THIS_MACHINE.test(setup.next)) return location.replace(setup.next);
    const now2 = `${setup.step} ${setup.part?.part ?? ""}`;
    if (told2 && (told2 === NO_ANSWER || now2 !== toldOn)) tell3("");
    toldOn = now2;
    redraw(part("setup"), setup, () => [h("div", {}, ...shown2(setup), h("p", { id: "setup-notice", role: "status" }, ...linked(told2)))]);
  }

  // src/sky.ts
  var DARK = "(prefers-color-scheme: dark)";
  var STARS = 80;
  var sheets = [...document.styleSheets].flatMap((sheet4) => [...sheet4.cssRules]);
  var darkRules = sheets.filter((rule) => rule instanceof CSSMediaRule && rule.media.mediaText === DARK);
  function isDark({ theme }) {
    return theme === "system" ? matchMedia(DARK).matches : theme === "dark";
  }
  var worn = { calm: false, theme: "system" };
  function tellLook(frame2) {
    const look2 = { vega: "look", theme: isDark(worn) ? "dark" : "light", ground: getComputedStyle(document.body).backgroundColor };
    frame2.contentWindow?.[0]?.postMessage(look2, "*");
  }
  function tellFrames() {
    part("page").querySelectorAll("iframe").forEach(tellLook);
  }
  part("page").addEventListener("load", ({ target }) => {
    if (!(target instanceof HTMLIFrameElement) || !target.hasAttribute("src")) return;
    target.classList.add("loaded");
    tellLook(target);
  }, true);
  matchMedia(DARK).addEventListener("change", tellFrames);
  function wear(look2) {
    document.body.dataset.look = look2.calm ? "calm" : "sky";
    document.documentElement.style.colorScheme = look2.theme === "system" ? "" : look2.theme;
    const shownWhen = { system: DARK, dark: "all", light: "not all" }[look2.theme];
    for (const { media } of darkRules) if (media.mediaText !== shownWhen) media.mediaText = shownWhen;
    const isChanged = look2.theme !== worn.theme;
    worn = look2;
    if (isChanged) tellFrames();
  }
  function scatterStars() {
    let seed = 7;
    const next3 = () => (seed = seed * 16807 % 2147483647) / 2147483647;
    const star2 = () => `${(next3() * 100).toFixed(1)}vw ${(next3() * 62).toFixed(1)}vh 0 ${next3() > 0.85 ? 0.6 : 0}px rgba(245, 230, 224, ${(0.12 + next3() * 0.5).toFixed(2)})`;
    const first = h("i");
    first.style.boxShadow = Array.from({ length: STARS }, star2).join(",");
    part("stars").replaceChildren(first);
  }

  // src/settings.ts
  var RELEASE2 = /^\d+\.\d+\.\d+$/;
  var APP = /^#app=(\d{1,5}\.\d{1,5}\.\d{1,5})$/.exec(location.hash)?.[1] ?? "";
  var THEMES = [["system", "System"], ["light", "Light"], ["dark", "Dark"]];
  var PACES = [["on", "On"], ["slower", "Slower"], ["off", "Off"]];
  var PLANS = [["thurstack", "thurstack"], ["plan-mode", "Claude Code's plan mode"], ["none", "The agent's own way"]];
  var WAITS = { on: ["10 minutes", "1 hour", "7 days"], slower: ["1 day", "7 days", "30 days"] };
  var panel = null;
  var isOpen3 = false;
  var wasRead = false;
  function isOlder(one, other) {
    const figures2 = (version) => version.split(".").map(Number);
    const theirs = figures2(other);
    const [mine = 0, its = 0] = figures2(one).map((figure, at2) => [figure, theirs[at2] ?? 0]).find(([ours, yours]) => ours !== yours) ?? [];
    return mine < its;
  }
  function versionsOf({ version }) {
    if (!APP) return `VEGA ${version}`;
    return `VEGA ${version} · app ${APP}${RELEASE2.test(version) && isOlder(APP, version) ? ", older than VEGA" : ""}`;
  }
  function whatIsCleaned({ pace, read: read3, endsSessions, removesOutput, removesWorkers, whyNoWorkerGoes }) {
    if (pace === "off") return "VEGA cleans nothing by itself.";
    if (!read3) return "VEGA reads what goes when.";
    const [session, output, worker] = WAITS[pace];
    const goes = `A finished worker and its checkout go ${worker} after its work, when nothing is lost with them.`;
    const lines = [
      endsSessions && `The session of a finished worker ends after ${session}.`,
      endsSessions === false && "VEGA ends no session by itself now: the Fleet that runs cannot do it without cutting off a message.",
      removesOutput && `What Cargo built for a finished worker goes ${output} after its work, or sooner when the disk is nearly full, once its session has ended.`,
      !removesOutput ? "Its checkout stays." : removesWorkers ? goes : whyNoWorkerGoes
    ];
    return lines.filter(Boolean).join(" ");
  }
  function setting(name4, control, show2, actionFor, tell4) {
    const refusal = h("p", { class: "refusal", role: "alert" });
    let kept3;
    let chosen2 = null;
    let lastSave = Promise.resolve();
    const showNow = () => show2(chosen2 ? chosen2.value : kept3);
    return {
      row: h("div", {}, h("div", { class: "setting" }, h("span", { "aria-hidden": "true" }, name4), control), refusal),
      draw(saved) {
        kept3 = saved;
        if (chosen2?.isSaved) chosen2 = null;
        showNow();
      },
      forgetRefusal: () => refusal.replaceChildren(),
      async choose(value) {
        const mine = { value, isSaved: false };
        chosen2 = mine;
        showNow();
        const save = lastSave.then(() => act(actionFor(value)));
        lastSave = save;
        const why = await save;
        if (chosen2 !== mine) return;
        if (why) chosen2 = null;
        mine.isSaved = true;
        refusal.textContent = why && `Not saved. ${why}`;
        showNow();
        if (why && !isOpen3) tell4(`${name4}: not saved. ${why}`);
      }
    };
  }
  function switches(name4, all, actionFor, tell4) {
    const presses = all.map(([value, words3]) => button("switch", () => void made.choose(value), words3));
    const show2 = (now2) => presses.forEach((press2, at2) => press2.setAttribute("aria-pressed", String(all[at2]?.[0] === now2)));
    const made = setting(name4, h("div", { class: "switches", role: "group", "aria-label": name4 }, ...presses), show2, actionFor, tell4);
    return made;
  }
  function list5(name4, actionFor, tell4) {
    const field2 = h("select", { "aria-label": name4, change: () => void made.choose(field2.value) });
    let offered2 = [];
    const show2 = (now2) => {
      const all = offered2.some(([value]) => value === now2) ? offered2 : [[now2, now2], ...offered2];
      redraw(field2, all, () => all.map(([value, words3]) => h("option", { value }, words3)));
      field2.value = now2;
    };
    const made = setting(name4, field2, show2, actionFor, tell4);
    return { ...made, offer: (all) => void (offered2 = all) };
  }
  function whyNotRead(settings) {
    if (!settings) return "VEGA reads this.";
    if (settings.trouble) return `Fleet did not answer when VEGA last asked: ${settings.trouble}`;
    return settings.agent === null ? "Fleet does not show VEGA's own Task, so these cannot be set here." : "";
  }
  function ofPhone(settings) {
    if (!settings) return [h("p", {}, "VEGA reads this.")];
    const command = h("code", {}, "vega set address");
    if (settings.isAddressBroken) return [h("p", {}, "VEGA cannot read the address it keeps. In a terminal, ", command, " sets it again.")];
    if (!settings.address) return [h("p", {}, "VEGA opens on this computer only. In a terminal, ", command, " opens it on your phone too.")];
    const how = APP ? ["The app keeps the address it opens on its first screen: go back to it. Notices are in Android's settings of the app."] : ["Change it in a terminal with ", command, ". It counts once VEGA starts again."];
    return [h("p", { class: "address" }, settings.address), h("p", {}, ...how)];
  }
  function group(title2, ...inside) {
    return h("section", {}, h("h3", {}, title2), ...inside);
  }
  function build(place2, showCleaned2, { close, tell: tell4 }) {
    const theme = switches("Colours", THEMES, (theme2) => ({ op: "look", theme: theme2 }), tell4);
    const calm = switches("Sky and motion", [[false, "On"], [true, "Calm"]], (calm2) => ({ op: "look", calm: calm2 }), tell4);
    const agent = list5("Agent", (agent2) => ({ op: "workers", agent: agent2 }), tell4);
    const plans = list5("Plans made with", (plans2) => ({ op: "plans", with: plans2 }), tell4);
    const pace = switches("Finished workers", PACES, (pace2) => ({ op: "clean", pace: pace2 }), tell4);
    const [notRead, hint, phone, versions] = [h("p"), h("p"), h("div"), h("p", { class: "versions" })];
    const workers = h("div", {}, agent.row, plans.row, hint);
    const means = h("p", { role: "status" });
    plans.offer(PLANS);
    place2.replaceChildren(
      h("div", { class: "head" }, h("b", {}, "Settings"), button("link", close, CLOSE)),
      group("Look", theme.row, calm.row),
      group("New workers", notRead, workers),
      group("Clean up", pace.row, means, button("link", showCleaned2, "What was cleaned")),
      group("On your phone", phone),
      versions
    );
    return {
      open() {
        place2.scrollTop = 0;
        for (const one of [theme, calm, agent, plans, pace]) one.forgetRefusal();
      },
      draw(state2) {
        const { look: look2, cleaning, settings } = state2;
        theme.draw(look2.theme);
        calm.draw(look2.calm);
        pace.draw(cleaning.pace);
        say(means, whatIsCleaned(cleaning));
        say(notRead, whyNotRead(settings));
        notRead.hidden = !notRead.textContent;
        const isKnown2 = !!settings && settings.agent !== null && settings.plans !== null;
        workers.hidden = !isKnown2;
        if (isKnown2) {
          agent.offer(settings.agents.map((one) => [one, one]));
          agent.draw(settings.agent ?? "");
          plans.draw(settings.plans ?? "");
        }
        const isPlanMode = settings?.plans === "plan-mode";
        redraw(hint, isPlanMode, () => ["Counts for the next worker. Those at work go on as they are.", ...isPlanMode ? [" Plan mode also needs ", h("code", {}, "vega plan-mode on"), " in a terminal."] : []]);
        redraw(phone, settings && [settings.address, settings.isAddressBroken], () => ofPhone(settings));
        say(versions, versionsOf(state2));
      }
    };
  }
  function say(line3, words3) {
    if (line3.textContent !== words3) line3.textContent = words3;
  }
  function drawSettings(state2, isShown, showCleaned2, shell3) {
    const place2 = part("settings");
    place2.hidden = !isShown;
    const isOpened = isShown && !isOpen3;
    const isForgotten = wasRead && !state2.settings;
    isOpen3 = isShown;
    wasRead = !!state2.settings;
    if (!isShown) return;
    panel ??= build(place2, showCleaned2, shell3);
    panel.draw(state2);
    if (isOpened) panel.open();
    if (!isOpened && !isForgotten) return;
    void act({ op: "settings" }).then((why) => why && shell3.tell(why));
  }

  // src/shelf.ts
  var AT_MOST = 4;
  var TIME_TO_SEE2 = 7e3;
  var known2 = /* @__PURE__ */ new Set();
  var landed = /* @__PURE__ */ new Set();
  var ticking = "";
  var tiles = /* @__PURE__ */ new Map();
  function tileOf(request2) {
    return tiles.get(request2);
  }
  function nameOf2({ request: request2, at: at2 }) {
    return `${request2}
${at2}`;
  }
  function isTrivial({ look: look2, marked: marked2 }) {
    return !look2 && !marked2;
  }
  function noticeNewTrifles(things, again) {
    const fresh = things.find((thing) => isTrivial(thing) && thing.at > performance.timeOrigin && !known2.has(nameOf2(thing)));
    for (const thing of things) known2.add(nameOf2(thing));
    if (!fresh) return;
    const mine = ticking = nameOf2(fresh);
    setTimeout(() => {
      if (ticking !== mine) return;
      ticking = "";
      again();
    }, TIME_TO_SEE2);
  }
  function tick(trifle) {
    return h("span", { class: "trifle", role: "status" }, h("i", { class: "spark" }), h("span", {}, `${trifle.title}: ${trifle.ended}`));
  }
  function drawShelf(state2, shell3, showEarlier2) {
    const place2 = part("shelf");
    const things = state2.finished.map((one) => thingOf(one, state2));
    const well = things.filter(wentWell);
    noticeNewTrifles(well, shell3.redraw);
    const made = things.filter((thing) => !thing.opened && thing.isMade).sort((a, b) => Number(b.marked) - Number(a.marked));
    const more = made.length - AT_MOST;
    const trifle = well.find((thing) => nameOf2(thing) === ticking);
    const items2 = made.slice(0, AT_MOST).map((thing) => [[inWords(thing), thing.look, thing.marked, thing.at], () => tile(thing, true, shell3)]);
    if (more > 0) items2.push([more, () => button("link", showEarlier2, `and ${more} more`)]);
    if (trifle) items2.push([nameOf2(trifle), () => tick(trifle)]);
    keepEach(place2, items2);
    place2.hidden = !items2.length;
    tiles.clear();
    if (!isInSight(place2)) return;
    made.slice(0, AT_MOST).forEach((thing, at2) => {
      const tile2 = place2.children[at2];
      if (tile2) tiles.set(thing.request, tile2);
      land(thing, tile2);
    });
  }
  function land(thing, on) {
    if (thing.at <= performance.timeOrigin || landed.has(nameOf2(thing)) || !(on instanceof HTMLElement)) return;
    landed.add(nameOf2(thing));
    play(on, "land");
    const shown3 = on.querySelector(".picture");
    if (shown3) play(shown3, "lit");
  }

  // src/sheet.ts
  var KEYS = [
    ["A B C", "answer"],
    ["O", "your own words"],
    ["Enter", "open the plan"],
    ["← →", "previous, next"],
    ["S", "not now"],
    ["/", "tell VEGA"],
    ["W", "workers"],
    ["N", "earlier"],
    ["Esc", "close, or stop VEGA"],
    ["Ctrl K", "everything else"],
    ["?", "these keys"]
  ];
  var sheet3 = part("sheet");
  var hearKey = () => {
  };
  var isPressedBeside = false;
  var left = null;
  var onClosed = () => {
  };
  function giveBack2() {
    const { field: field2, from, to } = left ?? {};
    left = null;
    field2?.focus({ preventScroll: true });
    if (typeof from === "number") field2?.setSelectionRange(from, to ?? from);
  }
  function shut(then) {
    sheet3.close();
    giveBack2();
    then?.();
    onClosed();
  }
  sheet3.addEventListener("pointerdown", ({ target }) => isPressedBeside = target === sheet3);
  sheet3.addEventListener("click", ({ target }) => target === sheet3 && isPressedBeside && shut());
  sheet3.addEventListener("cancel", (event) => {
    event.preventDefault();
    shut();
  });
  sheet3.addEventListener("keydown", (event) => {
    event.stopPropagation();
    const isEscape = event.key === "Escape" && !event.isComposing;
    if (!isEscape && !isPaletteKey(event)) return hearKey(event);
    event.preventDefault();
    if (isEscape || !event.repeat) shut();
  });
  function whenSheetCloses(then) {
    onClosed = then;
  }
  function isSheetOpen() {
    return sheet3.open;
  }
  function isPaletteKey({ key, code: code2, ctrlKey, metaKey, altKey, shiftKey }) {
    const isK = /^[a-z]$/i.test(key) ? key.toLowerCase() === "k" : code2 === "KeyK";
    return isK && (ctrlKey || metaKey) && !altKey && !shiftKey;
  }
  function open3(label, inside, hear) {
    hearKey = hear;
    sheet3.setAttribute("aria-label", label);
    sheet3.replaceChildren(inside);
    const { activeElement: field2 } = document;
    if (isField(field2)) {
      left = { field: field2, from: field2.selectionStart, to: field2.selectionEnd };
      field2.blur();
    }
    sheet3.showModal();
  }
  function showKeys() {
    const keys = KEYS.map(([key, does]) => h("span", {}, h("kbd", {}, key), does));
    open3("Keys", h("div", { class: "keys", tabindex: "-1" }, ...keys), ({ key, repeat }) => key === "?" && !repeat && shut());
  }
  function showPalette(deeds2, named2) {
    let marked2 = 0;
    let found = deeds2;
    const list6 = h("div", { id: "deeds", role: "listbox", "aria-label": "What the window can do, and Tasks" });
    const none = h("p", { role: "status" });
    const field2 = h("input", {
      type: "text",
      role: "combobox",
      autocomplete: "off",
      placeholder: "Everything else: type what you look for",
      "aria-label": "Search what the window can do, and Tasks",
      "aria-controls": list6.id,
      input: () => mark(0)
    });
    const run2 = (deed) => {
      if (deed) shut(deed.run);
    };
    const mark = (at2) => {
      const typed = field2.value.trim();
      found = [...deeds2.filter(({ name: name4 }) => name4.toLowerCase().includes(typed.toLowerCase())), ...typed ? named2(typed) : []];
      marked2 = found.length ? (at2 + found.length) % found.length : 0;
      const options = found.map(
        (deed, place2) => h(
          "div",
          { id: `deed-${place2}`, role: "option", "aria-selected": String(place2 === marked2), click: () => run2(deed) },
          h("span", {}, deed.name),
          deed.key && h("kbd", {}, deed.key)
        )
      );
      list6.replaceChildren(...options);
      none.textContent = options.length ? "" : "Nothing by that name.";
      field2.setAttribute("aria-expanded", String(options.length > 0));
      field2.setAttribute("aria-activedescendant", options.length ? `deed-${marked2}` : "");
      options[marked2]?.scrollIntoView({ block: "nearest" });
    };
    mark(0);
    open3("Everything else", h("div", { class: "palette" }, field2, list6, none), (event) => {
      const moves = {
        ArrowDown: () => mark(marked2 + 1),
        ArrowUp: () => mark(marked2 - 1),
        Enter: () => run2(found[marked2])
      };
      const move2 = moves[event.key];
      if (!move2 || event.isComposing) return;
      event.preventDefault();
      move2();
    });
  }

  // src/used.ts
  var AT_MOST_EVERY = 3e4;
  var INPUTS2 = ["keydown", "pointerdown", "pointermove", "wheel"];
  function isStillPointer(event) {
    return event instanceof PointerEvent && event.type === "pointermove" && !event.movementX && !event.movementY;
  }
  function tellWhenUsed() {
    let toldAt = -Infinity;
    const tell4 = (event) => {
      const { mode } = document.body.dataset;
      const isInUse2 = !document.hidden && !!mode && mode !== "setup" && !isStillPointer(event);
      if (!isInUse2 || performance.now() - toldAt < AT_MOST_EVERY) return;
      toldAt = performance.now();
      void act({ op: "used" });
    };
    for (const input of INPUTS2) window.addEventListener(input, tell4, { capture: true, passive: true });
  }

  // src/app.ts
  var LONG_PASTE = 600;
  var PAUSE_IN_TYPING = 1500;
  var EXAMPLE = "Tell VEGA, for example: fix the login loop in my web shop";
  var box = part("box");
  var told3 = "";
  var lastKeyForPage = -PAUSE_IN_TYPING;
  var state = null;
  var open4 = { what: "nothing" };
  var pasted = [];
  var OWN = [{ name: "raw", about: "open this conversation in Claude's own screen", run: askWhy }];
  var shell2 = {
    show(next3) {
      open4 = next3;
      forget2();
      closePop();
      render();
      if (next3.what === "earlier" || next3.what === "settings" || next3.what === "thing" || next3.what === "crew") {
        return part(next3.what).focus({ preventScroll: true });
      }
      const plan = planOpen();
      const now2 = plan?.items.find((item) => answer(plan, item) === null);
      if (plan && now2 && plan.items.some((item) => answer(plan, item) !== null)) goTo2(plan, now2.id);
      part("document").focus({ preventScroll: true });
    },
    close() {
      const isLeavingSettings = open4.what === "settings";
      const isLeavingWorker = open4.what === "crew" && part("crew").contains(document.activeElement);
      if (open4.what === "plan" || open4.what === "artifact") markStill();
      open4 = { what: "nothing" };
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
        return shell2.tell("Your words are not in the answer yet: press Enter, or empty the box.");
      }
      const said2 = plan.approves && item ? answerInWords(plan, item) : plan.items.length === 1 ? "1 decision" : `${plan.items.length} decisions`;
      const send2 = { op: "send", plan: plan.key, version: plan.version, answers: answers(plan) };
      shell2.close();
      void take(shell2, plan.key, `${said2} · ${plan.request}`, [send2]);
    },
    tell(why) {
      told3 = why;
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
    }
  };
  function planOpen() {
    const { what } = open4;
    return what === "plan" ? state?.plans.find((plan) => open4.what === "plan" && plan.key === open4.key) : void 0;
  }
  function moveOn(plan, item) {
    const left2 = nextOpen(plan, item);
    if (left2) openDecision(plan, left2.id);
    render();
    if (left2) focusDecision(left2.id);
  }
  function closePop() {
    part("pop").hidden = true;
  }
  function askWhy(said2) {
    const leave2 = (why) => {
      closePop();
      void act({ op: "raw", why }).then(shell2.tell);
    };
    if (said2) return leave2(said2);
    shell2.pop(
      h("b", {}, "What do you miss here?"),
      h("small", { class: "dim" }, "The answer is kept in Fleet, on VEGA's own Task. Then Claude's own screen opens in its terminal."),
      ...["typing", "reading", "something else"].map(
        (why) => button("entry", () => leave2(why), h("i", { class: "dot" }), h("span", {}, why.charAt(0).toUpperCase() + why.slice(1)))
      )
    );
  }
  function showEarlier() {
    if (open4.what === "earlier") shell2.close();
    else shell2.show({ what: "earlier" });
  }
  function showCleaned() {
    shell2.show({ what: "earlier" });
    openCleaned();
  }
  function showSettings() {
    if (open4.what === "settings") shell2.close();
    else shell2.show({ what: "settings" });
  }
  function showWorkers() {
    if (open4.what === "crew") shell2.close();
    else shell2.show({ what: "crew", worker: null });
  }
  function isDeckShown() {
    return open4.what === "nothing" && document.body.dataset.mode === "quiet";
  }
  function deeds() {
    return [
      ...isDeckShown() ? deckDeeds(shell2) : [],
      ...isReviewing() ? [] : [{ name: "Workers", key: "W", run: showWorkers }],
      { name: "Earlier: what was made and said", key: "N", run: () => shell2.show({ what: "earlier" }) },
      { name: "Settings: look, new workers, clean up, phone", run: () => shell2.show({ what: "settings" }) },
      { name: "What was cleaned", run: showCleaned },
      { name: "Keys", key: "?", run: showKeys },
      { name: "Open this conversation in Claude's own screen", run: () => askWhy("") }
    ];
  }
  function tasksNamed(typed) {
    const workers = isReviewing() ? [] : state?.workers ?? [];
    return workers.filter(({ name: name4 }) => name4.toLowerCase().includes(typed.toLowerCase())).map((worker) => ({ name: `${worker.name} · ${stateOf(worker)}`, run: () => shell2.show({ what: "crew", worker: worker.name }) }));
  }
  function isReviewing() {
    return open4.what === "plan" || open4.what === "artifact";
  }
  function mayBeTyping() {
    const active = document.activeElement;
    return (isField(active) || active instanceof HTMLIFrameElement) && active.checkVisibility();
  }
  function showTold() {
    const notice = part("notice");
    if (notice.dataset.told !== told3) {
      notice.dataset.told = told3;
      notice.replaceChildren(...told3 ? [h("span", {}, ...linked(told3)), button("link", readAll, "Read all")] : []);
    }
    fitNotice();
  }
  function fitNotice() {
    const [text2, press2] = part("notice").children;
    if (!text2 || !(press2 instanceof HTMLElement)) return;
    press2.hidden = true;
    press2.hidden = text2.scrollHeight <= text2.clientHeight + 1;
  }
  function isReadingAll() {
    const pop = part("pop");
    return !pop.hidden && !!pop.querySelector(".told");
  }
  function readAll() {
    shell2.pop(h("p", { class: "told" }, ...linked(told3)));
    const below = [part("sent"), part("done")].filter(isInSight).map((one) => one.getBoundingClientRect().top);
    const pop = part("pop");
    pop.style.maxHeight = `${Math.min(...below) - pop.getBoundingClientRect().top - 8}px`;
  }
  function placesOfAnswers() {
    return ["#calls .choice", "#review .opt"].map((answers2) => {
      const inSight = [...document.querySelectorAll(answers2)].filter(isInSight);
      return inSight.map((one) => Math.round(one.getBoundingClientRect().top)).join();
    });
  }
  function minding(change) {
    const before = placesOfAnswers();
    change();
    const after2 = placesOfAnswers();
    if (before.some((place2, at2) => place2 && after2[at2] && place2 !== after2[at2])) markMoved();
  }
  function actInWindow() {
    hearKeys();
    lastKeyForPage = -PAUSE_IN_TYPING;
  }
  function isMeantForLostPage(event) {
    if (event.key === "Escape") lastKeyForPage = -PAUSE_IN_TYPING;
    const isShortcut = (event.ctrlKey || event.metaKey || event.altKey) && !event.getModifierState("AltGraph");
    const writes2 = event.key.length === 1 || ["Enter", "Tab"].includes(event.key) || event.key.startsWith("Arrow");
    const isWriting = writes2 && !isShortcut && !isField(event.target);
    const isMeant = isWriting && performance.now() - lastKeyForPage < PAUSE_IN_TYPING;
    if (isMeant) lastKeyForPage = performance.now();
    return isMeant;
  }
  function isForList(event) {
    return event.target instanceof HTMLSelectElement && event.key !== "Escape" && !event.ctrlKey && !event.metaKey;
  }
  function render() {
    if (isSheetOpen() || isPressing()) return;
    const wasInPage = document.activeElement instanceof HTMLIFrameElement;
    const wasTyping = mayBeTyping();
    minding(() => {
      keepingTheStar(draw3);
      fitNotice();
    });
    if (wasTyping && !mayBeTyping()) hearNoKeys();
    if (wasInPage && !mayBeTyping()) lastKeyForPage = performance.now();
    const plan = planOpen();
    if (plan) focusWayOn(plan);
  }
  function draw3() {
    if (!state) return;
    wear(state.look);
    const others2 = calls(state, shell2).filter((one) => open4.what !== "plan" || one.key !== open4.key);
    if (isReviewing() && !drawReview(state, open4, others2, shell2)) open4 = { what: "nothing" };
    const reviewing = isReviewing();
    if (!reviewing) {
      leavePage();
      leaveReader();
    }
    document.body.dataset.mode = reviewing ? "review" : "quiet";
    const { workers } = state;
    drawSessions(workers, (worker) => shell2.show({ what: "crew", worker }));
    if (open4.what === "thing" && !isFinished(state, open4.request)) open4 = { what: "nothing" };
    drawCrew(state, open4.what === "crew" ? open4 : null, shell2);
    drawDeck(state, shell2);
    drawEarlier(state, open4.what === "earlier", shell2);
    drawCleaned(state);
    drawSettings(state, open4.what === "settings", showCleaned, shell2);
    drawThing(state, open4.what === "thing" ? open4.request : null, shell2);
    drawShelf(state, shell2, showEarlier);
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
  var atWork = null;
  var hasOrdered = false;
  var NAME_ARRIVES_AFTER = 400;
  var toldStuck = /* @__PURE__ */ new Set();
  function tellStuck(stuck2) {
    for (const name4 of toldStuck) if (!stuck2.includes(name4)) toldStuck.delete(name4);
    for (const name4 of stuck2) {
      const glyph = open4.what === "nothing" ? glyphOf(name4) : null;
      if (toldStuck.has(name4) || atWork && !glyph) continue;
      toldStuck.add(name4);
      if (atWork && glyph) play(glyph, "alarm");
    }
  }
  function sendOffTheNew(now2) {
    if (!isKnown(now2)) return;
    tellStuck(now2.workers.filter(needsStart).map(({ name: name4 }) => name4));
    const unfinished = now2.workers.filter(({ mark, lead }) => !["done", "replaced"].includes(mark) && !lead);
    const started = atWork && unfinished.find(({ name: name4, mark }) => mark !== "stuck" && !atWork?.has(name4));
    const isNameFlying = !!started && hasOrdered && isInSight(starOfVega());
    if (isNameFlying) flyName(started.name, box);
    showMoments(!!atWork && open4.what === "nothing", isNameFlying ? NAME_ARRIVES_AFTER : 0, tileOf);
    atWork = new Set(unfinished.map(({ name: name4 }) => name4));
    hasOrdered ||= !!now2.asking;
  }
  function isFinished({ finished: finished2 }, request2) {
    return finished2.some((one) => one.request === request2);
  }
  var looked = "";
  function tellWhatYouSee({ finished: finished2, news }) {
    if (document.hidden) return;
    const earlier = open4.what === "earlier";
    const isSeen2 = (one) => open4.what === "thing" ? one.request === open4.request : earlier && !one.marked && isFinishedWorkInView();
    const seen = finished2.filter((one) => !one.opened && isSeen2(one)).map(({ request: request2, at: at2, limits }) => ({ request: request2, at: at2, limits }));
    const now2 = seen.length || earlier && news ? JSON.stringify([seen, earlier, news]) : "";
    if (now2 === looked) return;
    looked = now2;
    if (now2) void act({ op: "looked", seen, earlier }).then(shell2.tell);
  }
  function isAsking2(now2) {
    return now2.asking !== "" || now2.queued.length > 0;
  }
  function stop() {
    void act({ op: "stop" }).then(shell2.tell);
  }
  function dismiss(answer2) {
    void act({ op: "dismiss", answer: answer2 }).then(shell2.tell);
  }
  function drawStrip(now2) {
    const { asking: asking2, queued, busy, stopping } = now2;
    const line3 = (words3, how) => h("div", {}, h("q", {}, ...linked(words3)), h("span", {}, how));
    redraw(part("strip"), [asking2, queued, busy, stopping], () => [
      asking2 && line3(asking2, stopping ? "VEGA is stopping" : "VEGA is working on it"),
      ...queued.map(({ text: text2 }) => line3(text2, "comes next")),
      asking2 && busy && button("link", stop, "Stop · Esc")
    ]);
    part("strip").hidden = !isAsking2(now2);
  }
  function drawAnswers({ answers: shown3 }) {
    redraw(
      part("answer"),
      shown3,
      () => shown3.toReversed().map(({ id, who, text: text2, blocks: blocks2 }) => {
        const words3 = blocks2?.length ? draw(blocks2, {}) : [h("p", {}, ...linked(text2))];
        return h("div", {}, h("div", { class: `said ${who}` }, ...words3), button("link", () => dismiss(id), "Dismiss"));
      })
    );
    part("answer").hidden = !shown3.length;
    markTextAbove();
  }
  function markTextAbove() {
    part("answer").classList.toggle("scrolled", part("answer").scrollTop > 0);
  }
  function drawUnder() {
    if (!state) return;
    const said2 = state.agent === "raw" ? `The conversation is open in Claude's own screen: fleet attach ${state.task}. It comes back here when you leave it.` : state.agent === "starting" ? "VEGA is starting. You can type already." : state.fleetError ? `Fleet does not answer: ${state.fleetError}` : isReviewing() ? "" : state.away;
    part("under").hidden = !said2;
    redraw(part("under"), said2, () => linked(said2));
  }
  function drawChips() {
    part("chips").replaceChildren(
      ...pasted.map(
        (text2, at2) => button("", () => {
          pasted = pasted.filter((_, one) => one !== at2);
          drawChips();
        }, `pasted text · ${count(text2.split("\n").length, "line")}, sent whole ×`)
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
    const list6 = offered();
    marked = Math.min(marked, Math.max(0, list6.length - 1));
    part("slash").hidden = !list6.length;
    part("slash").replaceChildren(
      ...list6.map(
        (command, at2) => button(at2 === marked ? "on" : "", () => run(command), h("b", {}, `/${command.name}`), h("span", {}, command.about))
      )
    );
  }
  function run(command) {
    if (command.run) {
      empty();
      command.run("");
    } else {
      void say2(`/${command.name}`);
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
  function holdWords(isHeld) {
    box.readOnly = part("chips").inert = isHeld;
  }
  function holdFiles(isHeld) {
    part("files").inert = part("attach").disabled = isHeld;
  }
  async function waitForFiles() {
    holdWords(true);
    shell2.tell("");
    const why = await filesHere();
    holdWords(false);
    return why;
  }
  async function say2(typed) {
    if (box.readOnly) return;
    const text2 = [typed.trim(), ...pasted].filter(Boolean).join("\n\n");
    if (!text2 && !hasFiles()) return;
    const missing2 = hasFiles() ? await waitForFiles() : "";
    const files = idsOfFiles();
    if (missing2 || !text2 && !files.length) return shell2.tell(missing2);
    if (files.length) return sayWithFiles(text2, files);
    const kept3 = { typed, pasted };
    empty();
    const why = await act({ op: "say", text: text2 });
    shell2.tell(why);
    if (why && !box.value) {
      box.value = kept3.typed;
      pasted = kept3.pasted;
      fit();
      drawChips();
    }
  }
  async function sayWithFiles(text2, files) {
    holdWords(true);
    holdFiles(true);
    const why = await act({ op: "say", text: text2, files });
    holdWords(false);
    holdFiles(false);
    shell2.tell(why);
    if (why) return;
    forgetFiles(files);
    empty();
  }
  box.addEventListener("input", () => {
    marked = 0;
    fit();
    drawSlash();
  });
  takeFiles((why) => shell2.tell(why));
  box.addEventListener("paste", (event) => {
    const text2 = event.clipboardData?.getData("text") ?? "";
    if (box.readOnly || event.defaultPrevented || text2.length <= LONG_PASTE) return;
    event.preventDefault();
    pasted.push(text2);
    drawChips();
  });
  box.addEventListener("keydown", (event) => {
    const list6 = offered();
    if (event.isComposing) return;
    if (list6.length && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      event.preventDefault();
      marked = (marked + (event.key === "ArrowDown" ? 1 : list6.length - 1)) % list6.length;
      drawSlash();
    } else if (event.key === "ArrowUp" && !box.value) {
      event.preventDefault();
      box.value = state?.log.findLast((entry) => entry.who === "you")?.text ?? "";
      fit();
    } else if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      const command = list6[marked];
      const [ours, said2] = ownCommand(OWN, box.value);
      if (command) run(command);
      else if (ours) {
        empty();
        ours(said2);
      } else void say2(box.value);
    }
  });
  followPresses(() => {
    minding(showTold);
    render();
  });
  window.addEventListener("resize", () => {
    fitNotice();
    if (told3 && isReadingAll()) readAll();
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
    const isReady2 = !!state && document.body.dataset.mode !== "setup";
    if (isPaletteKey(event) && isReady2) {
      event.preventDefault();
      return event.repeat ? void 0 : showPalette(deeds(), tasksNamed);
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
    if (event.key === "?" && isSign && isReady2) return event.repeat ? void 0 : showKeys();
    if (isDeck && deckByKey(event, shell2)) return;
    if (event.key.toLowerCase() === "w" && isPlain) return part("pop").hidden ? showWorkers() : closePop();
    if (event.key.toLowerCase() === "n" && isPlain && part("pop").hidden) return showEarlier();
    if (event.key !== "Escape" || event.repeat) return;
    if (!part("pop").hidden) closePop();
    else if (stopWriting(shell2)) return;
    else if (closePane()) return;
    else if (open4.what !== "nothing") shell2.close();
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
    true
  );
  part("answer").addEventListener("scroll", markTextAbove);
  part("earlier-work").addEventListener("toggle", render, true);
  part("to-earlier").addEventListener("click", showEarlier);
  part("to-settings").addEventListener("click", showSettings);
  part("earlier-close").addEventListener("click", shell2.close);
  document.addEventListener("pointerdown", actInWindow, true);
  followPulls(shell2);
  whenSheetCloses(render);
  scatterStars();
  followSessions(showWorkers);
  follow(
    (now2) => {
      if (now2.setup) return drawSetup(now2.setup);
      state = now2;
      if (part("notice").dataset.lost) {
        delete part("notice").dataset.lost;
        shell2.tell("");
      }
      render();
      if (isKnown(now2)) open2(now2, !calls(now2, shell2).length);
    },
    () => {
      if (document.body.dataset.mode === "setup") return lost();
      forgetWhatOthersEntered();
      part("notice").dataset.lost = "yes";
      shell2.tell("VEGA does not answer. This window waits for it.");
    }
  );
})();
