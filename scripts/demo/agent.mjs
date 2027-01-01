import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createInterface } from "node:readline";
import { setTimeout as pause } from "node:timers/promises";
import { fileURLToPath } from "node:url";

const SESSION = "film";
const PACE = Number(process.env.VEGA_FILM_PACE);
const BETWEEN_WORKERS = 1100 * PACE;
const BEFORE_THE_ANSWER = 600 * PACE;
const LOOKS_EVERY = 50;
const VERSIONS = { claude: "2.1.358 (Claude Code)", "claude-agent-acp": "0.120.1" };

const [played, ...asked] = process.argv.slice(2);
const story = JSON.parse(readFileSync(fileURLToPath(new URL("story.json", import.meta.url)), "utf8"));

const say = (message) => process.stdout.write(`${JSON.stringify({ jsonrpc: "2.0", ...message })}\n`);
const fleet = (args, input) => execFileSync("fleet", args, { input, encoding: "utf8" });

function workerTask({ name, request, brief, lead }, parent) {
  const follows = lead ? { "vega.fleet.dev/lead": lead } : {};
  return {
    apiVersion: "fleet/v1alpha1",
    kind: "Task",
    metadata: { name, labels: { "gateway.fleet.dev/parent": "vega", "gateway.fleet.dev/parent-uid": parent, "vega.fleet.dev/request": request, ...follows } },
    spec: { harness: "claude", brief, workspace: [], dispatch: true },
  };
}

async function cue() {
  while (!existsSync(process.env.VEGA_FILM_CUE)) await pause(LOOKS_EVERY);
}

async function dispatch() {
  await cue();
  const parent = JSON.parse(fleet(["get", "task", "vega"])).metadata.uid;
  for (const worker of story.workers) {
    fleet(["apply", "-f", "-"], JSON.stringify(workerTask(worker, parent)));
    await pause(BETWEEN_WORKERS);
  }
  await pause(BEFORE_THE_ANSWER);
  say({ method: "session/update", params: { sessionId: SESSION, update: { sessionUpdate: "agent_message_chunk", content: { type: "text", text: story.answer } } } });
}

const ANSWERS = {
  initialize: () => ({
    protocolVersion: 1,
    agentCapabilities: { loadSession: true },
    agentInfo: { name: "@agentclientprotocol/claude-agent-acp", version: VERSIONS["claude-agent-acp"] },
  }),
  "session/new": () => ({ sessionId: SESSION, modes: { currentModeId: "auto", availableModes: [] }, configOptions: [] }),
  "session/set_mode": () => ({}),
  "session/prompt": async () => {
    await dispatch();
    return { stopReason: "end_turn" };
  },
};

async function serve() {
  for await (const line of createInterface({ input: process.stdin })) {
    const { id, method } = JSON.parse(line);
    if (ANSWERS[method]) say({ id, result: await ANSWERS[method]() });
  }
}

if (asked.includes("--version")) console.log(VERSIONS[played]);
else if (played === "claude-agent-acp") await serve();
