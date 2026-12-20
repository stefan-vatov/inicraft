# IniCraft Parser & AST Specification

IniCraft is a zero-dependency Rust library (`inicraft-core`) and CLI (`inicraft`) for parsing, formatting, querying, and converting INI / `.gitconfig`-style configuration files.

## Syntax & Grammar
- **Comments**: Lines whose first non-whitespace character is `#` or `;` are comments. Inline `#` or `;` comments are stripped outside double-quoted values.
- **Sections**: `[name]` opens a section. `[name "subsection"]` opens a named subsection with escaped `\"` and `\\` supported inside the subsection label. Empty section names `[]` or unclosed brackets `[foo` MUST return a structured parse error with 1-based line and column numbers.
- **Keys & Values**: `key = value` (or `key: value` when `:` appears before `=`) binds a trimmed key to its value. Keys appearing before any section belong to the implicit global (root) table.
- **Quoted Values**: Values wrapped in `"..."` preserve leading/trailing whitespace and support escape sequences `\n`, `\r`, `\t`, `\"`, `\\`. Unterminated quoted values MUST return a parse error with line and column.
- **Multiline Continuations**: An unquoted value ending in a trailing `\` joins with the next line (stripping the newline and leading indentation on the continuation line).
- **Duplicate Keys**: Default mode (`DuplicatePolicy::LastWins`) overwrites earlier values in the same section; strict mode (`DuplicatePolicy::Reject`) returns an error naming the duplicate section and key.
- **Zero External Dependencies**: `inicraft-core` MUST compile with zero external crate dependencies (Rust `std` only).
