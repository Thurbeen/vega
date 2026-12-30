const HALF = 290;
const TILT = 0.56;
const NEAREST = 96;
const REACH = 138;
const GOLDEN = 2.4;
const APART = 26;
const ROOMS = [8, 12, 16, 24, 40];
const LEANS = 24;
const CLEAR = 16;
const FEW = 6;
const SOME = 14;
const HOLDS_FOR = 3;

export const SKY = { half: HALF, tall: HALF * TILT + 12 };

export const LINE_GAP = 9;

export interface Point {
  x: number;
  y: number;
}

interface Node extends Point {
  from: number;
}

export interface Star extends Point {
  name: string;
  size: number;
}

export interface Figure {
  centre: Point;
  glow: number;
  leash: [Point, Point];
  lines: [Point, Point][];
  stars: Star[];
}

export interface Request {
  key: string;
  sessions: string[];
}

interface Kept {
  room: number;
  lean: number;
  seats: (string | null)[];
}

const kept = new Map<string, Kept>();
let spread = 1.5;

function chanceOf(word: string): () => number {
  let seed = 7;
  for (const letter of word) seed = (seed * 31 + letter.charCodeAt(0)) % 2147483647;
  seed ||= 1;
  return () => (seed = (seed * 16807) % 2147483647) / 2147483647;
}

function distance(one: Point, other: Point): number {
  return Math.hypot(one.x - other.x, one.y - other.y);
}

function nearest(point: Point, others: Point[]): number {
  return Math.min(Infinity, ...others.map((other) => distance(point, other)));
}

function turned({ x, y }: Point, by: number): Point {
  return { x: x * Math.cos(by) - y * Math.sin(by), y: x * Math.sin(by) + y * Math.cos(by) };
}

function spreadOf(count: number): number {
  const isFewer = spread > 1.2;
  const isSome = spread > 1;
  if (count <= (isFewer ? FEW : FEW - HOLDS_FOR)) return 1.5;
  return count <= (isSome ? SOME : SOME - HOLDS_FOR) ? 1.2 : 1;
}

function grow(key: string, count: number, spread: number): { nodes: Node[]; size: number } {
  const chance = chanceOf(key);
  const size = 0.85 + chance() * 0.4;
  let heading = chance() * 2 * Math.PI;
  const nodes: Node[] = [{ x: 0, y: 0, from: -1 }];
  while (nodes.length < count) {
    const last = nodes.length - 1;
    const widest = (34 * Math.sqrt(nodes.length + 1) + 10) * spread;
    let best: Node | null = null;
    let room = -Infinity;
    for (let tries = 0; tries < 16 && room < APART; tries += 1) {
      const from = tries > 5 || (last > 0 && chance() < 0.3) ? Math.floor(chance() * nodes.length) : last;
      const way = heading + (chance() - 0.5) * (tries > 5 ? 6 : 2.4);
      const step = (30 + chance() * 14) * size * spread;
      const start = nodes[from]!;
      const node = { x: start.x + Math.cos(way) * step, y: start.y + Math.sin(way) * step, from };
      const free = nearest(node, nodes) - Math.max(0, Math.hypot(node.x, node.y) - widest);
      if (free > room) [best, room] = [node, free];
    }
    heading = Math.atan2(best!.y - nodes[best!.from]!.y, best!.x - nodes[best!.from]!.x);
    nodes.push(best!);
  }
  return { nodes, size };
}

function centreOf(room: number, rooms: number): Point {
  const far = NEAREST + REACH * Math.sqrt((room + 0.5) / rooms);
  const way = room * GOLDEN + 0.5;
  return { x: far * Math.cos(way), y: far * Math.sin(way) };
}

function laid(nodes: Node[], centre: Point, lean: number): Node[] {
  const middle = { x: nodes.reduce((sum, { x }) => sum + x, 0) / nodes.length, y: nodes.reduce((sum, { y }) => sum + y, 0) / nodes.length };
  return nodes.map((node) => {
    const { x, y } = turned({ x: node.x - middle.x, y: node.y - middle.y }, lean);
    return { x: centre.x + x, y: centre.y + y, from: node.from };
  });
}

function spaceAround(nodes: Node[], taken: Point[]): number {
  return Math.min(...nodes.map((node) => {
    const far = Math.hypot(node.x, node.y);
    return Math.min(nearest(node, taken), far - 30, 2 * (HALF - 6 - far));
  }));
}

function clearLean(nodes: Node[], centre: Point, taken: Point[], from: number): number {
  const isNew = Number.isNaN(from);
  const enough = isNew ? Infinity : CLEAR;
  let [best, room] = [0, -Infinity];
  for (let at = 0; at < LEANS && room < enough; at += 1) {
    const aside = Math.ceil(at / 2) * (at % 2 ? 1 : -1);
    const lean = (isNew ? 0 : from) + (aside / LEANS) * 2 * Math.PI;
    const free = spaceAround(laid(nodes, centre, lean), taken);
    if (free > room + 0.01) [best, room] = [lean, free];
  }
  return best;
}

function seat(requests: Request[]): void {
  const keys = new Set(requests.map(({ key }) => key));
  for (const key of kept.keys()) if (!keys.has(key)) kept.delete(key);
  for (const { key, sessions } of requests) {
    const mine = kept.get(key) ?? { room: -1, lean: NaN, seats: [] };
    kept.set(key, mine);
    mine.seats = mine.seats.map((seated) => (seated !== null && sessions.includes(seated) ? seated : null));
    for (const session of sessions) {
      if (mine.seats.includes(session)) continue;
      const free = mine.seats.indexOf(null);
      mine.seats[free < 0 ? mine.seats.length : free] = session;
    }
    while (mine.seats.at(-1) === null) mine.seats.pop();
    if (mine.room >= 0) continue;
    const taken = new Set([...kept.values()].map(({ room }) => room));
    while (taken.has(mine.room) || mine.room < 0) mine.room += 1;
  }
}

function toward(from: Point, to: Point, cut: number): Point {
  const by = cut / (distance(from, to) || 1);
  return { x: from.x + (to.x - from.x) * by, y: from.y + (to.y - from.y) * by };
}

export function figuresOf(requests: Request[]): Figure[] {
  seat(requests);
  const last = Math.max(0, ...[...kept.values()].map(({ room }) => room));
  const rooms = ROOMS.find((many) => many > last) ?? last + 1;
  spread = spreadOf(requests.reduce((sum, { sessions }) => sum + sessions.length, 0));
  const taken: Point[] = [];
  const isNew = ([, { lean }]: [string, Kept]) => Number(Number.isNaN(lean));
  const byRoom = [...kept].sort(([, one], [, other]) => one.room - other.room);
  const drawn = byRoom.toSorted((one, other) => isNew(one) - isNew(other)).map(([key, mine]): [number, Figure] => {
    const { nodes, size } = grow(key, mine.seats.length, spread);
    const centre = centreOf(mine.room, rooms);
    mine.lean = clearLean(nodes, centre, taken, mine.lean);
    const all = laid(nodes, centre, mine.lean);
    taken.push(...all);
    const stands = (at: number) => mine.seats[at] !== null;
    const rootOf = (at: number): number => (at < 0 || stands(at) ? at : rootOf(all[at]!.from));
    const standing = all.flatMap((node, at) => (stands(at) ? [{ node, at }] : []));
    const lines = standing.flatMap(({ node, at }): [Point, Point][] => {
      const root = rootOf(node.from);
      const other = root >= 0 ? all[root]! : at === standing[0]!.at ? null : standing[0]!.node;
      return other ? [[toward(other, node, LINE_GAP), toward(node, other, LINE_GAP)]] : [];
    });
    const origin = { x: 0, y: 0 };
    const near = standing.reduce((one, other) => (distance(other.node, origin) < distance(one.node, origin) ? other : one)).node;
    const figure: Figure = {
      centre,
      glow: Math.max(26, ...standing.map(({ node }) => distance(node, centre))) + 34,
      leash: [toward(origin, near, 34), toward(near, origin, 14)],
      lines,
      stars: standing.map(({ node, at }) => ({ name: mine.seats[at]!, x: node.x, y: node.y, size: size * Math.sqrt(spread) })),
    };
    return [mine.room, figure];
  });
  return drawn.sort(([one], [other]) => one - other).map(([, figure]) => figure);
}

export interface Seen extends Point {
  size: number;
  light: number;
}

export function seen(star: Star, turn: number, isLoud: boolean): Seen {
  const { x, y } = turned(star, turn);
  const near = y / HALF;
  if (isLoud) return { x, y: y * TILT, size: 1.05 + 0.15 * Math.max(0, near), light: 1 };
  return { x, y: y * TILT, size: star.size * (1 + 0.32 * near), light: Math.min(1, 0.74 + 0.26 * near + (star.size - 1) * 0.5) };
}

export function tilted(turn: number): string {
  return `scaleY(${TILT}) rotate(${((turn * 180) / Math.PI).toFixed(3)}deg)`;
}
