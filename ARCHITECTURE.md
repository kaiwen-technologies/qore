# Architecture

```
text -> normalize -> negation -> navigation -> exact phrase -> fuzzy -> partial -> (embedding) -> typed resolution
                                      ^ graph (registered definitions)   ^ context snapshot (scope, permissions)
```

`crates/qore-core`:

| Module | Contents |
|---|---|
| `graph` | Definitions registered and updated atomically per module, mounted component instances, revision, word index |
| `choose` | Turns the user's answer to a clarification into a checked intent |
| `context` | The immutable snapshot the host passes with each command |
| `normalize` | NFC, locale case folding, tokens, Turkish noun suffixes, edit distance |
| `grammar` | Negation, navigation, filler and polite forms, typed values |
| `resolve` | Matching, ranking, permissions, resolutions, freshness, embedding fallback |

- **Resolution:** `resolved`, `clarify`, `denied` or `noMatch`, stamped with workspace ID, graph revision and context revision. Qore never executes.
- **Embeddings:** an optional provider that can only suggest. None ships.
- **Contracts:** `packages/contracts` holds the version 1 JSON Schemas, TypeScript types and fixtures shared with the Rust tests.
- **TypeScript SDK:** `packages/sdk` is the host's side: context revisions, typed modules, and the order resolve, confirm, authorize, check, run. The host supplies the transport to the engine.
- **Example hosts:** `examples/cli-host` and `examples/stdio-host`, independent of Qne.

Decisions are in [`docs/adr/`](docs/adr/README.md). Measured results are in [`docs/reports/`](docs/reports/wp-00-resolver.md).
