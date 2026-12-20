use std::fs;
use std::io::{self, Write};
use std::process::{Command, Output, Stdio};

const INI: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scoped.ini");
const JSON: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/scoped.json");
const CANONICAL_INI: &[u8] = b"value = 0007\n\n[profile]\nvalue = \"  section # value  \"\n\n[profile \"local\"]\nvalue = \"subsection\\tvalue\"\n";

#[test]
fn to_json_accepts_all_input_modes() -> io::Result<()> {
    assert_input_modes(
        &["to-json"],
        INI,
        b"{\"profile\":{\"local\":{\"value\":\"subsection\\tvalue\"},\"value\":\"  section # value  \"},\"value\":\"0007\"}\n",
    )
}

#[test]
fn to_json_applies_typed_and_pretty_options() -> io::Result<()> {
    let output = run(
        &["to-json", "--typed", "-", "--pretty"],
        Some(b"value=0007"),
    )?;

    assert_eq!(output.status.code(), Some(0));
    assert_eq!(output.stdout, b"{\n  \"value\": 7\n}\n");
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn strict_to_json_rejects_duplicates_in_each_scope() -> io::Result<()> {
    for (input, diagnostic) in [
        (
            &b"port=80\nport=81\n"[..],
            "duplicate key \"port\" in global scope",
        ),
        (
            &b"[server]\nport=80\nport=81\n"[..],
            "duplicate key \"port\" in section \"server\"",
        ),
        (
            &b"[server \"local\"]\nport=80\nport=81\n"[..],
            "duplicate key \"port\" in subsection \"local\" of section \"server\"",
        ),
    ] {
        assert_cli_error(&["to-json", "--strict-duplicates"], Some(input), diagnostic)?;
    }
    Ok(())
}

#[test]
fn strict_to_json_accepts_the_same_key_in_distinct_scopes() -> io::Result<()> {
    for (input, expected) in [
        (
            &b"[first]\nport=80\n[second]\nport=81\n"[..],
            &b"{\"first\":{\"port\":\"80\"},\"second\":{\"port\":\"81\"}}\n"[..],
        ),
        (
            &b"[server \"first\"]\nport=80\n[server \"second\"]\nport=81\n"[..],
            &b"{\"server\":{\"first\":{\"port\":\"80\"},\"second\":{\"port\":\"81\"}}}\n"[..],
        ),
    ] {
        let output = run(&["to-json", "--strict-duplicates"], Some(input))?;
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        assert_eq!(output.stdout, expected);
        assert!(output.stderr.is_empty(), "{output:?}");
    }
    Ok(())
}

#[test]
fn from_json_accepts_all_input_modes_and_omits_nulls() -> io::Result<()> {
    assert_input_modes(
        &["from-json"],
        JSON,
        b"port = 8080\n\n[service]\nenabled = true\n\n[service \"api\"]\nhost = localhost\n",
    )
}

#[test]
fn get_reads_each_scope_in_all_input_modes() -> io::Result<()> {
    for (path, value) in [
        ("value", &b"0007\n"[..]),
        ("profile.value", &b"  section # value  \n"[..]),
        ("profile.local.value", &b"subsection\tvalue\n"[..]),
    ] {
        assert_input_modes(&["get", path], INI, value)?;
    }
    Ok(())
}

#[test]
fn get_exits_one_for_a_missing_key() -> io::Result<()> {
    let output = run(&["get", "profile.local.missing", INI], None)?;

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(output.stderr.is_empty());
    Ok(())
}

#[test]
fn fmt_accepts_all_input_modes() -> io::Result<()> {
    assert_input_modes(&["fmt"], INI, CANONICAL_INI)
}

#[test]
fn fmt_check_reports_whether_input_is_canonical_without_output() -> io::Result<()> {
    let canonical = run(&["fmt", "--check"], Some(CANONICAL_INI))?;
    let noncanonical = run(&["fmt", INI, "--check"], None)?;

    assert_eq!(canonical.status.code(), Some(0));
    assert_eq!(noncanonical.status.code(), Some(1));
    for output in [canonical, noncanonical] {
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
    Ok(())
}

#[test]
fn invalid_arguments_exit_two_with_only_a_diagnostic() -> io::Result<()> {
    for (args, diagnostic) in [
        (&[][..], "expected one of"),
        (&["unknown"][..], "unknown command"),
        (&["to-json", "--unknown"][..], "unknown option"),
        (&["to-json", INI, INI][..], "at most one input file"),
        (&["get"][..], "requires a key path"),
        (&["get", "profile..value"][..], "expected a key path"),
        (
            &["get", "profile.local.nested.value"][..],
            "expected a key path",
        ),
    ] {
        assert_cli_error(args, None, diagnostic)?;
    }
    Ok(())
}

#[test]
fn unreadable_file_exits_two_with_only_a_diagnostic() -> io::Result<()> {
    let path = format!("{INI}/unreadable.ini");
    assert_cli_error(&["fmt", &path], None, "unreadable.ini")
}

#[test]
fn parse_errors_exit_two_with_only_a_diagnostic() -> io::Result<()> {
    let ini = Some(&b"value=0007\n[unclosed\n"[..]);
    assert_cli_error(&["to-json"], ini, "unclosed header at line 2")?;
    assert_cli_error(&["get", "value"], ini, "unclosed header at line 2")?;
    assert_cli_error(&["fmt", "--check"], ini, "unclosed header at line 2")?;
    assert_cli_error(&["from-json"], Some(b"{\"value\":7,"), "invalid JSON")
}

#[test]
fn conversion_errors_exit_two_with_only_a_diagnostic() -> io::Result<()> {
    assert_cli_error(
        &["to-json"],
        Some(b"profile=local\n[profile]\nvalue=0007\n"),
        "INI assignment and scope share the same JSON member name at $.profile",
    )?;
    assert_cli_error(
        &["from-json"],
        Some(br#"{"value":7,"profile":{"items":[]}}"#),
        "JSON arrays are unsupported at $.profile.items",
    )?;
    assert_cli_error(
        &["from-json"],
        Some(br#"{"value":7,"profile":{"local":{"nested":{}}}}"#),
        "JSON object exceeds subsection depth at $.profile.local.nested",
    )
}

fn assert_input_modes(args: &[&str], file: &str, expected: &[u8]) -> io::Result<()> {
    let input = fs::read(file)?;
    let named = run(&[args, &[file]].concat(), None)?;
    let explicit_stdin = run(&[args, &["-"]].concat(), Some(&input))?;
    let implicit_stdin = run(args, Some(&input))?;

    for (source, output) in [
        ("named file", &named),
        ("explicit stdin", &explicit_stdin),
        ("implicit stdin", &implicit_stdin),
    ] {
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?} via {source}: {output:?}"
        );
        assert!(
            output.stderr.is_empty(),
            "{args:?} via {source}: {output:?}"
        );
        assert_eq!(output.stdout, expected, "{args:?} via {source}");
    }
    Ok(())
}

fn assert_cli_error(args: &[&str], input: Option<&[u8]>, diagnostic: &str) -> io::Result<()> {
    let output = run(args, input)?;

    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    assert!(output.stdout.is_empty(), "{args:?}: {output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(diagnostic), "{args:?}: {stderr:?}");
    Ok(())
}

fn run(args: &[&str], input: Option<&[u8]>) -> io::Result<Output> {
    let mut command = Command::new(env!("CARGO_BIN_EXE_inicraft"));
    command.args(args);
    match input {
        Some(input) => {
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()?;
            child
                .stdin
                .take()
                .ok_or_else(|| io::Error::other("child stdin unavailable"))?
                .write_all(input)?;
            child.wait_with_output()
        }
        None => command.output(),
    }
}
