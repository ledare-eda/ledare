// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program's cell writes over its cells file's `Geometry` message, by
//! `CellWrites`' contract, in `apply`'s steps' order, the first that fails
//! stopping the rest (moved from apply_tests.rs with the writes); and the
//! meets that `met` checks, and the necks that it finds.

use super::*;
use cell_rust_proto::ledare::{Placement, Rect as RectMessage};
use draw_state::apply::{STEPS, apply};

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

/// A cell that the program's writes write (`CellWriter`), held whole.
struct Program {
    geometry: Geometry,
    frozen: bool,
    tech: tech::Tech,
    module: circuit_rust_proto::ledare::Module,
    name: String,
}

impl Program {
    fn writer(&mut self) -> CellWriter<'_> {
        CellWriter {
            geometry: &mut self.geometry,
            frozen: self.frozen,
            tech: &self.tech,
            module: &self.module,
            name: &self.name,
        }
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
        self.cell.writer().replace_shapes(
            0,
            1,
            vec![given("poly", 50, "g"), given("diff", 60, "")],
        )?;
        self.cell.writer().move_instance(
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
            self.cell.writer().add_shape(shape)?;
        }
        Ok(())
    }
    fn pins(&mut self) -> Result<(), Refused> {
        self.step("pins")?;
        for (net, shape) in std::mem::take(&mut self.pins) {
            self.cell.writer().add_pin(&net, shape)?;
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

#[test]
fn a_neck_is_a_stretch_narrower_than_the_least_width() {
    // An m3 bar below from 0 to 1000 nm and one above from 900 to 1900,
    // which share 100, under gf180mcuD's M3.1 of 280 (as the Python
    // drawing's `necks` had it); a pad that ends at the line within a wider rectangle that
    // crosses it adds no stretch of its own.
    let below = Rect::new(0, -500, 1000, 0);
    let above = Rect::new(900, 0, 1900, 500);
    assert_eq!(necks(&[below, above], 0, 280), [(900, 1000)]);
    let crossing = Rect::new(0, -500, 1000, 500);
    let pad = Rect::new(100, -200, 200, 0);
    assert_eq!(necks(&[crossing, pad], 0, 280), []);
}

#[test]
fn a_stretch_across_every_coordinate_is_no_neck() {
    // A bar across the seam from the least x to the greatest: its length,
    // 2^64 - 1, is Python's, which wraps in no 64 bits (Sol's review of
    // Commit 5491a7f9a); a stretch's length past 64 bits is written whole.
    let wide = Rect::new(i64::MIN, -500, i64::MAX, 500);
    assert_eq!(necks(&[wide], 0, 280), []);
    assert_eq!(span(i64::MIN, i64::MAX), (1i128 << 64) - 1);
}

#[test]
fn the_stretches_shared_are_those_of_every_pair_that_overlaps() {
    // Bars below and above, apart along x, some shared whole, some in part,
    // some not at all: each stretch that a bar below and a bar above share,
    // in their order, as every pair of them gives it.
    let below: Vec<Rect> = (0..50)
        .map(|k| Rect::new(k * 600, -500, k * 600 + 300, 0))
        .collect();
    let above: Vec<Rect> = (0..50)
        .map(|k| {
            Rect::new(
                k * 600 + 100 * (k % 4),
                0,
                k * 600 + 100 * (k % 4) + 300,
                500,
            )
        })
        .collect();
    let rects: Vec<Rect> = below.iter().chain(&above).copied().collect();
    let mut expected: Vec<(i64, i64)> = Vec::new();
    for a in &below {
        for b in &above {
            let (x0, x1) = (a.x0.max(b.x0), a.x1.min(b.x1));
            if x0 < x1 && x1 - x0 < 280 {
                expected.push((x0, x1));
            }
        }
    }
    expected.sort_unstable();
    assert_eq!(necks(&rects, 0, 280), expected);
}

/// `met` of a meet of topp's pins on m3, a comparator's over an array's,
/// each from x = 200 to 300 nm, meeting at y = 1000, the meet the whole of
/// the diagram's text, "meet", of the block "fixture", on sky130A's rules,
/// whose m3 is at least 300 nm wide: the drawn cell's metal `shapes`, each
/// a bar on m3 from x to x and y to y, of its net (stick/expansion's
/// NeckTest's `_met`, moved here with the drawing step).
fn met_of(shapes: &[(i64, i64, i64, i64, &str)]) -> Result<(), Failure> {
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::{
        DescriptorProto, FileDescriptorProto, FileDescriptorSet,
    };
    use buffa_descriptor::reflect::DynamicMessage;
    use expansion_rust_proto::ledare::stick::Meeting;
    use placed_rust_proto::ledare::rows::Pin as RowPin;
    let bar = |&(x0, y0, x1, y1, net): &(i64, i64, i64, i64, &str)| Shape {
        layer: "m3".into(),
        net: net.into(),
        rect: RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let directory = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, Into::into);
    let path = directory.join("met_diagram.stk");
    std::fs::write(&path, "meet\n").expect("the diagram is written");
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("t.proto".into()),
            package: Some("t".into()),
            syntax: Some("proto3".into()),
            message_type: vec![DescriptorProto {
                name: Some("P".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .expect("the parameters' descriptors");
    let inputs = Inputs {
        source: draw_inputs::Source::Diagram(path.clone()),
        part: None,
        message: "t.P".into(),
        parameters: DynamicMessage::new_by_name(std::sync::Arc::new(pool), "t.P")
            .expect("the parameters' message"),
        tech: tech::Tech::new(descriptor("sky130A")).expect("it has layout rules"),
        package: Default::default(),
        bindings: None,
        children: child_cells::Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: Default::default(),
        statements: Default::default(),
    };
    let mut drawing = Drawing::default();
    drawing.cell.shapes = shapes.iter().map(bar).collect();
    let rows = Rows {
        pins: [
            ("c.inp", (200, 1000, 300, 1400, "topp")),
            ("a.top", (200, 600, 300, 1000, "topp")),
        ]
        .iter()
        .map(|(name, pin)| RowPin {
            name: (*name).into(),
            shape: bar(pin).into(),
            ..Default::default()
        })
        .collect(),
        ..Default::default()
    };
    let expanded = Expanded {
        meets: vec![Meeting {
            name: "meet(topp)".into(),
            net: "topp".into(),
            a: vec!["c.inp".into()],
            b: vec!["a.top".into()],
            start: 0,
            end: 4,
            ..Default::default()
        }],
        ..Default::default()
    };
    let said = Said {
        block: "fixture",
        name: "diagram.stk",
        path: path.as_os_str(),
        script: false,
    };
    met(&drawing, &inputs, &expanded, &said, &rows)
}

#[test]
fn met_reads_the_nets_merged_metal_across_the_seam() {
    // A route of topp 1.1 um wide across the seam, over the pins, and a
    // pad of it ending at the seam from below within the route, under one
    // starting there above, 100 nm of edge between them: the merged metal
    // crosses the seam 1.1 um wide, and the pads add no neck. Another
    // net's bar across the seam beside it is no metal of the meet's.
    assert_eq!(
        met_of(&[
            (-400, 500, 700, 1500, "topp"),
            (200, 800, 300, 1000, "topp"),
            (150, 1000, 350, 1100, "topp"),
            (900, 900, 1000, 1100, "x"),
        ]),
        Ok(())
    );
    // Two bars offset so that they share the pins' 100 nm, below from -700
    // and above to 1200: a neck under met3.1's 300 nm, which another net's
    // bar across the seam beside it, read as the meet's metal, would hide,
    // so that `met` hands `necks` the meet's net's metal alone.
    assert_eq!(
        met_of(&[
            (-700, 600, 300, 1000, "topp"),
            (200, 1000, 1200, 1400, "topp"),
            (300, 900, 600, 1100, "x"),
        ]),
        Err(Failure::Refused(
            "fixture: diagram.stk:1:1: meet(topp): its pins' metal joins in a neck in the \
             drawn cell: c.inp and a.top meet on m3 only from x = 200 to 300 nm at y = 1000 \
             nm, 100 nm, under its least width of 300 nm"
                .into()
        ))
    );
}

#[test]
fn metal_that_meets_across_a_seam_under_the_width_is_a_neck() {
    // NeckTest's own cases of `necks`: an m3 bar below the seam from 0 to
    // 1000 nm and one above it from 900 to 1900 share 100 nm, under
    // gf180mcuD's M3.1 of 280; sharing 280, or more over two bars below
    // that meet edge to edge, none.
    let bars = |rects: &[(i64, i64, i64, i64)]| -> Vec<Rect> {
        rects
            .iter()
            .map(|&(x0, y0, x1, y1)| Rect::new(x0, y0, x1, y1))
            .collect()
    };
    assert_eq!(
        necks(&bars(&[(0, 0, 1000, 400), (900, 400, 1900, 800)]), 400, 280),
        [(900, 1000)]
    );
    assert_eq!(
        necks(&bars(&[(0, 0, 1000, 400), (720, 400, 1720, 800)]), 400, 280),
        []
    );
    assert_eq!(
        necks(
            &bars(&[(0, 0, 200, 400), (200, 0, 500, 400), (0, 400, 500, 800)]),
            400,
            280
        ),
        []
    );
}

#[test]
fn a_subcells_block_is_drawn_at_its_own_path() {
    // The pin of a block that a subcell places stands at the block's own
    // path once the subcell is flattened; any other drawing's within the
    // instance's (`Layout._drawer`).
    let scopes = HashMap::from([("S".to_string(), vec!["X1".to_string()])]);
    assert_eq!(drawer(&scopes, "S", "X1/inv"), "X1/inv");
    assert_eq!(drawer(&scopes, "S", "X2"), "S/X2");
    assert_eq!(drawer(&scopes, "S", ""), "S");
    assert_eq!(drawer(&scopes, "B", "X1"), "B/X1");
}

#[test]
fn an_exclusion_is_written_as_python_writes_it() {
    assert_eq!(
        exclusion_words(&["R1".to_string(), "X2".to_string()], &[], "matched"),
        "exclude_fill(\"R1\", \"X2\", why='matched')"
    );
    assert_eq!(
        exclusion_words(&["X1".to_string()], &["cap".to_string()], "merged"),
        "exclude_fill(\"X1\", \"cap\", why='merged')"
    );
    assert_eq!(
        exclusion_words(&[], &["r0".to_string(), "r1".to_string()], "rows"),
        "exclude_fill(\"r0\", \"r1\", why='rows')"
    );
}

#[test]
fn exclude_fill_validates_passive_rows_and_refuses_duplicates() {
    use placement_rust_proto::ledare::rows::{
        CapacitorUnits, Declarations, DeclaredFrame, DeclaredRow, Value, declared_row, value,
    };
    let str_val = |s: &str| {
        buffa::MessageField::some(Value {
            value: Some(value::Value::Str(s.to_string())),
            ..Default::default()
        })
    };
    let unit_row = |name: &str| DeclaredRow {
        row: Some(declared_row::Row::CapacitorUnits(Box::new(
            CapacitorUnits {
                name: str_val(name),
                places: vec!["C0".into()],
                legs: str_val("down"),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![unit_row("r0"), unit_row("r1")],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut drawing = Drawing::default();
    drawing.rows.native = Some(draw_state::Native {
        rows: Object::Rows(Box::new(declarations)),
        placed: None,
    });
    let module = Module {
        name: "arr".into(),
        ..Default::default()
    };
    // Two statements naming different passive rows of one capacitor both pass.
    assert!(exclude_fill(&mut drawing, &module, &[], &["r0".into()], "top").is_ok());
    assert!(exclude_fill(&mut drawing, &module, &[], &["r1".into()], "bot").is_ok());
    assert_eq!(drawing.fill_exclusions.len(), 2);
    // Naming an already-excluded row in a second statement is refused naming both.
    let err = exclude_fill(&mut drawing, &module, &[], &["r0".into()], "again").unwrap_err();
    assert_eq!(
        err.said(),
        "arr: exclude_fill(\"r0\", why='again'): r0 is in exclude_fill(\"r0\", why='top')'s area \
         already"
    );
    // Naming an unknown row is refused.
    let err = exclude_fill(&mut drawing, &module, &[], &["missing".into()], "bad").unwrap_err();
    assert_eq!(
        err.said(),
        "arr: exclude_fill(\"missing\", why='bad'): missing is not a passive row of arr"
    );
    // Naming the same row twice in one statement is refused.
    let err = exclude_fill(
        &mut drawing,
        &module,
        &[],
        &["r0".into(), "r0".into()],
        "dup",
    )
    .unwrap_err();
    assert_eq!(
        err.said(),
        "arr: exclude_fill(\"r0\", \"r0\", why='dup'): names r0 twice"
    );
}

#[test]
fn a_contacts_instance_and_its_contact_are_found_as_a_search_finds_them() {
    // Rows whose names and instances hold dots, so that two placements'
    // prefixes begin one contact's name: the first in the rows' order is
    // its instance, as the Python drawing's `_placed` met them (Sol's re-check of
    // Commit 5491a7f9a); a contact of two rows' names the first row's.
    use placed_rust_proto::ledare::rows::Row;
    let contact = |name: &str, net: &str| Contact {
        name: name.to_string(),
        shape: buffa::MessageField::some(Shape {
            net: net.to_string(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![
            Row {
                name: "a".into(),
                contacts: vec![contact("a.b.c.x", "first")],
                ..Default::default()
            },
            Row {
                name: "a.b".into(),
                contacts: vec![contact("a.b.c.x", "second"), contact("a.b.d.y", "y")],
                rail: buffa::MessageField::some(contact("a.b.rail", "rail")),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let placed_row = |names: &[&str]| placement_rust_proto::ledare::rows::PlacedRow {
        placements: names
            .iter()
            .map(|n| Placement {
                name: n.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    let placed = Placed {
        placed_rows: vec![placed_row(&["b.c", "b"]), placed_row(&["c", "d"])],
        ..Default::default()
    };
    let placing = Placing::of(&rows, &placed);
    // Row a places b.c, then b: "a.b.c.x" begins with "a.b.c.", b.c's, the
    // first; "a.b.d.y" with "a.b.", b's, before row a.b's d.
    assert_eq!(placing.instance("a.b.c.x"), Some("b.c"));
    assert_eq!(placing.instance("a.b.d.y"), Some("b"));
    assert_eq!(placing.instance("z.q.r"), None);
    let net = |name: &str| {
        placing.contacts[name]
            .shape
            .as_option()
            .unwrap()
            .net
            .clone()
    };
    assert_eq!(net("a.b.c.x"), "first");
    assert_eq!(net("a.b.rail"), "rail");
    assert!(!placing.contacts.contains_key("missing"));
}

#[test]
fn a_fault_that_python_raised_of_its_class_keeps_its_class() {
    // A cell placed past the 64 bits of a coordinate, and the PDK's
    // rules' faults, each as the Python's `Layout` raised it: of its class
    // apart, which a drawer in a tool's process raises again, in the words
    // that the program prints (Sol's second re-check of commit d5eedcf6d).
    let class = |failure: &Failure| match failure {
        Failure::Raised(raised) => raised.class.clone(),
        other => panic!("of no class: {other:?}"),
    };
    let placed = overflow("b");
    assert_eq!(class(&placed), "OverflowError");
    assert_eq!(
        placed.said(),
        format!("b: OverflowError: {}", cell_tree::Overflow)
    );
    let gridless = tech_failure("b", tech::Error::NoGrid);
    assert_eq!(gridless.class, "");
    assert_eq!(class(&gridless.failure), "ZeroDivisionError");
    assert_eq!(
        gridless.failure.said(),
        "b: ZeroDivisionError: integer modulo by zero"
    );
}

#[test]
fn a_refusal_that_python_raised_of_another_class_than_layout_errors_keeps_it() {
    // The rules' TechError, a ValueError that the step says after its
    // banner, refused in its words, of its class, which the failure's
    // record holds (draw_failure.proto's `refusal_class`), so that a
    // caller gives it the kind that the Python's class gave it; and
    // `apply`'s refused write, a LayoutError, of none.
    let rules = tech_failure("b", tech::Error::Rules("no rule x".to_string()));
    assert_eq!(rules.failure, Failure::Refused("no rule x".to_string()));
    assert_eq!(rules.class, "TechError");
    let written = Refusal::from(Refused::Problem("m9 is no layer".to_string()));
    assert_eq!(
        written.failure,
        Failure::Refused("m9 is no layer".to_string())
    );
    assert_eq!(written.class, "");
}

#[test]
fn met_independently_requires_checked_offered_ends_to_share_min_width_even_with_extra_net_metal() {
    use buffa::{EnumValue, MessageField};
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::{
        DescriptorProto, FileDescriptorProto, FileDescriptorSet,
    };
    use buffa_descriptor::reflect::DynamicMessage;
    use circuit_rust_proto::ledare::port;
    use expansion_rust_proto::ledare::stick::Meeting;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::{Contact, Pin as RowPin, Row};

    let bar = |(x0, y0, x1, y1, net): (i64, i64, i64, i64, &str)| Shape {
        layer: "m3".into(),
        net: net.into(),
        rect: RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let directory = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, Into::into);
    let path = directory.join("checked_met_diagram.stk");
    std::fs::write(&path, "meet\n").expect("diagram written");
    let pool = DescriptorPool::new(FileDescriptorSet {
        file: vec![FileDescriptorProto {
            name: Some("t.proto".into()),
            package: Some("t".into()),
            syntax: Some("proto3".into()),
            message_type: vec![DescriptorProto {
                name: Some("P".into()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let inputs = Inputs {
        source: draw_inputs::Source::Diagram(path.clone()),
        part: None,
        message: "t.P".into(),
        parameters: DynamicMessage::new_by_name(std::sync::Arc::new(pool), "t.P").unwrap(),
        tech: tech::Tech::new(descriptor("sky130A")).expect("sky130A layout rules"),
        package: Default::default(),
        bindings: None,
        children: child_cells::Children::new(Vec::new()),
        subcells: Vec::new(),
        declarations: Default::default(),
        statements: Default::default(),
    };
    let mut drawing = Drawing::default();
    // Wide extra net metal on `topp` crosses the seam at y = 1000 spanning [-400, 700] (1100 nm!),
    // so the complete-net neck check alone would PASS!
    drawing.cell.shapes = vec![bar((-400, 500, 700, 1500, "topp"))];

    let run_checked_met =
        |up_des: (i64, i64, i64, i64), lo_des: (i64, i64, i64, i64), lo_side: port::Edge| {
            let up_contact = Contact {
                name: "c.inp".into(),
                device: "XC".into(),
                terminal: "inp".into(),
                shape: MessageField::some(bar((up_des.0, up_des.1, up_des.2, up_des.3, "topp"))),
                checked_site: true,
                site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                site_designated_rect: MessageField::some(RectMessage {
                    x0: up_des.0,
                    y0: up_des.1,
                    x1: up_des.2,
                    y1: up_des.3,
                    ..Default::default()
                }),
                site_mating_ends: vec![MatingEnd {
                    side: EnumValue::from(port::Edge::BOTTOM),
                    continuable: false,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let lo_contact = Contact {
                name: "a.top".into(),
                device: "XP".into(),
                terminal: "top".into(),
                shape: MessageField::some(bar((lo_des.0, lo_des.1, lo_des.2, lo_des.3, "topp"))),
                checked_site: true,
                site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                site_designated_rect: MessageField::some(RectMessage {
                    x0: lo_des.0,
                    y0: lo_des.1,
                    x1: lo_des.2,
                    y1: lo_des.3,
                    ..Default::default()
                }),
                site_mating_ends: vec![MatingEnd {
                    side: EnumValue::from(lo_side),
                    continuable: false,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let rows = Rows {
                rows: vec![
                    Row {
                        name: "comparator".into(),
                        contacts: vec![up_contact],
                        ..Default::default()
                    },
                    Row {
                        name: "arrays".into(),
                        contacts: vec![lo_contact],
                        ..Default::default()
                    },
                ],
                pins: vec![
                    RowPin {
                        name: "c.inp".into(),
                        shape: MessageField::some(bar((
                            up_des.0, up_des.1, up_des.2, up_des.3, "topp",
                        ))),
                        ..Default::default()
                    },
                    RowPin {
                        name: "a.top".into(),
                        shape: MessageField::some(bar((
                            lo_des.0, lo_des.1, lo_des.2, lo_des.3, "topp",
                        ))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let expanded = Expanded {
                meets: vec![Meeting {
                    name: "meet(topp)".into(),
                    net: "topp".into(),
                    a: vec!["c.inp".into()],
                    b: vec!["a.top".into()],
                    start: 0,
                    end: 4,
                    ..Default::default()
                }],
                ..Default::default()
            };
            let said = Said {
                block: "fixture",
                name: "diagram.stk",
                path: path.as_os_str(),
                script: false,
            };
            met(&drawing, &inputs, &expanded, &said, &rows)
        };

    // 1. Offered ends share 400 nm (>= sky130A m3 min_width 300 nm) -> PASSES!
    assert_eq!(
        run_checked_met(
            (100, 1000, 500, 1400),
            (100, 600, 500, 1000),
            port::Edge::TOP
        ),
        Ok(())
    );

    // 2. Offered ends share only 200 nm (< 300 nm) -> FAILS EVEN WITH the 1100 nm extra net metal!
    let err = run_checked_met(
        (100, 1000, 400, 1400),
        (200, 600, 500, 1000),
        port::Edge::TOP,
    )
    .expect_err("short offered-end overlap must fail even with wide extra net metal");
    let msg = err.said();
    assert!(
        msg.contains("XC.inp")
            && msg.contains("XP.top")
            && msg.contains("m3")
            && msg.contains("200 nm")
            && msg.contains("300 nm"),
        "expected detailed offered-end width refusal, got: {msg}"
    );

    // 3. Lower checked site missing its facing `TOP` offer -> FAILS!
    let err_side = run_checked_met(
        (100, 1000, 500, 1400),
        (100, 600, 500, 1000),
        port::Edge::BOTTOM,
    )
    .expect_err("missing facing top offer on lower checked site must fail");
    let msg_side = err_side.said();
    assert!(
        msg_side.contains("XP.top") && msg_side.contains("top"),
        "expected missing facing offer refusal, got: {msg_side}"
    );
}

#[test]
fn checked_site_contact_refuses_missing_empty_or_malformed_site_region() {
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let base_shape = Shape {
        layer: "m3".to_string(),
        net: "y".to_string(),
        rect: buffa::MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1: 400,
            y1: 1000,
            ..Default::default()
        }),
        ..Default::default()
    };

    // 1. Checked site with missing `site_region` is refused explicitly.
    let missing = placed_rust_proto::ledare::rows::Contact {
        name: "row.X1.y".to_string(),
        checked_site: true,
        shape: buffa::MessageField::some(base_shape.clone()),
        ..Default::default()
    };
    let Err(err) = contact_site_rects(&missing, &base_shape) else {
        panic!("checked site without site_region must fail");
    };
    assert!(
        err.failure
            .said()
            .contains("missing its canonical site_region"),
        "unexpected refusal: {}",
        err.failure.said()
    );

    // 2. Checked site with empty `site_region` is refused explicitly.
    let empty = placed_rust_proto::ledare::rows::Contact {
        name: "row.X1.y".to_string(),
        checked_site: true,
        shape: buffa::MessageField::some(base_shape.clone()),
        site_region: buffa::MessageField::some(CanonicalRegion::default()),
        ..Default::default()
    };
    let Err(err) = contact_site_rects(&empty, &base_shape) else {
        panic!("checked site with empty site_region must fail");
    };
    assert!(
        err.failure.said().contains("empty canonical site_region"),
        "unexpected refusal: {}",
        err.failure.said()
    );

    // 3. Checked site with malformed `site_region` (x1 <= x0) is refused explicitly.
    let malformed = placed_rust_proto::ledare::rows::Contact {
        name: "row.X1.y".to_string(),
        checked_site: true,
        shape: buffa::MessageField::some(base_shape.clone()),
        site_region: buffa::MessageField::some(CanonicalRegion {
            slabs: vec![RegionSlab {
                x0: 400,
                x1: 200,
                y_intervals: vec![YInterval {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };
    let Err(err) = contact_site_rects(&malformed, &base_shape) else {
        panic!("checked site with malformed site_region must fail");
    };
    assert!(
        err.failure
            .said()
            .contains("malformed canonical site_region"),
        "unexpected refusal: {}",
        err.failure.said()
    );

    // 4. Unchecked contact still falls back to `base_shape.rect`.
    let unchecked = placed_rust_proto::ledare::rows::Contact {
        name: "row.M1.d".to_string(),
        checked_site: false,
        shape: buffa::MessageField::some(base_shape.clone()),
        ..Default::default()
    };
    let rects = match contact_site_rects(&unchecked, &base_shape) {
        Ok(rects) => rects,
        Err(err) => panic!("unchecked contact must fall back: {}", err.failure.said()),
    };
    assert_eq!(rects, vec![Rect::new(0, 0, 400, 1000)]);
}
