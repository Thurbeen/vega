import { draw, words } from "./blocks.ts";
import { h } from "./dom.ts";
import type { Entry, State } from "./types.ts";

const SHORT = 160;

function folded(kind: string, first: string, rest: string): HTMLElement {
  return h(
    "div",
    { class: `ev ${kind}` },
    rest ? h("details", {}, h("summary", {}, first), h("pre", {}, rest)) : h("span", {}, first),
  );
}

function split(text: string): [string, string] {
  const at = text.indexOf("\n");
  return at < 0 ? [text, ""] : [text.slice(0, at), text.slice(at + 1)];
}

function fromFleet(text: string): HTMLElement {
  const [title, message] = split(text);
  const first = split(message)[0];
  return first.length < message.length || first.length > SHORT
    ? folded("fleet", `${title} ${first.slice(0, SHORT)}`, message)
    : folded("fleet", `${title} ${first}`, "");
}

function answered(text: string): HTMLElement {
  const [title, answers] = split(text);
  const inline = `${title} ${answers.replaceAll("\n", " · ")}`;
  return inline.length <= SHORT ? folded("you", inline, "") : folded("you", title, answers);
}

function drawEntry(entry: Entry): HTMLElement {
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

let shown: { entry: string; node: HTMLElement }[] = [];

export function drawTalk(place: HTMLElement, state: State): void {
  const atEnd = place.scrollHeight - place.scrollTop - place.clientHeight < 60;
  const wanted = state.log.map((entry) => JSON.stringify(entry));
  let same = 0;
  while (same < shown.length && shown[same]?.entry === wanted[same]) same += 1;
  for (const { node } of shown.slice(same)) node.remove();
  place.querySelectorAll(".passing").forEach((node) => node.remove());
  const fresh = state.log.slice(same).map((entry, at) => ({ entry: wanted[same + at] ?? "", node: drawEntry(entry) }));
  shown = [...shown.slice(0, same), ...fresh];
  place.append(...fresh.map(({ node }) => node));
  if (state.busy) {
    const working = state.stopping ? "VEGA is stopping" : "VEGA is working";
    place.append(h("div", { class: "work passing" }, h("i"), working));
  }
  const when = state.agent === "ready" ? "goes when VEGA has finished" : "goes when VEGA is ready";
  for (const { text } of state.queued) {
    place.append(h("div", { class: "msg me passing" }, h("small", {}, `queued · ${when}`), text));
  }
  if (atEnd) place.scrollTop = place.scrollHeight;
}

export function lastWord(state: State): string {
  const last = state.log.findLast((entry) => entry.who !== "you" && entry.who !== "tools");
  const said = last?.blocks?.map((block) => ("spans" in block ? words(block.spans) : "")).join(" ");
  return (said?.trim() || (last?.text ?? "")).replace(/\s+/g, " ").slice(0, 300);
}
