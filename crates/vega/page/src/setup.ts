import { code } from "./blocks.ts";
import { button, h, part, redraw } from "./dom.ts";
import { linked } from "./links.ts";
import { act } from "./server.ts";
import type { Part, Setup } from "./types.ts";

const VEGA_ON_THIS_MACHINE = /^http:\/\/127\.0\.0\.1:\d+\//;

const NAMES: Record<string, string> = {
  agent: "Claude Code, the agent",
  fleet: "Fleet, which runs the workers",
  tools: "Tools for the workers",
  store: "Fleet's store",
  service: "Fleet's service, to find your programs",
  adapter: "The link from VEGA to Claude Code",
  forge: "gh, to open pull requests",
  vega: "VEGA itself, a Task in Fleet",
};

const NO_ANSWER = "VEGA does not answer. This page waits for it.";

let told = "";
let toldOn = "";

function name(one: Part): string {
  return NAMES[one.part] ?? one.title;
}

function press(label: string, op: "install" | "signin" | "terminal" = "install", kind = "go-send"): HTMLButtonElement {
  return button(kind, () => {
    tell("");
    void act({ op }).then(tell);
  }, label);
}

function signIn(signing: Setup["signing"], command: HTMLElement): (Node | string | false)[] {
  if (signing === "terminal") {
    return [
      h("h1", {}, "Finish in the terminal window"),
      h("p", {}, "Claude Code runs there. Open its link, then paste the code there, not here."),
      h("p", { class: "dim" }, "No window? Run this in a terminal of yours:"),
      command,
      press("Start again", "signin", "link"),
    ];
  }
  if (signing === "browser") {
    return [
      h("h1", {}, "Finish in your browser"),
      h("p", {}, "This page goes on by itself once Claude Code is signed in."),
      press("No browser opened, or it shows a code", "terminal", "link"),
    ];
  }
  return [
    h("h1", {}, "Sign in with Claude Code"),
    signing === "failed" && h("p", {}, "The sign-in did not finish."),
    h("p", {}, "Claude Code opens Anthropic's page in your browser. VEGA does not see your login."),
    press("Open Claude Code's sign-in", "signin"),
    h("p", { class: "dim" }, "Or run this in a terminal of yours:"),
    command,
  ];
}

export function lost(): void {
  tell(NO_ANSWER);
}

function tell(why: string): void {
  told = why;
  part("setup-notice").replaceChildren(...linked(why));
}

function list(setup: Setup): HTMLElement {
  const missing = setup.parts.filter((one) => one.by === "vega" && (one.state === "missing" || setup.step === "working"));
  return h("ul", {}, ...missing.map((one, at) => row(one, setup, missing.slice(0, at).some((before) => before.command === one.command))));
}

function row(one: Part, { step, doing }: Setup, said: boolean): HTMLElement {
  const now = doing?.part === one.part;
  const state = now ? "installing" : one.state === "ok" ? "ready" : "";
  const dot = now ? "dot waits" : one.state === "ok" ? "dot" : "dot none";
  return h("li", {}, h("i", { class: dot }), h("span", {}, h("b", {}, name(one)), step === "ask" && !said && h("small", {}, ["vega", "service"].includes(one.part) ? one.detail : one.command)), h("small", {}, state));
}

function shown(setup: Setup): (Node | string | false)[] {
  const { step, part: named, why } = setup;
  if (step === "ask") {
    const system = setup.parts.find((one) => one.part === "system" && one.state === "missing" && one.by === "vega");
    const how = system?.command.startsWith("brew ") ? "with Homebrew" : "as the administrator you are";
    return [
      h("h1", {}, "VEGA needs a few things first"),
      h("p", {}, `It installs them in your home folder${system ? `, and the system packages ${how}` : ""}. What you already have stays as it is.`),
      list(setup),
      press("Set up"),
    ];
  }
  if (step === "working") {
    return [h("h1", {}, "Setting up"), list(setup), h("p", { class: "dim" }, "You can close the window. It goes on where it stopped.")];
  }
  if (step === "person" && named) {
    const command = named.run ? code(named.run) : h("p", {}, ...linked(named.command));
    const opens = ["system", "vega"].includes(named.part) && !!named.run;
    if (named.run === "claude auth login") return signIn(setup.signing, command);
    return [
      h("h1", {}, name(named)),
      h("p", {}, ...linked(named.detail)),
      command,
      opens && press("Run it in a terminal", "terminal"),
      h("p", { class: "dim" }, `${named.run && !opens ? "Run it in a terminal of yours. " : ""}This page goes on by itself once it is done.`),
    ];
  }
  if (step === "failed") {
    return [
      h("h1", {}, named ? `${name(named)}: this did not work` : "VEGA could not start"),
      h("p", {}, ...linked(why)),
      h("p", { class: "dim" }, "What is done stays done."),
      press("Try again"),
    ];
  }
  const [plans] = setup.plans.split(" To use ");
  return [
    h("h1", {}, "VEGA is starting"),
    h("p", {}, "VEGA opens here as soon as it runs. Until then, thurbox can show its session with no status."),
    !!plans && h("p", { class: "dim" }, plans),
  ];
}

export function drawSetup(setup: Setup): void {
  document.body.dataset.mode = "setup";
  if (setup.next && VEGA_ON_THIS_MACHINE.test(setup.next)) return location.replace(setup.next);
  const now = `${setup.step} ${setup.part?.part ?? ""}`;
  if (told && (told === NO_ANSWER || now !== toldOn)) tell("");
  toldOn = now;
  redraw(part("setup"), setup, () => [h("div", {}, ...shown(setup), h("p", { id: "setup-notice", role: "status" }, ...linked(told)))]);
}
