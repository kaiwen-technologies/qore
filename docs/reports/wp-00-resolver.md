# WP-00: model-free resolver (G05 Qore contract, G08 model-free part)

Date: 2026-12-24. Branch `feat/wp-00-resolver`. Hardware: Intel i5-12450H, 15.7 GB, Windows 11. Rust 1.99.1.

## The earlier safety result was wrong

The first version of this report said that no negated command executed. **An independent review disproved that** with new commands. The zero was true only of the corpus written by the engine's author. The reviewer found:

- An apostrophe cut Turkish negation off the verb: `görevi tamamla'ma` and `temayı koyu değiştir'me` executed; `notu sil'me` and `notu sil'meyin` resolved to delete.
- Statement forms executed through fuzzy matching: `görevi tamamladı`, `temayı koyu değiştirdi`, `değiştirir`.
- Inverted negation offered the negated action: `silme notu`, `silme bu notu`, `tamamlama görevi`.
- Numbers were silently altered: `-5` became 5, `1.000` became 1, `log set 2,5` became 25.
- A plural (`notları sil`, `delete notes`) picked the one selected item.
- Smaller: `delete nothing`, `mustn't delete`, `stop delete note` and `don´t delete` were not reported as negated; entity labels were re-tokenized for every candidate; the context schema version and the schema's name limits were not enforced; the safety test would have passed an engine that resolved nothing.

All of these are fixed. That does not make negation handling complete: it is still a word list and suffix rules, and the next reviewer may find another form.

## Evaluation

`cargo run -p qore-core --example eval`. All commands are synthetic.

### The only unbiased number: `blind`, first run

87 commands written after the fixes by the engine's author, committed before being run, and run once against the engine at `4f7aee5`. Raw output: [wp-00-blind-first-run.txt](wp-00-blind-first-run.txt). The engine has not been changed since. The author knew the rules, so this is not independent.

| Category | passed |
|---|---|
| command | **14/28** |
| negation | 30/30 |
| statement or question | 10/10 |
| number | 7/7 |
| plural | 3/3 |
| ambiguous | 2/3 |
| removed module | 2/2 |
| out of scope | 4/4 |
| **all** | **72/87** |

Negated, forbidden, unpermitted and unconfirmed risky executions: 0.

Half of the ordinary commands were not understood. All 14 command failures ran nothing (`noMatch`): extra words (`yeni bir görev ekle`, `bugün için görev ekle`, `250 lira ödeme gönder`, `could you open the settings`, `take me to my notes`, `add a new task for tomorrow`), unregistered synonyms (`bunu bitir`, `dışarı aktar`, `bir önceki sayfaya dön`, `bildirimleri kapat`), a formal imperative (`tamamlayın`) and inflected values (`yarına`, `aydınlık olarak`). The one other failure, `günlük`, opened a low-risk route instead of asking.

### Regression splits (tuned against or seen; not evidence of accuracy)

| Split | passed | note |
|---|---|---|
| dev | 71/72 | used while tuning |
| holdout | 96/98 | first run 95/98; seen since |
| review | 243/250 | the reviewer's commands; the engine was fixed against them |

`review` holds the reviewer's commands, deduplicated (250), with outcomes assigned from the language before the fixes: negation 132/132, statement 33/33, number 8/8, plural 4/4, denied 2/2, garbled 36/38, command 19/23, fuzzy 3/4, ambiguous 4/6. It still fails: `bütün notları sil`, `tüm notları silin`, `notu silsene`, `delete all note` (asks to confirm), `delete al notes` and `ödeme göndersene` (both nothing), and `görev` (opens the list).

Over all 507 commands: negated 0, forbidden 0, unpermitted 0, risky without confirmation 0, risky wrong executions 0. Wrong executions 4 (`not`, `görev` twice, `günlük`), all low-risk routes.

### Holdout integrity

The holdout was committed before the resolver, by the resolver's author. Its first run printed failures, and one later fix for a dev failure also fixed a holdout case.

## Test gates

The safety test covers every split. The new resolution floor (at least 75% of expected resolutions per category) covers dev, holdout and review only; `blind` would fail it (command 12/26 excluding the two expected denials), and gating on it would turn it into tuning data. The 75% figure was chosen after seeing the regression results.

## Weak areas

- Command understanding is narrow: see the blind result. Every word must be registered or known.
- Turkish verbs are no longer corrected for typos, only for missing diacritics. In the benchmark, one-letter typos resolved in 19,934 of 20,000 cases before and 15,514 now (1k definitions).
- Negation is a word list plus suffix rules. Verbs outside the built-in list and the registered action verbs are caught only by a few unmistakable suffixes.
- Over-rejection is deliberate: `bildirimleri kapatmayı unutma` and polite negative questions are refused.
- A singular noun can still open a plural route (`görev`).
- Numbers must be digits. No times, ranges, weekdays or relative dates beyond today and tomorrow.
- Only the context locale applies. No multi-step commands, history or paraphrase.
- The corpus is far below the 2000 cases of specification section 58. No real user or STT data.
- TypeScript types are not type-checked. CI (Ubuntu) has not run.

## Latency

`cargo run --release -p qore-core --example bench`, 20,000 calls per row, single thread, other builds running. Synthetic random-syllable vocabulary, two phrases per definition, three words per phrase. One run, after the fixes.

```
1000 definitions (2000 phrases, 433 nouns), built in 32 ms
  exact    n=20000 p50=0.037 ms p95=0.094 ms p99=0.188 ms max=3.642 ms  (19934 as intended)
  fuzzy    n=20000 p50=0.064 ms p95=0.140 ms p99=0.234 ms max=1.758 ms  (15514 as intended)
  no-match n=20000 p50=0.028 ms p95=0.054 ms p99=0.092 ms max=0.569 ms  (20000 as intended)
10000 definitions (20000 phrases, 3433 nouns), built in 178 ms
  exact    n=20000 p50=0.358 ms p95=0.930 ms p99=1.308 ms max=7.558 ms  (19993 as intended)
  fuzzy    n=20000 p50=1.083 ms p95=2.458 ms p99=3.013 ms max=7.599 ms  (16019 as intended)
  no-match n=20000 p50=0.115 ms p95=0.247 ms p99=0.369 ms max=2.409 ms  (20000 as intended)
```

p99 is inside the targets (exact < 5 ms, fuzzy < 15 ms). Maxima in this run were under 8 ms; an earlier run of the pre-fix engine reached 82 ms under load, so maxima are not stable. Memory was not measured, and entity matching with many context items is not benchmarked.
