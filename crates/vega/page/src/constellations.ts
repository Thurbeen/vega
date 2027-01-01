export interface Point {
  x: number;
  y: number;
}

export interface Area {
  width: number;
  height: number;
}

export interface Member {
  name: string;
  request: string;
  leader: string;
  isFirst: boolean;
}

export interface Star extends Point, Area {
  name: string;
  leader: string;
  above: number;
  isNamed: boolean;
}

export interface Tie {
  of: string;
  lead: string;
  ends: [Point, Point];
  bare: [Point, Point];
}

export interface Figure {
  centre: Point;
  glow: number;
  leash: Tie;
  lines: Tie[];
  stars: Star[];
}

interface Step {
  gap: number;
  widest: number;
  even: number;
  isLoose?: true;
}

type Line = [Point, Point];
type Tree = [Member, ...Member[]];
type Placed = Map<string, Star>;

const TARGET = 44;
const ABOVE = 15;
const NAME_TOP = 11;
const NAME_BOTTOM = 29;
const LETTER = 7.3;
const GLYPH = 12;
const CELL = 10;
const EVEN = 190;
const REACH = 120;
const REACH_OF_EACH = 12;
const CROSSES = 170;
const TURNS_BACK = 400;
const STEPS: Step[] = [
  { gap: 30, widest: 170, even: 0.6 },
  { gap: 20, widest: 150, even: 0.6 },
  { gap: 12, widest: 132, even: 0.5 },
  { gap: 6, widest: 112, even: 0.3 },
  { gap: 3, widest: 96, even: 0 },
  { gap: 2, widest: 82, even: -0.3 },
];
const CROWDED: Step = { gap: 2, widest: 82, even: -0.3, isLoose: true };
const TIGHTEST = STEPS.length - 1;
const BARE = [44, 28, 16];
const SMALL = BARE[1]!;
const ORIGIN: Point = { x: 0, y: 0 };
const VEGA: Star = { name: "", leader: "", x: 0, y: 0, width: 56, height: 56, above: 28, isNamed: false };

let kept: Placed = new Map();
let keptStep = 0;
let keptArea: Area = { width: 0, height: 0 };

function distance(one: Point, other: Point): number {
  return Math.hypot(one.x - other.x, one.y - other.y);
}

function isInside({ x, y, width, height, above }: Star, area: Area): boolean {
  return Math.abs(x) + width / 2 <= area.width / 2 && y - above >= -area.height / 2 && y - above + height <= area.height / 2;
}

function covers({ x, y, width, isNamed }: Star, point: Point): boolean {
  const isOnName = isNamed && Math.abs(point.x - x) <= width / 2 && point.y >= y + NAME_TOP && point.y <= y + NAME_BOTTOM;
  return isOnName || Math.hypot(point.x - x, point.y - y) <= GLYPH;
}

function along([from, to]: Line, share: number): Point {
  return { x: from.x + (to.x - from.x) * share, y: from.y + (to.y - from.y) * share };
}

function passesBy([from, to]: Line, { x, y, width }: Star): boolean {
  const across = Math.max(GLYPH, width / 2);
  return Math.max(from.x, to.x) < x - across || Math.min(from.x, to.x) > x + across || Math.max(from.y, to.y) < y - GLYPH || Math.min(from.y, to.y) > y + NAME_BOTTOM;
}

function crosses(line: Line, star: Star): boolean {
  if (passesBy(line, star)) return false;
  const pieces = Math.ceil(distance(...line) / 6);
  for (let at = 1; at < pieces; at += 1) if (covers(star, along(line, at / pieces))) return true;
  return false;
}

function outside(from: Star, to: Point): Point {
  const whole = distance(from, to) || 1;
  let far = 0;
  for (let at = 0; at < whole / 2; at += 1) if (covers(from, along([from, to], at / whole))) far = at + 1;
  return along([from, to], far / whole);
}

function unnamed(star: Star): Star {
  return { ...star, isNamed: false };
}

function headingOf(word: string): number {
  let seed = 7;
  for (const letter of word) seed = (seed * 31 + letter.charCodeAt(0)) % 2147483647;
  return ((seed % 360) / 180) * Math.PI;
}

function boxOf({ name, leader }: Member, width: number, isNamed: boolean): Star {
  const size = isNamed ? { width: Math.min(width, Math.max(TARGET, Math.ceil(name.length * LETTER) + 4)), height: TARGET, above: ABOVE } : { width, height: width, above: width / 2 };
  return { name, leader, x: 0, y: 0, isNamed, ...size };
}

function pullOf(member: Member, members: Member[], placed: Placed, area: Area, { even, isLoose }: Step): (at: Point) => number {
  const leader = placed.get(member.leader);
  if (leader) {
    const far = distance(leader, ORIGIN);
    const reach = isLoose ? Infinity : REACH + REACH_OF_EACH * members.filter(({ leader }) => leader === member.leader).length;
    return (at) => {
      const away = distance(at, leader);
      return away > reach ? Infinity : away + (distance(at, ORIGIN) > far ? 0 : TURNS_BACK);
    };
  }
  const first = members.find(({ name, request }) => request === member.request && name !== member.name && placed.has(name));
  const mate = first && placed.get(first.name);
  if (mate) return (at) => distance(at, mate);
  const want = members.some(({ leader }) => leader === member.name) ? 0.42 : 0.6;
  const heading = headingOf(member.request);
  const others = [...placed.values()];
  return (at) => {
    const [across, down] = [at.x / (area.width / 2), at.y / (area.height / 2)];
    const turn = Math.abs(Math.atan2(down, across) - heading) % (2 * Math.PI);
    const near = Math.min(EVEN, ...others.map((other) => distance(at, other)));
    return Math.abs(Math.hypot(across, down) - want) * 200 - near * even + Math.min(turn, 2 * Math.PI - turn) * 10;
  };
}

function freeCells(box: Star, others: Star[], area: Area, gap: number): Point[] {
  const [columns, rows] = [Math.floor((area.width - box.width) / 2 / CELL), Math.floor((area.height - box.height) / 2 / CELL)];
  const middle = box.above - box.height / 2;
  const wide = 2 * columns + 1;
  const taken = new Uint8Array(Math.max(0, wide * (2 * rows + 1)));
  for (const other of others) {
    const across = (box.width + other.width) / 2 + gap;
    const down = (box.height + other.height) / 2 + gap;
    const y = other.y - other.above + other.height / 2;
    const [left, right] = [Math.max(-columns, Math.floor((other.x - across) / CELL) + 1), Math.min(columns, Math.ceil((other.x + across) / CELL) - 1)];
    const [top, bottom] = [Math.max(-rows, Math.floor((y - down) / CELL) + 1), Math.min(rows, Math.ceil((y + down) / CELL) - 1)];
    for (let row = top; row <= bottom && left <= right; row += 1) taken.fill(1, (row + rows) * wide + left + columns, (row + rows) * wide + right + columns + 1);
  }
  const free: Point[] = [];
  taken.forEach((isTaken, at) => isTaken || free.push({ x: ((at % wide) - columns) * CELL, y: (Math.floor(at / wide) - rows) * CELL + middle }));
  return free;
}

function spotFor(member: Member, box: Star, members: Member[], placed: Placed, area: Area, step: Step): Star | null {
  const pull = pullOf(member, members, placed, area, step);
  const others = [...placed.values()];
  const from = placed.get(member.leader) ?? ORIGIN;
  const lines = others.map((star): Line => [placed.get(star.leader) ?? ORIGIN, star]);
  let best: Star | null = null;
  let least = Infinity;
  for (const at of freeCells(box, [VEGA, ...others], area, step.gap)) {
    let cost = pull(at);
    if (cost >= least) continue;
    const star = { ...box, ...at };
    const line: Line = [from, star];
    for (const other of others) if (other.name !== member.leader && crosses(line, other)) cost += CROSSES;
    for (const one of lines) if (cost < least && crosses(one, star)) cost += CROSSES;
    if (cost < least) [best, least] = [star, cost];
  }
  return best;
}

function inOrder(members: Member[]): Member[] {
  const followers = (of: string): Member[] => members.filter(({ leader }) => leader === of).flatMap((one) => [one, ...followers(one.name)]);
  const trees = members.filter(({ leader }) => !leader).map((root): Tree => [root, ...followers(root.name)]);
  const sizeOf = (request: string) => trees.filter(([root]) => root.request === request).flat().length;
  const at = (request: string) => trees.findIndex(([root]) => root.request === request);
  return trees.toSorted(([{ request: one }], [{ request: other }]) => sizeOf(other) - sizeOf(one) || at(one) - at(other)).flat();
}

function stays(member: Member, star: Star | undefined, placed: Placed, area: Area): boolean {
  if (!star || !isInside(star, area) || (member.isFirst && !star.isNamed)) return false;
  return !member.leader || (star.leader === member.leader && placed.has(member.leader));
}

function attempt(members: Member[], area: Area, step: Step, before: Placed, named: Set<string>, bare: number): Placed | null {
  const boxes = new Map(members.map((member) => [member.name, boxOf(member, named.has(member.name) ? step.widest : bare, named.has(member.name))]));
  const filled = [VEGA, ...boxes.values()].reduce((sum, { width, height }) => sum + (width + step.gap) * (height + step.gap), 0);
  if (filled > area.width * area.height) return null;
  const placed: Placed = new Map();
  const order = inOrder(members);
  for (const member of order) {
    const star = before.get(member.name);
    if (star && stays(member, star, placed, area)) placed.set(member.name, { ...star, leader: member.leader });
  }
  for (const member of order) {
    if (placed.has(member.name)) continue;
    const spot = spotFor(member, boxes.get(member.name)!, members, placed, area, step);
    if (!spot) return null;
    placed.set(member.name, spot);
  }
  return placed;
}

function crowded(members: Member[], area: Area): Placed {
  const first = members.filter(({ isFirst }) => isFirst);
  const order = [...first, ...members.filter(({ isFirst }) => !isFirst)].map(({ name }) => name);
  const withNames = (many: number, bare: number) => attempt(members, area, CROWDED, new Map(), new Set(order.slice(0, many)), bare);
  let best: Placed | null = null;
  let most = -1;
  for (const bare of BARE) {
    let [low, high] = [0, members.length + 1];
    while (low < high) {
      const many = Math.floor((low + high) / 2);
      const placed = withNames(many, bare);
      if (!placed) high = many;
      else {
        if (many > most) [best, most] = [placed, many];
        low = many + 1;
      }
    }
    if (best && most >= first.length) break;
  }
  return best ?? new Map(members.map((member) => [member.name, boxOf(member, BARE.at(-1)!, false)]));
}

function namesIn(placed: Placed): number {
  return [...placed.values()].filter(({ isNamed }) => isNamed).length;
}

function place(members: Member[], area: Area): Placed {
  const everyone = new Set(members.map(({ name }) => name));
  const fresh = (step: number) => attempt(members, area, STEPS[step]!, new Map(), everyone, TARGET);
  const hasMoreRoom = area.width * area.height > keptArea.width * keptArea.height || [...kept.keys()].some((name) => !everyone.has(name));
  const isCrowded = keptStep > TIGHTEST;
  for (let step = 0; hasMoreRoom && step < keptStep - (isCrowded ? 0 : 1); step += 1) {
    const looser = fresh(step);
    if (looser) return settle(looser, step, area);
  }
  const named = isCrowded ? new Set(members.filter(({ isFirst }) => isFirst).map(({ name }) => name)) : everyone;
  const same = kept.size > 0 && attempt(members, area, STEPS[keptStep] ?? CROWDED, kept, named, SMALL);
  const anew = same && isCrowded && hasMoreRoom ? crowded(members, area) : null;
  if (same) return settle(anew && namesIn(anew) > namesIn(same) ? anew : same, keptStep, area);
  for (let step = kept.size ? keptStep : 0; step <= TIGHTEST; step += 1) {
    const tighter = fresh(step);
    if (tighter) return settle(tighter, step, area);
  }
  return settle(crowded(members, area), TIGHTEST + 1, area);
}

export function layAnew(): void {
  settle(new Map(), 0, { width: 0, height: 0 });
}

function settle(placed: Placed, step: number, area: Area): Placed {
  [kept, keptStep, keptArea] = [placed, step, area];
  return placed;
}

function figureOf(stars: Star[], placed: Placed): Figure {
  const [root] = stars as [Star, ...Star[]];
  const centre = { x: stars.reduce((sum, { x }) => sum + x, 0) / stars.length, y: stars.reduce((sum, { y }) => sum + y, 0) / stars.length };
  const lines = stars.slice(1).map((star): Tie => {
    const leader = placed.get(star.leader)!;
    return { of: star.name, lead: leader.name, ends: [outside(leader, star), outside(star, leader)], bare: [outside(unnamed(leader), star), outside(unnamed(star), leader)] };
  });
  const atVega = along([ORIGIN, root], Math.min(1, 34 / (distance(ORIGIN, root) || 1)));
  return {
    centre,
    glow: Math.max(26, ...stars.map((star) => distance(star, centre))) + 34,
    leash: { of: root.name, lead: "", ends: [atVega, outside(root, ORIGIN)], bare: [atVega, outside(unnamed(root), ORIGIN)] },
    lines,
    stars,
  };
}

export function figuresOf(members: Member[], area: Area): Figure[] {
  const placed = place(members, area);
  const treeOf = (name: string): Star[] => [placed.get(name)!, ...members.filter(({ leader }) => leader === name).flatMap((one) => treeOf(one.name))];
  return members.filter(({ leader }) => !leader).map(({ name }) => figureOf(treeOf(name), placed));
}
