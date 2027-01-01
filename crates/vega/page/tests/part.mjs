import { test as every } from "node:test";

export const isInPart = (nth, part, parts) => nth % parts === part - 1;

const [part, parts] = (process.env.VEGA_PART ?? "1/1").split("/").map(Number);
if (!(part >= 1 && part <= parts)) throw new Error(`VEGA_PART is ${process.env.VEGA_PART}: write it as 1/2`);
let met = 0;

export const test = (...given) => (isInPart(met++, part, parts) ? every(...given) : undefined);
