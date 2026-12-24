//! Locale-aware text normalization and conservative Turkish suffix handling.

use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

/// Longer commands are rejected, not truncated: a cut-off command can lose its negation.
pub const MAX_INPUT_CHARS: usize = 512;
pub const MAX_TOKENS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Locale {
    Tr,
    En,
}

/// NFC, then case folding. Turkish maps `I` to `ı` and `İ` to `i`.
pub(crate) fn fold_case(text: &str, locale: Locale) -> String {
    let composed: String = text.nfc().collect();
    let lowered = match locale {
        Locale::Tr => composed.replace('I', "ı").replace('İ', "i").to_lowercase(),
        // `İ` lowercases to `i` plus a combining dot.
        Locale::En => composed.to_lowercase().replace("i\u{307}", "i"),
    };
    lowered.nfc().collect()
}

/// Removes Turkish diacritics, for keyboards and STT output that lack them.
pub(crate) fn ascii_fold(word: &str) -> String {
    word.chars()
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' => 'i',
            'ö' => 'o',
            'ş' => 's',
            'ü' => 'u',
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            other => other,
        })
        .collect()
}

/// Every character people type or paste for an apostrophe.
fn is_apostrophe(c: char) -> bool {
    matches!(
        c,
        '\'' | '`'
            | '´'
            | '‘'
            | '’'
            | '‚'
            | '‛'
            | '′'
            | '‵'
            | '＇'
            | 'ʹ'
            | 'ʻ'
            | 'ʼ'
            | 'ʽ'
            | 'ˈ'
            | 'ˊ'
            | 'ˋ'
            | 'ꞌ'
    )
}

fn is_dash(c: char) -> bool {
    matches!(
        c,
        '-' | '‐' | '‑' | '‒' | '–' | '—' | '―' | '−' | '﹣' | '－'
    )
}

/// Symbols and currency signs change what a neighbouring number means; only
/// ordinary punctuation is ignored next to one.
fn alters_number(c: char) -> bool {
    !(c.is_alphanumeric()
        || c.is_whitespace()
        || is_apostrophe(c)
        || is_dash(c)
        || matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '"' | '“' | '”' | '(' | ')' | '[' | ']' | '…'
        ))
}

/// Whether the nearest character on either side, past spaces, is a digit.
fn beside_number(chars: &[char], at: usize) -> bool {
    let solid = |c: &&char| !c.is_whitespace();
    chars[..at]
        .iter()
        .rev()
        .find(solid)
        .into_iter()
        .chain(chars[at + 1..].iter().find(solid))
        .any(char::is_ascii_digit)
}

/// The only endings Turkish writes after an apostrophe: noun case, possessive
/// and plural. Anything else, above all a negation (`tamamla'ma`), stays part
/// of its word.
const APOSTROPHE_SUFFIXES: &[&str] = &[
    "a", "e", "ı", "i", "u", "ü", "ya", "ye", "yı", "yi", "yu", "yü", "da", "de", "ta", "te",
    "dan", "den", "tan", "ten", "ın", "in", "un", "ün", "nın", "nin", "nun", "nün", "na", "ne",
    "nı", "ni", "nu", "nü", "nda", "nde", "ndan", "nden", "la", "le", "yla", "yle", "daki", "deki",
    "taki", "teki", "lar", "ler", "ları", "leri", "ım", "im", "um", "üm",
];

/// `last` is true for the final word of the command.
fn without_apostrophes(word: &str, locale: Locale, last: bool) -> String {
    let word = word.trim_matches('\'');
    if let Some((stem, suffix)) = word.split_once('\'') {
        // Verbs never take an apostrophe, so nothing is cut off one.
        if locale == Locale::Tr
            && APOSTROPHE_SUFFIXES.contains(&suffix)
            && !crate::grammar::is_builtin_tr_verb(&ascii_fold(stem))
        {
            return stem.to_owned();
        }
    }
    let kept = match locale {
        // "delete the note's" breaks off before what it was about to name.
        Locale::En if !last => word.strip_suffix("'s").unwrap_or(word),
        _ => word,
    };
    // An apostrophe between digits is kept so that the number is rejected.
    let chars: Vec<char> = kept.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    chars
        .iter()
        .enumerate()
        .filter(|&(i, &c)| c != '\'' || (i > 0 && digit(i - 1) && digit(i + 1)))
        .map(|(_, &c)| c)
        .collect()
}

/// Splits into words. Turkish noun suffixes after an apostrophe are dropped
/// (`Ayarlar'a`), as are English possessives (`today's`); other apostrophes are
/// removed so that `don't` becomes `dont`. ISO dates and numbers stay whole,
/// with their sign, so that a number is never silently changed.
pub(crate) fn tokenize(text: &str, locale: Locale) -> Vec<String> {
    let folded = fold_case(text, locale);
    let chars: Vec<char> = folded.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let alphanumeric = |i: usize| chars.get(i).is_some_and(|c| c.is_alphanumeric());
    let mut words = vec![String::new()];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let after_word = i > 0 && alphanumeric(i - 1);
        let next_digit = digit(i + 1);
        let push = if c.is_alphanumeric() && !is_apostrophe(c) {
            Some(c)
        } else if is_apostrophe(c) {
            Some('\'')
        } else if (is_dash(c) || matches!(c, '.' | ',')) && after_word && next_digit {
            Some(if is_dash(c) { '-' } else { c })
        } else if (matches!(c, '.' | ',') && next_digit)
            || (alters_number(c) && (next_digit || (i > 0 && digit(i - 1))))
        {
            Some(c)
        } else if alters_number(c) && beside_number(&chars, i) {
            // "50 %": a word of its own, so that the command cannot match.
            if words.last().is_some_and(|w| !w.is_empty()) {
                words.push(String::new());
            }
            Some(c)
        } else {
            None
        };
        if let Some(c) = push {
            if let Some(word) = words.last_mut() {
                word.push(c);
            }
        } else {
            if words.last().is_some_and(|w| !w.is_empty()) {
                words.push(String::new());
            }
            // A dash before a number, even spaced, is a minus sign.
            if is_dash(c) && !after_word {
                let mut next = i + 1;
                while chars.get(next).is_some_and(|c| c.is_whitespace()) {
                    next += 1;
                }
                if digit(next) {
                    if let Some(word) = words.last_mut() {
                        word.push('-');
                    }
                    i = next;
                    continue;
                }
            }
        }
        i += 1;
    }
    words.retain(|word| !word.is_empty());
    let count = words.len();
    words
        .iter()
        .enumerate()
        .map(|(i, word)| without_apostrophes(word, locale, i + 1 == count))
        .filter(|word| !word.is_empty())
        .collect()
}

/// Noun suffixes only (plural, possessive, case), diacritic-folded. Verb
/// suffixes are deliberately absent: they can reverse the meaning of a verb.
const NOUN_SUFFIXES: &[&str] = &[
    "lar", "ler", "imiz", "umuz", "iniz", "unuz", "nin", "nun", "nda", "nde", "dan", "den", "tan",
    "ten", "ndan", "nden", "da", "de", "ta", "te", "yi", "yu", "ni", "nu", "na", "ne", "ya", "ye",
    "si", "su", "im", "um", "in", "un", "a", "e", "i", "u", "m", "n",
];
const MIN_STEM_CHARS: usize = 3;
const MAX_SUFFIXES: usize = 4;

/// The word and every stem reachable by removing noun suffixes, diacritic-folded.
pub(crate) fn noun_stems(word: &str, locale: Locale) -> Vec<String> {
    let folded = ascii_fold(word);
    let mut stems = vec![folded];
    match locale {
        Locale::En => {
            if let Some(stem) = stems[0].strip_suffix('s')
                && stem.chars().count() >= MIN_STEM_CHARS
            {
                stems.push(stem.to_owned());
            }
        }
        Locale::Tr => {
            let mut frontier = 0;
            for _ in 0..MAX_SUFFIXES {
                let end = stems.len();
                for i in frontier..end {
                    for suffix in NOUN_SUFFIXES {
                        let Some(stem) = stems[i].strip_suffix(suffix) else {
                            continue;
                        };
                        if stem.chars().count() < MIN_STEM_CHARS {
                            continue;
                        }
                        // Undo consonant softening: günlüğ(ü) is günlük.
                        let mut hardened = stem.to_owned();
                        let hard = match hardened.pop() {
                            Some('g') => Some('k'),
                            Some('b') => Some('p'),
                            Some('d') => Some('t'),
                            _ => None,
                        };
                        let stem = stem.to_owned();
                        if let Some(hard) = hard {
                            hardened.push(hard);
                            if !stems.contains(&hardened) {
                                stems.push(hardened);
                            }
                        }
                        if !stems.contains(&stem) {
                            stems.push(stem);
                        }
                    }
                }
                frontier = end;
            }
        }
    }
    stems
}

/// Damerau-Levenshtein (adjacent transposition) distance, or `None` above `max`.
pub(crate) fn distance_within(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut two_back = vec![0; b.len() + 1];
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        current[0] = i;
        let mut row_min = i;
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut value = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                value = value.min(two_back[j - 2] + 1);
            }
            current[j] = value;
            row_min = row_min.min(value);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut two_back, &mut previous);
        std::mem::swap(&mut previous, &mut current);
    }
    (previous[b.len()] <= max).then_some(previous[b.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folds_case_by_locale() {
        assert_eq!(fold_case("IŞIK İZİN", Locale::Tr), "ışık izin");
        assert_eq!(fold_case("INDEX İ", Locale::En), "index i");
        // Decomposed input composes to the same word.
        assert_eq!(fold_case("ac\u{327}", Locale::Tr), "aç");
    }

    #[test]
    fn tokenizes_apostrophes_dates_and_punctuation() {
        assert_eq!(tokenize("Ayarlar'a git!", Locale::Tr), ["ayarlar", "git"]);
        assert_eq!(
            tokenize("Don’t open today's 2026-01-02, 3,5.", Locale::En),
            ["dont", "open", "today", "2026-01-02", "3,5"]
        );
    }

    #[test]
    fn keeps_negations_after_any_apostrophe() {
        for apostrophe in ['\'', '’', '‘', '´', '`', '′', '＇', 'ʼ'] {
            for suffix in ["ma", "me", "mayın", "meyin", "maz", "mez", "mı"] {
                let text = format!("sil{apostrophe}{suffix}");
                assert_eq!(tokenize(&text, Locale::Tr), [format!("sil{suffix}")]);
            }
        }
        assert_eq!(tokenize("'sil'me", Locale::Tr), ["silme"]);
    }

    #[test]
    fn never_drops_a_sign_or_a_separator() {
        for text in ["-5", "- 5", "−5", "–5"] {
            assert_eq!(tokenize(text, Locale::En), ["-5"], "{text}");
        }
        for text in [
            "2,5", ".5", "1.000", "±5", "1/2", "+5", "%50", "50%", "$5", "₺5", "#3", "5°",
        ] {
            assert_eq!(tokenize(text, Locale::En), [text]);
        }
    }

    #[test]
    fn stems_nouns_conservatively() {
        let shares = |a, b| {
            let b = noun_stems(b, Locale::Tr);
            noun_stems(a, Locale::Tr).iter().any(|s| b.contains(s))
        };
        assert!(shares("ayarları", "ayarlar"));
        assert!(shares("notlarımı", "notlar"));
        assert!(shares("günlüğümü", "günlük"));
        assert!(shares("geçmişimi", "geçmişi"));
        assert!(!shares("sinema", "sil"));
        assert!(!shares("açma", "aç"));
    }

    #[test]
    fn bounded_edit_distance() {
        let c = |s: &str| s.chars().collect::<Vec<_>>();
        assert_eq!(distance_within(&c("strat"), &c("start"), 1), Some(1));
        assert_eq!(distance_within(&c("temlar"), &c("temalar"), 1), Some(1));
        assert_eq!(distance_within(&c("kitten"), &c("sitting"), 2), None);
    }
}
