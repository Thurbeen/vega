import { h } from "./dom.ts";
import { act } from "./server.ts";
import type { State } from "./types.ts";

const WHOLE_OPENING = 2200;

let isOpen = false;
let isInUse = false;

function constellation(isPart: (path: Element, at: number) => boolean, kind: string): SVGElement {
  const drawing = document.querySelector("#top svg")?.cloneNode(true) as SVGElement;
  drawing.querySelector("rect")?.remove();
  drawing.querySelectorAll("path").forEach((path, at) => !isPart(path, at) && path.remove());
  drawing.setAttribute("viewBox", "8 6 47 52");
  drawing.setAttribute("class", kind);
  return drawing;
}

export function sign(): HTMLElement {
  const isStar = (_: Element, at: number) => at === 1;
  const lines = constellation((path, at) => !isStar(path, at), "lines");
  lines.querySelector("path")?.setAttribute("pathLength", "1");
  const whole = h("div", { class: "sign", "aria-hidden": "true" });
  whole.append(lines, constellation(isStar, "star"));
  return whole;
}

function use(): void {
  isInUse = true;
  endOpening();
}

for (const input of ["keydown", "pointerdown"]) document.addEventListener(input, use, { capture: true, once: true });

export function endOpening(): void {
  document.body.classList.remove("opening");
}

export function open(state: State, isEmpty: boolean): void {
  if (isOpen) return;
  isOpen = true;
  const day = new Date().toLocaleDateString("sv");
  if (state.opened === day) return;
  void act({ op: "opened", day });
  if (isInUse || !isEmpty || matchMedia("(prefers-reduced-motion: reduce)").matches) return;
  document.body.classList.add("opening");
  window.setTimeout(endOpening, WHOLE_OPENING);
}
