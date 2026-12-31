//! Turning a command into a typed resolution.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::grammar::{self, Negated};
use crate::graph::{Entry, Kind, Lexicon, ParamSpec, ParamType, Phrase};
use crate::normalize::{
    Locale, MAX_INPUT_CHARS, MAX_TOKENS, ascii_fold, distance_within, noun_stems, tokenize,
};
use crate::{ContextSnapshot, Graph, SCHEMA_VERSION};

const MAX_CANDIDATES: usize = 5;
/// With more items than this no entity is picked, by name or by selection.
const MAX_ITEMS: usize = 1_000;
const MAX_LABEL_CHARS: usize = 200;

/// What a resolution was computed against.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Stamp {
    pub workspace_id: String,
    pub graph_revision: u64,
    pub context_revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NavigationCommand {
    Back,
    Forward,
    Home,
    Parent,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    content = "value",
    rename_all = "lowercase",
    deny_unknown_fields
)]
pub enum ParamValue {
    Number(f64),
    Date(String),
    Enum(String),
    Bool(bool),
    Entity(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "lowercase",
    rename_all_fields = "camelCase"
)]
pub enum Intent {
    Navigation {
        command: NavigationCommand,
    },
    Invoke {
        target_id: String,
        module_id: String,
        kind: Kind,
        params: BTreeMap<String, ParamValue>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        instance_id: Option<String>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Confirmation {
    None,
    /// The host must confirm this target and these parameters with the user.
    Required,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchTier {
    Exact,
    Fuzzy,
    /// Picked by the user from a clarification.
    Chosen,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClarifyReason {
    Ambiguous,
    /// Only part of a name was said.
    Partial,
    MissingParameter,
    /// A risky target matched only approximately, or in another number.
    ConfirmRisky,
    /// Suggested by the embedding provider.
    Semantic,
    /// One target fits, but the verb was misheard, the command was a question,
    /// or a word is not explained.
    Uncertain,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Candidate {
    pub target_id: String,
    pub requires_confirmation: bool,
    /// What the command already said.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, ParamValue>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub missing_params: Vec<String>,
    /// Mounted instances to pick from, if there is more than one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub instance_ids: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoMatchReason {
    Empty,
    TooLong,
    Negated,
    /// More than one command in one utterance; nothing is run.
    MultiStep,
    Unrecognised,
    /// The context declares a schema version this engine does not know.
    UnsupportedContext,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "outcome",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Resolution {
    Resolved {
        intent: Intent,
        confirmation: Confirmation,
        tier: MatchTier,
        stamp: Stamp,
    },
    Clarify {
        reason: ClarifyReason,
        candidates: Vec<Candidate>,
        stamp: Stamp,
    },
    /// The command clearly names a target the context may not use. For the
    /// trusted host only: what to tell the user is the host's policy.
    Denied {
        target_id: String,
        missing_permissions: Vec<String>,
        stamp: Stamp,
    },
    NoMatch {
        reason: NoMatchReason,
        stamp: Stamp,
    },
}

/// Why something resolved earlier no longer applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Stale {
    NotResolved,
    Workspace,
    Graph,
    Context,
    Permission,
}

impl fmt::Display for Stale {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotResolved => "not a resolved intent",
            Self::Workspace => "the workspace changed",
            Self::Graph => "the graph changed",
            Self::Context => "the context changed",
            Self::Permission => "permission is no longer granted",
        })
    }
}

impl std::error::Error for Stale {}

#[derive(Debug)]
pub struct EmbeddingError(pub String);

impl fmt::Display for EmbeddingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "embedding failed: {}", self.0)
    }
}

impl std::error::Error for EmbeddingError {}

/// A local model supplied by the host. Qore ships none.
pub trait EmbeddingProvider {
    fn model_id(&self) -> &str;
    /// Texts whose vectors are less alike than this (cosine) have nothing to do with each other.
    /// It has to be measured for each model: for one 0.4 is much, for another 0.8 is nothing.
    fn min_similarity(&self) -> f32;
    fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbeddingError>;
}

/// One vector for every name of a definition, for one model.
pub struct EmbeddingIndex {
    model_id: String,
    vectors: Vec<(Locale, String, Vec<f32>)>,
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norms = norm(a) * norm(b);
    if a.len() == b.len() && norms > 0.0 {
        dot / norms
    } else {
        0.0
    }
}

/// How one spoken word matched one registered word.
#[derive(Clone, Copy)]
struct WordMatch {
    cost: u32,
    /// Matched only after removing noun suffixes, which verbs do not allow.
    via_stem: bool,
}

fn matches_of(
    word: &str,
    locale: Locale,
    lexicon: &Lexicon,
    fuzzy: bool,
) -> HashMap<u32, WordMatch> {
    let mut found: HashMap<u32, WordMatch> = HashMap::new();
    let exact = lexicon.by_text.get(word).copied();
    if let Some(id) = exact {
        found.insert(
            id,
            WordMatch {
                cost: 0,
                via_stem: false,
            },
        );
    }
    for stem in noun_stems(word, locale) {
        for &id in lexicon.by_stem.get(&stem).into_iter().flatten() {
            let text = &lexicon.words[id as usize].text;
            // A missing or wrong diacritic is a typo, not an inflection.
            let diacritics = word
                .chars()
                .zip(text.chars())
                .any(|(a, b)| a != b && ascii_fold(&a.to_string()) == ascii_fold(&b.to_string()));
            let cost = u32::from(diacritics);
            if fuzzy || cost == 0 {
                // Equal apart from diacritics is not an inflection.
                let via_stem = ascii_fold(word) != ascii_fold(text);
                found.entry(id).or_insert(WordMatch { cost, via_stem });
            }
        }
    }
    // A word that means something else is never "corrected".
    let known = exact.is_some_and(|id| !lexicon.words[id as usize].phrases.is_empty());
    if fuzzy && !known {
        let chars: Vec<char> = ascii_fold(word).chars().collect();
        let max = match chars.len() {
            0..=3 => 0,
            4..=7 => 1,
            _ => 2,
        };
        for (id, candidate) in lexicon.words.iter().enumerate() {
            if candidate.phrases.is_empty() {
                continue;
            }
            // Typos rarely hit the first letter; "uninstall" is not "install".
            if chars.first() == candidate.folded.first()
                && let Some(distance) = distance_within(&chars, &candidate.folded, max)
            {
                found.entry(id as u32).or_insert(WordMatch {
                    cost: distance.max(1) as u32,
                    via_stem: false,
                });
            }
        }
    }
    found
}

struct Command<'a> {
    words: Vec<String>,
    stems: Vec<Vec<String>>,
    context: &'a ContextSnapshot,
    lexicon: &'a Lexicon,
    /// Item labels, tokenized on first use.
    items: &'a OnceCell<Vec<Name>>,
}

/// The words of a label, each with its stems.
type Name = Vec<(String, Vec<String>)>;

fn name_of(label: &str, locale: Locale) -> Name {
    if label.chars().nth(MAX_LABEL_CHARS).is_some() {
        return Name::new();
    }
    tokenize(label, locale)
        .into_iter()
        .map(|word| {
            let stems = noun_stems(&word, locale);
            (word, stems)
        })
        .collect()
}

/// A definition whose phrase was said.
struct Hit<'a> {
    entry: &'a Entry,
    cost: u32,
    /// Module named, words matched, closeness to the active screen.
    rank: (bool, usize, u8),
    params: BTreeMap<String, ParamValue>,
    missing: Vec<String>,
    /// A plural was said where the target takes one entity.
    plural: bool,
    /// A singular was said where the name is plural: "tüm notu sil".
    singular: bool,
    /// The verb was corrected, or a word only repeats the name.
    uncertain: bool,
}

/// Whether `spoken` is a plural form of the registered word.
fn is_plural_of(spoken: &str, registered: &str, locale: Locale) -> bool {
    match locale {
        Locale::En => spoken
            .strip_prefix(registered)
            .is_some_and(|rest| matches!(rest, "s" | "es")),
        Locale::Tr => {
            let count = |w: &str| w.matches("lar").count() + w.matches("ler").count();
            count(spoken) > count(registered)
        }
    }
}

/// A typo that cannot turn one statement about a verb into another.
fn is_verb_typo(spoken: &str, registered: &str, locale: Locale) -> bool {
    let (spoken, registered) = (ascii_fold(spoken), ascii_fold(registered));
    if spoken == registered {
        return true;
    }
    let sorted = |w: &str| {
        let mut chars: Vec<char> = w.chars().collect();
        chars.sort_unstable();
        chars
    };
    locale == Locale::En
        && (spoken.chars().count() < registered.chars().count()
            || sorted(&spoken) == sorted(&registered))
}

impl Command<'_> {
    /// Matches the phrase words in order; returns the cost and the position of
    /// each phrase word.
    fn align(
        &self,
        phrase: &Phrase,
        matches: &[HashMap<u32, WordMatch>],
    ) -> Option<(u32, Vec<usize>)> {
        let mut positions = Vec::with_capacity(phrase.words.len());
        let (mut from, mut total) = (0, 0);
        for (position, word) in phrase.words.iter().enumerate() {
            let (at, cost) = (from..self.words.len())
                .filter_map(|at| {
                    let found = matches[at].get(word)?;
                    if phrase.verb_at != Some(position) {
                        return Some((at, found.cost));
                    }
                    // A verb takes no noun suffix, and a changed verb is often
                    // another statement ("tamamladı") or its negation. Only
                    // missing diacritics and, in English, a dropped or
                    // swapped letter are typos.
                    let registered = &self.lexicon.words[*word as usize].text;
                    let typo = found.cost == 0
                        || is_verb_typo(&self.words[at], registered, self.context.locale);
                    (!found.via_stem && typo).then_some((at, found.cost))
                })
                .min_by_key(|&(at, cost)| (cost, at))?;
            positions.push(at);
            from = at + 1;
            total += cost;
        }
        Some((total, positions))
    }

    /// Whether only the plain form of a name was said: "not" for "Notlar",
    /// "günlük" for "Günlüğüm". It may be about anything that has to do with
    /// it, so it names no target by itself.
    fn is_bare_noun(&self, phrase: &Phrase) -> bool {
        let locale = self.context.locale;
        let mut said = (self.words.iter()).filter(|word| !grammar::is_filler(word, locale));
        let (Some(said), None, [word]) = (said.next(), said.next(), phrase.words.as_slice()) else {
            return false;
        };
        let registered = &self.lexicon.words[*word as usize].text;
        said.chars().count() < registered.chars().count()
            && noun_stems(registered, locale)
                .iter()
                .any(|stem| ascii_fold(stem) == ascii_fold(said))
    }

    /// Finds `name` as consecutive unused words, allowing noun suffixes.
    fn take(&self, name: &[(String, Vec<String>)], used: &mut [bool]) -> Option<usize> {
        if name.is_empty() || name.len() > self.words.len() {
            return None;
        }
        for start in 0..=self.words.len() - name.len() {
            let found = name.iter().enumerate().all(|(i, (word, stems))| {
                !used[start + i]
                    && (self.words[start + i] == *word
                        || stems.iter().any(|s| self.stems[start + i].contains(s)))
            });
            if found {
                used[start..start + name.len()].fill(true);
                return Some(start);
            }
        }
        None
    }

    /// `plural` is set if an item was named in the plural.
    fn param(&self, spec: &ParamSpec, used: &mut [bool], plural: &mut bool) -> Option<ParamValue> {
        let context = self.context;
        let locale = context.locale;
        let mut word = |parse: &dyn Fn(&str) -> Option<ParamValue>| {
            (0..self.words.len()).find_map(|i| {
                let value = (!used[i]).then(|| parse(&self.words[i])).flatten()?;
                used[i] = true;
                Some(value)
            })
        };
        match spec.kind {
            ParamType::Number => word(&|w| {
                grammar::number(w, locale)
                    .filter(|n| spec.min.is_none_or(|min| *n >= min))
                    .filter(|n| spec.max.is_none_or(|max| *n <= max))
                    .map(ParamValue::Number)
            }),
            ParamType::Date => {
                word(&|w| grammar::date(w, locale, context.today.as_deref()).map(ParamValue::Date))
            }
            ParamType::Bool => word(&|w| grammar::boolean(w, locale).map(ParamValue::Bool)),
            ParamType::Enum => spec.values.iter().find_map(|value| {
                let labels = value.labels.get(&locale)?;
                labels
                    .iter()
                    .any(|label| self.take(&name_of(label, locale), used).is_some())
                    .then(|| ParamValue::Enum(value.value.clone()))
            }),
            ParamType::Entity => {
                let kind = spec.entity_kind.as_deref()?;
                if context.items.len() > MAX_ITEMS {
                    return None;
                }
                let names = self.items.get_or_init(|| {
                    context
                        .items
                        .iter()
                        .map(|item| name_of(&item.label, locale))
                        .collect()
                });
                let mut named = context
                    .items
                    .iter()
                    .zip(names)
                    .filter(|(item, name)| {
                        let Some(start) =
                            (item.kind == kind).then(|| self.take(name, used)).flatten()
                        else {
                            return false;
                        };
                        *plural |= name
                            .iter()
                            .zip(&self.words[start..])
                            .any(|((word, _), spoken)| is_plural_of(spoken, word, locale));
                        true
                    })
                    .map(|(item, _)| item);
                if let Some(first) = named.next() {
                    // Two names in one command: ask which one.
                    return named
                        .next()
                        .is_none()
                        .then(|| ParamValue::Entity(first.id.clone()));
                }
                let mut selected = context.selection.iter().filter(|s| s.kind == kind);
                let first = selected.next()?;
                selected
                    .next()
                    .is_none()
                    .then(|| ParamValue::Entity(first.id.clone()))
            }
        }
    }
}

impl Graph {
    fn stamp(&self, context: &ContextSnapshot) -> Stamp {
        Stamp {
            workspace_id: context.workspace_id.clone(),
            graph_revision: self.revision(),
            context_revision: context.revision,
        }
    }

    fn missing_permissions(entry: &Entry, context: &ContextSnapshot) -> Vec<String> {
        entry
            .definition
            .permissions
            .iter()
            .filter(|p| !context.permissions.contains(*p))
            .cloned()
            .collect()
    }

    pub(crate) fn permitted(entry: &Entry, context: &ContextSnapshot) -> bool {
        Self::missing_permissions(entry, context).is_empty()
    }

    /// Components exist for commands only while mounted.
    pub(crate) fn present(&self, entry: &Entry) -> bool {
        self.available(entry)
            && (entry.definition.kind != Kind::Component
                || self.instances.values().any(|d| **d == *entry.definition.id))
    }

    fn closeness(&self, entry: &Entry, context: &ContextSnapshot) -> u8 {
        let within = |root: &str| {
            let mut id = Some(entry.definition.id.as_str());
            // Bounded in case a module registered a parent cycle.
            for _ in 0..16 {
                match id {
                    Some(current) if current == root => return true,
                    Some(current) => {
                        id = self
                            .definition(current)
                            .and_then(|d| d.parent_id.as_deref());
                    }
                    None => break,
                }
            }
            false
        };
        if context.modal.as_deref().is_some_and(within) {
            3
        } else if context.route.as_deref().is_some_and(within) {
            2
        } else {
            u8::from(context.route.as_deref().is_some_and(|route| {
                self.entries
                    .get(route)
                    .is_some_and(|r| r.module_id == entry.module_id)
            }))
        }
    }

    fn phrases_said(lexicon: &Lexicon, matches: &[HashMap<u32, WordMatch>]) -> HashSet<u32> {
        matches
            .iter()
            .flat_map(|m| m.keys())
            .flat_map(|&word| lexicon.words[word as usize].phrases.iter().copied())
            .collect()
    }

    /// Definitions whose whole phrase was said and nothing else remains.
    fn full_hits<'a>(&'a self, command: &Command<'a>, fuzzy: bool) -> Vec<Hit<'a>> {
        let locale = command.context.locale;
        let lexicon = command.lexicon;
        let matches: Vec<_> = command
            .words
            .iter()
            .map(|w| matches_of(w, locale, lexicon, fuzzy))
            .collect();
        let mut best: HashMap<&str, Hit<'a>> = HashMap::new();
        for id in Self::phrases_said(lexicon, &matches) {
            let Some(phrase) = lexicon.phrases[id as usize].as_ref() else {
                continue;
            };
            let Some((cost, positions)) = command.align(phrase, &matches) else {
                continue;
            };
            let mut used = vec![false; command.words.len()];
            for &at in &positions {
                used[at] = true;
            }
            let Some(entry) = self.entries.get(&phrase.definition) else {
                continue;
            };
            if !self.present(entry) || command.is_bare_noun(phrase) {
                continue;
            }
            let mut params = BTreeMap::new();
            let mut missing = Vec::new();
            let mut plural_item = false;
            for spec in &entry.definition.params {
                match command.param(spec, &mut used, &mut plural_item) {
                    Some(value) => {
                        params.insert(spec.name.clone(), value);
                    }
                    None if spec.required => missing.push(spec.name.clone()),
                    None => {}
                }
            }
            let plural = entry
                .definition
                .params
                .iter()
                .any(|p| p.kind == ParamType::Entity)
                && phrase.words.iter().zip(&positions).any(|(&word, &at)| {
                    is_plural_of(
                        &command.words[at],
                        &lexicon.words[word as usize].text,
                        locale,
                    )
                });
            let module = self.modules.get(&entry.module_id);
            let mut repeated = false;
            let named = module
                .and_then(|m| m.names.get(&locale))
                .is_some_and(|names| {
                    names.iter().any(|n| {
                        let name: Name = n
                            .iter()
                            .map(|w| (w.clone(), noun_stems(w, locale)))
                            .collect();
                        let start = command.take(&name, &mut used);
                        // "görevi görevi tamamla": not a module name, a repeat.
                        repeated |= start.is_some_and(|start| {
                            command.stems[start..start + name.len()].iter().any(|said| {
                                positions
                                    .iter()
                                    .any(|&at| command.stems[at].iter().any(|s| said.contains(s)))
                            })
                        });
                        start.is_some()
                    })
                });
            let route = entry.definition.kind == Kind::Route;
            let consumed = command.words.iter().zip(&used).all(|(word, used)| {
                *used
                    || grammar::is_filler(word, locale)
                    || (route && grammar::is_route_word(word, locale, fuzzy))
            });
            if !consumed {
                continue;
            }
            let hit = Hit {
                entry,
                cost,
                rank: (
                    named,
                    phrase.words.len(),
                    self.closeness(entry, command.context),
                ),
                params,
                missing,
                plural: plural || plural_item,
                uncertain: repeated
                    || phrase.verb_at.is_some_and(|i| {
                        let said = &command.words[positions[i]];
                        let registered = &lexicon.words[phrase.words[i] as usize].text;
                        ascii_fold(said) != ascii_fold(registered)
                    }),
                singular: phrase.words.iter().zip(&positions).any(|(&word, &at)| {
                    is_plural_of(
                        &lexicon.words[word as usize].text,
                        &command.words[at],
                        locale,
                    )
                }),
            };
            let better = best.get(entry.definition.id.as_str()).is_none_or(|old| {
                (hit.cost, std::cmp::Reverse(hit.rank)) < (old.cost, std::cmp::Reverse(old.rank))
            });
            if better {
                best.insert(&entry.definition.id, hit);
            }
        }
        let mut hits: Vec<_> = best.into_values().collect();
        hits.sort_by(|a, b| {
            (a.cost, std::cmp::Reverse(a.rank), &a.entry.definition.id).cmp(&(
                b.cost,
                std::cmp::Reverse(b.rank),
                &b.entry.definition.id,
            ))
        });
        hits
    }

    /// Permitted definitions of which only part of a name was said.
    fn partial_hits(&self, command: &Command<'_>) -> Vec<&Entry> {
        let locale = command.context.locale;
        let said: Vec<_> = command
            .words
            .iter()
            .filter(|w| !grammar::is_filler(w, locale) && !grammar::is_route_word(w, locale, false))
            .map(|w| matches_of(w, locale, command.lexicon, false))
            .collect();
        if said.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<&Entry> = Self::phrases_said(command.lexicon, &said)
            .into_iter()
            .filter_map(|id| command.lexicon.phrases[id as usize].as_ref())
            .filter(|p| {
                said.iter()
                    .all(|m| p.words.iter().any(|w| m.contains_key(w)))
            })
            .filter_map(|p| self.entries.get(&p.definition))
            .filter(|e| self.present(e) && Self::permitted(e, command.context))
            .collect();
        found.sort_by_key(|e| {
            (
                std::cmp::Reverse(self.closeness(e, command.context)),
                &e.definition.id,
            )
        });
        found.dedup_by_key(|e| &e.definition.id);
        found
    }

    pub(crate) fn mounted(&self, entry: &Entry) -> Vec<&String> {
        self.instances
            .iter()
            .filter(|(_, d)| ***d == *entry.definition.id)
            .map(|(id, _)| id)
            .collect()
    }

    fn candidate(&self, entry: &Entry, params: BTreeMap<String, ParamValue>) -> Candidate {
        let specs = entry.definition.params.iter();
        let mounted = self.mounted(entry);
        Candidate {
            target_id: entry.definition.id.clone(),
            requires_confirmation: entry.definition.is_risky(),
            missing_params: specs
                .filter(|spec| spec.required && !params.contains_key(&spec.name))
                .map(|spec| spec.name.clone())
                .collect(),
            params,
            instance_ids: match mounted.len() {
                0 | 1 => Vec::new(),
                _ => mounted.into_iter().cloned().collect(),
            },
        }
    }

    pub(crate) fn resolved(
        entry: &Entry,
        params: BTreeMap<String, ParamValue>,
        instance_id: Option<String>,
        tier: MatchTier,
        stamp: Stamp,
    ) -> Resolution {
        let definition = &entry.definition;
        Resolution::Resolved {
            intent: Intent::Invoke {
                target_id: definition.id.clone(),
                module_id: entry.module_id.to_string(),
                kind: definition.kind,
                params,
                instance_id,
            },
            confirmation: if definition.is_risky() {
                Confirmation::Required
            } else {
                Confirmation::None
            },
            tier,
            stamp,
        }
    }

    fn settle(&self, hits: Vec<Hit<'_>>, tier: MatchTier, context: &ContextSnapshot) -> Resolution {
        let stamp = self.stamp(context);
        let Some(first) = hits.first() else {
            return Resolution::NoMatch {
                reason: NoMatchReason::Unrecognised,
                stamp,
            };
        };
        let (cost, rank) = (first.cost, first.rank);
        let top: Vec<_> = hits
            .iter()
            .take_while(|h| h.cost == cost && h.rank == rank)
            .collect();
        let permitted: Vec<_> = top
            .iter()
            .filter(|h| Self::permitted(h.entry, context))
            .collect();
        // The intended target is off limits: never substitute another one.
        let Some(hit) = permitted.first() else {
            return match tier {
                MatchTier::Exact => Resolution::Denied {
                    target_id: first.entry.definition.id.clone(),
                    missing_permissions: Self::missing_permissions(first.entry, context),
                    stamp,
                },
                // Do not confirm that a target exists to someone guessing at it.
                MatchTier::Fuzzy | MatchTier::Chosen => Resolution::NoMatch {
                    reason: NoMatchReason::Unrecognised,
                    stamp,
                },
            };
        };
        let clarify = |reason, hits: &[&&Hit<'_>], stamp| Resolution::Clarify {
            reason,
            candidates: hits
                .iter()
                .take(MAX_CANDIDATES)
                .map(|h| {
                    let mut params = h.params.clone();
                    // "delete notes" does not say that the selected note is meant.
                    if h.plural {
                        params.retain(|_, value| !matches!(value, ParamValue::Entity(_)));
                    }
                    self.candidate(h.entry, params)
                })
                .collect(),
            stamp,
        };
        if permitted.len() > 1 || hit.plural {
            return clarify(ClarifyReason::Ambiguous, &permitted, stamp);
        }
        if !hit.missing.is_empty() {
            return clarify(ClarifyReason::MissingParameter, &permitted, stamp);
        }
        let definition = &hit.entry.definition;
        if (tier == MatchTier::Fuzzy || hit.singular) && definition.is_risky() {
            return clarify(ClarifyReason::ConfirmRisky, &permitted, stamp);
        }
        if hit.uncertain {
            return clarify(ClarifyReason::Uncertain, &permitted, stamp);
        }
        let mut instance_id = None;
        if definition.kind == Kind::Component {
            let mounted = self.mounted(hit.entry);
            let focused = mounted.iter().find(|id| context.focus.as_ref() == Some(id));
            match (focused, mounted.as_slice()) {
                (Some(id), _) => instance_id = Some((*id).clone()),
                (None, [id]) => instance_id = Some((*id).clone()),
                _ => return clarify(ClarifyReason::Ambiguous, &permitted, stamp),
            }
        }
        Self::resolved(hit.entry, hit.params.clone(), instance_id, tier, stamp)
    }

    /// A question may open a page but does not run an action.
    fn asked(&self, resolution: Resolution, question: bool) -> Resolution {
        match resolution {
            Resolution::Resolved {
                intent:
                    Intent::Invoke {
                        target_id,
                        kind,
                        params,
                        ..
                    },
                stamp,
                ..
            } if question && kind != Kind::Route => match self.entries.get(target_id.as_str()) {
                Some(entry) => Resolution::Clarify {
                    reason: ClarifyReason::Uncertain,
                    candidates: vec![self.candidate(entry, params)],
                    stamp,
                },
                // It has just been resolved from there.
                None => Resolution::NoMatch {
                    reason: NoMatchReason::Unrecognised,
                    stamp,
                },
            },
            other => other,
        }
    }

    /// Resolves one command against the graph and the host's context.
    #[must_use]
    pub fn resolve(&self, text: &str, context: &ContextSnapshot) -> Resolution {
        let locale = context.locale;
        let no_match = |reason| Resolution::NoMatch {
            reason,
            stamp: self.stamp(context),
        };
        if context.schema_version != SCHEMA_VERSION {
            return no_match(NoMatchReason::UnsupportedContext);
        }
        if text.chars().nth(MAX_INPUT_CHARS).is_some() {
            return no_match(NoMatchReason::TooLong);
        }
        let mut words = tokenize(text, locale);
        if words.is_empty() {
            return no_match(NoMatchReason::Empty);
        }
        if words.len() > MAX_TOKENS {
            return no_match(NoMatchReason::TooLong);
        }
        let lexicon = self.lexicon(locale);
        let items = OnceCell::new();
        let command = |words: Vec<String>| Command {
            stems: words.iter().map(|w| noun_stems(w, locale)).collect(),
            words,
            context,
            lexicon,
            items: &items,
        };
        // "arama" is a verbal noun when it names a place, else "do not call".
        let names_a_place = || {
            self.full_hits(&command(words.clone()), false)
                .iter()
                .any(|h| h.entry.definition.kind != Kind::Action)
        };
        let negated = grammar::is_negated(&words, locale, lexicon, names_a_place);
        if negated == Negated::Yes {
            return no_match(NoMatchReason::Negated);
        }
        let spoken = words.len();
        if locale == Locale::Tr {
            grammar::unwrap_polite(&mut words, lexicon);
        }
        // "açar mısın?" is a request; "finish task?" asks before doing.
        let question = words.len() == spoken && text.contains(['?', '？', '؟']);
        let plain: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|w| !grammar::is_filler(w, locale))
            .collect();
        if let Some(command) = grammar::navigation(&plain, locale) {
            return Resolution::Resolved {
                intent: Intent::Navigation { command },
                confirmation: Confirmation::None,
                tier: MatchTier::Exact,
                stamp: self.stamp(context),
            };
        }
        let command = command(words);
        let exact = self.full_hits(&command, false);
        if !exact.is_empty() {
            return self.asked(self.settle(exact, MatchTier::Exact, context), question);
        }
        let fuzzy = self.full_hits(&command, true);
        // Never offer the action of a negation that nothing else explains.
        if negated == Negated::UnlessMatched && fuzzy.is_empty() {
            return no_match(NoMatchReason::Negated);
        }
        if command.words.iter().any(|w| grammar::is_conjunction(w)) {
            return no_match(NoMatchReason::MultiStep);
        }
        if !fuzzy.is_empty() {
            return self.asked(self.settle(fuzzy, MatchTier::Fuzzy, context), question);
        }
        let partial = self.partial_hits(&command);
        if partial.is_empty() {
            return no_match(NoMatchReason::Unrecognised);
        }
        Resolution::Clarify {
            reason: ClarifyReason::Partial,
            candidates: partial
                .into_iter()
                .take(MAX_CANDIDATES)
                .map(|e| self.candidate(e, BTreeMap::new()))
                .collect(),
            stamp: self.stamp(context),
        }
    }

    /// Embeds every label, alias and description once, per locale.
    pub fn build_embedding_index(
        &self,
        provider: &dyn EmbeddingProvider,
    ) -> Result<EmbeddingIndex, EmbeddingError> {
        let mut keys = Vec::new();
        let mut texts = Vec::new();
        for (id, entry) in &self.entries {
            let definition = &entry.definition;
            for (&locale, label) in &definition.labels {
                // Many labels, such as "History", say little without their module.
                let module = self.modules.get(&entry.module_id);
                let module = module
                    .and_then(|module| module.names.get(&locale)?.first())
                    .map(|name| format!("{}: ", name.join(" ")))
                    .unwrap_or_default();
                let aliases = definition.aliases.get(&locale).into_iter().flatten();
                for name in [label]
                    .into_iter()
                    .chain(aliases)
                    .chain(&definition.description)
                {
                    keys.push((locale, id.to_string()));
                    texts.push(format!("{module}{name}"));
                }
            }
        }
        let borrowed: Vec<&str> = texts.iter().map(String::as_str).collect();
        let vectors = provider.embed(&borrowed)?;
        if vectors.len() != keys.len() {
            return Err(EmbeddingError("wrong number of vectors".to_owned()));
        }
        Ok(EmbeddingIndex {
            model_id: provider.model_id().to_owned(),
            vectors: keys
                .into_iter()
                .zip(vectors)
                .map(|((locale, id), v)| (locale, id, v))
                .collect(),
        })
    }

    /// Like [`Graph::resolve`], then asks the provider for suggestions if the
    /// words were not recognised. Semantic matches are never resolved directly,
    /// only offered as a clarification. Provider failures and an index from
    /// another model leave the lexical result unchanged.
    #[must_use]
    pub fn resolve_with_embeddings(
        &self,
        text: &str,
        context: &ContextSnapshot,
        provider: &dyn EmbeddingProvider,
        index: &EmbeddingIndex,
    ) -> Resolution {
        let lexical = self.resolve(text, context);
        let unrecognised = matches!(
            lexical,
            Resolution::NoMatch {
                reason: NoMatchReason::Unrecognised,
                ..
            }
        );
        if !unrecognised || provider.model_id() != index.model_id {
            return lexical;
        }
        let Ok(query) = provider.embed(&[text]) else {
            return lexical;
        };
        let Some(query) = query.first() else {
            return lexical;
        };
        let floor = provider.min_similarity();
        let mut scored: Vec<(f32, &Entry)> = index
            .vectors
            .iter()
            .filter(|(locale, _, _)| *locale == context.locale)
            .filter_map(|(_, id, vector)| {
                let entry = self.entries.get(id.as_str())?;
                let score = cosine(query, vector);
                (score >= floor && self.present(entry) && Self::permitted(entry, context))
                    .then_some((score, entry))
            })
            .collect();
        if scored.is_empty() {
            return lexical;
        }
        scored.sort_by(|a, b| {
            b.0.total_cmp(&a.0)
                .then_with(|| a.1.definition.id.cmp(&b.1.definition.id))
        });
        // The best of its names counts.
        let mut seen = HashSet::new();
        scored.retain(|(_, entry)| seen.insert(entry.definition.id.as_str()));
        Resolution::Clarify {
            reason: ClarifyReason::Semantic,
            candidates: scored
                .into_iter()
                .take(MAX_CANDIDATES)
                .map(|(_, e)| self.candidate(e, BTreeMap::new()))
                .collect(),
            stamp: self.stamp(context),
        }
    }

    pub(crate) fn check_stamp(
        &self,
        stamp: &Stamp,
        context: &ContextSnapshot,
    ) -> Result<(), Stale> {
        if stamp.workspace_id != context.workspace_id {
            return Err(Stale::Workspace);
        }
        if stamp.graph_revision != self.revision() {
            return Err(Stale::Graph);
        }
        if stamp.context_revision != context.revision {
            return Err(Stale::Context);
        }
        Ok(())
    }

    /// Returns the intent only if it still applies. Hosts call this right
    /// before executing, then perform their own authorization.
    pub fn check_fresh<'r>(
        &self,
        resolution: &'r Resolution,
        context: &ContextSnapshot,
    ) -> Result<&'r Intent, Stale> {
        let Resolution::Resolved { intent, stamp, .. } = resolution else {
            return Err(Stale::NotResolved);
        };
        self.check_stamp(stamp, context)?;
        if let Intent::Invoke { target_id, .. } = intent {
            // Catches a host that changed permissions without a new revision.
            let entry = self.entries.get(target_id.as_str()).ok_or(Stale::Graph)?;
            if !Self::permitted(entry, context) {
                return Err(Stale::Permission);
            }
        }
        Ok(intent)
    }
}
