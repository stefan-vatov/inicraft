//! Parse, format, and convert scoped INI data using the Rust standard library.

mod bridge;
pub mod commands;
#[cfg(test)]
mod conversion_tests;
mod json;
mod parser;
mod render;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, btree_map::Entry};
use std::fmt;

pub use parser::parse_unresolved;
use parser::{LocatedAssignment, LocatedBlock, parse_located};

/// An assignment table for one scope.
pub type Table = BTreeMap<String, Value>;

/// An INI document after resolving repeated assignments.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Document {
    /// Assignments before the first header.
    pub global: Table,
    /// Named sections, including sections introduced by a subsection header.
    pub sections: BTreeMap<String, Section>,
}

/// A section's own keys and its named subsection tables.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Section {
    /// Assignments directly under the section header.
    pub values: Table,
    /// Subsection tables keyed by their decoded labels.
    pub subsections: BTreeMap<String, Table>,
}

/// A value with its original quoting style.
#[derive(Debug, PartialEq, Eq)]
pub enum Value {
    /// An unquoted value with any continuations joined.
    Unquoted(String),
    /// A double-quoted value with escape sequences decoded.
    Quoted(String),
}

/// The scope opened by an INI header or by the start of the document.
#[derive(Debug, PartialEq, Eq)]
pub enum Scope {
    /// The implicit scope before the first header.
    Global,
    /// A named section.
    Section(String),
    /// A section name and a decoded subsection label.
    Subsection(String, String),
}

/// A run of assignments under the same header, in source order.
#[derive(Debug, PartialEq, Eq)]
pub struct Block {
    /// Where the assignments belong.
    pub scope: Scope,
    /// Assignments in source order, including repeats.
    pub assignments: Vec<Assignment>,
}

/// A key and value before duplicate resolution.
#[derive(Debug, PartialEq, Eq)]
pub struct Assignment {
    /// The trimmed key.
    pub key: String,
    /// The parsed value.
    pub value: Value,
}

/// How to resolve repeated keys within a scope.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DuplicatePolicy {
    /// Keep the last assignment, including its quoting style.
    #[default]
    LastWins,
    /// Reject a second assignment to the same key within a scope.
    Reject,
}

/// A parse error and its physical source location.
#[derive(Debug, PartialEq, Eq)]
pub struct ParseError {
    /// The 1-based line number.
    pub line: usize,
    /// The 1-based column, counted in Unicode characters.
    pub column: usize,
    /// The error at this location.
    pub kind: ParseErrorKind,
}

/// The error reported by the INI parser.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The header has an empty section name.
    EmptySectionName,
    /// The header is missing a closing bracket or subsection quote.
    UnclosedHeader,
    /// There is no whitespace between the section and subsection names.
    MissingSubsectionSeparator,
    /// The assignment is missing an `=` or `:` delimiter.
    MissingDelimiter,
    /// The assignment key is empty.
    EmptyKey,
    /// The quoted value is missing its closing quote.
    UnterminatedQuotedValue,
    /// Extra text follows a header or quoted value.
    UnexpectedTrailingText,
    /// An assignment repeats a key in the same scope.
    DuplicateKey {
        /// The scope containing both assignments.
        scope: Scope,
        /// The repeated key.
        key: String,
    },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ParseErrorKind::EmptySectionName => f.write_str("empty section name"),
            ParseErrorKind::UnclosedHeader => f.write_str("unclosed header"),
            ParseErrorKind::MissingSubsectionSeparator => {
                f.write_str("subsection label requires whitespace")
            }
            ParseErrorKind::MissingDelimiter => f.write_str("missing assignment delimiter"),
            ParseErrorKind::EmptyKey => f.write_str("empty assignment key"),
            ParseErrorKind::UnterminatedQuotedValue => f.write_str("unterminated quoted value"),
            ParseErrorKind::UnexpectedTrailingText => f.write_str("unexpected trailing text"),
            ParseErrorKind::DuplicateKey { scope, key } => {
                write!(f, "duplicate key {key:?} in ")?;
                match scope {
                    Scope::Global => f.write_str("global scope"),
                    Scope::Section(name) => write!(f, "section {name:?}"),
                    Scope::Subsection(name, label) => {
                        write!(f, "subsection {label:?} of section {name:?}")
                    }
                }
            }
        }?;
        write!(f, " at line {}, column {}", self.line, self.column)
    }
}

impl std::error::Error for ParseError {}

/// Parse an INI document using [`DuplicatePolicy::LastWins`].
///
/// ```
/// use inicraft_core::{Value, parse};
///
/// let document = parse("active = true\n[profile]\nname = \"Local\"")?;
/// assert_eq!(document.global["active"], Value::Unquoted("true".into()));
/// assert_eq!(document.sections["profile"].values["name"], Value::Quoted("Local".into()));
/// # Ok::<(), inicraft_core::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] if the input contains invalid INI syntax.
pub fn parse(input: &str) -> Result<Document, ParseError> {
    parse_with_policy(input, DuplicatePolicy::default())
}

/// Parse an INI document and resolve repeated assignments with the given policy.
///
/// # Errors
///
/// Returns a [`ParseError`] if the input contains invalid INI syntax or if
/// [`DuplicatePolicy::Reject`] encounters a repeated key in one scope.
pub fn parse_with_policy(input: &str, policy: DuplicatePolicy) -> Result<Document, ParseError> {
    let blocks = parse_located(input)?;
    let mut document = Document::default();

    for LocatedBlock { scope, assignments } in blocks {
        let table = match &scope {
            Scope::Global => &mut document.global,
            Scope::Section(name) => &mut document.sections.entry(name.clone()).or_default().values,
            Scope::Subsection(name, label) => document
                .sections
                .entry(name.clone())
                .or_default()
                .subsections
                .entry(label.clone())
                .or_default(),
        };
        for LocatedAssignment {
            assignment: Assignment { key, value },
            line,
            column,
        } in assignments
        {
            match table.entry(key) {
                Entry::Vacant(entry) => {
                    entry.insert(value);
                }
                Entry::Occupied(mut entry) => match policy {
                    DuplicatePolicy::LastWins => {
                        entry.insert(value);
                    }
                    DuplicatePolicy::Reject => {
                        return Err(ParseError {
                            line,
                            column,
                            kind: ParseErrorKind::DuplicateKey {
                                scope,
                                key: entry.key().clone(),
                            },
                        });
                    }
                },
            }
        }
    }

    Ok(document)
}
