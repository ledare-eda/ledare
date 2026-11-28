//! Tests for `//ledare/layout/routing/lowering:lower_proxy`: pass-through
//! forwarding, `Request.completion` rewriting on all four `LoweringRequest`
//! kinds, sequential recording of requests/flags/results, signal forwarding
//! (including `SIGPIPE`), and exact CLI refusals.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use buffa::{Message, MessageField};
use lowering_rust_proto::ledare::lowering::request::Completion;
use lowering_rust_proto::ledare::lowering::{
    Drawing, LoweringRequest, Request, RoomRequest, lowering_request,
};

fn runfile(env: &str) -> PathBuf {
    let r = runfiles::Runfiles::create().expect("runfiles");
    let key = std::env::var(env).unwrap_or_else(|_| panic!("env {env} not set"));
    let path = runfiles::rlocation!(r, &key).expect("rlocation");
    assert!(path.exists(), "missing runfile {path:?}");
    path
}

fn temp_dir(tag: &str) -> PathBuf {
    let base = std::env::var_os("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!("lower_proxy_test_{tag}_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn write_fake_lower(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).expect("write fake lower");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).expect("chmod");
    path
}

fn run_proxy(args: &[String], stdin_bytes: &[u8]) -> std::process::Output {
    let mut child = Command::new(runfile("LOWER_PROXY"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn lower_proxy");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(stdin_bytes)
        .expect("write stdin");
    child.wait_with_output().expect("wait")
}

#[test]
fn passthrough_forwards_bytes_flags_stderr_and_exit_status() {
    let dir = temp_dir("passthrough");
    let record_dir = dir.join("recorded");
    let capture_stdin = dir.join("seen_stdin.bin");
    let capture_args = dir.join("seen_args.txt");

    let ok_lower = write_fake_lower(
        &dir,
        "fake_ok.sh",
        &format!(
            "printf '%s\\n' \"$@\" > '{}'\ncat > '{}'\nprintf 'stdout-bytes'\nprintf 'stderr-note\\n' >&2\nexit 0",
            capture_args.display(),
            capture_stdin.display(),
        ),
    );
    let raw_request = b"arbitrary-unparsed-bytes";
    let out = run_proxy(
        &[
            format!("--real-lower={}", ok_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "--work-limit=12".to_string(),
            "--workers=2".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        raw_request,
    );
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"stdout-bytes");
    assert_eq!(out.stderr, b"stderr-note\n");
    assert_eq!(std::fs::read(&capture_stdin).unwrap(), raw_request);
    assert_eq!(
        std::fs::read_to_string(&capture_args).unwrap(),
        "--work-limit=12\n--workers=2\n-\n-\n"
    );
    assert_eq!(
        std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
        raw_request
    );
    assert_eq!(
        std::fs::read_to_string(record_dir.join("0.flags.txt")).unwrap(),
        "--work-limit=12\n--workers=2\n"
    );
    assert_eq!(
        std::fs::read(record_dir.join("0.result.binpb")).unwrap(),
        b"stdout-bytes"
    );

    // Non-zero exit from downstream records request and flags, not result,
    // and preserves stderr and exit code.
    let fail_lower = write_fake_lower(
        &dir,
        "fake_fail.sh",
        "cat >/dev/null\nprintf 'lower failed\\n' >&2\nexit 5",
    );
    let out = run_proxy(
        &[
            format!("--real-lower={}", fail_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"second-request",
    );
    assert_eq!(out.status.code(), Some(5));
    assert_eq!(out.stderr, b"lower failed\n");
    assert_eq!(
        std::fs::read(record_dir.join("1.request.binpb")).unwrap(),
        b"second-request"
    );
    assert_eq!(
        std::fs::read_to_string(record_dir.join("1.flags.txt")).unwrap(),
        ""
    );
    assert!(!record_dir.join("1.result.binpb").exists());
}

#[test]
fn rewrites_completion_on_all_four_request_kinds() {
    let dir = temp_dir("rewrite");
    let record_dir = dir.join("recorded");
    let seen_path = dir.join("downstream.binpb");
    let echo_lower = write_fake_lower(
        &dir,
        "fake_echo.sh",
        &format!(
            "cat > '{}'\ncat '{}'",
            seen_path.display(),
            seen_path.display()
        ),
    );

    let rule_req = Request {
        completion: Completion::RULE.into(),
        ..Default::default()
    };
    let cases: [(&str, LoweringRequest); 4] = [
        (
            "first",
            LoweringRequest {
                request: Some(lowering_request::Request::First(Box::new(rule_req.clone()))),
                ..Default::default()
            },
        ),
        (
            "drawing",
            LoweringRequest {
                request: Some(lowering_request::Request::Drawing(Box::new(Drawing {
                    first: MessageField::some(rule_req.clone()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ),
        (
            "room",
            LoweringRequest {
                request: Some(lowering_request::Request::Room(Box::new(RoomRequest {
                    request: MessageField::some(rule_req.clone()),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ),
        (
            "needed_room",
            LoweringRequest {
                request: Some(lowering_request::Request::NeededRoom(Box::new(rule_req))),
                ..Default::default()
            },
        ),
    ];

    for (index, (tag, req)) in cases.iter().enumerate() {
        let out = run_proxy(
            &[
                format!("--real-lower={}", echo_lower.display()),
                format!("--record-dir={}", record_dir.display()),
                "--completion=reversed".to_string(),
                "--".to_string(),
                "-".to_string(),
                "-".to_string(),
            ],
            &req.encode_to_vec(),
        );
        assert_eq!(out.status.code(), Some(0), "{tag}");
        let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap())
            .expect("decode downstream");
        let recorded = LoweringRequest::decode_from_slice(
            &std::fs::read(record_dir.join(format!("{index}.request.binpb"))).unwrap(),
        )
        .expect("decode recorded");
        assert_eq!(seen, recorded, "{tag}");
        let completion = match &seen.request {
            Some(lowering_request::Request::First(r)) => r.completion,
            Some(lowering_request::Request::Drawing(d)) => d.first.completion,
            Some(lowering_request::Request::Room(r)) => r.request.completion,
            Some(lowering_request::Request::NeededRoom(r)) => r.completion,
            None => panic!("{tag}: unset request"),
        };
        assert_eq!(completion, Completion::REVERSED, "{tag}");
    }

    // `--completion=rule` rewrites REVERSED back to RULE.
    let rev_req = LoweringRequest {
        request: Some(lowering_request::Request::First(Box::new(Request {
            completion: Completion::REVERSED.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let out = run_proxy(
        &[
            format!("--real-lower={}", echo_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--completion=rule".to_string(),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        &rev_req.encode_to_vec(),
    );
    assert_eq!(out.status.code(), Some(0));
    let seen = LoweringRequest::decode_from_slice(&std::fs::read(&seen_path).unwrap())
        .expect("decode downstream");
    let Some(lowering_request::Request::First(r)) = seen.request else {
        panic!("expected First");
    };
    assert_eq!(r.completion, Completion::RULE);
}

#[test]
fn refuses_bad_cli_in_exact_words() {
    let cases: [(&str, Vec<&str>, &str); 10] = [
        (
            "missing_real_lower",
            vec!["--record-dir=/tmp/r", "--", "-", "-"],
            "lower_proxy: missing --real-lower\n",
        ),
        (
            "missing_record_dir",
            vec!["--real-lower=/bin/true", "--", "-", "-"],
            "lower_proxy: missing --record-dir\n",
        ),
        (
            "missing_sep",
            vec!["--real-lower=/bin/true", "--record-dir=/tmp/r"],
            "lower_proxy: missing `--` before lower arguments\n",
        ),
        (
            "unknown_flag",
            vec![
                "--bogus=1",
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: unknown flag --bogus\n",
        ),
        (
            "duplicate_real_lower",
            vec![
                "--real-lower=/bin/true",
                "--real-lower=/bin/false",
                "--record-dir=/tmp/r",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: duplicate flag --real-lower\n",
        ),
        (
            "empty_record_dir",
            vec!["--real-lower=/bin/true", "--record-dir=", "--", "-", "-"],
            "lower_proxy: empty value for --record-dir\n",
        ),
        (
            "bad_completion",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--completion=sideways",
                "--",
                "-",
                "-",
            ],
            "lower_proxy: unknown --completion=\"sideways\"\n",
        ),
        (
            "missing_dash_dash",
            vec!["--real-lower=/bin/true", "--record-dir=/tmp/r", "--", "-"],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"-\"]\n",
        ),
        (
            "file_args",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "in",
                "out",
            ],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"in\", \"out\"]\n",
        ),
        (
            "bare_lower_flag",
            vec![
                "--real-lower=/bin/true",
                "--record-dir=/tmp/r",
                "--",
                "--workers",
                "-",
                "-",
            ],
            "lower_proxy: lower stand-in takes `[--flag=value ...] - -`, not [\"--workers\", \"-\", \"-\"]\n",
        ),
    ];

    for (tag, raw_args, expected) in cases {
        let args: Vec<String> = raw_args.into_iter().map(str::to_string).collect();
        let out = run_proxy(&args, b"");
        assert_eq!(out.status.code(), Some(2), "{tag}");
        assert_eq!(String::from_utf8_lossy(&out.stderr), expected, "{tag}");
    }
}

#[test]
fn forwards_child_terminating_signal_including_sigpipe() {
    let dir = temp_dir("signals");
    let record_dir = dir.join("recorded");

    // SIGPIPE (13): Rust ignores SIGPIPE by default, so the proxy must restore
    // SIG_DFL before re-raising it; otherwise it would fall through to exit 1.
    let sigpipe_lower = write_fake_lower(
        &dir,
        "fake_sigpipe.sh",
        "cat >/dev/null\ntrap - PIPE\nkill -PIPE $$",
    );
    let out = run_proxy(
        &[
            format!("--real-lower={}", sigpipe_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"sigpipe-request",
    );
    assert_eq!(out.status.code(), None);
    assert_eq!(out.status.signal(), Some(13));
    assert_eq!(
        std::fs::read(record_dir.join("0.request.binpb")).unwrap(),
        b"sigpipe-request"
    );
    assert!(!record_dir.join("0.result.binpb").exists());

    let sigterm_lower = write_fake_lower(&dir, "fake_sigterm.sh", "cat >/dev/null\nkill -TERM $$");
    let out = run_proxy(
        &[
            format!("--real-lower={}", sigterm_lower.display()),
            format!("--record-dir={}", record_dir.display()),
            "--".to_string(),
            "-".to_string(),
            "-".to_string(),
        ],
        b"sigterm-request",
    );
    assert_eq!(out.status.code(), None);
    assert_eq!(out.status.signal(), Some(15));
    assert_eq!(
        std::fs::read(record_dir.join("1.request.binpb")).unwrap(),
        b"sigterm-request"
    );
    assert!(!record_dir.join("1.result.binpb").exists());
}
