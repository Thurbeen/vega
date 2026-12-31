import { TIME_TO_SEE } from "./cards.ts";
import { button, h, part } from "./dom.ts";
import { linked } from "./links.ts";
import { isElsewhere, isLinuxWebKit } from "./place.ts";
import { act, type Interface, keyOf, openInterface, openOutside, type Yes } from "./server.ts";
import type { Artifact } from "./types.ts";

const LOOKS_AGAIN = { outside: 0, silent: 3000, forbids: 15_000, leaves: 15_000, refused: 3000 };

type Live = Artifact & { live: string };
type Keep = (close: () => void) => void;
type Missing = "silent" | "forbids" | "leaves";

const words: Record<Missing, { title: string; why: (host: string) => string; ask: string; message: (url: string) => string }> = {
  silent: {
    title: "Its server does not answer",
    why: (host) => `VEGA asked ${host} and got nothing.`,
    ask: "Ask its worker",
    message: (url) => `VEGA cannot show your interface: ${url} does not answer. Start its server again at this address, detached from your session, and keep what I entered.`,
  },
  forbids: {
    title: "Its server forbids a frame",
    why: () => "It opens in your browser as it is. To show it here, its server allows http://127.0.0.1:* in frame-ancestors and sends no X-Frame-Options.",
    ask: "Ask its worker to allow it",
    message: (url) => `VEGA cannot show your interface: ${url} forbids to be framed. Allow http://127.0.0.1:* in frame-ancestors and send no X-Frame-Options.`,
  },
  leaves: {
    title: "Its server leads to another address",
    why: (host) => `VEGA shows only ${host}, and its server redirects to somewhere else.`,
    ask: "Ask its worker to stay there",
    message: (url) => `VEGA cannot show your interface: ${url} redirects to another address. Redirect to a path alone, such as /app, and never to localhost.`,
  },
};

const SANDBOX = "allow-scripts allow-same-origin allow-forms";
const AGAIN = "Ask again";
const asked = new Map<string, string>();
let current: Live | null = null;

export function isInterface(artifact: Artifact | undefined): artifact is Live {
  return !!artifact?.live;
}

function inBrowser(url: string): HTMLElement {
  return h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
}

function tell({ task, id }: Artifact, text: string): Promise<string> {
  return act({ op: "comment", task, artifact: id, revision: current?.revision ?? 0, exchange: null, quote: "", text });
}

async function finish(artifact: Artifact, url: string): Promise<string> {
  const text = `I am done with your interface at ${url}. Stop its server, and keep the files it saved.`;
  const revision = current?.revision ?? 0;
  return (await tell(artifact, text)) || act({ op: "finish", task: artifact.task, artifact: artifact.id, revision });
}

function doneWithIt(artifact: Artifact, url: string): Node[] {
  const refusal = h("span", { class: "refusal", role: "status" });
  const press = button("link", async () => {
    press.disabled = true;
    refusal.textContent = await finish(artifact, url);
    press.disabled = false;
  }, "Done with it");
  return [refusal, press];
}

function whose(artifact: Artifact, url: string, more = "", ...ways: Node[]): Node {
  const { task } = artifact;
  const rest = `, served at ${new URL(url).host}. Live, not a copy. It reaches what a browser tab reaches, but not this window, and nothing in it is an answer to VEGA.${more}`;
  return h("p", {}, h("span", {}, h("b", {}, `The interface of worker ${task}`), rest), ...ways, ...doneWithIt(artifact, url), inBrowser(url));
}

function atAnotherAddress(artifact: Artifact, url: string, why: string, ...ways: Node[]): HTMLElement {
  return h("div", { class: "missing", "data-found": "outside" }, h("h2", {}, "This interface is at another address"), h("p", {}, why), h("div", { class: "ways" }, ...ways, inBrowser(url), ...doneWithIt(artifact, url)));
}

function onceSeen(press: HTMLButtonElement): HTMLButtonElement {
  press.disabled = true;
  setTimeout(() => { press.disabled = false; }, TIME_TO_SEE);
  return press;
}

function drawOutside(about: HTMLElement, artifact: Live, url: string, keep: Keep): void {
  const { host } = new URL(url);
  if (isLinuxWebKit()) {
    about.replaceChildren(atAnotherAddress(artifact, url, `This window shows nothing from ${host}. Your browser does.`));
    return;
  }
  if (location.hostname === "localhost") {
    about.replaceChildren(openedAtLocalhost("An interface at another address shows only in a window at 127.0.0.1."));
    return;
  }
  let close = () => {};
  let last = Symbol();
  const open = (yes: Yes) => {
    close();
    const mine = (last = Symbol(yes));
    const place = about.parentElement;
    const clear = () => place?.querySelector("iframe")?.remove();
    close = openOutside(keyOf(artifact.task, artifact.id), host, yes, (opened) => {
      if (mine !== last || !about.isConnected) return;
      clear();
      if (opened.url) {
        about.replaceChildren(whose(artifact, url, " If it stays empty, its server forbids the frame. Stop ends all that this Task may reach.", button("link", () => open("live-never"), "Stop")));
        about.after(framed(opened.url, SANDBOX));
        return;
      }
      const why = `VEGA has not contacted ${host}. Shown here, it reaches what a browser tab reaches, but not this window.`;
      about.replaceChildren(atAnotherAddress(artifact, url, why, onceSeen(button("main", () => open("live-once"), "Show it once")), onceSeen(button("main", () => open("live-for-task"), "For this Task"))));
    }, () => {
      if (mine !== last || !about.isConnected) return;
      clear();
      about.replaceChildren(atAnotherAddress(artifact, url, "VEGA cannot show it now. Close it and open it again."));
    });
    keep(close);
  };
  open("live-as-allowed");
}

function framed(url: string, sandbox: string): HTMLElement {
  return h("iframe", { src: url, sandbox, allow: "fullscreen", referrerpolicy: "no-referrer", title: "The interface of a worker" });
}

function openedAtLocalhost(why: string): HTMLElement {
  const there = new URL(location.href);
  there.hostname = "127.0.0.1";
  return h("div", { class: "missing", "data-found": "forbids" }, h("h2", {}, "This window is open at localhost"), h("p", {}, why), h("div", { class: "ways" }, h("a", { href: there.href }, "Open it at 127.0.0.1")));
}

function missing(artifact: Artifact, found: Missing, url: string): HTMLElement {
  const { task, id } = artifact;
  if (found === "forbids" && location.hostname === "localhost") return openedAtLocalhost("The server of this interface allows only a window at 127.0.0.1.");
  const { title, why, ask, message } = words[found];
  const text = message(url);
  const isAsked = `Asked ${task}. The interface comes here when it can be shown.`;
  const key = `${task}/${id}`;
  const wasAsked = asked.get(key) === text;
  const note = h("p", { class: "note", role: "status" }, wasAsked && isAsked);
  const press = button("main", async ({ detail }) => {
    if (detail > 1) return;
    press.disabled = true;
    const refused = await tell(artifact, text);
    press.disabled = false;
    if (!refused) {
      asked.set(key, text);
      press.textContent = AGAIN;
    }
    note.textContent = refused || isAsked;
  }, wasAsked ? AGAIN : ask);
  return h("div", { class: "missing", "data-found": found }, h("h2", {}, title), h("p", {}, why(new URL(url).host)), h("div", { class: "ways" }, press, inBrowser(url), ...doneWithIt(artifact, url)), note);
}

function drawAnswer(place: HTMLElement, artifact: Live, answer: Interface, keep: Keep): void {
  if (answer.found === "refused") {
    const opensElsewhere = artifact.live.startsWith("https:");
    place.replaceChildren(h("p", {}, h("span", {}, ...linked(answer.why)), opensElsewhere && inBrowser(artifact.live)));
  } else if (answer.found === "outside") {
    drawOutside(place, artifact, answer.url, keep);
  } else if (answer.found === "shows") {
    asked.delete(`${artifact.task}/${artifact.id}`);
    place.replaceChildren(whose(artifact, answer.url));
    place.after(framed(answer.url, answer.sandbox));
  } else if (place.querySelector<HTMLElement>(".missing")?.dataset.found !== answer.found) {
    place.replaceChildren(missing(artifact, answer.found, answer.url));
  }
}

async function resume(artifact: Live): Promise<string> {
  const text = `I opened your interface at ${artifact.live} again. Keep its server running, or start it again at this address, detached from your session.`;
  return (await tell(artifact, text)) || act({ op: "resume", task: artifact.task, artifact: artifact.id });
}

function finished(artifact: Live): HTMLElement {
  const { task } = artifact;
  const note = h("p", { class: "note", role: "status" });
  const open = button("main", async () => {
    open.disabled = true;
    note.textContent = await resume(artifact);
    open.disabled = false;
  }, "Open it again");
  return h("div", { class: "missing" }, h("h2", {}, "You are done with it"), h("p", {}, `${task} was told to stop its server. The files it saved stay.`), h("div", { class: "ways" }, !isElsewhere() && open), note);
}

export function drawInterface(artifact: Live, leavePage: () => void, keep: Keep): void {
  current = artifact;
  const place = part("page");
  const key = keyOf(artifact.task, artifact.id);
  const shown = `${key} ${artifact.live} ${!!artifact.done}`;
  if (place.querySelector<HTMLElement>(".live")?.dataset.shown === shown) return;
  leavePage();
  const about = h("div", { class: "about live", "data-shown": shown });
  place.replaceChildren(about);
  if (artifact.done) {
    about.replaceChildren(finished(artifact));
    return;
  }
  const look = async () => {
    const answer = await openInterface(key);
    if (!about.isConnected) return;
    drawAnswer(about, artifact, answer, keep);
    if (answer.found !== "shows" && answer.found !== "outside") setTimeout(() => about.isConnected && void look(), LOOKS_AGAIN[answer.found]);
  };
  void look();
}
