import { button, h, isInSight, part, redraw } from "./dom.ts";
import { act } from "./server.ts";
import { time } from "./things.ts";
import type { Cleaning, Pace, State } from "./types.ts";

const PACES: [Pace, string][] = [["on", "On"], ["slower", "Slower"], ["off", "Off"]];
const WAITS = { on: ["10 minutes", "1 hour", "7 days"], slower: ["1 day", "7 days", "30 days"] };

function about({ pace, endsSessions, removesOutput, removesWorkers, whyNoWorkerGoes }: Cleaning): string {
  if (pace === "off") return "VEGA cleans nothing by itself.";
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

function list({ done, read }: Cleaning): HTMLElement {
  if (!done) return h("p", {}, read ? "What was cleaned cannot be read now." : "VEGA reads what was cleaned.");
  if (!done.length) return h("p", {}, "Nothing was cleaned yet.");
  return h("ul", {}, ...done.map(({ task, what, at }) => h("li", {}, `${task}: ${what} `, h("small", {}, time(at)))));
}

function chips(chosen: Pace, tell: (why: string) => void): HTMLElement[] {
  return PACES.map(([pace, name]) => {
    const chip = button("chip", () => void act({ op: "clean", pace }).then(tell), name);
    chip.setAttribute("aria-pressed", String(pace === chosen));
    return chip;
  });
}

let wasShown = false;

function readWhenShown(): void {
  const fold = part<HTMLDetailsElement>("earlier-cleaned");
  const isShown = fold.open && isInSight(fold);
  if (isShown && !wasShown) void askToRead();
  wasShown = isShown;
}

async function askToRead(): Promise<void> {
  const refused = await act({ op: "cleaned" });
  if (refused) wasShown = false;
}

part("earlier-cleaned").addEventListener("toggle", readWhenShown);

export function drawCleaned({ cleaning }: State, tell: (why: string) => void): void {
  const paces = part("paces");
  const at = [...paces.children].findIndex((chip) => chip === document.activeElement);
  const isNew = redraw(paces, cleaning.pace, () => chips(cleaning.pace, tell));
  const again = paces.children[at];
  if (isNew && again instanceof HTMLElement) again.focus({ preventScroll: true });
  redraw(part("pace-means"), about(cleaning), () => [about(cleaning)]);
  readWhenShown();
  redraw(part("cleaned-list"), [cleaning.done, cleaning.read], () => [list(cleaning)]);
}

export function openCleaned(): void {
  const place = part<HTMLDetailsElement>("earlier-cleaned");
  place.open = true;
  place.querySelector("summary")?.focus({ preventScroll: true });
  place.scrollIntoView({ block: "nearest" });
}
