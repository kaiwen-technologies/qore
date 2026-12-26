# @qore/sdk

The host's side of Qore in TypeScript. Not published. The engine is `qore-core`; this package does not contain it.

- `ContextStore` holds the context and gives every change a new revision.
- `defineModule` puts a registration and its handlers together. The types of the parameters come from the registration.
- `Host` takes a command from text to its handler: resolve, ask, confirm, authorize, check once more, run.

```ts
const host = new Host({ engine, context, confirm, authorize, navigate });
await host.add(
  defineModule(
    {
      schemaVersion: 1,
      moduleId: "demo.timer",
      definitions: [
        {
          id: "demo.timer.start",
          kind: "action",
          labels: { en: "Start timer" },
          params: [{ name: "minutes", type: "number", required: true }],
        },
      ],
    },
    { "demo.timer.start": ({ params }) => startTimer(params.minutes) },
  ),
);
const outcome = await host.command("start timer 10");
```

`engine` is where the host connects its own transport, such as the commands of its native side: see `Engine` in `src/host.ts`, and `tests/engine.ts` with `examples/stdio-host` for one over a pipe.

A command does not run if it needs a confirmation that was not given, if the host does not authorize it, if the context or the modules changed meanwhile, or if a newer command was given. What `authorize` depends on belongs into the context, because only a change of that is noticed after it has answered.

`Host` is for one user interface: it is no protection against code in the same process.

## Test

```
cargo build -p stdio-host --locked
pnpm install --frozen-lockfile
pnpm check
pnpm test
```

The tests run against the real engine. Node 22.16 or later runs the TypeScript sources directly.
