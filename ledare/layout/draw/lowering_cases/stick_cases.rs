//! The lowering cases ported from `ledare/layout/stick/cases/` into Rust
//! (proposals/layout_in_rust.md, step 17): each case expanded by
//! `stick_declarations` and `stick_expand` on its schematic and PDK, its rows
//! placed by `rows_placing::placement` and `draw_rows::placed`, its setup,
//! requests, widening, room requests and diagnostics built by `draw_lowering`'s
//! own production functions (`prepared_of`, `state_of`, `placed_of`,
//! `snapshot_of`, `request::first`, `place_again_of`, `drawing_request_of`,
//! `room_request_of`, `failed_of`, `lowered`), and held byte for byte to the
//! Python base's recorded requests by `stick_cases_parity`
//! (`lowering_cases::gate::run`).
//!
//! Kept in its own library crate depending on `:rows_cases` rather than
//! editing `:rows_cases`'s sources.

#![allow(
    dead_code,
    reason = "each case's test reads what it needs of the builders"
)]

pub mod stick_frames_rooms;
pub mod stick_passives;
pub mod stick_requests;
pub mod stick_room;
pub mod stick_schematics;
pub mod stick_shapes_before;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{FileDescriptorProto, FileDescriptorSet};
use buffa_descriptor::reflect::DynamicMessage;
use child_cells::Children;
use draw_inputs::Inputs;
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use lowering_cases::{Given, Kind, first, result_of};
use lowering_rust_proto::ledare::lowering;
use pins_cases_rust_proto::ledare::routing::{PinsCase, PinsCases};
use placed_rust_proto::ledare::rows::gap;
use placement_rust_proto::ledare::rows::{Declarations, Placed, StatedGap, stated_gap};
use statements_rust_proto::ledare::{Statement, Statements};
use stick_failures::Source;
use tech::Tech;

use stick_schematics::CaseSpec;

const CASE_MESSAGE: &str = "ledare.layout.stick.cases.CaseParameters";
const CASE_PDKS: &str = "gf180mcuD,sky130A";

/// Every ported Stick case by the id of the Python test that made its
/// requests, with its requests in order: what `stick_cases_parity` holds to
/// the base recording.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut all = stick_passives::cases();
    all.extend(stick_frames_rooms::cases());
    all.extend(stick_room::cases());
    all.extend(stick_shapes_before::cases());
    all.extend(stick_requests::cases());
    all
}

/// A drawing request of `d`.
pub fn drawing(d: lowering::Drawing) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(Kind::Drawing(Box::new(d))),
        ..Default::default()
    }
}

/// A room request of `r`.
pub fn room(r: lowering::RoomRequest) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(Kind::Room(Box::new(r))),
        ..Default::default()
    }
}

/// `request`'s objects with every object's own spaces dropped
/// (passives_test.py's `_spaceless`).
pub fn spaceless(mut request: lowering::Request) -> lowering::Request {
    if let Some(objects) = request.objects.as_option_mut() {
        for object in &mut objects.objects {
            object.spaces.clear();
        }
    }
    request
}

/// `request` with `placed.shapes` in reverse (shapes_before_test.py's
/// `reversed_shapes`).
pub fn reverse_shapes(mut request: lowering::Request) -> lowering::Request {
    if let Some(placed) = request.placed.as_option_mut() {
        placed.shapes.reverse();
    }
    request
}

/// A placing closure that replaces the single frame's gaps with `gaps`
/// (`None` -> `at_least(0)`, `Some(nm)` -> `nm`).
pub fn at_gaps(gaps: &[Option<i64>]) -> impl Fn(&mut Declarations) + '_ {
    move |declared: &mut Declarations| {
        assert_eq!(declared.frames.len(), 1, "expected a single frame");
        declared.frames[0].gaps = gaps
            .iter()
            .map(|g| StatedGap {
                gap: Some(match g {
                    Some(nm) => stated_gap::Gap::Nm(*nm),
                    None => stated_gap::Gap::AtLeast(0),
                }),
                ..Default::default()
            })
            .collect();
    }
}

/// Row gaps of `placed`, per frame (or one vec for a single frame).
pub fn row_gaps(placed: &Placed) -> Vec<Vec<i64>> {
    let rows = placed.rows.as_option().expect("placed rows");
    let envelope = |i: usize| {
        let r = rows.rows[i].envelope.as_option().expect("envelope");
        geometry::Rect::new(r.x0, r.y0, r.x1, r.y1)
    };
    if rows.frames.is_empty() {
        let between: Vec<i64> = (1..rows.rows.len())
            .map(|i| envelope(i - 1).y0 - envelope(i).y1)
            .collect();
        return vec![between];
    }
    rows.frames
        .iter()
        .map(|frame| {
            (1..rows.rows.len())
                .filter(|&i| {
                    rows.rows[i - 1].frame == frame.name && rows.rows[i].frame == frame.name
                })
                .map(|i| envelope(i - 1).y0 - envelope(i).y1)
                .collect()
        })
        .collect()
}

/// Frame gaps of `placed`, left to right (empty for a single frame).
pub fn frame_gaps(placed: &Placed) -> Vec<i64> {
    let rows = placed.rows.as_option().expect("placed rows");
    let envelope = |i: usize| {
        let r = rows.frames[i].envelope.as_option().expect("frame envelope");
        geometry::Rect::new(r.x0, r.y0, r.x1, r.y1)
    };
    (1..rows.frames.len())
        .map(|i| envelope(i).x0 - envelope(i - 1).x1)
        .collect()
}

/// Whether any row gap or frame gap of `placed` is stated `at_least`
/// (`NativeRows.any_free`).
pub fn any_free(placed: &Placed) -> bool {
    let rows = placed.rows.as_option().expect("placed rows");
    rows.stated
        .iter()
        .chain(&rows.frame_gaps)
        .any(|g| matches!(g.gap, Some(gap::Gap::AtLeast(_))))
}

/// Loads one recorded `PinsCase` from `//ledare/layout/routing:pins_cases_binpb`
/// (shared with `//ledare/layout/routing:pins_cases_test`, so Rust states back
/// `pins.py`'s recorded pins without copying `pins.py`).
pub fn load_pins_case(name: &str) -> PinsCase {
    let bytes = std::fs::read(runfile("PINS_CASES")).expect("pins_cases.binpb");
    let all = PinsCases::decode_from_slice(&bytes).expect("PinsCases decode");
    all.cases
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("PinsCase {name:?} not found in pins_cases.binpb"))
}

/// A runfile resolved via the environment variable `var` (`$(rlocationpath ...)`).
fn runfile(var: &str) -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var(var).unwrap_or_else(|_| panic!("env var {var} unset"));
    runfiles
        .rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

/// The path to a `.stk` diagram in `//ledare/layout/stick/cases:diagrams`.
fn diagram_path(name: &str) -> PathBuf {
    let anchor = runfile("CASES_DIAGRAM_ANCHOR");
    let path = anchor.parent().expect("diagram anchor parent").join(name);
    assert!(path.exists(), "diagram not found: {}", path.display());
    path
}

/// Temporary working directory cleaned up on drop.
struct WorkDir(PathBuf);

impl WorkDir {
    fn new() -> WorkDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("stick_cases.{}.{call}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("work directory");
        WorkDir(dir)
    }
}

impl Drop for WorkDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Decodes `CaseParameters` bytes into a `DynamicMessage` from
/// `CASES_DESCRIPTORS`, deduplicating files in `FileDescriptorSet` order.
fn dynamic_parameters(bytes: &[u8]) -> DynamicMessage {
    let desc_bytes = std::fs::read(runfile("CASES_DESCRIPTORS")).expect("cases descriptors");
    let set = FileDescriptorSet::decode_from_slice(&desc_bytes).expect("FileDescriptorSet");
    let mut names = Vec::new();
    let mut files: HashMap<String, FileDescriptorProto> = HashMap::new();
    for file in set.file {
        let name = file.name.clone().unwrap_or_default();
        if !files.contains_key(&name) {
            names.push(name.clone());
        }
        files.insert(name, file);
    }
    let unique: Vec<FileDescriptorProto> =
        names.iter().filter_map(|name| files.remove(name)).collect();
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: unique,
        ..Default::default()
    })
    .expect("cases descriptor pool");
    let mut msg = DynamicMessage::new_by_name(Arc::new(pool), CASE_MESSAGE)
        .expect("ledare.layout.stick.cases.CaseParameters");
    msg.merge(bytes).expect("CaseParameters bytes");
    msg
}

fn run_stick_declarations(
    diagram: &Path,
    variant_flag: &str,
    decl_out: &Path,
    stmt_out: &Path,
) -> (Declarations, Statements) {
    let ran = Command::new(runfile("STICK_DECLARATIONS"))
        .args([
            format!("--diagram={}", diagram.display()),
            format!("--descriptors={}", runfile("CASES_DESCRIPTORS").display()),
            format!("--message={CASE_MESSAGE}"),
            format!("--pdks={CASE_PDKS}"),
            format!("--pdk-descriptors={}", runfile("PDK_DESCRIPTORS").display()),
            variant_flag.to_string(),
            format!("--output={}", decl_out.display()),
            format!("--statements={}", stmt_out.display()),
            "--subcell-depth=1".to_string(),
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
    let decl =
        Declarations::decode_from_slice(&std::fs::read(decl_out).expect("declarations.binpb"))
            .expect("Declarations decode");
    let stmts = Statements::decode_from_slice(&std::fs::read(stmt_out).expect("statements.binpb"))
        .expect("Statements decode");
    (decl, stmts)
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
            format!("--descriptors={}", runfile("CASES_DESCRIPTORS").display()),
            format!("--message={CASE_MESSAGE}"),
            format!("--pdks={CASE_PDKS}"),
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

/// Places rows from `declared` and `base_statements` into a fresh `Drawing`
/// via `rows_placing::placement` and `draw_rows::placed`, right before
/// `draw_lowering::prepared_of` or `draw_lowering::lowered`.
#[allow(clippy::too_many_arguments)]
fn build_placed_rows(
    diagram: PathBuf,
    package: circuit_rust_proto::ledare::Package,
    tech: Tech,
    params_bytes: &[u8],
    declared: Declarations,
    base_statements: Statements,
) -> rows_cases::Placed {
    let top = package.top.clone();
    let parameters = dynamic_parameters(params_bytes);
    let found = rows_placing::placement(
        &rows_placing::Inputs {
            block: &top,
            parameters: &parameters,
            package: &package,
            tech: &tech,
            declarations: &declared,
            statements: &base_statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried::default(),
    )
    .expect("rows placed");
    let dir = WorkDir::new();
    let rows_file = dir.0.join(format!("{top}.rows.binpb"));
    std::fs::write(
        &rows_file,
        found
            .placed
            .rows
            .as_option()
            .map(Message::encode_to_vec)
            .unwrap_or_default(),
    )
    .expect("rows written");
    let mut inputs = Inputs {
        source: Source::Diagram(diagram),
        part: None,
        message: CASE_MESSAGE.into(),
        parameters,
        tech,
        package,
        children: Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: declared,
        statements: base_statements,
    };
    let drawing = draw_rows::placed(&top, rows_file.as_os_str(), &mut inputs)
        .unwrap_or_else(|failure| panic!("the rows drawn: {failure:?}"));
    drop(dir);
    rows_cases::Placed { drawing, inputs }
}

/// The statements recorded on `drawing` (`draw.rs`'s `Placed.stated`, matching
/// Python `Layout._stated`).
pub fn stated_of(drawing: &draw_rows::Drawing) -> Vec<Statement> {
    drawing
        .statements
        .records()
        .iter()
        .filter_map(|record| match &record.object {
            draw_rows::Object::Stated(stated) => Some(statements::to_message(stated)),
            _ => None,
        })
        .collect()
}

/// Applies a lowering result, runs `applied::said` (mark and cells) and
/// `draw_finishing::checked`, and returns the finished `--cells` `Library`
/// bytes or the exact refusal string.
fn try_apply_and_finish(
    placed: &mut rows_cases::Placed,
    expanded: &Expanded,
    said: &draw_lowering::Said<'_>,
    result_bytes: &[u8],
    moved: Option<Placed>,
    choices: &lowering::Choices,
) -> Result<Vec<u8>, String> {
    draw_lowering::applied::applied(
        &mut placed.drawing,
        &placed.inputs,
        result_bytes,
        moved,
        choices,
    )
    .map_err(|r| r.failure.said().to_string())?;
    draw_lowering::applied::said(&mut placed.drawing, &placed.inputs, expanded, said)
        .map_err(|r| r.failure.said().to_string())?;
    let (checked, failure) = draw_finishing::checked(&mut placed.drawing, &mut placed.inputs);
    if let Some(failure) = failure {
        return Err(failure.said().to_string());
    }
    if let Some(refusal) = checked.refusal {
        return Err(refusal);
    }
    let written = checked.written.expect("finish wrote files");
    Ok(written
        .files
        .into_iter()
        .find(|(flag, _)| *flag == "--cells")
        .expect("--cells output")
        .1)
}

/// Runs production `draw_lowering::lowered`, `applied::applied`, `applied::said`,
/// and `draw_finishing::checked` on `placed` and `expanded`, returning the
/// finished `--cells` `Library` bytes or the exact refusal string.
pub fn try_lower_and_finish(
    placed: &mut rows_cases::Placed,
    expanded: &Expanded,
    diagram_name: &str,
    diagram_path: &Path,
) -> Result<Vec<u8>, String> {
    let block = placed.inputs.package.top.clone();
    let said = draw_lowering::Said {
        block: &block,
        name: diagram_name,
        path: diagram_path.as_os_str(),
        script: false,
    };
    let lowered = draw_lowering::lowered(&mut placed.drawing, &placed.inputs, expanded, &said, &[])
        .map_err(|r| r.failure.said().to_string())?;
    try_apply_and_finish(
        placed,
        expanded,
        &said,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
}

/// A Stick case prepared through `stick_declarations`, `stick_expand`,
/// `draw_rows::placed`, and `draw_lowering::prepared_of`, ready to build
/// lowering requests and apply/finish drawings.
pub struct StickPrepared {
    pub placed: rows_cases::Placed,
    pub expanded: Expanded,
    pub declared: Declarations,
    pub given: Placed,
    pub graph: graph::Graph,
    pub diagram_name: &'static str,
    pub diagram_path: PathBuf,
    pub spec: CaseSpec,
    pub pdk: String,
    pub params_bytes: Vec<u8>,
}

impl StickPrepared {
    /// Expands `spec` on `pdk` and places its rows into a fresh
    /// `rows_cases::Placed` BEFORE `draw_lowering::prepared_of` or
    /// `draw_lowering::lowered` runs on it.
    pub fn prepare_rows(
        spec: &CaseSpec,
        pdk: &str,
        placing: Option<&dyn Fn(&mut Declarations)>,
    ) -> (rows_cases::Placed, Expanded, PathBuf, Vec<u8>) {
        let work = WorkDir::new();
        let diagram = diagram_path(spec.diagram);
        let desc = spec.pdk(pdk);
        let tech = Tech::new(desc.clone()).expect("PDK rules");
        let package = spec.package(pdk);
        let top = package.top.clone();
        let images = circuit::images::images(&package, &top).expect("net images");
        let params_bytes = spec.parameters(&tech).encode_to_vec();

        let params_file = work.0.join("parameters.binpb");
        let circuit_file = work.0.join("circuit.binpb");
        let images_file = work.0.join("images.binpb");
        let pdk_file = work.0.join("pdk.binpb");
        std::fs::write(&params_file, &params_bytes).expect("write parameters");
        std::fs::write(&circuit_file, package.encode_to_vec()).expect("write circuit");
        std::fs::write(&images_file, images.encode_to_vec()).expect("write images");
        std::fs::write(&pdk_file, desc.encode_to_vec()).expect("write pdk");
        let variant_flag = format!(
            "--variant={top}:{pdk}:{}:{}:{}:{}",
            params_file.display(),
            circuit_file.display(),
            images_file.display(),
            pdk_file.display(),
        );

        let (base_declared, base_statements) = run_stick_declarations(
            &diagram,
            &variant_flag,
            &work.0.join("declarations.binpb"),
            &work.0.join("statements.binpb"),
        );
        let parameters = dynamic_parameters(&params_bytes);
        let base_found = rows_placing::placement(
            &rows_placing::Inputs {
                block: &top,
                parameters: &parameters,
                package: &package,
                tech: &tech,
                declarations: &base_declared,
                statements: &base_statements,
                part: None,
                form: rows_placing::Form::Diagram,
            },
            rows_placing::Carried::default(),
        )
        .expect("base rows placed");
        let base_rows_file = work.0.join("base.rows.binpb");
        std::fs::write(
            &base_rows_file,
            base_found
                .placed
                .rows
                .as_option()
                .map(Message::encode_to_vec)
                .unwrap_or_default(),
        )
        .expect("write base rows");
        let expanded = run_stick_expand(
            &diagram,
            &variant_flag,
            &base_rows_file,
            &work.0.join("expanded.binpb"),
        );

        let mut declared = base_declared;
        if let Some(placing) = placing {
            placing(&mut declared);
        }
        let placed = build_placed_rows(
            diagram.clone(),
            package,
            tech,
            &params_bytes,
            declared,
            base_statements,
        );
        (placed, expanded, diagram, params_bytes)
    }

    /// Prepares `spec` on `pdk` exactly as `case_drawing.prepared` does:
    /// expands on unmodified declarations first, then applies `placing` (if
    /// given) before placing the final rows and running
    /// `draw_lowering::prepared_of`.
    pub fn prepare(
        spec: &CaseSpec,
        pdk: &str,
        placing: Option<&dyn Fn(&mut Declarations)>,
    ) -> StickPrepared {
        let (placed, expanded, diagram, params_bytes) = Self::prepare_rows(spec, pdk, placing);
        Self::finish_prepare(*spec, pdk, diagram, params_bytes, placed, expanded)
    }

    /// Prepares `spec` on `pdk` with gaps pinned BEFORE `stick_expand` runs,
    /// matching `shapes_before_test.py`'s `drawn_by_python` under
    /// `derived_gaps.stated(placed(native))`.
    pub fn prepare_pinned(
        spec: &CaseSpec,
        pdk: &str,
        row_gaps_by_frame: &[Vec<i64>],
        frame_gaps_nm: &[i64],
    ) -> StickPrepared {
        let work = WorkDir::new();
        let diagram = diagram_path(spec.diagram);
        let desc = spec.pdk(pdk);
        let tech = Tech::new(desc.clone()).expect("PDK rules");
        let package = spec.package(pdk);
        let top = package.top.clone();
        let images = circuit::images::images(&package, &top).expect("net images");
        let params_bytes = spec.parameters(&tech).encode_to_vec();

        let params_file = work.0.join("parameters.binpb");
        let circuit_file = work.0.join("circuit.binpb");
        let images_file = work.0.join("images.binpb");
        let pdk_file = work.0.join("pdk.binpb");
        std::fs::write(&params_file, &params_bytes).expect("write parameters");
        std::fs::write(&circuit_file, package.encode_to_vec()).expect("write circuit");
        std::fs::write(&images_file, images.encode_to_vec()).expect("write images");
        std::fs::write(&pdk_file, desc.encode_to_vec()).expect("write pdk");
        let variant_flag = format!(
            "--variant={top}:{pdk}:{}:{}:{}:{}",
            params_file.display(),
            circuit_file.display(),
            images_file.display(),
            pdk_file.display(),
        );

        let (mut declared, base_statements) = run_stick_declarations(
            &diagram,
            &variant_flag,
            &work.0.join("declarations.binpb"),
            &work.0.join("statements.binpb"),
        );
        pin_declarations(&mut declared, row_gaps_by_frame, frame_gaps_nm);

        let parameters = dynamic_parameters(&params_bytes);
        let pinned_found = rows_placing::placement(
            &rows_placing::Inputs {
                block: &top,
                parameters: &parameters,
                package: &package,
                tech: &tech,
                declarations: &declared,
                statements: &base_statements,
                part: None,
                form: rows_placing::Form::Diagram,
            },
            rows_placing::Carried::default(),
        )
        .expect("pinned rows placed");
        let rows_file = work.0.join("pinned.rows.binpb");
        std::fs::write(
            &rows_file,
            pinned_found
                .placed
                .rows
                .as_option()
                .map(Message::encode_to_vec)
                .unwrap_or_default(),
        )
        .expect("write pinned rows");
        let expanded = run_stick_expand(
            &diagram,
            &variant_flag,
            &rows_file,
            &work.0.join("expanded.binpb"),
        );
        let placed = build_placed_rows(
            diagram.clone(),
            package,
            tech,
            &params_bytes,
            declared,
            base_statements,
        );
        Self::finish_prepare(*spec, pdk, diagram, params_bytes, placed, expanded)
    }

    fn finish_prepare(
        spec: CaseSpec,
        pdk: &str,
        diagram: PathBuf,
        params_bytes: Vec<u8>,
        mut placed: rows_cases::Placed,
        expanded: Expanded,
    ) -> StickPrepared {
        let declared = placed.inputs.declarations.clone();
        let said = draw_lowering::Said {
            block: &placed.inputs.package.top,
            name: spec.diagram,
            path: diagram.as_os_str(),
            script: false,
        };
        let prepared =
            draw_lowering::prepared_of(&mut placed.drawing, &placed.inputs, &expanded, &said)
                .unwrap_or_else(|r| panic!("prepared_of failed: {}", r.failure.said()));
        StickPrepared {
            placed,
            expanded,
            declared,
            given: prepared.given,
            graph: prepared.graph,
            diagram_name: spec.diagram,
            diagram_path: diagram,
            spec,
            pdk: pdk.to_string(),
            params_bytes,
        }
    }

    /// Where failures of this diagram are reported (`draw_lowering::Said`).
    pub fn said(&self) -> draw_lowering::Said<'_> {
        draw_lowering::Said {
            block: &self.placed.inputs.package.top,
            name: self.diagram_name,
            path: self.diagram_path.as_os_str(),
            script: false,
        }
    }

    /// The current placed rows on the drawing (`draw_lowering::placed_of`).
    pub fn rows(&self) -> Placed {
        draw_lowering::placed_of(&self.placed.drawing)
            .unwrap_or_else(|f| panic!("placed rows: {}", f.said()))
    }

    /// States `more` on the layout (`draw_lowering::state_of`), placing rows
    /// again where single cuts change.
    pub fn state(&mut self, more: &[Statement]) {
        if more.is_empty() {
            return;
        }
        let expanded = Expanded {
            statements: more.to_vec(),
            ..Default::default()
        };
        draw_lowering::state_of(&mut self.placed.drawing, &self.placed.inputs, &expanded)
            .unwrap_or_else(|r| panic!("statement refused: {}", r.failure.said()));
    }

    /// Builds the lowering's first request for `graph` (defaulting to
    /// `self.graph`), via `draw_lowering::snapshot_of` and
    /// `draw_lowering::request::first`.
    pub fn first_request(&self, graph: Option<&graph::Graph>) -> lowering::Request {
        let current = self.rows();
        let snapshot = draw_lowering::snapshot_of(
            &self.placed.drawing,
            &self.placed.inputs,
            &current,
            &self.given,
        )
        .unwrap_or_else(|failure| panic!("snapshot: {}", failure.said()));
        draw_lowering::request::first(&snapshot, graph.unwrap_or(&self.graph))
    }

    /// Places the rows again at `gaps` (flattened frame by frame) and `apart`
    /// between frames (`draw_lowering::place_again_of`).
    pub fn try_place_again(
        &self,
        gaps: &[i64],
        apart: &[i64],
    ) -> Result<Placed, stick_failures::Failure> {
        let current = self.rows();
        draw_lowering::place_again_of(
            &self.placed.drawing,
            &self.placed.inputs,
            &current,
            gaps,
            apart,
        )
    }

    /// Places the rows again at `gaps` and `apart`, panicking on refusal.
    pub fn place_again(&self, gaps: &[i64], apart: &[i64]) -> Placed {
        self.try_place_again(gaps, apart)
            .unwrap_or_else(|f| panic!("place_again failed: {}", f.said()))
    }

    /// Builds the `Drawing` request from `first_req`, `decision` and `moved`
    /// (`draw_lowering::drawing_request_of`).
    pub fn drawing_request(
        &self,
        first_req: &lowering::Request,
        decision: &lowering::Decision,
        moved: &Placed,
    ) -> lowering::Drawing {
        draw_lowering::drawing_request_of(
            &self.placed.drawing,
            &self.placed.inputs,
            first_req,
            decision,
            moved,
        )
        .unwrap_or_else(|r| panic!("drawing_request failed: {}", r.failure.said()))
    }

    /// Builds a `RoomRequest` from a failed `first_req` and its `Result`
    /// (`draw_lowering::room_request_of`).
    pub fn room_request(
        first_req: &lowering::Request,
        first_result: &lowering::Result,
    ) -> lowering::RoomRequest {
        draw_lowering::room_request_of(first_req, first_result)
            .unwrap_or_else(|r| panic!("room_request failed: {}", r.failure.said()))
            .unwrap_or_else(|| panic!("expected a RoomRequest for {first_result:?}"))
    }

    /// Runs `first_req` (and if it returns a `Decision`, places rows again
    /// and runs the `Drawing` request), appending every sent `LoweringRequest`
    /// to `recorded`.
    pub fn lower_recorded(
        &self,
        first_req: lowering::Request,
        recorded: &mut Vec<lowering::LoweringRequest>,
    ) -> (lowering::Result, Option<Placed>) {
        let first_msg = first(first_req.clone());
        recorded.push(first_msg.clone());
        let first_res = result_of(&first_msg);
        if let Some(Given::Decision(decision)) = &first_res.result {
            let moved = self.place_again(&decision.gaps, &decision.apart);
            let draw_req = self.drawing_request(&first_req, decision, &moved);
            let draw_msg = drawing(draw_req);
            recorded.push(draw_msg.clone());
            let draw_res = result_of(&draw_msg);
            (draw_res, Some(moved))
        } else {
            (first_res, None)
        }
    }

    /// Applies `result` (with `moved` if widened), runs `applied::said` (mark
    /// and cells) and `draw_finishing::checked`, and returns the deterministic
    /// `--cells` `Library` bytes.
    pub fn apply_and_finish(
        &mut self,
        result: &lowering::Result,
        moved: Option<Placed>,
    ) -> Vec<u8> {
        let choices = lowering_cases::choices(result);
        let block = self.placed.inputs.package.top.clone();
        let said = draw_lowering::Said {
            block: &block,
            name: self.diagram_name,
            path: self.diagram_path.as_os_str(),
            script: false,
        };
        try_apply_and_finish(
            &mut self.placed,
            &self.expanded,
            &said,
            &result.encode_to_vec(),
            moved,
            &choices,
        )
        .unwrap_or_else(|e| panic!("apply_and_finish failed: {e}"))
    }

    /// Rebuilds a prepared layout with the committed `PinsCase`'s gaps and
    /// statements (produced by `routing/pins.py::pinning` and held by
    /// `//ledare/layout/routing:pins_cases_test`) stated back via
    /// `draw_lowering::prepared_of` and `draw_lowering::state_of`.
    pub fn stated_back(&self, case: &PinsCase) -> StickPrepared {
        let gaps_by_frame: BTreeMap<&str, &[i64]> = case
            .gaps
            .iter()
            .map(|g| (g.frame.as_str(), g.nm.as_slice()))
            .collect();
        let current = self.rows();
        let rows = current.rows.as_option().expect("placed rows");
        let mut declared = self.declared.clone();
        if rows.frames.is_empty() {
            let gaps = gaps_by_frame.get("").copied().unwrap_or(&[]);
            pin_declarations(&mut declared, &[gaps.to_vec()], &[]);
        } else {
            let by_frame: Vec<Vec<i64>> = rows
                .frames
                .iter()
                .map(|f| {
                    gaps_by_frame
                        .get(f.name.as_str())
                        .copied()
                        .unwrap_or(&[])
                        .to_vec()
                })
                .collect();
            pin_declarations(&mut declared, &by_frame, &case.frame_gaps);
        }
        let tech = Tech::new(self.placed.inputs.tech.pdk().clone()).expect("pdk rules");
        let placed = build_placed_rows(
            self.diagram_path.clone(),
            self.placed.inputs.package.clone(),
            tech,
            &self.params_bytes,
            declared,
            self.placed.inputs.statements.clone(),
        );
        let mut prep = Self::finish_prepare(
            self.spec,
            &self.pdk,
            self.diagram_path.clone(),
            self.params_bytes.clone(),
            placed,
            self.expanded.clone(),
        );
        let mut statements = Vec::new();
        for group in [&case.rooms, &case.orders, &case.sides] {
            if let Some(s) = group.as_option() {
                statements.extend_from_slice(&s.statements);
            }
        }
        prep.state(&statements);
        prep
    }
}

/// Replaces every gap in `declared` with pinned `Nm` gaps (clearing `source`).
fn pin_declarations(
    declared: &mut Declarations,
    row_gaps_by_frame: &[Vec<i64>],
    frame_gaps_nm: &[i64],
) {
    assert_eq!(declared.frames.len(), row_gaps_by_frame.len());
    for (frame, gaps) in declared.frames.iter_mut().zip(row_gaps_by_frame) {
        frame.gaps = gaps
            .iter()
            .map(|&nm| StatedGap {
                gap: Some(stated_gap::Gap::Nm(nm)),
                ..Default::default()
            })
            .collect();
    }
    if declared.frames.len() > 1 {
        declared.gaps = frame_gaps_nm
            .iter()
            .map(|&nm| StatedGap {
                gap: Some(stated_gap::Gap::Nm(nm)),
                ..Default::default()
            })
            .collect();
    }
}

/// Runs `first` -> `Decision` -> `place_again` -> `drawing` -> `Drawn`
/// (request_checks.py's `ProgramChecks.decided`), appending both requests to
/// `recorded`.
pub fn decided_pair_recorded(
    prep: &StickPrepared,
    req: lowering::Request,
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (lowering::Decision, lowering::Drawn) {
    let first_msg = first(req.clone());
    recorded.push(first_msg.clone());
    let first_res = result_of(&first_msg);
    let Some(Given::Decision(decision)) = first_res.result else {
        panic!("expected Decision, got {first_res:?}");
    };
    let moved = prep.place_again(&decision.gaps, &decision.apart);
    let draw_req = prep.drawing_request(&req, &decision, &moved);
    let draw_msg = drawing(draw_req);
    recorded.push(draw_msg.clone());
    let draw_res = result_of(&draw_msg);
    let Some(Given::Drawn(drawn)) = draw_res.result else {
        panic!("expected Drawn, got {draw_res:?}");
    };
    (*decision, *drawn)
}
