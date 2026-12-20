use crate::{
    DuplicatePolicy, ParseError, ParseErrorKind, Scope, Value, parse, parse_unresolved,
    parse_with_policy,
};

#[test]
fn parses_delimiter_order_and_trimmed_keys() -> Result<(), ParseError> {
    let document = parse("alpha: one=two\nbeta = one:two\n  padded  \t= trimmed  ")?;

    assert_eq!(document.global.len(), 3);
    assert_eq!(document.global["alpha"], Value::Unquoted("one=two".into()));
    assert_eq!(document.global["beta"], Value::Unquoted("one:two".into()));
    assert_eq!(document.global["padded"], Value::Unquoted("trimmed".into()));
    Ok(())
}

#[test]
fn parses_global_section_and_subsection_assignments() -> Result<(), ParseError> {
    let document = parse(
        r#"root = global
[foo]
section_key = section
[foo "label\"with\\escapes]#;"] ; after header
subsection_key = subsection
[bar]
other_key = another section"#,
    )?;

    assert_eq!(document.global.len(), 1);
    assert_eq!(document.global["root"], Value::Unquoted("global".into()));
    let foo = &document.sections["foo"];
    assert_eq!(foo.values.len(), 1);
    assert_eq!(foo.values["section_key"], Value::Unquoted("section".into()));
    let subsection = &foo.subsections["label\"with\\escapes]#;"];
    assert_eq!(subsection.len(), 1);
    assert_eq!(
        subsection["subsection_key"],
        Value::Unquoted("subsection".into())
    );
    assert_eq!(
        document.sections["bar"].values["other_key"],
        Value::Unquoted("another section".into())
    );
    Ok(())
}

#[test]
fn strips_comments_and_preserves_quoted_markers() -> Result<(), ParseError> {
    let document = parse(
        r##"    # ignored = hash
  ; ignored: semicolon
hash = plain # ignored
semicolon = text; ignored
quoted_hash = "# and ;" # ignored
quoted_semicolon = "quote\";#"; ignored"##,
    )?;

    assert_eq!(document.global.len(), 4);
    assert_eq!(document.global["hash"], Value::Unquoted("plain".into()));
    assert_eq!(document.global["semicolon"], Value::Unquoted("text".into()));
    assert_eq!(
        document.global["quoted_hash"],
        Value::Quoted("# and ;".into())
    );
    assert_eq!(
        document.global["quoted_semicolon"],
        Value::Quoted("quote\";#".into())
    );
    Ok(())
}

#[test]
fn decodes_quoted_whitespace_and_escapes() -> Result<(), ParseError> {
    let document = parse(r#"escaped = "  before\n\r\t\"\\after  ""#)?;

    assert_eq!(
        document.global["escaped"],
        Value::Quoted("  before\n\r\t\"\\after  ".into())
    );
    Ok(())
}

#[test]
fn joins_unquoted_continuations() -> Result<(), ParseError> {
    let document = parse(concat!(
        "joined = first\\\n   \tsecond\n",
        "chained = one\\\r\n  two\\\r\n    three ; comment\r\n",
        "after = next",
    ))?;

    assert_eq!(
        document.global["joined"],
        Value::Unquoted("firstsecond".into())
    );
    assert_eq!(
        document.global["chained"],
        Value::Unquoted("onetwothree".into())
    );
    assert_eq!(document.global["after"], Value::Unquoted("next".into()));
    Ok(())
}

#[test]
fn reports_exact_error_locations() {
    for (input, kind, line, column) in [
        ("valid = yes\n[]", ParseErrorKind::EmptySectionName, 2, 1),
        ("valid = yes\n  [foo", ParseErrorKind::UnclosedHeader, 2, 3),
        (
            "valid = yes\n  café = \"unclosed",
            ParseErrorKind::UnterminatedQuotedValue,
            2,
            10,
        ),
        (
            "joined = first\\\n  second\n  bad = \"escaped\\\"",
            ParseErrorKind::UnterminatedQuotedValue,
            3,
            9,
        ),
    ] {
        assert_eq!(parse(input), Err(ParseError { line, column, kind }));
    }
}

#[test]
fn retains_duplicates_before_applying_last_wins_by_scope() -> Result<(), ParseError> {
    let input = r#"key = first global
key = last global
[foo]
key = first section
[foo "bar"]
key = first subsection
[foo]
key = "last section"
[foo "bar"]
key = last subsection
[foo "empty"]"#;

    let blocks = parse_unresolved(input)?;
    assert_eq!(blocks.len(), 6);
    assert_eq!(blocks[0].scope, Scope::Global);
    assert_eq!(blocks[0].assignments.len(), 2);
    assert_eq!(blocks[0].assignments[0].key, "key");
    assert_eq!(
        blocks[0].assignments[0].value,
        Value::Unquoted("first global".into())
    );
    assert_eq!(
        blocks[0].assignments[1].value,
        Value::Unquoted("last global".into())
    );
    assert_eq!(blocks[1].scope, blocks[3].scope);
    assert_eq!(
        blocks[1].assignments[0].value,
        Value::Unquoted("first section".into())
    );
    assert_eq!(blocks[2].scope, blocks[4].scope);
    assert_eq!(
        blocks[2].assignments[0].value,
        Value::Unquoted("first subsection".into())
    );

    let document = parse(input)?;
    let section = &document.sections["foo"];
    assert_eq!(
        document.global["key"],
        Value::Unquoted("last global".into())
    );
    assert_eq!(section.values["key"], Value::Quoted("last section".into()));
    assert_eq!(
        section.subsections["bar"]["key"],
        Value::Unquoted("last subsection".into())
    );
    assert!(section.subsections["empty"].is_empty());
    Ok(())
}

#[test]
fn rejects_a_duplicate_at_its_location_when_a_scope_is_reopened() {
    for (input, scope) in [
        (
            "[server]\nport=80\n[other]\nport=81\n[server]\n  port: 82",
            Scope::Section("server".into()),
        ),
        (
            "[server \"local\"]\nport=80\n[server]\nport=81\n[server \"local\"]\n  port: 82",
            Scope::Subsection("server".into(), "local".into()),
        ),
    ] {
        assert_eq!(
            parse_with_policy(input, DuplicatePolicy::Reject),
            Err(ParseError {
                line: 6,
                column: 3,
                kind: ParseErrorKind::DuplicateKey {
                    scope,
                    key: "port".into(),
                },
            }),
        );
    }
}
