import type { Block, Change, Finished, Look, Pace, Scope, State } from "./types.ts";

export type Deed = "pause" | "wake" | "again" | "session";

export type Action =
  | { op: "say"; text: string; files?: string[] }
  | { op: "detach"; file: string }
  | { op: "dismiss"; answer: number }
  | { op: "looked"; seen: Pick<Finished, "request" | "at" | "limits">[]; earlier: boolean }
  | { op: "stop" | "start" | "install" | "signin" | "terminal" }
  | { op: "raw"; why: string }
  | { op: "finish"; task: string; artifact: string; revision: number }
  | { op: "resume"; task: string; artifact: string }
  | { op: "decide"; id: string; verdict: "once" | "always" | "deny" }
  | { op: "answer"; id: string; answers: { picked: string[]; typed: string }[] | null }
  | { op: "pick"; plan: string; version: string; item: string; key: string }
  | { op: "own"; plan: string; version: string; item: string; text: string }
  | { op: "send"; plan: string; version: string; answers: Record<string, string> }
  | { op: "query"; plan: string; version: string; item: string; text: string }
  | { op: "aside"; ended: string }
  | { op: "trust"; task: string; grant: string }
  | { op: "hold"; card: string; said: string; actions: Action[] }
  | { op: "undo"; card: string }
  | { op: "ask"; task: string; artifact: string; revision: number; quote: string; text: string; scope: Scope; picture?: string }
  | { op: "read"; task: string; artifact: string; revision: number; scope: Scope }
  | { op: "pane"; width: number }
  | { op: "opened"; day: string }
  | ({ op: "look" } & Partial<Look>)
  | { op: "clean"; pace: Pace }
  | { op: "cleaned" }
  | { op: "settings" }
  | { op: "workers"; agent: string }
  | { op: "plans"; with: string }
  | { op: "used" }
  | { op: "removal"; version: string; remove: boolean }
  | { op: "drop"; exchange: string }
  | { op: "comment"; task: string; artifact: string; revision: number; exchange: string | null; quote: string; text: string }
  | { op: "reply"; task: string; thread: string; text: string }
  | { op: "tell"; task: string; text: string }
  | { op: "worker"; task: string; deed: Deed }
  | { op: "leave"; task: string; artifact: string };

export async function act(action: Action): Promise<string> {
  try {
    const answer = await fetch("act", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(action),
    });
    return answer.ok ? "" : (await answer.text()).trim() || "VEGA refused this.";
  } catch {
    return "VEGA does not answer.";
  }
}

async function read<T>(route: string): Promise<T | null> {
  try {
    const answer = await fetch(route);
    return answer.ok ? ((await answer.json()) as T) : null;
  } catch {
    return null;
  }
}

export function keyOf(...names: (string | number)[]): string {
  return names.map(encodeURIComponent).join("/");
}

export async function blocks(route: string): Promise<Block[] | null> {
  return (await read<{ blocks: Block[] }>(route))?.blocks ?? null;
}

export type Interface =
  | { found: "shows"; url: string; sandbox: string }
  | { found: "silent" | "forbids" | "leaves" | "outside"; url: string }
  | { found: "refused"; why: string };

export async function openInterface(key: string): Promise<Interface> {
  try {
    const answer = await fetch(`live/${key}`);
    return answer.ok ? ((await answer.json()) as Interface) : { found: "refused", why: (await answer.text()).trim() };
  } catch {
    return { found: "refused", why: "VEGA does not answer." };
  }
}

export type Yes = "live-as-allowed" | "live-once" | "live-for-task" | "live-never";

export type Reach = "page" | "page-once" | "page-for-task" | "page-never" | "page-small";

export interface Opened {
  url: string;
  reaches: string[];
  asks: string[];
  mistake: boolean;
}

export function openPage(key: string, reach: Reach, shown: (opened: Opened) => void, refused: () => void): () => void {
  return hold(`${reach}/${key}`, shown, refused);
}

export function openOutside(key: string, host: string, yes: Yes, shown: (opened: { url: string }) => void, refused: () => void): () => void {
  return hold(`${yes}/${key}/${host}`, shown, refused);
}

function hold<T>(route: string, shown: (opened: T) => void, refused: () => void): () => void {
  const held = new EventSource(route);
  held.onmessage = (event: MessageEvent<string>) => shown(JSON.parse(event.data) as T);
  held.onerror = () => {
    if (held.readyState === EventSource.CLOSED) refused();
  };
  return () => held.close();
}

export function follow(seen: (state: State) => void, lost: () => void): void {
  let state: State | null = null;
  const events = new EventSource("events");
  events.onmessage = (event: MessageEvent<string>) => {
    const { from, log, ...rest } = JSON.parse(event.data) as Change;
    state = { ...rest, log: [...(state?.log.slice(0, from) ?? []), ...log] };
    seen(state);
  };
  events.onerror = lost;
}
