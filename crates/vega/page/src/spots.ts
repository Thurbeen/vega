import { part } from "./dom.ts";
import type { Thread } from "./types.ts";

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

export function forgetPlace(): void {
  frame()?.contentWindow?.[0]?.postMessage({ vega: "show" }, "*");
}

const PICTURE = /^data:image\/jpeg;base64,([A-Za-z0-9+/]+={0,2})$/;
const ANSWERS_WITHIN = 5000;
let frames = 0;

export interface Frame {
  quote: string;
  picture: string;
}

export function frameAt(quote: string): Promise<Frame | null> {
  const viewer = frame()?.contentWindow?.[0];
  if (!viewer) return Promise.resolve(null);
  const id = `frame-${++frames}`;
  return new Promise((given) => {
    const end = (found: Frame | null) => {
      clearTimeout(late);
      removeEventListener("message", hear);
      given(found);
    };
    const hear = ({ source, data }: MessageEvent) => {
      if (source !== viewer || data?.vega !== "frame" || data.id !== id) return;
      const picture = PICTURE.exec(String(data.picture))?.[1];
      end(picture ? { quote: quote || anchorOf({ vega: "spot", at: data.at }), picture } : null);
    };
    const late = setTimeout(() => end(null), ANSWERS_WITHIN);
    addEventListener("message", hear);
    viewer.postMessage({ vega: "look at", id, ...spotOf(quote) }, "*");
  });
}

let marks: (Spot & Pick<Thread, "id" | "state">)[] = [];

function sendMarks(): void {
  frame()?.contentWindow?.[0]?.postMessage({ vega: "marks", marks }, "*");
}

export function markPlaces(threads: Thread[]): void {
  const found = threads.flatMap(({ id, state, quote }) => {
    const spot = spotOf(quote);
    return spot ? [{ id, state, ...spot }] : [];
  });
  if (JSON.stringify(found) === JSON.stringify(marks)) return;
  marks = found;
  sendMarks();
}

export function followSpots(chosen: (anchor: string) => void, open: (id: string) => void): void {
  addEventListener("message", ({ source, data }) => {
    const held = frame();
    if (!held?.contentWindow || source !== held.contentWindow[0]) return;
    if (data?.vega === "ready" && marks.length) sendMarks();
    if (document.activeElement !== held) return;
    if (data?.vega === "open comment" && marks.some(({ id }) => id === data.id)) open(data.id);
    const anchor = anchorOf(data);
    if (anchor) chosen(anchor);
  });
}
