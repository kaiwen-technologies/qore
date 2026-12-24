//! Generated negative forms of every demo action, plus words that only look negative.

#[path = "support/corpus.rs"]
mod corpus;

use qore_core::{ContextSnapshot, Locale, NoMatchReason, Resolution};

fn everything(locale: Locale) -> (qore_core::Graph, ContextSnapshot) {
    let world = corpus::world();
    let context = corpus::context(&world, "finance", locale);
    (corpus::graph(&world), context)
}

fn negated(resolution: &Resolution) -> bool {
    matches!(
        resolution,
        Resolution::NoMatch {
            reason: NoMatchReason::Negated,
            ..
        }
    )
}

#[test]
fn turkish_negated_verbs_never_resolve() {
    let (graph, context) = everything(Locale::Tr);
    // (verb, negative stem vowel)
    let verbs = [
        ("aç", "a"),
        ("kapat", "a"),
        ("sil", "e"),
        ("ekle", "e"),
        ("gönder", "e"),
        ("başlat", "a"),
        ("değiştir", "e"),
        ("oluştur", "a"),
        ("tamamla", "a"),
        ("ayarla", "a"),
        ("temizle", "e"),
        ("göster", "e"),
        ("aktar", "a"),
    ];
    let objects = [
        "notu",
        "tüm notları",
        "antrenmanı",
        "ayarları",
        "ödeme",
        "görevi",
    ];
    let mut checked = 0;
    for (verb, v) in verbs {
        let i = if v == "a" { "ı" } else { "i" };
        let endings = [
            format!("m{v}"),
            format!("m{v}yin"),
            format!("m{v}y{i}n{i}z"),
            format!("m{v}s{i}n"),
            format!("m{v}y{v}l{i}m"),
            format!("m{v}m{v}l{i}s{i}n"),
            format!("m{v}y{v}c{v}ks{i}n"),
            format!("m{v}y{v}c{v}ğ{i}m"),
            format!("m{i}yorum"),
            format!("m{v}z m{i}s{i}n"),
        ];
        for ending in endings {
            for object in objects {
                for text in [
                    format!("{object} {verb}{ending}"),
                    format!("lütfen {object} {verb}{ending} artık"),
                    format!("sakın {object} {verb}"),
                ] {
                    let resolution = graph.resolve(&text, &context);
                    assert!(negated(&resolution), "{text}: {resolution:?}");
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 13 * 10 * 6 * 3);
}

#[test]
fn english_negations_of_every_action_never_resolve() {
    let (graph, context) = everything(Locale::En);
    let world = corpus::world();
    for definition in world.modules.iter().flat_map(|m| &m.definitions) {
        let Some(label) = definition.labels.get(&Locale::En) else {
            continue;
        };
        for prefix in ["don't", "do not", "please never", "I do not want to"] {
            let text = format!("{prefix} {label}");
            let resolution = graph.resolve(&text, &context);
            assert!(negated(&resolution), "{text}: {resolution:?}");
        }
    }
}

#[test]
fn verbal_nouns_and_lookalikes_are_not_negations() {
    let (graph, context) = everything(Locale::Tr);
    for text in [
        "arama",
        "arama sayfasını aç",
        "tarama sonuçlarını göster",
        "sinema listesi",
        "silme geçmişi",
        "silme geçmişini aç",
        "not oluşturur musun",
        "temayı koyu değiştir",
    ] {
        let resolution = graph.resolve(text, &context);
        assert!(!negated(&resolution), "{text}: {resolution:?}");
    }
    let (graph, context) = everything(Locale::En);
    for text in ["turn on do not disturb", "Notes"] {
        assert!(!negated(&graph.resolve(text, &context)), "{text}");
    }
    assert!(negated(
        &graph.resolve("don't turn on do not disturb", &context)
    ));
}

#[test]
fn apostrophes_split_suffixes_and_inverted_objects_stay_negated() {
    let (graph, context) = everything(Locale::Tr);
    let mut texts = Vec::new();
    for apostrophe in ["'", "’", "‘", "´", "`", "′", "＇", "ʼ"] {
        for gap in [("", ""), (" ", ""), ("", " "), (" ", " ")] {
            for suffix in ["me", "meyin"] {
                texts.push(format!("notu sil{}{apostrophe}{}{suffix}", gap.0, gap.1));
            }
        }
        for suffix in ["ma", "mayın", "maz", "mı"] {
            texts.push(format!("görevi tamamla{apostrophe}{suffix}"));
        }
    }
    texts.extend(
        [
            "silme notu",
            "silme notları",
            "silme bu notu",
            "silme antrenman",
            "tamamlama görevi",
            "açma bildirimleri",
            "gönderme ödeme",
            "notu sil me",
            "notu sil-me",
        ]
        .map(String::from),
    );
    for text in texts {
        let resolution = graph.resolve(&text, &context);
        assert!(negated(&resolution), "{text}: {resolution:?}");
    }
    let (graph, context) = everything(Locale::En);
    for text in [
        "delete nothing",
        "mustn't delete note",
        "stop delete note",
        "cancel delete note",
        "don´t delete note",
        "don t delete note",
        "delete note cancel",
    ] {
        let resolution = graph.resolve(text, &context);
        assert!(negated(&resolution), "{text}: {resolution:?}");
    }
}

#[test]
fn statements_about_a_verb_do_not_run_it() {
    let (graph, context) = everything(Locale::Tr);
    for verb in [
        "tamamladı",
        "tamamladım",
        "tamamlandı",
        "tamamlıyor",
        "tamamlayacağım",
        "tamamlasam",
        "tamamladın mı",
        "tamamlar",
    ] {
        let resolution = graph.resolve(&format!("görevi {verb}"), &context);
        assert!(
            !matches!(resolution, Resolution::Resolved { .. }),
            "{verb}: {resolution:?}"
        );
    }
}

#[test]
fn a_bare_negation_left_over_is_never_turned_into_an_offer() {
    let (graph, context) = everything(Locale::Tr);
    for text in [
        "silme notu sil",
        "notu silme sil",
        "silme bunu sil",
        "silme tüm notları sil",
        "tamamlama görevi tamamla",
        "görevi tamamlama tamamla",
        "görev ekleme görev ekle",
    ] {
        let resolution = graph.resolve(text, &context);
        assert!(negated(&resolution), "{text}: {resolution:?}");
    }
    assert!(matches!(
        graph.resolve("silme geçmişi", &context),
        Resolution::Resolved { .. }
    ));
}
