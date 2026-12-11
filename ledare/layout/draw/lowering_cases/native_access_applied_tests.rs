// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the drawing makes of native_access_test.py's `NativeAccessTest`'s
//! drawings and failures (native_access_cases, of layouts of no rows of the
//! bend's block), where the Python measured the layout that it applied
//! them to or read the words that it raised: the collector's drawing,
//! applied to a layout of no rows, its shapes drawn before the routing
//! first (rows_cases' `bare`), keeps those shapes before what it adds, in
//! their order, at both floor heights; the blocked collector's refusal,
//! handed to the drawing's own application (rows_cases'
//! `Placed::apply_refused`), leaves the cell as it was; and
//! each proof's lack said in the drawing's own words (failure_words'
//! `text`), whole; and a collector of two pins wider than the escapes'
//! ends, another net's metal beside one, applied, finished and checked by
//! the repository's DRC.

use failure_words::text;
use graph_rust_proto::ledare::routing::access_bound;
use lowering_cases::no_rows::segment_block;
use lowering_cases::{failure, first, result_of};
use lowering_rust_proto::ledare::lowering;
use native_access_cases::{collectors, narrow_notches, notches, wide_collectors};
use rows_cases::{Placed, bare};

/// A layout of no rows of the bend's block on `pdk`, the shapes that
/// `request` was of drawn into it first, in their order, as the test drew
/// them; and what the lowering gave of `request`.
fn drawn_for(pdk: &str, request: &lowering::Request) -> (Placed, lowering::Result) {
    let mut placed = bare(segment_block(pdk, "bend"), pdk);
    placed.draw_all(request);
    (placed, result_of(&first(request.clone())))
}

#[test]
fn a_collectors_drawing_keeps_the_shapes_drawn_before_it_in_their_order() {
    for case in collectors() {
        let pdk = case.pdk;
        // The floor at offset 0, and 500 nm lower.
        for request in [&case.actual, &case.lowered] {
            let (mut placed, result) = drawn_for(pdk, request);
            let before = placed.drawing.cell.shapes.clone();
            placed.apply(&result);
            let after = &placed.drawing.cell.shapes;
            assert!(after.len() > before.len(), "{pdk}: something drawn");
            assert_eq!(after[..before.len()], before[..], "{pdk}");
        }
    }
}

#[test]
fn a_blocked_collectors_refusal_leaves_the_cell_as_it_was() {
    for case in collectors() {
        let (mut placed, result) = drawn_for(case.pdk, &case.blocked);
        placed.apply_refused(&result);
    }
}

/// What the words of a lack that an order would keep apart ask, after
/// what the proof lacks.
const AFTER: &str = "add a spatial order between the relevant segments, junctions or placed \
                     objects that keeps them apart, or change the explicit path. No detour was \
                     chosen.";

/// The words of the failure that `request` gives, as the drawing says
/// them.
fn said(request: &lowering::Request) -> String {
    text(&failure(&result_of(&first(request.clone()))))
}

#[test]
fn a_notch_too_narrow_to_fill_is_said_in_whole_words() {
    let found: Vec<(&str, String)> = notches()
        .into_iter()
        .filter(|notch| notch.strap.x0 != -1000)
        .map(|notch| (notch.pdk, said(&notch.request)))
        .collect();
    let words = |gap: &str, space: &str, across: &str, least: &str| {
        format!(
            "escape (m1, link) and existing geometry (m1, link), which the proof takes as one \
             conductor, face each other {gap} um apart, under m1's space of {space} um, and \
             nothing fills the gap between them: their common extent across it, {across} um, is \
             under m1's least width, {least} um, which a fill would be; {AFTER} (1 more pair \
             lacks one too)"
        )
    };
    assert_eq!(
        found,
        vec![
            ("gf180mcuD", words("0.08", "0.23", "0.21", "0.23")),
            ("sky130A", words("0.095", "0.14", "0.075", "0.14")),
        ]
    );
}

#[test]
fn a_narrow_notch_beside_a_landing_is_said_in_whole_words() {
    let found: Vec<String> = narrow_notches()
        .into_iter()
        .filter(|notch| notch.across < notch.width)
        .map(|notch| said(&notch.request))
        .collect();
    assert_eq!(
        found,
        vec![format!(
            "landing (m1, link) and existing geometry (m1, link), which the proof takes as one \
             conductor, face each other 0.225 um apart, under m1's space of 0.23 um, and nothing \
             fills the gap between them: their common extent across it, 0.225 um, is under m1's \
             least width, 0.23 um, which a fill would be; {AFTER}"
        )]
    );
}

#[test]
fn a_wide_windows_collector_draws_clear_of_the_metal_beside_it() {
    // Two pins 1.2 um wide collected on m2, another net's metal right of a's
    // by m1's space, in its lane (native_access_cases' `wide_collectors`):
    // a's landing bounded left of that metal, b's free in its window, the
    // drawing applied, its connectivity and notches checked, and its cell clean
    // by the repository's DRC on each PDK.
    for case in wide_collectors() {
        let pdk = case.pdk;
        let (mut placed, result) = drawn_for(pdk, &case.request);
        let drawn = lowering_cases::drawn(&result);
        let left: Vec<_> = drawn
            .access_bounds
            .iter()
            .filter(|b| b.side.as_known() == Some(access_bound::Side::LEFT))
            .collect();
        assert_eq!(left.len(), 1, "{pdk}: {:?}", drawn.access_bounds);
        assert_eq!(left[0].access, "collector.access0", "{pdk}");
        assert_eq!(left[0].obstacle.net, "b0", "{pdk}");
        // a's landing slides right, towards b, out of its window's middle,
        // as far as the metal beside it leaves its m1 pad clear.
        let (x, _) = rows_cases::points(drawn)["collector.via0"];
        assert!(x > 0, "{pdk}: a's landing at {x}");
        let pad = rows_cases::owned(drawn, "collector.via0")
            .into_iter()
            .filter(|s| s.layer == "m1")
            .map(rows_cases::rect_of)
            .reduce(|a, b| a.union(&b))
            .expect("a's landing's m1 pad");
        let space = placed.inputs.tech.space("m1", None).expect("m1's space");
        assert!(
            pad.x1 + space <= case.obstacle.x0,
            "{pdk}: {pad} by {}",
            case.obstacle
        );
        assert!(pad.x1 > case.windows[0].x1 - space, "{pdk}: {pad}");
        placed.apply(&result);
        let tech = &placed.inputs.tech;
        let shapes: Vec<spacing::Shape<'_>> = placed
            .drawing
            .cell
            .shapes
            .iter()
            .map(|s| spacing::Shape {
                layer: &s.layer,
                rect: rows_cases::rect_of(s),
                net: &s.net,
            })
            .collect();
        let problems: Vec<String> = connectivity::check(&shapes, tech, &[])
            .unwrap_or_else(|e| panic!("{pdk}: connectivity check: {e}"))
            .into_iter()
            .map(|p| p.message)
            .collect();
        assert_eq!(problems, Vec::<String>::new(), "{pdk}: connectivity");
        let sites = connectivity::notch_sites::<std::convert::Infallible>(&shapes, tech, None)
            .unwrap_or_else(|e| panic!("{pdk}: notch check: {e:?}"));
        assert!(sites.is_empty(), "{pdk}: unexpected notches: {sites:?}");
        let name = format!("wide_collector_{pdk}");
        let library = cell_rust_proto::ledare::Library {
            cells: vec![draw_finishing::cell_message(&name, &placed.drawing.cell)],
            top: name.clone(),
            pdk: tech.pdk().name.clone(),
            ..Default::default()
        };
        let report = drc_cases::mandatory(drc_cases::violations(
            tech,
            &library,
            &name,
            &drc_cases::program(),
            &drc_cases::outputs(pdk),
        ));
        assert_eq!(report.violations, 0, "{pdk}: DRC: {report:?}");
    }
}
