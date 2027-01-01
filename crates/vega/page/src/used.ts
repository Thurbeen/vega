import { act } from "./server.ts";

const AT_MOST_EVERY = 30_000;
const INPUTS = ["keydown", "pointerdown", "pointermove", "wheel"];

function isStillPointer(event: Event): boolean {
  return event instanceof PointerEvent && event.type === "pointermove" && !event.movementX && !event.movementY;
}

export function tellWhenUsed(): void {
  let toldAt = -Infinity;
  const tell = (event: Event) => {
    const { mode } = document.body.dataset;
    const isInUse = !document.hidden && !!mode && mode !== "setup" && !isStillPointer(event);
    if (!isInUse || performance.now() - toldAt < AT_MOST_EVERY) return;
    toldAt = performance.now();
    void act({ op: "used" });
  };
  for (const input of INPUTS) window.addEventListener(input, tell, { capture: true, passive: true });
}
