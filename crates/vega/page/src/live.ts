import { button, h, part } from "./dom.ts";
import { linked } from "./links.ts";
import { act, type Interface, keyOf, openInterface } from "./server.ts";
import type { Artifact } from "./types.ts";

const LOOKS_AGAIN = { silent: 3000, forbids: 15_000, leaves: 15_000, refused: 3000 };

type Live = Artifact & { live: string };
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

const AGAIN = "Ask again";
const asked = new Map<string, string>();
let current: Live | null = null;

export function isInterface(artifact: Artifact | undefined): artifact is Live {
  return !!artifact?.live;
}

function inBrowser(url: string): HTMLElement {
  return h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
}

function whose({ task }: Artifact, url: string): Node {
  const rest = `, served at ${new URL(url).host}. Live, not a copy. It reaches what a browser tab reaches, but not this window, and nothing in it is an answer to VEGA.`;
  return h("p", {}, h("span", {}, h("b", {}, `The interface of worker ${task}`), rest), inBrowser(url));
}

function framed(url: string, sandbox: string): HTMLElement {
  return h("iframe", { src: url, sandbox, allow: "fullscreen", referrerpolicy: "no-referrer", title: "The interface of a worker" });
}

function openedAtLocalhost(): HTMLElement {
  const there = new URL(location.href);
  there.hostname = "127.0.0.1";
  return h("div", { class: "missing", "data-found": "forbids" }, h("h2", {}, "This window is open at localhost"), h("p", {}, "The server of this interface allows only a window at 127.0.0.1."), h("div", { class: "ways" }, h("a", { href: there.href }, "Open it at 127.0.0.1")));
}

function missing({ task, id }: Artifact, found: Missing, url: string): HTMLElement {
  if (found === "forbids" && location.hostname === "localhost") return openedAtLocalhost();
  const { title, why, ask, message } = words[found];
  const text = message(url);
  const isAsked = `Asked ${task}. The interface comes here when it can be shown.`;
  const key = `${task}/${id}`;
  const wasAsked = asked.get(key) === text;
  const note = h("p", { class: "note", role: "status" }, wasAsked && isAsked);
  const press = button("main", async ({ detail }) => {
    if (detail > 1) return;
    press.disabled = true;
    const refused = await act({ op: "comment", task, artifact: id, revision: current?.revision ?? 0, exchange: null, quote: "", text });
    press.disabled = false;
    if (!refused) {
      asked.set(key, text);
      press.textContent = AGAIN;
    }
    note.textContent = refused || isAsked;
  }, wasAsked ? AGAIN : ask);
  return h("div", { class: "missing", "data-found": found }, h("h2", {}, title), h("p", {}, why(new URL(url).host)), h("div", { class: "ways" }, press, inBrowser(url)), note);
}

function drawAnswer(place: HTMLElement, artifact: Live, answer: Interface): void {
  if (answer.found === "refused") {
    place.replaceChildren(h("p", {}, h("span", {}, ...linked(answer.why))));
  } else if (answer.found === "shows") {
    asked.delete(`${artifact.task}/${artifact.id}`);
    place.replaceChildren(whose(artifact, answer.url));
    place.after(framed(answer.url, answer.sandbox));
  } else if (place.querySelector<HTMLElement>(".missing")?.dataset.found !== answer.found) {
    place.replaceChildren(missing(artifact, answer.found, answer.url));
  }
}

export function drawInterface(artifact: Live, leavePage: () => void): void {
  current = artifact;
  const place = part("page");
  const key = keyOf(artifact.task, artifact.id);
  const shown = `${key} ${artifact.live}`;
  if (place.querySelector<HTMLElement>(".live")?.dataset.shown === shown) return;
  leavePage();
  const about = h("div", { class: "about live", "data-shown": shown });
  place.replaceChildren(about);
  const look = async () => {
    const answer = await openInterface(key);
    if (!about.isConnected) return;
    drawAnswer(about, artifact, answer);
    if (answer.found !== "shows") setTimeout(() => about.isConnected && void look(), LOOKS_AGAIN[answer.found]);
  };
  void look();
}
