//! Turning the user's answer to a clarification into an intent.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::graph::{ParamSpec, ParamType};
use crate::{
    ContextSnapshot, Graph, MatchTier, ParamValue, Resolution, SCHEMA_VERSION, Stale, grammar,
};

/// What the user picked from a [`Resolution::Clarify`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Choice {
    pub target_id: String,
    /// Added to what the command said, or instead of it.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, ParamValue>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance_id: Option<String>,
}

/// Serialized as `{"code": "missing", "detail": ["minutes"]}`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "camelCase")]
pub enum ChoiceError {
    /// The clarification is out of date; the command has to be resolved again.
    Stale(Stale),
    /// Not a clarification, or it does not contain this target.
    NotOffered,
    /// Required parameters that neither the command nor the choice gives.
    Missing(Vec<String>),
    /// An unknown parameter, or a value that it does not allow.
    Invalid(String),
    /// Several instances are mounted, or not the one that was chosen.
    Instance,
}

impl fmt::Display for ChoiceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale(stale) => stale.fmt(f),
            Self::NotOffered => f.write_str("the target was not offered"),
            Self::Missing(names) => write!(f, "missing parameters: {}", names.join(", ")),
            Self::Invalid(name) => write!(f, "invalid parameter {name}"),
            Self::Instance => f.write_str("choose a mounted instance"),
        }
    }
}

impl std::error::Error for ChoiceError {}

fn allows(spec: &ParamSpec, value: &ParamValue, context: &ContextSnapshot) -> bool {
    match (spec.kind, value) {
        (ParamType::Number, ParamValue::Number(n)) => {
            n.is_finite()
                && spec.min.is_none_or(|min| *n >= min)
                && spec.max.is_none_or(|max| *n <= max)
        }
        (ParamType::Date, ParamValue::Date(date)) => grammar::is_iso_date(date),
        (ParamType::Bool, ParamValue::Bool(_)) => true,
        (ParamType::Enum, ParamValue::Enum(value)) => spec.values.iter().any(|v| v.value == *value),
        (ParamType::Entity, ParamValue::Entity(id)) => {
            let wanted =
                |kind: &str, other: &str| spec.entity_kind.as_deref() == Some(kind) && other == id;
            context
                .items
                .iter()
                .any(|item| wanted(&item.kind, &item.id))
                || context
                    .selection
                    .iter()
                    .any(|item| wanted(&item.kind, &item.id))
        }
        _ => false,
    }
}

impl Graph {
    /// Resolves a clarification with what the user picked. Everything is
    /// checked as if it had been said: freshness, permission, types and limits.
    ///
    /// Picking is not confirming: the result of a risky target still says that
    /// confirmation is required.
    pub fn choose(
        &self,
        clarification: &Resolution,
        choice: &Choice,
        context: &ContextSnapshot,
    ) -> Result<Resolution, ChoiceError> {
        let Resolution::Clarify {
            candidates, stamp, ..
        } = clarification
        else {
            return Err(ChoiceError::NotOffered);
        };
        if context.schema_version != SCHEMA_VERSION {
            return Err(ChoiceError::Stale(Stale::Context));
        }
        self.check_stamp(stamp, context)
            .map_err(ChoiceError::Stale)?;
        let candidate = candidates
            .iter()
            .find(|c| c.target_id == choice.target_id)
            .ok_or(ChoiceError::NotOffered)?;
        let entry = (self.entries.get(choice.target_id.as_str()))
            .filter(|entry| self.present(entry))
            .ok_or(ChoiceError::Stale(Stale::Graph))?;
        // Catches a host that changed permissions without a new revision.
        if !Self::permitted(entry, context) {
            return Err(ChoiceError::Stale(Stale::Permission));
        }

        let mut params = candidate.params.clone();
        params.extend(choice.params.clone());
        let specs = &entry.definition.params;
        for (name, value) in &params {
            let spec = specs.iter().find(|spec| spec.name == *name);
            if !spec.is_some_and(|spec| allows(spec, value, context)) {
                return Err(ChoiceError::Invalid(name.clone()));
            }
        }
        let missing: Vec<_> = specs
            .iter()
            .filter(|spec| spec.required && !params.contains_key(&spec.name))
            .map(|spec| spec.name.clone())
            .collect();
        if !missing.is_empty() {
            return Err(ChoiceError::Missing(missing));
        }

        let mounted = self.mounted(entry);
        let instance = match (&choice.instance_id, mounted.as_slice()) {
            (Some(id), _) if mounted.contains(&id) => Some(id.clone()),
            (None, []) => None,
            (None, [only]) => Some((*only).clone()),
            _ => return Err(ChoiceError::Instance),
        };
        Ok(Self::resolved(
            entry,
            params,
            instance,
            MatchTier::Chosen,
            stamp.clone(),
        ))
    }
}
