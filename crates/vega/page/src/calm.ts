const CALM = 1000;
const INPUTS = ["pointerdown", "pointerup", "mousedown", "mouseup", "click", "dblclick", "auxclick", "keydown", "keyup"];

export function ignoreInputMeantForAPage(): void {
  let calmFrom = 0;
  const restart = () => {
    calmFrom = performance.now() + CALM;
  };
  document.addEventListener("fullscreenchange", restart);
  for (const input of INPUTS) {
    window.addEventListener(
      input,
      (event) => {
        if (!document.fullscreenElement && performance.now() >= calmFrom) return;
        event.preventDefault();
        event.stopImmediatePropagation();
        restart();
      },
      true,
    );
  }
}
