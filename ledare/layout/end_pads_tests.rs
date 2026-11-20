//! The reading's spans, components and candidates on gf180mcuD's via1 to m2,
//! whose cut is 0.26 um wide and whose pad reaches 60 nm past it; what
//! relaxed_rules_test.py tests through Python, the same definition, it
//! reads at more of its branches.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// gf180mcuD's rules, from the descriptor that the build compiled.
fn gf180() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = Pdk::decode_from_slice(&bytes).expect("the descriptor decodes");
    Tech::new(pdk).expect("the descriptor has layout rules")
}

const CUT: Rect = Rect {
    x0: -130,
    y0: -130,
    x1: 130,
    y1: 130,
};

fn pads(rects: &[Rect]) -> Vec<Rect> {
    candidates_at_cut(&gf180(), "via1", &CUT, "m2", rects)
        .expect("the rules")
        .into_iter()
        .map(|c| c.pad)
        .collect()
}

#[test]
fn a_spans_edge_at_the_centre_is_through_it() {
    let rects = [Rect::new(-500, 0, 500, 280), Rect::new(-500, 280, 500, 400)];
    assert_eq!(span_at(&rects, 0, 0, false), Some((0, 400)));
    assert_eq!(span_at(&rects, 0, 600, false), None);
    assert_eq!(span_at(&rects, -10, 0, false), None);
}

#[test]
fn components_join_by_touching_edges_and_corners() {
    let rects = [
        Rect::new(-140, -140, 140, 140),
        Rect::new(140, 140, 300, 300),
        Rect::new(301, 301, 400, 400),
        Rect::new(1000, 1000, 1100, 1100),
    ];
    let found = landing_components(&rects, &CUT);
    assert_eq!(found, vec![vec![rects[0], rects[1]]]);
}

#[test]
fn a_runs_end_asks_its_pad_and_a_run_through_none() {
    // An m2 line right from the cut, 0.28 um wide: the pad is the cut and
    // the line, each 60 nm wider.
    let end = [Rect::new(-140, -140, 2000, 140)];
    assert_eq!(pads(&end), vec![Rect::new(-190, -200, 190, 200)]);
    let through = [Rect::new(-2000, -140, 2000, 140)];
    assert_eq!(pads(&through), vec![]);
    // A line wider than twice the cut asks none.
    let wide = [Rect::new(-140, -300, 2000, 300)];
    assert_eq!(pads(&wide), vec![]);
}

#[test]
fn the_far_stations_metal_sets_the_pads_span() {
    // A branch up at 0.63 um, the far station's, widens the span that the
    // pad covers to the branch's top: the room's case.
    let branched = [
        Rect::new(-140, -140, 2000, 140),
        Rect::new(490, -140, 770, 280),
    ];
    assert_eq!(pads(&branched), vec![Rect::new(-190, -200, 190, 340)]);
}

#[test]
fn metal_in_the_corridor_asks_none() {
    // Metal of the line's 0.2 um behind the cut, in the corridor.
    let crowded = [
        Rect::new(-140, -140, 2000, 140),
        Rect::new(-400, -140, -300, 140),
        Rect::new(-300, -10, -140, 10),
    ];
    assert_eq!(pads(&crowded), vec![]);
}
