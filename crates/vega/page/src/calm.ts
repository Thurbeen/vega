const TICKS_OF_CALM = 10;
const TICK = 100;
const INPUTS = ["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "keydown", "keyup"];

type Source = "keyboard" | "pointer";

function sourceOf(event: Event): Source {
  const isPressedByKey = event.type === "click" && (event as MouseEvent).detail === 0;
  return isPressedByKey || event.type.startsWith("key") ? "keyboard" : "pointer";
}

export function ignoreInputMeantForAPage(): void {
  let isPaused = false;
  let timer = 0;
  const ignoresPress = { keyboard: false, pointer: false };

  const pause = () => {
    window.clearTimeout(timer);
    isPaused = true;
    if (document.fullscreenElement) return;
    document.documentElement.toggleAttribute("data-calm", true);
    let ticks = TICKS_OF_CALM;
    const tick = () => {
      ticks -= 1;
      if (ticks > 0) {
        timer = window.setTimeout(tick, TICK);
        return;
      }
      isPaused = false;
      document.documentElement.toggleAttribute("data-calm", false);
    };
    timer = window.setTimeout(tick, TICK);
  };

  document.addEventListener("fullscreenchange", pause);
  for (const input of INPUTS) {
    window.addEventListener(
      input,
      (event) => {
        const source = sourceOf(event);
        const isEarly = !!document.fullscreenElement || isPaused;
        if (input === "pointerdown" || input === "keydown") ignoresPress[source] = isEarly;
        if (!isEarly && !ignoresPress[source]) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        if (isEarly) pause();
      },
      true,
    );
  }
}
