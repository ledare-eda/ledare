//! The expansion cases ported from `ledare/layout/stick/expansion/` into Rust
//! (proposals/layout_in_rust.md, step 17, MR E1):
//!
//! - `strap_span_drawn_test.py`: a strap's and a wire's pins over three
//!   contacts with two columns landed among them, drawn under
//!   `Request.Completion::REVERSED` via `draw_lowering::lowered_from` and
//!   landed on by a Stick parent on `gf180mcuD` and `sky130A`, held
//!   byte-for-byte to the base Python's recorded `LoweringRequest`s by
//!   `expansion_e1_parity` (`lowering_cases::gate::run`);
//! - `cells_drawn_test.py`'s grouped arrays (`fill_groups` surviving
//!   `place_again_of`);
//! - `meets_test.py`'s `meets` surviving `place_again_of`;
//! - `subcells_rows_test.py`'s transparent subcell drawing, `place_again_of`
//!   widening (with `StatedGap.source` and `subcells` preserved), and
//!   `draw_finishing::checked`.
//!
//! Kept in its own library crate rather than editing `:rows_cases` or
//! `:stick_cases`.

#![allow(
    dead_code,
    reason = "each case's test and parity binary read what they need"
)]

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry, Library, Pin, Placement, Rect as RectMessage, Shape,
};
use circuit_rust_proto::ledare::{Package, module};
use draw_inputs::Inputs;
use draw_lowering::Said;
use draw_rows::Drawing;
use expansion_rust_proto::ledare::stick::Expanded;
use geometry::Rect;
use lowering_cases::record_lowered_requests;
use lowering_rust_proto::ledare::lowering;
use pdk_classes::{MosfetSize, Pdk};
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placement_rust_proto::ledare::rows::Declarations;
use procedural_finish::netlist::{Connected, Netlist};
use rows_cases::declared::{ground, output};
use rows_cases::descriptor;
use statements_rust_proto::ledare::Statements;
use tech::Tech;

pub const EXPANSION_MESSAGE: &str = "ledare.stick_expansion_test.ExpansionTestParameters";
pub const EXPANSION_PDKS: &str = "gf180mcuD,sky130A";
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The strap's own width in `fixtures/strap_span_drawn.stk` (nm).
pub const WIDE: i64 = 3000;

const STRAP_TEST_ID: &str = "ledare.layout.stick.expansion.strap_span_drawn_test.\
    PinsBetweenLandingsDrawnTest.\
    test_a_straps_pin_over_three_contacts_is_one_pin_for_its_parents";
const WIRE_TEST_ID: &str = "ledare.layout.stick.expansion.strap_span_drawn_test.\
    PinsBetweenLandingsDrawnTest.\
    test_a_wires_pin_over_three_contacts_is_one_pin_for_its_parents";

/// The DAC's diagram from `cells_drawn_test.py` with `exclude_fill` appended.
pub const DAC_EXCLUDE_FILL: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cells("XC"),
                arrays := cells("XP | XN", mirrored = ["XP"]),
            ],
        ),
    ],
    statements = [
        exact_gap(comparator, arrays, 0),
        meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp")),
        meet(contact_set(comparator, "topn"), contact_set(right(arrays), "topn")),
        pass_through(comparator, arrays),
        exclude_fill(arrays, why = "the arrays keep the fill out"),
    ],
)
"#;

/// A runfile resolved via the environment variable `var` (`$(rlocationpath ...)`).
pub fn runfile(var: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(var).unwrap_or_else(|_| panic!("env var {var} unset"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

/// Temporary working directory cleaned up on drop.
pub struct WorkDir(pub PathBuf);

impl WorkDir {
    pub fn new(tag: &str) -> WorkDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("expansion_e1.{tag}.{}.{call}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("work directory");
        WorkDir(dir)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs `stick_declarations` on `diagram` for `variant_flag`, optionally writing
/// subcells and derived sources.
pub fn run_stick_declarations(
    diagram: &Path,
    variant_flag: &str,
    decl_out: &Path,
    stmt_out: &Path,
    subcells_dir: Option<&Path>,
    source_dir: Option<&Path>,
) -> (Declarations, Statements) {
    let mut cmd = Command::new(runfile("STICK_DECLARATIONS"));
    cmd.args([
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
    ]);
    if let Some(sub) = subcells_dir {
        cmd.arg(format!("--subcells={}", sub.display()));
    }
    if let Some(src) = source_dir {
        cmd.arg(format!("--source={}", src.display()));
    }
    let ran = cmd.output().expect("stick_declarations runs");
    assert!(
        ran.status.success(),
        "stick_declarations failed on {}:\n{}\n{}",
        diagram.display(),
        String::from_utf8_lossy(&ran.stdout),
        String::from_utf8_lossy(&ran.stderr),
    );
    let decl =
        Declarations::decode_from_slice(&std::fs::read(decl_out).expect("declarations.binpb"))
            .expect("Declarations decode");
    let stmts = Statements::decode_from_slice(&std::fs::read(stmt_out).expect("statements.binpb"))
        .expect("Statements decode");
    (decl, stmts)
}

/// Runs `stick_expand` on `diagram`, `variant_flag` and placed `rows_path`.
pub fn run_stick_expand(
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

/// Writes `parameters.binpb`, `parameters.txtpb`, `circuit.binpb`,
/// `images.binpb` and `pdk.binpb` into `work` and returns the `--variant=...`
/// flag string.
pub fn write_variant(
    work: &Path,
    variant_name: &str,
    pdk_name: &str,
    desc: &PdkDescriptor,
    package: &Package,
    compute_images: bool,
) -> String {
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
    let images_bytes = if compute_images {
        circuit::images::images(package, &package.top)
            .expect("net images")
            .encode_to_vec()
    } else {
        Vec::new()
    };
    std::fs::write(&images_file, images_bytes).expect("write images");
    std::fs::write(&pdk_file, desc.encode_to_vec()).expect("write pdk");
    format!(
        "--variant={variant_name}:{pdk_name}:{}:{}:{}:{}",
        params_file.display(),
        circuit_file.display(),
        images_file.display(),
        pdk_file.display(),
    )
}

/// Loads `draw_inputs::Inputs` through production `draw_arguments::parse` and
/// `draw_inputs::read`, reading `work`'s variant files, `decl_path`,
/// `stmt_path`, any child cell libraries, and optional subcell directories.
#[allow(clippy::too_many_arguments)]
pub fn read_inputs(
    work: &Path,
    block: &str,
    pdk_name: &str,
    diagram_path: &Path,
    decl_path: &Path,
    stmt_path: &Path,
    children: &[(String, Vec<u8>)],
    subcells: Option<(&Path, &Path)>,
) -> Inputs {
    let mut argv: Vec<OsString> = vec![
        "draw".into(),
        format!("--block={block}").into(),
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
    for (k, (target, bytes)) in children.iter().enumerate() {
        let path = work.join(format!("child_{k}.cells.binpb"));
        std::fs::write(&path, bytes).expect("write child cells");
        argv.push(format!("--child-cells={target}|{}", path.display()).into());
    }
    if let Some((subcells_dir, drawn_dir)) = subcells {
        argv.push(format!("--subcells={}", subcells_dir.display()).into());
        argv.push(format!("--subcell-cells={}", drawn_dir.display()).into());
    }
    let arguments = draw_arguments::parse(&argv)
        .unwrap_or_else(|r| panic!("draw_arguments::parse failed: {}", r.words()));
    draw_inputs::read(&arguments)
        .unwrap_or_else(|f| panic!("draw_inputs::read failed: {}", f.said()))
}

/// Loads `Inputs` via `read_inputs`, places rows via `rows_placing::placement`,
/// and draws them into a fresh `Drawing` via `draw_rows::placed`, returning
/// `(drawing, inputs, placed_rows_bytes)`.
#[allow(clippy::too_many_arguments)]
pub fn place_and_draw_rows(
    work: &Path,
    block: &str,
    pdk_name: &str,
    diagram_path: &Path,
    decl_path: &Path,
    stmt_path: &Path,
    children: &[(String, Vec<u8>)],
    subcells: Option<(&Path, &Path)>,
) -> (Drawing, Inputs, Vec<u8>) {
    let mut inputs = read_inputs(
        work,
        block,
        pdk_name,
        diagram_path,
        decl_path,
        stmt_path,
        children,
        subcells,
    );
    let child_libs: Vec<Library> = inputs
        .children
        .iter()
        .filter_map(|c| c.library().cloned())
        .collect();
    let carried = rows_placing::Carried {
        modules: !child_libs.is_empty() || !inputs.subcells.is_empty(),
        cells: child_libs,
        subcells: inputs.subcells.clone(),
    };
    let found = rows_placing::placement(
        &rows_placing::Inputs {
            block,
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &inputs.declarations,
            statements: &inputs.statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        carried,
    )
    .unwrap_or_else(|failed| panic!("rows_placing failed for {block}: {failed:?}"));
    let rows_bytes = found
        .placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    let rows_file = work.join("rows.binpb");
    std::fs::write(&rows_file, &rows_bytes).expect("write rows");
    let drawing = draw_rows::placed(block, rows_file.as_os_str(), &mut inputs)
        .unwrap_or_else(|failure| panic!("draw_rows::placed failed for {block}: {failure:?}"));
    (drawing, inputs, rows_bytes)
}

// ---------------------------------------------------------------------------
// strap_span_drawn_test.py cases
// ---------------------------------------------------------------------------

fn res_pins(a: &str, b: &str, body: &str) -> BTreeMap<String, Connected> {
    [("a", a), ("b", b), ("body", body)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

fn mos_pins(d: &str, g: &str, s: &str, b: &str) -> BTreeMap<String, Connected> {
    [("d", d), ("g", g), ("s", s), ("b", b)]
        .into_iter()
        .map(|(pin, net)| (pin.to_string(), Connected::Net(net.to_string())))
        .collect()
}

/// Three resistors R1 (outp..mid), R2 and R3 (mid..vss) on vss body, 6 um long
/// (`strap_span_drawn_test.py::resistors`).
pub fn resistors_package(desc: PdkDescriptor) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let unit = classes
        .resistor_class("poly_high")
        .expect("poly_high")
        .resistor(6000, None, 1)
        .expect("resistor");
    let mut netlist = Netlist::default();
    netlist
        .place_device("R1", unit.clone(), &res_pins("outp", "mid", "vss"))
        .expect("R1");
    netlist
        .place_device("R2", unit.clone(), &res_pins("mid", "vss", "vss"))
        .expect("R2");
    netlist
        .place_device("R3", unit, &res_pins("mid", "vss", "vss"))
        .expect("R3");
    netlist
        .build(
            "strap_span_drawn",
            &[output("outp"), output("mid"), ground("vss")],
        )
        .expect("strap_span_drawn")
}

/// Parent placing `strap_span_drawn` as `X1` (`resistors_parent`).
pub fn resistors_parent_package(child: &Package) -> Package {
    let mut netlist = Netlist::default();
    let pins: BTreeMap<String, Connected> = [("outp", "outp"), ("mid", "mid"), ("vss", "vss")]
        .into_iter()
        .map(|(p, n)| (p.to_string(), Connected::Net(n.to_string())))
        .collect();
    netlist.place_instance("X1", child, &pins).expect("X1");
    netlist
        .build(
            "strap_span_parent",
            &[output("outp"), output("mid"), ground("vss")],
        )
        .expect("strap_span_parent")
}

/// Two diode-connected 2-finger NMOS M1 and M2 (`strap_span_drawn_test.py::transistors`).
pub fn transistors_package(desc: PdkDescriptor) -> Package {
    let classes = Pdk::new(desc).expect("pdk classes");
    let nmos = classes
        .device_class("core")
        .expect("core")
        .nmos(MosfetSize {
            width_nm: 2000.into(),
            length_nm: 500,
            fingers: 2,
            multiplier: 1,
        })
        .expect("nmos");
    let mut netlist = Netlist::default();
    netlist
        .place_device("M1", nmos.clone(), &mos_pins("x", "x", "vss", "vss"))
        .expect("M1");
    netlist
        .place_device("M2", nmos, &mos_pins("x", "x", "vss", "vss"))
        .expect("M2");
    netlist
        .build("wire_pin_drawn", &[ground("vss")])
        .expect("wire_pin_drawn")
}

/// Parent placing `wire_pin_drawn` as `X1` (`transistors_parent`).
pub fn transistors_parent_package(child: &Package) -> Package {
    let mut netlist = Netlist::default();
    let pins: BTreeMap<String, Connected> =
        [("vss".to_string(), Connected::Net("vss".to_string()))]
            .into_iter()
            .collect();
    netlist.place_instance("X1", child, &pins).expect("X1");
    netlist
        .build("wire_pin_parent", &[ground("vss")])
        .expect("wire_pin_parent")
}

/// Which `strap_span_drawn_test.py` case is being run.
#[derive(Clone, Copy, Debug)]
pub enum SpanKind {
    Strap,
    Wire,
}

impl SpanKind {
    pub fn child_package(self, desc: PdkDescriptor) -> Package {
        match self {
            SpanKind::Strap => resistors_package(desc),
            SpanKind::Wire => transistors_package(desc),
        }
    }

    pub fn parent_package(self, child: &Package) -> Package {
        match self {
            SpanKind::Strap => resistors_parent_package(child),
            SpanKind::Wire => transistors_parent_package(child),
        }
    }

    pub fn child_env(self) -> &'static str {
        match self {
            SpanKind::Strap => "STRAP_CHILD",
            SpanKind::Wire => "WIRE_CHILD",
        }
    }

    pub fn parent_env(self) -> &'static str {
        match self {
            SpanKind::Strap => "STRAP_PARENT",
            SpanKind::Wire => "WIRE_PARENT",
        }
    }

    pub fn child_source(self) -> &'static str {
        match self {
            SpanKind::Strap => "--child",
            SpanKind::Wire => "--wire-child",
        }
    }

    pub fn net(self) -> &'static str {
        match self {
            SpanKind::Strap => "mid",
            SpanKind::Wire => "vss",
        }
    }

    pub fn layer(self) -> &'static str {
        "m2"
    }

    pub fn run_prefix(self) -> &'static str {
        match self {
            SpanKind::Strap => "strap.mid.chain-b/",
            SpanKind::Wire => "t.vss/",
        }
    }

    pub fn across(self) -> Option<i64> {
        match self {
            SpanKind::Strap => Some(WIDE),
            SpanKind::Wire => None,
        }
    }

    pub fn ports(self) -> &'static [&'static str] {
        match self {
            SpanKind::Strap => &["mid", "outp", "vss"],
            SpanKind::Wire => &["vss"],
        }
    }
}

/// Output of one reversed-completion drawing: the tech, whether production
/// `lowered_from` widened the rows (`moved`), every shape in the applied
/// drawing's snapshot (`all_shapes`) with the index where the routed shapes
/// begin (`routed_start`), the lowering's `Drawn` message, and the finished
/// `--cells` `Library` (with raw encoded bytes).
pub struct DrawnReversed {
    pub tech: Tech,
    pub moved: bool,
    pub all_shapes: Vec<Shape>,
    pub routed_start: usize,
    pub drawn: lowering::Drawn,
    pub library: Library,
    pub library_bytes: Vec<u8>,
}

/// Draws `package` from `diagram_path` on `pdk_name` with `children`, lowering
/// under `Request.Completion::REVERSED` via production `draw_lowering::lowered_from`
/// (capturing every `LoweringRequest` it actually sends to `lower` via
/// `lowering_cases::record_lowered_requests`), applying with production's
/// `lowered.moved` via `draw_lowering::applied::applied`, and finishing via
/// `draw_finishing::checked`.
pub fn draw_reversed(
    package: Package,
    pdk_name: &str,
    diagram_path: &Path,
    children: &[(String, Vec<u8>)],
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> DrawnReversed {
    let desc = descriptor(pdk_name);
    let work = WorkDir::new("span");
    let variant_flag = write_variant(&work.0, "fixture", pdk_name, &desc, &package, true);
    let decl_path = work.0.join("declarations.binpb");
    let stmt_path = work.0.join("statements.binpb");
    let _ = run_stick_declarations(
        diagram_path,
        &variant_flag,
        &decl_path,
        &stmt_path,
        None,
        None,
    );
    let (mut drawing, mut inputs, _rows_bytes) = place_and_draw_rows(
        &work.0,
        "fixture",
        pdk_name,
        diagram_path,
        &decl_path,
        &stmt_path,
        children,
        None,
    );
    let rows_path = work.0.join("rows.binpb");
    let expanded = run_stick_expand(
        diagram_path,
        &variant_flag,
        &rows_path,
        &work.0.join("expanded.binpb"),
    );
    let diagram_name = diagram_path
        .file_name()
        .and_then(|n| n.to_str())
        .expect("diagram file name");
    let said = Said {
        block: "fixture",
        name: diagram_name,
        path: diagram_path.as_os_str(),
        script: false,
    };
    let prepared = draw_lowering::prepared_of(&mut drawing, &inputs, &expanded, &said)
        .unwrap_or_else(|r| panic!("prepared_of failed: {}", r.failure.said()));
    let current = draw_lowering::placed_of(&drawing).expect("placed_of");
    let snapshot = draw_lowering::snapshot_of(&drawing, &inputs, &current, &prepared.given)
        .unwrap_or_else(|f| panic!("snapshot_of failed: {}", f.said()));
    let mut first_req = draw_lowering::request::first(&snapshot, &prepared.graph);
    first_req.completion = lowering::request::Completion::REVERSED.into();

    let stand_in_dir = WorkDir::new("lower_stand_in");
    let (lowered, sent) = record_lowered_requests(&stand_in_dir.0, || {
        draw_lowering::lowered_from(&mut drawing, &inputs, &first_req, &expanded, &said, &[])
    });
    recorded.extend(sent);
    let lowered = lowered.unwrap_or_else(|r| panic!("lowered_from failed: {}", r.failure.said()));
    let widened = lowered.moved.is_some();
    let routed_count = lowered.drawn.shapes.len();
    draw_lowering::applied::applied(
        &mut drawing,
        &inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|r| panic!("applied failed: {}", r.failure.said()));
    let routed_start = drawing
        .cell
        .shapes
        .len()
        .checked_sub(routed_count)
        .expect("applied added routed shapes");
    let after_placed = draw_lowering::placed_of(&drawing).expect("placed_of after applied");
    let all_shapes = draw_lowering::snapshot_of(&drawing, &inputs, &after_placed, &prepared.given)
        .unwrap_or_else(|f| panic!("snapshot_of after applied failed: {}", f.said()))
        .shapes;
    draw_lowering::applied::said(&mut drawing, &inputs, &expanded, &said)
        .unwrap_or_else(|r| panic!("said failed: {}", r.failure.said()));
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    if let Some(failure) = failure {
        panic!("finish failed: {}", failure.said());
    }
    if let Some(refusal) = checked.refusal {
        panic!("finish refused cell: {refusal}");
    }
    let written = checked.written.expect("finish wrote files");
    let library_bytes = written
        .files
        .into_iter()
        .find(|(flag, _)| *flag == "--cells")
        .expect("--cells output")
        .1;
    let library = Library::decode_from_slice(&library_bytes).expect("decode finished Library");
    let tech_out = Tech::new(desc).expect("PDK rules");
    DrawnReversed {
        tech: tech_out,
        moved: widened,
        all_shapes,
        routed_start,
        drawn: lowered.drawn,
        library,
        library_bytes,
    }
}

/// Runs one `SpanKind` across both PDKs (child then parent), returning every
/// `(pdk, child, parent)` drawn and appending every `LoweringRequest`
/// `draw_lowering::lowered_from` actually sent in the base Python test's exact
/// order.
pub fn run_span_case(
    kind: SpanKind,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> Vec<(&'static str, DrawnReversed, DrawnReversed)> {
    let child_diagram = runfile(kind.child_env());
    let parent_diagram = runfile(kind.parent_env());
    let mut results = Vec::new();
    for pdk in PDKS {
        let child_pkg = kind.child_package(descriptor(pdk));
        let parent_pkg = kind.parent_package(&child_pkg);
        let inner = draw_reversed(child_pkg, pdk, &child_diagram, &[], recorded);
        let child_cell = (kind.child_source().to_string(), inner.library_bytes.clone());
        let outer = draw_reversed(parent_pkg, pdk, &parent_diagram, &[child_cell], recorded);
        results.push((pdk, inner, outer));
    }
    results
}

/// All `strap_span_drawn_test.py` cases by their base Python test IDs, with
/// every `LoweringRequest` actually sent by production `lowered_from` in order,
/// for `expansion_e1_parity`.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut strap_reqs = Vec::new();
    let _ = run_span_case(SpanKind::Strap, &mut strap_reqs);
    let mut wire_reqs = Vec::new();
    let _ = run_span_case(SpanKind::Wire, &mut wire_reqs);
    vec![(STRAP_TEST_ID, strap_reqs), (WIRE_TEST_ID, wire_reqs)]
}

// ---------------------------------------------------------------------------
// Fixture builders for cells_drawn, meets, and subcells_rows
// ---------------------------------------------------------------------------

/// Decodes a rows fixture `.binpb` from runfiles env var `var`.
fn decode_runfile<M: Message + Default>(var: &str) -> M {
    let bytes = std::fs::read(runfile(var)).unwrap_or_else(|e| panic!("read {var}: {e}"));
    M::decode_from_slice(&bytes).unwrap_or_else(|e| panic!("decode {var}: {e}"))
}

/// The rows' fixture's `dac` package and `(latch, half)` libraries on `pdk`,
/// matching `cells_drawn_test.py::_dac` and `meets_test.py`.
pub fn dac_fixture(pdk: &str, clean: bool) -> (Package, Vec<Library>) {
    let mut pkg: Package = decode_runfile("ROWS_CIRCUIT");
    pkg.top = "dac".into();
    if clean {
        let dac_module = pkg
            .modules
            .iter_mut()
            .find(|m| m.name == "dac")
            .expect("dac module");
        let ground_port = dac_module
            .ports
            .iter()
            .find(|p| p.name == "vss")
            .expect("vss port")
            .clone();
        let mut added_ports = Vec::new();
        if let Some(module::Body::Netlist(netlist)) = &mut dac_module.body {
            for instance in &mut netlist.instances {
                for conn in &mut instance.connections {
                    if instance.name != "XC" && conn.net == "vss" {
                        let renamed = format!("vss_{}", instance.name);
                        conn.net = renamed.clone();
                        netlist.nets.push(renamed.clone());
                        let mut port = ground_port.clone();
                        port.name = renamed;
                        added_ports.push(port);
                    }
                }
            }
        }
        dac_module.ports.extend(added_ports);
    }
    let port_sets: HashMap<String, Vec<String>> = pkg
        .modules
        .iter()
        .map(|m| {
            (
                m.name.clone(),
                m.ports.iter().map(|p| p.name.clone()).collect(),
            )
        })
        .collect();
    let mut libs = Vec::new();
    for var in ["ROWS_LATCH", "ROWS_HALF"] {
        let mut lib: Library = decode_runfile(var);
        lib.pdk = pdk.into();
        if clean {
            for cell in &mut lib.cells {
                let ports = &port_sets[&cell.name];
                if let Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) = &mut cell.body {
                    g.shapes
                        .retain(|s| s.net.is_empty() || ports.iter().any(|p| p == &s.net));
                }
            }
        }
        libs.push(lib);
    }
    (pkg, libs)
}

/// Adds `pmndmy` and `ndmy` fill-exclusion shapes covering the bounding box of
/// `half`'s shapes, matching `cells_drawn_test.py::test_its_grouped_arrays_are_placed_again_alike`.
pub fn add_half_fill_marks(libs: &mut [Library]) {
    for lib in libs {
        if lib.top != "half" {
            continue;
        }
        assert_eq!(lib.cells.len(), 1);
        let Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) = &mut lib.cells[0].body else {
            panic!("half cell has no geometry");
        };
        let bounds = Rect::bounding(g.shapes.iter().map(|s| {
            let r = s.rect.as_option().expect("shape rect");
            Rect::new(r.x0, r.y0, r.x1, r.y1)
        }))
        .expect("half has shapes");
        for layer in ["pmndmy", "ndmy"] {
            g.shapes.push(Shape {
                layer: layer.into(),
                rect: MessageField::some(RectMessage {
                    x0: bounds.x0,
                    y0: bounds.y0,
                    x1: bounds.x1,
                    y1: bounds.y1,
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
    }
}

/// The rows' fixture's `top` package, `[double, unit, wide]` libraries, and
/// synthetic `top/first` subcell library on `sky130A`, matching
/// `subcells_rows_test.py`.
pub fn subcells_fixture() -> (Package, Vec<Library>, Library) {
    let pdk = "sky130A";
    let mut pkg: Package = decode_runfile("ROWS_CIRCUIT");
    pkg.top = "top".into();
    let mut double: Library = decode_runfile("ROWS_CELLS");
    double.pdk = pdk.into();
    let mut libs = vec![double.clone()];
    for name in ["unit", "wide"] {
        let cells: Vec<Cell> = double
            .cells
            .iter()
            .filter(|c| c.name == name)
            .cloned()
            .collect();
        libs.push(Library {
            pdk: pdk.into(),
            top: name.into(),
            cells,
            ..Default::default()
        });
    }
    // Build `top/first`: X1's unit placed at (0, 0), pins mapped through top's X1 connections.
    let top_mod = pkg
        .modules
        .iter()
        .find(|m| m.name == "top")
        .expect("top module");
    let joins: HashMap<&str, &str> = match &top_mod.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .instances
            .iter()
            .find(|i| i.name == "X1")
            .expect("X1 instance")
            .connections
            .iter()
            .map(|c| (c.port.as_str(), c.net.as_str()))
            .collect(),
        _ => panic!("top has no netlist"),
    };
    let unit_cell = libs[1].cells[0].clone();
    let unit_pins = match &unit_cell.body {
        Some(cell_rust_proto::ledare::cell::Body::Geometry(g)) => g.pins.clone(),
        _ => panic!("unit has no geometry"),
    };
    let first_pins: Vec<Pin> = unit_pins
        .into_iter()
        .map(|pin| Pin {
            net: joins[pin.net.as_str()].into(),
            layer: pin.layer,
            rect: pin.rect,
            ..Default::default()
        })
        .collect();
    let first_top = Cell {
        name: "top/first".into(),
        body: Some(cell_rust_proto::ledare::cell::Body::Geometry(Box::new(
            Geometry {
                placements: vec![Placement {
                    name: "X1".into(),
                    cell: "unit".into(),
                    ..Default::default()
                }],
                pins: first_pins,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let first_lib = Library {
        pdk: pdk.into(),
        top: "top/first".into(),
        cells: vec![first_top, unit_cell],
        ..Default::default()
    };
    (pkg, libs, first_lib)
}

/// Converts a proto `Shape` to a `spacing::Shape` referencing `shape`'s strings.
pub fn spacing_shape(shape: &Shape) -> spacing::Shape<'_> {
    let r = shape.rect.as_option().expect("shape rect");
    spacing::Shape {
        layer: &shape.layer,
        rect: Rect::new(r.x0, r.y0, r.x1, r.y1),
        net: &shape.net,
    }
}

/// Checks `connectivity::narrow` and `connectivity::unspaced` on `res`'s routed
/// shapes against all shapes in `res`'s applied snapshot, matching
/// `strap_span_drawn_test.py::PinsBetweenLandingsDrawnTest.sound`.
pub fn connectivity_problems(res: &DrawnReversed) -> Vec<String> {
    let everything: Vec<spacing::Shape<'_>> = res.all_shapes.iter().map(spacing_shape).collect();
    let routed_end = res.routed_start + res.drawn.shapes.len();
    let routed = &everything[res.routed_start..routed_end];

    let mut problems: Vec<String> =
        connectivity::narrow::<std::convert::Infallible>(routed, &everything, &res.tech)
            .expect("narrow check")
            .into_iter()
            .map(|p| p.message)
            .collect();

    let everything_indexed: Vec<(usize, spacing::Shape<'_>)> =
        everything.iter().copied().enumerate().collect();
    let routed_indexed: Vec<(usize, spacing::Shape<'_>)> = routed
        .iter()
        .copied()
        .enumerate()
        .map(|(k, s)| (res.routed_start + k, s))
        .collect();
    problems.extend(
        connectivity::unspaced::<std::convert::Infallible>(
            &routed_indexed,
            &everything_indexed,
            &res.tech,
            None,
        )
        .expect("unspaced check")
        .into_iter()
        .map(|p| p.message),
    );
    problems
}
