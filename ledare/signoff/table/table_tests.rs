// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A table's parts of its slots, and where it is written (`write`), as
//! table_test.py's MainTest.test_it_writes_the_table_where_output_says held
//! table.py's; the binary run both ways, its exit status, stdout and file,
//! is ledare/tests/known_failure_test's
//! `mismatched_signoff_table_output_test`.

use std::path::PathBuf;

use signoff_table_rust_proto::ledare::signoff::table::Rating;

use super::*;
use crate::lines::{Slot, layout_line, lvs_line, no_spec_line};
use crate::words::UNLISTED;

/// Rules always, Guidelines where a line is of them, each of its slots'
/// listed lines alone, in their order, and each part's heading's counts of
/// them.
#[test]
fn a_processs_parts() {
    let mut guideline = no_spec_line();
    guideline.basis = Basis::GUIDELINE.into();
    guideline.rating = Rating::NOT_OK.into();
    let slots = vec![
        Slot::line(layout_line()),
        Slot::line(Line {
            rating: UNLISTED.into(),
            ..lvs_line(&Default::default())
        }),
        Slot::line(guideline),
        Slot::line(no_spec_line()),
    ];
    let table = process_table("sky130A", &slots);
    assert_eq!(table.parts.len(), 2);
    let checks = |at: usize| -> Vec<&str> {
        table.parts[at]
            .lines
            .iter()
            .map(|l| l.check.as_str())
            .collect()
    };
    assert_eq!(checks(0), ["Layout", "Spec"]);
    assert_eq!(checks(1), ["Spec"]);
    assert_eq!(
        table.parts[1].lines[0].rating.as_known(),
        Some(Rating::NOT_FOLLOWED)
    );
    assert_eq!(
        (
            table.parts[0].summary.as_str(),
            table.parts[1].summary.as_str()
        ),
        ("2 Unchecked", "1 Not followed")
    );
    assert_eq!(
        table.parts[0]
            .counts
            .iter()
            .map(|count| (count.rating.as_known(), count.lines))
            .collect::<Vec<_>>(),
        [(Some(Rating::UNCHECKED), 2)]
    );
    let rules = process_table("sky130A", &slots[..1]);
    assert_eq!(rules.parts.len(), 1);
    assert_eq!(process_table("sky130A", &[]).parts.len(), 1);
}

fn directory(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    let found = root.join(name);
    let _ = std::fs::remove_dir_all(&found);
    std::fs::create_dir_all(&found).expect("made");
    found
}

/// A path from where `bazel run` started, its directories made, the file
/// what would be printed; an absolute path as it is.
#[test]
fn it_writes_the_table_where_output_says() {
    let at = directory("written");
    write(b"table\n", "tables/blocks/toy/toy_signoff.md", Some(&at)).expect("written");
    assert_eq!(
        std::fs::read(at.join("tables/blocks/toy/toy_signoff.md")).expect("read"),
        b"table\n"
    );
    let absolute = at.join("absolute.md");
    write(
        b"x",
        absolute.to_str().expect("UTF-8"),
        Some(Path::new("/nowhere")),
    )
    .expect("written");
    assert_eq!(std::fs::read(&absolute).expect("read"), b"x");
    std::fs::write(at.join("file"), "").expect("written");
    assert_eq!(
        write(b"x", "file/below.md", Some(&at)),
        Err(format!(
            "{}: File exists (os error 17)",
            at.join("file").display()
        ))
    );

    // Non-UTF-8 arguments are refused using lossy U+FFFD with `{:?}` quoting
    // (never `\udcXX` surrogate escapes).
    use std::os::unix::ffi::OsStringExt;
    let nothing = |_: &str| None;
    let bad = OsString::from_vec(b"--block=bad\xff\nline".to_vec());
    assert_eq!(
        run(vec![bad], &nothing, None, Output::Table),
        Err((
            2,
            "\"--block=bad\u{fffd}\\nline\": an argument that isn't UTF-8".to_string()
        ))
    );
}

/// `run` in `Output::Data` mode writes only the `SignoffTable` binary protobuf
/// to `--data` (keeping only `--only-process`), reads `@<execpath>` and
/// exec-path inputs without runfiles, refuses missing `--data` or `--output`
/// (exit 2), and refuses a missing report (exit 1) without writing an output.
#[test]
fn data_mode_writes_protobuf_only_and_reads_exec_paths() {
    use pdk_rust_proto::ledare::Pdk;

    use crate::inputs::runfiles_or_path;

    let at = directory("data_mode");
    let cwd = std::env::current_dir().expect("cwd");
    let rel = |target: &Path| -> String {
        let mut up = PathBuf::new();
        for _ in cwd.components() {
            up.push("..");
        }
        let joined = up.join(target.strip_prefix("/").unwrap_or(target));
        assert!(!joined.is_absolute(), "expected relative path: {joined:?}");
        joined.to_string_lossy().into_owned()
    };
    let pdk_file = |name: &str| {
        let p = at.join(format!("{name}.binpb"));
        std::fs::write(
            &p,
            Pdk {
                name: name.to_string(),
                ..Default::default()
            }
            .encode_to_vec(),
        )
        .expect("written");
        p
    };
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let copy_rf = |var: &str, name: &str| {
        let src = rf
            .rlocation(std::env::var(var).expect(var))
            .expect("in runfiles");
        let dst = at.join(name);
        std::fs::copy(&src, &dst).expect("copied");
        dst
    };
    let matching = copy_rf("SKY130A_MATCHING", "matching.binpb");
    let sky_list = copy_rf("SKY130A_LIST", "sky130A_list.binpb");
    let gf_list = copy_rf("GF180MCUD_LIST", "gf180mcuD_list.binpb");
    let sky = pdk_file("sky130A");
    let gf = pdk_file("gf180mcuD");

    // Args file with two processes, using relative exec-style paths (no runfiles).
    let args_file = at.join("block.args");
    std::fs::write(
        &args_file,
        format!(
            "--block=//blocks/toy:toy\n\
             --list=gf180mcuD|{}\n\
             --list=sky130A|{}\n\
             --process=gf180mcuD\n\
             --matching-config={}\n\
             --descriptor={}\n\
             --process=sky130A\n\
             --matching-config={}\n\
             --descriptor={}\n",
            rel(&gf_list),
            rel(&sky_list),
            rel(&matching),
            rel(&gf),
            rel(&matching),
            rel(&sky),
        ),
    )
    .expect("written");
    let args_rel = rel(&args_file);

    let find = runfiles_or_path();
    let os = |items: &[String]| -> Vec<OsString> { items.iter().map(OsString::from).collect() };

    // Missing --data is refused (exit 2).
    assert_eq!(
        run(
            os(&[
                "--target=//blocks/toy:toy_signoff_table".into(),
                format!("@{args_rel}"),
            ]),
            &find,
            Some(&at),
            Output::Data,
        ),
        Err((2, "give --data".to_string()))
    );

    // --output is refused in Data mode (exit 2).
    assert_eq!(
        run(
            os(&[
                "--target=//blocks/toy:toy_signoff_table".into(),
                "--output=table.md".into(),
                "--data=out.binpb".into(),
                format!("@{args_rel}"),
            ]),
            &find,
            Some(&at),
            Output::Data,
        ),
        Err((
            2,
            "--output isn't taken by signoff_data: give --data".to_string()
        ))
    );

    // Filtering to sky130A writes only sky130A's ProcessTable as binary protobuf.
    let out = at.join("sky130A_data.binpb");
    run(
        os(&[
            "--target=//blocks/toy:toy_signoff_table".into(),
            format!("--data={}", rel(&out)),
            "--only-process=sky130A".into(),
            format!("@{args_rel}"),
        ]),
        &find,
        None,
        Output::Data,
    )
    .expect("data written");
    let decoded =
        SignoffTable::decode_from_slice(&std::fs::read(&out).expect("read")).expect("decoded");
    assert_eq!(decoded.target, "//blocks/toy:toy_signoff_table");
    assert_eq!(decoded.block, "//blocks/toy:toy");
    assert_eq!(decoded.introduction, [crate::render::INTRO]);
    assert_eq!(crate::gate::consistent(&decoded), Vec::<String>::new());
    assert_eq!(decoded.processes.len(), 1);
    assert_eq!(decoded.processes[0].pdk, "sky130A");
    assert_eq!(decoded.processes[0].parts.len(), 1);
    let checks: Vec<&str> = decoded.processes[0].parts[0]
        .lines
        .iter()
        .map(|l| l.check.as_str())
        .collect();
    assert_eq!(checks, ["Layout", "Spec"]);

    // Missing report for a layout block fails (exit 1) and writes no file.
    let broken_args = at.join("broken.args");
    std::fs::write(
        &broken_args,
        format!(
            "--block=//blocks/toy:toy\n\
             --layout\n\
             --list=sky130A|{}\n\
             --process=sky130A\n\
             --matching-config={}\n\
             --descriptor={}\n",
            rel(&sky_list),
            rel(&matching),
            rel(&sky),
        ),
    )
    .expect("written");
    let absent = at.join("should_not_exist.binpb");
    assert_eq!(
        run(
            os(&[
                "--target=//blocks/toy:toy_signoff_table".into(),
                format!("--data={}", rel(&absent)),
                "--only-process=sky130A".into(),
                format!("@{}", rel(&broken_args)),
            ]),
            &find,
            None,
            Output::Data,
        ),
        Err((1, "no report of drc".to_string()))
    );
    assert!(!absent.exists());
}

/// In `Output::Data` with `--only-process`, `SignoffTable.introduction`
/// reflects only the kept PDK's lines: when `sky130A` has a line resting on
/// Ledare's estimate (`rests_on_figure`) and `gf180mcuD` has none, composing
/// both PDKs or `sky130A` alone includes `ESTIMATES_INTRO`, while composing
/// `gf180mcuD` alone emits only `INTRO`.
#[test]
fn only_process_introduction_follows_kept_pdk_lines() {
    use circuit_rust_proto::ledare::{Module, Package};
    use diode_bias_report_rust_proto::ledare::DiodeBiasReport;
    use drc_report_rust_proto::ledare::DrcReport;
    use electromigration_report_rust_proto::ledare::ElectromigrationReport;
    use estimated_figure_rust_proto::ledare::EstimatedFigure;
    use high_voltage_wells_report_rust_proto::ledare::HighVoltageWellsReport;
    use hot_carriers_report_rust_proto::ledare::HotCarriersReport;
    use lvs_report_rust_proto::ledare::LvsReport;
    use matching_report_rust_proto::ledare::MatchingReport;
    use pdk_rust_proto::ledare::Pdk;
    use poly_currents_report_rust_proto::ledare::PolyCurrentsReport;
    use report_rust_proto::ledare::SignoffReport;
    use resistor_currents_report_rust_proto::ledare::ResistorCurrentsReport;
    use symmetry_report_rust_proto::ledare::SymmetryReport;
    use voltages_report_rust_proto::ledare::VoltagesReport;

    use crate::inputs::runfiles_or_path;
    use crate::render::{ESTIMATES_INTRO, INTRO};

    let at = directory("only_process_intro");
    let rf = runfiles::Runfiles::create().expect("runfiles");
    let copy_env = |var: &str, name: &str| {
        let src = rf
            .rlocation(std::env::var(var).expect("env var"))
            .expect("in runfiles");
        let dst = at.join(name);
        std::fs::copy(&src, &dst).expect("copied");
        dst
    };
    let configs = |pdk: &str| -> Vec<(String, PathBuf)> {
        let at = if pdk == "gf180mcuD" {
            "GF180MCUD"
        } else {
            "SKY130A"
        };
        ["SIGNOFF_TOOL", "DRC_JUDGE", "ELECTROMIGRATION", "MATCHING"]
            .iter()
            .map(|kind| {
                let flag = match *kind {
                    "SIGNOFF_TOOL" => "--config=signoff|",
                    "DRC_JUDGE" => "--config=drc|",
                    "ELECTROMIGRATION" => "--config=electromigration|",
                    _ => "--matching-config=",
                };
                // Named apart from the reports below by more than case: a
                // file system that folds case would otherwise have the
                // matching report written over the read-only copy of the
                // matching configuration.
                let path = copy_env(
                    &format!("{at}_{kind}"),
                    &format!("{pdk}_{}_config.binpb", kind.to_lowercase()),
                );
                (flag.to_string(), path)
            })
            .collect()
    };
    let sky_answers = configs("sky130A");
    let gf_answers = configs("gf180mcuD");
    let sky_list = copy_env("SKY130A_LIST", "sky130A_list.binpb");
    let gf_list = copy_env("GF180MCUD_LIST", "gf180mcuD_list.binpb");

    let write_msg = |name: &str, bytes: Vec<u8>| {
        let p = at.join(name);
        std::fs::write(&p, bytes).expect("written");
        p
    };
    let drc_dir = at.join("drc_files");
    std::fs::create_dir_all(&drc_dir).expect("drc_files");

    let process_flags = |pdk: &str, configs: &[(String, PathBuf)]| {
        let cell = "toy".to_string();
        let desc = write_msg(
            &format!("{pdk}_desc.binpb"),
            Pdk {
                name: pdk.to_string(),
                ..Default::default()
            }
            .encode_to_vec(),
        );
        let reports: [(&str, PathBuf); 15] = [
            (
                "drc",
                write_msg(
                    &format!("{pdk}_drc.binpb"),
                    DrcReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            ("drc_files", drc_dir.clone()),
            (
                "lvs",
                write_msg(
                    &format!("{pdk}_lvs.binpb"),
                    LvsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "signoff",
                write_msg(
                    &format!("{pdk}_signoff.binpb"),
                    SignoffReport {
                        cell: cell.clone(),
                        pdk: pdk.to_string(),
                        checked: if pdk == "sky130A" {
                            vec!["well_bias".into()]
                        } else {
                            Vec::new()
                        },
                        estimated: if pdk == "sky130A" {
                            vec![EstimatedFigure {
                                hazard: "well_bias".into(),
                                estimate: "estimated_well_bias".into(),
                                firmness: "Ledare's rough estimate".into(),
                                basis: "another PDK's rule".into(),
                                source: "GF180MCU's LU.9 and LU.10".into(),
                                missing: "SkyWater's latch-up rules are under NDA".into(),
                                held: 1,
                                ..Default::default()
                            }]
                        } else {
                            Vec::new()
                        },
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "matching",
                write_msg(
                    &format!("{pdk}_matching.binpb"),
                    MatchingReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "symmetry",
                write_msg(
                    &format!("{pdk}_symmetry.binpb"),
                    SymmetryReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "electromigration",
                write_msg(
                    &format!("{pdk}_em.binpb"),
                    ElectromigrationReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "voltages",
                write_msg(
                    &format!("{pdk}_voltages.binpb"),
                    VoltagesReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "resistor_currents",
                write_msg(
                    &format!("{pdk}_rc.binpb"),
                    ResistorCurrentsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "preferred_resistor_currents",
                write_msg(
                    &format!("{pdk}_prc.binpb"),
                    ResistorCurrentsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "high_voltage_wells",
                write_msg(
                    &format!("{pdk}_hvw.binpb"),
                    HighVoltageWellsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "poly_currents",
                write_msg(
                    &format!("{pdk}_pc.binpb"),
                    PolyCurrentsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "narrow_poly",
                write_msg(
                    &format!("{pdk}_np.binpb"),
                    PolyCurrentsReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "hot_carriers",
                write_msg(
                    &format!("{pdk}_hc.binpb"),
                    HotCarriersReport {
                        cell: cell.clone(),
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
            (
                "diode_bias",
                write_msg(
                    &format!("{pdk}_db.binpb"),
                    DiodeBiasReport {
                        cell,
                        ..Default::default()
                    }
                    .encode_to_vec(),
                ),
            ),
        ];
        let circuit = write_msg(
            &format!("{pdk}_circuit.binpb"),
            Package {
                top: "toy".into(),
                modules: vec![Module {
                    name: "toy".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }
            .encode_to_vec(),
        );
        let mut lines = vec![
            format!("--process={pdk}"),
            format!("--descriptor={}", desc.display()),
        ];
        for (flag, path) in configs {
            lines.push(format!("{flag}{}", path.display()));
        }
        for (check, path) in reports {
            lines.push(format!("--report={check}|{}", path.display()));
        }
        lines.push(format!("--report=circuit|{}", circuit.display()));
        lines
    };

    let mut args_lines = vec![
        "--block=//blocks/toy:toy".to_string(),
        "--layout".to_string(),
        format!("--list=gf180mcuD|{}", gf_list.display()),
        format!("--list=sky130A|{}", sky_list.display()),
    ];
    args_lines.extend(process_flags("gf180mcuD", &gf_answers));
    args_lines.extend(process_flags("sky130A", &sky_answers));
    let args_file = at.join("two_pdks.args");
    std::fs::write(&args_file, args_lines.join("\n") + "\n").expect("written");

    let find = runfiles_or_path();
    let run_for = |only: Option<&str>, name: &str| -> SignoffTable {
        let out = at.join(name);
        let mut argv = vec![
            OsString::from("--target=//blocks/toy:toy_signoff_table"),
            OsString::from(format!("--data={}", out.display())),
        ];
        if let Some(pdk) = only {
            argv.push(OsString::from(format!("--only-process={pdk}")));
        }
        argv.push(OsString::from(format!("@{}", args_file.display())));
        run(argv, &find, None, Output::Data).expect("data written");
        let decoded =
            SignoffTable::decode_from_slice(&std::fs::read(&out).expect("read")).expect("decoded");
        assert_eq!(crate::gate::consistent(&decoded), Vec::<String>::new());
        decoded
    };

    let both = run_for(None, "both.binpb");
    let sky = run_for(Some("sky130A"), "sky.binpb");
    let gf = run_for(Some("gf180mcuD"), "gf.binpb");

    // Verify sky130A has at least one line resting on Ledare's estimate and
    // gf180mcuD has none (empty reports on gf180mcuD trigger no estimates).
    let has_est = |t: &SignoffTable| {
        t.processes
            .iter()
            .flat_map(|p| &p.parts)
            .flat_map(|part| &part.lines)
            .any(|l| l.rests_on_figure)
    };
    assert!(
        has_est(&sky),
        "sky130A should have a line resting on an estimate"
    );
    assert!(
        !has_est(&gf),
        "gf180mcuD should have no line resting on an estimate"
    );

    assert_eq!(both.introduction, [INTRO, ESTIMATES_INTRO]);
    assert_eq!(sky.introduction, [INTRO, ESTIMATES_INTRO]);
    assert_eq!(gf.introduction, [INTRO]);
}
