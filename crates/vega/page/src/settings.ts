import { button, type Child, CLOSE, h, part, redraw } from "./dom.ts";
import { type Action, act } from "./server.ts";
import type { Shell } from "./things.ts";
import type { Cleaning, Look, Pace, Settings, State } from "./types.ts";

const RELEASE = /^\d+\.\d+\.\d+$/;
const APP = /^#app=(\d{1,5}\.\d{1,5}\.\d{1,5})$/.exec(location.hash)?.[1] ?? "";
const THEMES: [Look["theme"], string][] = [["system", "System"], ["light", "Light"], ["dark", "Dark"]];
const PACES: [Pace, string][] = [["on", "On"], ["slower", "Slower"], ["off", "Off"]];
const PLANS: [string, string][] = [["thurstack", "thurstack"], ["plan-mode", "Claude Code's plan mode"], ["none", "The agent's own way"]];
const WAITS = { on: ["10 minutes", "1 hour", "7 days"], slower: ["1 day", "7 days", "30 days"] };

interface Setting<T> {
  row: HTMLElement;
  draw(saved: T): void;
  forgetRefusal(): void;
}

interface Panel {
  draw(state: State): void;
  open(): void;
}

let panel: Panel | null = null;
let isOpen = false;
let wasRead = false;

function isOlder(one: string, other: string): boolean {
  const figures = (version: string) => version.split(".").map(Number);
  const theirs = figures(other);
  const [mine = 0, its = 0] = figures(one).map((figure, at) => [figure, theirs[at] ?? 0]).find(([ours, yours]) => ours !== yours) ?? [];
  return mine < its;
}

function versionsOf({ version }: State): string {
  if (!APP) return `VEGA ${version}`;
  return `VEGA ${version} · app ${APP}${RELEASE.test(version) && isOlder(APP, version) ? ", older than VEGA" : ""}`;
}

function whatIsCleaned({ pace, read, endsSessions, removesOutput, removesWorkers, whyNoWorkerGoes }: Cleaning): string {
  if (pace === "off") return "VEGA cleans nothing by itself.";
  if (!read) return "VEGA reads what goes when.";
  const [session, output, worker] = WAITS[pace];
  const goes = `A finished worker and its checkout go ${worker} after its work, when nothing is lost with them.`;
  const lines = [
    endsSessions && `The session of a finished worker ends after ${session}.`,
    endsSessions === false && "VEGA ends no session by itself now: the Fleet that runs cannot do it without cutting off a message.",
    removesOutput && `What Cargo built for a finished worker goes ${output} after its work, or sooner when the disk is nearly full, once its session has ended.`,
    !removesOutput ? "Its checkout stays." : removesWorkers ? goes : whyNoWorkerGoes,
  ];
  return lines.filter(Boolean).join(" ");
}

function setting<T>(name: string, control: HTMLElement, show: (value: T) => void, actionFor: (value: T) => Action, tell: Shell["tell"]): Setting<T> & { choose(value: T): Promise<void> } {
  const refusal = h("p", { class: "refusal", role: "alert" });
  let kept: T;
  let chosen: { value: T; isSaved: boolean } | null = null;
  let lastSave: Promise<unknown> = Promise.resolve();
  const showNow = () => show(chosen ? chosen.value : kept);
  return {
    row: h("div", {}, h("div", { class: "setting" }, h("span", { "aria-hidden": "true" }, name), control), refusal),
    draw(saved) {
      kept = saved;
      if (chosen?.isSaved) chosen = null;
      showNow();
    },
    forgetRefusal: () => refusal.replaceChildren(),
    async choose(value) {
      const mine = { value, isSaved: false };
      chosen = mine;
      showNow();
      const save = lastSave.then(() => act(actionFor(value)));
      lastSave = save;
      const why = await save;
      if (chosen !== mine) return;
      if (why) chosen = null;
      mine.isSaved = true;
      refusal.textContent = why && `Not saved. ${why}`;
      showNow();
      if (why && !isOpen) tell(`${name}: not saved. ${why}`);
    },
  };
}

function switches<T>(name: string, all: [T, string][], actionFor: (value: T) => Action, tell: Shell["tell"]): Setting<T> {
  const presses = all.map(([value, words]) => button("switch", () => void made.choose(value), words));
  const show = (now: T) => presses.forEach((press, at) => press.setAttribute("aria-pressed", String(all[at]?.[0] === now)));
  const made = setting(name, h("div", { class: "switches", role: "group", "aria-label": name }, ...presses), show, actionFor, tell);
  return made;
}

function list(name: string, actionFor: (value: string) => Action, tell: Shell["tell"]): Setting<string> & { offer(all: [string, string][]): void } {
  const field = h("select", { "aria-label": name, change: () => void made.choose(field.value) });
  let offered: [string, string][] = [];
  const show = (now: string) => {
    const all = offered.some(([value]) => value === now) ? offered : [[now, now] as const, ...offered];
    redraw(field, all, () => all.map(([value, words]) => h("option", { value }, words)));
    field.value = now;
  };
  const made = setting(name, field, show, actionFor, tell);
  return { ...made, offer: (all) => void (offered = all) };
}

function whyNotRead(settings: Settings | null): string {
  if (!settings) return "VEGA reads this.";
  if (settings.trouble) return `Fleet did not answer when VEGA last asked: ${settings.trouble}`;
  return settings.agent === null ? "Fleet does not show VEGA's own Task, so these cannot be set here." : "";
}

function ofPhone(settings: Settings | null): Child[] {
  if (!settings) return [h("p", {}, "VEGA reads this.")];
  const command = h("code", {}, "vega set address");
  if (settings.isAddressBroken) return [h("p", {}, "VEGA cannot read the address it keeps. In a terminal, ", command, " sets it again.")];
  if (!settings.address) return [h("p", {}, "VEGA opens on this computer only. In a terminal, ", command, " opens it on your phone too.")];
  const how = APP ? ["The app keeps the address it opens on its first screen: go back to it. Notices are in Android's settings of the app."] : ["Change it in a terminal with ", command, ". It counts once VEGA starts again."];
  return [h("p", { class: "address" }, settings.address), h("p", {}, ...how)];
}

function group(title: string, ...inside: Child[]): HTMLElement {
  return h("section", {}, h("h3", {}, title), ...inside);
}

function build(place: HTMLElement, showCleaned: () => void, { close, tell }: Shell): Panel {
  const theme = switches("Colours", THEMES, (theme) => ({ op: "look", theme }), tell);
  const calm = switches("Sky and motion", [[false, "On"], [true, "Calm"]], (calm) => ({ op: "look", calm }), tell);
  const agent = list("Agent", (agent) => ({ op: "workers", agent }), tell);
  const plans = list("Plans made with", (plans) => ({ op: "plans", with: plans }), tell);
  const pace = switches("Finished workers", PACES, (pace) => ({ op: "clean", pace }), tell);
  const [notRead, hint, phone, versions] = [h("p"), h("p"), h("div"), h("p", { class: "versions" })];
  const workers = h("div", {}, agent.row, plans.row, hint);
  const means = h("p", { role: "status" });
  plans.offer(PLANS);
  place.replaceChildren(
    h("div", { class: "head" }, h("b", {}, "Settings"), button("link", close, CLOSE)),
    group("Look", theme.row, calm.row),
    group("New workers", notRead, workers),
    group("Clean up", pace.row, means, button("link", showCleaned, "What was cleaned")),
    group("On your phone", phone),
    versions,
  );
  return {
    open() {
      place.scrollTop = 0;
      for (const one of [theme, calm, agent, plans, pace]) one.forgetRefusal();
    },
    draw(state) {
      const { look, cleaning, settings } = state;
      theme.draw(look.theme);
      calm.draw(look.calm);
      pace.draw(cleaning.pace);
      say(means, whatIsCleaned(cleaning));
      say(notRead, whyNotRead(settings));
      notRead.hidden = !notRead.textContent;
      const isKnown = !!settings && settings.agent !== null && settings.plans !== null;
      workers.hidden = !isKnown;
      if (isKnown) {
        agent.offer(settings.agents.map((one) => [one, one]));
        agent.draw(settings.agent ?? "");
        plans.draw(settings.plans ?? "");
      }
      const isPlanMode = settings?.plans === "plan-mode";
      redraw(hint, isPlanMode, () => ["Counts for the next worker. Those at work go on as they are.", ...(isPlanMode ? [" Plan mode also needs ", h("code", {}, "vega plan-mode on"), " in a terminal."] : [])]);
      redraw(phone, settings && [settings.address, settings.isAddressBroken], () => ofPhone(settings));
      say(versions, versionsOf(state));
    },
  };
}

function say(line: HTMLElement, words: string): void {
  if (line.textContent !== words) line.textContent = words;
}

export function drawSettings(state: State, isShown: boolean, showCleaned: () => void, shell: Shell): void {
  const place = part("settings");
  place.hidden = !isShown;
  const isOpened = isShown && !isOpen;
  const isForgotten = wasRead && !state.settings;
  isOpen = isShown;
  wasRead = !!state.settings;
  if (!isShown) return;
  panel ??= build(place, showCleaned, shell);
  panel.draw(state);
  if (isOpened) panel.open();
  if (!isOpened && !isForgotten) return;
  void act({ op: "settings" }).then((why) => why && shell.tell(why));
}
