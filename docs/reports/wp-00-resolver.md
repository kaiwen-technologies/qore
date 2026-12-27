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

The first version of this correction said all of these were fixed. **That was overstated**: the examples reported were fixed, not the whole classes. A second review still found negations being offered and symbols being dropped from numbers.

## Round two: the best available independent figure

An independent reviewer ran new commands against the engine after the first round of fixes. **First-run result: 152 commands, 16 wrong: 7 offers of a negated action and 9 executions of low-risk actions.** No negated command and no unconfirmed risky action executed. This is the only measurement made by someone other than the engine's author on commands the engine had not seen, so it is the figure to quote.

The reviewer's raw output marks 19 rows. The other three were judgement calls: `finish task?` and `raporları görevi tamamla` (now ask), and `görevi görevi tamamla` (now asks).

Fixed at `8cb3f71`:

- A later verb no longer excuses a bare `-ma`/`-me`: unless a full match accounts for it, the command is `negated` (`silme notu sil`, `görev ekleme görev ekle`).
- Symbols and currency signs beside digits refuse the number (`%50`, `$5`, `#3`, `5°`).
- A corrected verb asks instead of running, in both languages (`compete task`, `star workout`). Missing diacritics alone still run. **Cost:** `strat workout` and `creat note`, previously understood, now ask.
- A question about an action asks (`finish task?`); polite requests (`açar mısın?`) still run.
- A plural item name or a repeated noun asks.

## Evaluation

`cargo run -p qore-core --example eval`. All commands are synthetic.

### `blind`, first run (author-written)

87 commands written after the fixes by the engine's author, committed before being run, and run once against the engine at `4f7aee5`. Raw output: [wp-00-blind-first-run.txt](wp-00-blind-first-run.txt). The engine has changed since (round two); the table is the first run. The author knew the rules, so this is not independent.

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

| Split | passed now | note |
|---|---|---|
| dev | 70/72 | used while tuning |
| holdout | 95/98 | first run 95/98; seen since |
| review | 243/250 | first reviewer's commands; fixed against |
| review2 | 158/158 | second reviewer's commands (152 plus 6 follow-ups); fixed against |
| blind | 72/87 | same count as its first run |

`review` outcomes by category: negation 132/132, statement 33/33, number 8/8, plural 4/4, denied 2/2, garbled 38/38, command 19/23, fuzzy 3/4, ambiguous 4/6. It still fails `bütün notları sil`, `tüm notları silin`, `notu silsene`, `delete all note` (asks to confirm), `delete al notes`, `ödeme göndersene` and `görev`.

The author assigned `review` outcomes from the language before changing the engine, but **git cannot prove it**: `review.jsonl` was committed after the fix. The same holds for `review2`, whose expectations follow the reviewer's.

Over all 665 commands: negated 0, forbidden 0, unpermitted 0, risky without confirmation 0, risky wrong executions 0. Wrong executions 4 (`not`, `görev` twice, `günlük`), all low-risk routes. These zeros describe this corpus only; the last two zeros claimed here did not survive review.

### Holdout integrity

The holdout was committed before the resolver, by the resolver's author. Its first run printed failures, and one later fix for a dev failure also fixed a holdout case.

## Test gates

The safety test covers every split. The resolution floor (at least 75% of expected resolutions per category) covers dev, holdout, review and review2. Since round two it also counts an `uncertain` offer of exactly the intended target, because a corrected verb must no longer run; without that change holdout typos (5/7) would fail it. `blind` would fail it (command 12/26 excluding the two expected denials), and gating on it would turn it into tuning data. The 75% figure was chosen after seeing the regression results.

## Weak areas

- Command understanding is narrow: see the blind result. Every word must be registered or known.
- Verb typos never run. Turkish verbs are matched only up to diacritics; English verb typos ask. In the benchmark, one-letter typos resolved in 19,934 of 20,000 cases before and 15,514 now (1k definitions).
- Negation is a word list plus suffix rules. Verbs outside the built-in list and the registered action verbs are caught only by a few unmistakable suffixes.
- Over-rejection is deliberate: `bildirimleri kapatmayı unutma` and polite negative questions are refused.
- A singular noun can still open a plural route (`görev`).
- Numbers must be digits. No times, ranges, weekdays or relative dates beyond today and tomorrow.
- Only the context locale applies. No multi-step commands, history or paraphrase.
- The corpus is far below the 2000 cases of specification section 58. No real user or STT data.
- TypeScript: `tsc` 7.1.2 `--noEmit --strict` accepts `index.d.ts` with the valid fixtures typed against it (run by hand, not part of CI). CI (Ubuntu) has not run.

## Latency

`cargo run --release -p qore-core --example bench`, 20,000 calls per row, single thread, other builds running. Synthetic random-syllable vocabulary, two phrases per definition, three words per phrase. One run, after the round-two fixes.

```
1000 definitions (2000 phrases, 433 nouns), built in 18 ms
  exact    n=20000 p50=0.038 ms p95=0.082 ms p99=0.139 ms max=0.826 ms  (19934 as intended)
  fuzzy    n=20000 p50=0.070 ms p95=0.147 ms p99=0.207 ms max=2.278 ms  (15514 as intended)
  no-match n=20000 p50=0.032 ms p95=0.061 ms p99=0.091 ms max=0.519 ms  (20000 as intended)
10000 definitions (20000 phrases, 3433 nouns), built in 188 ms
  exact    n=20000 p50=0.410 ms p95=0.968 ms p99=1.253 ms max=5.839 ms  (19993 as intended)
  fuzzy    n=20000 p50=0.925 ms p95=2.208 ms p99=2.689 ms max=11.460 ms  (16019 as intended)
  no-match n=20000 p50=0.154 ms p95=0.297 ms p99=0.524 ms max=2.647 ms  (20000 as intended)
```

p99 is inside the targets (exact < 5 ms, fuzzy < 15 ms). Maxima in this run were under 12 ms; an earlier run of the pre-fix engine reached 82 ms under load, so maxima are not stable. Memory was not measured, and entity matching with many context items is not benchmarked.

## Addendum, 2026-12-25: the four wrong executions

The numbers above are those of the commit they were measured at. All four wrong executions (`not`, `görev` twice, `günlük`) were the plain form of an inflected name, said alone. That now asks, and the safety test allows no wrong execution at all.

| Split | before | after |
|---|---|---|
| dev | 70/72 | 71/72 |
| holdout | 95/98 | 96/98 |
| review | 243/250 | 244/250 |
| review2 | 158/158 | 158/158 |
| blind | 72/87 | 73/87 |

No other result changed. The rule was written **after seeing these cases**, one of them from `blind`, so none of the splits is evidence for it, and `blind` is no longer blind for this kind. Command understanding is as narrow as before.
