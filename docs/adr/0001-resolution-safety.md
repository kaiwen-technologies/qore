# ADR-0001: Resolution safety rules

Status: Accepted. Date: 2026-12-24.

## Context

Specification sections 24.3 and 58 require that negated, unpermitted and unconfirmed risky commands never execute. There is no model, and there may never be a reliable one.

## Decision

- **A command resolves only if every word is accounted for:** the phrase, typed values, the module name, filler words, and for routes the words around a route name. One unknown word blocks execution.
- **Negation is checked first** with closed word lists and Turkish verb morphology, and rejects the whole command. It errs towards rejecting. A bare `-ma`/`-me` form (also a verbal noun) is negation unless a later verb follows it, it is part of a registered multi-word phrase, or it names a route or component. Negative suffixes split off by an apostrophe, space or punctuation count too.
- **A verb is not corrected.** At the verb position of an action only missing diacritics (and in English a dropped or swapped letter) are accepted, because a changed verb is often a statement (`tamamladı`) or a negation.
- **Nothing is silently reinterpreted.** A number keeps its sign; the locale decides the decimal mark; malformed grouping is refused. A plural where one entity is taken becomes `clarify`, as does a risky target named in the other number. Apostrophes cut off only known noun suffixes.
- **Denied is returned only for exact matches.** It carries the target ID and the missing permissions, and no label. The reader of a resolution is the trusted host, which registered that ID itself. The host decides what to tell the user. Disabled, removed and unmounted targets are indistinguishable from unknown text, and a fuzzy match on a forbidden target returns `noMatch`, so typos cannot probe for targets. Clarifications never list unpermitted targets.
- **No substitution:** if the best-ranked match is forbidden, a lower-ranked permitted one is not used. Among equally ranked matches, forbidden ones are dropped.
- **Risky** means `requiresConfirmation` or risk `high`/`critical`. Registration rejects high or critical risk without `requiresConfirmation` (as in Qne ADR-0002). Resolutions of risky targets always say `confirmation: required`; fuzzy matches on them become `clarify`.
- **Multi-step commands are not supported.** A command with a conjunction that does not match as a whole returns `multiStep`. Nothing runs halfway.
- **Freshness:** a resolution carries the workspace ID and the graph and context revisions; `check_fresh` rejects a mismatch and rechecks permissions.
- A context with an unknown schema version returns `unsupportedContext`. With more than 1,000 context items no entity is picked.
- Input over 512 characters or 32 words is rejected, not truncated.

## Consequences

False rejections are the accepted cost, including verb typos: "silmeyi unutma", "don't forget to" and polite negative questions ("açmaz mısın") are all refused. The host must bump its context revision on every change, keep authorizing, and bind a confirmation to the exact target and parameters.
