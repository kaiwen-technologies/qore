# Qore - agent instructions

Qore is an independent, local, LLM-free semantic UI engine. Text in, typed intent out. The host navigates, authorizes and executes.

Product authority: section 24 and sections 55-65 of `docs/specifications/MASTER_SPECIFICATION.md` in the `qne` repository.

## Boundaries

- No dependency on Qne, Tauri, React, SQLite, a speech engine or a specific embedding provider in `crates/qore-core`.
- Qore never executes anything and never grants permission. The host rechecks revision, target and permission before executing.
- Low confidence or ambiguity returns a clarification, never a guess. Negation is handled deterministically and must never resolve to the negated action.
- Start with modules inside `qore-core`. Split a crate only when something needs it separately.

## Commands

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```

## Rules that always apply

- Work on a feature branch. Conventional Commits, small atomic commits, draft PRs.
- No force-push, hard reset, merge, release, visibility change or license choice without the owner's explicit approval.
- Never download model weights, tokenizers, OCR data or datasets, directly or through a dependency's build script or default feature. Mock-based results are never reported as real-model results.
- Never commit secrets, personal data or user databases. Never log payloads, tokens or user text.
- Claim only what was run. A result needs its command and output recorded; anything skipped, blocked or unmeasured is written down as such.
- A change to approved product scope needs the owner's approval. A reversible technical decision needs an ADR.
- Add a dependency only when it is used. Record why in the PR.
