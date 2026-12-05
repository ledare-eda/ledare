// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Validates that a compiled `ledare.Pdk` binary proto's `name` field matches
//! the PDK name declared on its `ledare_pdk` target, and writes an empty
//! marker file on success.
//!
//! ```text
//! validate_pdk_name --descriptor=<pdk.binpb> --pdk-name=<name> --target=<label> --out=<stamp>
//! ```

use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use pdk_rust_proto::ledare::Pdk;

const USAGE: &str = "usage: validate_pdk_name --descriptor=<pdk.binpb> --pdk-name=<name> --target=<label> [--estimate-file=<path> ...] --out=<stamp>";

struct Args {
    descriptor: PathBuf,
    pdk_name: String,
    target: String,
    estimate_files: Vec<PathBuf>,
    out: PathBuf,
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut descriptor: Option<PathBuf> = None;
    let mut pdk_name: Option<String> = None;
    let mut target: Option<String> = None;
    let mut estimate_files: Vec<PathBuf> = Vec::new();
    let mut out: Option<PathBuf> = None;

    for arg in args {
        if let Some(value) = arg.strip_prefix("--descriptor=") {
            if value.is_empty() {
                return Err(format!("--descriptor must not be empty\n{USAGE}"));
            }
            descriptor = Some(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--pdk-name=") {
            if value.is_empty() {
                return Err(format!("--pdk-name must not be empty\n{USAGE}"));
            }
            pdk_name = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--target=") {
            if value.is_empty() {
                return Err(format!("--target must not be empty\n{USAGE}"));
            }
            target = Some(value.to_string());
        } else if let Some(value) = arg.strip_prefix("--estimate-file=") {
            if value.is_empty() {
                return Err(format!("--estimate-file must not be empty\n{USAGE}"));
            }
            estimate_files.push(PathBuf::from(value));
        } else if let Some(value) = arg.strip_prefix("--out=") {
            if value.is_empty() {
                return Err(format!("--out must not be empty\n{USAGE}"));
            }
            out = Some(PathBuf::from(value));
        } else {
            return Err(format!("unexpected argument {arg}\n{USAGE}"));
        }
    }

    let Some(descriptor) = descriptor else {
        return Err(format!("missing required --descriptor\n{USAGE}"));
    };
    let Some(pdk_name) = pdk_name else {
        return Err(format!("missing required --pdk-name\n{USAGE}"));
    };
    let Some(target) = target else {
        return Err(format!("missing required --target\n{USAGE}"));
    };
    let Some(out) = out else {
        return Err(format!("missing required --out\n{USAGE}"));
    };
    Ok(Args {
        descriptor,
        pdk_name,
        target,
        estimate_files,
        out,
    })
}

fn is_valid_pdk_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn run(args: &[String], stderr: &mut dyn Write) -> i32 {
    let parsed = match parse_args(args) {
        Ok(parsed) => parsed,
        Err(error) => {
            let _ = writeln!(stderr, "validate_pdk_name: {error}");
            return 1;
        }
    };

    if !is_valid_pdk_name(&parsed.pdk_name) {
        let _ = writeln!(
            stderr,
            "{}: pdk_name {:?} must match [A-Za-z][A-Za-z0-9_-]*",
            parsed.target, parsed.pdk_name
        );
        return 1;
    }

    let bytes = match fs::read(&parsed.descriptor) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = writeln!(
                stderr,
                "{}: {}: {error}",
                parsed.target,
                parsed.descriptor.display()
            );
            return 1;
        }
    };

    let pdk = match build_decode::decode::<Pdk>(&bytes) {
        Ok(pdk) => pdk,
        Err(error) => {
            let _ = writeln!(
                stderr,
                "{}: failed to decode Pdk descriptor ({}): {error}",
                parsed.target,
                parsed.descriptor.display()
            );
            return 1;
        }
    };

    if pdk.name != parsed.pdk_name {
        let _ = writeln!(
            stderr,
            "{}: pdk_name is {:?}, but its descriptor ({}) names {:?}",
            parsed.target,
            parsed.pdk_name,
            parsed.descriptor.display(),
            pdk.name
        );
        return 1;
    }

    for estimate_file in &parsed.estimate_files {
        match fs::metadata(estimate_file) {
            Ok(meta) if meta.is_file() => {}
            Ok(_) => {
                let _ = writeln!(
                    stderr,
                    "{}: estimate file {} is not a regular file",
                    parsed.target,
                    estimate_file.display()
                );
                return 1;
            }
            Err(error) => {
                let _ = writeln!(
                    stderr,
                    "{}: estimate file {}: {error}",
                    parsed.target,
                    estimate_file.display()
                );
                return 1;
            }
        }
    }

    if let Err(error) = fs::write(&parsed.out, b"") {
        let _ = writeln!(
            stderr,
            "{}: {}: {error}",
            parsed.target,
            parsed.out.display()
        );
        return 1;
    }

    0
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    ExitCode::from(run(&args, &mut std::io::stderr()) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffa::Message;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "validate_pdk_name_test_{label}_{}_{seq}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn accepts_matching_name() {
        let dir = TempDir::new("ok");
        let desc = dir.0.join("toy.binpb");
        let out = dir.0.join("toy.validated");
        let msg = Pdk {
            name: "toy1A".to_string(),
            ..Default::default()
        };
        fs::write(&desc, msg.encode_to_vec()).expect("write descriptor");

        let mut stderr = Vec::new();
        let code = run(
            &[
                format!("--descriptor={}", desc.display()),
                "--pdk-name=toy1A".to_string(),
                "--target=//pdks/toy1A:toy1A".to_string(),
                format!("--out={}", out.display()),
            ],
            &mut stderr,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
        assert!(out.exists());
        assert!(stderr.is_empty());
    }

    #[test]
    fn rejects_mismatched_name() {
        let dir = TempDir::new("mismatch");
        let desc = dir.0.join("toy.binpb");
        let out = dir.0.join("toy.validated");
        let msg = Pdk {
            name: "other1A".to_string(),
            ..Default::default()
        };
        fs::write(&desc, msg.encode_to_vec()).expect("write descriptor");

        let mut stderr = Vec::new();
        let code = run(
            &[
                format!("--descriptor={}", desc.display()),
                "--pdk-name=toy1A".to_string(),
                "--target=//pdks/toy1A:toy1A".to_string(),
                format!("--out={}", out.display()),
            ],
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert!(!out.exists());
        let printed = String::from_utf8(stderr).expect("utf-8");
        assert!(printed.contains("//pdks/toy1A:toy1A"), "{printed}");
        assert!(printed.contains("\"toy1A\""), "{printed}");
        assert!(printed.contains("\"other1A\""), "{printed}");
    }

    #[test]
    fn accepts_hyphenated_name() {
        let dir = TempDir::new("hyphen");
        let desc = dir.0.join("ihp-sg13g2.binpb");
        let out = dir.0.join("ihp-sg13g2.validated");
        let msg = Pdk {
            name: "ihp-sg13g2".to_string(),
            ..Default::default()
        };
        fs::write(&desc, msg.encode_to_vec()).expect("write descriptor");

        let mut stderr = Vec::new();
        let code = run(
            &[
                format!("--descriptor={}", desc.display()),
                "--pdk-name=ihp-sg13g2".to_string(),
                "--target=//pdks/ihp-sg13g2:ihp-sg13g2".to_string(),
                format!("--out={}", out.display()),
            ],
            &mut stderr,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
        assert!(out.exists());
        assert!(stderr.is_empty());
    }

    #[test]
    fn rejects_invalid_pdk_names() {
        let dir = TempDir::new("invalid_name");
        for bad in [".", "..", "a/b", "1pdk", "-bad", "a|b", " toy1A"] {
            let desc = dir.0.join("toy.binpb");
            let out = dir.0.join("toy.validated");
            let msg = Pdk {
                name: bad.to_string(),
                ..Default::default()
            };
            fs::write(&desc, msg.encode_to_vec()).expect("write descriptor");

            let mut stderr = Vec::new();
            let code = run(
                &[
                    format!("--descriptor={}", desc.display()),
                    format!("--pdk-name={bad}"),
                    "--target=//pdks/bad:bad".to_string(),
                    format!("--out={}", out.display()),
                ],
                &mut stderr,
            );
            assert_eq!(code, 1, "bad={bad:?} should fail");
            assert!(!out.exists(), "bad={bad:?} must not write stamp");
            let printed = String::from_utf8(stderr).expect("utf-8");
            assert!(
                printed.contains("must match [A-Za-z][A-Za-z0-9_-]*"),
                "bad={bad:?}, stderr={printed}"
            );
        }
    }

    #[test]
    fn validates_estimate_files_exist() {
        let dir = TempDir::new("est_files");
        let desc = dir.0.join("toy.binpb");
        let est = dir.0.join("est_read.binpb");
        let absent = dir.0.join("absent.binpb");
        let out = dir.0.join("toy.validated");
        let msg = Pdk {
            name: "toy1A".to_string(),
            ..Default::default()
        };
        fs::write(&desc, msg.encode_to_vec()).expect("write descriptor");
        fs::write(&est, b"").expect("write estimate");

        let mut stderr = Vec::new();
        let code = run(
            &[
                format!("--descriptor={}", desc.display()),
                "--pdk-name=toy1A".to_string(),
                "--target=//pdks/toy1A:toy1A".to_string(),
                format!("--estimate-file={}", est.display()),
                format!("--out={}", out.display()),
            ],
            &mut stderr,
        );
        assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
        assert!(out.exists());

        let out_missing = dir.0.join("toy_missing.validated");
        let mut stderr = Vec::new();
        let code = run(
            &[
                format!("--descriptor={}", desc.display()),
                "--pdk-name=toy1A".to_string(),
                "--target=//pdks/toy1A:toy1A".to_string(),
                format!("--estimate-file={}", absent.display()),
                format!("--out={}", out_missing.display()),
            ],
            &mut stderr,
        );
        assert_eq!(code, 1);
        assert!(!out_missing.exists());
        let printed = String::from_utf8(stderr).expect("utf-8");
        assert!(printed.contains("absent.binpb"), "{printed}");
    }
}
