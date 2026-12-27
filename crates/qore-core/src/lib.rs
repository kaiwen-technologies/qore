//! Qore: local, model-free intent resolution.
//!
//! Text in, typed intent out. Qore never executes anything and never grants
//! permission: the host rechecks a [`Resolution`] with [`Graph::check_fresh`]
//! and authorizes it before acting.
//!
//! ```
//! use qore_core::{ContextSnapshot, Graph, Locale, ModuleRegistration, Resolution};
//!
//! let registration: ModuleRegistration = serde_json::from_str(
//!     r#"{"schemaVersion":1,"moduleId":"demo.app","definitions":[
//!         {"id":"demo.app.themes","kind":"route","labels":{"en":"Themes"}}]}"#,
//! )?;
//! let mut graph = Graph::new();
//! graph.register(registration)?;
//! let context = ContextSnapshot::new("main", Locale::En);
//! assert!(matches!(graph.resolve("open themes", &context), Resolution::Resolved { .. }));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod choose;
mod context;
mod grammar;
mod graph;
mod normalize;
mod resolve;

pub use choose::{Choice, ChoiceError};
pub use context::{ContextSnapshot, Item, ItemRef};
pub use graph::{
    Definition, EnumValue, Graph, Instance, Kind, ModuleRegistration, ParamSpec, ParamType,
    RegisterError, Risk, SCHEMA_VERSION,
};
pub use normalize::{Locale, MAX_INPUT_CHARS, MAX_TOKENS};
pub use resolve::{
    Candidate, ClarifyReason, Confirmation, EmbeddingError, EmbeddingIndex, EmbeddingProvider,
    Intent, MatchTier, NavigationCommand, NoMatchReason, ParamValue, Resolution, Stale, Stamp,
};
