// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Fills a block's layout, as its layout drew it, with its PDK's fill, and
//! gives its box the marks that keep a chip's fill off it (fill.rs): the
//! layout's fill action (ledare/layout/layout.bzl), of its arguments:
//!
//!     fill_program --drawn=<path> --cells=<path> --circuit=<path>
//!         (--pdk-manifest=<path> | --descriptor=<path> --pdk-root=<path>)
//!         --config=<path> --klayout=<strmrun> --magic=<path> --gds=<out.gds>
//!         [--removed=<out.binpb>] [--workdir=<path>]
//!
//! `--config` is a binary `ledare.toolbox.fill.FillConfig`
//! (`ledare/toolbox/fill/config.proto`) naming the PDK's fill generator, with
//! paths relative to `PDK_ROOT`; empty, absolute, or `..` paths are refused.
//! `--removed` is where it writes what each placement of a block's fill left
//! out (fill_removed.proto), in binary, as the action gives it; a sweep,
//! which reads none, gives none.
//!
//! The PDK's descriptor and root are resolved from `--pdk-manifest` (a binary
//! `ledare.PdkManifest`), or given directly by `--descriptor` and
//! `--pdk-root`. The generators run in `--workdir`, which is kept, each
//! generator's log there, as a sweep gives it; else, as the action runs it, in
//! a temporary directory of the owner's alone (`eda::temporary_directory`),
//! removed after, whose logs are printed where the fill fails, each after its
//! path. Then, where the fill fails, its words; where Python raised, its class
//! and words; and the status is 1.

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
use pdk_manifest::{Error as ManifestError, LoadedManifest};
use pdk_rust_proto::ledare::Pdk;

/// The program's path in Ledare's repository, by which it tells its runfiles
/// from a caller's.
const OWN: &str = "ledare/toolbox/fill/fill_program";

/// The arguments of `given`, the program's but its own path, by name, each
/// given once as `--name=value`, each value as the system gave it: the PDK
/// by its manifest or its descriptor and root, the tool's fill configuration,
/// and a working directory and the file of what the fill removed where they
/// are given.
fn arguments(
    given: impl IntoIterator<Item = OsString>,
) -> Result<BTreeMap<String, OsString>, String> {
    let names = [
        "drawn", "cells", "circuit", "config", "klayout", "magic", "gds",
    ];
    let optional = [
        "pdk-manifest",
        "descriptor",
        "pdk-root",
        "workdir",
        "removed",
    ];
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

/// The generators' logs under `workdir`, each `<workdir>/<run>/<tool>.log`,
/// in their paths' order.
fn logs(workdir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for run in std::fs::read_dir(workdir).into_iter().flatten().flatten() {
        for log in std::fs::read_dir(run.path())
            .into_iter()
            .flatten()
            .flatten()
        {
            let path = log.path();
            if path.extension().is_some_and(|e| e == "log") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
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
    let (descriptor_path, pdk_root) = if let Some(manifest_path) = given.get("pdk-manifest") {
        let manifest = LoadedManifest::load(Path::new(manifest_path)).map_err(manifest_stop)?;
        (
            manifest.descriptor_path().map_err(manifest_stop)?,
            manifest.root_dir().map_err(manifest_stop)?,
        )
    } else {
        (
            PathBuf::from(&given["descriptor"]),
            PathBuf::from(&given["pdk-root"]),
        )
    };
    let pdk = build_decode::decode::<Pdk>(&read(descriptor_path.as_os_str())?)
        .map_err(|error| format!("{}: {error}", descriptor_path.display()))?;
    let pdk_root = eda::absolute(&pdk_root);
    let cells = build_decode::decode::<Cells>(&read(&given["cells"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["cells"]).display()))?;
    let package = build_decode::decode::<Package>(&read(&given["circuit"])?)
        .map_err(|error| format!("{}: {error}", Path::new(&given["circuit"]).display()))?;
    let planned =
        fill::plans(&cells, &package, pdk.verification.fill.mirrored).map_err(Stop::Fill)?;
    // Not resolved: the wrappers find their tools in their runfiles, next
    // to them.
    let tools = Tools {
        klayout: eda::absolute(Path::new(&given["klayout"])),
        magic: eda::absolute(Path::new(&given["magic"])),
    };
    let drawn_path = std::fs::canonicalize(&given["drawn"])
        .map_err(|error| format!("{}: {error}", Path::new(&given["drawn"]).display()))?;
    let drawn = read(&given["drawn"])?;
    // The working directory given, kept; else a temporary one of the
    // owner's alone, as Python's `TemporaryDirectory` made it, removed.
    let (workdir, kept) = match given.get("workdir") {
        Some(given) => (eda::absolute(Path::new(given)), true),
        None => (
            eda::temporary_directory(&std::env::temp_dir(), "ledare_fill").map_err(Stop::Raised)?,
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
    let filled = fill::fill(
        &drawn,
        &drawn_path.display().to_string(),
        &pdk,
        &config,
        &tools,
        &planned,
        &places,
    );
    let write = |given: &OsStr, bytes: &[u8]| {
        let out = eda::absolute(Path::new(given));
        std::fs::write(&out, bytes)
            .map_err(|error| Stop::Other(format!("{}: {error}", out.display())))
    };
    let outcome = match filled {
        Ok(done) => write(&given["gds"], &done.gds).and_then(|()| match given.get("removed") {
            Some(path) => write(path, &done.removed.encode_to_vec()),
            None => Ok(()),
        }),
        Err(Failure::Fill(error)) => {
            for log in logs(&workdir).into_iter().filter(|_| !kept) {
                let text =
                    String::from_utf8_lossy(&std::fs::read(&log).unwrap_or_default()).into_owned();
                eprintln!("{}:\n{text}", log.display());
            }
            Err(Stop::Fill(error))
        }
        Err(Failure::Raised(raised)) => Err(Stop::Raised(raised)),
    };
    if !kept {
        let _ = std::fs::remove_dir_all(&workdir);
    }
    outcome
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(stop) => {
            match stop {
                Stop::Fill(FillError(words)) => eprintln!("FillError: {words}"),
                Stop::Raised(raised) => eprintln!("{raised}"),
                Stop::Other(words) => eprintln!("{words}"),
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
            "cells",
            "circuit",
            "config",
            "pdk-manifest",
            "klayout",
            "magic",
            "gds",
        ]
        .iter()
        .map(|name| format!("--{name}=x").into_bytes())
        .chain([b"--drawn=bad-\xff.gds".to_vec()])
        .collect();
        let refs: Vec<&[u8]> = all.iter().map(Vec::as_slice).collect();
        let found = given(&refs).expect("read");
        assert_eq!(found["drawn"].as_bytes(), b"bad-\xff.gds");
        assert_eq!(
            given(&refs[..7]),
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
        assert_eq!(
            given(&[b"--pdk=gf180mcuD"]),
            Err("unrecognized argument: --pdk".to_string())
        );
        // The PDK by its descriptor and root instead, with a working directory;
        // missing one, neither, or combined with manifest, refused.
        let mut by_file: Vec<&[u8]> = refs
            .iter()
            .filter(|r| !r.starts_with(b"--pdk-manifest"))
            .copied()
            .collect();
        assert_eq!(
            given(&by_file),
            Err("one of --pdk-manifest and (--descriptor, --pdk-root) is required".to_string())
        );
        by_file.push(b"--descriptor=d.binpb");
        assert_eq!(
            given(&by_file),
            Err("the following argument is required with --descriptor: --pdk-root".to_string())
        );
        by_file.extend([b"--pdk-root=r".as_slice(), b"--workdir=w"]);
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
        // Where the action writes what the fill removed, as given.
        let mut removed = refs.clone();
        removed.push(b"--removed=r.binpb");
        assert_eq!(
            given(&removed).expect("read")["removed"].as_bytes(),
            b"r.binpb"
        );
        assert!(!found.contains_key("removed"));
    }

    #[test]
    fn load_config_refuses_missing_empty_absolute_and_parent_paths() {
        let dir = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("fill_main_bad_config");
        std::fs::create_dir_all(&dir).expect("create test dir");

        let cases: &[(&str, FillConfig, &str)] = &[
            (
                "empty_gen",
                FillConfig::default(),
                "names no fill generator",
            ),
            (
                "empty_klayout",
                FillConfig {
                    generator: Some(Generator::Klayout(Box::default())),
                    ..Default::default()
                },
                "FillConfig.klayout.script is empty",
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
                        script: "../outside/fill_all.rb".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not '../outside/fill_all.rb'",
            ),
            (
                "nested_parent_klayout",
                FillConfig {
                    generator: Some(Generator::Klayout(Box::new(KlayoutFill {
                        script: "gf180mcuD/libs.tech/../../outside/fill_all.rb".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                "must be relative to PDK_ROOT, not 'gf180mcuD/libs.tech/../../outside/fill_all.rb'",
            ),
            (
                "empty_magic",
                FillConfig {
                    generator: Some(Generator::Magic(Box::default())),
                    ..Default::default()
                },
                "FillConfig.magic.tech is empty",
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
            .rlocation(std::env::var("FILL_PROGRAM").expect("FILL_PROGRAM"))
            .expect("fill_program in runfiles");
        let dir = std::env::var_os("TEST_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("fill_main_cli_bad_config");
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
                .arg("--cells=/no/such/cells.binpb")
                .arg("--circuit=/no/such/circuit.binpb")
                .arg("--descriptor=/no/such/pdk.binpb")
                .arg("--pdk-root=/no/such/pdk")
                .arg(format!("--config={}", cfg_path.display()))
                .arg("--klayout=/no/such/klayout")
                .arg("--magic=/no/such/magic")
                .arg(format!("--gds={}", dir.join("out.gds").display()))
                .output()
                .expect("run fill_program");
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
