# ADR-0003: Answering a clarification and updating a module

Status: Accepted by the owner on 2026-12-28. Date: 2026-12-25.

## Context

Doubt gives `clarify` (ADR-0001), but the host had no way to go on from there: it would have had to build an intent itself, without Qore's rules. And updating a module meant removing it first, so a faulty update left nothing registered.

## Decision

1. **`Graph::choose` answers a clarification.** It accepts only a target that was offered, and only while workspace, graph and context are unchanged. Parameters are checked as if they had been said: type, limits, allowed values, and entities only from the context.
2. **Choosing is not confirming.** A risky target still resolves with `confirmation: required`.
3. **A candidate carries what the command said** (`params`), what is missing, and the instances to pick from. An entity is left out when the command used a plural, because "delete notes" does not mean the one selected note.
4. **`Graph::update` replaces a module or changes nothing.** The module stays disabled if it was. Components that still exist stay mounted. Every earlier resolution becomes stale.

5. **The SDK keeps the order.** `packages/sdk` asks for confirmation first and lets the engine check freshness last, directly before the handler. Any change of context or modules on the way, or a newer command, means that nothing runs.

## Consequences

- The host needs one more call and never builds an intent itself.
- The version 1 schemas get a new file, optional fields and the tier `chosen`. Nothing has been published, so the version stays 1. After a release this would be a new version, because readers of the old schema refuse unknown fields.
- Any change of the context makes a clarification stale, even one that has nothing to do with it. The host then resolves the text again.

## Reversal

Remove the two functions and the added fields; nothing else depends on them.
