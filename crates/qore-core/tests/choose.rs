//! Answering a clarification, and updating a module while it is in use.
#![allow(clippy::unwrap_used)] // helpers outside #[test] functions

use std::collections::BTreeMap;

use qore_core::{
    Choice, ChoiceError, ClarifyReason, Confirmation, ContextSnapshot, Graph, Instance, Intent,
    Item, ItemRef, Locale, MatchTier, ModuleRegistration, ParamValue, RegisterError, Resolution,
    Stale,
};
use serde_json::{Value, json};

fn registration(module: &str, definitions: Value) -> ModuleRegistration {
    serde_json::from_value(json!({
        "schemaVersion": 1, "moduleId": module, "definitions": definitions
    }))
    .unwrap()
}

fn notes() -> ModuleRegistration {
    registration(
        "demo.notes",
        json!([
            {"id": "demo.notes.delete", "kind": "action", "labels": {"en": "Delete note"},
             "risk": "high", "requiresConfirmation": true, "permissions": ["notes.write"],
             "params": [{"name": "note", "type": "entity", "entityKind": "note", "required": true}]},
            {"id": "demo.notes.remind", "kind": "action", "labels": {"en": "Remind note"},
             "params": [
                {"name": "note", "type": "entity", "entityKind": "note", "required": true},
                {"name": "minutes", "type": "number", "min": 1, "max": 60, "required": true},
                {"name": "on", "type": "date"},
                {"name": "tone", "type": "enum",
                 "values": [{"value": "soft", "labels": {"en": ["soft"]}}]},
                {"name": "repeat", "type": "bool"}
             ]},
            {"id": "demo.notes.sort", "kind": "component", "labels": {"en": "Reverse sorting"}},
            {"id": "demo.notes.zoom", "kind": "action", "labels": {"en": "Zoom board"},
             "params": [{"name": "by", "type": "number", "required": true}]}
        ]),
    )
}

fn setup() -> (Graph, ContextSnapshot) {
    let mut graph = Graph::new();
    graph.register(notes()).unwrap();
    let mut context = ContextSnapshot::new("w", Locale::En);
    context.permissions.insert("notes.write".into());
    for (id, label) in [("n1", "groceries"), ("n2", "lecture")] {
        context.items.push(Item {
            kind: "note".into(),
            id: id.into(),
            label: label.into(),
        });
    }
    (graph, context)
}

fn choice(target: &str, params: &[(&str, ParamValue)]) -> Choice {
    Choice {
        target_id: format!("demo.notes.{target}"),
        params: (params.iter())
            .map(|(name, value)| ((*name).to_owned(), value.clone()))
            .collect(),
        instance_id: None,
    }
}

fn note(id: &str) -> (&'static str, ParamValue) {
    ("note", ParamValue::Entity(id.into()))
}

fn params(resolution: &Resolution) -> &BTreeMap<String, ParamValue> {
    match resolution {
        Resolution::Resolved {
            intent: Intent::Invoke { params, .. },
            ..
        } => params,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_choice_completes_what_the_command_said() {
    let (graph, context) = setup();
    let asked = graph.resolve("remind note groceries", &context);
    let Resolution::Clarify {
        reason, candidates, ..
    } = &asked
    else {
        panic!("{asked:?}");
    };
    assert_eq!(*reason, ClarifyReason::MissingParameter);
    assert_eq!(candidates[0].missing_params, ["minutes"]);
    assert_eq!(
        candidates[0].params["note"],
        ParamValue::Entity("n1".into())
    );

    let missing = graph.choose(&asked, &choice("remind", &[]), &context);
    assert_eq!(missing, Err(ChoiceError::Missing(vec!["minutes".into()])));
    let answer = choice("remind", &[("minutes", ParamValue::Number(5.0))]);
    let chosen = graph.choose(&asked, &answer, &context).unwrap();
    assert_eq!(params(&chosen)["note"], ParamValue::Entity("n1".into()));
    assert_eq!(params(&chosen)["minutes"], ParamValue::Number(5.0));
    assert!(matches!(
        chosen,
        Resolution::Resolved {
            tier: MatchTier::Chosen,
            confirmation: Confirmation::None,
            ..
        }
    ));
    assert!(graph.check_fresh(&chosen, &context).is_ok());
}

#[test]
fn values_are_checked_like_spoken_ones() {
    let (graph, context) = setup();
    let asked = graph.resolve("remind note groceries", &context);
    let minutes = ("minutes", ParamValue::Number(5.0));
    let text = |s: &str| s.to_owned();
    let bad = [
        ("minutes", ParamValue::Number(61.0)),
        ("minutes", ParamValue::Number(0.0)),
        ("minutes", ParamValue::Number(f64::NAN)),
        ("minutes", ParamValue::Enum(text("5"))),
        ("note", ParamValue::Entity(text("n9"))),
        ("note", ParamValue::Date(text("2026-01-01"))),
        ("on", ParamValue::Date(text("2026-02-30"))),
        ("on", ParamValue::Date(text("tomorrow"))),
        ("tone", ParamValue::Enum(text("loud"))),
        ("repeat", ParamValue::Enum(text("yes"))),
        ("shell", ParamValue::Bool(true)),
    ];
    for (name, value) in bad {
        let answer = choice("remind", &[minutes.clone(), (name, value.clone())]);
        let result = graph.choose(&asked, &answer, &context);
        assert_eq!(result, Err(ChoiceError::Invalid(name.into())), "{value:?}");
    }
    let good = [
        minutes,
        note("n2"),
        ("on", ParamValue::Date(text("2028-02-29"))),
        ("tone", ParamValue::Enum(text("soft"))),
        ("repeat", ParamValue::Bool(true)),
    ];
    let chosen = graph.choose(&asked, &choice("remind", &good), &context);
    assert_eq!(params(&chosen.unwrap()).len(), 5);
}

#[test]
fn a_number_without_limits_is_still_a_number() {
    let (graph, context) = setup();
    let asked = graph.resolve("zoom board", &context);
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let answer = choice("zoom", &[("by", ParamValue::Number(value))]);
        let result = graph.choose(&asked, &answer, &context);
        assert_eq!(result, Err(ChoiceError::Invalid("by".into())));
    }
}

#[test]
fn an_entity_of_another_kind_is_refused() {
    let (graph, mut context) = setup();
    context.items.push(Item {
        kind: "folder".into(),
        id: "f1".into(),
        label: "archive".into(),
    });
    let asked = graph.resolve("delete note", &context);
    let result = graph.choose(&asked, &choice("delete", &[note("f1")]), &context);
    assert_eq!(result, Err(ChoiceError::Invalid("note".into())));
}

/// Picking from a list is not the same as confirming what will happen.
#[test]
fn a_chosen_risky_target_still_needs_confirmation() {
    let (graph, context) = setup();
    for text in ["delete note", "delte note groceries"] {
        let asked = graph.resolve(text, &context);
        let chosen = graph.choose(&asked, &choice("delete", &[note("n1")]), &context);
        assert!(
            matches!(
                chosen,
                Ok(Resolution::Resolved {
                    confirmation: Confirmation::Required,
                    ..
                })
            ),
            "{text}: {chosen:?}"
        );
    }
}

/// "delete notes" with one note selected must not turn into deleting that note.
#[test]
fn a_plural_does_not_carry_the_selected_item() {
    let (graph, mut context) = setup();
    context.selection = vec![ItemRef {
        kind: "note".into(),
        id: "n1".into(),
    }];
    let asked = graph.resolve("delete notes", &context);
    let Resolution::Clarify { candidates, .. } = &asked else {
        panic!("{asked:?}");
    };
    assert!(candidates[0].params.is_empty());
    assert_eq!(candidates[0].missing_params, ["note"]);
    let result = graph.choose(&asked, &choice("delete", &[]), &context);
    assert_eq!(result, Err(ChoiceError::Missing(vec!["note".into()])));
}

#[test]
fn a_partial_name_says_what_is_missing() {
    let (graph, context) = setup();
    let asked = graph.resolve("remind", &context);
    let Resolution::Clarify {
        reason: ClarifyReason::Partial,
        candidates,
        ..
    } = &asked
    else {
        panic!("{asked:?}");
    };
    assert_eq!(candidates[0].missing_params, ["note", "minutes"]);
}

#[test]
fn a_question_keeps_what_was_said() {
    let (graph, context) = setup();
    let asked = graph.resolve("delete note lecture?", &context);
    let chosen = graph.choose(&asked, &choice("delete", &[]), &context);
    assert_eq!(
        params(&chosen.unwrap())["note"],
        ParamValue::Entity("n2".into())
    );
}

#[test]
fn only_a_current_offer_can_be_chosen() {
    let (mut graph, mut context) = setup();
    let asked = graph.resolve("delete note", &context);
    let answer = choice("delete", &[note("n1")]);
    let other = choice(
        "remind",
        &[note("n1"), ("minutes", ParamValue::Number(5.0))],
    );
    let refused = |result| assert_eq!(result, Err(ChoiceError::NotOffered));
    refused(graph.choose(&asked, &other, &context));
    let resolved = graph.choose(&asked, &answer, &context).unwrap();
    refused(graph.choose(&resolved, &answer, &context));
    refused(graph.choose(
        &graph.resolve("do not delete note", &context),
        &answer,
        &context,
    ));

    let stale = |graph: &Graph, context: &ContextSnapshot, why| {
        let result = graph.choose(&asked, &answer, context);
        assert_eq!(result, Err(ChoiceError::Stale(why)));
    };
    let mut changed = context.clone();
    changed.permissions.clear();
    stale(&graph, &changed, Stale::Permission);
    changed.workspace_id = "x".into();
    stale(&graph, &changed, Stale::Workspace);
    context.schema_version = 2;
    stale(&graph, &context, Stale::Context);
    context.schema_version = 1;
    context.revision += 1;
    stale(&graph, &context, Stale::Context);
    context.revision -= 1;
    graph.set_module_enabled("demo.notes", false);
    stale(&graph, &context, Stale::Graph);
}

#[test]
fn one_of_several_instances_can_be_chosen() {
    let (mut graph, context) = setup();
    for id in ["left", "right"] {
        let instance = Instance {
            instance_id: id.into(),
            definition_id: "demo.notes.sort".into(),
        };
        graph.mount(instance).unwrap();
    }
    let asked = graph.resolve("reverse sorting", &context);
    let Resolution::Clarify { candidates, .. } = &asked else {
        panic!("{asked:?}");
    };
    assert_eq!(candidates[0].instance_ids, ["left", "right"]);
    let mut answer = choice("sort", &[]);
    for wrong in [None, Some("middle".to_owned())] {
        answer.instance_id = wrong;
        let result = graph.choose(&asked, &answer, &context);
        assert_eq!(result, Err(ChoiceError::Instance));
    }
    answer.instance_id = Some("right".into());
    assert!(matches!(
        graph.choose(&asked, &answer, &context),
        Ok(Resolution::Resolved { intent: Intent::Invoke { instance_id: Some(id), .. }, .. })
            if id == "right"
    ));
    // An action has no instances.
    let asked = graph.resolve("delete note", &context);
    let mut answer = choice("delete", &[note("n1")]);
    answer.instance_id = Some("left".into());
    let result = graph.choose(&asked, &answer, &context);
    assert_eq!(result, Err(ChoiceError::Instance));
}

#[test]
fn an_update_replaces_a_module_or_changes_nothing() {
    let (mut graph, context) = setup();
    let instance = |id: &str| Instance {
        instance_id: id.into(),
        definition_id: "demo.notes.sort".into(),
    };
    graph.mount(instance("left")).unwrap();
    let other = registration(
        "demo.notes.extra",
        json!([{"id": "demo.notes.extra.open", "kind": "route", "labels": {"en": "Extra"}}]),
    );
    graph.register(other).unwrap();
    let before = graph.revision();
    let ids = |graph: &Graph, id: &str| graph.definition(id).is_some();

    let stolen =
        json!([{"id": "demo.notes.extra.open", "kind": "route", "labels": {"en": "Mine"}}]);
    let nameless = json!([{"id": "demo.notes.sort", "kind": "component", "labels": {}}]);
    for bad in [stolen, nameless] {
        assert!(graph.update(registration("demo.notes", bad)).is_err());
    }
    let unknown = graph.update(registration("demo.other", json!([])));
    assert_eq!(
        unknown,
        Err(RegisterError::UnknownModule("demo.other".into()))
    );
    assert_eq!(graph.revision(), before);
    assert!(ids(&graph, "demo.notes.delete"));

    let asked = graph.resolve("delete note", &context);
    let mut next = notes();
    next.definitions.remove(0);
    next.definitions[1]
        .labels
        .insert(Locale::En, "Flip sorting".into());
    assert!(graph.update(next).unwrap() > before);
    assert!(!ids(&graph, "demo.notes.delete"));
    let answer = choice("delete", &[note("n1")]);
    let result = graph.choose(&asked, &answer, &context);
    assert_eq!(result, Err(ChoiceError::Stale(Stale::Graph)));
    // The new name works, the old one is gone, and the component is still mounted.
    let resolved = |graph: &Graph, text: &str| {
        matches!(graph.resolve(text, &context), Resolution::Resolved { .. })
    };
    assert!(resolved(&graph, "flip sorting"));
    assert!(!resolved(&graph, "reverse sorting"));
    assert!(graph.mount(instance("left")).is_err());

    // Something that is no longer a component cannot stay mounted.
    let route = json!([{"id": "demo.notes.sort", "kind": "route", "labels": {"en": "Sorting"}}]);
    graph.set_module_enabled("demo.notes", false);
    graph.update(registration("demo.notes", route)).unwrap();
    assert!(!graph.unmount("left"));
    assert!(!resolved(&graph, "open sorting"), "an update enabled it");
    graph.set_module_enabled("demo.notes", true);
    assert!(resolved(&graph, "open sorting"));
}

#[test]
fn a_question_about_a_component_offers_its_instances() {
    let (mut graph, mut context) = setup();
    for id in ["left", "right"] {
        let instance = Instance {
            instance_id: id.into(),
            definition_id: "demo.notes.sort".into(),
        };
        graph.mount(instance).unwrap();
    }
    context.focus = Some("left".into());
    let asked = graph.resolve("reverse sorting?", &context);
    let Resolution::Clarify { candidates, .. } = &asked else {
        panic!("{asked:?}");
    };
    assert_eq!(candidates[0].instance_ids, ["left", "right"]);
    let mut answer = choice("sort", &[]);
    answer.instance_id = Some(candidates[0].instance_ids[1].clone());
    assert!(matches!(
        graph.choose(&asked, &answer, &context),
        Ok(Resolution::Resolved { intent: Intent::Invoke { instance_id: Some(id), .. }, .. })
            if id == "right"
    ));
}

#[test]
fn a_choice_with_unknown_fields_is_refused() {
    let read = |value| serde_json::from_value::<Choice>(value);
    let good = json!({"targetId": "a", "params": {"n": {"type": "number", "value": 1}}});
    assert!(read(good.clone()).is_ok());
    let mut extra = good.clone();
    extra["extra"] = json!(true);
    assert!(read(extra).is_err());
    let mut extra = good;
    extra["params"]["n"]["extra"] = json!(true);
    assert!(read(extra).is_err());
}
