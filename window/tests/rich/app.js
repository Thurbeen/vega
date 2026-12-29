const ROUTE = "/route/one";
const PATIENCE = 45000;
const report = {};
const refusals = [];
addEventListener("securitypolicyviolation", (event) => refusals.push(`${event.effectiveDirective} ${event.blockedURI}`));

const after = (ms) => new Promise((done) => setTimeout(done, ms));
const heard = (target, name) =>
  new Promise((done, failed) => {
    target.addEventListener(name, done, { once: true });
    target.addEventListener("error", () => failed(new Error(`no ${name}`)), { once: true });
  });

async function check(name, run) {
  try {
    const late = after(PATIENCE).then(() => { throw new Error("no answer"); });
    const said = await Promise.race([run(), late]);
    report[name] = said === false ? "no" : "yes";
  } catch (why) {
    report[name] = `no: ${why.name} ${why.message}`;
  }
}

async function seeks(tag, file) {
  const media = document.createElement(tag);
  media.muted = true;
  media.src = file;
  document.body.append(media);
  await heard(media, "loadedmetadata");
  media.currentTime = 15;
  await heard(media, "seeked");
  await media.play();
  await after(600);
  const went = media.currentTime > 15;
  media.remove();
  return went;
}

async function framed(file, seen) {
  const frame = document.createElement("iframe");
  frame.src = file;
  document.body.append(frame);
  for (let tries = 0; tries < 100; tries += 1) {
    if (seen(frame)) return true;
    await after(100);
  }
  return false;
}

function drawn(bytes) {
  const head = new DataView(bytes);
  if (head.getUint32(0, true) !== 0x46546c67) return false;
  const at = 20 + head.getUint32(12, true) + 8;
  const corners = new Float32Array(bytes.slice(at, at + 36));
  const gl = document.createElement("canvas").getContext("webgl");
  const program = gl.createProgram();
  const shaders = [
    [gl.VERTEX_SHADER, "attribute vec3 at; void main() { gl_Position = vec4(at * 1.5 - 0.5, 1.0); }"],
    [gl.FRAGMENT_SHADER, "void main() { gl_FragColor = vec4(1.0, 0.0, 0.0, 1.0); }"],
  ];
  for (const [kind, source] of shaders) {
    const shader = gl.createShader(kind);
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    gl.attachShader(program, shader);
  }
  gl.linkProgram(program);
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, corners, gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.drawArrays(gl.TRIANGLES, 0, 3);
  const pixel = new Uint8Array(4);
  gl.readPixels(120, 60, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
  return pixel[0] === 255;
}

const answers = (worker) =>
  new Promise((done, failed) => {
    worker.onmessage = (event) => done(event.data === 42);
    worker.onerror = () => failed(new Error("it did not start"));
    worker.postMessage(21);
  });

const stored = () =>
  new Promise((done, failed) => {
    const asked = indexedDB.open("fixture");
    asked.onsuccess = () => done(true);
    asked.onerror = () => failed(asked.error);
  });

function submits() {
  const form = document.createElement("form");
  form.append(document.createElement("input"));
  document.body.append(form);
  return new Promise((done) => {
    form.onsubmit = (event) => { event.preventDefault(); done(true); };
    form.requestSubmit();
    setTimeout(() => done(false), 1000);
  });
}

const media = (frame) => frame.contentDocument?.querySelector("video, audio")?.readyState > 0;

async function run() {
  await check("mp4 seeks", () => seeks("video", "clip.mp4"));
  await check("webm seeks", () => seeks("video", "clip.webm"));
  await check("mp3 seeks", () => seeks("audio", "tone.mp3"));
  await check("glb is fetched and drawn", async () => drawn(await (await fetch("model.glb")).arrayBuffer()));
  await check("wasm runs from a file", async () => {
    const { instance } = await WebAssembly.instantiateStreaming(fetch("add.wasm"));
    return instance.exports.add(20, 22) === 42;
  });
  await check("worker from a file", () => answers(new Worker("twice.js")));
  await check("worker from a blob", () => answers(new Worker(URL.createObjectURL(new Blob(["onmessage = (e) => postMessage(e.data * 2)"])))));
  await check("json is fetched", async () => (await (await fetch("data.json")).json()).answer === 42);
  await check("a missing file stays missing", async () => (await fetch("absent.json")).status === 404);
  await check("module from the root", async () => (await import("/lib/twice.mjs")).twice(21) === 42);
  await check("localStorage", async () => { localStorage.setItem("a", "1"); return localStorage.getItem("a") === "1"; });
  await check("indexedDB", stored);
  await check("form", submits);
  await check("dialog", async () => {
    const dialog = document.createElement("dialog");
    document.body.append(dialog);
    dialog.showModal();
    const open = dialog.open;
    dialog.close();
    return open;
  });
  await check("full screen", async () => document.fullscreenEnabled ?? document.webkitFullscreenEnabled);
  const before = refusals.length;
  await check("pdf in a page", async () => {
    const viewer = await framed("paper.pdf", ({ contentDocument: paper }) => paper?.contentType === "application/pdf" && !!paper.querySelector("iframe"));
    return viewer && refusals.length === before;
  });
  await check("bare glb in a viewer", () => framed("model.glb", (frame) => frame.contentDocument?.body?.dataset.model === "shown"));
  await check("bare mp3 in a viewer", () => framed("tone.mp3", media));
  await check("bare mp4 in a viewer", () => framed("clip.mp4", media));
  await check("a frame of its own making", () => {
    const own = new Blob(["<p id=made>made here</p>"], { type: "text/html" });
    return framed(URL.createObjectURL(own), (frame) => !!frame.contentDocument?.getElementById("made"));
  });
  await check("WebGPU", async () => !!(await navigator.gpu?.requestAdapter()));
  await check("a dialog over the window", async () => confirm("double-click here"));
  await check("the network", async () => !!(await fetch(document.body.dataset.outside, { mode: "no-cors" })));
  report.refused = refusals.join(" | ");
  await check("a reload on a route", async () => {
    sessionStorage.setItem("report", JSON.stringify(report));
    history.pushState({}, "", ROUTE);
    location.reload();
    await after(PATIENCE);
    return false;
  });
  top.postMessage(JSON.stringify(report), "*");
}

if (location.pathname === ROUTE) {
  const kept = JSON.parse(sessionStorage.getItem("report"));
  top.postMessage(JSON.stringify({ ...kept, "a reload on a route": "yes" }), "*");
} else {
  void run();
}
