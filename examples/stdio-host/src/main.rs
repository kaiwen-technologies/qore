//! The engine behind a pipe: one JSON request per line in, one answer per line
//! out. The tests of `packages/sdk` use it, and it shows how a host puts its
//! own transport between the SDK and the engine.
//!
//! `{"id":1,"method":"resolve","text":"open notes","context":{...}}` gives
//! `{"id":1,"ok":{...}}` or `{"id":1,"error":"..."}`.

use std::io::{BufRead, Read, Write};

use qore_core::{Choice, ContextSnapshot, Graph, Instance, ModuleRegistration, Resolution};
use serde::Deserialize;
use serde_json::{Value, json};

/// Longer than any registration that makes sense.
const MAX_LINE: u64 = 4 << 20;

#[derive(Deserialize)]
struct Request {
    id: u64,
    #[serde(flatten)]
    call: Call,
}

#[derive(Deserialize)]
#[serde(
    tag = "method",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Call {
    Register {
        registration: ModuleRegistration,
    },
    Update {
        registration: ModuleRegistration,
    },
    RemoveModule {
        module_id: String,
    },
    SetModuleEnabled {
        module_id: String,
        enabled: bool,
    },
    Mount {
        instance: Instance,
    },
    Unmount {
        instance_id: String,
    },
    Resolve {
        text: String,
        context: ContextSnapshot,
    },
    Choose {
        clarification: Resolution,
        choice: Choice,
        context: ContextSnapshot,
    },
    Check {
        resolution: Resolution,
        context: ContextSnapshot,
    },
}

fn answer(graph: &mut Graph, call: Call) -> Result<Value, String> {
    let known = |found: bool, what: &str| match found {
        true => Ok(Value::Null),
        false => Err(format!("{what} is not registered")),
    };
    let changed = |result: Result<u64, qore_core::RegisterError>| match result {
        Ok(_) => Ok(Value::Null),
        Err(error) => Err(error.to_string()),
    };
    match call {
        Call::Register { registration } => changed(graph.register(registration)),
        Call::Update { registration } => changed(graph.update(registration)),
        Call::RemoveModule { module_id } => known(graph.remove_module(&module_id), &module_id),
        Call::SetModuleEnabled { module_id, enabled } => {
            known(graph.set_module_enabled(&module_id, enabled), &module_id)
        }
        Call::Mount { instance } => changed(graph.mount(instance)),
        Call::Unmount { instance_id } => known(graph.unmount(&instance_id), &instance_id),
        Call::Resolve { text, context } => Ok(json!(graph.resolve(&text, &context))),
        Call::Choose {
            clarification,
            choice,
            context,
        } => Ok(match graph.choose(&clarification, &choice, &context) {
            Ok(resolution) => json!(resolution),
            Err(error) => json!(error),
        }),
        // `null` when it still applies.
        Call::Check {
            resolution,
            context,
        } => Ok(json!(graph.check_fresh(&resolution, &context).err())),
    }
}

fn main() -> std::io::Result<()> {
    let mut graph = Graph::new();
    let (mut input, mut output) = (std::io::stdin().lock(), std::io::stdout().lock());
    loop {
        let mut line = String::new();
        if input.by_ref().take(MAX_LINE).read_line(&mut line)? == 0 {
            return Ok(());
        }
        let reply = match serde_json::from_str::<Request>(&line) {
            Ok(Request { id, call }) => match answer(&mut graph, call) {
                Ok(ok) => json!({"id": id, "ok": ok}),
                Err(error) => json!({"id": id, "error": error}),
            },
            // Without an ID nobody could be waiting for this answer.
            Err(error) => {
                let id = serde_json::from_str::<Value>(&line)
                    .ok()
                    .and_then(|request| request["id"].as_u64());
                json!({"id": id, "error": error.to_string()})
            }
        };
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
}
