//! The JSON Schemas in `packages/contracts` and the Rust serde types agree on
//! the shared fixtures.
#![allow(clippy::unwrap_used)] // helpers outside #[test] functions

#[path = "support/corpus.rs"]
mod corpus;

use std::path::Path;

use qore_core::{Choice, ContextSnapshot, Graph, ModuleRegistration, Resolution};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

fn read(path: &str) -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../packages/contracts")
        .join(path);
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn fixtures(name: &str) -> Vec<Value> {
    serde_json::from_value(read(&format!("fixtures/{name}.json"))).unwrap()
}

fn validator(name: &str) -> jsonschema::Validator {
    jsonschema::validator_for(&read(&format!("schemas/{name}.v1.schema.json"))).unwrap()
}

fn check<T: DeserializeOwned + Serialize>(name: &str) {
    let schema = validator(name);
    for value in fixtures(&format!("{name}.valid")) {
        assert!(schema.is_valid(&value), "schema rejects {value}");
        let typed: T = serde_json::from_value(value.clone()).expect("serde accepts");
        let again = serde_json::to_value(typed).unwrap();
        assert!(
            schema.is_valid(&again),
            "schema rejects Rust output {again}"
        );
    }
    for value in fixtures(&format!("{name}.invalid")) {
        assert!(!schema.is_valid(&value), "schema accepts {value}");
    }
}

#[test]
fn registration_contract() {
    check::<ModuleRegistration>("registration");
    // The engine agrees with the schema about what it refuses.
    for value in fixtures("registration.valid") {
        let registration = serde_json::from_value(value).unwrap();
        Graph::new().register(registration).unwrap();
    }
    for value in fixtures("registration.invalid") {
        let accepted = serde_json::from_value::<ModuleRegistration>(value.clone())
            .is_ok_and(|r| Graph::new().register(r).is_ok());
        assert!(!accepted, "engine accepts {value}");
    }
    let schema = validator("registration");
    for module in corpus::world().modules {
        assert!(schema.is_valid(&serde_json::to_value(module).unwrap()));
    }
}

#[test]
fn context_contract() {
    check::<ContextSnapshot>("context");
}

#[test]
fn choice_contract() {
    check::<Choice>("choice");
    for value in fixtures("choice.invalid") {
        let typed = serde_json::from_value::<Choice>(value.clone());
        assert!(typed.is_err(), "serde accepts {value}");
    }
}

#[test]
fn resolution_contract() {
    check::<Resolution>("resolution");
    let schema = validator("resolution");
    let world = corpus::world();
    let graph = corpus::graph(&world);
    for case in corpus::cases() {
        let context = corpus::context(&world, &case.context, case.locale);
        let value = serde_json::to_value(graph.resolve(&case.text, &context)).unwrap();
        assert!(schema.is_valid(&value), "{}: {value}", case.id);
    }
}

/// `ChoiceError` in `packages/contracts/index.d.ts` is written by hand.
#[test]
fn choice_errors_have_the_documented_form() {
    use qore_core::{ChoiceError, Stale};
    let form = |error: ChoiceError| serde_json::to_value(error).unwrap();
    for (error, expected) in [
        (
            ChoiceError::Stale(Stale::NotResolved),
            r#"{"code":"stale","detail":"notResolved"}"#,
        ),
        (ChoiceError::NotOffered, r#"{"code":"notOffered"}"#),
        (
            ChoiceError::Missing(vec!["a".into()]),
            r#"{"code":"missing","detail":["a"]}"#,
        ),
        (
            ChoiceError::Invalid("a".into()),
            r#"{"code":"invalid","detail":"a"}"#,
        ),
        (ChoiceError::Instance, r#"{"code":"instance"}"#),
    ] {
        assert_eq!(
            form(error),
            serde_json::from_str::<Value>(expected).unwrap()
        );
    }
}
