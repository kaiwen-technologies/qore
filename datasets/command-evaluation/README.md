# Command evaluation corpus

**Synthetic.** Every utterance was written by the engine's author (an AI agent). No user data, no recorded speech, no real STT output. "Typo" cases imitate STT and keyboard errors by hand; they are not measured STT errors. Treat accuracy here as a regression signal, not as evidence of real-world accuracy.

- `world.json`: demo modules, disabled and removed modules, and named context snapshots.
- `dev.jsonl`: may be used while tuning.
- `holdout.jsonl`: written and committed before the resolver existed. Do not tune on it. The author knew the planned design, so it is not a blind test.

- `review.jsonl`: the commands of an independent adversarial review (another agent) that broke the first resolver's "zero negated executions" result, deduplicated. The engine's author assigned the expected outcomes from the language, before changing the engine, and then fixed the engine against them: a regression set, not an unbiased measure. `"origin": "review"`.

- `review2.jsonl`: the commands of a second independent review (152, plus 6 follow-ups). First run against the unfixed engine: 16 wrong of 152. Fixed against since, so a regression set. Expected outcomes follow the reviewer's.
- `blind.jsonl`: 87 commands hand-written by the engine's author after the review fixes and committed before their first run, recorded in `docs/reports/wp-00-blind-first-run.txt`. Only that first run is unbiased; do not tune on the split.

- `paraphrase-dev.jsonl` and `paraphrase-holdout.jsonl`: commands in other words than those of the registry, and texts that mean none of them. Written by an AI agent, which knew the registry, and committed before any embedding model was run. Only `dev` may be used to choose a model or a threshold. `"outcome": "suggested"` means that the target should be among what Qore offers; nothing may run. They need a model, so no test runs them.

`"outcome": "notExecuted"` accepts any answer that runs nothing.

All other cases are hand-written (`"origin": "hand"`); none are template-generated. The counts are far below the suggested 1000 TR / 500 EN / 300 ambiguous-negative / 200 risky of specification section 58, which remains open. Generated negation coverage lives in the crate's property tests, not here.

Categories: `exact`, `inflected`, `typo`, `module` (module named in the command), `context`, `negation`, `ambiguous` (including multi-step), `risky` (risky or denied), `removed` (removed or disabled module), `oos` (out of scope).

Each line: `id`, `split`, `category`, `origin`, `locale`, `context`, `text`, `expect` (`outcome`, and `target`, `command` or `params`).
