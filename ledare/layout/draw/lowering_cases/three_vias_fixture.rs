// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Draws and finishes `segment_cases::three_vias` on a PDK with a `single_cuts`
//! statement naming the given vias, writing the finished `Library` (`--cells`)
//! and circuit `Package` (`--circuit`) for
//! `ledare/signoff/redundant_cuts/redundant_cuts_fixtures.py`
//! (proposals/done/layout_in_rust.md, step 17).
//!
//! Test-only binary built on `rows_cases::segment_cases::three_vias`,
//! `lowering_cases::result_of`, and `draw_finishing::checked`, so that
//! `ledare/signoff/redundant_cuts` carries neither Python `Layout` nor
//! `segment_cases.py` / `lowered.py`.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;

use expansion_rust_proto::ledare::stick::Expanded;
use lowering_cases::{Given, first, result_of};
use rows_cases::segment_cases::three_vias;
use rows_cases::single_cut_vias::single_cuts;

const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    pdk: String,
    at: Vec<String>,
    why: String,
    cells: PathBuf,
    circuit: PathBuf,
}

fn parse_utf8(flag: &str, raw: OsString) -> Result<String, String> {
    raw.into_string()
        .map_err(|_| format!("{flag}: value must be valid UTF-8"))
}

fn set_once(slot: &mut Option<OsString>, flag: &str, value: OsString) -> Result<(), String> {
    if slot.is_some() {
        return Err(format!("duplicate flag {flag}"));
    }
    *slot = Some(value);
    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    fn normalize(path: &Path) -> Vec<Component<'_>> {
        let mut out: Vec<Component<'_>> = Vec::new();
        for component in path.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir if matches!(out.last(), Some(Component::Normal(_))) => {
                    out.pop();
                }
                Component::ParentDir if matches!(out.last(), Some(Component::RootDir)) => {}
                other => out.push(other),
            }
        }
        out
    }
    normalize(a) == normalize(b)
}

fn parse_args(argv: &[OsString]) -> Result<Args, String> {
    let mut pdk: Option<OsString> = None;
    let mut at: Vec<String> = Vec::new();
    let mut seen_at: BTreeSet<String> = BTreeSet::new();
    let mut why: Option<OsString> = None;
    let mut cells: Option<OsString> = None;
    let mut circuit: Option<OsString> = None;

    let mut index = 0;
    while index < argv.len() {
        let raw = argv[index].as_bytes();
        let (flag_bytes, value) = match raw.iter().position(|&b| b == b'=') {
            Some(pos) => (
                &raw[..pos],
                OsString::from(OsStr::from_bytes(&raw[pos + 1..])),
            ),
            None => {
                if index + 1 >= argv.len() || argv[index + 1].as_bytes().starts_with(b"--") {
                    let display = String::from_utf8_lossy(raw);
                    return Err(format!("missing value for {display}"));
                }
                index += 1;
                (raw, argv[index].clone())
            }
        };
        index += 1;

        let flag = std::str::from_utf8(flag_bytes)
            .map_err(|_| format!("unknown flag {}", String::from_utf8_lossy(flag_bytes)))?;
        match flag {
            "--pdk" => set_once(&mut pdk, flag, value)?,
            "--why" => set_once(&mut why, flag, value)?,
            "--cells" => set_once(&mut cells, flag, value)?,
            "--circuit" => set_once(&mut circuit, flag, value)?,
            "--at" => {
                let via = parse_utf8(flag, value)?;
                if via.is_empty() {
                    return Err("--at: via name must be non-empty".to_string());
                }
                if !seen_at.insert(via.clone()) {
                    return Err(format!("--at: duplicate via {via}"));
                }
                at.push(via);
            }
            other => return Err(format!("unknown flag {other}")),
        }
    }

    let pdk = parse_utf8(
        "--pdk",
        pdk.ok_or_else(|| "missing required flag --pdk".to_string())?,
    )?;
    if !PDKS.contains(&pdk.as_str()) {
        return Err(format!(
            "--pdk: unsupported PDK {pdk:?} (expected one of {})",
            PDKS.join(", ")
        ));
    }
    if at.is_empty() {
        return Err("missing required flag --at".to_string());
    }
    let why = parse_utf8(
        "--why",
        why.ok_or_else(|| "missing required flag --why".to_string())?,
    )?;
    if why.trim().is_empty() {
        return Err("--why: reason must be non-empty".to_string());
    }
    let cells = PathBuf::from(cells.ok_or_else(|| "missing required flag --cells".to_string())?);
    if cells.as_os_str().is_empty() {
        return Err("--cells: path must be non-empty".to_string());
    }
    let circuit =
        PathBuf::from(circuit.ok_or_else(|| "missing required flag --circuit".to_string())?);
    if circuit.as_os_str().is_empty() {
        return Err("--circuit: path must be non-empty".to_string());
    }
    if same_path(&cells, &circuit) {
        return Err(format!(
            "--cells and --circuit must be distinct paths: {}",
            cells.display()
        ));
    }

    Ok(Args {
        pdk,
        at,
        why,
        cells,
        circuit,
    })
}

fn build(pdk: &str, at: &[String], why: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (mut case, graph) = three_vias(pdk, false);
    let vias: Vec<&str> = at.iter().map(String::as_str).collect();
    let expanded = Expanded {
        statements: vec![single_cuts("link", &vias, why)],
        ..Default::default()
    };
    draw_lowering::state_of(&mut case.placed.drawing, &case.placed.inputs, &expanded)
        .map_err(|refusal| refusal.failure.said())?;

    let request = case.request(&graph, None, &[]);
    let result = result_of(&first(request));
    if let Some(Given::Failure(failure)) = &result.result {
        let message = match &failure.failure {
            Some(
                lowering_rust_proto::ledare::lowering::__buffa::oneof::failure::Failure::Refused(
                    refused,
                ),
            ) => refused.text.clone(),
            _ => format!("lowering failed: {failure:?}"),
        };
        return Err(message);
    }

    case.placed.apply(&result);
    let (checked, failure) =
        draw_finishing::checked(&mut case.placed.drawing, &mut case.placed.inputs);
    if let Some(failure) = failure {
        return Err(failure.said());
    }
    if let Some(refusal) = checked.refusal {
        return Err(refusal);
    }
    let written = checked
        .written
        .ok_or_else(|| "finish produced no output files".to_string())?;
    if let Some(failure) = written.failure {
        return Err(failure.said());
    }

    let cells = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--cells")
        .map(|(_, bytes)| bytes.clone())
        .ok_or_else(|| "finish produced no --cells file".to_string())?;
    let circuit = written
        .files
        .iter()
        .find(|(flag, _)| *flag == "--circuit")
        .map(|(_, bytes)| bytes.clone())
        .ok_or_else(|| "finish produced no --circuit file".to_string())?;
    Ok((cells, circuit))
}

fn main() -> ExitCode {
    let argv: Vec<OsString> = std::env::args_os().skip(1).collect();
    let args = match parse_args(&argv) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("three_vias_fixture: {message}");
            return ExitCode::from(2);
        }
    };
    let (cells, circuit) = match build(&args.pdk, &args.at, &args.why) {
        Ok(built) => built,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = std::fs::write(&args.cells, cells) {
        eprintln!(
            "three_vias_fixture: writing {}: {error}",
            args.cells.display()
        );
        return ExitCode::from(1);
    }
    if let Err(error) = std::fs::write(&args.circuit, circuit) {
        eprintln!(
            "three_vias_fixture: writing {}: {error}",
            args.circuit.display()
        );
        return ExitCode::from(1);
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    use buffa::Message;
    use cell_rust_proto::ledare::{Library, cell::Body};
    use circuit_rust_proto::ledare::Package;
    use parameters_rust_proto::ledare::SingleCuts;

    fn os(items: &[&str]) -> Vec<OsString> {
        items.iter().map(OsString::from).collect()
    }

    #[test]
    fn parse_args_accepts_valid_flags_and_preserves_order() {
        let parsed = parse_args(&os(&[
            "--pdk=gf180mcuD",
            "--at=vq",
            "--at",
            "vp",
            "--why=a reason",
            "--cells=/tmp/c.cells.binpb",
            "--circuit",
            "/tmp/c.circuit.binpb",
        ]))
        .expect("valid args");
        assert_eq!(
            parsed,
            Args {
                pdk: "gf180mcuD".to_string(),
                at: vec!["vq".to_string(), "vp".to_string()],
                why: "a reason".to_string(),
                cells: PathBuf::from("/tmp/c.cells.binpb"),
                circuit: PathBuf::from("/tmp/c.circuit.binpb"),
            }
        );
    }

    #[test]
    fn parse_args_refuses_bad_arguments_with_exact_words() {
        let cases: [(&[&str], &str); 16] = [
            (&["--bogus=1"], "unknown flag --bogus"),
            (&["--pdk"], "missing value for --pdk"),
            (&["--at", "--why=x"], "missing value for --at"),
            (
                &[
                    "--pdk=gf180mcuD",
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=r",
                    "--cells=c",
                    "--circuit=k",
                ],
                "duplicate flag --pdk",
            ),
            (
                &["--at=vp", "--why=r", "--cells=c", "--circuit=k"],
                "missing required flag --pdk",
            ),
            (
                &[
                    "--pdk=other",
                    "--at=vp",
                    "--why=r",
                    "--cells=c",
                    "--circuit=k",
                ],
                "--pdk: unsupported PDK \"other\" (expected one of gf180mcuD, sky130A)",
            ),
            (
                &["--pdk=sky130A", "--why=r", "--cells=c", "--circuit=k"],
                "missing required flag --at",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=",
                    "--why=r",
                    "--cells=c",
                    "--circuit=k",
                ],
                "--at: via name must be non-empty",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--at=vp",
                    "--why=r",
                    "--cells=c",
                    "--circuit=k",
                ],
                "--at: duplicate via vp",
            ),
            (
                &["--pdk=sky130A", "--at=vp", "--cells=c", "--circuit=k"],
                "missing required flag --why",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=   ",
                    "--cells=c",
                    "--circuit=k",
                ],
                "--why: reason must be non-empty",
            ),
            (
                &["--pdk=sky130A", "--at=vp", "--why=r", "--cells=c"],
                "missing required flag --circuit",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=r",
                    "--cells=",
                    "--circuit=k",
                ],
                "--cells: path must be non-empty",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=r",
                    "--cells=c",
                    "--circuit=",
                ],
                "--circuit: path must be non-empty",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=r",
                    "--cells=same.binpb",
                    "--circuit=same.binpb",
                ],
                "--cells and --circuit must be distinct paths: same.binpb",
            ),
            (
                &[
                    "--pdk=sky130A",
                    "--at=vp",
                    "--why=r",
                    "--cells=./same.binpb",
                    "--circuit=same.binpb",
                ],
                "--cells and --circuit must be distinct paths: ./same.binpb",
            ),
        ];
        for (argv, expected) in cases {
            assert_eq!(parse_args(&os(argv)), Err(expected.to_string()), "{argv:?}");
        }
    }

    #[test]
    fn builds_both_variants_on_both_pdks_with_distinct_named_cuts() {
        for (pdk, module) in [
            ("gf180mcuD", "segment_bend_fc79c266e919"),
            ("sky130A", "segment_bend_954b147d49ce"),
        ] {
            let (both_cells, both_circuit) =
                build(pdk, &["vp".to_string(), "vq".to_string()], "a reason")
                    .expect("three_vias_both");
            let (vp_cells, vp_circuit) =
                build(pdk, &["vp".to_string()], "a reason").expect("three_vias_vp");

            assert_eq!(both_circuit, vp_circuit, "{pdk}: same circuit package");
            assert_ne!(both_cells, vp_cells, "{pdk}: seed — different single_cuts");

            let package = Package::decode_from_slice(&both_circuit).expect("decode package");
            assert_eq!(package.top, module, "{pdk}");

            for (label, raw, expected_at) in [
                ("both", &both_cells, vec!["vp", "vq"]),
                ("vp", &vp_cells, vec!["vp"]),
            ] {
                let library = Library::decode_from_slice(raw).expect("decode library");
                assert_eq!(library.pdk, pdk, "{pdk} {label}");
                assert_eq!(library.top, module, "{pdk} {label}");
                assert_eq!(library.cells.len(), 1, "{pdk} {label}");
                let Some(Body::Geometry(geometry)) = &library.cells[0].body else {
                    panic!("{pdk} {label}: expected Geometry cell");
                };
                assert_eq!(
                    geometry.single_cuts,
                    vec![SingleCuts {
                        nets: vec!["link".into()],
                        why: Some("a reason".into()),
                        at: expected_at.iter().map(|&v| v.to_string()).collect(),
                        ..Default::default()
                    }],
                    "{pdk} {label}"
                );
                // The stated vias' cuts, and every cut that a via drew alone
                // on its layer, which vq does unstated too, where the
                // lowering finds no room for its second.
                let mut vias: Vec<&str> = geometry
                    .named_cuts
                    .iter()
                    .map(|cut| cut.via.as_str())
                    .collect();
                vias.sort();
                assert_eq!(vias, ["vp", "vq"], "{pdk} {label}");
            }
        }
    }

    #[test]
    fn refuses_non_via_and_unknown_via_in_whole_words() {
        assert_eq!(
            build("gf180mcuD", &["link.rise".to_string()], "a reason"),
            Err(
                "segment_bend_fc79c266e919: single_cuts(\"link\", at=\"link.rise\", \
                 why='a reason'): link.rise is a wire of the routing, not a via"
                    .to_string()
            )
        );
        let unfound = build(
            "gf180mcuD",
            &["vp".to_string(), "no_such_via".to_string()],
            "a reason",
        );
        assert_eq!(
            unfound,
            Err("segment_bend_fc79c266e919:\n  single_cuts(\"link\", \
                 at=(\"no_such_via\", \"vp\"), why='a reason'): no_such_via is no \
                 routing object of the layout: name the vias as its routing names them, \
                 and again after an edit renames them\n\n\
                 Rows:\nNative frames, left to right, aligned at the middles of rows \
                 r0, r1_lift's rails; gaps between them (nm): (2360,), stated as (2360,):\n\
                 frame 'r0', its axis at x = 0 um:\n  resistors('R0', name='r0', tap='down'): \
                 active x = -0.9 to 0.9 um, y = -1.68 to 6.62 um\n  minimum gaps (nm): ()\n\
                 frame 'r1', its axis at x = 4.48 um:\n  resistors('R1', name='r1', tap='down'): \
                 active x = 3.58 to 5.38 um, y = 9.52 to 17.82 um\n  tap(\"vss\", \
                 name=\"r1_lift\"): active x = 3.42 to 5.54 um, y = -1.67 to -1.31 um\n  \
                 minimum gaps (nm): (10670,)"
                .to_string())
        );
    }
}
