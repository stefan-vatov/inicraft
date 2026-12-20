use std::{iter::Enumerate, str::Lines};

use crate::{Assignment, Block, ParseError, ParseErrorKind, Scope, Value};

/// Parse INI blocks in source order, retaining every assignment.
///
/// The first block is always global. Each header then starts a separate block,
/// even when it reopens an earlier scope or has no assignments.
///
/// ```
/// use inicraft_core::parse_unresolved;
///
/// let blocks = parse_unresolved("key = first\nkey = second")?;
/// assert_eq!(blocks[0].assignments.len(), 2);
/// # Ok::<(), inicraft_core::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] if the input contains invalid INI syntax. Header
/// errors point to the opening bracket. Unterminated value errors point to the
/// opening quote.
pub fn parse_unresolved(input: &str) -> Result<Vec<Block>, ParseError> {
    Ok(parse_located(input)?
        .into_iter()
        .map(|block| Block {
            scope: block.scope,
            assignments: block
                .assignments
                .into_iter()
                .map(|located| located.assignment)
                .collect(),
        })
        .collect())
}

pub(super) struct LocatedBlock {
    pub(super) scope: Scope,
    pub(super) assignments: Vec<LocatedAssignment>,
}

pub(super) struct LocatedAssignment {
    pub(super) assignment: Assignment,
    pub(super) line: usize,
    pub(super) column: usize,
}

pub(super) fn parse_located(input: &str) -> Result<Vec<LocatedBlock>, ParseError> {
    let mut lines = input.lines().enumerate();
    let mut blocks = Vec::new();
    let mut current = LocatedBlock {
        scope: Scope::Global,
        assignments: Vec::new(),
    };

    while let Some((index, line)) = lines.next() {
        let text = line.trim_start();
        if is_line_end(text) {
            continue;
        }
        let line_number = index + 1;
        if let Some(header) = text.strip_prefix('[') {
            let scope = parse_header(header).map_err(|kind| at(line_number, line, text, kind))?;
            blocks.push(current);
            current = LocatedBlock {
                scope,
                assignments: Vec::new(),
            };
        } else {
            current.assignments.push(LocatedAssignment {
                assignment: parse_assignment(line_number, line, text, &mut lines)?,
                line: line_number,
                column: column(line, text),
            });
        }
    }
    blocks.push(current);
    Ok(blocks)
}

fn parse_header(header: &str) -> Result<Scope, ParseErrorKind> {
    let name_end = header
        .find(['"', ']', '#', ';'])
        .ok_or(ParseErrorKind::UnclosedHeader)?;
    let (name, rest) = header.split_at(name_end);
    let (label, closing) = match rest.strip_prefix('"') {
        Some(quoted) => {
            let (label, closing) =
                decode_quoted(quoted, decode_label_escape).ok_or(ParseErrorKind::UnclosedHeader)?;
            (Some(label), closing.trim_start())
        }
        None => (None, rest),
    };
    let after_header = closing
        .strip_prefix(']')
        .ok_or(ParseErrorKind::UnclosedHeader)?;
    if name.trim().is_empty() {
        return Err(ParseErrorKind::EmptySectionName);
    }
    if !is_line_end(after_header) {
        return Err(ParseErrorKind::UnexpectedTrailingText);
    }

    match label {
        Some(label) if name.ends_with(char::is_whitespace) => {
            Ok(Scope::Subsection(name.trim().to_owned(), label))
        }
        Some(_) => Err(ParseErrorKind::MissingSubsectionSeparator),
        None => Ok(Scope::Section(name.trim().to_owned())),
    }
}

fn parse_assignment<'a>(
    line_number: usize,
    line: &str,
    text: &'a str,
    lines: &mut Enumerate<Lines<'a>>,
) -> Result<Assignment, ParseError> {
    let delimiter = text
        .find(['=', ':', '#', ';'])
        .filter(|&index| text[index..].starts_with(['=', ':']))
        .ok_or_else(|| at(line_number, line, text, ParseErrorKind::MissingDelimiter))?;
    let key = text[..delimiter].trim_end();
    if key.is_empty() {
        return Err(at(line_number, line, text, ParseErrorKind::EmptyKey));
    }

    let source = text[delimiter + 1..].trim_start();
    let value = match source.strip_prefix('"') {
        Some(quoted) => {
            let (decoded, tail) = decode_quoted(quoted, decode_value_escape).ok_or_else(|| {
                at(
                    line_number,
                    line,
                    source,
                    ParseErrorKind::UnterminatedQuotedValue,
                )
            })?;
            if !is_line_end(tail) {
                return Err(at(
                    line_number,
                    line,
                    tail.trim_start(),
                    ParseErrorKind::UnexpectedTrailingText,
                ));
            }
            Value::Quoted(decoded)
        }
        None => Value::Unquoted(join_unquoted(source, lines)),
    };
    Ok(Assignment {
        key: key.to_owned(),
        value,
    })
}

fn join_unquoted<'a>(mut source: &'a str, lines: &mut Enumerate<Lines<'a>>) -> String {
    let mut value = String::new();
    loop {
        let fragment = source
            .split_once(['#', ';'])
            .map_or(source, |(value, _)| value)
            .trim_end();
        match fragment
            .strip_suffix('\\')
            .and_then(|prefix| lines.next().map(|(_, next_line)| (prefix, next_line)))
        {
            Some((prefix, next_line)) => {
                value.push_str(prefix);
                source = next_line.trim_start();
            }
            None => {
                value.push_str(fragment);
                return value;
            }
        }
    }
}

fn decode_quoted(input: &str, decode_escape: fn(char) -> Option<char>) -> Option<(String, &str)> {
    let mut value = String::new();
    let mut chars = input.char_indices();
    while let Some((index, ch)) = chars.next() {
        match ch {
            '"' => return Some((value, &input[index + 1..])),
            '\\' => {
                let (_, escaped) = chars.next()?;
                match decode_escape(escaped) {
                    Some(decoded) => value.push(decoded),
                    None => {
                        value.push('\\');
                        value.push(escaped);
                    }
                }
            }
            _ => value.push(ch),
        }
    }
    None
}

fn decode_label_escape(ch: char) -> Option<char> {
    match ch {
        '"' | '\\' => Some(ch),
        _ => None,
    }
}

fn decode_value_escape(ch: char) -> Option<char> {
    match ch {
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        _ => decode_label_escape(ch),
    }
}

fn is_line_end(text: &str) -> bool {
    let text = text.trim_start();
    text.is_empty() || text.starts_with(['#', ';'])
}

fn at(line_number: usize, source: &str, tail: &str, kind: ParseErrorKind) -> ParseError {
    ParseError {
        line: line_number,
        column: column(source, tail),
        kind,
    }
}

fn column(source: &str, tail: &str) -> usize {
    source[..source.len() - tail.len()].chars().count() + 1
}
