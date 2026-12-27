import type { State } from "./types.ts";

export interface Command {
  name: string;
  about: string;
  run?: () => void;
}

export function commands(state: State | null, own: Command[]): Command[] {
  const offered = state?.commands ?? [];
  return [...own, ...offered.filter((command) => !own.some((ours) => ours.name === command.name))];
}

export function matching(all: Command[], typed: string): Command[] {
  const asked = /^\/(\S*)$/.exec(typed);
  return asked ? all.filter((command) => command.name.startsWith(asked[1] ?? "")) : [];
}
