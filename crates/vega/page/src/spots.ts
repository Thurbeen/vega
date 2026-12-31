import { part } from "./dom.ts";

const MOMENT = "at (?:(\\d+):)?(\\d+):([0-5]\\d)";
const SHARE = "(100|\\d{1,2})%";
const SPOT = `spot ${SHARE} · ${SHARE}`;
const ANCHOR = new RegExp(`^(?:${MOMENT}(?:, ${SPOT})?|${SPOT})$`);
const LONGEST = 100 * 3600;

interface Spot {
  at?: number;
  x?: number;
  y?: number;
}

function isWithin(value: unknown, most: number): value is number {
  return typeof value === "number" && value >= 0 && value <= most;
}

function clock(seconds: number): string {
  const [hours, minutes, rest] = [Math.floor(seconds / 3600), Math.floor(seconds / 60) % 60, Math.floor(seconds) % 60];
  const two = (value: number) => String(value).padStart(2, "0");
  return hours ? `${hours}:${two(minutes)}:${two(rest)}` : `${minutes}:${two(rest)}`;
}

function anchorOf(told: unknown): string {
  if (typeof told !== "object" || told === null) return "";
  const { vega, at, x, y } = told as Record<string, unknown>;
  if (vega !== "spot") return "";
  const hasMoment = at !== undefined;
  const hasSpot = x !== undefined || y !== undefined;
  if (hasMoment && !isWithin(at, LONGEST)) return "";
  if (hasSpot && !(isWithin(x, 1) && isWithin(y, 1))) return "";
  const share = (value: unknown) => Math.round(Number(value) * 100);
  return [hasMoment && `at ${clock(Number(at))}`, hasSpot && `spot ${share(x)}% · ${share(y)}%`].filter(Boolean).join(", ");
}

function spotOf(anchor: string): Spot | null {
  const [found, hours, minutes, seconds, ofMomentX, ofMomentY, x = ofMomentX, y = ofMomentY] = ANCHOR.exec(anchor) ?? [];
  if (!found) return null;
  return {
    ...(minutes === undefined ? {} : { at: Number(hours ?? 0) * 3600 + Number(minutes) * 60 + Number(seconds) }),
    ...(x === undefined ? {} : { x: Number(x) / 100, y: Number(y) / 100 }),
  };
}

function frame(): HTMLIFrameElement | null {
  return part("page").querySelector("iframe");
}

export function wayTo(anchor: string): (() => void) | null {
  const spot = spotOf(anchor);
  return spot ? () => frame()?.contentWindow?.[0]?.postMessage({ vega: "show", ...spot }, "*") : null;
}

export function followSpots(chosen: (anchor: string) => void): void {
  addEventListener("message", ({ source, data }) => {
    const held = frame();
    const isPageInIt = !!held?.contentWindow && source === held.contentWindow[0];
    const wasUsed = !!held && document.activeElement === held;
    const anchor = isPageInIt && wasUsed ? anchorOf(data) : "";
    if (anchor) chosen(anchor);
  });
}
