//! `cargo run --release -p qore-core --example bench`
//!
//! Latency of `Graph::resolve` over synthetic graphs. Words are random
//! syllables, so vocabulary size, not Turkish morphology, is what is modelled.

use std::time::Instant;

use qore_core::{ContextSnapshot, Graph, Locale, MatchTier, ModuleRegistration, Resolution};
use serde_json::json;

const PER_MODULE: usize = 100;
const VERBS: [&str; 8] = [
    "aç", "göster", "ekle", "sil", "gönder", "başlat", "kapat", "seç",
];
const SAMPLES: usize = 20_000;

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn word(&mut self) -> String {
        const C: [&str; 16] = [
            "b", "c", "d", "f", "g", "h", "k", "l", "m", "n", "p", "r", "s", "t", "v", "z",
        ];
        const V: [&str; 8] = ["a", "e", "ı", "i", "o", "ö", "u", "ü"];
        (0..2 + self.below(3))
            .map(|_| format!("{}{}", C[self.below(C.len())], V[self.below(V.len())]))
            .collect()
    }
}

fn build(size: usize, random: &mut Random) -> (Graph, Vec<String>, usize) {
    // A third as many distinct nouns as definitions.
    let nouns: Vec<String> = (0..size / 3 + 100).map(|_| random.word()).collect();
    let mut graph = Graph::new();
    let mut labels = Vec::with_capacity(size);
    for module in 0..size / PER_MODULE {
        let definitions: Vec<_> = (0..PER_MODULE)
            .map(|i| {
                let phrase = |random: &mut Random| {
                    format!(
                        "{} {} {}",
                        nouns[random.below(nouns.len())],
                        nouns[random.below(nouns.len())],
                        VERBS[random.below(VERBS.len())]
                    )
                };
                let label = phrase(random);
                labels.push(label.clone());
                json!({
                    "id": format!("bench.m{module}.a{i}"), "kind": "action",
                    "labels": {"tr": label}, "aliases": {"tr": [phrase(random)]}
                })
            })
            .collect();
        let registration: ModuleRegistration = serde_json::from_value(json!({
            "schemaVersion": 1, "moduleId": format!("bench.m{module}"), "definitions": definitions
        }))
        .expect("bench registration");
        graph.register(registration).expect("bench module");
    }
    (graph, labels, nouns.len())
}

/// Changes one letter of the longest word, never its first.
fn typo(label: &str, random: &mut Random) -> String {
    let mut words: Vec<Vec<char>> = label.split(' ').map(|w| w.chars().collect()).collect();
    if let Some(word) = words.iter_mut().max_by_key(|w| w.len()) {
        let at = 1 + random.below(word.len() - 1);
        word[at] = 'x';
    }
    let words: Vec<String> = words.into_iter().map(String::from_iter).collect();
    words.join(" ")
}

fn measure(name: &str, graph: &Graph, commands: &[String], expected: fn(&Resolution) -> bool) {
    let context = ContextSnapshot::new("bench", Locale::Tr);
    for command in commands.iter().take(100) {
        std::hint::black_box(graph.resolve(command, &context));
    }
    let mut hits = 0;
    let mut micros: Vec<f64> = commands
        .iter()
        .map(|command| {
            let start = Instant::now();
            let resolution = std::hint::black_box(graph.resolve(command, &context));
            let elapsed = start.elapsed().as_secs_f64() * 1e6;
            hits += usize::from(expected(&resolution));
            elapsed
        })
        .collect();
    micros.sort_by(f64::total_cmp);
    let at = |p: usize| micros[(micros.len() * p).div_ceil(100) - 1] / 1000.0;
    println!(
        "  {name:<8} n={} p50={:.3} ms p95={:.3} ms p99={:.3} ms max={:.3} ms  ({hits} as intended)",
        micros.len(),
        at(50),
        at(95),
        at(99),
        at(100),
    );
}

fn main() {
    for size in [1_000, 10_000] {
        let mut random = Random(0x0051_f15e);
        let start = Instant::now();
        let (graph, labels, nouns) = build(size, &mut random);
        println!(
            "{size} definitions ({} phrases, {nouns} nouns), built in {:.0} ms",
            size * 2,
            start.elapsed().as_secs_f64() * 1000.0
        );
        let exact: Vec<String> = (0..SAMPLES)
            .map(|_| labels[random.below(labels.len())].clone())
            .collect();
        let fuzzy: Vec<String> = exact.iter().map(|l| typo(l, &mut random)).collect();
        let none: Vec<String> = (0..SAMPLES)
            .map(|_| format!("{} {} {}", random.word(), random.word(), random.word()))
            .collect();
        measure("exact", &graph, &exact, |r| {
            matches!(
                r,
                Resolution::Resolved {
                    tier: MatchTier::Exact,
                    ..
                }
            )
        });
        measure("fuzzy", &graph, &fuzzy, |r| {
            matches!(
                r,
                Resolution::Resolved {
                    tier: MatchTier::Fuzzy,
                    ..
                }
            )
        });
        measure("no-match", &graph, &none, |r| {
            matches!(r, Resolution::NoMatch { .. })
        });
    }
}
