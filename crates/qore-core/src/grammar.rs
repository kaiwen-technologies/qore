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
    "yukle", "kal", "ol",
];

pub(crate) fn is_builtin_tr_verb(folded: &str) -> bool {
    TR_VERBS.contains(&folded)
}

/// Beginnings of what can follow `-ma`/`-me` only in a negated (or otherwise
/// "not doing") verb form. Noun endings such as `-yi` and `-si` are absent.
const TR_NEGATIVE_ENDINGS: &[&str] = &[
    "yin", "sin", "yalim", "yelim", "yayim", "yeyim", "yasin", "yesin", "mali", "meli", "yaca",
    "yece", "yca", "yce", "z", "di", "mis", "dan", "den", "sana", "sene", "sa", "se", "yip", "mak",
    "mek", "ksizin", "yiv", "yegor", "yabil", "yebil",
];

/// The same, recognisable without knowing the verb.
const TR_NEGATIVE_SUFFIXES: &[&str] = &[
    "mayin", "meyin", "masin", "mesin", "mayiniz", "meyiniz", "mayalim", "meyelim", "miyorum",
    "miyoruz", "muyorum", "muyoruz", "mamali", "memeli", "madan", "meden", "madi", "medi", "madim",
    "medim",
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
    "iptal",
    "deme",
    "demedim",
    "demeyin",
    "bosver",
    "dont",
    "never",
    "cant",
    "mustnt",
];

const EN_NEGATION_WORDS: &[&str] = &[
    "dont", "never", "not", "no", "nothing", "none", "nobody", "neither", "nor", "without", "nope",
    "nah", "nt", "refrain", "avoid", "wont", "cant", "cannot", "doesnt", "didnt", "shouldnt",
    "mustnt", "neednt", "shant", "wouldnt", "couldnt", "isnt", "arent", "wasnt", "werent", "aint",
    "hadnt", "hasnt", "havent",
];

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

/// Passive and causative endings: the negation of `sildir` is a negation.
const TR_VOICE_SUFFIXES: &[&str] = &["il", "in", "ul", "un", "dir", "dur", "tir", "tur", "t"];

fn is_voiced_verb(folded: &str, lexicon: &Lexicon) -> bool {
    is_tr_verb(folded, lexicon)
        || TR_VOICE_SUFFIXES
            .iter()
            .filter_map(|s| folded.strip_suffix(s))
            .any(|stem| is_tr_verb(stem, lexicon))
}

/// A negative suffix written apart from its verb: "sil me", "sil' meyin".
fn is_detached_negation(folded: &str) -> bool {
    matches!(folded, "ma" | "me" | "maz" | "mez" | "may" | "mey")
        || ["mayin", "meyin", "masin", "mesin"]
            .iter()
            .any(|s| folded.starts_with(s))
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
        if !is_voiced_verb(stem, lexicon) {
            continue;
        }
        // "cannot": sil-emem, ayarla-yamam.
        if ["ama", "eme", "yama", "yeme"]
            .iter()
            .any(|s| rest.starts_with(s))
        {
            return Negation::Certain;
        }
        // Progressive negation drops the vowel: sil-miyor, sil-miycem.
        if ["miy", "muy", "mic", "muc"]
            .iter()
            .any(|s| rest.starts_with(s))
            || matches!(rest, "mi" | "mu" | "may" | "mey")
        {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Negated {
    No,
    Yes,
    /// A bare `-ma`/`-me` form that may qualify a later verb ("tarama
    /// başlat"). It is a negation unless a full match accounts for it.
    UnlessMatched,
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
) -> Negated {
    let folded: Vec<String> = words.iter().map(|w| ascii_fold(w)).collect();
    let mut result = Negated::No;
    let cancels = folded
        .iter()
        .any(|w| matches!(w.as_str(), "iptal" | "birak" | "vazgec"));
    for (at, word) in folded.iter().enumerate() {
        let previous = at.checked_sub(1).map(|i| folded[i].as_str());
        if cancels
            && ["meyi", "mayi", "mekten", "maktan"]
                .iter()
                .any(|s| word.ends_with(s))
        {
            return Negated::Yes;
        }
        if locale == Locale::Tr
            && is_detached_negation(word)
            && previous.is_some_and(|p| is_voiced_verb(p, lexicon))
        {
            return Negated::Yes;
        }
        // "don t", split by a keyboard or a speech engine.
        if word == "t"
            && previous.is_some_and(|p| matches!(p, "don" | "doesn" | "won" | "can" | "mustn"))
        {
            return Negated::Yes;
        }
        // "stop delete note"; a registered "Stop workout" is exempt below.
        let negation = if locale == Locale::En
            && folded.len() > 1
            && matches!(word.as_str(), "stop" | "cancel" | "abort")
        {
            Negation::Certain
        } else {
            negation_of(word, locale, lexicon)
        };
        match negation {
            Negation::None => {}
            Negation::Certain => {
                if !inside_phrase(words, at, locale, lexicon) {
                    return Negated::Yes;
                }
            }
            Negation::Bare => {
                // A verbal noun only if it is part of a name, or qualifies what
                // a later verb acts on.
                if !inside_phrase(words, at, locale, lexicon) && !names_a_place() {
                    if !folded[at + 1..].iter().any(|w| is_tr_verb(w, lexicon)) {
                        return Negated::Yes;
                    }
                    result = Negated::UnlessMatched;
                }
            }
        }
    }
    result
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

pub(crate) fn is_iso_date(date: &str) -> bool {
    parse_iso(date).is_some()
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

/// Digits only, optionally negative; spelled-out numbers are not supported.
/// The locale decides the decimal mark, and the other mark is accepted only as
/// well-formed thousands grouping. Anything else is refused rather than guessed.
pub(crate) fn number(word: &str, locale: Locale) -> Option<f64> {
    let (decimal, group) = match locale {
        Locale::Tr => (',', '.'),
        Locale::En => ('.', ','),
    };
    let unsigned = word.strip_prefix('-').unwrap_or(word);
    let (whole, fraction) = match unsigned.split_once(decimal) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let groups: Vec<&str> = whole.split(group).collect();
    let grouped = groups.len() == 1
        || (groups[0].len() <= 3
            && !groups[0].starts_with('0')
            && groups[1..].iter().all(|g| g.len() == 3));
    if !grouped || !groups.iter().all(|g| digits(g)) || !fraction.is_none_or(digits) {
        return None;
    }
    let sign = if unsigned.len() < word.len() { "-" } else { "" };
    let text = format!("{sign}{}.{}", groups.concat(), fraction.unwrap_or("0"));
    text.parse().ok().filter(|n: &f64| n.is_finite())
}

pub(crate) fn boolean(word: &str, locale: Locale) -> Option<bool> {
    match (locale, word) {
        (Locale::Tr, "açık" | "evet") | (Locale::En, "on" | "yes") => Some(true),
        (Locale::Tr, "kapalı") | (Locale::En, "off") => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_read_by_locale_or_refused() {
        assert_eq!(number("1.000", Locale::Tr), Some(1000.0));
        assert_eq!(number("1.000,5", Locale::Tr), Some(1000.5));
        assert_eq!(number("1,000", Locale::En), Some(1000.0));
        assert_eq!(number("2,5", Locale::Tr), Some(2.5));
        assert_eq!(number("-5", Locale::En), Some(-5.0));
        for (text, locale) in [
            ("2,5", Locale::En),
            ("2.5", Locale::Tr),
            ("1.0000", Locale::Tr),
            ("0.500", Locale::Tr),
            (".5", Locale::En),
            ("1'000", Locale::En),
            ("±5", Locale::En),
            ("+5", Locale::En),
            ("1e3", Locale::En),
        ] {
            assert_eq!(number(text, locale), None, "{text}");
        }
    }
}
