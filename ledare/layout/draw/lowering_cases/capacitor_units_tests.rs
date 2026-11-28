//! rows/capacitor_units_check_test.py's tests (capacitor_units.rs), on each
//! PDK: a row of capacitor units that the rows' placement placed, legs
//! down, routed by a channel below it, its pads the bound's space below the
//! row and DRC finding nothing; and what the lowering makes of a track that
//! no order holds, of one ordered above the legs-down row's bound, which it
//! refuses, and of an order of the tracks' metal alone: of the first and
//! the third, it completes an order of the pad below the bound itself, so
//! the pad stands at the bound's space and DRC finds nothing. The layout
//! states no order, so none of its drawings records one found stated, as
//! the Python's held none.

use std::collections::BTreeMap;
use std::path::PathBuf;

use capacitor_units_cases::{
    PDKS, Run, capacitor_rules, channel, drawn, drc, layers, orders, pads, reversed, tight,
    unordered,
};

/// The refusal's words on each PDK, whole, as the Python's
/// `ConstraintError` said them at the base.
const REFUSED: [(&str, &str); 2] = [
    (
        "gf180mcuD",
        "contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 8.065 um:\n\
         \x20 order channel: track_b1_0 above row.units, keeping the room of v_units_C1_b_0's end pad on m4, which no_end_pads('b1', layers='m4', at='v_units_C1_b_0', why=...) would release, 1.2 um apart on m4 by row.units's own space: v_units_C1_b_0.y >= 7.005 um\n\
         \x20 run of stub_units_C1_b_0: minimum area: units_C1_b_0.y >= v_units_C1_b_0.y + 0.14 um\n\
         \x20 units_C1_b_0: native m4 pin window upper y: units_C1_b_0.y <= -0.92 um",
    ),
    (
        "sky130A",
        "contradictory geometry constraints: these 3 can't all hold, as they add up to 0 >= 7.255 um:\n\
         \x20 order channel: track_b1_0 above row.units, 1.2 um apart on m3 by row.units's own space: v_units_C1_b_0.y >= 6.53 um\n\
         \x20 run of stub_units_C1_b_0: minimum area: units_C1_b_0.y >= v_units_C1_b_0.y + 0.435 um\n\
         \x20 units_C1_b_0: native m3 pin window upper y: units_C1_b_0.y <= -0.29 um",
    ),
];

/// That `run`'s drawing records no order found stated
/// (`Layout._orders_found`), as the layout states none.
fn no_orders_found(name: &str, run: &Run) {
    assert_eq!(
        orders(&run.placed),
        Vec::<String>::new(),
        "{name}: the orders found stated"
    );
}
use lowering_rust_proto::ledare::lowering;
use rows_cases::descriptor;
use tech::Tech;

/// The DRC package's program, from the runfiles, by the variable
/// DRC_CHECK.
fn program() -> PathBuf {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let rlocation = std::env::var("DRC_CHECK").expect("the DRC program's rlocation");
    runfiles
        .rlocation(&rlocation)
        .expect("the DRC program in the runfiles")
}

/// Where a case's DRC files go, by its PDK: the test's undeclared outputs,
/// as the Python's went.
fn outputs(pdk: &str) -> PathBuf {
    std::env::var_os("TEST_UNDECLARED_OUTPUTS_DIR")
        .or_else(|| std::env::var_os("TEST_TMPDIR"))
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(pdk)
}

/// The drawing of `run`, which drew, or a panic of its refusal.
fn drew(pdk: &str, run: &Run) -> lowering::Drawn {
    let lowered = run
        .lowered
        .as_ref()
        .unwrap_or_else(|refusal| panic!("{pdk}: drawn: {}", refusal.failure.said()));
    drawn(lowered)
}

/// The highest of `run`'s pads, each of its vias having some.
fn first_pad(tech: &Tech, pdk: &str, run: &Run) -> i64 {
    let (found, missing) = pads(tech, &drew(pdk, run), &run.vias);
    assert!(missing.is_empty(), "{pdk}: vias of no pad: {missing:?}");
    found.iter().map(|pad| pad.y1).max().expect("a pad")
}

/// The DRC of `run`'s drawing, named `name`, on `pdk`.
fn checked(tech: &Tech, pdk: &str, run: &Run, name: &str) -> BTreeMap<String, i64> {
    drc(tech, &run.placed, name, &program(), &outputs(pdk))
}

/// The bound, a shield on vss, C1's track, C2's track and a second shield,
/// as the capacitor array's channels stand: each pad the bound's space
/// below the row or further, and DRC finding nothing.
#[test]
fn a_channel_below_the_row_passes_drc() {
    for pdk in PDKS {
        let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
        let space = capacitor_rules(&tech).space_nm;
        let run = channel(pdk);
        assert_eq!(run.vias.len(), 4, "{pdk}");
        let (found, missing) = pads(&tech, &drew(pdk, &run), &run.vias);
        assert!(missing.is_empty(), "{pdk}: vias of no pad: {missing:?}");
        for pad in &found {
            assert!(run.bound.y0 - pad.y1 >= space, "{pdk}: {pad:?}");
        }
        no_orders_found(pdk, &run);
        assert_eq!(
            checked(&tech, pdk, &run, "channel"),
            BTreeMap::new(),
            "{pdk}"
        );
    }
}

/// The bound and one capacitor's track alone, no shield, so that the
/// track's pads stand the bound's space below the feet, the shortest leg
/// that the row allows ending where the decks' plate does; on gf180mcuD,
/// whose decks hold the plate's space from the plate as they grow it
/// against its own net's metal too (MIMTM.1), of units upright and of
/// units 5 um by 8 um turned a quarter. sky130A's decks don't grow the
/// plate, so the Python skips it there.
#[test]
fn the_shortest_leg_with_its_pad_at_the_bounds_space_passes_drc() {
    let pdk = "gf180mcuD";
    let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
    let space = capacitor_rules(&tech).space_nm;
    let cases = tight(pdk);
    let names: Vec<&str> = cases.iter().map(|(name, _)| *name).collect();
    assert_eq!(names, ["tight", "tight_turned"]);
    for (name, run) in &cases {
        assert_eq!(run.bound.y0 - first_pad(&tech, pdk, run), space, "{name}");
        no_orders_found(name, run);
        assert_eq!(checked(&tech, pdk, run, name), BTreeMap::new(), "{name}");
    }
}

/// It completes an order of the track's pad below the bound itself, as of
/// any route's shape and an object that no difference proves that far
/// apart and that the proof doesn't take as one conductor
/// (docs/lowering.md, "Orders, withins and correspondences"): the pad
/// stands at the bound's space.
#[test]
fn what_the_lowering_makes_of_a_track_that_no_order_holds() {
    for pdk in PDKS {
        let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
        let run = unordered(pdk);
        assert_eq!(
            run.bound.y0 - first_pad(&tech, pdk, &run),
            capacitor_rules(&tech).space_nm,
            "{pdk}"
        );
        no_orders_found(pdk, &run);
        assert_eq!(
            checked(&tech, pdk, &run, "unordered"),
            BTreeMap::new(),
            "{pdk}"
        );
    }
}

/// The stub leaves the foot down, and the order puts its via above the
/// bound, which the foot ends: a conflict, in the Python's words whole, and
/// nothing applied.
#[test]
fn a_track_ordered_above_a_legs_down_rows_bound_is_refused() {
    use lowering::__buffa::oneof::failure::Failure as Kind;
    for (pdk, words) in REFUSED {
        let run = reversed(pdk);
        let Err(refusal) = &run.lowered else {
            panic!("{pdk}: a refusal");
        };
        let failure = refusal
            .lowering
            .as_ref()
            .and_then(|l| l.failure.as_ref())
            .expect("the lowering's own failure");
        assert!(
            matches!(failure.failure, Some(Kind::Conflict(_))),
            "{pdk}: a conflict: {failure:?}"
        );
        assert_eq!(refusal.failure.said(), words, "{pdk}");
        no_orders_found(pdk, &run);
    }
}

/// The order keeps the track's metal from the bound alone, and the lowering
/// completes one of its pad on the bottom plates' metal, as of a track that
/// no order holds.
#[test]
fn what_the_lowering_makes_of_an_order_of_the_tracks_metal_alone() {
    for pdk in PDKS {
        let tech = Tech::new(descriptor(pdk)).expect("the PDK's rules");
        let run = layers(pdk);
        assert_eq!(
            run.bound.y0 - first_pad(&tech, pdk, &run),
            capacitor_rules(&tech).space_nm,
            "{pdk}"
        );
        no_orders_found(pdk, &run);
        assert_eq!(
            checked(&tech, pdk, &run, "layers"),
            BTreeMap::new(),
            "{pdk}"
        );
    }
}
