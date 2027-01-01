import { test as every } from "node:test";

export const isInPart = (nth, part, parts) => nth % parts === part - 1;

const [part, parts] = (process.env.VEGA_PART ?? "1/1").split("/").map(Number);
let met = 0;

export const test = (...given) => (isInPart(met++, part, parts) ? every(...given) : undefined);
