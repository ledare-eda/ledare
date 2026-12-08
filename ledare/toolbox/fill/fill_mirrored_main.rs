// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Counts the top cell's own fill polygons when its fill is mirrored across its
//! drawn box's middle row as well as across its axis, against mirroring across
//! its axis alone, or, of a layout of several frames whose strips are mirrored
//! top to bottom, against no strip mirrored top to bottom, naming those
//! strips' frames (fill.rs's `count_mirrored`, fill_mirrored.proto): a separate
//! build action (`LedareFillMirrored`, ledare/layout/layout.bzl) consumed only
//! by the sign-off report. If the axis-only comparison run fails, the program
//! still exits 0 and writes a record with the top cell's actual counts beside
//! `comparison_error`, so a measurement failure can never block the filled GDS,
//! extraction, DRC, LVS or sign-off; input and record faults stay errors.
//!
//!     fill_mirrored_program --drawn=<path> --filled=<path> --cells=<path>
//!         --circuit=<path>
//!         (--pdk-manifest=<path> | --descriptor=<path> --pdk-root=<path>)
//!         --config=<path> --klayout=<strmrun> --magic=<path>
//!         --mirrored=<out.binpb> [--workdir=<path>]
//!
//! `--config` is a binary `ledare.toolbox.fill.FillConfig`
//! (`ledare/toolbox/fill/config.proto`) naming the PDK's fill generator, with
//! paths relative to `PDK_ROOT`; empty, absolute, or `..` paths are refused.
//! Where the top cell's plan mirrors none of its fill top to bottom
//! (`Plan::top_to_bottom`), writes an empty `FillMirrored` (0 bytes)
//! immediately after validating `--config` without reading either GDS or
//! running any generator.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use buffa::Message;
use cell_rust_proto::ledare::Library as Cells;
use circuit_rust_proto::ledare::Package;
use config_rust_proto::ledare::toolbox::fill::FillConfig;
use fill::{Failure, FillError, Places, Tools};
use fill_mirrored_rust_proto::ledare::fill::FillMirrored;
use pdk_manifest::{Error as ManifestError, LoadedManifest};
use pdk_rust_proto::ledare::Pdk;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/toolbox/fill/fill_mirrored_program";

/// The arguments of `given`, the program's but its own path, by name, each
/// given once as `--name=value`, each value as the system gave it.
fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let names = [
        "drawn", "filled", "cells", "circuit", "config", "klayout", "magic", "mirrored",
    ];
    let optional = ["pdk-manifest", "descriptor", "pdk-root", "workdir"];
    let mut found = BTreeMap::new();
    for argument in given {
        let bytes = argument.as_bytes();
        let parted = (bytes.strip_prefix(b"--")).and_then(|rest| {
            rest.iter()
                .position(|&b| b == b'=')
                .map(|at| rest.split_at(at))
        });
        let Some((name, value)) = parted else {
            return Err(format!(
                "unrecognized argument: {}",
                argument.to_string_lossy()
            ));
        };
        let name = String::from_utf8_lossy(name).into_owned();
        if !names.contains(&name.as_str()) && !optional.contains(&name.as_str()) {
            return Err(format!("unrecognized argument: --{name}"));
        }
        found.insert(name, OsStr::from_bytes(&value[1..]).to_owned());
    }
    for name in names {
        if !found.contains_key(name) {
            return Err(format!("the following argument is required: --{name}"));
        }
    }
    match (
        found.contains_key("pdk-manifest"),
        found.contains_key("descriptor"),
        found.contains_key("pdk-root"),
    ) {
        (true, false, false) | (false, true, true) => Ok(found),
        (true, _, _) => {
            Err("--pdk-manifest cannot be combined with --descriptor or --pdk-root".to_string())
        }
        (false, false, false) => {
            Err("one of --pdk-manifest and (--descriptor, --pdk-root) is required".to_string())
        }
        (false, true, false) => {
            Err("the following argument is required with --descriptor: --pdk-root".to_string())
        }
        (false, false, true) => {
            Err("the following argument is required with --pdk-root: --descriptor".to_string())
        }
    }
}

/// Why the program stopped: the fill's own words, what Python raised, or
/// another's.
enum Stop {
    Fill(FillError),
    Raised(eda::Raised),
    Other(String),
}

impl From<String> for Stop {
    fn from(words: String) -> Stop {
        Stop::Other(words)
    }
}

fn manifest_stop(error: ManifestError) -> Stop {
    match error {
        ManifestError::Io(path, io_err) => Stop::Raised(eda::os_raised(&io_err, &path)),
        ManifestError::NotFound(words) => Stop::Raised(eda::Raised {
            class: "FileNotFoundError",
            words,
        }),
        other => Stop::Other(other.to_string()),
    }
}

fn read(path: &OsStr) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{}: {error}", Path::new(path).display()))
}

/// Every generator log (`*.log`) anywhere under `workdir`, in sorted path
/// order (including nested `<workdir>/axis/band/*.log` and
/// `<workdir>/axis/beyond/*.log`).
fn logs(workdir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![workdir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "log") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn write_file(given: &OsStr, bytes: &[u8]) -> Result<(), Stop> {
    let out = eda::absolute(Path::new(given));
    std::fs::write(&out, bytes).map_err(|error| Stop::Other(format!("{}: {error}", out.display())))
}

fn write_stderr(message: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr().lock(), "{message}");
}

fn load_config(path: &Path) -> Result<FillConfig, Stop> {
    let config = build_decode::decode::<FillConfig>(&read(path.as_os_str())?)
        .map_err(|error| format!("{}: {error}", path.display()))?;
    fill::validate_config(&config).map_err(|FillError(words)| {
        Stop::Raised(eda::Raised {
            class: "ValueError",
            words: format!("{}: {words}", path.display()),
        })
    })?;
    Ok(config)
}

fn run() -> Result<(), Stop> {
    let given = arguments(std::env::args_os().skip(1))?;
    let config = load_config(Path::new(&given["config"]))?;
    let loaded_manifest = match given.get("pdk-manifest") {
        Some(manifest_path) => {
            Some(LoadedManifest::load(Path::new(manifest_path)).map_err(manifest_stop)?)
        }
        None => None,
    };
    let descriptor_path = match &loaded_manifest {
        Some(manifest) => manifest.descriptor_path().map_err(manifest_stop)?,
        None => PathBuf::from(&given["descriptor"]),
    };
    let pdk = build_decode::decode::<Pdk>(&read(descriptor_path.as_os_str())?)
        .map_err(|error| format!("{}: {error}", descriptor_path.display()))?;
    let cells = build_decode::decode::<Cells>(&read(&given["cells"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["cells"]).display()))?;
    let package = build_decode::decode::<Package>(&read(&given["circuit"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["circuit"]).display()))?;
    let planned =
        fill::plans(&cells, &package, pdk.verification.fill.mirrored).map_err(Stop::Fill)?;
    // A top cell whose fill nothing mirrors top to bottom: write an empty
    // record without reading either GDS or spawning a generator.
    if !planned
        .get(&cells.top)
        .is_some_and(fill::Plan::top_to_bottom)
    {
        return write_file(&given["mirrored"], &FillMirrored::default().encode_to_vec());
    }
    let pdk_root = match &loaded_manifest {
        Some(manifest) => manifest.root_dir().map_err(manifest_stop)?,
        None => PathBuf::from(&given["pdk-root"]),
    };
    let pdk_root = eda::absolute(&pdk_root);
    let tools = Tools {
        klayout: eda::absolute(Path::new(&given["klayout"])),
        magic: eda::absolute(Path::new(&given["magic"])),
    };
    let drawn_path = std::fs::canonicalize(&given["drawn"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["drawn"]).display()))?;
    let filled_path = std::fs::canonicalize(&given["filled"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["filled"]).display()))?;
    let drawn = read(&given["drawn"])?;
    let filled = read(&given["filled"])?;
    let (workdir, kept) = match given.get("workdir") {
        Some(given) => (eda::absolute(Path::new(given)), true),
        None => (
            eda::temporary_directory(&std::env::temp_dir(), "ledare_fill_mirrored")
                .map_err(Stop::Raised)?,
            false,
        ),
    };
    let runfiles = eda::Runfiles::of_program(OWN)
        .map(|files| files.variables().to_vec())
        .unwrap_or_default();
    let places = Places {
        workdir: workdir.clone(),
        pdk_root,
        runfiles,
    };
    let counted = fill::count_mirrored(
        &drawn,
        &filled,
        &drawn_path.display().to_string(),
        &filled_path.display().to_string(),
        &pdk,
        &config,
        &tools,
        &planned,
        &places,
    );
    let outcome = match counted {
        Ok(counted) => {
            if !counted.mirrored.comparison_error.is_empty() {
                if let Some(detail) = &counted.diagnostic {
                    write_stderr(&format!("FillError: {detail}"));
                }
                for log in logs(&workdir) {
                    let text = String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default())
                        .into_owned();
                    write_stderr(&format!("{}:\n{text}", log.display()));
                }
            }
            write_file(&given["mirrored"], &counted.mirrored.encode_to_vec())
        }
        Err(Failure::Fill(error)) => {
            for log in logs(&workdir).into_iter().filter(|_| !kept) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                write_stderr(&format!("{}:\n{text}", log.display()));
            }
            Err(Stop::Fill(error))
        }
        Err(Failure::Raised(raised)) => Err(Stop::Raised(raised)),
    };
    if !kept && let Err(error) = std::fs::remove_dir_all(&workdir) {
        write_stderr(&format!(
            "fill_mirrored_program: failed to remove {}: {error}",
            workdir.display()
        ));
    }
    outcome
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            match stop {
                Stop::Fill(FillError(words)) => write_stderr(&format!("FillError: {words}")),
                Stop::Raised(raised) => write_stderr(&format!("{raised}")),
                Stop::Other(words) => write_stderr(&words),
            }
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use config_rust_proto::ledare::toolbox::fill::fill_config::Generator;
    use config_rust_proto::ledare::toolbox::fill::{KlayoutFill, MagicFill};
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn an_argument_is_read_as_the_system_gave_it() {
        let given =
            |words: &[&[u8]]| arguments(words.iter().map(|w| OsString::from_vec(w.to_vec())));
        let all: Vec<Vec<u8>> = [
            "filled",
            "cells",
            "circuit",
            "config",
            "pdk-manifest",
            "klayout",
            "magic",
            "mirrored",
        ]
        .iter()
        .map(|name| format!("--{name}=x").into_bytes())
        .chain([b"--drawn=bad-\xff.gds".to_vec()])
        .collect();
        let refs: Vec<&[u8]> = all.iter().map(Vec::as_slice).collect();
        let found = given(&refs).expect("read");
        assert_eq!(found["drawn"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(
            given(&refs[..8]),
            Err("the following argument is required: --drawn".to_string())
        );
        let without_config: Vec<&[u8]> = refs
            .iter()
            .filter(|r| !r.starts_with(b"--config="))
            .copied()
            .collect();
        assert_eq!(
            given(&without_config),
            Err("the following argument is required: --config".to_string())
        );
        assert_eq!(
            given(&[b"--other=1"]),
            Err("unrecognized argument: --other".to_string())
        );
        let mut by_file: Vec<&[u8]> = refs
            .iter()
            .filter(|r| !r.starts_with(b"--pdk-manifest"))
            .copied()
            .collect();
        assert_eq!(
            given(&by_file),
            Err("one of --pdk-manifest and (--descriptor, --pdk-root) is required".to_string())
        );
        by_file.extend([
            b"--descriptor=d.binpb".as_slice(),
            b"--pdk-root=r",
            b"--workdir=w",
        ]);
        let found = given(&by_file).expect("read");
        assert_eq!(found["descriptor"].as_bytes(), b"d.binpb");
        assert_eq!(found["pdk-root"].as_bytes(), b"r");
        assert_eq!(found["workdir"].as_bytes(), b"w");
        let mut both = refs.clone();
        both.push(b"--descriptor=d.binpb");
        assert_eq!(
            given(&both),
            Err("--pdk-manifest cannot be combined with --descriptor or --pdk-root".to_string())
        );
    }

    #[test]
    fn load_config_refuses_missing_empty_absolute_and_parent_paths() {
        let dir = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("fill_mirrored_main_bad_config");
        std::fs::create_dir_all(&dir).expect("create test dir");

        let cases: &[(&str, FillConfig, &str)] = &[
            (
                "empty_gen",
                FillConfig::default(),
                "names no fill generator",
            ),
            (
                "abs_klayout",
                FillConfig {
                    generator: Some(Generator::Klayout(Box::new(KlayoutFill {
                        script: "/etc/fill_all.rb".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not '/etc/fill_all.rb'",
            ),
            (
                "parent_klayout",
                FillConfig {
                    generator: Some(Generator::Klayout(Box::new(KlayoutFill {
                        script: "../fill_all.rb".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not '../fill_all.rb'",
            ),
            (
                "abs_magic",
                FillConfig {
                    generator: Some(Generator::Magic(Box::new(MagicFill {
                        tech: "/etc/sky130A-GDS.tech".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not '/etc/sky130A-GDS.tech'",
            ),
            (
                "parent_magic",
                FillConfig {
                    generator: Some(Generator::Magic(Box::new(MagicFill {
                        tech: "sky130A/libs.tech/../../outside/sky130A-GDS.tech".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not 'sky130A/libs.tech/../../outside/sky130A-GDS.tech'",
            ),
        ];

        for (label, config, expected) in cases {
            let path = dir.join(format!("{label}.binpb"));
            std::fs::write(&path, config.encode_to_vec()).expect("write config");
            let err = match load_config(&path) {
                Ok(_) => panic!("{label}: expected error"),
                Err(stop) => stop,
            };
            let Stop::Raised(raised) = err else {
                panic!("{label}: expected ValueError, got non-raised error");
            };
            assert_eq!(raised.class, "ValueError", "{label}");
            let path_text = path.display().to_string();
            assert!(
                raised.words.contains(&path_text) && raised.words.contains(expected),
                "{label}: got {:?}",
                raised.words
            );
        }
    }

    #[test]
    fn cli_refuses_bad_config_before_reading_gds() {
        let rf = runfiles::Runfiles::create().expect("runfiles");
        let bin = rf
            .rlocation(std::env::var("FILL_MIRRORED_PROGRAM").expect("FILL_MIRRORED_PROGRAM"))
            .expect("fill_mirrored_program in runfiles");
        let dir = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("fill_mirrored_main_cli_bad_config");
        std::fs::create_dir_all(&dir).expect("create test dir");

        for (label, config, expected) in [
            (
                "abs_script",
                FillConfig {
                    generator: Some(Generator::Klayout(Box::new(KlayoutFill {
                        script: "/etc/fill_all.rb".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "/etc/fill_all.rb",
            ),
            (
                "parent_tech",
                FillConfig {
                    generator: Some(Generator::Magic(Box::new(MagicFill {
                        tech: "../outside.tech".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "../outside.tech",
            ),
        ] {
            let cfg_path = dir.join(format!("{label}.binpb"));
            std::fs::write(&cfg_path, config.encode_to_vec()).expect("write config");
            let out = std::process::Command::new(&bin)
                .arg("--drawn=/no/such/drawn.gds")
                .arg("--filled=/no/such/filled.gds")
                .arg("--cells=/no/such/cells.binpb")
                .arg("--circuit=/no/such/circuit.binpb")
                .arg("--descriptor=/no/such/pdk.binpb")
                .arg("--pdk-root=/no/such/pdk")
                .arg(format!("--config={}", cfg_path.display()))
                .arg("--klayout=/no/such/klayout")
                .arg("--magic=/no/such/magic")
                .arg(format!("--mirrored={}", dir.join("out.binpb").display()))
                .output()
                .expect("run fill_mirrored_program");
            assert!(!out.status.success(), "{label}: expected failure");
            let stderr = String::from_utf8_lossy(&out.stderr);
            assert!(
                stderr.contains("ValueError:")
                    && stderr.contains(&cfg_path.display().to_string())
                    && stderr.contains(expected),
                "{label}: unexpected stderr: {stderr}"
            );
        }
    }
}
