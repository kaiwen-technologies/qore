// The real engine behind `examples/stdio-host`; nothing here is a stand-in.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";
import type { Engine } from "../src/index.ts";

export interface Process extends Engine {
  /** Runs before each request is sent. */
  before: (method: string) => unknown;
  stop(): void;
}

export function start(): Process {
  const target = process.env.CARGO_TARGET_DIR ?? join(import.meta.dirname, "../../../target");
  const path = join(target, "debug", process.platform === "win32" ? "stdio-host.exe" : "stdio-host");
  if (!existsSync(path)) throw new Error(`${path} is missing: cargo build -p stdio-host`);
  const child = spawn(path, { stdio: ["pipe", "pipe", "inherit"] });
  const waiting = new Map<number, { resolve(value: never): void; reject(error: Error): void }>();
  createInterface({ input: child.stdout }).on("line", (line) => {
    const { id, ok, error } = JSON.parse(line);
    const caller = waiting.get(id);
    waiting.delete(id);
    if (error === undefined) caller?.resolve(ok as never);
    else caller?.reject(new Error(error));
  });
  child.on("close", () => {
    for (const { reject } of waiting.values()) reject(new Error("the engine ended"));
  });
  let last = 0;
  const call = async (method: string, values: object) => {
    await engine.before(method);
    return new Promise<never>((resolve, reject) => {
      last += 1;
      waiting.set(last, { resolve, reject });
      child.stdin.write(`${JSON.stringify({ id: last, method, ...values })}\n`);
    });
  };
  const engine: Process = {
    before: () => undefined,
    stop: () => child.stdin.end(),
    register: (registration) => call("register", { registration }),
    update: (registration) => call("update", { registration }),
    removeModule: (moduleId) => call("removeModule", { moduleId }),
    setModuleEnabled: (moduleId, enabled) => call("setModuleEnabled", { moduleId, enabled }),
    mount: (instance) => call("mount", { instance }),
    unmount: (instanceId) => call("unmount", { instanceId }),
    resolve: (text, context) => call("resolve", { text, context }),
    choose: (clarification, choice, context) =>
      call("choose", { clarification, choice, context }),
    check: (resolution, context) => call("check", { resolution, context }),
  };
  return engine;
}
