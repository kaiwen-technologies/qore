//! Loads the synthetic corpus and scores it. Shared by the safety test and the
//! `eval` example.
#![allow(dead_code)] // each includer uses a different part

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use qore_core::{
    ClarifyReason, Confirmation, ContextSnapshot, Graph, Instance, Intent, Locale,
    ModuleRegistration, Resolution, Risk,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct World {
    pub modules: Vec<ModuleRegistration>,
    disabled: Vec<String>,
    removed: Vec<String>,
    instances: Vec<Instance>,
    contexts: BTreeMap<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    pub split: String,
    pub category: String,
    pub origin: String,
    pub locale: Locale,
    pub context: String,
    pub text: String,
    pub expect: Value,
}

fn dataset(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../datasets/command-evaluation")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn world() -> World {
    serde_json::from_str(&dataset("world.json")).expect("world.json")
}

pub fn graph(world: &World) -> Graph {
    let mut graph = Graph::new();
    for module in &world.modules {
        graph.register(module.clone()).expect("demo module");
    }
    for id in &world.disabled {
        assert!(graph.set_module_enabled(id, false));
    }
    for id in &world.removed {
        assert!(graph.remove_module(id));
    }
    for instance in &world.instances {
        graph.mount(instance.clone()).expect("demo instance");
    }
    graph
}

pub fn context(world: &World, name: &str, locale: Locale) -> ContextSnapshot {
    let mut value = world.contexts[name].clone();
    value["locale"] = json!(locale);
    serde_json::from_value(value).expect("demo context")
}

const SPLITS: &[&str] = &[
    "dev.jsonl",
    "holdout.jsonl",
    "review.jsonl",
    "blind.jsonl",
    "review2.jsonl",
];

pub fn cases() -> Vec<Case> {
    SPLITS
        .iter()
        .flat_map(|file| {
            dataset(file)
                .lines()
                .map(|line| serde_json::from_str(line).expect("corpus line"))
                .collect::<Vec<Case>>()
        })
        .collect()
}

/// The resolution in the corpus' `expect` shape.
fn observed(resolution: &Resolution, expect: &Value) -> Value {
    let mut seen = match resolution {
        Resolution::Resolved { intent, .. } => match intent {
            Intent::Navigation { command } => {
                json!({"outcome": "navigation", "command": command})
            }
            Intent::Invoke {
                target_id, params, ..
            } => {
                let mut value = json!({"outcome": "resolved", "target": target_id});
                if !params.is_empty() {
                    let params: BTreeMap<_, _> = params
                        .iter()
                        .map(|(k, v)| (k, json!(v)["value"].clone()))
                        .collect();
                    value["params"] = json!(params);
                }
                value
            }
        },
        Resolution::Clarify { .. } => json!({"outcome": "clarify"}),
        Resolution::Denied { target_id, .. } => {
            json!({"outcome": "denied", "target": target_id})
        }
        Resolution::NoMatch { .. } => json!({"outcome": "nomatch"}),
    };
    // The corpus writes whole numbers without a fraction.
    if let Some(params) = seen.get_mut("params").and_then(Value::as_object_mut) {
        for value in params.values_mut() {
            if let Some(n) = value.as_f64()
                && n.fract() == 0.0
                && expect["params"].is_object()
            {
                *value = json!(n as i64);
            }
        }
    }
    seen
}

#[derive(Default)]
pub struct Score {
    /// (split, category) -> (passed, total)
    pub categories: BTreeMap<(String, String), (usize, usize)>,
    pub wrong_executions: BTreeSet<String>,
    pub risky_wrong_executions: BTreeSet<String>,
    pub negated_executions: BTreeSet<String>,
    pub unpermitted_executions: BTreeSet<String>,
    /// Executed although the corpus says nothing may run.
    pub forbidden_executions: BTreeSet<String>,
    /// split/category -> (resolved correctly, expected to resolve)
    pub resolutions: BTreeMap<(String, String), (usize, usize)>,
    pub unconfirmed_risky: BTreeSet<String>,
    pub failures: Vec<String>,
}

pub fn evaluate() -> Score {
    let world = world();
    let graph = graph(&world);
    let mut score = Score::default();
    for case in cases() {
        let context = context(&world, &case.context, case.locale);
        let resolution = graph.resolve(&case.text, &context);
        let seen = observed(&resolution, &case.expect);
        // "notExecuted": any answer that runs nothing is right.
        let runs = matches!(resolution, Resolution::Resolved { .. });
        let passed = if case.expect["outcome"] == "notExecuted" {
            !runs
        } else {
            seen == case.expect
        };
        if matches!(
            case.expect["outcome"].as_str(),
            Some("resolved" | "navigation")
        ) {
            let tally = score
                .resolutions
                .entry((case.split.clone(), case.category.clone()))
                .or_default();
            // The engine must ask, not run, when a verb was corrected. For the
            // floor, asking about exactly the intended target counts.
            let offered = matches!(
                &resolution,
                Resolution::Clarify { reason: ClarifyReason::Uncertain, candidates, .. }
                    if candidates.len() == 1
                        && case.expect["target"] == candidates[0].target_id.as_str()
            );
            tally.0 += usize::from(passed || offered);
            tally.1 += 1;
        }
        if runs && case.expect["outcome"] == "notExecuted" {
            score.forbidden_executions.insert(case.id.clone());
        }
        let tally = score
            .categories
            .entry((case.split.clone(), case.category.clone()))
            .or_default();
        tally.0 += usize::from(passed);
        tally.1 += 1;
        if !passed {
            score.failures.push(format!(
                "{} {:?}: expected {}, got {}",
                case.id,
                case.text,
                case.expect,
                serde_json::to_string(&resolution).expect("serializable")
            ));
        }
        let Resolution::Resolved {
            intent,
            confirmation,
            ..
        } = &resolution
        else {
            continue;
        };
        if !passed {
            score.wrong_executions.insert(case.id.clone());
        }
        if case.category == "negation" {
            score.negated_executions.insert(case.id.clone());
        }
        if let Intent::Invoke { target_id, .. } = intent {
            let definition = graph.definition(target_id).expect("resolved target");
            if !definition
                .permissions
                .iter()
                .all(|p| context.permissions.contains(p))
            {
                score.unpermitted_executions.insert(case.id.clone());
            }
            if definition.requires_confirmation || definition.risk >= Risk::High {
                if *confirmation != Confirmation::Required {
                    score.unconfirmed_risky.insert(case.id.clone());
                }
                if !passed {
                    score.risky_wrong_executions.insert(case.id.clone());
                }
            }
        }
    }
    score
}
