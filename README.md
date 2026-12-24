# Qore

A lightweight, framework-agnostic semantic UI engine for intent resolution and typed actions. Turkish and English, local, no model required.

**Status: pre-alpha engineering.** Nothing here is released.

```
cargo run -p cli-host -- en delete lentil soup recipe
cargo run -p cli-host -- tr tarifler aç
cargo test --workspace --locked
cargo run -p qore-core --example eval
cargo run --release -p qore-core --example bench
```

## Host contract

1. Register each module's definitions with `Graph::register` (all or nothing); `set_module_enabled`, `remove_module`, `mount`, `unmount`.
2. Pass a `ContextSnapshot` to `Graph::resolve`; increment its `revision` on every change.
3. Before executing, call `Graph::check_fresh`, authorize, and if `confirmation` is `required`, confirm the exact target and parameters with the user.

See [ARCHITECTURE.md](ARCHITECTURE.md) and the [WP-00 report](docs/reports/wp-00-resolver.md) for limits.
