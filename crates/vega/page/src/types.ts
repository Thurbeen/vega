export type Span =
  | { kind: "text" | "code"; text: string }
  | { kind: "strong" | "em" | "struck"; spans: Span[] }
  | { kind: "link"; href: string; spans: Span[] }
  | { kind: "image"; alt: string; src: string }
  | { kind: "break" };

export type Block =
  | { kind: "heading"; level: number; spans: Span[] }
  | { kind: "para"; spans: Span[] }
  | { kind: "list"; start?: number; items: Block[][] }
  | { kind: "quote"; blocks: Block[] }
  | { kind: "code"; lang: string; text: string }
  | { kind: "table"; rows: Span[][][] }
  | { kind: "flow"; nodes: string[] }
  | { kind: "rule" }
  | { kind: "decision"; id: string };

export type Kind = "picture" | "pdf" | "text" | "other";

export interface Attached {
  id: string;
  name: string;
  size: number;
  kind: Kind;
}

export interface Entry {
  who: "you" | "answer" | "vega" | "report" | "note" | "error";
  text: string;
  blocks?: Block[];
  files?: Attached[];
}

export interface Option {
  key: string;
  label: string;
  then?: string;
}

export interface Decision {
  id: string;
  question: string;
  options: Option[];
  recommend?: string;
  reason?: string;
}

export interface Plan {
  key: string;
  version: string;
  task: string;
  request: string;
  change: string;
  question: string;
  repository: string;
  holds: number;
  words?: string;
  since?: number | null;
  title: string;
  intro: string;
  artifact: string;
  revision: number;
  items: Decision[];
  picks: Record<string, string>;
  own: Record<string, string>;
  asked: Said[];
  sending: boolean;
  changing: boolean;
  approves: boolean;
}

export interface Said {
  by: "you" | "worker";
  text: string;
}

export interface Ended {
  key: string;
  task: string;
  request: string;
  change: string;
  repository: string;
  outcome: string;
  summary: string;
  trust?: { agent: string; name: string; folders: string[]; settings: string; grant: string | null; isGiven: boolean; hasSession: boolean } | null;
  holds: number;
  words?: string;
  since?: number | null;
}

export interface Answer extends Entry {
  id: number;
}

export interface Made {
  tasks: string[];
  results: string[];
  changes: string[];
}

export interface Finished extends Made {
  request: string;
  ended: string;
  at: number;
  made: Made;
  opened: boolean;
  marked: boolean;
  limits: string[];
  evidence: string[];
  unchecked: string[];
}

export interface Taken {
  card: string;
  said: string;
}

export interface Copy {
  revision: number;
  summary: string;
  url: string;
  markdown: boolean;
  picture: boolean;
  places: "video" | "audio" | "img" | null;
}

export interface Artifact {
  task: string;
  id: string;
  title: string;
  path: string;
  revision: number;
  summary: string;
  questions: string[];
  links: string[];
  live?: string;
  done?: boolean;
  gone?: boolean;
  copies: Copy[];
  missing?: string;
}

export interface Source {
  part: "artifact" | "decisions" | "changes" | "brief" | "repository";
  quote: string;
  decision?: string | null;
  place?: string;
}

export type Scope = "artifact" | "repository";

export interface Checkout {
  name: string;
  elsewhere?: string;
}

export interface Exchange {
  task: string;
  artifact: string;
  revision: number;
  id: string;
  quote: string;
  question: string;
  scope?: Scope;
  stage: "waiting" | "said" | "silent" | "failed";
  answer: string;
  source: Source | null;
  usage: { read: number; cached: number; written: number; microDollars: number };
  firstWordMs: number | null;
  asked: number;
  sent: boolean;
  thread: string;
}

export interface Thread {
  task: string;
  artifact: string;
  id: string;
  revision: number;
  quote: string;
  state: "open" | "answered" | "settled";
  settledIn: number | null;
  opened: number;
  said: { by: "you" | "worker"; text: string }[];
}

export interface Permission {
  id: string;
  kind: "permission";
  tool: string;
  detail: string;
  always: string | null;
}

export interface Ask {
  header: string;
  question: string;
  several: boolean;
  options: { label: string; name: string; recommended: boolean; description: string }[];
}

export interface AgentQuestion {
  id: string;
  kind: "question";
  asks: Ask[];
}

export type Mark = "you" | "stuck" | "work" | "waits" | "done" | "replaced" | "asleep";

export interface Worker {
  name: string;
  request: string;
  title: string;
  lead: string;
  leader: string;
  repository: string;
  merges: string;
  mark: Mark;
  waits: string;
  line: string;
  order: string;
  additions: number;
  last: string;
  next: string;
  change: string;
  broken: boolean;
  handed: boolean;
  paused: boolean;
  hasSession: boolean;
  aside: boolean;
}

export interface Part {
  part: string;
  title: string;
  state: "ok" | "missing";
  detail: string;
  command: string;
  run: string;
  by: "vega" | "you";
  needed: boolean;
}

export type Signing = "no" | "browser" | "terminal" | "failed";

export interface Setup {
  step: "starting" | "ask" | "working" | "person" | "failed" | "open";
  parts: Part[];
  doing: Part | null;
  part: Part | null;
  why: string;
  next: string | null;
  plans: string;
  signing: Signing;
}

export type Pace = "on" | "slower" | "off";

export interface Cleaning {
  pace: Pace;
  read: boolean;
  endsSessions: boolean | null;
  removesOutput: boolean;
  removesWorkers: boolean | null;
  whyNoWorkerGoes: string | null;
  done: { task: string; what: string; at: number }[] | null;
}

export interface Removals {
  version: string;
  workers: string[];
  lines: string[];
}

export interface State {
  cleaning: Cleaning;
  removals?: Removals | null;
  setup?: Setup;
  log: Entry[];
  agent: "starting" | "ready" | "down" | "raw";
  signing: Signing | null;
  refusal?: string;
  name: string;
  task: string;
  version: string;
  busy: boolean;
  stopping: boolean;
  asking: string;
  answers: Answer[];
  finished: Finished[];
  news: boolean;
  fleetError: string;
  away: string;
  workers: Worker[];
  ended: Ended[];
  held: Taken | null;
  unsent: (Taken & { why: string })[];
  commands: { name: string; about: string }[];
  requests: (Permission | AgentQuestion)[];
  queued: { text: string }[];
  plans: Plan[];
  artifacts: Artifact[];
  opens: Kind[];
  reads: boolean;
  asked: Exchange[];
  repositories: Record<string, Checkout>;
  threads: Thread[];
  paneWidth: number | null;
  opened: string | null;
  look: Look;
  settings: Settings | null;
}

export interface Settings {
  agent: string | null;
  agents: string[];
  plans: string | null;
  address: string | null;
  isAddressBroken: boolean;
  trouble: string;
}

export interface Look {
  calm: boolean;
  theme: "system" | "dark" | "light";
}

export type Change = State & { from: number };

export type Open =
  | { what: "nothing" }
  | { what: "earlier" }
  | { what: "settings" }
  | { what: "thing"; request: string }
  | { what: "crew"; worker: string | null }
  | { what: "plan"; key: string }
  | { what: "artifact"; task: string; id: string };
