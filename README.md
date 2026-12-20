# inicraft

Zero-dependency Rust library (`inicraft-core`) and CLI (`inicraft`) for parsing, canonically formatting, querying, and converting scoped INI files to and from JSON.

## Features

- **Zero runtime dependencies** — both `inicraft-core` and `inicraft-cli` rely exclusively on the Rust standard library.
- **Scoped INI support** — handles global keys, `[section]` headers, and `[section "subsection"]` scopes with deterministic ordering.
- **Duplicate key policies** — last-wins by default, or strict rejection via `--strict-duplicates` / `DuplicatePolicy::Reject`.
- **Bidirectional JSON bridge** — `to-json` (optional `--typed` and `--pretty`) and `from-json` with explicit diagnostics on unsupported nesting.
- **Canonical formatting & lookup** — `fmt` (`--check` for CI) and dotted-path `get`, reading from files or stdin (`-`).

## Installation

```sh
cargo install --path inicraft-cli
```

## CLI Usage

```sh
# Convert INI to pretty, typed JSON (rejecting duplicate keys)
inicraft to-json --typed --pretty --strict-duplicates config.ini

# Convert JSON back to canonical INI
inicraft from-json config.json

# Query a key by dotted path (global, section.key, or section.subsection.key)
inicraft get server.port config.ini

# Format an INI file canonically, or check formatting in CI
inicraft fmt config.ini
inicraft fmt --check config.ini
```

## Library Usage

```rust
use inicraft_core::{DuplicatePolicy, parse_with_policy};

let doc = parse_with_policy("[server]\nport = 8080\n", DuplicatePolicy::Reject).unwrap();
assert!(doc.sections.contains_key("server"));
```

## Specifications

Design specifications live in [`docs/`](docs/):
- [`docs/parser-spec.md`](docs/parser-spec.md)
- [`docs/json-bridge.md`](docs/json-bridge.md)
- [`docs/cli-contract.md`](docs/cli-contract.md)

## Development

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## License

MIT — see [LICENSE](LICENSE).
