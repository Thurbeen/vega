import { button, drawing, h, part } from "./dom.ts";
import { act } from "./server.ts";
import type { Attached, Kind } from "./types.ts";

const MOST = 10;
const MB = 1 << 20;
const LARGEST_MB = 50;
const LONGEST_ENDING = 4;
const LONGEST_NAME = 200;
const PAPERCLIP = "M13.6 7.6l-5.5 5.5a3.3 3.3 0 0 1-4.7-4.7l5.8-5.8a2.2 2.2 0 0 1 3.1 3.1l-5.7 5.7a1.1 1.1 0 0 1-1.6-1.6l5.2-5.2";

interface Added {
  file: File;
  stage: "arriving" | "failed" | "here";
  sent: number;
  attached: Attached | null;
  request: XMLHttpRequest | null;
  settled: Promise<void>;
}

let added: Added[] = [];
let opens: Kind[] = [];
let tell: (why: string) => void = () => {};

function inBytes(size: number): string {
  if (size < 1000) return `${size} B`;
  return size < MB ? `${Math.ceil(size / 1024)} KB` : `${(size / MB).toFixed(size < 10 * MB ? 1 : 0)} MB`;
}

function endingOf(name: string): string {
  const ending = name.includes(".") ? (name.split(".").pop() ?? "") : "";
  return ending.length > 0 && ending.length <= LONGEST_ENDING ? ending.toUpperCase() : "";
}

function sheetOf(name: string): HTMLElement {
  return h("i", { "aria-hidden": "true" }, endingOf(name) || drawing("", "M4 1.5h5l3 3v10H4zM9 1.5v3h3"));
}

function smallPicture({ id, name, kind }: Attached): HTMLElement {
  if (kind !== "picture") return sheetOf(name);
  const picture = h("img", { src: `file/${id}/${encodeURIComponent(name)}`, alt: "", decoding: "async" });
  picture.addEventListener("error", () => picture.replaceWith(sheetOf(name)));
  return picture;
}

export function sentFiles(files: Attached[]): HTMLElement {
  return h("div", { class: "files" }, ...files.map((file) => h("span", { class: "file", title: file.name }, smallPicture(file), h("span", { class: "name" }, file.name))));
}

function aboutIt({ stage, sent, file, attached }: Added): string {
  if (stage === "failed") return "Try again";
  if (stage === "arriving") return `${Math.floor((100 * sent) / Math.max(1, file.size))}% of ${inBytes(file.size)}`;
  const isOpened = !attached || opens.includes(attached.kind);
  return isOpened ? inBytes(file.size) : `${inBytes(file.size)} · VEGA passes it on unread`;
}

function drawOne(one: Added): HTMLElement {
  const { file, stage, attached } = one;
  const words = h("span", { class: "words" }, h("span", { class: "name" }, file.name), h("small", {}, aboutIt(one)));
  const shown = [attached ? smallPicture(attached) : sheetOf(file.name), words];
  const body = stage === "failed" ? button("again", () => upload(one), ...shown) : h("span", { class: "again" }, ...shown);
  const out = button("out", () => takeOut(one), "×");
  out.setAttribute("aria-label", `Take out ${file.name}`);
  return h("div", { class: `file ${stage}`, title: file.name }, body, out);
}

function draw(): void {
  part("files").hidden = !added.length;
  part("files").replaceChildren(...added.map(drawOne));
}

function bringIntoSight(one: Added): void {
  part("files").children[added.indexOf(one)]?.scrollIntoView({ block: "nearest", inline: "nearest" });
}

function drawProgress(one: Added): void {
  const words = part("files").children[added.indexOf(one)]?.querySelector("small");
  if (words) words.textContent = aboutIt(one);
}

function upload(one: Added): void {
  const request = new XMLHttpRequest();
  Object.assign(one, { stage: "arriving", sent: 0, request });
  one.settled = new Promise((settled) => {
    request.upload.addEventListener("progress", ({ loaded }) => {
      one.sent = loaded;
      drawProgress(one);
    });
    request.addEventListener("loadend", () => {
      const isHere = request.status === 200;
      one.stage = isHere ? "here" : "failed";
      one.attached = isHere ? (JSON.parse(request.responseText) as Attached) : null;
      if (added.includes(one)) {
        if (!isHere) tell(didNotArrive([one]));
        draw();
        if (!isHere) bringIntoSight(one);
      }
      settled();
    });
  });
  request.open("POST", "file");
  request.setRequestHeader("Content-Type", "application/octet-stream");
  request.setRequestHeader("X-File-Name", encodeURIComponent(sendable(one.file.name)));
  request.send(one.file);
  draw();
}

function sendable(name: string): string {
  return [...name].slice(-LONGEST_NAME).join("").replace(/\p{Surrogate}/gu, "_");
}

function didNotArrive(failed: Added[]): string {
  return `${failed.map(({ file }) => file.name).join(", ")} did not arrive.`;
}

function takeOut(one: Added): void {
  added = added.filter((other) => other !== one);
  one.request?.abort();
  if (one.attached) void act({ op: "detach", file: one.attached.id });
  draw();
  part("box").focus();
}

function add(files: Iterable<File>): void {
  const all = [...files];
  const large = all.filter(({ size }) => size > LARGEST_MB * MB);
  const fitting = all.filter((file) => !large.includes(file));
  const room = MOST - added.length;
  const why = large.map(({ name, size }) => `${name} is ${inBytes(size)}. VEGA takes files up to ${LARGEST_MB} MB.`);
  if (fitting.length > room) why.push(`A message holds up to ${MOST} files.`);
  tell(why.join(" "));
  for (const file of fitting.slice(0, Math.max(0, room))) {
    const one: Added = { file, stage: "arriving", sent: 0, attached: null, request: null, settled: Promise.resolve() };
    added.push(one);
    upload(one);
  }
}

export function hasFiles(): boolean {
  return added.length > 0;
}

export async function filesHere(): Promise<string> {
  added.filter(({ stage }) => stage === "failed").forEach(upload);
  while (added.some(({ stage }) => stage === "arriving")) await Promise.all(added.map(({ settled }) => settled));
  const failed = added.filter(({ stage }) => stage === "failed");
  return failed.length ? didNotArrive(failed) : "";
}

export function idsOfFiles(): string[] {
  return added.flatMap(({ attached }) => (attached ? [attached.id] : []));
}

export function forgetFiles(ids: string[]): void {
  added = added.filter(({ attached }) => !attached || !ids.includes(attached.id));
  draw();
}

export function showWhatIsOpened(kinds: Kind[]): void {
  if (kinds.join() === opens.join()) return;
  opens = kinds;
  draw();
}

function decoded(name: string): string {
  try {
    return decodeURIComponent(name);
  } catch {
    return name;
  }
}

function isOnlyNames(text: string, files: FileList): boolean {
  const names = [...files].map(({ name }) => name);
  const lasts = text.split(/[\r\n]+/).filter(Boolean).map((line) => line.split(/[/\\]/).pop() ?? "");
  return lasts.every((last) => names.includes(last) || names.includes(decoded(last)));
}

function carriesFiles(event: DragEvent): boolean {
  return !!event.dataTransfer?.types.includes("Files") && document.body.dataset.mode !== "setup";
}

function hasAFolder({ items }: DataTransfer): boolean {
  return [...items].some((item) => item.webkitGetAsEntry()?.isDirectory);
}

export function takeFiles(says: (why: string) => void): void {
  tell = says;
  const chooser = part<HTMLInputElement>("chooser");
  const box = part<HTMLTextAreaElement>("box");
  const isOver = (is: boolean) => box.classList.toggle("over", is);
  part("attach").append(drawing("", PAPERCLIP));
  part("attach").addEventListener("click", () => chooser.click());
  chooser.addEventListener("change", () => {
    add(chooser.files ?? []);
    chooser.value = "";
    box.focus();
  });
  box.addEventListener("paste", (event) => {
    const { clipboardData: pasted } = event;
    if (!pasted?.files.length || !isOnlyNames(pasted.getData("text"), pasted.files)) return;
    event.preventDefault();
    add(pasted.files);
  });
  document.addEventListener("dragover", (event) => {
    if (!carriesFiles(event)) return;
    event.preventDefault();
    isOver(true);
  });
  document.addEventListener("dragleave", (event) => !event.relatedTarget && isOver(false));
  document.addEventListener("drop", (event) => {
    if (!carriesFiles(event) || !event.dataTransfer) return;
    event.preventDefault();
    isOver(false);
    if (hasAFolder(event.dataTransfer)) return tell("VEGA takes files, not a folder.");
    add(event.dataTransfer.files);
    box.focus();
  });
}
