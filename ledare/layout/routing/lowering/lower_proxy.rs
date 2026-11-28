//! Stand-in proxy for the lowering program (`lower`): reads a
//! `ledare.lowering.LoweringRequest` from stdin, optionally rewrites every
//! contained `Request.completion` (e.g. to `REVERSED`), forwards the request
//! and the original limit flags to the real `lower` binary, records each
//! `(request, flags, result)` into `--record-dir`, and writes `lower`'s exact
//! stdout, stderr, and exit status back to the caller.
//!
//! Usage (invoked by a shell launcher placed at
//! `_main/ledare/layout/routing/lowering/program/lower` in a temporary
//! `RUNFILES_DIR`):
//!
//!     lower_proxy --real-lower=<path> --record-dir=<dir> \
//!         [--completion=rule|reversed] -- [lower-flags...] - -

use std::ffi::{OsStr, OsString, c_int};
use std::fs::OpenOptions;
use std::io::{self, Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use buffa::Message;
use lowering_rust_proto::ledare::lowering::request::Completion;
use lowering_rust_proto::ledare::lowering::{LoweringRequest, lowering_request};

// Default signal disposition (`SIG_DFL` in `<signal.h>` on Linux).
const SIG_DFL: usize = 0;

unsafe extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
    fn signal(signum: c_int, handler: usize) -> usize;
}

struct Config {
    real_lower: OsString,
    record_dir: PathBuf,
    completion: Option<Completion>,
    lower_args: Vec<OsString>,
}

fn parse_args(argv: &[OsString]) -> Result<Config, String> {
    let mut real_lower: Option<OsString> = None;
    let mut record_dir: Option<PathBuf> = None;
    let mut completion: Option<Completion> = None;
    let mut index = 0;
    let mut sep = None;
    while index < argv.len() {
        let raw = argv[index].as_bytes();
        if raw == b"--" {
            sep = Some(index + 1);
            break;
        }
        let Some(eq) = raw.iter().position(|&b| b == b'=') else {
            return Err(format!("expected --flag=value, got {:?}", argv[index]));
        };
        let flag = std::str::from_utf8(&raw[..eq])
            .map_err(|_| format!("non-utf8 flag {:?}", argv[index]))?;
        let value = OsStr::from_bytes(&raw[eq + 1..]);
        match flag {
            "--real-lower" => {
                if real_lower.is_some() {
                    return Err("duplicate flag --real-lower".to_string());
                }
                if value.is_empty() {
                    return Err("empty value for --real-lower".to_string());
                }
                real_lower = Some(value.to_os_string());
            }
            "--record-dir" => {
                if record_dir.is_some() {
                    return Err("duplicate flag --record-dir".to_string());
                }
                if value.is_empty() {
                    return Err("empty value for --record-dir".to_string());
                }
                record_dir = Some(PathBuf::from(value));
            }
            "--completion" => {
                if completion.is_some() {
                    return Err("duplicate flag --completion".to_string());
                }
                completion = Some(match value.as_bytes() {
                    b"rule" => Completion::RULE,
                    b"reversed" => Completion::REVERSED,
                    _ => return Err(format!("unknown --completion={value:?}")),
                });
            }
            other => return Err(format!("unknown flag {other}")),
        }
        index += 1;
    }
    let real_lower = real_lower.ok_or_else(|| "missing --real-lower".to_string())?;
    let record_dir = record_dir.ok_or_else(|| "missing --record-dir".to_string())?;
    let lower_args = match sep {
        Some(start) => argv[start..].to_vec(),
        None => return Err("missing `--` before lower arguments".to_string()),
    };
    if lower_args.len() < 2
        || lower_args[lower_args.len() - 2] != "-"
        || lower_args[lower_args.len() - 1] != "-"
        || !lower_args[..lower_args.len() - 2].iter().all(|f| {
            let b = f.as_bytes();
            b.starts_with(b"--") && b.contains(&b'=')
        })
    {
        return Err(format!(
            "lower stand-in takes `[--flag=value ...] - -`, not {lower_args:?}"
        ));
    }
    Ok(Config {
        real_lower,
        record_dir,
        completion,
        lower_args,
    })
}

fn rewrite_completion(bytes: &[u8], target: Completion) -> Result<Vec<u8>, String> {
    let mut message = LoweringRequest::decode_from_slice(bytes)
        .map_err(|error| format!("can't decode LoweringRequest: {error}"))?;
    match &mut message.request {
        Some(lowering_request::Request::First(first)) => {
            first.completion = target.into();
        }
        Some(lowering_request::Request::Drawing(drawing)) => {
            if let Some(first) = drawing.first.as_option_mut() {
                first.completion = target.into();
            }
        }
        Some(lowering_request::Request::Room(room)) => {
            if let Some(request) = room.request.as_option_mut() {
                request.completion = target.into();
            }
        }
        Some(lowering_request::Request::NeededRoom(needed)) => {
            needed.completion = target.into();
        }
        None => {}
    }
    Ok(message.encode_to_vec())
}

fn record_call(
    dir: &Path,
    request: &[u8],
    flags: &[OsString],
    result: Option<&[u8]>,
) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut n: usize = 0;
    loop {
        let req_path = dir.join(format!("{n}.request.binpb"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&req_path)
        {
            Ok(mut file) => {
                file.write_all(request)?;
                file.flush()?;
                let mut flag_bytes = Vec::new();
                for flag in flags {
                    flag_bytes.extend_from_slice(flag.as_bytes());
                    flag_bytes.push(b'\n');
                }
                std::fs::write(dir.join(format!("{n}.flags.txt")), flag_bytes)?;
                if let Some(bytes) = result {
                    std::fs::write(dir.join(format!("{n}.result.binpb")), bytes)?;
                }
                return Ok(());
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let config = match parse_args(&argv) {
        Ok(config) => config,
        Err(words) => {
            eprintln!("lower_proxy: {words}");
            return ExitCode::from(2);
        }
    };

    let mut input = Vec::new();
    if let Err(error) = io::stdin().read_to_end(&mut input) {
        eprintln!("lower_proxy: can't read stdin: {error}");
        return ExitCode::from(4);
    }

    let forwarded = match config.completion {
        Some(target) => match rewrite_completion(&input, target) {
            Ok(bytes) => bytes,
            Err(words) => {
                eprintln!("lower_proxy: {words}");
                return ExitCode::from(1);
            }
        },
        None => input,
    };

    let mut child = match Command::new(&config.real_lower)
        .args(&config.lower_args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            eprintln!("lower_proxy: can't spawn {:?}: {error}", config.real_lower);
            return ExitCode::from(4);
        }
    };

    let mut stdin = child.stdin.take().expect("stdin piped");
    let to_write = forwarded.clone();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&to_write);
    });
    let output = match child.wait_with_output() {
        Ok(output) => output,
        Err(error) => {
            let _ = writer.join();
            eprintln!("lower_proxy: can't wait for lower: {error}");
            return ExitCode::from(4);
        }
    };
    let _ = writer.join();

    let flags = &config.lower_args[..config.lower_args.len() - 2];
    let recorded_result = output.status.success().then_some(output.stdout.as_slice());
    if let Err(error) = record_call(&config.record_dir, &forwarded, flags, recorded_result) {
        eprintln!("lower_proxy: can't record request: {error}");
        return ExitCode::from(4);
    }

    let _ = io::stdout().write_all(&output.stdout);
    let _ = io::stdout().flush();
    let _ = io::stderr().write_all(&output.stderr);
    let _ = io::stderr().flush();

    if let Some(code) = output.status.code() {
        return ExitCode::from(u8::try_from(code).unwrap_or(1));
    }
    if let Some(sig) = output.status.signal() {
        // SAFETY: restores the signal's default disposition (Rust sets
        // SIGPIPE to SIG_IGN at startup) and re-raises it so the proxy
        // terminates with the child's exact signal, matching
        // `os.kill(os.getpid(), -code)` in draw_compare.py.
        unsafe {
            signal(sig, SIG_DFL);
            kill(std::process::id() as c_int, sig);
        }
    }
    ExitCode::from(1)
}
