//! The closed word lists and deterministic rules: negation, navigation,
//! polite forms and typed values.

use crate::graph::Lexicon;
use crate::normalize::{Locale, ascii_fold, noun_stems};
use crate::resolve::NavigationCommand;

/// Turkish verb stems, diacritic-folded. Verbs of registered actions are added
/// at run time.
const TR_VERBS: &[&str] = &[
    "ac", "al", "aktar", "ara", "arsivle", "ayarla", "bak", "baslat", "basla", "bitir", "bul",
    "cek", "cevir", "cik", "calistir", "degistir", "dokun", "don", "dur", "durdur", "duraklat",
    "duzenle", "ekle", "et", "gec", "gel", "getir", "git", "gid", "gir", "gizle", "gonder",
    "goster", "guncelle", "indir", "isaretle", "kaldir", "kapat", "kaydet", "kopyala", "koy",
    "kur", "olustur", "onayla", "oynat", "paylas", "sec", "sifirla", "sil", "tamamla", "tara",
    "tasi", "temizle", "uygula", "ver", "yap", "yaz", "yayinla", "yedekle", "yenile", "yolla",
    "yukle",
];

/// Beginnings of what can follow `-ma`/`-me` only in a negated (or otherwise
/// "not doing") verb form. Noun endings such as `-yi` and `-si` are absent.
const TR_NEGATIVE_ENDINGS: &[&str] = &[
    "yin", "sin", "yalim", "yelim", "yayim", "yeyim", "yasin", "yesin", "mali", "meli", "yaca",
    "yece", "yca", "yce", "z", "di", "mis", "dan", "den", "sana", "sene", "sa", "se", "yip", "mak",
    "mek", "ksizin",
];

/// The same, recognisable without knowing the verb.
const TR_NEGATIVE_SUFFIXES: &[&str] = &[
    "mayin", "meyin", "masin", "mesin", "mayiniz", "meyiniz", "mayalim", "meyelim", "miyorum",
    "miyoruz", "muyorum", "muyoruz", "mamali", "memeli", "madan", "meden",
];

/// Diacritic-folded. "not" and "no" are absent here: `not` is Turkish for "note".
const TR_NEGATION_WORDS: &[&str] = &[
    "degil",
    "sakin",
    "istemiyorum",
    "istemiyoruz",
    "istemiyor",
    "istemem",
    "vazgec",
    "vazgectim",
    "vazgecin",
    "asla",
    "hayir",
    "yok",
    "olmaz",
    "dont",
    "never",
];

const EN_NEGATION_WORDS: &[&str] = &[
    "dont", "never", "not", "no", "without", "wont", "cant", "cannot", "doesnt", "didnt",
    "shouldnt", "isnt", "arent", "avoid",
];

const TR_DEMONSTRATIVES: &[&str] = &["bunu", "onu", "sunu", "bunlari", "onlari", "sunlari"];

/// Words that carry no meaning of their own in a command.
pub(crate) fn is_filler(word: &str, locale: Locale) -> bool {
    match locale {
        Locale::Tr => matches!(
            word,
            "lütfen" | "bana" | "hemen" | "şimdi" | "artık" | "bir" | "bu" | "bunu" | "şu" | "şunu"
        ),
        Locale::En => matches!(
            word,
            "please" | "the" | "a" | "an" | "my" | "me" | "now" | "this" | "in" | "of"
        ),
    }
}

pub(crate) const TR_ROUTE_WORDS: &[&str] = &[
    "aç",
    "git",
    "göster",
    "geç",
    "bak",
    "getir",
    "gir",
    "sayfa",
    "sayfası",
    "sayfasını",
    "sayfasına",
    "sayfayı",
    "sayfaya",
    "ekranı",
    "ekranını",
    "ekranına",
];

/// Words that may surround the name of a route: "open X", "X sayfasını aç".
/// `lenient` also accepts Turkish words typed without diacritics.
pub(crate) fn is_route_word(word: &str, locale: Locale, lenient: bool) -> bool {
    match locale {
        Locale::Tr if lenient => {
            let folded = ascii_fold(word);
            TR_ROUTE_WORDS.iter().any(|w| ascii_fold(w) == folded)
        }
        Locale::Tr => TR_ROUTE_WORDS.contains(&word),
        Locale::En => matches!(
            word,
            "open" | "show" | "go" | "to" | "view" | "see" | "display" | "page" | "screen"
        ),
    }
}

pub(crate) fn is_conjunction(word: &str) -> bool {
    matches!(word, "ve" | "sonra" | "ardından" | "and" | "then" | "also")
}

pub(crate) fn navigation(words: &[&str], locale: Locale) -> Option<NavigationCommand> {
    use NavigationCommand::{Back, Forward, Home, Parent};
    let joined = words.join(" ");
    Some(match (locale, joined.as_str()) {
        (Locale::Tr, "geri" | "geri dön" | "geri git") => Back,
        (Locale::Tr, "ileri" | "ileri git") => Forward,
        (
            Locale::Tr,
            "ana sayfa" | "anasayfa" | "ana ekran" | "ana sayfaya dön" | "ana sayfaya git"
            | "ana ekrana dön" | "ana ekrana git",
        ) => Home,
        (Locale::Tr, "üst sayfa" | "üst sayfaya çık" | "üst sayfaya git" | "üst sayfaya dön") => {
            Parent
        }
        (Locale::En, "back" | "go back") => Back,
        (Locale::En, "forward" | "go forward") => Forward,
        (Locale::En, "home" | "go home") => Home,
        (Locale::En, "up" | "go up" | "parent page" | "go to parent page") => Parent,
        _ => return None,
    })
}

/// Rewrites "açar mısın" and "ekleyebilir misin" to the plain imperative.
pub(crate) fn unwrap_polite(words: &mut Vec<String>, lexicon: &Lexicon) {
    let n = words.len();
    if n < 2
        || !matches!(
            ascii_fold(&words[n - 1]).as_str(),
            "misin" | "misiniz" | "musun" | "musunuz"
        )
    {
        return;
    }
    let verb = words[n - 2].clone();
    let folded = ascii_fold(&verb);
    for suffix in [
        "yabilir", "yebilir", "abilir", "ebilir", "ar", "er", "ir", "ur", "r",
    ] {
        if let Some(stem) = folded.strip_suffix(suffix)
            && is_tr_verb(stem, lexicon)
        {
            words[n - 2] = verb.chars().take(stem.chars().count()).collect();
            words.pop();
            return;
        }
    }
}

fn is_tr_verb(folded: &str, lexicon: &Lexicon) -> bool {
    TR_VERBS.contains(&folded) || lexicon.verbs.contains_key(folded)
}

enum Negation {
    None,
    /// Negated wherever it appears.
    Certain,
    /// `-ma`/`-me` with nothing after the suffix: also a verbal noun.
    Bare,
}

fn negation_of(folded: &str, locale: Locale, lexicon: &Lexicon) -> Negation {
    let words = match locale {
        Locale::Tr => TR_NEGATION_WORDS,
        Locale::En => EN_NEGATION_WORDS,
    };
    if words.contains(&folded) {
        return Negation::Certain;
    }
    if locale != Locale::Tr {
        return Negation::None;
    }
    if TR_NEGATIVE_SUFFIXES
        .iter()
        .any(|s| folded.len() > s.len() + 1 && folded.ends_with(s))
    {
        return Negation::Certain;
    }
    let mut result = Negation::None;
    for (at, _) in folded.char_indices().skip(1) {
        let (stem, rest) = folded.split_at(at);
        if !rest.starts_with('m') || !is_tr_verb(stem, lexicon) {
            continue;
        }
        // Progressive negation drops the vowel: sil-miyor, sil-miycem.
        if rest.starts_with("miy") || rest.starts_with("muy") {
            return Negation::Certain;
        }
        if let Some(ending) = rest.strip_prefix("ma").or_else(|| rest.strip_prefix("me")) {
            if ending.is_empty() {
                result = Negation::Bare;
            } else if matches!(ending, "m" | "ma" | "me")
                || TR_NEGATIVE_ENDINGS.iter().any(|e| ending.starts_with(e))
            {
                return Negation::Certain;
            }
        }
    }
    result
}

/// True when `words[at]` lies inside a registered multi-word phrase, such as
/// the "not" of "do not disturb" or the "silme" of "silme geçmişi".
fn inside_phrase(words: &[String], at: usize, locale: Locale, lexicon: &Lexicon) -> bool {
    let Some(&id) = lexicon.by_text.get(&words[at]) else {
        return false;
    };
    let stems: Vec<_> = words.iter().map(|w| noun_stems(w, locale)).collect();
    lexicon.words[id as usize]
        .phrases
        .iter()
        .filter_map(|&p| lexicon.phrases[p as usize].as_ref())
        .filter(|phrase| phrase.words.len() > 1)
        .any(|phrase| {
            let len = phrase.words.len();
            phrase
                .words
                .iter()
                .enumerate()
                .filter(|(_, word)| **word == id)
                .any(|(offset, _)| {
                    at >= offset
                        && at - offset + len <= words.len()
                        && phrase.words.iter().enumerate().all(|(i, &w)| {
                            let u = at - offset + i;
                            let text = &lexicon.words[w as usize].text;
                            words[u] == *text
                                || (u != at
                                    && noun_stems(text, locale)
                                        .iter()
                                        .any(|s| stems[u].contains(s)))
                        })
                })
        })
}

/// Whether the command says not to do something. Errs towards `true`: a missed
/// command is an annoyance, an executed negation is a failure.
///
/// `names_a_place` is true if the whole command, apart from route words, names
/// a route or component ("arama").
pub(crate) fn is_negated(
    words: &[String],
    locale: Locale,
    lexicon: &Lexicon,
    names_a_place: impl Fn() -> bool,
) -> bool {
    let folded: Vec<String> = words.iter().map(|w| ascii_fold(w)).collect();
    let cancels = folded
        .iter()
        .any(|w| matches!(w.as_str(), "iptal" | "birak" | "vazgec"));
    for (at, word) in folded.iter().enumerate() {
        if cancels
            && ["meyi", "mayi", "mekten", "maktan"]
                .iter()
                .any(|s| word.ends_with(s))
        {
            return true;
        }
        if locale == Locale::En
            && word == "stop"
            && folded.get(at + 1).is_some_and(|next| next.ends_with("ing"))
        {
            return true;
        }
        match negation_of(word, locale, lexicon) {
            Negation::None => {}
            Negation::Certain => {
                if !inside_phrase(words, at, locale, lexicon) {
                    return true;
                }
            }
            Negation::Bare => {
                if inside_phrase(words, at, locale, lexicon) || names_a_place() {
                    continue;
                }
                let after = &folded[at + 1..];
                let predicate = words[at + 1..].iter().all(|w| {
                    is_filler(w, locale) || TR_DEMONSTRATIVES.contains(&ascii_fold(w).as_str())
                });
                // Inverted order: "silme notlarımı".
                let inverted = !after.iter().any(|w| is_tr_verb(w, lexicon))
                    && after.iter().any(|w| {
                        TR_DEMONSTRATIVES.contains(&w.as_str())
                            || ["yi", "yu", "ni", "nu", "imi", "umu"]
                                .iter()
                                .any(|s| w.ends_with(s))
                    });
                if predicate || inverted {
                    return true;
                }
            }
        }
    }
    false
}

fn days_in(year: u32, month: u32) -> u32 {
    match month {
        2 if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn parse_iso(date: &str) -> Option<(u32, u32, u32)> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !shaped {
        return None;
    }
    let (y, m, d) = (
        date[..4].parse().ok()?,
        date[5..7].parse().ok()?,
        date[8..].parse().ok()?,
    );
    ((1..=12).contains(&m) && (1..=days_in(y, m)).contains(&d)).then_some((y, m, d))
}

/// An ISO date, or "today"/"tomorrow" relative to the host's date.
pub(crate) fn date(word: &str, locale: Locale, today: Option<&str>) -> Option<String> {
    if parse_iso(word).is_some() {
        return Some(word.to_owned());
    }
    let (y, m, d) = parse_iso(today?)?;
    let days = match (locale, word) {
        (Locale::Tr, "bugün") | (Locale::En, "today") => 0,
        (Locale::Tr, "yarın") | (Locale::En, "tomorrow") => 1,
        _ => return None,
    };
    let (y, m, d) = if d + days <= days_in(y, m) {
        (y, m, d + days)
    } else if m < 12 {
        (y, m + 1, 1)
    } else {
        (y + 1, 1, 1)
    };
    Some(format!("{y:04}-{m:02}-{d:02}"))
}

/// Digits only; spelled-out numbers are not supported.
pub(crate) fn number(word: &str, locale: Locale) -> Option<f64> {
    if !word.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let text = match locale {
        Locale::Tr => word.replace(',', "."),
        Locale::En => word.replace(',', ""),
    };
    text.parse().ok().filter(|n: &f64| n.is_finite())
}

pub(crate) fn boolean(word: &str, locale: Locale) -> Option<bool> {
    match (locale, word) {
        (Locale::Tr, "açık" | "evet") | (Locale::En, "on" | "yes") => Some(true),
        (Locale::Tr, "kapalı") | (Locale::En, "off") => Some(false),
        _ => None,
    }
}
