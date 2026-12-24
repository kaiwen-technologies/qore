# Architecture

```
text -> normalize -> negation -> grammar -> exact alias -> lexical/fuzzy -> (embedding) -> rank -> typed resolution
                                      ^ graph (registered definitions)   ^ context snapshot (scope, permissions)
```

- **Graph:** definitions of routes, actions and components registered by modules, plus live instances. Every change raises a revision.
- **Context:** an immutable snapshot supplied by the host. It limits candidates before scoring.
- **Resolution:** resolved, needs clarification, denied or no match. It carries the graph and context revisions so that the host can reject stale results.
- **Embeddings:** an optional provider. Without one, resolution stays lexical.

Decisions are in `docs/adr/`.
