//! A host that is not Qne: a small recipe app. It shows the host's side of the
//! contract: supply the context, recheck freshness, confirm, then execute
//! (here: print).
//!
//! `cargo run -p cli-host -- en open recipes`, or no command for a REPL.

use std::error::Error;
use std::io::{BufRead, Write};

use qore_core::{Choice, Confirmation, ContextSnapshot, Graph, Item, Locale, Resolution};

fn demo() -> Result<(Graph, ContextSnapshot), Box<dyn Error>> {
    // The shared contract fixture doubles as the demo app.
    let modules: Vec<qore_core::ModuleRegistration> = serde_json::from_str(include_str!(
        "../../../packages/contracts/fixtures/registration.valid.json"
    ))?;
    let mut graph = Graph::new();
    for module in modules {
        graph.register(module)?;
    }
    let mut context = ContextSnapshot::new("kitchen", Locale::En);
    context.permissions.insert("recipes.write".to_owned());
    context.items.push(Item {
        kind: "recipe".to_owned(),
        id: "r1".to_owned(),
        label: "lentil soup".to_owned(),
    });
    Ok((graph, context))
}

/// The number of a candidate answers the previous clarification.
fn resolve(
    graph: &Graph,
    context: &ContextSnapshot,
    text: &str,
    before: Option<&Resolution>,
) -> Result<Resolution, Box<dyn Error>> {
    if let Some(asked @ Resolution::Clarify { candidates, .. }) = before
        && let Ok(number) = text.parse::<usize>()
        && let Some(candidate) = candidates.get(number.wrapping_sub(1))
    {
        let choice = Choice {
            target_id: candidate.target_id.clone(),
            params: std::collections::BTreeMap::new(),
            instance_id: None,
        };
        return Ok(graph.choose(asked, &choice, context)?);
    }
    Ok(graph.resolve(text, context))
}

fn handle(
    graph: &Graph,
    context: &ContextSnapshot,
    text: &str,
    before: Option<&Resolution>,
) -> Result<Resolution, Box<dyn Error>> {
    let resolution = resolve(graph, context, text, before)?;
    println!("{}", serde_json::to_string_pretty(&resolution)?);
    if let Resolution::Resolved { confirmation, .. } = &resolution {
        let intent = graph.check_fresh(&resolution, context)?;
        match confirmation {
            Confirmation::Required => println!("host: would ask you to confirm {intent:?}"),
            Confirmation::None => println!("host: would run {intent:?}"),
        }
    }
    Ok(resolution)
}

fn main() -> Result<(), Box<dyn Error>> {
    let (graph, mut context) = demo()?;
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|a| a == "tr") {
        context.locale = Locale::Tr;
    }
    if arguments.first().is_some_and(|a| a == "tr" || a == "en") {
        arguments.remove(0);
    }
    if !arguments.is_empty() {
        handle(&graph, &context, &arguments.join(" "), None)?;
        return Ok(());
    }
    println!(
        "Type a command, or the number of a candidate; `tr` or `en` switches language; Ctrl-D or Ctrl-Z quits."
    );
    let mut before = None;
    let mut lines = std::io::stdin().lock().lines();
    loop {
        print!("> ");
        std::io::stdout().flush()?;
        let Some(line) = lines.next() else {
            return Ok(());
        };
        match line?.trim() {
            "tr" => context.locale = Locale::Tr,
            "en" => context.locale = Locale::En,
            text => match handle(&graph, &context, text, before.as_ref()) {
                Ok(resolution) => before = Some(resolution),
                Err(error) => println!("host: {error}"),
            },
        }
    }
}
