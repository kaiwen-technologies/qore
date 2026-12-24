# WP-00: model-free resolver (G05 Qore contract, G08 model-free part)

Date: 2026-12-24. Branch `feat/wp-00-resolver`. Hardware: Intel i5-12450H, 15.7 GB, Windows 11. Rust 1.99.1.

## Evaluation

`cargo run -p qore-core --example eval`, on the synthetic hand-written corpus (170 cases; see `datasets/command-evaluation`).

| Category | dev | holdout |
|---|---|---|
| exact | 17/17 | 15/15 |
| inflected | 8/8 | 10/10 |
| typo / STT-like | 5/5 | 6/7 |
| explicit module | 3/3 | 4/4 |
| context | 9/9 | 10/10 |
| negation | 12/12 | 22/22 |
| ambiguous | 3/4 | 9/10 |
| risky / denied | 8/8 | 11/11 |
| removed module | 3/3 | 4/4 |
| out of scope | 3/3 | 5/5 |
| **all** | **71/72** | **96/98** |

Wrong executions 2, risky wrong executions 0, negated 0, unpermitted 0, risky without confirmation 0.

### Holdout integrity

The corpus was committed before the resolver. The author of the resolver wrote it, so it is not blind. The first run scored dev 68/72 and holdout 95/98, and printed holdout failures. The fixes made afterwards were for dev failures (`not` treated as negation in Turkish, missing diacritics on verbs and route words) and for safety holes found by review. One of them also fixed the holdout case `ayarlari ac`. Nothing was changed to fix the remaining holdout failures, but the holdout is no longer unseen.

### Failures

- `not` (dev) and `görev` (holdout) open the list route instead of asking: a singular noun matches the plural label by inflection. These are the two wrong executions; both targets are low-risk routes.
- `opn settings` (holdout): words of three letters or fewer get no typo correction, and route words only tolerate missing diacritics.

## Weak areas

- Negation is a word list plus suffix rules. Verbs outside the built-in list and the registered action verbs are caught only by a few unmistakable suffixes. Generated tests cover 13 verbs in 10 forms, not the language.
- Plural and singular are not distinguished: `notları sil` with one selected note resolves to deleting that note (confirmation required).
- Numbers must be digits. No times, ranges, colours, weekdays or relative dates beyond today and tomorrow.
- Only the context locale's labels and grammar apply; mixed-language commands mostly fail.
- No multi-step commands, no navigation history, no paraphrase understanding.
- Words of removed modules stay in the vocabulary (without phrases) until the graph is dropped.
- The corpus is far smaller than specification section 58 suggests (2000). No real user or STT data.
- TypeScript types are hand-written and were not type-checked. CI (Ubuntu) has not run.

## Latency

`cargo run --release -p qore-core --example bench`, 20,000 calls per row, single thread, **while other builds were running** on the machine. Synthetic vocabulary of random syllables, two phrases per definition, three words per phrase, no context route. One run.

```
1000 definitions (2000 phrases, 433 nouns), built in 20 ms
  exact    n=20000 p50=0.040 ms p95=0.090 ms p99=0.162 ms max=1.565 ms  (19934 as intended)
  fuzzy    n=20000 p50=0.072 ms p95=0.163 ms p99=0.260 ms max=3.173 ms  (19934 as intended)
  no-match n=20000 p50=0.037 ms p95=0.087 ms p99=0.448 ms max=6.209 ms  (20000 as intended)
10000 definitions (20000 phrases, 3433 nouns), built in 260 ms
  exact    n=20000 p50=0.888 ms p95=2.300 ms p99=4.450 ms max=82.306 ms  (19993 as intended)
  fuzzy    n=20000 p50=1.719 ms p95=3.906 ms p99=5.834 ms max=51.154 ms  (19992 as intended)
  no-match n=20000 p50=0.180 ms p95=0.399 ms p99=0.899 ms max=17.836 ms  (20000 as intended)
```

p99 is inside the targets (exact < 5 ms, fuzzy < 15 ms) at both sizes; the 10k exact p99 of 4.45 ms has little margin. Maxima exceed the targets (exact 82 ms, fuzzy 51 ms at 10k); they were not investigated and may be scheduling noise. Real graphs with shared words will have longer postings than this benchmark. Memory was not measured.
