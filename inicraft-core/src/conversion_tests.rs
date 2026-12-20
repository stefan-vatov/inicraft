use crate::{
    commands::{CommandOutput, FormatMode, ToJsonOptions, fmt, from_json, to_json},
    json::{self, Object, Value},
};

const UNORDERED_INI: &str = "z_root:last\n\
    a_root=first\n\
    [zeta \"z\"]\n\
    value=last\n\
    [alpha \"z\"]\n\
    value=second\n\
    [zeta]\n\
    enabled=false\n\
    count=1.25e+1000\n\
    [alpha]\n\
    note=section\n\
    active=true\n\
    [alpha \"a\"]\n\
    z=text\n\
    n=-9223372036854775809\n\
    a=false\n";

const UNORDERED_JSON: &str = r#"{
  "zeta": {"z": {"value": "last", "ignore": null}, "enabled": false, "count": 1.25e+1000},
  "z_root": "last",
  "alpha": {
    "z": {"value": "second"},
    "ignored": null,
    "note": "section",
    "active": true,
    "a": {"z": "text", "ignore": null, "n": -9223372036854775809, "a": false}
  },
  "ignored": null,
  "a_root": "first"
}"#;

const CANONICAL_INI: &str = "a_root = first\n\
    z_root = last\n\
    \n\
    [alpha]\n\
    active = true\n\
    note = section\n\
    \n\
    [zeta]\n\
    count = 1.25e+1000\n\
    enabled = false\n\
    \n\
    [alpha \"a\"]\n\
    a = false\n\
    n = -9223372036854775809\n\
    z = text\n\
    \n\
    [alpha \"z\"]\n\
    value = second\n\
    \n\
    [zeta \"z\"]\n\
    value = last\n";

#[test]
fn produces_sorted_json_with_escaping_and_equivalent_pretty_output() {
    let ini = concat!(
        "z_root = last\n",
        "a_root = \"tab\\tline\\nreturn\\rbackslash\\\\quote\\\"\u{0}\u{8}\u{c}\u{1f}é\"\n",
        "[middle \"sub\\\"\\\\\"]\n",
        "z = last\n",
        "a\"\\ = first\n",
        "[middle]\n",
        "z = plain\n",
        "a = first\n",
    );
    let compact = to_json(ini, ToJsonOptions::default());
    let expected = concat!(
        r#"{"a_root":"tab\tline\nreturn\rbackslash\\quote\"\u0000\b\f\u001fé","#,
        r#""middle":{"a":"first","sub\"\\":{"a\"\\":"first","z":"last"},"z":"plain"},"z_root":"last"}"#,
        "\n",
    );
    assert_success(&compact, expected);
    assert_eq!(compact, to_json(ini, ToJsonOptions::default()));

    let pretty = to_json(
        ini,
        ToJsonOptions {
            pretty: true,
            ..ToJsonOptions::default()
        },
    );
    assert_eq!(pretty.exit_code, 0);
    assert!(pretty.stderr.is_empty());
    assert!(pretty.stdout.contains("\n    \"sub\\\"\\\\\": {\n      "));
    let decoded = decode(&compact.stdout);
    assert_eq!(decoded, decode(&pretty.stdout));
    assert_eq!(
        decoded["a_root"],
        Value::String("tab\tline\nreturn\rbackslash\\quote\"\u{0}\u{8}\u{c}\u{1f}é".into())
    );
    let Value::Object(section) = &decoded["middle"] else {
        panic!("expected section object");
    };
    let Value::Object(subsection) = &section["sub\"\\"] else {
        panic!("expected subsection object");
    };
    assert_eq!(section["z"], Value::String("plain".into()));
    assert_eq!(subsection["a\"\\"], Value::String("first".into()));
}

#[test]
fn coerces_only_unquoted_booleans_and_signed_decimal_i64_values() {
    let cases = [
        ("zeroes", "0123", "0123", Value::Number("123".into())),
        ("yes", "true", "true", Value::Bool(true)),
        ("no", "false", "false", Value::Bool(false)),
        (
            "min",
            "-9223372036854775808",
            "-9223372036854775808",
            Value::Number("-9223372036854775808".into()),
        ),
        (
            "max",
            "+9223372036854775807",
            "+9223372036854775807",
            Value::Number("9223372036854775807".into()),
        ),
        (
            "above",
            "9223372036854775808",
            "9223372036854775808",
            Value::String("9223372036854775808".into()),
        ),
        (
            "below",
            "-9223372036854775809",
            "-9223372036854775809",
            Value::String("-9223372036854775809".into()),
        ),
        (
            "quoted_true",
            "\"true\"",
            "true",
            Value::String("true".into()),
        ),
        (
            "quoted_false",
            "\"false\"",
            "false",
            Value::String("false".into()),
        ),
        (
            "quoted_min",
            "\"-9223372036854775808\"",
            "-9223372036854775808",
            Value::String("-9223372036854775808".into()),
        ),
        (
            "quoted_max",
            "\"9223372036854775807\"",
            "9223372036854775807",
            Value::String("9223372036854775807".into()),
        ),
        (
            "text",
            "ordinary text",
            "ordinary text",
            Value::String("ordinary text".into()),
        ),
        ("uppercase", "True", "True", Value::String("True".into())),
        ("hex", "0xff", "0xff", Value::String("0xff".into())),
        ("float", "1.0", "1.0", Value::String("1.0".into())),
        ("exponent", "1e2", "1e2", Value::String("1e2".into())),
    ];
    let ini: String = cases
        .iter()
        .map(|(key, token, _, _)| format!("{key} = {token}\n"))
        .collect();
    let strings = decode(&to_json(&ini, ToJsonOptions::default()).stdout);
    let typed = decode(
        &to_json(
            &ini,
            ToJsonOptions {
                typed: true,
                ..ToJsonOptions::default()
            },
        )
        .stdout,
    );
    for (key, _, string, typed_value) in cases {
        assert_eq!(strings[key], Value::String(string.into()), "{key}");
        assert_eq!(typed[key], typed_value, "{key}");
    }
}

#[test]
fn shares_canonical_ini_bytes_between_format_and_conversion() {
    assert_success(&fmt(UNORDERED_INI, FormatMode::Write), CANONICAL_INI);
    assert_success(&from_json(UNORDERED_JSON), CANONICAL_INI);
}

#[test]
fn checks_canonical_bytes_silently() {
    for (input, exit_code) in [
        (CANONICAL_INI.to_owned(), 0),
        (String::new(), 0),
        (UNORDERED_INI.to_owned(), 1),
        (CANONICAL_INI.replace(" = ", "="), 1),
        (CANONICAL_INI.replace('\n', "\r\n"), 1),
        (CANONICAL_INI.trim_end_matches('\n').to_owned(), 1),
    ] {
        let output = fmt(&input, FormatMode::Check);
        assert_eq!(output.exit_code, exit_code);
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
    assert_error(fmt("bad", FormatMode::Check), &["line 1", "column 1"]);
}

#[test]
fn quotes_each_required_case_through_default_json_round_trip() {
    let ini = r##"leading = " lead"
trailing = "trail "
hash = "a#b"
semicolon = "a;b"
double_quote = "a\"b"
backslash = "a\\b"
newline = "a\nb"
carriage_return = "a\rb"
tabs = "\ta\tb\t"
plain = unquoted
"##;
    let canonical = r##"backslash = "a\\b"
carriage_return = "a\rb"
double_quote = "a\"b"
hash = "a#b"
leading = " lead"
newline = "a\nb"
plain = unquoted
semicolon = "a;b"
tabs = "\ta\tb\t"
trailing = "trail "
"##;
    let first = to_json(ini, ToJsonOptions::default());
    let intermediate = from_json(&first.stdout);
    assert_success(&intermediate, canonical);
    let last = to_json(&intermediate.stdout, ToJsonOptions::default());
    assert_eq!(decode(&first.stdout), decode(&last.stdout));
}

#[test]
fn converts_all_scalar_types_at_each_scope_and_omits_null_leaves() {
    let json = r#"{
      "bool": true, "num": -0, "string":"\uD83D\uDE00\/\u0061", "nil": null,
      "section": {
        "bool": false, "num": 42, "string":"section", "nil": null,
        "sub\"\\": {"bool": true, "num": 1.2300E-4, "string":"subsection", "nil": null}
      }
    }"#;
    let expected = "bool = true\nnum = -0\nstring = 😀/a\n\n\
        [section]\nbool = false\nnum = 42\nstring = section\n\n\
        [section \"sub\\\"\\\\\"]\nbool = true\nnum = 1.2300E-4\nstring = subsection\n";
    assert_success(&from_json(json), expected);
    assert_success(&from_json(r#"{"nil": null}"#), "");
}

#[test]
fn rejects_unsupported_json_at_the_offending_path_without_partial_output() {
    for (input, path, reason) in [
        (r#"{"ok":1,"array":[1]}"#, "$.array", "array"),
        (r#"{"ok":1,"s":{"array":[]}}"#, "$.s.array", "array"),
        (
            r#"{"ok":1,"s":{"sub":{"array":[{}]}}}"#,
            "$.s.sub.array",
            "array",
        ),
        (
            r#"{"ok":1,"s":{"sub":{"deep":{}}}}"#,
            "$.s.sub.deep",
            "depth",
        ),
        (
            r#"{"ok":1,"s.l":{"sub":{"deep":{"x":1}}}}"#,
            r#"$["s.l"].sub.deep"#,
            "depth",
        ),
    ] {
        assert_error(from_json(input), &[reason, path]);
    }
    for input in ["[]", "\"string\"", "1", "true", "null"] {
        assert_error(from_json(input), &["root", "object"]);
    }
}

#[test]
fn rejects_invalid_json_syntax() {
    for input in [
        r#"{"bad":01}"#,
        r#"{"bad":1.}"#,
        r#"{"bad":1e+}"#,
        r#"{"bad":+1}"#,
        r#"{"bad":"\x20"}"#,
        r#"{"bad":"\u+123"}"#,
        r#"{"bad":"\ud800\u0000"}"#,
        r#"{"bad":"\udc00"}"#,
        "{\"bad\":\"raw\nnewline\"}",
        r#"{"bad":true,}"#,
        r#"{"bad":null} {}"#,
    ] {
        let output = from_json(input);
        assert_error(output, &["invalid JSON"]);
    }
}

#[test]
fn preserves_empty_scopes_and_quoted_types_when_formatting() {
    let input = "[z \"empty\"]\n[alpha]\n[z]\nboolean=\"true\"\nnumber=\"123\"\n";
    let canonical = "[alpha]\n\n[z]\nboolean = \"true\"\nnumber = \"123\"\n\n[z \"empty\"]\n";
    assert_success(&fmt(input, FormatMode::Write), canonical);
    assert_eq!(fmt(canonical, FormatMode::Check).exit_code, 0);
    assert_success(
        &from_json(r#"{"z":{"empty":{}},"alpha":{}}"#),
        "[alpha]\n\n[z \"empty\"]\n",
    );
}

#[test]
fn rejects_names_that_would_lose_data_in_the_target_format() {
    for (input, message) in [
        (r#"{" a ": "value"}"#, "INI key"),
        (r#"{"s]": {}}"#, "INI section"),
        (r#"{"s": {"line\nbreak": {}}}"#, "INI subsection"),
    ] {
        assert_error(from_json(input), &[message]);
    }
    for (input, path) in [
        ("s = global\n[s]\na = section", "$.s"),
        ("[s]\na = section\n[s \"a\"]\nb = subsection", "$.s.a"),
    ] {
        assert_error(
            to_json(input, ToJsonOptions::default()),
            &["same JSON member name", path],
        );
    }
}

fn assert_success(output: &CommandOutput, expected: &str) {
    assert_eq!(output.exit_code, 0, "{}", output.stderr);
    assert!(output.stderr.is_empty());
    assert_eq!(output.stdout.as_bytes(), expected.as_bytes());
}

fn assert_error(output: CommandOutput, messages: &[&str]) {
    assert_eq!(output.exit_code, 2, "{output:?}");
    assert!(output.stdout.is_empty());
    for message in messages {
        assert!(output.stderr.contains(message), "{output:?}");
    }
}

fn decode(input: &str) -> Object {
    json::decode(input).unwrap_or_else(|error| panic!("{error}\n{input}"))
}
