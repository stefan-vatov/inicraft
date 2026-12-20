use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::process::ExitCode;

use inicraft_core::{
    DuplicatePolicy,
    commands::{self, CommandOutput, FormatMode, KeyPath, ToJsonOptions},
};

enum Command {
    ToJson {
        options: ToJsonOptions,
        duplicate_policy: DuplicatePolicy,
    },
    FromJson,
    Get,
    Fmt(FormatMode),
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match run(&args).and_then(write_output) {
        Ok(status) => ExitCode::from(status),
        Err(error) => {
            let _ = writeln!(io::stderr().lock(), "inicraft: {error}");
            ExitCode::from(2)
        }
    }
}

fn run(args: &[OsString]) -> Result<CommandOutput, String> {
    let (name, args) = args
        .split_first()
        .ok_or("expected one of: to-json, from-json, get, fmt")?;
    let mut command = match name.to_str() {
        Some("to-json") => Command::ToJson {
            options: ToJsonOptions::default(),
            duplicate_policy: DuplicatePolicy::default(),
        },
        Some("from-json") => Command::FromJson,
        Some("get") => Command::Get,
        Some("fmt") => Command::Fmt(FormatMode::Write),
        _ => return Err(format!("unknown command {name:?}")),
    };

    let mut operands = Vec::new();
    let mut options_enabled = true;
    for arg in args {
        match arg.to_str() {
            Some("--") if options_enabled => options_enabled = false,
            Some(flag) if options_enabled && flag.starts_with('-') && flag != "-" => {
                match (&mut command, flag) {
                    (Command::ToJson { options, .. }, "--typed") => options.typed = true,
                    (Command::ToJson { options, .. }, "--pretty") => options.pretty = true,
                    (
                        Command::ToJson {
                            duplicate_policy, ..
                        },
                        "--strict-duplicates",
                    ) => {
                        *duplicate_policy = DuplicatePolicy::Reject;
                    }
                    (Command::Fmt(mode), "--check") => *mode = FormatMode::Check,
                    _ => return Err(format!("unknown option {flag:?} for {name:?}")),
                }
            }
            _ => operands.push(arg.as_os_str()),
        }
    }

    match (command, operands.as_slice()) {
        (
            Command::ToJson {
                options,
                duplicate_policy,
            },
            files,
        ) => Ok(commands::to_json_with_policy(
            &read_input(files)?,
            options,
            duplicate_policy,
        )),
        (Command::FromJson, files) => Ok(commands::from_json(&read_input(files)?)),
        (Command::Get, [path, files @ ..]) => {
            let path = path.to_str().and_then(KeyPath::parse).ok_or(
                "expected a key path in the form key, section.key, or section.subsection.key",
            )?;
            Ok(commands::get(&read_input(files)?, path))
        }
        (Command::Get, []) => Err("get requires a key path".into()),
        (Command::Fmt(mode), files) => Ok(commands::fmt(&read_input(files)?, mode)),
    }
}

fn read_input(files: &[&OsStr]) -> Result<String, String> {
    match files {
        [] => read_stdin(),
        [file] if *file == "-" => read_stdin(),
        [file] => {
            let path = Path::new(file);
            fs::read_to_string(path).map_err(|error| format!("cannot read {path:?}: {error}"))
        }
        _ => Err("expected at most one input file".into()),
    }
}

fn read_stdin() -> Result<String, String> {
    let mut input = String::new();
    io::stdin()
        .lock()
        .read_to_string(&mut input)
        .map_err(|error| format!("cannot read stdin: {error}"))?;
    Ok(input)
}

fn write_output(output: CommandOutput) -> Result<u8, String> {
    if !output.stderr.is_empty() {
        let _ = io::stderr().lock().write_all(output.stderr.as_bytes());
    }
    if !output.stdout.is_empty() {
        let mut stdout = io::stdout().lock();
        stdout
            .write_all(output.stdout.as_bytes())
            .and_then(|()| stdout.flush())
            .map_err(|error| format!("cannot write stdout: {error}"))?;
    }
    Ok(output.exit_code)
}
