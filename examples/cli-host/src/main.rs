//! A host that is not Qne: a small recipe app. It shows the host's side of the
//! contract: supply the context, recheck freshness, confirm, then execute
//! (here: print).
//!
//! `cargo run -p cli-host -- en open recipes`, or no command for a REPL.

use std::error::Error;
use std::io::{BufRead, Write};

use qore_core::{Confirmation, ContextSnapshot, Graph, Item, Locale, Resolution};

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

fn handle(graph: &Graph, context: &ContextSnapshot, text: &str) -> Result<(), Box<dyn Error>> {
    let resolution = graph.resolve(text, context);
    println!("{}", serde_json::to_string_pretty(&resolution)?);
    if let Resolution::Resolved { confirmation, .. } = &resolution {
        let intent = graph.check_fresh(&resolution, context)?;
        match confirmation {
            Confirmation::Required => println!("host: would ask you to confirm {intent:?}"),
            Confirmation::None => println!("host: would run {intent:?}"),
        }
    }
    Ok(())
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
        return handle(&graph, &context, &arguments.join(" "));
    }
    println!("Type a command; `tr` or `en` switches language; Ctrl-D or Ctrl-Z quits.");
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
            text => handle(&graph, &context, text)?,
        }
    }
}
