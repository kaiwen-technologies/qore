import type {
  Choice,
  ChoiceError,
  ContextSnapshot,
  Instance,
  Intent,
  ModuleRegistration,
  Resolution,
  Stale,
} from "@qore/contracts";
import type { ContextStore } from "./context.ts";
import type { Handler, HostModule } from "./module.ts";

/**
 * The engine, wherever it runs. The functions belong to those of `Graph` in
 * `qore-core`; what goes in and out is JSON as in `@qore/contracts`. Changes
 * that the engine refuses reject.
 */
export interface Engine {
  register(registration: ModuleRegistration): Promise<unknown>;
  update(registration: ModuleRegistration): Promise<unknown>;
  removeModule(moduleId: string): Promise<unknown>;
  setModuleEnabled(moduleId: string, enabled: boolean): Promise<unknown>;
  mount(instance: Instance): Promise<unknown>;
  unmount(instanceId: string): Promise<unknown>;
  resolve(text: string, context: ContextSnapshot): Promise<Resolution>;
  choose(
    clarification: Resolution,
    choice: Choice,
    context: ContextSnapshot,
  ): Promise<Resolution | ChoiceError>;
  /** `null` if it still applies. */
  check(resolution: Resolution, context: ContextSnapshot): Promise<Stale | null>;
}

export interface HostOptions {
  engine: Engine;
  context: ContextStore;
  /** Asks the user. Only `true` is a yes. */
  confirm(intent: Intent): Promise<boolean>;
  /**
   * The host's own rules, whatever the engine says. Only `true` is a yes. What
   * they depend on belongs into the context: a change of that is noticed even
   * after this has answered, any other is not.
   */
  authorize(intent: Intent): boolean | Promise<boolean>;
  navigate(command: "back" | "forward" | "home" | "parent"): unknown;
}

export type Outcome =
  /** It ran. If its handler fails, `command` or `choose` rejects with that error. */
  | { outcome: "done"; intent: Intent }
  /** Pass it to `choose` with the answer. */
  | Clarification
  | Extract<Resolution, { outcome: "denied" | "noMatch" }>
  /** The user did not confirm. */
  | { outcome: "declined"; intent: Intent }
  /** The host does not allow it. */
  | { outcome: "forbidden"; intent: Intent }
  /** Something changed meanwhile, so nothing ran. */
  | { outcome: "stale"; reason: Stale }
  /** A newer command took its place, so nothing ran. */
  | { outcome: "superseded" }
  /** The choice does not fit the question, which stays open. */
  | { outcome: "refused"; error: ChoiceError };

export type Clarification = Extract<Resolution, { outcome: "clarify" }>;

/** Takes a command from text to its handler, or says why it did not run. */
export class Host {
  readonly #options: HostOptions;
  readonly #modules = new Map<string, HostModule>();
  /** The last change to the engine's graph. Never rejects. */
  #settled: Promise<unknown> = Promise.resolve();
  /** Counts changes to the graph, when they are asked for. */
  #changes = 0;
  /** Counts commands and answers. Only the last one may run. */
  #turn = 0;
  #question: Clarification | undefined;

  constructor(options: HostOptions) {
    this.#options = options;
  }

  /** Adds a module, or replaces the one with this ID. */
  add(module: HostModule): Promise<void> {
    const { registration } = module;
    const id = registration.moduleId;
    return this.#change(async (engine) => {
      if (this.#modules.has(id)) await engine.update(registration);
      else await engine.register(registration);
      this.#modules.set(id, module);
    });
  }

  remove(moduleId: string): Promise<void> {
    return this.#change(async (engine) => {
      await engine.removeModule(moduleId);
      this.#modules.delete(moduleId);
    });
  }

  setEnabled(moduleId: string, enabled: boolean): Promise<void> {
    return this.#change((engine) => engine.setModuleEnabled(moduleId, enabled));
  }

  mount(instance: Instance): Promise<void> {
    return this.#change((engine) => engine.mount(instance));
  }

  unmount(instanceId: string): Promise<void> {
    return this.#change((engine) => engine.unmount(instanceId));
  }

  /** One after the other, so that modules here and in the engine are the same. */
  #change(run: (engine: Engine) => Promise<unknown>): Promise<void> {
    this.#changes += 1;
    const done = this.#settled.then(async () => {
      await run(this.#options.engine);
    });
    this.#settled = done.catch(() => undefined);
    return done;
  }

  async command(text: string): Promise<Outcome> {
    const turn = ++this.#turn;
    this.#question = undefined;
    await this.#settled;
    const { engine, context } = this.#options;
    return this.#run(await engine.resolve(text, context.snapshot), turn);
  }

  /**
   * Answers `question`, which a command ended with. Only the last one can be
   * answered: a late click on an older one must not count for it.
   */
  async choose(question: Clarification, choice: Choice): Promise<Outcome> {
    if (question !== this.#question) return { outcome: "refused", error: { code: "notOffered" } };
    const turn = ++this.#turn;
    await this.#settled;
    const { engine, context } = this.#options;
    const answer = await engine.choose(question, choice, context.snapshot);
    if (!("code" in answer)) return this.#run(answer, turn);
    if (turn !== this.#turn) return { outcome: "superseded" };
    if (answer.code === "stale") {
      this.#question = undefined;
      return { outcome: "stale", reason: answer.detail };
    }
    return { outcome: "refused", error: answer };
  }

  async #run(resolution: Resolution, turn: number): Promise<Outcome> {
    if (turn !== this.#turn) return { outcome: "superseded" };
    this.#question = undefined;
    if (resolution.outcome !== "resolved") {
      if (resolution.outcome === "clarify") this.#question = resolution;
      return resolution;
    }
    const { engine, context, confirm, authorize, navigate } = this.#options;
    const { intent } = resolution;
    // Anything but a clear "none" asks.
    if (resolution.confirmation !== "none" && (await confirm(intent)) !== true) {
      return { outcome: "declined", intent };
    }
    if ((await authorize(intent)) !== true) return { outcome: "forbidden", intent };

    // Last, because the user may have taken a while. Nothing is awaited between
    // this and the handler. Counted first: a change may be asked for while
    // another one is awaited.
    const changes = this.#changes;
    await this.#settled;
    const { snapshot } = context;
    const stale = await engine.check(resolution, snapshot);
    if (turn !== this.#turn) return { outcome: "superseded" };
    if (stale !== null) return { outcome: "stale", reason: stale };
    if (snapshot !== context.snapshot) return { outcome: "stale", reason: "context" };
    if (changes !== this.#changes) return { outcome: "stale", reason: "graph" };

    if (intent.type === "navigation") {
      await navigate(intent.command);
      return { outcome: "done", intent };
    }
    const handler = this.#handler(intent.moduleId, intent.targetId);
    const params = Object.fromEntries(
      Object.entries(intent.params).map(([name, { value }]) => [name, value]),
    );
    const { instanceId } = intent;
    await handler(instanceId === undefined ? { params } : { params, instanceId });
    return { outcome: "done", intent };
  }

  #handler(moduleId: string, targetId: string): Handler<Record<string, unknown>> {
    const handler = this.#modules.get(moduleId)?.handlers.get(targetId);
    if (!handler) throw new Error(`${targetId} was not added through this host`);
    return handler;
  }
}
