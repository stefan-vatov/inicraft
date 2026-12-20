# IniCraft JSON & Canonical Formatter Specification

## INI to JSON Serialization
- Top-level keys emit as string (or typed) fields on the root JSON object.
- `[section]` emits as a nested JSON object under `"section"`.
- `[section "sub"]` emits as a nested JSON object `{"section": {"sub": {...}}}`.
- **Strict String Mode (default)**: All values serialize as JSON strings so `"0123"` and `"true"` are preserved verbatim.
- **Typed Coercion Mode (`--typed`)**: Unquoted `true`/`false` emit JSON booleans, base-10 signed 64-bit integers emit JSON numbers, and quoted values ALWAYS remain JSON strings.
- **Deterministic Ordering**: Object keys are emitted in deterministic lexicographical order (using `BTreeMap`) with valid RFC 8259 string escaping.

## JSON to Canonical INI
- Accepts a JSON object whose leaves are strings, numbers, booleans, or null (omitted or rejected cleanly with descriptive error for unsupported arrays/deep nesting > 2 levels).
- Emits global keys first (sorted), then `[section]` blocks (sorted), then `[section "subsection"]` blocks (sorted), with keys sorted alphabetically inside each block.
- Values containing leading/trailing spaces, `#`, `;`, `"`, `\`, or newlines MUST be double-quoted with proper escapes so `to-json` -> `from-json` -> `to-json` round-trips losslessly.
