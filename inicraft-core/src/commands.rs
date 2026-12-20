//! Command handlers for callers that supply input and write the returned output.

use std::fmt::Display;

use crate::{DuplicatePolicy, Value, bridge, parse, parse_with_policy, render::render_ini};

/// The status and streams to return to the command caller.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CommandOutput {
    /// The process exit code.
    pub exit_code: u8,
    /// The text to write to standard output.
    pub stdout: String,
    /// The text to write to standard error.
    pub stderr: String,
}

impl CommandOutput {
    fn success(stdout: String) -> Self {
        Self {
            exit_code: 0,
            stdout,
            stderr: String::new(),
        }
    }

    fn error(error: impl Display) -> Self {
        Self {
            exit_code: 2,
            stdout: String::new(),
            stderr: format!("{error}\n"),
        }
    }
}

/// Flags for serializing INI as JSON.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ToJsonOptions {
    /// Coerce unquoted booleans and signed 64-bit decimal integers.
    pub typed: bool,
    /// Indent JSON objects with two spaces per level.
    pub pretty: bool,
}

/// Parse INI and return deterministic JSON followed by a newline.
///
/// Parse and conversion errors return status 2 and a diagnostic on stderr.
///
/// ```
/// use inicraft_core::commands::{ToJsonOptions, to_json};
/// let output = to_json("answer=42", ToJsonOptions::default());
/// assert_eq!(output.stdout, "{\"answer\":\"42\"}\n");
/// ```
pub fn to_json(input: &str, options: ToJsonOptions) -> CommandOutput {
    to_json_with_policy(input, options, DuplicatePolicy::default())
}

/// Parse INI with the given duplicate-key policy and return JSON followed by a newline.
///
/// Parse and conversion errors return status 2 with empty stdout and a diagnostic on stderr.
pub fn to_json_with_policy(
    input: &str,
    options: ToJsonOptions,
    policy: DuplicatePolicy,
) -> CommandOutput {
    let document = match parse_with_policy(input, policy) {
        Ok(document) => document,
        Err(error) => return CommandOutput::error(error),
    };
    match bridge::to_json(document, options.typed, options.pretty) {
        Ok(json) => CommandOutput::success(json),
        Err(error) => CommandOutput::error(error),
    }
}

/// Convert a JSON object to canonical INI, omitting null leaves.
///
/// Parse and conversion errors return status 2 and a diagnostic on stderr.
///
/// ```
/// use inicraft_core::commands::from_json;
/// assert_eq!(from_json(r#"{"answer":42}"#).stdout, "answer = 42\n");
/// ```
pub fn from_json(input: &str) -> CommandOutput {
    match bridge::from_json(input) {
        Ok(document) => CommandOutput::success(render_ini(&document)),
        Err(error) => CommandOutput::error(error),
    }
}

/// A key in the global table, a section, or a subsection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyPath<'a> {
    /// A global key.
    Global(&'a str),
    /// A section name and key.
    Section(&'a str, &'a str),
    /// A section name, subsection label, and key.
    Subsection(&'a str, &'a str, &'a str),
}

impl<'a> KeyPath<'a> {
    /// Parse one to three nonempty, dot-separated components.
    pub fn parse(path: &'a str) -> Option<Self> {
        let mut components = path.split('.');
        match (
            components.next()?,
            components.next(),
            components.next(),
            components.next(),
        ) {
            ("", _, _, _) | (_, Some(""), _, _) | (_, _, Some(""), _) => None,
            (key, None, None, None) => Some(Self::Global(key)),
            (section, Some(key), None, None) => Some(Self::Section(section, key)),
            (section, Some(subsection), Some(key), None) => {
                Some(Self::Subsection(section, subsection, key))
            }
            _ => None,
        }
    }
}

/// Look up a parsed INI value and append a newline to its text.
///
/// Missing keys return status 1 with empty streams. Parse errors return
/// status 2 and a diagnostic on stderr.
pub fn get(input: &str, path: KeyPath<'_>) -> CommandOutput {
    let document = match parse(input) {
        Ok(document) => document,
        Err(error) => return CommandOutput::error(error),
    };

    let value = match path {
        KeyPath::Global(key) => document.global.get(key),
        KeyPath::Section(section, key) => document
            .sections
            .get(section)
            .and_then(|section| section.values.get(key)),
        KeyPath::Subsection(section, label, key) => document
            .sections
            .get(section)
            .and_then(|section| section.subsections.get(label))
            .and_then(|table| table.get(key)),
    };
    match value {
        Some(Value::Quoted(text) | Value::Unquoted(text)) => {
            CommandOutput::success(format!("{text}\n"))
        }
        None => CommandOutput {
            exit_code: 1,
            ..CommandOutput::success(String::new())
        },
    }
}

/// Whether to emit canonical INI or only check its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormatMode {
    /// Write the canonical form to stdout.
    Write,
    /// Return status 0 for identical bytes or 1 for different bytes.
    Check,
}

/// Format INI canonically or check that the original bytes match.
///
/// A check on valid input leaves both streams empty. Parse errors return
/// status 2 and a diagnostic on stderr.
///
/// ```
/// use inicraft_core::commands::{FormatMode, fmt};
/// let output = fmt("answer=42", FormatMode::Check);
/// assert_eq!(output.exit_code, 1);
/// assert!(output.stdout.is_empty() && output.stderr.is_empty());
/// ```
pub fn fmt(input: &str, mode: FormatMode) -> CommandOutput {
    let document = match parse(input) {
        Ok(document) => document,
        Err(error) => return CommandOutput::error(error),
    };
    let canonical = render_ini(&document);
    match mode {
        FormatMode::Write => CommandOutput::success(canonical),
        FormatMode::Check => CommandOutput {
            exit_code: u8::from(input != canonical),
            ..CommandOutput::success(String::new())
        },
    }
}
