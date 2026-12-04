import type { AskStatus } from "../lib/types";

/** An assistant status with a model chosen and ready to answer, for the tests of the windows that ask it. */
export const ready = {
  models: [],
  recommended: "qwen3-4b",
  ram: 0,
  cpus: 1,
  chosen: "qwen3-4b",
  server_found: true,
  cpu_ok: true,
  ready: true,
  starting: false,
  downloading: null,
  asking: false,
  error: null,
  cloud: false,
} as AskStatus;
