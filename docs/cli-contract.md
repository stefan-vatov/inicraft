# IniCraft CLI Contract

Binary name: `inicraft` (workspace crate `inicraft-cli` depending on `inicraft-core`).

## Subcommands
- `inicraft to-json [FILE|-] [--typed] [--pretty] [--strict-duplicates]`: Parse INI from file or stdin (`-` or omitted) and print JSON to stdout.
- `inicraft from-json [FILE|-]`: Parse JSON object from file or stdin and print canonical INI to stdout.
- `inicraft get <PATH> [FILE|-]`: Look up a key by `key`, `section.key`, or `section.subsection.key` and print the raw value followed by a newline. Exit `1` if missing.
- `inicraft fmt [FILE|-] [--check]`: Format INI canonically (sorted sections/keys, consistent `key = value` spacing). With `--check`, print nothing and exit `0` if already canonical or `1` if formatting differs.

## Exit Codes & Stdout Discipline
- `0`: Success.
- `1`: Key not found (`get`) or formatting mismatch (`fmt --check`).
- `2`: Invalid CLI arguments, unreadable file, or parse/conversion error (diagnostic written to stderr).
- Stdout MUST remain completely empty on any exit code `2` failure.
