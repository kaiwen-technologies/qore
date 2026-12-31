//! Graph lifecycle, context rules, slots, freshness and the embedding tier.
#![allow(clippy::unwrap_used)] // helpers outside #[test] functions

use qore_core::{
    ClarifyReason, Confirmation, ContextSnapshot, EmbeddingError, EmbeddingProvider, Graph,
    Instance, Intent, Item, ItemRef, Locale, MatchTier, ModuleRegistration, NoMatchReason,
    ParamValue, RegisterError, Resolution, Stale,
};
use serde_json::{Value, json};

fn registration(module: &str, definitions: Value) -> ModuleRegistration {
    serde_json::from_value(json!({
        "schemaVersion": 1, "moduleId": module, "definitions": definitions
    }))
    .unwrap()
}

fn shop() -> ModuleRegistration {
    registration(
        "demo.shop",
        json!([
            {"id": "demo.shop.cart", "kind": "route", "labels": {"en": "Cart"},
             "description": "things about to be bought", "permissions": ["shop.read"]},
            {"id": "demo.shop.checkout", "kind": "action", "labels": {"en": "Place order"},
             "risk": "high", "requiresConfirmation": true},
            {"id": "demo.shop.sort", "kind": "component", "labels": {"en": "Reverse sorting"}},
            {"id": "demo.shop.rate", "kind": "action", "labels": {"en": "Rate item"},
             "params": [
                {"name": "stars", "type": "number", "required": true, "min": 1, "max": 5},
                {"name": "item", "type": "entity", "entityKind": "product", "required": true},
                {"name": "on", "type": "date"}
             ]}
        ]),
    )
}

fn setup() -> (Graph, ContextSnapshot) {
    let mut graph = Graph::new();
    graph.register(shop()).unwrap();
    let mut context = ContextSnapshot::new("w", Locale::En);
    context.permissions.insert("shop.read".into());
    (graph, context)
}

fn target(resolution: &Resolution) -> Option<&str> {
    match resolution {
        Resolution::Resolved {
            intent: Intent::Invoke { target_id, .. },
            ..
        } => Some(target_id),
        _ => None,
    }
}

#[test]
fn registration_is_all_or_nothing() {
    let (mut graph, context) = setup();
    let before = graph.revision();
    let bad = registration(
        "demo.other",
        json!([
            {"id": "demo.other.fine", "kind": "route", "labels": {"en": "Fine"}},
            {"id": "demo.shop.stolen", "kind": "route", "labels": {"en": "Stolen"}}
        ]),
    );
    assert!(matches!(
        graph.register(bad),
        Err(RegisterError::Invalid { .. })
    ));
    assert!(matches!(
        graph.register(shop()),
        Err(RegisterError::ModuleExists(_))
    ));
    let unconfirmed = registration(
        "demo.other",
        json!([{"id": "demo.other.wipe", "kind": "action", "labels": {"en": "Wipe"}, "risk": "critical"}]),
    );
    assert!(graph.register(unconfirmed).is_err());
    assert_eq!(graph.revision(), before);
    assert!(graph.definition("demo.other.fine").is_none());
    assert_eq!(target(&graph.resolve("open fine", &context)), None);
}

#[test]
fn nested_module_cannot_take_an_existing_id() {
    let mut graph = Graph::new();
    let route = |module: &str| {
        registration(
            module,
            json!([{"id": "a.b.c.d", "kind": "route", "labels": {"en": "D"}}]),
        )
    };
    graph.register(route("a.b.c")).unwrap();
    assert_eq!(
        graph.register(route("a.b")),
        Err(RegisterError::DuplicateId("a.b.c.d".into()))
    );
}

#[test]
fn disable_and_remove_clear_targets_and_bump_the_revision() {
    let (mut graph, context) = setup();
    assert_eq!(
        target(&graph.resolve("open cart", &context)),
        Some("demo.shop.cart")
    );
    let start = graph.revision();
    assert!(graph.set_module_enabled("demo.shop", false));
    assert_eq!(target(&graph.resolve("open cart", &context)), None);
    graph.set_module_enabled("demo.shop", true);
    assert_eq!(
        target(&graph.resolve("open cart", &context)),
        Some("demo.shop.cart")
    );
    assert!(graph.remove_module("demo.shop"));
    assert_eq!(graph.revision(), start + 3);
    assert!(matches!(
        graph.resolve("open cart", &context),
        Resolution::NoMatch {
            reason: NoMatchReason::Unrecognised,
            ..
        }
    ));
    // Index slots are reused without leaving anything behind.
    graph.register(shop()).unwrap();
    assert_eq!(
        target(&graph.resolve("open cart", &context)),
        Some("demo.shop.cart")
    );
}

#[test]
fn components_need_a_mounted_instance() {
    let (mut graph, mut context) = setup();
    assert_eq!(target(&graph.resolve("reverse sorting", &context)), None);
    let instance = |id: &str| Instance {
        instance_id: id.into(),
        definition_id: "demo.shop.sort".into(),
    };
    graph.mount(instance("left")).unwrap();
    assert!(graph.mount(instance("left")).is_err());
    assert!(matches!(
        graph.resolve("reverse sorting", &context),
        Resolution::Resolved { intent: Intent::Invoke { instance_id: Some(ref id), .. }, .. } if id == "left"
    ));
    graph.mount(instance("right")).unwrap();
    assert!(matches!(
        graph.resolve("reverse sorting", &context),
        Resolution::Clarify {
            reason: ClarifyReason::Ambiguous,
            ..
        }
    ));
    context.focus = Some("right".into());
    assert!(matches!(
        graph.resolve("reverse sorting", &context),
        Resolution::Resolved { intent: Intent::Invoke { instance_id: Some(ref id), .. }, .. } if id == "right"
    ));
    assert!(graph.unmount("left") && graph.unmount("right"));
    assert_eq!(target(&graph.resolve("reverse sorting", &context)), None);
}

#[test]
fn typed_slots_come_from_the_command_and_the_context() {
    let (graph, mut context) = setup();
    context.today = Some("2026-12-31".into());
    context.items = vec![
        Item {
            kind: "product".into(),
            id: "p1".into(),
            label: "blue mug".into(),
        },
        Item {
            kind: "product".into(),
            id: "p2".into(),
            label: "lamp".into(),
        },
    ];
    let resolution = graph.resolve("rate item blue mug 4 tomorrow", &context);
    let Resolution::Resolved {
        intent: Intent::Invoke { params, .. },
        ..
    } = &resolution
    else {
        panic!("{resolution:?}");
    };
    assert_eq!(params["stars"], ParamValue::Number(4.0));
    assert_eq!(params["item"], ParamValue::Entity("p1".into()));
    assert_eq!(params["on"], ParamValue::Date("2027-01-01".into()));
    // Out of range, unknown name or two names: nothing runs.
    context.selection = vec![ItemRef {
        kind: "product".into(),
        id: "p2".into(),
    }];
    for text in [
        "rate item 9",
        "rate item red chair 4",
        "rate item blue mug lamp 4",
    ] {
        let resolution = graph.resolve(text, &context);
        assert_eq!(target(&resolution), None, "{text}: {resolution:?}");
    }
    assert_eq!(
        target(&graph.resolve("rate item 2", &context)),
        Some("demo.shop.rate")
    );
}

#[test]
fn denial_is_explicit_only_for_exact_names() {
    let (graph, mut context) = setup();
    context.permissions.clear();
    assert!(matches!(
        graph.resolve("open cart", &context),
        Resolution::Denied { ref target_id, ref missing_permissions, .. }
            if target_id == "demo.shop.cart" && missing_permissions == &["shop.read"]
    ));
    assert!(matches!(
        graph.resolve("open crat", &context),
        Resolution::NoMatch { .. }
    ));
}

#[test]
fn risky_targets_need_confirmation_and_never_resolve_fuzzily() {
    let (graph, context) = setup();
    assert!(matches!(
        graph.resolve("place order", &context),
        Resolution::Resolved {
            confirmation: Confirmation::Required,
            tier: MatchTier::Exact,
            ..
        }
    ));
    assert!(matches!(
        graph.resolve("plce order", &context),
        Resolution::Clarify {
            reason: ClarifyReason::ConfirmRisky,
            ..
        }
    ));
}

#[test]
fn stale_intents_are_rejected() {
    let (mut graph, mut context) = setup();
    let resolution = graph.resolve("open cart", &context);
    assert!(graph.check_fresh(&resolution, &context).is_ok());
    let mut other = context.clone();
    other.permissions.clear();
    assert_eq!(
        graph.check_fresh(&resolution, &other),
        Err(Stale::Permission)
    );
    other.workspace_id = "x".into();
    assert_eq!(
        graph.check_fresh(&resolution, &other),
        Err(Stale::Workspace)
    );
    context.revision += 1;
    assert_eq!(
        graph.check_fresh(&resolution, &context),
        Err(Stale::Context)
    );
    context.revision -= 1;
    graph.set_module_enabled("demo.shop", false);
    assert_eq!(graph.check_fresh(&resolution, &context), Err(Stale::Graph));
    let nothing = graph.resolve("", &context);
    assert_eq!(
        graph.check_fresh(&nothing, &context),
        Err(Stale::NotResolved)
    );
}

/// Deterministic stand-in: it proves the plumbing and says nothing about
/// semantic accuracy.
struct Mock(&'static str);

impl EmbeddingProvider for Mock {
    fn model_id(&self) -> &str {
        self.0
    }

    fn min_similarity(&self) -> f32 {
        0.6
    }

    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let has = |text: &str, word: &str| f32::from(u8::from(text.contains(word)));
        Ok(texts
            .iter()
            .map(|t| vec![has(t, "bought"), has(t, "order"), 0.01])
            .collect())
    }
}

#[test]
fn embeddings_only_suggest_permitted_targets_for_unrecognised_text() {
    let (graph, mut context) = setup();
    let index = graph.build_embedding_index(&Mock("mock-1")).unwrap();
    let ask = |context: &ContextSnapshot, text: &str, model| {
        graph.resolve_with_embeddings(text, context, &Mock(model), &index)
    };
    let suggestion = ask(&context, "what have I bought", "mock-1");
    assert!(
        matches!(&suggestion, Resolution::Clarify { reason: ClarifyReason::Semantic, candidates, .. }
            if candidates[0].target_id == "demo.shop.cart"),
        "{suggestion:?}"
    );
    assert!(matches!(
        ask(&context, "what have I bought", "mock-2"),
        Resolution::NoMatch { .. }
    ));
    assert!(matches!(
        ask(&context, "do not show what I bought", "mock-1"),
        Resolution::NoMatch {
            reason: NoMatchReason::Negated,
            ..
        }
    ));
    context.permissions.clear();
    assert!(matches!(
        ask(&context, "what have I bought", "mock-1"),
        Resolution::NoMatch { .. }
    ));
}

/// Sees the module's name and one alias of the target, which must be offered once.
struct Names(f32);

impl EmbeddingProvider for Names {
    fn model_id(&self) -> &str {
        "names"
    }

    fn min_similarity(&self) -> f32 {
        self.0
    }

    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError> {
        let vector = |text: &&str| match *text {
            "zzz" => vec![1.0, 0.0],
            "diary: Past" => vec![0.9, 0.1],
            "diary: Before" => vec![0.8, 0.6],
            _ => vec![0.0, 1.0],
        };
        Ok(texts.iter().map(vector).collect())
    }
}

#[test]
fn every_name_has_a_vector_with_its_module_and_the_best_one_counts() {
    let mut graph = Graph::new();
    let mut module = registration(
        "demo.diary",
        json!([{"id": "demo.diary.past", "kind": "route",
            "labels": {"en": "Past"}, "aliases": {"en": ["Before"]}}]),
    );
    module.names = [(Locale::En, vec!["Diary".to_owned()])].into();
    graph.register(module).unwrap();
    let context = ContextSnapshot {
        locale: Locale::En,
        ..setup().1
    };
    let ask = |floor| {
        let index = graph.build_embedding_index(&Names(floor)).unwrap();
        graph.resolve_with_embeddings("zzz", &context, &Names(floor), &index)
    };
    let Resolution::Clarify { candidates, .. } = ask(0.5) else {
        panic!("nothing was offered");
    };
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].target_id, "demo.diary.past");
    assert!(matches!(ask(0.999), Resolution::NoMatch { .. }));
}

#[test]
fn a_one_word_action_cannot_be_negated_into_running() {
    let mut graph = Graph::new();
    graph
        .register(registration(
            "demo.page",
            json!([{"id": "demo.page.reload", "kind": "action", "labels": {"tr": "Tazele"}}]),
        ))
        .unwrap();
    let context = ContextSnapshot::new("w", Locale::Tr);
    assert_eq!(
        target(&graph.resolve("tazele", &context)),
        Some("demo.page.reload")
    );
    for text in ["tazeleme", "tazelemeyin", "sakın tazele"] {
        let resolution = graph.resolve(text, &context);
        assert!(
            matches!(
                resolution,
                Resolution::NoMatch {
                    reason: NoMatchReason::Negated,
                    ..
                }
            ),
            "{text}: {resolution:?}"
        );
    }
}

#[test]
fn numbers_are_never_altered_and_plurals_ask() {
    let (graph, mut context) = setup();
    context.items = vec![Item {
        kind: "product".into(),
        id: "p1".into(),
        label: "mug".into(),
    }];
    for text in [
        "rate item mug -4",
        "rate item mug - 4",
        "rate item mug 2,5",
        "rate item mug .5",
    ] {
        let resolution = graph.resolve(text, &context);
        assert_eq!(target(&resolution), None, "{text}: {resolution:?}");
    }
    context.selection = vec![ItemRef {
        kind: "product".into(),
        id: "p1".into(),
    }];
    assert!(matches!(
        graph.resolve("rate items 4", &context),
        Resolution::Clarify {
            reason: ClarifyReason::Ambiguous,
            ..
        }
    ));
}

#[test]
fn contexts_and_names_stay_within_the_contract() {
    let (mut graph, mut context) = setup();
    context.schema_version = 2;
    assert!(matches!(
        graph.resolve("open cart", &context),
        Resolution::NoMatch {
            reason: NoMatchReason::UnsupportedContext,
            ..
        }
    ));
    for label in [String::new(), "a".repeat(201)] {
        let bad = registration(
            "demo.long",
            json!([{"id": "demo.long.x", "kind": "route", "labels": {"en": label}}]),
        );
        assert!(graph.register(bad).is_err());
    }
}

#[test]
fn a_corrected_verb_or_a_question_asks_before_running() {
    let (graph, context) = setup();
    for text in ["plac order", "raet item 4", "place order?"] {
        let resolution = graph.resolve(text, &context);
        assert!(
            matches!(resolution, Resolution::Clarify { .. }),
            "{text}: {resolution:?}"
        );
    }
    // A question may still open a page.
    assert_eq!(
        target(&graph.resolve("open cart?", &context)),
        Some("demo.shop.cart")
    );
}

/// "not" once opened the list "Notlar", although it may be about adding one.
#[test]
fn the_plain_form_of_a_name_alone_asks() {
    let mut graph = Graph::new();
    let notes = json!([
        {"id": "demo.notes.list", "kind": "route",
         "labels": {"en": "Notes", "tr": "Notlar"}, "aliases": {"tr": ["Günlüğüm"]}},
        {"id": "demo.notes.search", "kind": "route", "labels": {"en": "Search", "tr": "Arama"}},
        {"id": "demo.notes.add", "kind": "action", "labels": {"en": "Add note", "tr": "Not ekle"}}
    ]);
    graph.register(registration("demo.notes", notes)).unwrap();
    let resolve = |locale, text| graph.resolve(text, &ContextSnapshot::new("w", locale));

    for (locale, text) in [(Locale::Tr, "not"), (Locale::En, "note")] {
        let Resolution::Clarify { candidates, .. } = resolve(locale, text) else {
            panic!("{text} did not ask");
        };
        let offered: Vec<_> = candidates.iter().map(|c| c.target_id.as_str()).collect();
        assert_eq!(offered, ["demo.notes.add", "demo.notes.list"], "{text}");
    }
    for (locale, text) in [
        (Locale::Tr, "günlük"),
        (Locale::Tr, "gunluk"),
        // Filler does not make it clearer.
        (Locale::Tr, "bir not"),
        (Locale::Tr, "bu günlük"),
        (Locale::Tr, "lütfen not"),
        (Locale::En, "the note"),
        (Locale::En, "a note please"),
    ] {
        let resolution = resolve(locale, text);
        assert!(target(&resolution).is_none(), "{text}: {resolution:?}");
    }
    for (locale, text, expected) in [
        (Locale::Tr, "notlar", "demo.notes.list"),
        (Locale::Tr, "notları aç", "demo.notes.list"),
        (Locale::Tr, "günlüğüm", "demo.notes.list"),
        (Locale::Tr, "arama", "demo.notes.search"),
        (Locale::Tr, "aramalar", "demo.notes.search"),
        (Locale::En, "notes", "demo.notes.list"),
    ] {
        assert_eq!(target(&resolve(locale, text)), Some(expected), "{text}");
    }
}
