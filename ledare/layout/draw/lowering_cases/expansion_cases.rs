//! Reusable Rust harness for the Stick expansion lowering cases ported from
//! `ledare/layout/stick/expansion/lowered_test.py`
//! (`proposals/layout_in_rust.md`, step 17, MRs E2–E5).
//!
//! Each fixture is expanded by `stick_declarations` and `stick_expand` on the
//! test block (`block`), its inputs loaded by production `draw_arguments::parse`
//! and `draw_inputs::read`, its rows placed by `rows_placing::placement` and
//! `draw_rows::placed`, its lowering driven through production
//! `draw_lowering::lowered` (wrapped in `lowering_cases::record_lowered_requests`
//! so the parity gate compares the exact requests production sends) and
//! `draw_lowering::applied::applied`, and held byte-for-byte to the base Python
//! recordings by `lowering_cases::gate::run`.

#![allow(
    dead_code,
    reason = "harness helpers are shared across expansion_e2..e5 and parity binaries"
)]

pub mod expansion_e2;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::{Package, Port, port};
use declarations_rust_proto::ledare::procedural::{
    DeclaredIntent, DeclaredPort, Pair, declared_intent,
};
use draw_inputs::Inputs;
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::record_lowered_requests;
use lowering_rust_proto::ledare::lowering;
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows as placed_rows;
use placement_rust_proto::ledare::rows::Placed;
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::declared::{ground, input, output};
use rows_cases::descriptor;

pub const EXPANSION_MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";
pub const EXPANSION_PDKS: &str = "gf180mcuD,sky130A";
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// All E2 cases by base Python test ID, for `expansion_e2_parity`.
pub fn e2_cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    expansion_e2::cases()
}

/// A runfile resolved via the environment variable `var` (`$(rlocationpath ...)`).
pub fn runfile(var: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(var).unwrap_or_else(|_| panic!("env var {var} unset"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

/// Path to `fixtures/<name>.stk` in `//ledare/layout/stick/expansion:lowered_fixtures`.
pub fn fixture_path(name: &str) -> PathBuf {
    let anchor = runfile("EXPANSION_FIXTURE_ANCHOR");
    let path = anchor
        .parent()
        .expect("fixture anchor parent")
        .join(format!("{name}.stk"));
    assert!(path.exists(), "fixture not found: {}", path.display());
    path
}

/// Temporary working directory cleaned up on drop.
pub struct WorkDir(pub PathBuf);

impl WorkDir {
    pub fn new(tag: &str) -> WorkDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!(
            "expansion_cases.{tag}.{}.{call}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("work directory");
        WorkDir(dir)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Extra mirrored pairs declared for specific fixtures (`lowered_test.py::_PAIRS`).
pub fn pairs_of(fixture: &str) -> &'static [(&'static str, &'static str)] {
    match fixture {
        "gates_facing_mirrored" => &[("MA", "MB"), ("MC", "MD")],
        "frames_mirrored" => &[("MA", "MB")],
        _ => &[],
    }
}

fn bias(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INPUT.into(),
            role: port::Role::BIAS.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn supply(name: &str) -> DeclaredPort {
    DeclaredPort {
        port: MessageField::some(Port {
            name: name.into(),
            direction: port::Direction::INOUT.into(),
            role: port::Role::SUPPLY.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn mirrored_intent(a: &str, b: &str) -> DeclaredIntent {
    DeclaredIntent {
        intent: Some(declared_intent::Intent::Mirrored(Box::new(Pair {
            a: a.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn mos_pins(d: &str, g: &str, s: &str, b: &str) -> BTreeMap<String, Connected> {
    [("d", d), ("g", g), ("s", s), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn res_pins(a: &str, b: &str, body: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b), ("body", body)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn cap_pins(a: &str, b: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

/// The test block of `lowered_test.py::block`: M0, M9, M1, M2, M3, M4,
/// MA..MD, R1, R2, C1, with `Mirrored(("M1", "M2"))` when `mirrored` and any
/// extra `pairs`.
pub fn block(desc: PdkDescriptor, mirrored: bool, pairs: &[(&str, &str)]) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let core = classes.device_class("core").expect("core");
    let nmos = core
        .nmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
        })
        .expect("nmos 2um/500nm f=2");
    let pmos = core
        .pmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
        })
        .expect("pmos 2um/500nm f=2");
    let m9 = core
        .nmos(MosfetSize {
            width_nm: 1000.into(),
            length_nm: 500,
            fingers: 1,
            multiplier: 1,
        })
        .expect("nmos 1um/500nm f=1");
    let unit = classes
        .resistor_class("poly_high")
        .expect("poly_high")
        .resistor(2000, None, 1)
        .expect("resistor 2um");
    let cap = classes
        .capacitor_class("mim")
        .expect("mim")
        .capacitor(5000, 5000, 1)
        .expect("cap 5um x 5um");

    let mut netlist = Netlist::default();
    netlist
        .place_device("M0", nmos.clone(), &mos_pins("tail", "bias", "vss", "vss"))
        .expect("M0");
    netlist
        .place_device("M9", m9, &mos_pins("tail", "bias", "vss", "vss"))
        .expect("M9");
    netlist
        .place_device("M1", nmos.clone(), &mos_pins("outn", "inp", "tail", "vss"))
        .expect("M1");
    netlist
        .place_device("M2", nmos.clone(), &mos_pins("outp", "inn", "tail", "vss"))
        .expect("M2");
    netlist
        .place_device("M3", pmos.clone(), &mos_pins("outn", "outn", "vdd", "vdd"))
        .expect("M3");
    netlist
        .place_device("M4", pmos, &mos_pins("outp", "outn", "vdd", "vdd"))
        .expect("M4");
    for (name, drain) in [
        ("MA", "outp"),
        ("MB", "outn"),
        ("MC", "outp"),
        ("MD", "outn"),
    ] {
        netlist
            .place_device(name, nmos.clone(), &mos_pins(drain, "bias", "vss", "vss"))
            .expect(name);
    }
    netlist
        .place_device("R1", unit.clone(), &res_pins("outp", "mid", "vss"))
        .expect("R1");
    netlist
        .place_device("R2", unit, &res_pins("mid", "vss", "vss"))
        .expect("R2");
    netlist
        .place_device("C1", cap, &cap_pins("outp", "vss"))
        .expect("C1");

    if mirrored {
        let expanded =
            procedural_finish::intents::expand(&mirrored_intent("M1", "M2")).expect("M1/M2");
        netlist.add_intents(&expanded);
    }
    for &(a, b) in pairs {
        let expanded = procedural_finish::intents::expand(&mirrored_intent(a, b)).expect("pair");
        netlist.add_intents(&expanded);
    }
    netlist
        .build(
            "stick_lowered",
            &[
                input("inp"),
                input("inn"),
                bias("bias"),
                output("outp"),
                output("outn"),
                output("mid"),
                supply("vdd"),
                ground("vss"),
            ],
        )
        .expect("stick_lowered")
}

fn write_variant(work: &Path, pdk_name: &str, desc: &PdkDescriptor, package: &Package) -> String {
    let params_file = work.join("parameters.binpb");
    let params_text_file = work.join("parameters.txtpb");
    let circuit_file = work.join("circuit.binpb");
    let images_file = work.join("images.binpb");
    let pdk_file = work.join("pdk.binpb");
    std::fs::write(&params_file, b"").expect("write parameters");
    std::fs::write(
        &params_text_file,
        format!(
            "# proto-file: ledare/layout/stick/expansion/expansion_test.proto\n\
             # proto-message: {EXPANSION_MESSAGE}\n"
        ),
    )
    .expect("write parameters.txtpb");
    std::fs::write(&circuit_file, package.encode_to_vec()).expect("write circuit");
    // lowered_test.py passes empty net images (`b""`).
    std::fs::write(&images_file, b"").expect("write images");
    std::fs::write(&pdk_file, desc.encode_to_vec()).expect("write pdk");
    format!(
        "--variant=fixture:{pdk_name}:{}:{}:{}:{}",
        params_file.display(),
        circuit_file.display(),
        images_file.display(),
        pdk_file.display(),
    )
}

fn read_inputs(
    work: &Path,
    pdk_name: &str,
    diagram_path: &Path,
    decl_path: &Path,
    stmt_path: &Path,
) -> Inputs {
    let argv: Vec<OsString> = vec![
        "draw".into(),
        "--block=fixture".into(),
        "--variant=fixture".into(),
        format!("--pdk={pdk_name}").into(),
        format!(
            "--descriptors={}",
            runfile("EXPANSION_DESCRIPTORS").display()
        )
        .into(),
        format!("--pdks={EXPANSION_PDKS}").into(),
        format!(
            "--parameters-text={}",
            work.join("parameters.txtpb").display()
        )
        .into(),
        format!("--parameters={}", work.join("parameters.binpb").display()).into(),
        format!("--circuit-in={}", work.join("circuit.binpb").display()).into(),
        format!("--pdk-descriptor={}", work.join("pdk.binpb").display()).into(),
        format!("--diagram={}", diagram_path.display()).into(),
        format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()).into(),
        format!("--images={}", work.join("images.binpb").display()).into(),
        format!("--declarations={}", decl_path.display()).into(),
        format!("--statements={}", stmt_path.display()).into(),
        format!("--rows={}", work.join("rows.binpb").display()).into(),
        format!("--expanded={}", work.join("expanded.binpb").display()).into(),
        format!("--gds={}", work.join("out.gds").display()).into(),
        format!("--cells={}", work.join("out.cells.binpb").display()).into(),
        format!("--drawing={}", work.join("out.drawing.binpb").display()).into(),
        format!(
            "--drawn-circuit={}",
            work.join("out.drawn_circuit.binpb").display()
        )
        .into(),
        format!("--circuit={}", work.join("out.circuit.binpb").display()).into(),
    ];
    let arguments = draw_arguments::parse(&argv)
        .unwrap_or_else(|r| panic!("draw_arguments::parse failed: {}", r.words()));
    draw_inputs::read(&arguments)
        .unwrap_or_else(|f| panic!("draw_inputs::read failed: {}", f.said()))
}

fn run_stick_declarations(diagram: &Path, variant_flag: &str, decl_out: &Path, stmt_out: &Path) {
    let ran = Command::new(runfile("STICK_DECLARATIONS"))
        .args([
            format!("--diagram={}", diagram.display()),
            format!(
                "--descriptors={}",
                runfile("EXPANSION_DESCRIPTORS").display()
            ),
            format!("--message={EXPANSION_MESSAGE}"),
            format!("--pdks={EXPANSION_PDKS}"),
            format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()),
            variant_flag.to_string(),
            format!("--output={}", decl_out.display()),
            format!("--statements={}", stmt_out.display()),
        ])
        .output()
        .expect("stick_declarations runs");
    assert!(
        ran.status.success(),
        "stick_declarations failed on {}:\n{}\n{}",
        diagram.display(),
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
}

fn run_stick_expand(
    diagram: &Path,
    variant_flag: &str,
    rows_path: &Path,
    expanded_out: &Path,
) -> Expanded {
    let ran = Command::new(runfile("STICK_EXPAND"))
        .args([
            format!("--diagram={}", diagram.display()),
            format!(
                "--descriptors={}",
                runfile("EXPANSION_DESCRIPTORS").display()
            ),
            format!("--message={EXPANSION_MESSAGE}"),
            format!("--pdks={EXPANSION_PDKS}"),
            format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()),
            variant_flag.to_string(),
            format!("--rows={}", rows_path.display()),
            format!("--output={}", expanded_out.display()),
        ])
        .output()
        .expect("stick_expand runs");
    assert!(
        ran.status.success(),
        "stick_expand failed on {}:\n{}\n{}",
        diagram.display(),
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
    Expanded::decode_from_slice(&std::fs::read(expanded_out).expect("expanded.binpb"))
        .expect("Expanded decode")
}

/// Failure of a lowering in `lower`: the `draw_lowering::Refusal` (both its
/// `draw_inputs::Failure` variant and any structured `LoweringRefusal`) and
/// the `Expanded` message it failed on.
pub struct LoweringFailed {
    pub refusal: draw_lowering::Refusal,
    pub expanded: Expanded,
}

/// A lowered fixture matching `lowered_test.py::LoweredTest.lowered`: its
/// applied `Drawing`, `Inputs`, `Expanded`, checked `Graph`, final `Drawn`,
/// and placed `Rows` (after widening if `Decision` occurred).
pub struct LoweredFixture {
    pub drawing: Drawing,
    pub inputs: Inputs,
    pub expanded: Expanded,
    pub graph: graph::Graph,
    pub drawn: lowering::Drawn,
    pub rows: Placed,
}

impl LoweredFixture {
    /// Expands, places, lowers and applies `fixture` on `pdk_name` (recording
    /// every `LoweringRequest` that production `draw_lowering::lowered` sends
    /// to `lower`), mirroring `lowered_test.py::LoweredTest.lowered`.
    pub fn lower(
        fixture: &str,
        pdk_name: &str,
        mirrored: bool,
        recorded: &mut Vec<lowering::LoweringRequest>,
    ) -> Result<LoweredFixture, Box<LoweringFailed>> {
        let desc = descriptor(pdk_name);
        let package = block(desc.clone(), mirrored, pairs_of(fixture));
        let diagram_path = fixture_path(fixture);
        let diagram_name = format!("{fixture}.stk");
        let work = WorkDir::new(fixture);
        let variant_flag = write_variant(&work.0, pdk_name, &desc, &package);

        let decl_path = work.0.join("declarations.binpb");
        let stmt_path = work.0.join("statements.binpb");
        run_stick_declarations(&diagram_path, &variant_flag, &decl_path, &stmt_path);

        let mut inputs = read_inputs(&work.0, pdk_name, &diagram_path, &decl_path, &stmt_path);
        let found = rows_placing::placement(
            &rows_placing::Inputs {
                block: "fixture",
                parameters: &inputs.parameters,
                package: &inputs.package,
                tech: &inputs.tech,
                declarations: &inputs.declarations,
                statements: &inputs.statements,
                part: None,
                form: rows_placing::Form::Diagram,
            },
            rows_placing::Carried::default(),
        )
        .unwrap_or_else(|failed| {
            panic!("rows_placing failed for {fixture} ({pdk_name}): {failed:?}")
        });

        let rows_bytes = found
            .placed
            .rows
            .as_option()
            .map(Message::encode_to_vec)
            .unwrap_or_default();
        let rows_path = work.0.join("rows.binpb");
        std::fs::write(&rows_path, &rows_bytes).expect("write rows");

        let mut drawing = draw_rows::placed("fixture", rows_path.as_os_str(), &mut inputs)
            .unwrap_or_else(|failure| {
                panic!("draw_rows::placed failed for {fixture}: {failure:?}")
            });

        let expanded = run_stick_expand(
            &diagram_path,
            &variant_flag,
            &rows_path,
            &work.0.join("expanded.binpb"),
        );

        let said = Said {
            block: "fixture",
            name: &diagram_name,
            path: diagram_path.as_os_str(),
            script: false,
        };
        let stand_in = WorkDir::new("lower_stand_in");
        let (outcome, sent) = record_lowered_requests(&stand_in.0, || {
            draw_lowering::lowered(&mut drawing, &inputs, &expanded, &said, &[])
        });
        recorded.extend(sent);

        match outcome {
            Ok(lowered) => {
                assert!(
                    !lowered.drawn.shapes.is_empty(),
                    "{fixture} ({pdk_name}): no routed shapes"
                );
                draw_lowering::applied::applied(
                    &mut drawing,
                    &inputs,
                    &lowered.result,
                    lowered.moved,
                    &lowered.choices,
                )
                .unwrap_or_else(|r| panic!("applied failed for {fixture}: {}", r.failure.said()));
                let rows = draw_lowering::placed_of(&drawing).expect("placed_of after apply");
                let graph = expanded.graph.as_option().cloned().unwrap_or_default();
                Ok(LoweredFixture {
                    drawing,
                    inputs,
                    expanded,
                    graph,
                    drawn: lowered.drawn,
                    rows,
                })
            }
            Err(refusal) => Err(Box::new(LoweringFailed { refusal, expanded })),
        }
    }

    /// Map from node name to `(x, y)` coordinates (`lowered_test.py::points`).
    pub fn points(&self) -> HashMap<&str, (i64, i64)> {
        self.drawn
            .points
            .iter()
            .map(|p| (p.name.as_str(), (p.x, p.y)))
            .collect()
    }

    /// Map from object name to placed `Object` (`objects_of(self.rows)`).
    pub fn objects(&self) -> HashMap<&str, &placed_rows::Object> {
        self.rows
            .rows
            .as_option()
            .map(|r| r.objects.iter().map(|o| (o.name.as_str(), o)).collect())
            .unwrap_or_default()
    }

    /// Bounding box of the cell — its shapes, pins, and any placed child or
    /// subcell cells (`Cell.bbox`), via production `draw_finishing::cells::bounds`.
    pub fn bbox(&self) -> Rect {
        let top = &self.inputs.package.top;
        let mut cells = vec![draw_finishing::cell_message(top, &self.drawing.cell)];
        let mut seen: BTreeSet<String> = [top.clone()].into_iter().collect();
        for child in self.inputs.children.iter() {
            if let Some(lib) = child.library() {
                for cell in &lib.cells {
                    if seen.insert(cell.name.clone()) {
                        cells.push(cell.clone());
                    }
                }
            }
        }
        for subcell in &self.inputs.subcells {
            if let Some(lib) = subcell.cells.as_option() {
                for cell in &lib.cells {
                    if seen.insert(cell.name.clone()) {
                        cells.push(cell.clone());
                    }
                }
            }
        }
        let library = cell_rust_proto::ledare::Library {
            top: top.clone(),
            pdk: self.inputs.tech.pdk().name.clone(),
            cells,
            ..Default::default()
        };
        let tree = cell_tree::Tree::read(library.encode_to_vec()).expect("cell tree");
        draw_finishing::cells::bounds(&tree, 0)
            .expect("cell bounds")
            .expect("non-empty cell bbox")
    }

    /// Bounding box of the placed rows' shapes (`NativeRows.bbox`), before
    /// routing.
    pub fn rows_bbox(&self) -> Rect {
        let shapes = self
            .rows
            .rows
            .as_option()
            .map(|r| r.shapes.as_slice())
            .unwrap_or_default();
        Rect::bounding(shapes.iter().map(|s| cell_tree::rect(s.rect.as_option())))
            .expect("non-empty rows bbox")
    }

    /// Cell pins as `(net, Rect)` for `pinning::unreached`.
    pub fn pin_rects(&self) -> Vec<(&str, Rect)> {
        self.drawing
            .cell
            .pins
            .iter()
            .map(|p| (p.net.as_str(), cell_tree::rect(p.rect.as_option())))
            .collect()
    }
}
