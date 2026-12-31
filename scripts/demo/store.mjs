import { execFileSync, spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, openSync, readFileSync, utimesSync, writeFileSync } from "node:fs";
import path from "node:path";
import { setTimeout as pause } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const SCRATCH = 'version = 1\n[data]\ndir = "data"\n[runtime]\nkind = "fake"\ndir = "fake-host"\n';
const PATIENCE = 8000;
const LOOKS_EVERY = 100;
const SETTLED_SECONDS_AGO = 60;
const here = (file) => fileURLToPath(new URL(file, import.meta.url));

export async function until(what, seen) {
  const deadline = Date.now() + PATIENCE;
  while (Date.now() < deadline) {
    const found = await seen();
    if (found) return found;
    await pause(LOOKS_EVERY);
  }
  throw new Error(`never saw ${what}`);
}

export class Store {
  #root;
  #env;
  #running = [];

  constructor(root, { isPaced }) {
    this.#root = root;
    this.cue = path.join(root, "cue");
    this.#env = {
      HOME: path.join(root, "home"),
      PATH: `${path.join(root, "bin")}:/usr/local/bin:/usr/bin:/bin`,
      LANG: "C.UTF-8",
      FLEET_CONFIG: path.join(root, "fleet", "fleet.toml"),
      VEGA_HOME: path.join(root, "vega"),
      VEGA_FILM_CUE: this.cue,
      VEGA_FILM_PACE: isPaced ? "1" : "0",
    };
    for (const folder of ["home", "fleet", "vega"]) mkdirSync(path.join(root, folder), { recursive: true });
    writeFileSync(this.#env.FLEET_CONFIG, SCRATCH);
    for (const played of ["claude", "claude-agent-acp"]) {
      writeFileSync(path.join(root, "bin", played), `#!/bin/sh\nexec node "${here("agent.mjs")}" ${played} "$@"\n`, { mode: 0o755 });
    }
  }

  fleet(args, input, more = {}) {
    return execFileSync("fleet", args, { env: { ...this.#env, ...more }, input, encoding: "utf8" });
  }

  version() {
    return execFileSync("vega", ["version"], { env: this.#env, encoding: "utf8" }).trim().replace("vega ", "VEGA v");
  }

  #start(program, args) {
    const log = openSync(path.join(this.#root, `${program}.log`), "a");
    this.#running.push(spawn(program, args, { env: this.#env, cwd: this.#env.HOME, stdio: ["pipe", log, log] }));
  }

  async open() {
    const vega = { apiVersion: "fleet/v1alpha1", kind: "Task", metadata: { name: "vega" }, spec: { harness: "claude", brief: "You are VEGA.", workspace: [], dispatch: true } };
    this.fleet(["apply", "-f", "-"], JSON.stringify(vega));
    this.#start("fleet", ["up"]);
    this.#start("vega", ["serve"]);
    const address = path.join(this.#env.VEGA_HOME, "window-url");
    await until("the address of VEGA", () => existsSync(address));
    return readFileSync(address, "utf8").trim();
  }

  task(name) {
    return JSON.parse(this.fleet(["get", "task", name]));
  }

  async startsWork(name) {
    await until(`${name} at work`, () => {
      try {
        return this.task(name).status?.agentState === "working";
      } catch {
        return false;
      }
    });
  }

  doing(name, words) {
    const file = path.join(this.#root, "fleet", "data", "signals", `${name}.${this.task(name).metadata.uid}.jsonl`);
    this.fleet(["signal", "doing", words], "", { FLEET_SIGNAL_FILE: file });
  }

  declare(name, fact) {
    this.fleet(["declare", name, "--json", JSON.stringify(fact)]);
  }

  hands(name, file) {
    const folder = path.join(this.#root, "fleet", "workspaces", name);
    mkdirSync(folder, { recursive: true });
    const copy = path.join(folder, file);
    copyFileSync(here(`pages/${file}`), copy);
    const settled = Date.now() / 1000 - SETTLED_SECONDS_AGO;
    utimesSync(copy, settled, settled);
  }

  answered(name) {
    return until(`the answer to ${name}`, () => Object.keys(this.task(name).status.answered ?? {}).length > 0);
  }

  ends(name, summary) {
    this.fleet(["result", name, "--generation", "1", "--outcome", "shipped", "--summary", summary]);
  }

  close() {
    for (const one of this.#running) one.kill();
  }
}
