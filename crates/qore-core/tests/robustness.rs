//! Seeded random input: resolution never panics and input length is bounded.

#[path = "support/corpus.rs"]
mod corpus;

use qore_core::{Locale, MAX_INPUT_CHARS, MAX_TOKENS, NoMatchReason, Resolution};

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        // xorshift64
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn character(&mut self) -> char {
        const INTERESTING: &[char] = &[
            ' ', ' ', 'I', 'İ', 'ı', 'i', '\'', '’', '.', ',', '-', '0', '9', '\u{307}', '\u{327}',
            '\u{200d}', 'ß', 'ﬁ', 'm', 'a', 'e', 'y', 'n', 't',
        ];
        match self.below(3) {
            0 => INTERESTING[self.below(INTERESTING.len())],
            1 => char::from(b' ' + self.below(95) as u8),
            _ => char::from_u32(self.below(0x11_0000) as u32).unwrap_or('\u{fffd}'),
        }
    }
}

#[test]
fn arbitrary_unicode_never_panics() {
    let world = corpus::world();
    let graph = corpus::graph(&world);
    let mut random = Random(0x5eed);
    let words: Vec<&str> = "aç sil notu görev ekle geçmişi açma sakın arama 2026-02-29 yarın 7 \
        open delete note don't history ve and misin İI"
        .split(' ')
        .collect();
    for round in 0..6_000 {
        let text: String = if round % 2 == 0 {
            (0..random.below(80)).map(|_| random.character()).collect()
        } else {
            (0..random.below(9))
                .map(|_| {
                    let mut word = words[random.below(words.len())].to_owned();
                    if random.below(4) == 0 {
                        word.push(random.character());
                    }
                    word + " "
                })
                .collect()
        };
        for locale in [Locale::Tr, Locale::En] {
            let context = corpus::context(&world, "items", locale);
            let _ = graph.resolve(&text, &context);
        }
    }
}

#[test]
fn oversized_input_is_rejected_not_truncated() {
    let world = corpus::world();
    let graph = corpus::graph(&world);
    let context = corpus::context(&world, "default", Locale::En);
    for text in [
        "a".repeat(MAX_INPUT_CHARS + 1),
        "a ".repeat(MAX_TOKENS + 1),
        format!("open settings{}", " ".repeat(10_000_000)),
    ] {
        assert!(matches!(
            graph.resolve(&text, &context),
            Resolution::NoMatch {
                reason: NoMatchReason::TooLong,
                ..
            }
        ));
    }
}
