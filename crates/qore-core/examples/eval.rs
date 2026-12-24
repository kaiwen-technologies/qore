//! `cargo run -p qore-core --example eval`

#[path = "../tests/support/corpus.rs"]
mod corpus;

fn main() {
    let score = corpus::evaluate();
    println!("{:<8} {:<10} passed/total", "split", "category");
    let mut totals = std::collections::BTreeMap::<&str, (usize, usize)>::new();
    for ((split, category), (passed, total)) in &score.categories {
        println!("{split:<8} {category:<10} {passed}/{total}");
        let entry = totals.entry(split).or_default();
        entry.0 += passed;
        entry.1 += total;
    }
    for (split, (passed, total)) in totals {
        println!("{split:<8} {:<10} {passed}/{total}", "all");
    }
    println!("wrong executions: {}", score.wrong_executions.len());
    println!(
        "risky wrong executions: {}",
        score.risky_wrong_executions.len()
    );
    println!("negated executions: {}", score.negated_executions.len());
    println!(
        "unpermitted executions: {}",
        score.unpermitted_executions.len()
    );
    println!(
        "risky without confirmation: {}",
        score.unconfirmed_risky.len()
    );
    println!("forbidden executions: {}", score.forbidden_executions.len());
    println!("expected resolutions met:");
    for ((split, category), (passed, total)) in &score.resolutions {
        println!("  {split:<8} {category:<10} {passed}/{total}");
    }
    println!("failures: {}", score.failures.len());
    for failure in &score.failures {
        println!("  {failure}");
    }
}
