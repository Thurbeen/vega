import type { Block, Change, State } from "./types.ts";

export type Action =
  | { op: "say"; text: string }
  | { op: "stop" | "start" }
  | { op: "raw"; why: string }
  | { op: "decide"; id: string; verdict: "once" | "always" | "deny" }
  | { op: "answer"; id: string; answers: { picked: string[]; typed: string }[] | null }
  | { op: "pick"; plan: string; item: string; key: string }
  | { op: "own"; plan: string; item: string; text: string }
  | { op: "send"; plan: string; answers: Record<string, string> }
  | { op: "aside"; ended: string };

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

export async function blocks(route: string): Promise<Block[] | null> {
  try {
    const answer = await fetch(route);
    return answer.ok ? ((await answer.json()) as { blocks: Block[] }).blocks : null;
  } catch {
    return null;
  }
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
