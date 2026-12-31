# ADR-0002: Lexical matching and the embedding tier

Status: Accepted. Date: 2026-12-24. ADR-0004 replaces the similarity floor and records the first measurement of real models.

## Decision

- One crate, `qore-core`, with modules `graph`, `context`, `normalize`, `grammar`, `resolve`. Dependencies: `serde`, `serde_json`, `unicode-normalization`; `jsonschema` for tests only.
- Labels and aliases are indexed by word per locale. Tiers: exact (including noun inflection), then fuzzy (missing diacritics; Damerau-Levenshtein 1 for 4-7 letters, 2 for longer; same first letter; never for a word that is already registered, and not for verbs, see ADR-0001), then partial names as `clarify`.
- Turkish suffix handling removes a short list of noun suffixes and undoes consonant softening. It is not a morphological analyser. The verb of an action phrase (last word in Turkish, first in English) never takes noun suffixes.
- Ranking: module named, then words matched, then closeness to the modal, route or route's module. Ties become `clarify`. No numeric score is exposed: the weights in specification 24.3 are uncalibrated and there is no model signal.
- `EmbeddingProvider` is synchronous and consulted only when the text is otherwise unrecognised. Its suggestions are **always `clarify`**, never an execution, because no model or threshold has been evaluated. The 0.6 similarity floor is a placeholder.
- Parameters: at most one per type (entity: per entity kind; enums are unrestricted), because two numbers in one command cannot be told apart.

## Consequences

Semantic paraphrases are not understood. Revisit the embedding tier after a model download is approved and the corpus has been run against a real model.
