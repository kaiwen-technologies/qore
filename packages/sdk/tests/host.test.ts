import assert from "node:assert/strict";
import { test, type TestContext } from "node:test";
import {
  type Choice,
  type Clarification,
  ContextStore,
  defineModule,
  Host,
  type Intent,
  type Outcome,
} from "../src/index.ts";
import { start } from "./engine.ts";

const label = (en: string) => ({ labels: { en } });

/** A host with one module. `ran` lists what its handlers got. */
async function setup(t: TestContext) {
  const engine = start();
  t.after(() => engine.stop());
  const ran: unknown[] = [];
  const context = new ContextStore({
    workspaceId: "kitchen",
    locale: "en",
    permissions: ["write"],
    items: [
      { kind: "recipe", id: "r1", label: "lentil soup" },
      { kind: "recipe", id: "r2", label: "bean stew" },
    ],
  });
  const answers = {
    confirm: async (_intent: Intent): Promise<boolean> => true,
    authorize: (_intent: Intent): boolean | Promise<boolean> => true,
  };
  const host = new Host({
    engine,
    context,
    confirm: (intent) => answers.confirm(intent),
    authorize: (intent) => answers.authorize(intent),
    navigate: (command) => ran.push(command),
  });
  const recipes = (name = "Recipes") =>
    defineModule(
      {
        schemaVersion: 1,
        moduleId: "demo.recipes",
        definitions: [
          { id: "demo.recipes.list", kind: "route", ...label(name) },
          {
            id: "demo.recipes.timer",
            kind: "action",
            ...label("Start timer"),
            params: [
              { name: "minutes", type: "number", required: true, min: 1, max: 600 },
              { name: "on", type: "date" },
            ],
          },
          {
            id: "demo.recipes.units",
            kind: "action",
            ...label("Use units"),
            params: [
              {
                name: "system",
                type: "enum",
                required: true,
                values: [
                  { value: "metric", labels: { en: ["metric"] } },
                  { value: "imperial", labels: { en: ["imperial"] } },
                ],
              },
            ],
          },
          {
            id: "demo.recipes.delete",
            kind: "action",
            ...label("Delete recipe"),
            risk: "high",
            requiresConfirmation: true,
            permissions: ["write"],
            params: [{ name: "recipe", type: "entity", entityKind: "recipe", required: true }],
          },
          { id: "demo.recipes.sorting", kind: "component", ...label("Reverse sorting") },
        ],
      },
      {
        "demo.recipes.list": () => ran.push("list"),
        "demo.recipes.timer": ({ params }) => {
          // What the registration says is what the types say.
          const minutes: number = params.minutes;
          const on: string | undefined = params.on;
          // @ts-expect-error there is no such parameter
          params.hours;
          return ran.push(on === undefined ? { minutes } : { minutes, on });
        },
        "demo.recipes.units": ({ params }) => {
          const system: "metric" | "imperial" = params.system;
          return ran.push(system);
        },
        "demo.recipes.delete": ({ params }) => ran.push({ deleted: params.recipe }),
        "demo.recipes.sorting": ({ instanceId }) => ran.push({ sorted: instanceId }),
      },
    );
  await host.add(recipes());
  return { answers, context, engine, host, ran, recipes };
}

function question(outcome: Outcome): Clarification {
  if (outcome.outcome !== "clarify") throw new Error(`no question: ${JSON.stringify(outcome)}`);
  return outcome;
}

test("commands reach their handlers with typed values", async (t) => {
  const { host, ran, answers } = await setup(t);
  answers.confirm = () => assert.fail("nothing here is risky");
  for (const text of ["open recipes", "start timer 10", "use metric units", "go back"]) {
    assert.equal((await host.command(text)).outcome, "done", text);
  }
  assert.deepEqual(ran, ["list", { minutes: 10 }, "metric", "back"]);
  const not = await host.command("do not open recipes");
  assert.deepEqual([not.outcome, ran.length], ["noMatch", 4]);
});

test("a risky command runs only after a yes, also when it was picked", async (t) => {
  const { host, ran, answers } = await setup(t);
  const asked: Intent[] = [];
  let answer: unknown = false;
  answers.confirm = async (intent) => {
    asked.push(intent);
    return answer as boolean;
  };
  assert.equal((await host.command("delete recipe lentil soup")).outcome, "declined");
  // Whatever is not a clear yes.
  answer = "yes";
  assert.equal((await host.command("delete recipe lentil soup")).outcome, "declined");

  const first = question(await host.command("delete recipe"));
  assert.deepEqual(first.candidates.map((c) => c.targetId), ["demo.recipes.delete"]);
  const choice = {
    targetId: "demo.recipes.delete",
    params: { recipe: { type: "entity", value: "r2" } },
  } as const;
  assert.equal((await host.choose(first, choice)).outcome, "declined");
  assert.deepEqual([asked.length, ran], [3, []]);

  answer = true;
  const second = question(await host.command("delete recipe"));
  assert.equal((await host.choose(second, choice)).outcome, "done");
  assert.deepEqual(ran, [{ deleted: "r2" }]);
});

test("the host's own rules come on top", async (t) => {
  const { host, ran, answers, context } = await setup(t);
  answers.authorize = async (intent) => intent.type === "navigation";
  assert.equal((await host.command("open recipes")).outcome, "forbidden");
  answers.authorize = () => true;
  context.update({ permissions: [] });
  assert.equal((await host.command("delete recipe lentil soup")).outcome, "denied");
  assert.deepEqual(ran, []);
});

test("a wrong answer leaves the question open, a late one closes it", async (t) => {
  const { host, ran, context } = await setup(t);
  const targetId = "demo.recipes.timer";
  let asked = question(await host.command("start timer"));
  const refused = async (choice: Choice) => {
    const outcome = await host.choose(asked, choice);
    return outcome.outcome === "refused" ? outcome.error : outcome;
  };
  assert.deepEqual(await refused({ targetId }), { code: "missing", detail: ["minutes"] });
  assert.deepEqual(await refused({ targetId: "demo.recipes.list" }), { code: "notOffered" });
  assert.deepEqual(
    await refused({ targetId, params: { minutes: { type: "number", value: 601 } } }),
    { code: "invalid", detail: "minutes" },
  );
  const good = { targetId, params: { minutes: { type: "number", value: 5 } } } as const;
  assert.equal((await host.choose(asked, good)).outcome, "done");
  assert.deepEqual(await refused(good), { code: "notOffered" }, "an answer counts once");

  asked = question(await host.command("start timer"));
  context.update({ route: "demo.recipes.list" });
  assert.deepEqual(await host.choose(asked, good), { outcome: "stale", reason: "context" });
  assert.deepEqual(await refused(good), { code: "notOffered" });
  assert.deepEqual(ran, [{ minutes: 5 }]);
});

test("nothing runs when something changed while the user was asked", async (t) => {
  const { host, ran, answers, context, recipes } = await setup(t);
  const command = "delete recipe lentil soup";
  for (const [change, expected] of [
    [() => context.update({ items: [] }), { outcome: "stale", reason: "context" }],
    [() => context.update({ workspaceId: "other" }), { outcome: "stale", reason: "workspace" }],
    [() => host.add(recipes("Dishes")), { outcome: "stale", reason: "graph" }],
    // Not awaited: the change is still under way when the user says yes.
    [() => void host.setEnabled("demo.recipes", false), { outcome: "stale", reason: "graph" }],
    [() => void host.setEnabled("demo.recipes", true), { outcome: "noMatch" }],
  ] as const) {
    context.update({ items: [{ kind: "recipe", id: "r1", label: "lentil soup" }] });
    answers.confirm = async () => {
      await change();
      return true;
    };
    const { stamp: _, ...outcome } = { stamp: 0, ...(await host.command(command)) };
    if (expected.outcome === "noMatch") {
      // The module was off already, so nobody was asked. On again for what follows.
      assert.equal(outcome.outcome, "noMatch");
      await host.setEnabled("demo.recipes", true);
    } else {
      assert.deepEqual(outcome, expected);
    }
  }
  assert.deepEqual(ran, []);
});

test("nothing runs when something changes during the last check", async (t) => {
  const { host, ran, context, engine } = await setup(t);
  for (const [change, reason] of [
    [() => context.update({ route: "demo.recipes.list" }), "context"],
    [() => void host.unmount("nothing").catch(() => undefined), "graph"],
  ] as const) {
    engine.before = (method) => {
      if (method !== "check") return;
      engine.before = () => undefined;
      change();
    };
    assert.deepEqual(await host.command("open recipes"), { outcome: "stale", reason });
  }
  assert.deepEqual(ran, []);
});

test("a newer command takes the place of an older one", async (t) => {
  const { host, ran, answers } = await setup(t);
  const all = ["start timer 1", "start timer 2", "start timer 3"].map((c) => host.command(c));
  const outcomes = (await Promise.all(all)).map((o) => o.outcome);
  assert.deepEqual(outcomes, ["superseded", "superseded", "done"]);

  let yes: (value: boolean) => void = () => undefined;
  const dialog = new Promise<void>((shown) => {
    answers.confirm = () => {
      shown();
      return new Promise((resolve) => {
        yes = resolve;
      });
    };
  });
  const risky = host.command("delete recipe lentil soup");
  await dialog;
  assert.equal((await host.command("open recipes")).outcome, "done");
  yes(true);
  assert.equal((await risky).outcome, "superseded");
  assert.deepEqual(ran, [{ minutes: 3 }, "list"]);
});

test("only the last question can be answered", async (t) => {
  const { host, ran } = await setup(t);
  const minutes = { minutes: { type: "number", value: 5 } } as const;
  const answer = { targetId: "demo.recipes.timer", params: minutes };
  const outcomes = async (...calls: Promise<Outcome>[]) =>
    (await Promise.all(calls)).map((o) => o.outcome);

  // A question that nobody waits for any more is not kept.
  const both = await outcomes(host.command("start timer"), host.command("open recipes"));
  assert.deepEqual(both, ["superseded", "done"]);
  // Neither is the one before a new command, from the moment it is given.
  const old = question(await host.command("start timer"));
  const late = await outcomes(host.command("open recipes"), host.choose(old, answer));
  assert.deepEqual(late, ["done", "refused"]);
  // A late click on an old question does not answer a new one that offers the same.
  const next = question(await host.command("start timer"));
  assert.equal((await host.choose(old, answer)).outcome, "refused");
  // Nor does a wrong answer count after a new command.
  const wrong = await outcomes(
    host.choose(next, { targetId: answer.targetId }),
    host.command("open recipes"),
  );
  assert.deepEqual(wrong, ["superseded", "done"]);
  assert.deepEqual(ran, ["list", "list", "list"]);
});

test("changes under way come first", async (t) => {
  const { host, ran, answers, recipes } = await setup(t);
  // The second one is not even sent when the command is given.
  void host.setEnabled("demo.recipes", true);
  void host.setEnabled("demo.recipes", false);
  assert.equal((await host.command("open recipes")).outcome, "noMatch");
  await host.setEnabled("demo.recipes", true);
  answers.authorize = () => {
    void host.setEnabled("demo.recipes", true);
    void host.add(recipes("Dishes"));
    return true;
  };
  assert.deepEqual(await host.command("open recipes"), { outcome: "stale", reason: "graph" });
  assert.deepEqual(ran, []);
});

test("a change asked for while another is awaited counts too", async (t) => {
  const { host, ran, answers, engine } = await setup(t);
  answers.authorize = () => {
    // Refused by the engine, so its graph stays the same.
    void host.unmount("nothing").catch(() => undefined);
    engine.before = async (method) => {
      if (method !== "unmount") return;
      engine.before = () => undefined;
      await new Promise((resolve) => setTimeout(resolve, 20));
      void host.setEnabled("demo.recipes", false);
    };
    return true;
  };
  assert.deepEqual(await host.command("open recipes"), { outcome: "stale", reason: "graph" });
  assert.deepEqual(ran, []);
});

test("components need an instance", async (t) => {
  const { host, ran } = await setup(t);
  const [definitionId, command] = ["demo.recipes.sorting", "reverse sorting"];
  assert.equal((await host.command(command)).outcome, "noMatch");
  await host.mount({ instanceId: "left", definitionId });
  assert.equal((await host.command(command)).outcome, "done");
  await host.mount({ instanceId: "right", definitionId });
  const which = question(await host.command(command));
  const right = { targetId: definitionId, instanceId: "right" };
  assert.equal((await host.choose(which, right)).outcome, "done");
  await host.unmount("left");
  assert.equal((await host.command(command)).outcome, "done");
  assert.deepEqual(ran, [{ sorted: "left" }, { sorted: "right" }, { sorted: "right" }]);
});

test("a module that the engine refuses changes nothing", async (t) => {
  const { host, ran, recipes } = await setup(t);
  const bad = recipes("Dishes");
  const [first] = bad.registration.definitions;
  assert.ok(first);
  const broken = { ...bad, registration: { ...bad.registration, definitions: [first, first] } };
  await assert.rejects(host.add(broken), /duplicate/);
  assert.equal((await host.command("open recipes")).outcome, "done");
  await host.remove("demo.recipes");
  await assert.rejects(host.remove("demo.recipes"), /not registered/);
  assert.equal((await host.command("open recipes")).outcome, "noMatch");
  await host.add(bad);
  assert.equal((await host.command("open dishes")).outcome, "done");
  assert.deepEqual(ran, ["list", "list"]);
});

test("the error of a handler reaches the caller", async (t) => {
  const { host } = await setup(t);
  const registration = {
    schemaVersion: 1,
    moduleId: "demo.bad",
    definitions: [{ id: "demo.bad.fail", kind: "action", ...label("Explode") }],
  } as const;
  const fail = () => Promise.reject(new Error("boom"));
  await host.add(defineModule(structuredClone(registration) as never, { "demo.bad.fail": fail } as never));
  await assert.rejects(host.command("explode"), /boom/);
  assert.equal((await host.command("open recipes")).outcome, "done");
});

test("every definition has exactly one handler", () => {
  const define = defineModule as (registration: unknown, handlers: object) => unknown;
  const registration = { definitions: [{ id: "a" }, { id: "toString" }] };
  const handler = () => undefined;
  assert.throws(() => define(registration, { a: handler }), /toString has no handler/);
  const more = { a: handler, toString: handler, b: handler };
  assert.throws(() => define(registration, more), /b is not in the registration/);
});

test("the context changes its revision only with its content", () => {
  const permissions = ["read"];
  const context = new ContextStore({ workspaceId: "w", locale: "tr", permissions });
  const first = context.snapshot;
  permissions.push("write");
  assert.deepEqual(first.permissions, ["read"], "a copy");
  assert.throws(() => (first.permissions as string[]).push("write"), TypeError);

  context.update({ locale: "tr", permissions: ["read"] });
  context.update({ schemaVersion: 2, revision: 9 } as never);
  assert.equal(context.snapshot, first);
  context.update({ route: "a" });
  assert.deepEqual([context.snapshot.route, context.snapshot.revision], ["a", 1]);
  context.update({ route: undefined });
  assert.deepEqual(["route" in context.snapshot, context.snapshot.revision], [false, 2]);
  context.update({ revision: 0, locale: "en" } as never);
  assert.equal(context.snapshot.revision, 3);
  assert.equal(first.revision, 0);
});
