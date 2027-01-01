import { availableParallelism } from "node:os";
import { describe } from "node:test";

const atOnce = Number(process.env.VEGA_TESTS_AT_ONCE ?? Math.min(4, availableParallelism()));

describe("the window page", { concurrency: atOnce }, () => import("./page.mjs"));
