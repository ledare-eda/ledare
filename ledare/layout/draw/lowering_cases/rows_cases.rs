// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing's cases that placed rows from declarations and lowered a
//! graph on them through lowered.py, built in Rust (proposals/done/
//! layout_in_rust.md, step 17): each case's requests, in the order that its
//! Python test made them, of the same inputs. The rows are placed by the
//! drawing's own placement (draw_rows' `placed`), as `Layout.
//! place_declarations` placed them; each first request is the drawing's,
//! of its own snapshot (draw_lowering's `snapshot_of` and `first`), as
//! lowered.py's `request_of` built it, with the pins, objects and
//! statements that a test gave; where the Python test applied what the
//! lowering drew, it is applied by the drawing's own `apply`
//! (draw_lowering's `applied`), as `Layout.apply` applied it; and where it
//! finished the cell, the cell is finished by the drawing's own `finish`
//! (draw_finishing's `checked`). They are run by the lowering's cases'
//! (lowering_cases' `result_of`); their parity gate held them to the
//! Python's recordings until step 17 deleted it. A test-only library (linked by tests and the test-only sign-off
//! fixture generator `three_vias_fixture`), which no production action's
//! program links; here, below the drawing, as no part of the routing may
//! depend on it.

pub mod asked;
pub mod capacitor_edges;
pub mod completion;
pub mod decisions;
pub mod declared;
pub mod end_rooms;
pub mod matched_vias;
pub mod notch;
pub mod own_orders;
pub mod paths;
pub mod rail_continues;
pub mod requests;
pub mod room_of;
pub mod segment_cases;
pub mod segments;
pub mod side_statements;
pub mod single_cut_vias;
pub mod site_bounds;
pub mod stated;
pub mod supply_wires;
pub mod widths;
pub mod within;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use buffa::{Message, MessageField};
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::generated::descriptor::{
    DescriptorProto, FileDescriptorProto, FileDescriptorSet,
};
use buffa_descriptor::reflect::DynamicMessage;
use cell_rust_proto::ledare::{Rect as RectMessage, Shape};
use child_cells::Children;
use circuit_rust_proto::ledare::Package;
use draw_inputs::Inputs;
use draw_rows::Drawing;
use draw_state::Edge;
use graph_rust_proto::ledare::routing as graph;
use lowering_rust_proto::ledare::lowering;
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::Declarations;
use statements_rust_proto::ledare::{Statement, Statements};
use stick_failures::Source;
use tech::Tech;

pub use lowering_cases::request_testing::descriptor;

/// Each ported case here by the id of the Python test that made its
/// requests, with the requests that it made, in their order, which the
/// renaming test lowers renamed (renaming_tests.rs). A case whose later request is of a
/// layout that an earlier one's drawing was applied to runs the lowering's
/// program to build it.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut all = matched_vias::cases();
    all.extend(widths::cases());
    all.extend(supply_wires::cases());
    all.extend(rail_continues::cases());
    all.extend(own_orders::cases());
    all.extend(completion::cases());
    all.extend(site_bounds::cases());
    all.extend(within::cases());
    all.extend(segments::cases());
    all.extend(single_cut_vias::cases());
    all.extend(side_statements::cases());
    all.extend(notch::cases());
    all.extend(capacitor_edges::cases());
    all.extend(end_rooms::cases());
    all.extend(room_of::cases());
    all.extend(requests::cases());
    all.extend(paths::cases());
    all.extend(stated::cases());
    all
}

/// The request of the room that the drawing asks of `result`, the failure
/// of the first request `first`, as `lowered` asks it, and as lowered.py's
/// `_failed` asked it (draw_lowering's `room_request_of`); a failure that
/// asks for none, or that the drawing refuses to write, fails the test.
pub fn room_request(
    first: &lowering::Request,
    result: &lowering::Result,
) -> lowering::LoweringRequest {
    let room = match draw_lowering::room_request_of(first, result) {
        Ok(Some(room)) => room,
        Ok(None) => panic!("no room asked of {result:?}"),
        Err(refusal) => panic!("the room refused: {}", refusal.failure.said()),
    };
    lowering::LoweringRequest {
        request: Some(lowering::__buffa::oneof::lowering_request::Request::Room(
            Box::new(room),
        )),
        ..Default::default()
    }
}

/// A layout of `package`'s top on `pdk` with no rows, as a test's
/// `Layout(block, pdk)` was before it drew anything: for applying what the
/// lowering drew of a request of the lowering's cases of no rows
/// (lowering_cases' `no_rows`), whose shapes drawn before the routing the
/// test draws into it first (`draw_all`).
pub fn bare(package: Package, pdk: &str) -> Placed {
    let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
    let block = package.top.clone();
    let inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{block}.stk"))),
        part: None,
        message: "cases.Parameters".into(),
        parameters: no_parameters(),
        tech,
        package,
        bindings: None,
        children: Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: Declarations::default(),
        statements: Statements::default(),
    };
    Placed {
        drawing: Drawing::default(),
        inputs,
    }
}

/// A message of no field, `cases.Parameters`, as the parameters of a
/// `Layout` of none, which state no pin, single cut or matched enclosure
/// to the placement.
fn no_parameters() -> DynamicMessage {
    let set = FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("cases.proto".into()),
            package: Some("cases".into()),
            syntax: Some("proto3".into()),
            message_type: vec![DescriptorProto {
                name: Some("Parameters".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pool = DescriptorPool::decode(&set.encode_to_vec()).expect("the parameters' descriptors");
    DynamicMessage::new_by_name(Arc::new(pool), "cases.Parameters").expect("cases.Parameters")
}

/// A layout of a package's top, its rows placed of declarations, and the
/// program's inputs that placed them.
pub struct Placed {
    pub drawing: Drawing,
    pub inputs: Inputs,
}

/// A directory of its own, of this run and this call, that the rows of a
/// placement are written to for the drawing's placement to check them
/// against, or a stand-in of the lowering's program its requests
/// (`asked`): under the test's own temporary directory, or, where a program
/// run by hand has none, under the system's, its name of this process and
/// call, as two runs at once would write the same name. Removed with what
/// it holds when dropped, whether the placement succeeded or not, so that
/// a run leaves nothing behind.
pub(crate) struct RowsDir(pub(crate) PathBuf);

impl RowsDir {
    pub(crate) fn new() -> RowsDir {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let call = CALLS.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("rows_cases.{}.{call}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("the rows' directory");
        RowsDir(dir)
    }
}

impl Drop for RowsDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A diagram of no text, `name`.stk in the test's own temporary directory,
/// which locates nothing in the words that the drawing says of a failure:
/// where a drawing's failure, which reads its diagram, is said
/// (`draw_lowering::Said`) of a layout that no diagram drew.
pub fn blank_diagram(name: &str) -> PathBuf {
    let root = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let diagram = root.join(format!("{name}.stk"));
    std::fs::write(&diagram, "").expect("the diagram written");
    diagram
}

/// The rows of `declarations` placed on a layout of `package`'s top on
/// `pdk`, of no parameters, as `Layout.place_declarations` placed them: the
/// drawing's placement (draw_rows' `placed`), its rows checked against
/// the placement's own (rows_placing's `placement`), as the drawing step
/// checks them against the rows step's.
pub fn place(package: Package, pdk: &str, declarations: Declarations) -> Placed {
    place_stated(package, pdk, declarations, Statements::default())
}

/// The rows of `declarations` placed as `place` places them, the layout
/// stated `statements` before its rows are placed, as `Layout.state`
/// states those of the rows' heads, such as `single_cuts`, before anything
/// but the rows is drawn: the placement states them (draw_rows' `placed`
/// records them) and places the rows by them.
pub fn place_stated(
    package: Package,
    pdk: &str,
    declarations: Declarations,
    statements: Statements,
) -> Placed {
    place_on(package, descriptor(pdk), declarations, statements)
}

/// The rows of `declarations` placed as `place_stated` places them, on the
/// PDK descriptor `descriptor` directly: for fixtures whose PDK descriptor
/// differs from the stock one (such as `fixture_pdk` or `drawn_cuts_pdk`).
pub fn place_on(
    package: Package,
    descriptor: Pdk,
    declarations: Declarations,
    statements: Statements,
) -> Placed {
    let tech = Tech::new(descriptor).expect("the PDK's rules");
    let block = package.top.clone();
    let parameters = no_parameters();
    let found = rows_placing::placement(
        &rows_placing::Inputs {
            block: &block,
            parameters: &parameters,
            package: &package,
            tech: &tech,
            declarations: &declarations,
            statements: &statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried::default(),
    )
    .expect("the rows placed");
    let rows = found
        .placed
        .rows
        .as_option()
        .map(Message::encode_to_vec)
        .unwrap_or_default();
    let dir = RowsDir::new();
    let file = dir.0.join(format!("{block}.rows.binpb"));
    std::fs::write(&file, rows).expect("the rows written");
    let mut inputs = Inputs {
        source: Source::Diagram(PathBuf::from(format!("{block}.stk"))),
        part: None,
        message: "cases.Parameters".into(),
        parameters,
        tech,
        package,
        bindings: None,
        children: Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations,
        statements,
    };
    let drawn = draw_rows::placed(&block, file.as_os_str(), &mut inputs);
    drop(dir);
    let drawing = match drawn {
        Ok(drawing) => drawing,
        Err(failure) => panic!("the rows drawn: {failure:?}"),
    };
    Placed { drawing, inputs }
}

fn rect(at: &RectMessage) -> geometry::Rect {
    geometry::Rect::new(at.x0, at.y0, at.x1, at.y1)
}

impl Placed {
    /// A rectangle of `net`'s `layer` drawn at `at` as the block's own, as
    /// a test drew it into the cell (`layout.cell.add`, of
    /// `cell_pb2.Shape.BLOCK`), and the shape that a pin of it gives the
    /// lowering (`Shape(layer, at, net)`).
    pub fn draw(&mut self, layer: &str, net: &str, at: RectMessage) -> Shape {
        self.drawing.cell.shapes.push(Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(at.clone()),
            source: cell_rust_proto::ledare::shape::Source::BLOCK.into(),
            ..Default::default()
        });
        Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(at),
            ..Default::default()
        }
    }

    /// A rectangle of `net`'s `layer` drawn at `at` as the routing's, as a
    /// test drew it into the cell (`layout.cell.add`, of
    /// `cell_pb2.Shape.GENERATED`).
    pub fn generate(&mut self, layer: &str, net: &str, at: RectMessage) {
        self.drawing.cell.shapes.push(Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(at),
            source: cell_rust_proto::ledare::shape::Source::GENERATED.into(),
            ..Default::default()
        });
    }

    /// A pin of `net` on `layer` at `at`, as a test drew it into the cell
    /// (`layout.cell.pin`).
    pub fn cell_pin(&mut self, net: &str, layer: &str, at: RectMessage) {
        self.drawing.cell.pins.push(cell_rust_proto::ledare::Pin {
            net: net.into(),
            layer: layer.into(),
            rect: MessageField::some(at),
            ..Default::default()
        });
    }

    /// The shapes that `request` was of, those drawn before the routing,
    /// drawn into the cell in their order, as the test drew them.
    pub fn draw_all(&mut self, request: &lowering::Request) {
        let placed = request.placed.as_option().expect("what is drawn");
        self.drawing
            .cell
            .shapes
            .extend(placed.shapes.iter().cloned());
    }

    /// The cell stated to abut its neighbours at `edge` (`Layout.abut`).
    pub fn abut(&mut self, edge: Edge) {
        self.drawing.own.abutting.insert(edge);
    }

    /// The first request of `graph` on the layout, the pins `given` after
    /// the rows' and `more` stated after the layout's statements, as
    /// lowered.py's `request_of` built it of the layout's snapshot: the
    /// drawing's own snapshot and request (draw_lowering's `snapshot_of` and
    /// `first`), the rows' pins and objects the lowering's, the rows as
    /// placed both those that stand and those that the placement placed, as
    /// no case here places them again.
    pub fn request(
        &self,
        graph: &graph::Graph,
        given: &[(&str, &Shape)],
        more: &[Statement],
    ) -> lowering::Request {
        let rows = self.rows();
        let mut snapshot = draw_lowering::snapshot_of(&self.drawing, &self.inputs, &rows, &rows)
            .unwrap_or_else(|failure| panic!("the snapshot: {}", failure.said()));
        snapshot.stated.extend_from_slice(more);
        let mut request = draw_lowering::request::first(&snapshot, graph);
        for (name, shape) in given {
            request.pins.push(placed_rust_proto::ledare::rows::Pin {
                name: (*name).into(),
                shape: MessageField::some((*shape).clone()),
                ..Default::default()
            });
        }
        request
    }

    /// The rows as the placement placed them.
    fn rows(&self) -> placement_rust_proto::ledare::rows::Placed {
        match self.drawing.rows.native.as_ref().and_then(|n| n.placed()) {
            Some(Ok(rows)) => rows,
            other => panic!("the rows' placement: {other:?}"),
        }
    }

    /// The first request of `graph` on the layout as `request` builds it,
    /// but of a test's own `pins` and `objects` in place of the rows', as
    /// lowered.py's `request_of` wrote those that a test gave it, none
    /// where it gave none (segment_cases.py's specimens give theirs).
    pub fn request_of(
        &self,
        graph: &graph::Graph,
        pins: Vec<placed_rust_proto::ledare::rows::Pin>,
        objects: Option<Vec<placed_rust_proto::ledare::rows::Object>>,
        more: &[Statement],
    ) -> lowering::Request {
        let mut request = self.request(graph, &[], more);
        request.pins = pins;
        request.objects = objects.map_or_else(MessageField::none, |objects| {
            MessageField::some(lowering::Objects {
                objects,
                ..Default::default()
            })
        });
        request
    }

    /// The rows' row `name` as the placement placed it.
    pub fn row(&self, name: &str) -> placed_rust_proto::ledare::rows::Row {
        self.rows()
            .rows
            .as_option()
            .and_then(|rows| rows.rows.iter().find(|row| row.name == name).cloned())
            .unwrap_or_else(|| panic!("the rows' row {name}"))
    }

    /// The rows' rows, in their order.
    pub fn rows_placed(&self) -> Vec<placed_rust_proto::ledare::rows::Row> {
        self.rows()
            .rows
            .as_option()
            .map(|rows| rows.rows.clone())
            .unwrap_or_default()
    }

    /// The pin `name` of the rows, its shape, as a test reads it
    /// (`native.pins`).
    pub fn pin_shape(&self, name: &str) -> Shape {
        let request = self.request(&graph::Graph::default(), &[], &[]);
        request
            .pins
            .into_iter()
            .find(|p| p.name == name)
            .and_then(|p| p.shape.into_option())
            .unwrap_or_else(|| panic!("the rows' pin {name}"))
    }

    /// The pin `name` of the rows, its rectangle.
    pub fn pin(&self, name: &str) -> RectMessage {
        self.pin_shape(name)
            .rect
            .into_option()
            .unwrap_or_else(|| panic!("the rows' pin {name}'s rect"))
    }

    /// The rows' box, of their shapes (`NativeRows.bbox`).
    pub fn rows_box(&self) -> geometry::Rect {
        let rows = match self.drawing.rows.native.as_ref().and_then(|n| n.placed()) {
            Some(Ok(rows)) => rows,
            other => panic!("the rows' placement: {other:?}"),
        };
        let shapes = rows
            .rows
            .as_option()
            .map(|r| r.shapes.as_slice())
            .unwrap_or_default();
        geometry::Rect::bounding(shapes.iter().filter_map(|s| s.rect.as_option().map(rect)))
            .expect("the rows' shapes")
    }

    /// `result`, a failure, handed to the drawing's own application
    /// (draw_lowering's `applied`), which writes into the cell only what a
    /// lowering drew: refused, the cell as it was, its shapes, pins and
    /// placements, as `apply_lowering` raised and left the layout as it was.
    /// A result that applies, or a cell that the refusal changed, fails the
    /// test.
    pub fn apply_refused(&mut self, result: &lowering::Result) {
        let before = self.drawing.cell.clone();
        let refused = draw_lowering::applied::applied(
            &mut self.drawing,
            &self.inputs,
            &result.encode_to_vec(),
            None,
            &lowering::Choices::default(),
        );
        assert!(refused.is_err(), "the drawing refused a failure");
        assert_eq!(self.drawing.cell, before, "the cell as it was");
    }

    /// What the lowering drew, `result`, a first request's, applied to the
    /// layout as `Layout.apply` applied it: the drawing's own (draw_lowering's
    /// `applied`), its choices read as the drawing reads them
    /// (lowering_cases' `choices`).
    pub fn apply(&mut self, result: &lowering::Result) {
        let choices = lowering_cases::choices(result);
        if let Err(refusal) = draw_lowering::applied::applied(
            &mut self.drawing,
            &self.inputs,
            &result.encode_to_vec(),
            None,
            &choices,
        ) {
            panic!("the drawing applied: {}", refusal.failure.said());
        }
    }

    /// The layout finished, as `Layout.finish` finished it: the drawing's
    /// own (draw_finishing's `checked`), what its checks refused of the
    /// cell in their words; a step that fails instead, which the Python
    /// raised as another error than the checks' refusal, fails the test.
    pub fn finish(&mut self) -> Result<(), String> {
        self.checked().refusal.map_or(Ok(()), Err)
    }

    /// The layout finished as `finish` finishes it, what the drawing's own
    /// finish found and wrote (draw_finishing's `Checked`): where it
    /// finished the cell, the files that `draw` writes of it, its GDS and
    /// the circuit as drawn among them (`written`); a step that fails fails
    /// the test.
    pub fn checked(&mut self) -> draw_finishing::Checked {
        let (checked, failure) = draw_finishing::checked(&mut self.drawing, &mut self.inputs);
        if let Some(failure) = failure {
            panic!("a step of finish failed: {}", failure.said());
        }
        checked
    }

    /// The layout finished, as `Layout.finish` finished it, the cell that it
    /// finished, as its message (`Cell.proto`); a refusal or a step that
    /// fails fails the test.
    pub fn finished(&mut self) -> cell_rust_proto::ledare::Cell {
        if let Err(words) = self.finish() {
            panic!("the layout finished: {words}");
        }
        draw_finishing::cell_message(&self.inputs.package.top, &self.drawing.cell)
    }

    /// The cell's box (`Cell.bbox`): its shapes' and its pins', as it
    /// places no cell (draw_finishing's `bbox`).
    pub fn bbox(&self) -> geometry::Rect {
        let cell = &self.drawing.cell;
        assert!(cell.placements.is_empty(), "no cell placed");
        geometry::Rect::bounding(
            cell.shapes
                .iter()
                .filter_map(|s| s.rect.as_option().map(rect))
                .chain(
                    cell.pins
                        .iter()
                        .filter_map(|p| p.rect.as_option().map(rect)),
                ),
        )
        .expect("a cell with something drawn")
    }

    /// The cell's pins of `net`, their rectangles, in their order.
    pub fn pins_of(&self, net: &str) -> Vec<geometry::Rect> {
        self.drawing
            .cell
            .pins
            .iter()
            .filter(|p| p.net == net)
            .filter_map(|p| p.rect.as_option().map(rect))
            .collect()
    }
}

/// The file of `flag` that the drawing's finish wrote of the cell that it
/// finished, as `draw` writes it: `--gds`, its GDS, or `--drawn-circuit`,
/// the circuit as drawn, which the layouts' actions hand the reference
/// netlist's program. A finish that wrote nothing, or failed to, fails the
/// test.
pub fn written<'a>(checked: &'a draw_finishing::Checked, flag: &str) -> &'a [u8] {
    let written = checked.written.as_ref().expect("what finish wrote");
    assert!(
        written.failure.is_none(),
        "the files written: {:?}",
        written.failure
    );
    written
        .files
        .iter()
        .find(|(name, _)| *name == flag)
        .map(|(_, bytes)| bytes.as_slice())
        .unwrap_or_else(|| panic!("the file {flag}"))
}

/// `request`'s rows' objects, each standing for every layer (a test's
/// `_layerless`: `objects_of`, its layers dropped).
pub fn layerless(mut request: lowering::Request) -> lowering::Request {
    if let Some(objects) = request.objects.as_option_mut() {
        for object in &mut objects.objects {
            object.layers.clear();
        }
    }
    request
}

/// A shape drawn before the routing as the block's own
/// (`cell_pb2.Shape.BLOCK`).
pub fn drawn(layer: &str, net: &str, at: RectMessage) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(at),
        source: cell_rust_proto::ledare::shape::Source::BLOCK.into(),
        ..Default::default()
    }
}

/// Each pin by its name, as a test reads the rows' (`native.pins`).
pub fn pins(request: &lowering::Request) -> BTreeMap<String, RectMessage> {
    request
        .pins
        .iter()
        .filter_map(|p| {
            p.shape
                .as_option()
                .and_then(|s| s.rect.as_option())
                .map(|r| (p.name.clone(), r.clone()))
        })
        .collect()
}

/// Each point that `drawn` placed, by its node's name (`DrawnGraph.points`);
/// a name that two points have fails the test, as a node has one point.
pub fn points(drawn: &lowering::Drawn) -> BTreeMap<String, (i64, i64)> {
    let mut found = BTreeMap::new();
    for p in &drawn.points {
        if found.insert(p.name.clone(), (p.x, p.y)).is_some() {
            panic!("two points of {}", p.name);
        }
    }
    found
}

/// The shapes that `drawn` drew of `owner`, in their order.
pub fn owned<'a>(drawn: &'a lowering::Drawn, owner: &str) -> Vec<&'a Shape> {
    drawn
        .shapes
        .iter()
        .filter(|o| o.owner == owner)
        .filter_map(|o| o.shape.as_option())
        .collect()
}

/// The last shape that `drawn` drew of `owner`, as a dict of its shapes
/// keeps it (`dict(drawn.shapes)[owner]`).
pub fn last<'a>(drawn: &'a lowering::Drawn, owner: &str) -> &'a Shape {
    owned(drawn, owner)
        .pop()
        .unwrap_or_else(|| panic!("a shape of {owner}"))
}

/// A shape's rectangle.
pub fn rect_of(shape: &Shape) -> geometry::Rect {
    rect(shape.rect.as_option().expect("a rect"))
}
