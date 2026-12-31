# ADR-0004: Embedding models: measured, and none recommended yet

Status: Accepted as an engineering decision; it gives no new rights. Date: 2026-12-31.

## Context

ADR-0002 left the embedding tier without a model, because none had been measured. The owner allowed the downloads on 2026-12-31.

## Measurement

138 commands in other words than those of the registry (92 Turkish, 46 English) and 28 texts that mean none of them, against the 29 targets of the enabled modules in `datasets/command-evaluation/world.json`. An AI agent wrote them and committed them (`2a48498`) before any model had run. Half (`paraphrase-dev.jsonl`) was used to compare; the other half was run once with the threshold chosen before. The models ran in Python with ONNX Runtime 1.32 and two threads on a Windows laptop, not in Qore. Permissions were not applied.

How often the right target is the first, among the first three and among the first five, with one vector per name:

| Model, file | Size | Half | 1 | 3 | 5 | Per text (median) |
|---|---|---|---|---|---|---|
| multilingual-e5-small, int8 | 118 MB | dev | 41% | 64% | 72% | 3.4 ms |
| multilingual-e5-small, full | 470 MB | dev | 36% | 57% | 72% | 6.2 ms |
| paraphrase-multilingual-MiniLM-L12-v2, uint8 | 118 MB | dev | 29% | 55% | 62% | 3.8 ms |
| multilingual-e5-base, int8 | 278 MB | dev | 41% | 67% | 77% | 10.7 ms |
| gte-multilingual-base, int8 | 340 MB | dev | 45% | 71% | 80% | 9.8 ms |
| bge-m3, int8 | 568 MB | dev | 43% | 64% | 75% | 20.4 ms |
| multilingual-e5-small, int8 | 118 MB | holdout | 26% | 51% | 61% | 3.7 ms |
| **gte-multilingual-base, int8** | 340 MB | **holdout** | **35%** | **72%** | **83%** | 9.8 ms |

The files came from `onnx-community/gte-multilingual-base` (`2edbf5e`), `intfloat/multilingual-e5-small` (`614241f`), `sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2` (`e8f8c21`), `Xenova/multilingual-e5-base` and `Xenova/bge-m3`.

With its threshold of 0.571, gte offered something for 8 of the 14 unrelated texts of the holdout, and e5-small (0.843) for 11.

## Decision

- Suggestions stay suggestions. The first one is wrong two times out of three, so nothing may ever run because of an embedding.
- No model is recommended for now. The best one is large, and more than half of what means nothing would still get an answer. A host with few targets, as Qne is today, gains little.
- If a host needs this tier, `gte-multilingual-base` (Apache-2.0) is the one to start from.
- The host's provider names its own `min_similarity`. The useful values of these models lie between 0.35 and 0.85, so one number in Qore was wrong for all.
- Each name has a vector of its own, together with the name of the module; the best one counts. Before, all names of a target were one text. For gte on the holdout the right target was among the first five 83% instead of 78% of the time, but the first 35% instead of 41%. On the development half five of the six models got better at the first five, and MiniLM got worse. The difference is small.

## Not known

Real users, real speech errors, long registries, good descriptions of targets (the test world has none), memory use, and the models inside Qore or Qne. With 69 commands in a half, a difference of a few percent means nothing.
