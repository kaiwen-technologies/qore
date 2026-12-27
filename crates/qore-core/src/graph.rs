//! Registered definitions, live instances and the lexical index over them.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::normalize::{Locale, MAX_TOKENS, ascii_fold, noun_stems, tokenize};

pub const SCHEMA_VERSION: u32 = 1;
const MAX_DEFINITIONS_PER_MODULE: usize = 10_000;
const MAX_ID_BYTES: usize = 128;
const MAX_PHRASES: usize = 64;
const MAX_NAME_CHARS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Route,
    Action,
    Component,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    #[default]
    Low,
    Medium,
    High,
    Critical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ParamType {
    Number,
    Date,
    Enum,
    Bool,
    Entity,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnumValue {
    pub value: String,
    pub labels: BTreeMap<Locale, Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ParamSpec {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: ParamType,
    #[serde(default)]
    pub required: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<EnumValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Definition {
    pub id: String,
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent_id: Option<String>,
    pub labels: BTreeMap<Locale, String>,
    #[serde(default)]
    pub aliases: BTreeMap<Locale, Vec<String>>,
    /// Used only to build embedding text; never matched lexically.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<ParamSpec>,
    #[serde(default)]
    pub risk: Risk,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub requires_confirmation: bool,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
}

impl Definition {
    pub(crate) fn is_risky(&self) -> bool {
        self.requires_confirmation || self.risk >= Risk::High
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ModuleRegistration {
    pub schema_version: u32,
    pub module_id: String,
    /// Names a user can say to scope a command to this module.
    #[serde(default)]
    pub names: BTreeMap<Locale, Vec<String>>,
    pub definitions: Vec<Definition>,
}

/// A component that is currently on screen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Instance {
    pub instance_id: String,
    pub definition_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegisterError {
    UnsupportedSchema(u32),
    ModuleExists(String),
    UnknownModule(String),
    Invalid { id: String, reason: &'static str },
    DuplicateId(String),
    UnknownDefinition(String),
    DuplicateInstance(String),
}

impl fmt::Display for RegisterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedSchema(v) => write!(f, "unsupported schema version {v}"),
            Self::ModuleExists(id) => write!(f, "module {id} is already registered"),
            Self::UnknownModule(id) => write!(f, "module {id} is not registered"),
            Self::Invalid { id, reason } => write!(f, "{id}: {reason}"),
            Self::DuplicateId(id) => write!(f, "duplicate definition ID {id}"),
            Self::UnknownDefinition(id) => write!(f, "no mountable component {id}"),
            Self::DuplicateInstance(id) => write!(f, "instance {id} is already mounted"),
        }
    }
}

impl std::error::Error for RegisterError {}

pub(crate) struct Word {
    pub text: String,
    pub folded: Vec<char>,
    pub phrases: Vec<u32>,
}

pub(crate) struct Phrase {
    pub definition: Arc<str>,
    pub words: Vec<u32>,
    /// Position of the verb in an action phrase; it never takes noun suffixes.
    pub verb_at: Option<usize>,
}

/// Words and phrases of one locale. Words are never deleted; a word without
/// phrases is dead.
#[derive(Default)]
pub(crate) struct Lexicon {
    pub words: Vec<Word>,
    pub by_text: HashMap<String, u32>,
    pub by_stem: HashMap<String, Vec<u32>>,
    pub phrases: Vec<Option<Phrase>>,
    free: Vec<u32>,
    /// Verbs of registered action phrases, diacritic-folded, with use counts.
    pub verbs: HashMap<String, usize>,
}

impl Lexicon {
    fn word(&mut self, text: &str, locale: Locale) -> u32 {
        if let Some(&id) = self.by_text.get(text) {
            return id;
        }
        let id = self.words.len() as u32;
        self.words.push(Word {
            text: text.to_owned(),
            folded: ascii_fold(text).chars().collect(),
            phrases: Vec::new(),
        });
        self.by_text.insert(text.to_owned(), id);
        for stem in noun_stems(text, locale) {
            self.by_stem.entry(stem).or_default().push(id);
        }
        id
    }

    fn add(&mut self, definition: &Arc<str>, kind: Kind, text: &str, locale: Locale) -> u32 {
        let tokens = tokenize(text, locale);
        // Actions of one word are treated as verbs too ("Yenile").
        let verb_at = (kind != Kind::Route).then(|| match locale {
            Locale::Tr => tokens.len() - 1,
            Locale::En => 0,
        });
        if let Some(at) = verb_at {
            *self.verbs.entry(ascii_fold(&tokens[at])).or_default() += 1;
        }
        let words: Vec<u32> = tokens.iter().map(|t| self.word(t, locale)).collect();
        let id = self.free.pop().unwrap_or(self.phrases.len() as u32);
        for &word in &words {
            let phrases = &mut self.words[word as usize].phrases;
            if phrases.last() != Some(&id) {
                phrases.push(id);
            }
        }
        let phrase = Some(Phrase {
            definition: definition.clone(),
            words,
            verb_at,
        });
        match self.phrases.get_mut(id as usize) {
            Some(slot) => *slot = phrase,
            None => self.phrases.push(phrase),
        }
        id
    }

    fn remove(&mut self, ids: &HashSet<u32>) {
        let mut touched = HashSet::new();
        for &id in ids {
            let Some(phrase) = self.phrases[id as usize].take() else {
                continue;
            };
            if let Some(at) = phrase.verb_at {
                let verb = ascii_fold(&self.words[phrase.words[at] as usize].text);
                if let Some(count) = self.verbs.get_mut(&verb) {
                    *count -= 1;
                    if *count == 0 {
                        self.verbs.remove(&verb);
                    }
                }
            }
            touched.extend(phrase.words);
            self.free.push(id);
        }
        for word in touched {
            self.words[word as usize]
                .phrases
                .retain(|p| !ids.contains(p));
        }
    }
}

pub(crate) struct Entry {
    pub module_id: Arc<str>,
    pub definition: Definition,
    phrases: Vec<(Locale, u32)>,
}

pub(crate) struct Module {
    pub enabled: bool,
    pub names: BTreeMap<Locale, Vec<Vec<String>>>,
    definitions: Vec<Arc<str>>,
}

/// The registry of everything a command can target.
#[derive(Default)]
pub struct Graph {
    pub(crate) modules: BTreeMap<Arc<str>, Module>,
    pub(crate) entries: HashMap<Arc<str>, Entry>,
    pub(crate) instances: BTreeMap<String, Arc<str>>,
    lexicons: [Lexicon; 2],
    revision: u64,
}

fn valid_id(id: &str) -> bool {
    id.len() <= MAX_ID_BYTES
        && id.split('.').count() >= 2
        && id.split('.').all(|segment| {
            segment.starts_with(|c: char| c.is_ascii_lowercase())
                && segment
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        })
}

fn phrases_of(definition: &Definition) -> impl Iterator<Item = (Locale, &String)> {
    let labels = definition.labels.iter().map(|(l, text)| (*l, text));
    let aliases = definition
        .aliases
        .iter()
        .flat_map(|(l, texts)| texts.iter().map(|text| (*l, text)));
    labels.chain(aliases)
}

/// The schema's limit on anything a user can say.
fn valid_name(text: &str) -> bool {
    !text.is_empty() && text.chars().nth(MAX_NAME_CHARS).is_none()
}

fn validate(registration: &ModuleRegistration) -> Result<(), RegisterError> {
    let module_id = &registration.module_id;
    if registration.schema_version != SCHEMA_VERSION {
        return Err(RegisterError::UnsupportedSchema(
            registration.schema_version,
        ));
    }
    let invalid = |id: &str, reason| {
        Err(RegisterError::Invalid {
            id: id.to_owned(),
            reason,
        })
    };
    if !valid_id(module_id) {
        return invalid(module_id, "invalid module ID");
    }
    if registration
        .names
        .iter()
        .flat_map(|(l, names)| names.iter().map(|n| (*l, n)))
        .any(|(l, name)| !valid_name(name) || tokenize(name, l).is_empty())
    {
        return invalid(module_id, "a module name is empty or too long");
    }
    if registration.definitions.len() > MAX_DEFINITIONS_PER_MODULE {
        return invalid(module_id, "too many definitions");
    }
    let prefix = format!("{module_id}.");
    let mut ids = HashSet::new();
    for definition in &registration.definitions {
        let id = &definition.id;
        if !valid_id(id) || !id.starts_with(&prefix) {
            return invalid(id, "ID must be valid and start with the module ID");
        }
        if !ids.insert(id.as_str()) {
            return Err(RegisterError::DuplicateId(id.clone()));
        }
        if definition.risk >= Risk::High && !definition.requires_confirmation {
            return invalid(id, "high and critical risk require confirmation");
        }
        if definition.labels.is_empty() || phrases_of(definition).count() > MAX_PHRASES {
            return invalid(id, "needs a label and at most 64 labels and aliases");
        }
        if phrases_of(definition).any(|(l, text)| {
            !valid_name(text) || !(1..=MAX_TOKENS).contains(&tokenize(text, l).len())
        }) {
            return invalid(id, "a label or alias is empty or too long");
        }
        let mut names = HashSet::new();
        let mut slots = HashSet::new();
        for param in &definition.params {
            if !names.insert(param.name.as_str()) {
                return invalid(id, "duplicate parameter name");
            }
            if (param.kind == ParamType::Enum) == param.values.is_empty() {
                return invalid(id, "exactly the enum parameters take values");
            }
            if param
                .values
                .iter()
                .flat_map(|v| v.labels.values().flatten())
                .any(|label| !valid_name(label))
            {
                return invalid(id, "an enum label is empty or too long");
            }
            if (param.kind == ParamType::Entity) != param.entity_kind.is_some() {
                return invalid(id, "exactly the entity parameters take an entity kind");
            }
            // Two numbers or two dates in one command cannot be told apart.
            if param.kind != ParamType::Enum
                && !slots.insert((param.kind as u8, param.entity_kind.as_deref()))
            {
                return invalid(id, "two parameters of the same type are ambiguous");
            }
        }
    }
    for definition in &registration.definitions {
        if let Some(parent) = &definition.parent_id
            && !ids.contains(parent.as_str())
        {
            return invalid(&definition.id, "parent must be in the same module");
        }
    }
    Ok(())
}

impl Graph {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[must_use]
    pub fn definition(&self, id: &str) -> Option<&Definition> {
        self.entries.get(id).map(|e| &e.definition)
    }

    pub(crate) fn lexicon(&self, locale: Locale) -> &Lexicon {
        &self.lexicons[locale as usize]
    }

    /// True if the target can currently be resolved, before permissions.
    pub(crate) fn available(&self, entry: &Entry) -> bool {
        entry.definition.enabled
            && self
                .modules
                .get(&entry.module_id)
                .is_some_and(|m| m.enabled)
    }

    /// Registers a module completely or not at all. Returns the new revision.
    pub fn register(&mut self, registration: ModuleRegistration) -> Result<u64, RegisterError> {
        if self.modules.contains_key(registration.module_id.as_str()) {
            return Err(RegisterError::ModuleExists(registration.module_id));
        }
        self.check(&registration)?;
        Ok(self.insert(registration))
    }

    /// Replaces a registered module, or changes nothing. It stays disabled if
    /// it was, and components that still exist stay mounted.
    pub fn update(&mut self, registration: ModuleRegistration) -> Result<u64, RegisterError> {
        let Some(module) = self.modules.get(registration.module_id.as_str()) else {
            return Err(RegisterError::UnknownModule(registration.module_id));
        };
        let enabled = module.enabled;
        self.check(&registration)?;
        let module_id = registration.module_id.clone();
        let mounted = self.instances.clone();
        self.remove_module(&module_id);
        let revision = self.insert(registration);
        if let Some(module) = self.modules.get_mut(module_id.as_str()) {
            module.enabled = enabled;
        }
        self.instances = mounted;
        self.instances.retain(|_, definition| {
            (self.entries.get(definition))
                .is_some_and(|entry| entry.definition.kind == Kind::Component)
        });
        Ok(revision)
    }

    fn check(&self, registration: &ModuleRegistration) -> Result<(), RegisterError> {
        validate(registration)?;
        // Prefix ownership is not enough: module `a.b` could claim `a.b.c.d` of module `a.b.c`.
        if let Some(taken) = registration.definitions.iter().find(|d| {
            (self.entries.get(d.id.as_str()))
                .is_some_and(|entry| *entry.module_id != *registration.module_id)
        }) {
            return Err(RegisterError::DuplicateId(taken.id.clone()));
        }
        Ok(())
    }

    fn insert(&mut self, registration: ModuleRegistration) -> u64 {
        let module_id: Arc<str> = registration.module_id.as_str().into();
        let mut ids = Vec::with_capacity(registration.definitions.len());
        for definition in registration.definitions {
            let id: Arc<str> = definition.id.as_str().into();
            let phrases = phrases_of(&definition)
                .map(|(locale, text)| {
                    let lexicon = &mut self.lexicons[locale as usize];
                    (locale, lexicon.add(&id, definition.kind, text, locale))
                })
                .collect();
            ids.push(id.clone());
            let entry = Entry {
                module_id: module_id.clone(),
                definition,
                phrases,
            };
            self.entries.insert(id, entry);
        }
        let names = registration
            .names
            .into_iter()
            .map(|(l, names)| (l, names.iter().map(|n| tokenize(n, l)).collect()))
            .collect();
        let module = Module {
            enabled: true,
            names,
            definitions: ids,
        };
        self.modules.insert(module_id, module);
        self.revision += 1;
        self.revision
    }

    /// Removes a module, its definitions, index entries and instances.
    pub fn remove_module(&mut self, module_id: &str) -> bool {
        let Some(module) = self.modules.remove(module_id) else {
            return false;
        };
        let mut phrases = [HashSet::new(), HashSet::new()];
        for id in &module.definitions {
            if let Some(entry) = self.entries.remove(id) {
                for (locale, phrase) in entry.phrases {
                    phrases[locale as usize].insert(phrase);
                }
            }
        }
        for (lexicon, ids) in self.lexicons.iter_mut().zip(&phrases) {
            lexicon.remove(ids);
        }
        self.instances
            .retain(|_, definition| self.entries.contains_key(definition));
        self.revision += 1;
        true
    }

    /// A disabled module stays registered but cannot be resolved.
    pub fn set_module_enabled(&mut self, module_id: &str, enabled: bool) -> bool {
        let Some(module) = self.modules.get_mut(module_id) else {
            return false;
        };
        if module.enabled != enabled {
            module.enabled = enabled;
            self.revision += 1;
        }
        true
    }

    pub fn mount(&mut self, instance: Instance) -> Result<u64, RegisterError> {
        let definition = match self.entries.get_key_value(instance.definition_id.as_str()) {
            Some((id, entry)) if entry.definition.kind == Kind::Component => id.clone(),
            _ => return Err(RegisterError::UnknownDefinition(instance.definition_id)),
        };
        if self.instances.contains_key(&instance.instance_id) {
            return Err(RegisterError::DuplicateInstance(instance.instance_id));
        }
        self.instances.insert(instance.instance_id, definition);
        self.revision += 1;
        Ok(self.revision)
    }

    pub fn unmount(&mut self, instance_id: &str) -> bool {
        let removed = self.instances.remove(instance_id).is_some();
        self.revision += u64::from(removed);
        removed
    }
}
