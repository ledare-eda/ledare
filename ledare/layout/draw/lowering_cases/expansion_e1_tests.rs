// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for the expansion cases moved to Rust in MR E1
//! (`proposals/done/layout_in_rust.md`, step 17):
//!
//! - `strap_span_drawn_test.py`: strap and wire pins over three contacts under
//!   `Request.Completion::REVERSED` via `draw_lowering::lowered_from`, child
//!   pin geometry, `connectivity::narrow` and `connectivity::unspaced`, and
//!   Stick parents landing on them on `gf180mcuD` and `sky130A`;
//! - `cells_drawn_test.py`: grouped arrays (`fill_groups`) surviving
//!   `draw_lowering::place_again_of`, `snapshot_of`, and `applied::placed_again`;
//! - `meets_test.py`: `meets` surviving `draw_lowering::place_again_of`,
//!   `snapshot_of`, and `applied::placed_again`, and `line_ups` surviving
//!   `draw_lowering::place_again_of`, which no Python case had;
//! - `subcells_rows_test.py`: transparent subcell drawing, `place_again_of`
//!   widening (preserving `StatedGap.source` and `subcells`), and
//!   `draw_finishing::checked`.

use std::cell::RefCell;
use std::collections::BTreeSet;

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Geometry, Library, cell};
use draw_inputs::Failure;
use draw_rows::Object;
use expansion_e1_cases::{
    DAC_EXCLUDE_FILL, SpanKind, WorkDir, add_half_fill_marks, connectivity_problems, dac_fixture,
    place_and_draw_rows, run_span_case, run_stick_declarations, run_stick_expand, runfile,
    subcells_fixture, write_variant,
};
use geometry::Rect;
use placed_rust_proto::ledare::rows::{Gap, Rows, gap};
use placement_rust_proto::ledare::rows::pin_set::Half;
use placement_rust_proto::ledare::rows::{LineUp, PinSet};
use rows_cases::descriptor;

const UNGROUPED_DAC_REFUSAL: &str = "fixture: the rows that its stick diagram declares can't be \
    placed:\ndac: diagram.stk:16: meet(contact_set(comparator, net(\"topp\")), \
    contact_set(left(arrays), net(\"topp\"))): it moves the halves of mirrored row arrays 9800 nm \
    towards the axis each, 19600 nm nearer each other than the rules between their shapes allow";

const SUBCELL_STATED_GAP_REFUSAL: &str = "top: layout:53: place_rows gaps must be nonnegative \
    integer nanometres, or at_least them (auto, at_least(n)): the gap below \
    instances('first', name='f') is -1";

const SUBCELL_MISSING_REFUSAL: &str = "top: layout:47: instances('first', name='f'): first is no \
    instance of the schematic";

const SUBCELL_FINISH_REFUSAL: &str = "top:\n  port in, out, vdd, vss has no pin\n\nRows:\n\
    Native rows (top to bottom):\ninstances('first', name='f'): active y = 15.4 to 17.8 um\n\
    instances('X2 X3 X4', name='rest'): active y = 0 to 4.4 um\ngaps (nm): (11000,), stated as \
    (auto)";

fn top_geometry(lib: &Library) -> &Geometry {
    let top = lib
        .cells
        .iter()
        .find(|c| c.name == lib.top)
        .expect("top cell");
    match &top.body {
        Some(cell::Body::Geometry(g)) => g,
        _ => panic!("top cell has no geometry"),
    }
}

fn rect_of(r: Option<&cell_rust_proto::ledare::Rect>) -> Rect {
    let r = r.expect("rect set");
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn check_span_case(kind: SpanKind, child_widened: bool) {
    let results = run_span_case(kind);
    assert_eq!(results.len(), 2);
    for (pdk, inner, outer) in results {
        assert_eq!(
            inner.moved, child_widened,
            "{kind:?} child on {pdk}: unexpected widening state"
        );
        assert!(
            !outer.moved,
            "{kind:?} parent on {pdk}: expected parent not to widen"
        );
        // Under the reversed completion, a drawing that holds its rows sends
        // the lowering one request, its first, and one that widens them its
        // drawing's too.
        assert_eq!(
            inner.requests,
            if child_widened { 2 } else { 1 },
            "{kind:?} child on {pdk}: requests sent"
        );
        assert_eq!(outer.requests, 1, "{kind:?} parent on {pdk}: requests sent");
        assert!(
            !inner.drawn.shapes.is_empty(),
            "{kind:?} child on {pdk}: empty shapes"
        );
        assert!(
            !outer.drawn.shapes.is_empty(),
            "{kind:?} parent on {pdk}: empty shapes"
        );
        let inner_problems = connectivity_problems(&inner);
        assert_eq!(
            inner_problems,
            Vec::<String>::new(),
            "{kind:?} child on {pdk}: connectivity problems"
        );
        // One pin of the net, as a Python parent's `Instance.pin` takes it:
        // one rectangle on the run's layer, from the first of the set's vias
        // to the last, within the run as drawn.
        let child_geom = top_geometry(&inner.library);
        let matching_pins: Vec<_> = child_geom
            .pins
            .iter()
            .filter(|p| p.net == kind.net())
            .collect();
        assert_eq!(
            matching_pins.len(),
            1,
            "{kind:?} child on {pdk}: expected 1 pin on {}, got {}",
            kind.net(),
            matching_pins.len()
        );
        let pin = matching_pins[0];
        assert_eq!(pin.layer, kind.layer());
        let pin_rect = rect_of(pin.rect.as_option());
        let vias: Vec<i64> = inner
            .drawn
            .points
            .iter()
            .filter(|p| p.name.starts_with(kind.run_prefix()) && p.name.ends_with(".via"))
            .map(|p| p.x)
            .collect();
        assert_eq!(vias.len(), 3, "{kind:?} child on {pdk}: vias = {vias:?}");
        let min_via = *vias.iter().min().expect("min via");
        let max_via = *vias.iter().max().expect("max via");
        assert!(
            pin_rect.x0 <= min_via,
            "{kind:?} child on {pdk}: pin.x0 ({}) > min_via ({min_via})",
            pin_rect.x0
        );
        assert!(
            pin_rect.x1 >= max_via,
            "{kind:?} child on {pdk}: pin.x1 ({}) < max_via ({max_via})",
            pin_rect.x1
        );
        let runs: Vec<Rect> = inner
            .drawn
            .shapes
            .iter()
            .filter_map(|owned| {
                let shape = owned.shape.as_option()?;
                (owned.owner.starts_with(kind.run_prefix()) && shape.layer == kind.layer())
                    .then(|| rect_of(shape.rect.as_option()))
            })
            .collect();
        assert!(
            runs.iter().any(|r| r.contains(&pin_rect)),
            "{kind:?} child on {pdk}: no run rect in {runs:?} contains {pin_rect}"
        );
        if let Some(across) = kind.across() {
            assert_eq!(
                pin_rect.y1 - pin_rect.y0,
                across,
                "{kind:?} child on {pdk}: pin height"
            );
        }
        // A Stick parent lands on it and finishes: its strap joins the child's
        // pin, as `finish` holds each net to one piece.
        let outer_problems = connectivity_problems(&outer);
        assert_eq!(
            outer_problems,
            Vec::<String>::new(),
            "{kind:?} parent on {pdk}: connectivity problems"
        );
        let parent_geom = top_geometry(&outer.library);
        let parent_ports: BTreeSet<&str> =
            parent_geom.pins.iter().map(|p| p.net.as_str()).collect();
        let expected_ports: BTreeSet<&str> = kind.ports().iter().copied().collect();
        assert_eq!(
            parent_ports, expected_ports,
            "{kind:?} parent on {pdk}: pins"
        );
    }
}

#[test]
fn a_straps_pin_over_three_contacts_is_one_pin_for_its_parents() {
    check_span_case(SpanKind::Strap, false);
}

#[test]
fn a_wires_pin_over_three_contacts_is_one_pin_for_its_parents() {
    check_span_case(SpanKind::Wire, true);
}

#[test]
fn grouped_arrays_are_placed_again_alike() {
    // From `cells_drawn_test.py::test_its_grouped_arrays_are_placed_again_alike`:
    // arrays with `exclude_fill` and `pmndmy`/`ndmy` shapes are grouped in
    // `Declarations.fill_groups` and placed again alike through
    // `draw_lowering::place_again_of`, `snapshot_of`, and `applied::placed_again`.
    let pdk = "gf180mcuD";
    let desc = descriptor(pdk);
    let (package, mut libs) = dac_fixture(pdk, true);
    add_half_fill_marks(&mut libs);

    let work = WorkDir::new("cells_drawn");
    let diagram_path = work.0.join("diagram.stk");
    std::fs::write(&diagram_path, DAC_EXCLUDE_FILL).expect("write DAC diagram");
    let variant_flag = write_variant(&work.0, "fixture", pdk, &desc, &package, false);
    let decl_path = work.0.join("declarations.binpb");
    let stmt_path = work.0.join("statements.binpb");
    let (declared, statements) = run_stick_declarations(
        &diagram_path,
        &variant_flag,
        &decl_path,
        &stmt_path,
        None,
        None,
    );
    let fill_groups: Vec<Vec<&str>> = declared
        .fill_groups
        .iter()
        .map(|g| g.instances.iter().map(String::as_str).collect())
        .collect();
    assert_eq!(fill_groups, vec![vec!["XP", "XN"]]);

    let children: Vec<(String, Vec<u8>)> = libs
        .iter()
        .map(|l| (format!("//test:{}", l.top), l.encode_to_vec()))
        .collect();
    let (mut drawing, inputs, rows_bytes) = place_and_draw_rows(
        &work.0,
        "fixture",
        pdk,
        &diagram_path,
        &decl_path,
        &stmt_path,
        &children,
        None,
    );
    let rows_path = work.0.join("rows.binpb");
    let expanded = run_stick_expand(
        &diagram_path,
        &variant_flag,
        &rows_path,
        &work.0.join("expanded.binpb"),
    );
    let exclusions: Vec<(Vec<&str>, &str)> = expanded
        .fill_exclusions
        .iter()
        .map(|f| {
            (
                f.members.iter().map(String::as_str).collect(),
                f.why.as_str(),
            )
        })
        .collect();
    assert_eq!(
        exclusions,
        vec![(vec!["XP", "XN"], "the arrays keep the fill out")]
    );

    let placed = draw_lowering::placed_of(&drawing).expect("placed_of");
    assert_eq!(
        placed.rows.as_option().expect("rows").encode_to_vec(),
        rows_bytes
    );

    // Placed again alike through `place_again_of`, `snapshot_of`, and
    // `applied::placed_again`.
    let again = draw_lowering::place_again_of(&drawing, &inputs, &placed, &[0], &[])
        .unwrap_or_else(|f| panic!("place_again_of failed: {}", f.said()));
    assert_eq!(
        again.rows.as_option().expect("again rows").encode_to_vec(),
        rows_bytes
    );
    let snapshot = draw_lowering::snapshot_of(&drawing, &inputs, &again, &placed)
        .unwrap_or_else(|f| panic!("snapshot_of failed: {}", f.said()));
    assert_eq!(
        snapshot
            .placed
            .expect("snapshot placed")
            .rows
            .as_option()
            .expect("snapshot rows")
            .encode_to_vec(),
        rows_bytes
    );
    let top_mod = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("dac module")
        .clone();
    draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, &top_mod, again)
        .unwrap_or_else(|f| panic!("applied::placed_again failed: {}", f.said()));
    let after = draw_lowering::placed_of(&drawing).expect("placed_of after");
    assert_eq!(
        after.rows.as_option().expect("after rows").encode_to_vec(),
        rows_bytes
    );

    // Without the fill group, the arrays' NDMY keeps its space and the meets
    // can't place them: the rows' own refusal, in the exact placement
    // refusal's words (`Unplaced::said`).
    let mut ungrouped = declared;
    ungrouped.fill_groups.clear();
    let refused = rows_placing::placement(
        &rows_placing::Inputs {
            block: "fixture",
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &ungrouped,
            statements: &statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: libs,
            modules: true,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .expect_err("ungrouped arrays with NDMY must be refused");
    let rows_placing::Failed::Unplaced(found) = refused else {
        panic!("expected the rows' own refusal, Unplaced, got {refused:?}");
    };
    assert_eq!(found.said(), UNGROUPED_DAC_REFUSAL);
}

#[test]
fn rows_placed_again_keep_their_meets() {
    // From `meets_test.py::test_the_rows_placed_again_keep_their_meets`:
    // `testdata/meets.stk`'s meets survive `draw_lowering::place_again_of`,
    // `snapshot_of`, and `applied::placed_again` with byte-identical `Rows`.
    let pdk = "sky130A";
    let desc = descriptor(pdk);
    let (package, libs) = dac_fixture(pdk, false);
    let diagram_path = runfile("MEETS_DIAGRAM");

    let work = WorkDir::new("meets");
    let variant_flag = write_variant(&work.0, "fixture", pdk, &desc, &package, false);
    let decl_path = work.0.join("declarations.binpb");
    let stmt_path = work.0.join("statements.binpb");
    let (declared, statements) = run_stick_declarations(
        &diagram_path,
        &variant_flag,
        &decl_path,
        &stmt_path,
        None,
        None,
    );
    let meets: Vec<_> = declared
        .meets
        .iter()
        .map(|m| {
            let a = m.a.as_option().expect("meet a");
            let b = m.b.as_option().expect("meet b");
            (
                a.row.as_str(),
                a.half.as_known(),
                b.row.as_str(),
                b.half.as_known(),
                a.net.as_str(),
                m.source.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        meets,
        vec![
            (
                "comparator",
                Some(Half::WHOLE),
                "arrays",
                Some(Half::LEFT),
                "topp",
                Some("meets.stk:39"),
            ),
            (
                "comparator",
                Some(Half::WHOLE),
                "arrays",
                Some(Half::RIGHT),
                "topn",
                Some("meets.stk:40"),
            ),
        ]
    );

    let children: Vec<(String, Vec<u8>)> = libs
        .iter()
        .map(|l| (format!("//test:{}", l.top), l.encode_to_vec()))
        .collect();
    let (mut drawing, inputs, rows_bytes) = place_and_draw_rows(
        &work.0,
        "dac",
        pdk,
        &diagram_path,
        &decl_path,
        &stmt_path,
        &children,
        None,
    );
    let rows_path = work.0.join("rows.binpb");
    let expanded = run_stick_expand(
        &diagram_path,
        &variant_flag,
        &rows_path,
        &work.0.join("expanded.binpb"),
    );
    let expanded_meets: Vec<(&str, Vec<&str>, Vec<&str>, &str)> = expanded
        .meets
        .iter()
        .map(|m| {
            (
                m.net.as_str(),
                m.a.iter().map(String::as_str).collect(),
                m.b.iter().map(String::as_str).collect(),
                m.name.as_str(),
            )
        })
        .collect();
    assert_eq!(
        expanded_meets,
        vec![
            (
                "topp",
                vec!["comparator.XC.inp"],
                vec!["arrays.XP.top"],
                r#"meet(contact_set(comparator, net("topp")), contact_set(left(arrays), net("topp")))"#,
            ),
            (
                "topn",
                vec!["comparator.XC.inn"],
                vec!["arrays.XN.top"],
                r#"meet(contact_set(comparator, net("topn")), contact_set(right(arrays), net("topn")))"#,
            ),
        ]
    );

    let placed = draw_lowering::placed_of(&drawing).expect("placed_of");
    assert_eq!(
        placed.rows.as_option().expect("rows").encode_to_vec(),
        rows_bytes
    );
    let again = draw_lowering::place_again_of(&drawing, &inputs, &placed, &[0], &[])
        .unwrap_or_else(|f| panic!("place_again_of failed: {}", f.said()));
    assert_eq!(
        again.rows.as_option().expect("again rows").encode_to_vec(),
        rows_bytes
    );
    let snapshot = draw_lowering::snapshot_of(&drawing, &inputs, &again, &placed)
        .unwrap_or_else(|f| panic!("snapshot_of failed: {}", f.said()));
    assert_eq!(
        snapshot
            .placed
            .expect("snapshot placed")
            .rows
            .as_option()
            .expect("snapshot rows")
            .encode_to_vec(),
        rows_bytes
    );
    let top_mod = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("dac module")
        .clone();
    draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, &top_mod, again)
        .unwrap_or_else(|f| panic!("applied::placed_again failed: {}", f.said()));
    let after = draw_lowering::placed_of(&drawing).expect("placed_of after");
    assert_eq!(
        after.rows.as_option().expect("after rows").encode_to_vec(),
        rows_bytes
    );

    // Without the meets, placement puts the rows differently.
    let mut without = declared;
    without.meets.clear();
    let other = rows_placing::placement(
        &rows_placing::Inputs {
            block: "dac",
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &without,
            statements: &statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: libs,
            modules: true,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .expect("placement without meets succeeds");
    assert_ne!(
        other
            .placed
            .rows
            .as_option()
            .expect("other rows")
            .encode_to_vec(),
        rows_bytes
    );
}

/// The DAC's diagram of `testdata/meets.stk` without its meets and its
/// pinned gap: its comparator over its arrays, which no statement places
/// across.
const DAC_UNMET: &str = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(comparator, arrays),
                right_end(comparator, arrays),
            ],
            rows = [
                comparator := cell(part("XC")),
                arrays := cells("XP | XN", mirrored = [part("XP")]),
            ],
        ),
    ],
)
"#;

/// Twice the middle across of the contact `name` of `rows`.
fn twice_middle(rows: &Rows, name: &str) -> i64 {
    let contact = (rows.rows.iter())
        .flat_map(|r| &r.contacts)
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no contact {name}"));
    let rect = (contact.shape.as_option())
        .and_then(|s| s.rect.as_option())
        .expect("its rect");
    rect.x0 + rect.x1
}

#[test]
fn rows_placed_again_keep_their_line_ups() {
    // The DAC's arrays lined up under its comparator's inputs, the line-ups
    // that its meets would be (proposals/done/line_up.md), written here
    // into the diagram's declarations as `line_up` writes them: they
    // reach the placement through the drawing program's reading
    // (rows/from_message.rs, `declared`), and the lowering's placing again
    // at a wider gap keeps them (draw/lowering.rs, `place_again`), where a
    // copy of the declarations that dropped them would stand the arrays
    // back where the rules put them.
    let pdk = "sky130A";
    let desc = descriptor(pdk);
    let (package, libs) = dac_fixture(pdk, false);
    let work = WorkDir::new("line_ups");
    let diagram_path = work.0.join("diagram.stk");
    std::fs::write(&diagram_path, DAC_UNMET).expect("write DAC diagram");
    let variant_flag = write_variant(&work.0, "fixture", pdk, &desc, &package, false);
    let decl_path = work.0.join("declarations.binpb");
    let stmt_path = work.0.join("statements.binpb");
    let (mut declared, statements) = run_stick_declarations(
        &diagram_path,
        &variant_flag,
        &decl_path,
        &stmt_path,
        None,
        None,
    );
    assert!(declared.meets.is_empty() && declared.line_ups.is_empty());
    let set = |row: &str, half: Half, net: &str| PinSet {
        row: row.to_string(),
        half: half.into(),
        net: net.to_string(),
        ..Default::default()
    };
    for (net, half, line) in [("topp", Half::LEFT, 19), ("topn", Half::RIGHT, 20)] {
        declared.line_ups.push(LineUp {
            a: MessageField::some(set("comparator", Half::WHOLE, net)),
            b: MessageField::some(set("arrays", half, net)),
            source: Some(format!("diagram.stk:{line}")),
            ..Default::default()
        });
    }
    std::fs::write(&decl_path, declared.encode_to_vec()).expect("write declarations");

    let children: Vec<(String, Vec<u8>)> = libs
        .iter()
        .map(|l| (format!("//test:{}", l.top), l.encode_to_vec()))
        .collect();
    let (drawing, inputs, rows_bytes) = place_and_draw_rows(
        &work.0,
        "dac",
        pdk,
        &diagram_path,
        &decl_path,
        &stmt_path,
        &children,
        None,
    );
    let lined_up = |rows: &Rows| {
        assert_eq!(
            twice_middle(rows, "arrays.XP.top"),
            twice_middle(rows, "comparator.XC.inp")
        );
        assert_eq!(
            twice_middle(rows, "arrays.XN.top"),
            twice_middle(rows, "comparator.XC.inn")
        );
    };
    let placed = draw_lowering::placed_of(&drawing).expect("placed_of");
    let rows = placed.rows.as_option().expect("rows");
    assert_eq!(rows.encode_to_vec(), rows_bytes);
    lined_up(rows);

    // Placed again 5 um apart, a gap that a lowering may find, the arrays
    // further down and still under the comparator's inputs.
    let again = draw_lowering::place_again_of(&drawing, &inputs, &placed, &[5_000], &[])
        .unwrap_or_else(|f| panic!("place_again_of failed: {}", f.said()));
    let moved = again.rows.as_option().expect("again rows");
    let offset = |rows: &Rows, name: &str| {
        (rows.rows.iter())
            .find(|r| r.name == name)
            .map(|r| r.offset)
            .unwrap_or_else(|| panic!("no row {name}"))
    };
    assert_ne!(
        offset(moved, "comparator") - offset(moved, "arrays"),
        offset(rows, "comparator") - offset(rows, "arrays")
    );
    lined_up(moved);

    // Without the line-ups, the rules place the arrays elsewhere across.
    declared.line_ups.clear();
    let other = rows_placing::placement(
        &rows_placing::Inputs {
            block: "dac",
            parameters: &inputs.parameters,
            package: &inputs.package,
            tech: &inputs.tech,
            declarations: &declared,
            statements: &statements,
            part: None,
            form: rows_placing::Form::Diagram,
        },
        rows_placing::Carried {
            cells: libs,
            modules: true,
            subcells: Vec::new(),
            ..Default::default()
        },
    )
    .expect("placement without line-ups succeeds");
    let unlined = other.placed.rows.as_option().expect("other rows");
    assert_ne!(
        twice_middle(unlined, "arrays.XP.top"),
        twice_middle(unlined, "comparator.XC.inp")
    );
}

#[test]
fn subcell_is_drawn_as_its_cell_and_placed_again() {
    // From `subcells_rows_test.py::test_the_subcell_is_drawn_as_its_cell_and_placed_again`:
    // the subcell `first` is drawn transparently (`X1/n` and `{in, mid, vdd, vss}`,
    // no `first/`), moves +1000 nm in y across `place_again_of([10_000])` and
    // `place_again_of([11_000])` while `X2` stays at y = 0, preserves
    // `StatedGap.source` (`layout:53`) and `subcells` on `place_again_of`, and
    // `draw_finishing::checked` refuses only the unpinned block ports.
    let pdk = "sky130A";
    let desc = descriptor(pdk);
    let (package, libs, first_lib) = subcells_fixture();
    let diagram_path = runfile("SUBCELLS_DIAGRAM");

    let work = WorkDir::new("subcells");
    let variant_flag = write_variant(&work.0, "fixture", pdk, &desc, &package, false);
    let subcells_dir = work.0.join("subcells");
    let source_dir = work.0.join("source");
    let decl_path = work.0.join("declarations.binpb");
    let stmt_path = work.0.join("statements.binpb");
    let (declared, _statements) = run_stick_declarations(
        &diagram_path,
        &variant_flag,
        &decl_path,
        &stmt_path,
        Some(&subcells_dir),
        Some(&source_dir),
    );
    let stated_sources: Vec<&str> = declared.frames[0]
        .gaps
        .iter()
        .map(|g| g.source.as_str())
        .collect();
    assert_eq!(stated_sources, vec!["layout:53"]);

    let drawn_dir = work.0.join("drawn");
    std::fs::create_dir_all(drawn_dir.join("first")).expect("drawn/first dir");
    std::fs::write(
        drawn_dir.join("first/cells.binpb"),
        first_lib.encode_to_vec(),
    )
    .expect("write drawn/first/cells.binpb");
    let children: Vec<(String, Vec<u8>)> = libs
        .iter()
        .map(|l| (format!("//test:{}", l.top), l.encode_to_vec()))
        .collect();
    let (mut drawing, mut inputs, _rows_bytes) = place_and_draw_rows(
        &work.0,
        "top",
        pdk,
        &diagram_path,
        &decl_path,
        &stmt_path,
        &children,
        Some((&subcells_dir, &drawn_dir)),
    );

    // The subcell is placed as an instance of `top/first`, transparent.
    let first_inst = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "first")
        .expect("first placement");
    assert_eq!(first_inst.cell, "top/first");
    let initial_y = first_inst.y;
    let row_cells: Vec<_> = drawing
        .rows
        .row_cells
        .iter()
        .filter_map(|o| match o {
            Object::RowCell(c) if c.name == "first" => Some(c),
            _ => None,
        })
        .collect();
    assert_eq!(row_cells.len(), 1);
    let nets: BTreeSet<&str> = row_cells[0].shapes.iter().map(|s| s.net.as_str()).collect();
    assert!(nets.contains("X1/n"), "expected X1/n in {nets:?}");
    for expected in ["in", "mid", "vdd", "vss"] {
        assert!(nets.contains(expected), "expected {expected} in {nets:?}");
    }
    assert!(
        !nets.iter().any(|n| n.starts_with("first/")),
        "unexpected first/ net in {nets:?}"
    );
    assert_eq!(
        drawing.rows.gap_sources.0,
        vec![vec!["layout:53".to_string()]]
    );

    let top_mod = inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == inputs.package.top)
        .expect("top module")
        .clone();

    // Record every `PlaceRequest` sent by `place_again_of` through `Drawing.again`.
    drawing.again = Some(RefCell::default());

    // Place again at 10_000 nm then 11_000 nm: `first` moves +1000 nm in y,
    // while `X2` stays at y = 0.
    let initial = draw_lowering::placed_of(&drawing).expect("initial placed_of");
    let at_10k = draw_lowering::place_again_of(&drawing, &inputs, &initial, &[10_000], &[])
        .unwrap_or_else(|f| panic!("place_again [10_000] failed: {}", f.said()));
    draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, &top_mod, at_10k.clone())
        .unwrap_or_else(|f| panic!("applied::placed_again [10_000] failed: {}", f.said()));
    let near = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "first")
        .expect("first after 10_000")
        .clone();
    let at_11k = draw_lowering::place_again_of(&drawing, &inputs, &at_10k, &[11_000], &[])
        .unwrap_or_else(|f| panic!("place_again [11_000] failed: {}", f.said()));
    draw_lowering::applied::placed_again(&mut drawing, &inputs.tech, &top_mod, at_11k.clone())
        .unwrap_or_else(|f| panic!("applied::placed_again [11_000] failed: {}", f.said()));
    let far = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "first")
        .expect("first after 11_000")
        .clone();
    let x2 = drawing
        .cell
        .placements
        .iter()
        .find(|p| p.name == "X2")
        .expect("X2 placement")
        .clone();
    assert!(
        near.y > initial_y,
        "expected widened gap to raise first: near.y={} <= initial_y={initial_y}",
        near.y
    );
    assert_eq!((far.x, far.y), (near.x, near.y + 1000));
    assert_eq!(x2.y, 0);

    // Inspect the two `PlaceRequest`s captured in `drawing.again`: count,
    // `StatedGap.source`, `again.at` gaps, and `subcells` (part and library).
    let assert_request = |request: &placement_rust_proto::ledare::rows::PlaceRequest,
                          expected_gap: i64,
                          expected_subcell: Option<&Library>| {
        let declared = request
            .declarations
            .as_option()
            .expect("request declarations");
        let sources: Vec<&str> = declared.frames[0]
            .gaps
            .iter()
            .map(|g| g.source.as_str())
            .collect();
        assert_eq!(sources, vec!["layout:53"]);
        let again = request.again.as_option().expect("request again");
        let at = again.at.as_option().expect("request again.at");
        assert_eq!(at.frames.len(), 1);
        assert_eq!(at.frames[0].nm, vec![expected_gap]);
        match expected_subcell {
            Some(expected_lib) => {
                assert_eq!(request.subcells.len(), 1);
                let subcell = &request.subcells[0];
                let part = subcell.part.as_option().expect("subcell part");
                assert_eq!(part.name, "first");
                assert_eq!(part.instances, vec!["X1"]);
                assert_eq!(part.ports, vec!["in", "mid", "vdd", "vss"]);
                assert_eq!(
                    subcell.cells.as_option().expect("subcell cells"),
                    expected_lib
                );
            }
            None => {
                assert!(request.subcells.is_empty());
            }
        }
    };
    {
        let requests = drawing.again.as_ref().expect("again recorded").borrow();
        assert_eq!(requests.len(), 2);
        for (request, expected_gap) in requests.iter().zip([10_000_i64, 11_000_i64]) {
            assert_request(request, expected_gap, Some(&first_lib));
        }
    }

    // `place_again_of` carries `StatedGap.source` (`layout:53`) into the
    // request so a negative stated gap is refused at `layout:53`.
    let mut bad_stated = at_11k.clone();
    bad_stated.rows.as_option_mut().expect("rows").stated = vec![Gap {
        gap: Some(gap::Gap::Nm(-1)),
        ..Default::default()
    }];
    let gap_refusal = draw_lowering::place_again_of(&drawing, &inputs, &bad_stated, &[10_000], &[])
        .expect_err("negative stated gap must be refused at its statement");
    let Failure::Refused(words) = gap_refusal else {
        panic!("expected Failure::Refused, got {gap_refusal:?}");
    };
    assert_eq!(words, SUBCELL_STATED_GAP_REFUSAL);

    // `place_again_of` carries `subcells`: dropping them causes placement to
    // refuse `first` as unknown.
    let saved_subcells = std::mem::take(&mut drawing.rows.subcells);
    let subcell_refusal = draw_lowering::place_again_of(&drawing, &inputs, &at_11k, &[11_000], &[])
        .expect_err("place_again_of without subcells must be refused");
    let Failure::Refused(words) = subcell_refusal else {
        panic!("expected Failure::Refused, got {subcell_refusal:?}");
    };
    assert_eq!(words, SUBCELL_MISSING_REFUSAL);
    drawing.rows.subcells = saved_subcells;

    // Both refused calls were also recorded in `drawing.again` before placement
    // rejected them: the negative-gap probe carried `layout:53`, `again.at =
    // [10_000]`, and `first`'s full subcell; the missing-subcell probe carried
    // `layout:53`, `again.at = [11_000]`, and empty `subcells`.
    {
        let requests = drawing.again.as_ref().expect("again recorded").borrow();
        assert_eq!(requests.len(), 4);
        assert_request(&requests[2], 10_000, Some(&first_lib));
        assert_request(&requests[3], 11_000, None);
    }

    // `draw_finishing::checked` holds the subcell through all checks and
    // refuses only the unpinned block ports, with the exact whole refusal.
    let (checked, failure) = draw_finishing::checked(&mut drawing, &mut inputs);
    assert!(failure.is_none(), "unexpected finish failure: {failure:?}");
    assert_eq!(checked.terminal, "refuse");
    assert_eq!(checked.refusal.as_deref(), Some(SUBCELL_FINISH_REFUSAL));
}
