import { h, part } from "./dom.ts";
import { act } from "./server.ts";
import type { Deed } from "./sheet.ts";
import type { Look } from "./types.ts";

const DARK = "(prefers-color-scheme: dark)";
const STARS = 80;

const sheets = [...document.styleSheets].flatMap((sheet) => [...sheet.cssRules]);
const darkRules = sheets.filter((rule): rule is CSSMediaRule => rule instanceof CSSMediaRule && rule.media.mediaText === DARK);

function isDark({ theme }: Look): boolean {
  return theme === "system" ? matchMedia(DARK).matches : theme === "dark";
}

export function wear(look: Look): void {
  document.body.dataset.look = look.calm ? "calm" : "sky";
  document.documentElement.style.colorScheme = look.theme === "system" ? "" : look.theme;
  const shownWhen = { system: DARK, dark: "all", light: "not all" }[look.theme];
  for (const { media } of darkRules) if (media.mediaText !== shownWhen) media.mediaText = shownWhen;
}

export function lookDeeds(current: () => Look, tell: (why: string) => void): Deed[] {
  const look = current();
  const choose = (name: string, change: Partial<Look>) => ({ name, run: () => void act({ op: "look", ...current(), ...change }).then(tell) });
  return [
    isDark(look) ? choose("Light colours", { theme: "light" }) : choose("Dark colours", { theme: "dark" }),
    ...(look.theme === "system" ? [] : [choose("Dark or light as the system says", { theme: "system" })]),
    look.calm ? choose("Sky and motion again", { calm: false }) : choose("Calm: no sky, no motion", { calm: true }),
  ];
}

export function scatterStars(): void {
  let seed = 7;
  const next = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const star = () => `${(next() * 100).toFixed(1)}vw ${(next() * 62).toFixed(1)}vh 0 ${next() > 0.85 ? 0.6 : 0}px rgba(245, 230, 224, ${(0.12 + next() * 0.5).toFixed(2)})`;
  const first = h("i");
  first.style.boxShadow = Array.from({ length: STARS }, star).join(",");
  part("stars").replaceChildren(first);
}
