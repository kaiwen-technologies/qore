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

/// Splits into words. Apostrophe suffixes are dropped in Turkish (`Ayarlar'a`)
/// and English possessives (`today's`); other apostrophes are removed so that
/// `don't` becomes `dont`. ISO dates and decimals stay whole.
pub(crate) fn tokenize(text: &str, locale: Locale) -> Vec<String> {
    let folded = fold_case(text, locale);
    let chars: Vec<char> = folded.chars().collect();
    let digit = |i: usize| chars.get(i).is_some_and(char::is_ascii_digit);
    let mut words = vec![String::new()];
    for (i, &c) in chars.iter().enumerate() {
        let apostrophe = matches!(c, '\'' | '’' | '‘' | 'ʼ' | '`');
        let joiner = matches!(c, '-' | '.' | ',') && i > 0 && digit(i - 1) && digit(i + 1);
        if c.is_alphanumeric() || joiner || apostrophe {
            if let Some(word) = words.last_mut() {
                word.push(if apostrophe { '\'' } else { c });
            }
        } else if words.last().is_some_and(|w| !w.is_empty()) {
            words.push(String::new());
        }
    }
    words
        .into_iter()
        .map(|word| match word.split_once('\'') {
            Some((stem, _)) if locale == Locale::Tr && !stem.is_empty() => stem.to_owned(),
            _ => word.strip_suffix("'s").unwrap_or(&word).replace('\'', ""),
        })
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
