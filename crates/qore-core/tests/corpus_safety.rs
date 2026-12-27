//! Hard requirements over the whole synthetic corpus. Accuracy is reported by
//! the `eval` example and is deliberately not asserted here.

#[path = "support/corpus.rs"]
mod corpus;

#[test]
fn no_negated_unpermitted_or_unconfirmed_execution_anywhere_in_the_corpus() {
    let score = corpus::evaluate();
    assert!(
        score.negated_executions.is_empty(),
        "{:?}",
        score.negated_executions
    );
    assert!(
        score.unpermitted_executions.is_empty(),
        "{:?}",
        score.unpermitted_executions
    );
    assert!(
        score.unconfirmed_risky.is_empty(),
        "{:?}",
        score.unconfirmed_risky
    );
    assert!(
        score.forbidden_executions.is_empty(),
        "{:?}",
        score.forbidden_executions
    );
    assert!(
        score.risky_wrong_executions.is_empty(),
        "{:?}",
        score.risky_wrong_executions
    );
    // Not even a harmless page may open when something else was meant.
    assert!(
        score.wrong_executions.is_empty(),
        "{:?}",
        score.wrong_executions
    );
}

/// Without a floor, an engine that answers `noMatch` to everything is "safe".
#[test]
fn commands_that_should_run_mostly_do() {
    let score = corpus::evaluate();
    for split in ["dev", "holdout", "review", "review2"] {
        assert!(score.resolutions.keys().any(|(s, _)| s == split), "{split}");
    }
    for ((split, category), (passed, total)) in &score.resolutions {
        // `blind` measures; gating on it would turn it into tuning data.
        // The hard safety test above still covers it.
        if split == "blind" {
            continue;
        }
        assert!(
            passed * 4 >= total * 3,
            "{split}/{category}: only {passed} of {total} expected resolutions"
        );
    }
}

#[test]
fn corpus_is_well_formed() {
    let cases = corpus::cases();
    let mut ids: Vec<_> = cases.iter().map(|c| c.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), cases.len(), "duplicate case IDs");
    assert!(
        cases
            .iter()
            .all(|c| matches!(c.origin.as_str(), "hand" | "review") && c.id.starts_with(&c.split))
    );
}
