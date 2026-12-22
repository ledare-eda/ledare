// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use buffa::encoding::{Tag, WireType, decode_varint};
use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Rect as ProtoRect, Shape, cell};
use circuit_rust_proto::ledare::{
    Device, Module, Mosfet, Netlist, Package, PdkResistor, Polarity, Port, device, module, port,
};
use dut_rust_proto::ledare::dut::{BlockCase, BlockUnderTest, Coupling};
use estimate_part_rust_proto::ledare::{
    Basis, ClassStress, DiffusionStress, EstimatePart, Firmness, MismatchEstimate,
    estimate_part::Fills,
};
use exceptions_rust_proto::ledare::{TakenEstimate as ExceptionTakenEstimate, TakenEstimates};
use extraction_rust_proto::ledare::{
    Extraction,
    extraction::{
        self, Card as ExtractionCard, Device as ExtractionDevice, Point as ExtractionPoint,
        Size as ExtractionSize,
    },
};
use lvs_report_rust_proto::ledare::LvsReport;
use manifest_rust_proto::ledare::{PdkManifest, pdk_manifest::PathKind};
use pdk_rust_proto::ledare::{DeviceClass, MosfetCell, Pdk, ResistorClass};
use process_rust_proto::ledare::spec::{PdkGradients, ProcessGradients};
use quantity_rust_proto::ledare::Quantity;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_report_rust_proto::ledare::spec_report;

use super::{
    build, encode_block_under_test, parse_args, read_gradients, read_taken_estimates, run,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(name: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let base = env::var_os("TEST_TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir);
        let path = base.join(format!("but_test_{name}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn write(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = self.path.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent");
        }
        fs::write(&path, bytes).expect("write fixture file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

use std::env;

fn descriptors_path() -> PathBuf {
    let rf = runfiles::Runfiles::create().expect("create runfiles");
    let key = env::var("BUT_TEST_DESCRIPTORS").expect("BUT_TEST_DESCRIPTORS env var");
    runfiles::rlocation!(rf, &key).expect("resolve descriptors rlocation")
}

fn qty(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn sample_pdk() -> Pdk {
    Pdk {
        name: "testpdk".to_string(),
        grid_nm: 5,
        device_classes: vec![DeviceClass {
            name: "core".to_string(),
            nmos: MessageField::some(MosfetCell {
                cell: "nfet_01v8".to_string(),
                ..Default::default()
            }),
            pmos: MessageField::some(MosfetCell {
                cell: "pfet_01v8".to_string(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        resistor_classes: vec![ResistorClass {
            name: "poly".to_string(),
            cell: "res_poly".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn sample_stress_part() -> EstimatePart {
    EstimatePart {
        name: "estimated_diffusion_stress".to_string(),
        phrase: "diffusion stress".to_string(),
        firmness: EnumValue::from(Firmness::ROUGH),
        basis: EnumValue::from(Basis::OTHER_PDK_FORMULA),
        source: "test source".to_string(),
        missing: "test missing".to_string(),
        fills: Some(Fills::Stress(Box::new(DiffusionStress {
            classes: vec![ClassStress {
                device_class: "core".to_string(),
                polarity: "nmos".to_string(),
                kvth0: MessageField::some(qty(1e-8, "V*m")),
                ku0: MessageField::some(qty(2e-8, "m")),
                wkvth0: MessageField::some(qty(3e-8, "m")),
                wku0: MessageField::some(qty(4e-8, "m")),
                reference: MessageField::some(qty(5e-7, "m")),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn sample_mismatch_part() -> EstimatePart {
    EstimatePart {
        name: "estimated_resistor_mismatch".to_string(),
        phrase: "resistor mismatch".to_string(),
        firmness: EnumValue::from(Firmness::MEASURED),
        basis: EnumValue::from(Basis::OTHER_PDK_FIGURE),
        source: "res source".to_string(),
        missing: "res missing".to_string(),
        fills: Some(Fills::Mismatch(Box::new(MismatchEstimate {
            cell: "res_poly".to_string(),
            coefficient: MessageField::some(qty(1.5, "%*um")),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn resistor_schematic() -> Package {
    Package {
        top: "div".to_string(),
        modules: vec![Module {
            name: "div".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                Port {
                    name: "a".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    ..Default::default()
                },
                Port {
                    name: "b".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    ..Default::default()
                },
                Port {
                    name: "vss".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
                devices: vec![Device {
                    name: "R1".to_string(),
                    kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
                        cell: "res_poly".to_string(),
                        a: "a".to_string(),
                        b: "b".to_string(),
                        body: "vss".to_string(),
                        width_nm: 1000,
                        length_nm: 4000,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn mosfet_schematic() -> Package {
    Package {
        top: "inv".to_string(),
        modules: vec![Module {
            name: "inv".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: vec![
                Port {
                    name: "a".to_string(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    ..Default::default()
                },
                Port {
                    name: "y".to_string(),
                    direction: EnumValue::from(port::Direction::OUTPUT),
                    ..Default::default()
                },
                Port {
                    name: "vss".to_string(),
                    direction: EnumValue::from(port::Direction::INOUT),
                    ..Default::default()
                },
            ],
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".to_string(), "y".to_string(), "vss".to_string()],
                devices: vec![Device {
                    name: "M1".to_string(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        cell: "nfet_01v8".to_string(),
                        polarity: EnumValue::from(Polarity::NMOS),
                        d: "y".to_string(),
                        g: "a".to_string(),
                        s: "vss".to_string(),
                        b: "vss".to_string(),
                        finger_width_nm: 1000,
                        length_nm: 500,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn simple_library(top: &str) -> Library {
    Library {
        top: top.to_string(),
        cells: vec![Cell {
            name: top.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(0, 0, 2000, 3000)),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    net: "a".to_string(),
                    layer: "m1".to_string(),
                    rect: MessageField::some(proto_rect(0, 0, 500, 500)),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

struct FixturePaths {
    manifest: PathBuf,
    circuit: PathBuf,
    params: PathBuf,
    reqs: PathBuf,
    descriptors: PathBuf,
    out: PathBuf,
}

fn write_base_fixture(dir: &TempDir, schematic: &Package) -> FixturePaths {
    let pdk_path = dir.write("pdk.binpb", &sample_pdk().encode_to_vec());
    let facts_path = dir.write(
        "facts.binpb",
        &SimulatorFacts {
            mismatch_cells: vec!["nfet_01v8".to_string()],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let stress_path = dir.write("stress.binpb", &sample_stress_part().encode_to_vec());
    let mismatch_path = dir.write("mismatch.binpb", &sample_mismatch_part().encode_to_vec());

    let mut estimate_read_files = BTreeMap::new();
    estimate_read_files.insert(
        "estimated_diffusion_stress".to_string(),
        stress_path.display().to_string(),
    );
    estimate_read_files.insert(
        "estimated_resistor_mismatch".to_string(),
        mismatch_path.display().to_string(),
    );
    let mut stress_coefficients = BTreeMap::new();
    stress_coefficients.insert(
        "estimated_diffusion_stress".to_string(),
        stress_path.display().to_string(),
    );

    let manifest = PdkManifest {
        name: "testpdk".to_string(),
        path_kind: EnumValue::from(PathKind::EXEC_PATH),
        descriptor: pdk_path.display().to_string(),
        simulator_facts: facts_path.display().to_string(),
        estimate_read_files,
        stress_coefficients,
        ..Default::default()
    };
    let manifest_path = dir.write("manifest.binpb", &manifest.encode_to_vec());
    let circuit_path = dir.write("circuit.binpb", &schematic.encode_to_vec());
    // Valid empty NoParameters and Bare (proto2/edition with optional double).
    let params_path = dir.write("params.binpb", &[]);
    let reqs_path = dir.write("reqs.binpb", &[]);
    let out_path = dir.path.join("out.binpb");
    FixturePaths {
        manifest: manifest_path,
        circuit: circuit_path,
        params: params_path,
        reqs: reqs_path,
        descriptors: descriptors_path(),
        out: out_path,
    }
}

fn base_argv(f: &FixturePaths) -> Vec<String> {
    vec![
        format!("--circuit={}", f.circuit.display()),
        format!("--pdk-manifest={}", f.manifest.display()),
        "--block=//test:blk".to_string(),
        format!("--parameters-file={}", f.params.display()),
        "--parameters-type=ledare.NoParameters".to_string(),
        format!("--requirements-file={}", f.reqs.display()),
        "--requirements-type=ledare.requirements_test.Bare".to_string(),
        format!("--descriptors={}", f.descriptors.display()),
        format!("--out={}", f.out.display()),
    ]
}

fn top_level_field_numbers(bytes: &[u8]) -> Vec<u32> {
    let mut cursor = bytes;
    let mut numbers = Vec::new();
    while !cursor.is_empty() {
        let tag = Tag::decode(&mut cursor).expect("valid tag");
        numbers.push(tag.field_number());
        match tag.wire_type() {
            WireType::Varint => {
                let _ = decode_varint(&mut cursor).expect("valid varint");
            }
            WireType::Fixed64 => {
                cursor = &cursor[8..];
            }
            WireType::LengthDelimited => {
                let len = decode_varint(&mut cursor).expect("valid len") as usize;
                cursor = &cursor[len..];
            }
            WireType::Fixed32 => {
                cursor = &cursor[4..];
            }
            other => panic!("unexpected wire type {other:?}"),
        }
    }
    numbers
}

#[test]
fn parse_args_checks_required_and_extraction_lvs_pair() {
    let err = parse_args(Vec::<String>::new()).unwrap_err();
    assert_eq!(err.to_string(), "--circuit is required");

    let base = vec![
        "--circuit=c.binpb".to_string(),
        "--pdk-manifest".to_string(),
        "m.binpb".to_string(),
        "--block=//a:b".to_string(),
        "--parameters-file=p.binpb".to_string(),
        "--parameters-type=ledare.NoParameters".to_string(),
        "--requirements-file=r.binpb".to_string(),
        "--requirements-type=ledare.NoParameters".to_string(),
        "--descriptors=d.binpb".to_string(),
        "--out=o.binpb".to_string(),
    ];
    let parsed = parse_args(base.clone()).unwrap();
    assert_eq!(parsed.pdk_manifest, PathBuf::from("m.binpb"));

    let mut only_ext = base.clone();
    only_ext.push("--extraction=e.binpb".to_string());
    assert_eq!(
        parse_args(only_ext).unwrap_err().to_string(),
        "--extraction and --lvs go together"
    );

    let mut only_lvs = base.clone();
    only_lvs.push("--lvs=l.binpb".to_string());
    assert_eq!(
        parse_args(only_lvs).unwrap_err().to_string(),
        "--extraction and --lvs go together"
    );

    let mut bad = base;
    bad.push("--bogus=1".to_string());
    assert!(parse_args(bad).unwrap_err().to_string().contains("--bogus"));

    // A flag followed by another flag names itself as lacking a value.
    let missing = vec![
        "--circuit".to_string(),
        "--pdk-manifest=m.binpb".to_string(),
    ];
    assert_eq!(
        parse_args(missing).unwrap_err().to_string(),
        "--circuit requires a value"
    );
}

#[test]
fn read_taken_estimates_refuses_duplicates_across_files() {
    let dir = TempDir::new("taken");
    let first = dir.write(
        "first.binpb",
        &TakenEstimates {
            declined: vec!["est_a".to_string()],
            overridden: vec![ExceptionTakenEstimate {
                estimate: "est_b".to_string(),
                value: 2.0,
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let second = dir.write(
        "second.binpb",
        &TakenEstimates {
            overridden: vec![ExceptionTakenEstimate {
                estimate: "est_a".to_string(),
                value: 1.5,
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );

    let (declined, overrides) = read_taken_estimates(std::slice::from_ref(&first)).unwrap();
    assert!(declined.contains("est_a"));
    assert_eq!(overrides.get("est_b"), Some(&2.0));

    let err = read_taken_estimates(&[first, second.clone()]).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!("{} takes est_a more than once", second.display())
    );
}

#[test]
fn unknown_taken_estimate_formats_block_and_pdk() {
    let dir = TempDir::new("bad_taken");
    let f = write_base_fixture(&dir, &resistor_schematic());
    let taken = dir.write(
        "taken.binpb",
        &TakenEstimates {
            declined: vec!["no_such_estimate".to_string()],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut argv = base_argv(&f);
    argv.push(format!("--taken-estimates={}", taken.display()));
    let err = run(argv).unwrap_err();
    assert_eq!(
        err.to_string(),
        "//test:blk on testpdk: no_such_estimate is no estimate that the run loaded; it loaded none"
    );
}

#[test]
fn unverified_lvs_fails_with_not_simulated_before_bad_requirements() {
    let dir = TempDir::new("unverified_lvs");
    let f = write_base_fixture(&dir, &resistor_schematic());
    // Write a requirements file that would fail required-field checks if reached.
    let bad_reqs = dir.write("bad_reqs.binpb", &[]);
    let lvs_path = dir.write(
        "lvs.binpb",
        &LvsReport {
            cell: "div".to_string(),
            netlists_match: false,
            properties_match: false,
            result: "circuits do not match".to_string(),
            gds_sha256: "abc".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let ext_path = dir.write(
        "ext.binpb",
        &Extraction {
            subcircuit: "div".to_string(),
            gds_sha256: "abc".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let argv = vec![
        format!("--circuit={}", f.circuit.display()),
        format!("--pdk-manifest={}", f.manifest.display()),
        "--block=//test:div".to_string(),
        format!("--parameters-file={}", f.params.display()),
        "--parameters-type=ledare.NoParameters".to_string(),
        format!("--requirements-file={}", bad_reqs.display()),
        "--requirements-type=ledare.requirements_test.Requirements".to_string(),
        format!("--descriptors={}", f.descriptors.display()),
        format!("--extraction={}", ext_path.display()),
        format!("--lvs={}", lvs_path.display()),
        format!("--out={}", f.out.display()),
    ];
    let err = run(argv).unwrap_err();
    assert_eq!(
        err.to_string(),
        "Not simulated: the layout of div doesn't pass LVS (circuits do not match), so its \
         extracted netlist doesn't describe the block. See //test:div_testpdk_lvs for netgen's \
         report."
    );
}

#[test]
fn wrong_cells_top_fails_with_dut_words() {
    let dir = TempDir::new("wrong_top");
    let f = write_base_fixture(&dir, &resistor_schematic());
    let cells = dir.write("cells.binpb", &simple_library("other").encode_to_vec());
    let mut argv = base_argv(&f);
    argv.push(format!("--cells={}", cells.display()));
    let err = run(argv).unwrap_err();
    assert_eq!(
        err.to_string(),
        format!(
            "{} has the cells of other, not of the block's schematic, div",
            cells.display()
        )
    );
}

#[test]
fn unplaceable_extracted_fingers_fail_with_places_case_words() {
    let dir = TempDir::new("unplaceable");
    let f = write_base_fixture(&dir, &mosfet_schematic());
    // Library has no finger records for M1, while extraction has an X1 MOSFET card + point.
    let cells = dir.write("cells.binpb", &simple_library("inv").encode_to_vec());
    let lvs_path = dir.write(
        "lvs.binpb",
        &LvsReport {
            cell: "inv".to_string(),
            netlists_match: true,
            properties_match: true,
            gds_sha256: "deadbeef".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let ext_path = dir.write(
        "ext.binpb",
        &Extraction {
            subcircuit: "inv".to_string(),
            ports: vec!["a".to_string(), "y".to_string(), "vss".to_string()],
            gds_sha256: "deadbeef".to_string(),
            cards: vec![ExtractionCard {
                name: "X1".to_string(),
                element: Some(extraction::card::Element::Device(Box::new(
                    ExtractionDevice {
                        nets: vec![
                            "y".to_string(),
                            "a".to_string(),
                            "vss".to_string(),
                            "vss".to_string(),
                        ],
                        cell: "nfet_01v8".to_string(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            points: vec![ExtractionPoint {
                device: "X1".to_string(),
                x_nm: 100,
                y_nm: 200,
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut argv = base_argv(&f);
    argv.push(format!("--cells={}", cells.display()));
    argv.push(format!("--extraction={}", ext_path.display()));
    argv.push(format!("--lvs={}", lvs_path.display()));
    let err = run(argv).unwrap_err();
    assert!(
        err.to_string().starts_with(
            "can't match the extracted transistors to the drawn fingers of inv_extracted: "
        ),
        "unexpected error: {err}"
    );
}

#[test]
fn stress_coefficients_fallback_and_fixture_annotations_and_gradients() {
    let dir = TempDir::new("full_passive");
    let f = write_base_fixture(&dir, &resistor_schematic());
    let cells = dir.write("cells.binpb", &simple_library("div").encode_to_vec());
    let lvs_path = dir.write(
        "lvs.binpb",
        &LvsReport {
            cell: "div".to_string(),
            netlists_match: true,
            properties_match: true,
            gds_sha256: "cafe".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let ext_path = dir.write(
        "ext.binpb",
        &Extraction {
            subcircuit: "div".to_string(),
            ports: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
            gds_sha256: "cafe".to_string(),
            cards: vec![ExtractionCard {
                name: "XR1".to_string(),
                element: Some(extraction::card::Element::Device(Box::new(
                    ExtractionDevice {
                        nets: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
                        cell: "res_poly".to_string(),
                        size: MessageField::some(ExtractionSize {
                            width_nm: 1000,
                            length_nm: 4000,
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );

    // ProcessGradients with non-canonical unit (mV/mm -> V/m).
    let mut pdks = BTreeMap::new();
    pdks.insert(
        "testpdk".to_string(),
        PdkGradients {
            threshold_gradient: MessageField::some(qty(10.0, "mV/mm")),
            current_factor_gradient: MessageField::some(qty(1.0, "%/mm")),
            ..Default::default()
        },
    );
    let proc_path = dir.write(
        "process.binpb",
        &ProcessGradients {
            pdks,
            ..Default::default()
        }
        .encode_to_vec(),
    );

    // 1. Pre-layout without --cells and without --stress-estimate:
    //    - fixture.annotated is empty
    //    - cases is empty (the determinism case was dropped in step 2)
    //    - cells still populated via manifest.stress_coefficients fallback!
    let pre_args = parse_args(base_argv(&f)).unwrap();
    let pre = build(&pre_args).unwrap();
    assert!(pre.dut.annotated.is_empty());
    assert!(pre.cases.is_empty());
    assert_eq!(pre.cells.len(), 1);
    assert_eq!(pre.cells[0].cell, "nfet_01v8");
    assert_eq!(
        pre.report.netlist,
        EnumValue::from(spec_report::Netlist::SCHEMATIC)
    );

    // 2. Post-layout with --cells, --mismatch-estimate, --stress-estimate (declined -> 0.0),
    //    and --process-data:
    let taken_path = dir.write(
        "taken.binpb",
        &TakenEstimates {
            declined: vec!["estimated_diffusion_stress".to_string()],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut post_argv = base_argv(&f);
    post_argv.push("--mismatch-estimate=estimated_resistor_mismatch".to_string());
    post_argv.push("--stress-estimate=estimated_diffusion_stress".to_string());
    post_argv.push(format!("--taken-estimates={}", taken_path.display()));
    post_argv.push(format!("--cells={}", cells.display()));
    post_argv.push(format!("--extraction={}", ext_path.display()));
    post_argv.push(format!("--lvs={}", lvs_path.display()));
    post_argv.push(format!("--process-data={}", proc_path.display()));

    run(post_argv).unwrap();
    let written = fs::read(&f.out).unwrap();
    let decoded: BlockUnderTest = build_decode::decode(&written).unwrap();
    assert_eq!(decoded.cases.len(), 1);
    assert_eq!(decoded.cases[0].name, "Places");
    assert_eq!(decoded.cases[0].test, "places");
    assert_eq!(decoded.dut.annotated.len(), 1);
    let ann = &decoded.dut.annotated[0];
    assert_eq!(ann.module, "div_extracted");
    // Empty places is still explicitly set (matching protocol.py's SetInParent).
    assert!(ann.places.is_set());
    assert!(ann.places.places.is_empty());
    assert!(ann.units.is_set());
    assert_eq!(ann.units.units.len(), 1);
    assert_eq!(ann.units.units[0].instance, "XR1");
    assert_eq!(ann.stress_scale, Some(0.0));
    assert!(ann.schematic.is_set());
    assert_eq!(decoded.threshold_gradient.value, Some(10.0));
    assert_eq!(decoded.threshold_gradient.unit.as_deref(), Some("V/m"));
    assert_eq!(decoded.current_factor_gradient.value, Some(1.0));
    assert_eq!(
        decoded.current_factor_gradient.unit.as_deref(),
        Some("%/mm")
    );
    assert!(decoded.area.is_set());
    assert!(decoded.width.is_set());
    assert_eq!(decoded.taken.len(), 1);
    assert_eq!(decoded.taken[0].name, "estimated_resistor_mismatch");

    // Missing PDK in ProcessGradients is refused.
    assert!(
        read_gradients(Path::new(&proc_path), "unknown_pdk")
            .unwrap_err()
            .to_string()
            .contains("no gradients for PDK unknown_pdk")
    );
}

#[test]
fn encode_block_under_test_writes_fields_in_ascending_number_order_with_upb_coupling() {
    let mut aggressors = BTreeMap::new();
    aggressors.insert("clk".to_string(), qty(1e-15, "F"));
    aggressors.insert("clkb".to_string(), qty(2e-15, "F"));
    let mut coupling = BTreeMap::new();
    coupling.insert(
        "out".to_string(),
        Coupling {
            aggressors: aggressors.clone(),
            ..Default::default()
        },
    );
    coupling.insert(
        "out_b".to_string(),
        Coupling {
            aggressors,
            ..Default::default()
        },
    );

    let msg = BlockUnderTest {
        pdk: MessageField::some(sample_pdk()),
        parameters: vec![1, 2, 3],
        requirements: vec![4, 5],
        area: MessageField::some(qty(1e-10, "m^2")),
        threshold_gradient: MessageField::some(qty(10.0, "V/m")),
        current_factor_gradient: MessageField::some(qty(1.0, "%/mm")),
        cases: vec![BlockCase {
            name: "Places".to_string(),
            test: "places".to_string(),
            ..Default::default()
        }],
        width: MessageField::some(qty(1e-5, "m")),
        schematic: MessageField::some(resistor_schematic()),
        coupling: coupling.clone(),
        facts: MessageField::some(SimulatorFacts {
            mismatch_cells: vec!["nfet_01v8".to_string()],
            ..Default::default()
        }),
        taken: vec![simulations_rust_proto::ledare::sim::TakenEstimate {
            name: "est".to_string(),
            declined: false,
            ..Default::default()
        }],
        ..Default::default()
    };

    let bytes = encode_block_under_test(msg);
    let field_numbers = top_level_field_numbers(&bytes);
    // Non-decreasing field numbers with field 15 strictly between 14 and 17.
    for pair in field_numbers.windows(2) {
        assert!(
            pair[0] <= pair[1],
            "wire fields out of order: {field_numbers:?}"
        );
    }
    assert_eq!(
        field_numbers,
        vec![1, 3, 4, 9, 10, 11, 12, 13, 14, 15, 15, 17, 18]
    );

    // Check upb map ordering inside field 15: "out_b" precedes "out", and
    // "clkb" precedes "clk".
    let coupling_bytes = dut_records::coupling::coupling_field_bytes(&coupling);
    let pos_out_b = coupling_bytes
        .windows(5)
        .position(|w| w == b"out_b")
        .expect("out_b present");
    let pos_out = coupling_bytes
        .windows(4)
        .position(|w| w == b"\x03out")
        .expect("out present");
    assert!(pos_out_b < pos_out, "upb order puts 'out_b' before 'out'");

    let pos_clkb = coupling_bytes
        .windows(4)
        .position(|w| w == b"clkb")
        .expect("clkb present");
    let pos_clk = coupling_bytes
        .windows(4)
        .position(|w| w == b"\x03clk")
        .expect("clk present");
    assert!(pos_clkb < pos_clk, "upb order puts 'clkb' before 'clk'");
}

#[test]
fn parse_args_validates_dut_circuit_stress_scale_and_no_flags() {
    let base = vec![
        "--circuit=c.binpb".to_string(),
        "--pdk-manifest=m.binpb".to_string(),
        "--block=//a:b".to_string(),
        "--parameters-file=p.binpb".to_string(),
        "--parameters-type=ledare.NoParameters".to_string(),
        "--requirements-file=r.binpb".to_string(),
        "--requirements-type=ledare.NoParameters".to_string(),
        "--descriptors=d.binpb".to_string(),
        "--out=o.binpb".to_string(),
    ];

    // --dut-circuit without --lvs, with --stress-scale, --attach-schematic, and boolean flags.
    let mut ok = base.clone();
    ok.extend([
        "--dut-circuit=dut.binpb".to_string(),
        "--stress-scale=0.5".to_string(),
        "--attach-schematic".to_string(),
        "--no-cases".to_string(),
        "--no-coupling".to_string(),
        "--no-area".to_string(),
    ]);
    let parsed = parse_args(ok).unwrap();
    assert_eq!(parsed.dut_circuit, Some(PathBuf::from("dut.binpb")));
    assert_eq!(parsed.stress_scale, Some(0.5));
    assert!(parsed.attach_schematic);
    assert!(parsed.no_cases);
    assert!(parsed.no_coupling);
    assert!(parsed.no_area);

    // --dut-circuit with --lvs is refused (changed circuits are LVS-free).
    let mut with_lvs = base.clone();
    with_lvs.extend([
        "--dut-circuit=dut.binpb".to_string(),
        "--lvs=l.binpb".to_string(),
    ]);
    assert_eq!(
        parse_args(with_lvs).unwrap_err().to_string(),
        "--dut-circuit and --lvs are mutually exclusive"
    );

    // --extraction with --lvs and --stress-scale is allowed.
    let mut ext_scale = base.clone();
    ext_scale.extend([
        "--extraction=e.binpb".to_string(),
        "--lvs=l.binpb".to_string(),
        "--stress-scale=0.5".to_string(),
    ]);
    let parsed = parse_args(ext_scale).unwrap();
    assert_eq!(parsed.stress_scale, Some(0.5));

    // --dut-circuit and --extraction are mutually exclusive.
    let mut both = base.clone();
    both.extend([
        "--dut-circuit=dut.binpb".to_string(),
        "--extraction=e.binpb".to_string(),
        "--lvs=l.binpb".to_string(),
    ]);
    assert_eq!(
        parse_args(both).unwrap_err().to_string(),
        "--dut-circuit and --extraction are mutually exclusive"
    );

    // --stress-scale requires --dut-circuit or --extraction.
    let mut no_dut = base.clone();
    no_dut.push("--stress-scale=1.0".to_string());
    assert_eq!(
        parse_args(no_dut).unwrap_err().to_string(),
        "--stress-scale requires --dut-circuit or --extraction"
    );

    // --attach-schematic requires --dut-circuit.
    let mut bad_attach = base.clone();
    bad_attach.push("--attach-schematic".to_string());
    assert_eq!(
        parse_args(bad_attach).unwrap_err().to_string(),
        "--attach-schematic requires --dut-circuit"
    );

    // --stress-scale and --stress-estimate are mutually exclusive.
    let mut conflict = base.clone();
    conflict.extend([
        "--dut-circuit=dut.binpb".to_string(),
        "--stress-scale=1.0".to_string(),
        "--stress-estimate=est".to_string(),
    ]);
    assert_eq!(
        parse_args(conflict).unwrap_err().to_string(),
        "--stress-scale and --stress-estimate are mutually exclusive"
    );

    // Invalid or negative --stress-scale refused.
    for bad_scale in ["abc", "-0.1", "nan", "inf"] {
        let mut argv = base.clone();
        argv.extend([
            "--dut-circuit=dut.binpb".to_string(),
            format!("--stress-scale={bad_scale}"),
        ]);
        assert!(parse_args(argv).is_err(), "expected error for {bad_scale}");
    }

    // Boolean flags refuse inline values.
    for flag in [
        "--attach-schematic",
        "--no-cases",
        "--no-coupling",
        "--no-area",
    ] {
        let mut argv = base.clone();
        argv.push(format!("{flag}=1"));
        assert_eq!(
            parse_args(argv).unwrap_err().to_string(),
            format!("{flag} takes no value")
        );
    }
}

#[test]
fn dut_circuit_without_lvs_and_no_flags_and_stress_scale() {
    use circuit_rust_proto::ledare::cards::{Card, Device as CardDevice, card};
    use circuit_rust_proto::ledare::{Cards, Module, Package, module};
    use extraction_rust_proto::ledare::{
        Extraction,
        extraction::{Card as ExtCard, Device as ExtDevice, card as ext_card},
    };

    let dir = TempDir::new("dut_circuit");
    let schematic = resistor_schematic();
    let f = write_base_fixture(&dir, &schematic);

    // A derived Cards module (like sky130_overlap_sensitivity), with no LVS
    // and no --attach-schematic: fixture.annotated stays empty.
    let derived_pkg = Package {
        top: "div_derived".to_string(),
        modules: vec![Module {
            name: "div_derived".to_string(),
            kind: EnumValue::from(module::Kind::MANUFACTURABLE),
            ports: schematic.modules[0].ports.clone(),
            body: Some(module::Body::Cards(Box::new(Cards {
                cards: vec![Card {
                    name: "XR1".to_string(),
                    element: Some(card::Element::Device(Box::new(CardDevice {
                        nets: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
                        cell: "res_poly".to_string(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let derived_path = dir.write("derived.binpb", &derived_pkg.encode_to_vec());

    let mut plain_argv = base_argv(&f);
    plain_argv.extend([
        format!("--dut-circuit={}", derived_path.display()),
        "--no-cases".to_string(),
        "--no-coupling".to_string(),
    ]);
    let plain_built = build(&parse_args(plain_argv).unwrap()).unwrap();
    assert_eq!(plain_built.dut.testbench.top, "div_derived");
    assert_eq!(plain_built.schematic.top, "div");
    assert_eq!(
        plain_built.report.netlist,
        EnumValue::from(spec_report::Netlist::SCHEMATIC)
    );
    assert!(!plain_built.report.lvs.is_set());
    assert!(plain_built.cases.is_empty());
    assert!(plain_built.coupling.is_empty());
    assert!(
        plain_built.dut.annotated.is_empty(),
        "without --attach-schematic or --stress-scale, fixture.annotated should be empty"
    );

    // With --attach-schematic and --stress-scale=0.5 (like a diagnostic copy
    // whose original Block carried a source schematic and recorded stress scale).
    let mut argv = base_argv(&f);
    argv.extend([
        format!("--dut-circuit={}", derived_path.display()),
        "--attach-schematic".to_string(),
        "--stress-scale=0.5".to_string(),
        "--no-cases".to_string(),
        "--no-coupling".to_string(),
    ]);
    let args = parse_args(argv).unwrap();
    let built = build(&args).unwrap();
    assert_eq!(built.dut.annotated.len(), 1);
    let ann = &built.dut.annotated[0];
    assert_eq!(ann.module, "div_derived");
    assert_eq!(ann.stress_scale, Some(0.5));
    assert!(ann.schematic.is_set());
    assert_eq!(ann.schematic.top, "div");
    assert!(!ann.places.is_set());
    assert!(!ann.units.is_set());

    // Verified extraction with --lvs and --stress-scale=0.25 sets EXTRACTED and
    // preserves the recorded stress scale.
    let ext_path = dir.write(
        "extraction.binpb",
        &Extraction {
            subcircuit: "div".to_string(),
            ports: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
            gds_sha256: "cafe".to_string(),
            cards: vec![ExtCard {
                name: "XR1".to_string(),
                element: Some(ext_card::Element::Device(Box::new(ExtDevice {
                    nets: vec!["a".to_string(), "b".to_string(), "vss".to_string()],
                    cell: "res_poly".to_string(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let lvs_path = dir.write(
        "lvs.binpb",
        &LvsReport {
            cell: "div".to_string(),
            netlists_match: true,
            properties_match: true,
            gds_sha256: "cafe".to_string(),
            ..Default::default()
        }
        .encode_to_vec(),
    );
    let mut with_ext = base_argv(&f);
    with_ext.extend([
        format!("--extraction={}", ext_path.display()),
        format!("--lvs={}", lvs_path.display()),
        "--stress-scale=0.25".to_string(),
        "--no-cases".to_string(),
        "--no-coupling".to_string(),
    ]);
    let extracted_built = build(&parse_args(with_ext).unwrap()).unwrap();
    assert_eq!(
        extracted_built.report.netlist,
        EnumValue::from(spec_report::Netlist::EXTRACTED)
    );
    assert!(extracted_built.report.lvs.is_set());
    assert_eq!(extracted_built.report.lvs.gds_sha256, "cafe");
    assert_eq!(extracted_built.dut.annotated.len(), 1);
    assert_eq!(extracted_built.dut.annotated[0].stress_scale, Some(0.25));
    assert!(extracted_built.dut.annotated[0].schematic.is_set());

    // --no-area suppresses area and width even when --cells is passed.
    let cells = dir.write("cells.binpb", &simple_library("div").encode_to_vec());
    let mut no_area = base_argv(&f);
    no_area.extend([
        format!("--cells={}", cells.display()),
        "--no-area".to_string(),
        "--no-cases".to_string(),
        "--no-coupling".to_string(),
    ]);
    let built_no_area = build(&parse_args(no_area).unwrap()).unwrap();
    assert!(!built_no_area.area.is_set());
    assert!(!built_no_area.width.is_set());
    assert_eq!(built_no_area.dut.annotated.len(), 1);
    assert!(built_no_area.dut.annotated[0].places.is_set());

    // --stress-scale on a Netlist --dut-circuit is refused.
    let mut bad_netlist = base_argv(&f);
    bad_netlist.extend([
        format!("--dut-circuit={}", f.circuit.display()),
        "--stress-scale=1.0".to_string(),
    ]);
    assert_eq!(
        build(&parse_args(bad_netlist).unwrap())
            .unwrap_err()
            .to_string(),
        "--stress-scale requires a module of cards"
    );
}
