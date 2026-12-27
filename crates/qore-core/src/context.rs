//! The immutable snapshot a host passes with every command.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{Locale, SCHEMA_VERSION};

/// An entity the host currently shows; the only source of entity parameters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Item {
    pub kind: String,
    pub id: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ItemRef {
    pub kind: String,
    pub id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ContextSnapshot {
    pub schema_version: u32,
    pub workspace_id: String,
    pub locale: Locale,
    /// Definition ID of the active route.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<String>,
    /// Definition ID of the open modal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modal: Option<String>,
    /// Instance ID holding focus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<String>,
    #[serde(default)]
    pub selection: Vec<ItemRef>,
    #[serde(default)]
    pub items: Vec<Item>,
    #[serde(default)]
    pub permissions: BTreeSet<String>,
    /// Local date as `YYYY-MM-DD`; "today" and "tomorrow" are relative to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub today: Option<String>,
    /// Incremented by the host whenever anything above changes.
    pub revision: u64,
}

impl ContextSnapshot {
    #[must_use]
    pub fn new(workspace_id: impl Into<String>, locale: Locale) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            workspace_id: workspace_id.into(),
            locale,
            route: None,
            modal: None,
            focus: None,
            selection: Vec::new(),
            items: Vec::new(),
            permissions: BTreeSet::new(),
            today: None,
            revision: 0,
        }
    }
}
