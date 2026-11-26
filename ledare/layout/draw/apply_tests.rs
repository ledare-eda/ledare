//! An origin compared as `_Origin.matches` compared it, in its order, each
//! part only where those before it are the same; `apply`'s steps in their
//! order, the first that fails stopping the rest; and the cell's writes over
//! the drawing program's cells file's `Geometry` message.

use super::*;
use cell_rust_proto::ledare::{Geometry, Placement, Rect as RectMessage, Shape, shape::Source};

/// A comparison that counts each part that it compares, the rows by
/// identity (equal numbers), the drawing and the statements by value, a
/// statement of -1 failing, as Python's `==` may raise.
#[derive(Default)]
struct Counted {
    rows: usize,
    drawings: usize,
    statements: usize,
}

impl Compare<i64, Vec<i64>> for Counted {
    type Error = &'static str;

    fn same_rows(&mut self, a: &i64, b: &i64) -> bool {
        self.rows += 1;
        a == b
    }

    fn same_drawing(&mut self, a: &Vec<i64>, b: &Vec<i64>) -> Result<bool, &'static str> {
        self.drawings += 1;
        Ok(a == b)
    }

    fn same_statement(&mut self, a: &i64, b: &i64) -> Result<bool, &'static str> {
        self.statements += 1;
        if *a < 0 || *b < 0 {
            return Err("raised");
        }
        Ok(a == b)
    }
}

fn origin() -> Origin<i64, Vec<i64>> {
    Origin {
        layout: 7,
        rows: Some(1),
        drawing: vec![1, 2, 3],
        stated: vec![10, 11],
        abutting: [Edge::Top].into_iter().collect(),
        positions: vec![("a".into(), 100)],
        frozen: false,
        lowerings: 2,
    }
}

/// The same state matches, each part compared once; any part changed
/// refuses.
#[test]
fn an_origin_matches_its_state_alone() {
    let read = origin();
    let mut counted = Counted::default();
    assert_eq!(read.matches(&origin(), &mut counted), Ok(true));
    assert_eq!(
        (counted.rows, counted.drawings, counted.statements),
        (1, 1, 2)
    );
    type Change = fn(&mut Origin<i64, Vec<i64>>);
    let changes: Vec<Change> = vec![
        |o| o.layout = 8,
        |o| o.rows = Some(2),
        |o| o.rows = None,
        |o| o.drawing.push(4),
        |o| o.stated.push(12),
        |o| o.stated[1] = 12,
        |o| o.abutting.clear(),
        |o| o.positions[0].1 = 200,
        |o| o.frozen = true,
        |o| o.lowerings = 3,
    ];
    for (k, change) in changes.into_iter().enumerate() {
        let mut now = origin();
        change(&mut now);
        assert_eq!(
            read.matches(&now, &mut Counted::default()),
            Ok(false),
            "{k}"
        );
    }
}

/// As Python compared the tuple of them: the rows first, none of the rest
/// compared where they differ; the drawing only where the layout is the
/// same; the statements that both hold, in turn, then their counts, as
/// CPython compares tuples, so that a comparison that fails fails the
/// whole even where their counts differ (Sol's review of !1275).
#[test]
fn an_origin_compares_in_pythons_order() {
    let read = origin();
    let mut counted = Counted::default();
    let mut now = origin();
    now.rows = Some(2);
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.drawings, counted.statements), (0, 0));
    let mut counted = Counted::default();
    let mut now = origin();
    now.layout = 8;
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.rows, counted.drawings), (1, 0));
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated.push(12);
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.drawings, counted.statements), (1, 2));
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated[1] = -1;
    assert_eq!(read.matches(&now, &mut counted), Err("raised"));
    assert_eq!(counted.statements, 2);
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated[1] = -1;
    now.stated.push(12);
    assert_eq!(read.matches(&now, &mut counted), Err("raised"));
    assert_eq!(counted.statements, 2);
}

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// The drawing program's cell, its cells file's `Geometry` message, as
/// `apply` writes it, by `CellWrites`' contract: every write refused on a
/// finished cell; each shape written as Ledare's, drawn by Ledare with no
/// relaxed strip and no scope, whatever the value given holds; a shape
/// added refused first where its layer is none of the PDK's or its net none
/// of the schematic's, in `generated_problem`'s words, the check that
/// Python's `_add_generated` makes; a pin of no scope. A refused write
/// writes nothing.
struct Program {
    geometry: Geometry,
    frozen: bool,
    tech: tech::Tech,
    module: circuit_rust_proto::ledare::Module,
    name: String,
}

#[derive(Debug, PartialEq)]
enum Refused {
    Finished,
    NoInstance(String),
    NoShapes,
    Problem(String),
}

impl Program {
    fn open(&self) -> Result<(), Refused> {
        if self.frozen {
            Err(Refused::Finished)
        } else {
            Ok(())
        }
    }
}

/// `shape` as Ledare writes it, as `Shape(layer, rect, net, GENERATED)`
/// makes it: its source Ledare's, no relaxed strip, no scope.
fn generated(mut shape: Shape) -> Shape {
    shape.source = Source::GENERATED.into();
    shape.relaxed_strip = false;
    shape.scope = String::new();
    shape
}

impl CellWrites for Program {
    type Shape = Shape;
    type Transform = geometry::Transform;
    type Error = Refused;

    fn replace_shapes(
        &mut self,
        start: usize,
        end: usize,
        shapes: Vec<Shape>,
    ) -> Result<(), Refused> {
        self.open()?;
        if start > end || end > self.geometry.shapes.len() {
            return Err(Refused::NoShapes);
        }
        self.geometry
            .shapes
            .splice(start..end, shapes.into_iter().map(generated));
        Ok(())
    }

    fn move_instance(&mut self, name: &str, transform: geometry::Transform) -> Result<(), Refused> {
        self.open()?;
        // A test's few placements, found by a scan.
        let placed = self
            .geometry
            .placements
            .iter_mut()
            .find(|p| p.name == name)
            .ok_or_else(|| Refused::NoInstance(name.into()))?;
        placed.x = transform.x;
        placed.y = transform.y;
        placed.rotation = transform.rotation;
        placed.mirror = transform.mirror;
        Ok(())
    }

    fn add_shape(&mut self, shape: Shape) -> Result<(), Refused> {
        self.open()?;
        let r = shape.rect.as_option().cloned().unwrap_or_default();
        let checked = spacing::Shape {
            layer: &shape.layer,
            rect: geometry::Rect::new(r.x0, r.y0, r.x1, r.y1),
            net: &shape.net,
        };
        if let Some(problem) =
            statements::generated_problem(&self.tech, &self.module, &self.name, &checked)
        {
            return Err(Refused::Problem(problem));
        }
        self.geometry.shapes.push(generated(shape));
        Ok(())
    }

    fn add_pin(&mut self, net: &str, shape: Shape) -> Result<(), Refused> {
        self.open()?;
        self.geometry.pins.push(cell_rust_proto::ledare::Pin {
            net: net.into(),
            layer: shape.layer,
            rect: shape.rect,
            scope: String::new(),
            ..Default::default()
        });
        Ok(())
    }
}

fn shape(layer: &str, x0: i64, net: &str) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: RectMessage {
            x0,
            y0: 0,
            x1: x0 + 100,
            y1: 100,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    }
}

/// `shape` as a caller may give it, holding a source, a relaxed strip and a
/// scope of its own, which the cell's writes drop.
fn given(layer: &str, x0: i64, net: &str) -> Shape {
    Shape {
        source: Source::BLOCK.into(),
        relaxed_strip: true,
        scope: "X9".into(),
        ..shape(layer, x0, net)
    }
}

/// `shape` as Ledare wrote it, every field.
fn written(layer: &str, x0: i64, net: &str) -> Shape {
    Shape {
        source: Source::GENERATED.into(),
        ..shape(layer, x0, net)
    }
}

/// `apply`'s steps over the program's cell: each step's name logged as it
/// runs, the rows placed again (their shapes replaced, a cell moved), the
/// shapes and the pins written into the `Geometry` message, a step that
/// fails stopping those after it.
struct Steps {
    cell: Program,
    log: Vec<&'static str>,
    fail: Option<&'static str>,
    drawn: Vec<Shape>,
    pins: Vec<(String, Shape)>,
}

impl Steps {
    fn step(&mut self, name: &'static str) -> Result<(), Refused> {
        self.log.push(name);
        if self.fail == Some(name) {
            return Err(Refused::Finished);
        }
        Ok(())
    }
}

impl Apply for Steps {
    type Error = Refused;

    fn unchanged(&mut self) -> Result<(), Refused> {
        self.step("unchanged")
    }
    fn staged(&mut self) -> Result<(), Refused> {
        self.step("staged")
    }
    fn least_rows(&mut self) -> Result<(), Refused> {
        self.step("least_rows")
    }
    fn rows_again(&mut self) -> Result<(), Refused> {
        self.step("rows_again")?;
        self.cell
            .replace_shapes(0, 1, vec![given("poly", 50, "g"), given("diff", 60, "")])?;
        self.cell.move_instance(
            "X1",
            geometry::Transform {
                x: 0,
                y: 500,
                rotation: 0,
                mirror: true,
            },
        )
    }
    fn shapes(&mut self) -> Result<(), Refused> {
        self.step("shapes")?;
        for shape in std::mem::take(&mut self.drawn) {
            self.cell.add_shape(shape)?;
        }
        Ok(())
    }
    fn pins(&mut self) -> Result<(), Refused> {
        self.step("pins")?;
        for (net, shape) in std::mem::take(&mut self.pins) {
            self.cell.add_pin(&net, shape)?;
        }
        Ok(())
    }
    fn wires(&mut self) -> Result<(), Refused> {
        self.step("wires")
    }
    fn kept(&mut self) -> Result<(), Refused> {
        self.step("kept")
    }
    fn cuts_kept(&mut self) -> Result<(), Refused> {
        self.step("cuts_kept")
    }
    fn choices(&mut self) -> Result<(), Refused> {
        self.step("choices")
    }
    fn found(&mut self) -> Result<(), Refused> {
        self.step("found")
    }
    fn reserved_pads(&mut self) -> Result<(), Refused> {
        self.step("reserved_pads")
    }
}

/// A cell on sky130A of the block "inv", whose nets are a and g.
fn program() -> Program {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    Program {
        geometry: Geometry {
            shapes: vec![shape("poly", 0, "g"), shape("m1", 1000, "a")],
            placements: vec![Placement {
                name: "X1".into(),
                cell: "inv".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        frozen: false,
        tech: tech::Tech::new(descriptor("sky130A")).expect("it has layout rules"),
        module: Module {
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: vec!["a".into(), "g".into()],
                ..Default::default()
            }))),
            ..Default::default()
        },
        name: "inv".into(),
    }
}

fn steps(fail: Option<&'static str>, drawn: Vec<Shape>) -> Steps {
    Steps {
        cell: program(),
        log: Vec::new(),
        fail,
        drawn,
        pins: vec![("a".into(), given("m2", 2000, "a"))],
    }
}

/// Every step runs, in `STEPS`' order, and writes the program's cell, each
/// record whole as Python's `Layout` writes it (layout_test's
/// `test_apply_writes_each_shape_as_ledares`): the rows' shape replaced by
/// the two placed again, the cell moved, the drawn shapes after the rest,
/// each Ledare's whatever was given, and the pin of no scope.
#[test]
fn apply_runs_its_steps_in_order_into_a_geometry() {
    let mut run = steps(None, vec![given("m2", 2000, "a"), given("via1", 2000, "a")]);
    assert_eq!(apply(&mut run), Ok(()));
    assert_eq!(run.log, STEPS);
    let geometry = &run.cell.geometry;
    assert_eq!(
        geometry.shapes,
        [
            written("poly", 50, "g"),
            written("diff", 60, ""),
            shape("m1", 1000, "a"),
            written("m2", 2000, "a"),
            written("via1", 2000, "a"),
        ]
    );
    assert_eq!(
        (geometry.placements[0].y, geometry.placements[0].mirror),
        (500, true)
    );
    let pin = given("m2", 2000, "a");
    assert_eq!(
        geometry.pins,
        [cell_rust_proto::ledare::Pin {
            net: "a".into(),
            layer: "m2".into(),
            rect: pin.rect,
            ..Default::default()
        }]
    );
}

/// A drawn shape on a layer that the PDK hasn't, or of a net that the
/// schematic hasn't, refused in `generated_problem`'s words, as Python's
/// `_add_generated` refuses it: the shapes before it written, none after
/// it, and no pin, as Python's `apply` leaves them.
#[test]
fn a_shape_refused_leaves_those_before_it() {
    for (bad, words) in [
        (given("m9", 3000, "a"), "sky130A has no layer 'm9'"),
        (given("m1", 3000, "zz"), "inv has no net 'zz'"),
    ] {
        let mut run = steps(
            None,
            vec![given("m2", 2000, "a"), bad, given("m3", 4000, "a")],
        );
        assert_eq!(apply(&mut run), Err(Refused::Problem(words.into())));
        assert_eq!(run.log, STEPS[..5]);
        let geometry = &run.cell.geometry;
        assert_eq!(
            geometry.shapes,
            [
                written("poly", 50, "g"),
                written("diff", 60, ""),
                shape("m1", 1000, "a"),
                written("m2", 2000, "a"),
            ]
        );
        assert!(geometry.pins.is_empty());
    }
}

/// A step that fails stops those after it, leaving the writes of those
/// before it: each step in turn.
#[test]
fn a_step_that_fails_stops_the_rest() {
    for (k, failing) in STEPS.iter().enumerate() {
        let mut run = steps(Some(failing), vec![given("m2", 2000, "a")]);
        assert_eq!(apply(&mut run), Err(Refused::Finished), "{failing}");
        assert_eq!(run.log, STEPS[..=k], "{failing}");
        let moved = run.cell.geometry.placements[0].y == 500;
        assert_eq!(moved, k > 3, "{failing}");
    }
    // A cell write refused: the rows placed again on a finished cell write
    // nothing, and nothing after them runs.
    let mut run = steps(None, vec![given("m2", 2000, "a")]);
    run.cell.frozen = true;
    assert_eq!(apply(&mut run), Err(Refused::Finished));
    assert_eq!(run.log, STEPS[..4]);
    assert_eq!(run.cell.geometry.shapes.len(), 2);
}
