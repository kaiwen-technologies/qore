# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/). Versioning: SemVer.

## [Unreleased]

### Added
- Engineering governance.
- `qore-core`: module graph, context snapshot, Turkish and English resolver with deterministic negation, typed parameters, risk and permission rules, freshness check and optional embedding suggestions.
- `Graph::choose` answers a clarification, and `Graph::update` replaces a module or changes nothing.
- `packages/sdk`: the host's side in TypeScript, with typed modules, a context store and a flow that runs nothing stale, unconfirmed or superseded.
- `stdio-host` example: the engine behind JSON lines.
- Version 1 JSON Schemas, TypeScript types and fixtures in `packages/contracts`.
- Independent `cli-host` example, synthetic command corpus, evaluation runner and latency benchmark.
- Commands in other words in the corpus, and a measurement of five embedding models (ADR-0004).

### Changed
- `EmbeddingProvider` names its own `min_similarity`, and every name of a target has a vector of its own.

### Fixed
- The plain form of a name alone ("not", "görev", "note") asks instead of opening the page with the inflected name.
- Negations split by apostrophes or word order, statement forms, altered numbers and plural commands no longer execute, after an independent review found that they did.
- A corrected verb, a question or a repeated word now asks (`uncertain`) instead of running; leftover negations and numbers beside symbols are refused.
