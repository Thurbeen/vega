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

let wasShown = false;
let refusal = "";
let drawAgain = () => {};

function say(why: string): void {
  refusal = why;
  drawAgain();
}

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

function row(name: string, control: HTMLElement): HTMLElement {
  return h("div", { class: "setting" }, h("span", { "aria-hidden": "true" }, name), control);
}

function switches<T>(name: string, all: [T, string][], chosen: T, change: (value: T) => Action): HTMLElement {
  const presses = all.map(([value, words]) => {
    const press = button("switch", () => void act(change(value)).then(say), words);
    press.dataset.key = `${name}/${words}`;
    press.setAttribute("aria-pressed", String(value === chosen));
    return press;
  });
  return row(name, h("div", { class: "switches", role: "group", "aria-label": name }, ...presses));
}

function list(name: string, all: [string, string][], chosen: string, change: (value: string) => Action): HTMLElement {
  const offered = all.some(([value]) => value === chosen) ? all : [[chosen, chosen], ...all];
  const field = h("select", { "aria-label": name, "data-key": name }, ...offered.map(([value = "", words = ""]) => h("option", { value }, words)));
  field.value = chosen;
  field.addEventListener("change", async () => {
    const wanted = field.value;
    field.disabled = true;
    const refused = await act(change(wanted));
    field.disabled = false;
    if (refused) field.value = chosen;
    say(refused);
  });
  return row(name, field);
}

function ofWorkers(settings: Settings | null): Child[] {
  if (!settings) return [h("p", {}, "VEGA reads this.")];
  const { agent, agents, plans } = settings;
  if (agent === null || plans === null) return [h("p", {}, "Fleet does not show VEGA's own Task, so these cannot be set here.")];
  return [
    list("Agent", agents.map((one) => [one, one]), agent, (agent) => ({ op: "workers", agent })),
    list("Plans made with", PLANS, plans, (plans) => ({ op: "plans", with: plans })),
    h("p", {}, "Counts for the next worker. Those at work go on as they are.", ...(plans === "plan-mode" ? [" Plan mode also needs ", h("code", {}, "vega plan-mode on"), " in a terminal."] : [])),
  ];
}

function ofPhone(settings: Settings | null): Child[] {
  if (!settings) return [h("p", {}, "VEGA reads this.")];
  const command = h("code", {}, "vega set address");
  if (!settings.address) return [h("p", {}, "VEGA opens on this computer only. In a terminal, ", command, " opens it on your phone too.")];
  const how = APP ? ["The app keeps the address it opens on its first screen: go back to it. Notices are in Android's settings of the app."] : ["Change it in a terminal with ", command, ". It counts once VEGA starts again."];
  return [h("p", { class: "address" }, settings.address), h("p", {}, ...how)];
}

function group(title: string, ...inside: Child[]): HTMLElement {
  return h("section", {}, h("h3", {}, title), ...inside);
}

export function drawSettings(state: State, isShown: boolean, showCleaned: () => void, shell: Shell): void {
  const place = part("settings");
  place.hidden = !isShown;
  drawAgain = () => drawSettings(state, isShown, showCleaned, shell);
  const isOpened = isShown && !wasShown;
  wasShown = isShown;
  if (isOpened) {
    refusal = "";
    void act({ op: "settings" }).then((why) => why && shell.tell(why));
  }
  if (!isShown) return void redraw(place, null, () => []);
  const { look, cleaning, settings } = state;
  const means = whatIsCleaned(cleaning);
  const { activeElement } = document;
  const held = activeElement instanceof HTMLElement && place.contains(activeElement) ? activeElement.dataset.key : undefined;
  const isNew = redraw(place, [look, cleaning.pace, means, settings, state.version, refusal], () => [
    h("div", { class: "head" }, h("b", {}, "Settings"), button("link", shell.close, CLOSE)),
    refusal && h("p", { class: "refusal", role: "alert" }, `Not saved. ${refusal}`),
    group(
      "Look",
      switches("Colours", THEMES, look.theme, (theme) => ({ op: "look", ...look, theme })),
      switches("Sky and motion", [[false, "On"], [true, "Calm"]], look.calm, (calm) => ({ op: "look", ...look, calm })),
    ),
    group("New workers", ...ofWorkers(settings)),
    group("Clean up", switches("Finished workers", PACES, cleaning.pace, (pace) => ({ op: "clean", pace })), h("p", { role: "status" }, means), button("link", showCleaned, "What was cleaned")),
    group("On your phone", ...ofPhone(settings)),
    h("p", { class: "versions" }, versionsOf(state)),
  ]);
  if (isNew && held) place.querySelector<HTMLElement>(`[data-key="${CSS.escape(held)}"]`)?.focus({ preventScroll: true });
}
