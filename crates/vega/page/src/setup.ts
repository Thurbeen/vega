import { code } from "./blocks.ts";
import { button, h, part, redraw } from "./dom.ts";
import { act } from "./server.ts";
import type { Part, Setup } from "./types.ts";

const VEGA_ON_THIS_MACHINE = /^http:\/\/127\.0\.0\.1:\d+\//;

const NAMES: Record<string, string> = {
  agent: "Claude Code, the agent",
  fleet: "Fleet, which runs the workers",
  tools: "Tools for the workers",
  store: "Fleet's store",
  adapter: "The link from VEGA to Claude Code",
  forge: "gh, to open pull requests",
  vega: "VEGA itself, a Task in Fleet",
  "sign-in": "Sign in to Claude Code",
};

const NO_ANSWER = "VEGA does not answer. This page waits for it.";

let told = "";

function name(one: Part): string {
  return NAMES[one.part] ?? one.title;
}

function press(label: string): HTMLButtonElement {
  return button("go-send", () => {
    tell("");
    void act({ op: "install" }).then(tell);
  }, label);
}

export function lost(): void {
  tell(NO_ANSWER);
}

function tell(why: string): void {
  told = why;
  part("setup-notice").textContent = why;
}

function list(setup: Setup): HTMLElement {
  const missing = setup.parts.filter((one) => one.by === "vega" && (one.state === "missing" || setup.step === "working"));
  return h("ul", {}, ...missing.map((one, at) => row(one, setup, missing.slice(0, at).some((before) => before.command === one.command))));
}

function row(one: Part, { step, doing }: Setup, said: boolean): HTMLElement {
  const now = doing?.part === one.part;
  const state = now ? "installing" : one.state === "ok" ? "ready" : "";
  const dot = now ? "dot waits" : one.state === "ok" ? "dot" : "dot none";
  return h("li", {}, h("i", { class: dot }), h("span", {}, h("b", {}, name(one)), step === "ask" && !said && h("small", {}, one.part === "vega" ? one.detail : one.command)), h("small", {}, state));
}

function shown(setup: Setup): (Node | string | false)[] {
  const { step, part: named, why } = setup;
  if (step === "ask") {
    const asRoot = setup.parts.some((one) => one.part === "system" && one.state === "missing" && one.by === "vega");
    return [
      h("h1", {}, "VEGA needs a few things first"),
      h("p", {}, `It installs them in your home folder${asRoot ? ", and the system packages as the administrator you are" : ""}. What you already have stays as it is.`),
      list(setup),
      press("Set up"),
    ];
  }
  if (step === "working") {
    return [h("h1", {}, "Setting up"), list(setup), h("p", { class: "dim" }, "You can close the window. It goes on where it stopped.")];
  }
  if (step === "person" && named) {
    return [
      h("h1", {}, name(named)),
      h("p", {}, named.detail),
      named.run ? code(named.run) : h("p", {}, named.command),
      h("p", { class: "dim" }, `${named.run ? "Run it in a terminal of yours. " : ""}This page goes on by itself once it is done.`),
    ];
  }
  if (step === "failed") {
    return [
      h("h1", {}, named ? `${name(named)}: this did not work` : "VEGA could not start"),
      h("p", {}, why),
      h("p", { class: "dim" }, "What is done stays done."),
      press("Try again"),
    ];
  }
  return [h("h1", {}, "VEGA is starting"), h("p", {}, "The conversation opens here as soon as VEGA runs.")];
}

export function drawSetup(setup: Setup): void {
  document.body.dataset.mode = "setup";
  if (setup.next && VEGA_ON_THIS_MACHINE.test(setup.next)) return location.replace(setup.next);
  if (told === NO_ANSWER) tell("");
  redraw(part("setup"), setup, () => [h("div", {}, ...shown(setup), h("p", { id: "setup-notice", role: "status" }, told))]);
}
