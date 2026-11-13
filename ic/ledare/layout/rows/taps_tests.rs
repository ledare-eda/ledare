//! What taps_test.py, which tests the rows' taps through rows/taps.py,
//! doesn't reach: a row's steps where two tap rows hold it alike
//! (`steps`, which it once called by its private name), how often the rows
//! solve for a furthest point, and the floor of a slack.

use pdk_rust_proto::ledare::TapDistances;
use pdk_rust_proto::ledare::tap_distance::Answer;

use super::*;
use crate::fixtures::{r, row, varied};
use crate::planning::{MosRow, TapRow};
use devices::Shape;
use devices::mos::Group;

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower_at_every_step() {
    // Where a row's two tap rows each hold it alone, as near, the lower
    // holds it at every step, whatever the rows are called
    // (decisions/rows.md, "As a lowering spreads the rows, ...").
    let near = Furthest {
        distance: 3000.0,
        x: 0.0,
        y: 0.0,
    };
    let found = steps(
        1,
        &[(6000, Vec::new()), (9000, vec![(50_000, 1000)])],
        &[0, 2],
        &[near, near],
        None,
        None,
    )
    .unwrap();
    let taps: Vec<_> = found.iter().map(|s| s.hold.taps.clone()).collect();
    assert_eq!(taps, [vec![0], vec![0]]);
    assert_eq!(found[1].needs, [(50_000, 1000)]);
}

#[test]
fn a_slack_is_the_floor_of_its_float_and_none_below_none() {
    assert_eq!(left(1234.99), Ok(1234));
    assert_eq!(left(-0.5), Ok(0));
    assert_eq!(
        left(f64::NEG_INFINITY),
        Err(Error::Overflow(
            "cannot convert float infinity to integer".to_string()
        ))
    );
    assert_eq!(
        left(f64::NAN),
        Err(Error::value("cannot convert float NaN to integer"))
    );
}

/// The bottom and top tap rows and an NMOS row between them, as placed,
/// its diffusion 5 um tall and wide, each tap row's contacts 2 um from it.
fn placed() -> (Vec<Row>, Vec<mos::Row>, Drawing) {
    let tap = |y: i64| {
        let mut tap = row(
            "ptap",
            r(0, y, 5000, y + 300),
            vec![Shape::new("contact", r(0, y + 100, 5000, y + 200), "vss")],
        );
        tap.rail = Some(r(0, y, 5000, y + 300));
        tap
    };
    let n = row("nmos", r(0, 0, 5000, 5000), Vec::new());
    let placed = vec![tap(-2200), n, tap(6900)];
    let taps = Row::Tap(TapRow {
        source: None,
        net: "vss".to_string(),
        kind: "ptap".to_string(),
        ring: String::new(),
        around: String::new(),
    });
    let group = Group {
        device: "MN".to_string(),
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "vss".to_string(),
        cell: "nfet".to_string(),
        device_class: "core".to_string(),
        polarity: 1,
        width: 5000,
        length: 150,
        fingers: 1,
        flipped: false,
        dummy: false,
        matched: false,
    };
    let rows = vec![
        taps.clone(),
        Row::Mos(MosRow {
            source: None,
            groups: vec![group],
            symmetric: false,
            images: Vec::new(),
            up: true,
            dummies: 0,
            butted: false,
            marks: Vec::new(),
        }),
        taps,
    ];
    let drawn = Drawing {
        wells: Vec::new(),
        contacts: [&placed[0], &placed[2]]
            .iter()
            .flat_map(|t| contacts(t))
            .collect(),
        ncomp: vec![placed[1].active],
    };
    (rows, placed, drawn)
}

/// sky130A at a tap distance of `limit` nm.
fn at(limit: i64) -> Tech {
    varied("sky130A", |pdk| {
        let hazard = pdk
            .signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default();
        let Some(Answer::Limits(limits)) = &mut hazard.answer else {
            panic!("sky130A gives its tap distance's figures");
        };
        let limits: &mut TapDistances = limits;
        for rule in &mut limits.rules {
            for step in &mut rule.steps {
                step.distance_nm = limit;
            }
        }
    })
}

#[test]
fn a_row_is_solved_for_once_alone_and_once_together() {
    // Two single-tap solves and exactly one joint solve, whether the joint
    // measure held the row or describes it alone; and none again for its
    // limits, which `held` lends, as native placement lends its own of the
    // rows at their least.
    let (rows, placed, drawn) = placed();
    let breaks = BTreeSet::new();
    for (limit, holds_alone) in [(6000, false), (10_000, true)] {
        let tech = at(limit);
        let mut alone = Alone::new(&drawn, &placed);
        let held = check_by(&tech, &rows, &placed, &breaks, &mut alone).unwrap();
        assert_eq!(alone.solves, 3, "{limit}");
        let [h] = &held[..] else {
            panic!("one row of transistors");
        };
        assert_eq!(h.both.is_none(), holds_alone, "{limit}");
        assert!(
            h.alone
                .iter()
                .all(|f| (f.distance <= limit as f64) == holds_alone)
        );
        let mut again = Alone::new(&drawn, &placed);
        limits_by(&tech, &rows, &placed, &breaks, &held, &mut again).unwrap();
        assert_eq!(again.solves, 0, "{limit}");
    }
}
