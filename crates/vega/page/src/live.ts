import { button, h, part } from "./dom.ts";
import { type Framed, openInterface } from "./server.ts";
import type { Artifact } from "./types.ts";

export function isInterface(artifact: Artifact | undefined): artifact is Artifact & { live: string } {
  return !!artifact?.live;
}

function whose({ task }: Artifact, url: string): Node[] {
  const { host } = new URL(url);
  const outside = h("a", { href: url, target: "_blank", rel: "noreferrer noopener" }, "Open in your browser");
  const words = `, served at ${host}. Live, not a copy. It reaches what a browser tab reaches, but not this window, and nothing in it is an answer to VEGA.`;
  return [h("p", {}, h("span", {}, h("b", {}, `The interface of worker ${task}`), words), outside)];
}

function framed({ url, sandbox }: Framed): HTMLElement {
  return h("iframe", { src: url, sandbox, allow: "fullscreen", referrerpolicy: "no-referrer", title: "The interface of a worker" });
}

export function drawInterface(artifact: Artifact & { live: string }, leavePage: () => void): void {
  const place = part("page");
  const key = `${artifact.task}/${artifact.id}`;
  const shown = `${key} ${artifact.live}`;
  if (place.querySelector<HTMLElement>(".live")?.dataset.shown === shown) return;
  leavePage();
  const about = h("div", { class: "about live", "data-shown": shown });
  place.replaceChildren(about);
  const again = () => {
    const press = button("link", () => {
      press.disabled = true;
      void look();
    }, "Try again");
    return press;
  };
  const look = async () => {
    const answer = await openInterface(key);
    if (!about.isConnected) return;
    if ("url" in answer) {
      about.replaceChildren(...whose(artifact, answer.url));
      about.after(framed(answer));
    } else {
      about.replaceChildren(h("p", {}, h("span", {}, answer.why), again()));
    }
  };
  void look();
}
