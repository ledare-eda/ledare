// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tap rows that reach a transistor row, and the check, once the rows
//! are placed, that each is within the PDK's latch-up distance of its
//! taps, as the sign-off check measures it (the crate `taps`); how far
//! apart the rows may move before a row isn't held, and at each step of
//! its limit (`steps`), how often the rows solve for a furthest point, and
//! the floor of a slack. The rows are built by the stages as native
//! placement builds them (`held`), and held to the whole placement's own.
//! What the whole placement says of the taps, its reaches, its options and
//! its words, is rows/native_test.py's.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

use circuit_rust_proto::ledare::Mosfet;
use pdk_rust_proto::ledare::tap_distance::Answer;
use pdk_rust_proto::ledare::{TapDistances, Unchecked};
use tech::LeastRows;

use super::*;
use crate::checking::Devices;
use crate::declarations::CellRow;
use crate::fixtures::{
    PDKS, PyRandom, inverter, mirror_load, plan, planned, r, row, sd, taps, tech, transistors,
    upright, varied,
};
use crate::native::{self, Native, Placement, StatedGap};
use crate::planning::{MosRow, TapRow};
use crate::{building, stacking};
use devices::Shape;
use devices::mos::{Group, TapOptions};

/// Each placement's own digest, so that none lends another its measures.
static PLACED: AtomicU64 = AtomicU64::new(0);

/// `rows`, from the top down, placed by the whole placement at `gaps`, from
/// the top down, as native.py's `place` places them.
fn placement(tech: &Tech, rows: &[CellRow], devices: &Devices, gaps: &[i64]) -> Placement {
    let given = native::Given {
        tech,
        least: LeastRows::default(),
        devices,
        grounds: &BTreeSet::new(),
        resistors: &BTreeMap::new(),
        capacitors: &BTreeMap::new(),
        diodes: &BTreeMap::new(),
        children: crate::instances::Children {
            instances: &BTreeMap::new(),
            cells: &BTreeMap::new(),
            differing: &BTreeSet::new(),
            modules: &BTreeMap::new(),
            subcells: &BTreeMap::new(),
            child_interfaces: None,
        },
        matched: &BTreeSet::new(),
        current: &[],
        single: &[],
        single_at: &[],
        untaken: &std::collections::BTreeMap::new(),
        uncontacted: &crate::uncontacted::Circuit::default(),
        script: false,
        rows: (0x7a95, PLACED.fetch_add(1, Ordering::Relaxed)),
        fill_groups: &[],
        units: &BTreeMap::new(),
    };
    let declared: Vec<Native> = rows.iter().cloned().map(Native::Cell).collect();
    let gaps: Vec<StatedGap> = gaps.iter().map(|&g| StatedGap::Nm(g)).collect();
    native::place(&given, &declared, &gaps, None, &[], &[], &[], &[])
        .unwrap_or_else(|f| panic!("{f:?}"))
}

/// How native placement holds `rows`, of transistors and taps alone, placed
/// at `gaps` ([`check_distances`]), with the rows that it checks, bottom
/// up, their drawing and the placement: the rows built again by the stages
/// as native/drawn_rows.rs builds them, each tap row spanning the transistor
/// rows, and stacked where native placement placed them, whose shapes are
/// its own, in order.
struct Held3 {
    held: Vec<Held>,
    placed: Vec<mos::Row>,
    drawn: Drawing,
    placement: Placement,
}

fn held(tech: &Tech, rows: &[CellRow], devices: &Devices, gaps: &[i64]) -> Held3 {
    let placement = placement(tech, rows, devices, gaps);
    let planned = plan(rows, devices);
    let upright = upright(tech, &planned);
    let turning = building::facing(&planned, upright.len()).unwrap();
    let built: Vec<mos::Row> = upright
        .into_iter()
        .zip(turning)
        .map(|(r, turn)| {
            if turn {
                building::turned(&r).unwrap()
            } else {
                r
            }
        })
        .collect();
    let transistors: Vec<&mos::Row> = built.iter().filter(|r| r.rail.is_none()).collect();
    let x0 = tech
        .snap_down(transistors.iter().map(|r| r.extent().x0).min().unwrap())
        .unwrap();
    let x1 = tech
        .snap_up(transistors.iter().map(|r| r.extent().x1).max().unwrap())
        .unwrap();
    let options = TapOptions {
        rail_width: 0,
        contact_rows: 1,
        array_across: false,
        height: 0,
    };
    let built: Vec<mos::Row> = built
        .into_iter()
        .map(|r| match r.rail {
            None => r,
            Some(_) => {
                mos::tap_row(tech, LeastRows::default(), &r.kind, &r.net, x0, x1, options).unwrap()
            }
        })
        .collect();
    assert_eq!(built.len(), placement.rows.len());
    let placed: Vec<mos::Row> = built
        .iter()
        .zip(placement.rows.iter().rev())
        .map(|(r, p)| building::shifted(r, 0, p.offset))
        .collect();
    let own: Vec<Shape> = placed.iter().flat_map(|r| r.shapes.clone()).collect();
    assert_eq!(placement.shapes[..own.len()], own[..]);
    let stacked: Vec<Stacked> = placed.iter().cloned().map(Stacked::Row).collect();
    let drawn = drawing(tech, &stacked).unwrap();
    let held = check_distances(tech, &planned, &placed, &drawn, &BTreeSet::new()).unwrap();
    Held3 {
        held,
        placed,
        drawn,
        placement,
    }
}

/// The distances in `drawn` to the contacts of `tap_row` alone.
fn from(drawn: &Drawing, tap_row: &mos::Row) -> Distances {
    Distances::new(Drawing {
        contacts: contacts(tap_row),
        ..drawn.clone()
    })
}

/// What the tap distance reads of a cell of `shapes`, flat (taps.py's
/// `Drawing.of`).
fn drawing_of(shapes: &[Shape]) -> Drawing {
    let read: Vec<(::taps::Layer, Rect)> = shapes
        .iter()
        .filter_map(|s| ::taps::Layer::of(&s.layer).map(|l| (l, s.rect)))
        .collect();
    let found = ::taps::read(&read);
    let picked = |indices: &[usize]| indices.iter().map(|&i| read[i].1).collect();
    Drawing {
        wells: picked(&found.wells),
        contacts: picked(&found.contacts),
        ncomp: picked(&found.ncomp),
    }
}

/// Row `name`'s furthest point from its taps in the placed rows, and what
/// the rules allow it, as the sign-off check measures them in a cell of
/// their shapes (the old taps.py's `measure`).
fn measured(tech: &Tech, placed: &Placement, name: &str) -> (Furthest, i64) {
    let row = placed.rows.iter().find(|r| r.name == name).unwrap();
    let distances = Distances::new(drawing_of(&placed.shapes));
    let limit = ::taps::limit(tech, &distances, &row.active, "core").unwrap();
    (distances.furthest(&row.active), limit.allowed)
}

/// What `tech` allows a core device with no n-well near it.
fn far_from_wells(tech: &Tech) -> i64 {
    tech.tap_distance::<()>("core", &mut |_| Ok(f64::INFINITY))
        .unwrap()
}

/// The inverter's transistors, MN's fingers `width` wide.
fn widened(tech: &Tech, width: i64) -> Devices {
    let mut devices = inverter(tech.pdk(), 1);
    let mn: &mut Mosfet = devices.get_mut("MN").unwrap();
    mn.finger_width_nm = width;
    devices
}

/// An NMOS row between two substrate tap rows, from the top down.
fn between() -> Vec<CellRow> {
    vec![
        taps("vss", "above"),
        transistors("MN", "n", sd("up")),
        taps("vss", "below"),
    ]
}

#[test]
fn two_tap_rows_may_move_apart_by_what_is_left_of_twice_it() {
    // The two tap rows that hold a row together may move apart by the more
    // of L - t - F and 2(L - t) - S, L its distance, t the module's
    // tolerance, F its furthest point's distance from both together and S
    // the greatest sum of a point's distances to each, so that each keeps
    // its distance, measured again, within L - t: for this row between
    // them, 7 um tall, the rows at their least, the second, which holds
    // them, and the whole placement's reach; and placed that much further
    // apart, however the gaps either side of it share it, the row is
    // within L, as the sign-off check measures it.
    let tech = tech("sky130A");
    let limit = far_from_wells(&tech);
    let devices = widened(&tech, 7000);
    let rows = between();
    let found = held(&tech, &rows, &devices, &[0, 0]);
    let [h] = &found.held[..] else {
        panic!("one row of transistors");
    };
    let [below, n, above] = &found.placed[..] else {
        panic!("three rows");
    };
    let far = Distances::new(found.drawn.clone())
        .furthest(&n.active)
        .distance;
    let summed = ::taps::widest_sum(
        &from(&found.drawn, below),
        &from(&found.drawn, above),
        &n.active,
    )
    .unwrap()
    .distance;
    assert_eq!(
        (h.both.unwrap().distance, h.summed.unwrap().distance),
        (far, summed)
    );
    let (l, t) = (limit as f64, h.both.unwrap().tolerance);
    assert_eq!(t, ::taps::TOLERANCE_NM);
    let slack = (2.0 * (l - t) - summed).floor() as i64;
    assert!(slack > (l - t - far).floor() as i64);
    let hold = holds(&found.held).unwrap();
    assert_eq!(
        hold,
        [Hold {
            row: 1,
            lower: 0,
            upper: 2,
            slack,
            taps: vec![0, 2],
            limit,
        }]
    );
    let [reach] = &found.placement.reaches[..] else {
        panic!("one reach");
    };
    assert_eq!(
        (reach.lower.as_str(), reach.upper.as_str()),
        ("below", "above")
    );
    assert_eq!(reach.most, above.active.y0 - below.active.y0 + slack);
    for share in [0, slack / 2, slack] {
        let wider = placement(&tech, &rows, &devices, &[share, slack - share]);
        assert!(measured(&tech, &wider, "n").0.distance <= l, "{share}");
    }
}

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower() {
    // Where a row's two tap rows each hold it alone, as near, the lower
    // holds it (decisions/rows.md, "As a lowering spreads the rows, ...").
    // That its reach names the lower, "z", which names would order after
    // the upper, "a", is rows/native/reaches_tests.rs's.
    let near = Furthest {
        distance: 3000.0,
        x: 0.0,
        y: 0.0,
        tolerance: ::taps::TOLERANCE_NM,
    };
    let held = Held {
        row: 1,
        limit: 6000,
        sides: vec![0, 2],
        alone: vec![near, near],
        both: None,
        summed: None,
        actual: near,
    };
    let [hold] = &holds(&[held]).unwrap()[..] else {
        panic!("one hold");
    };
    assert_eq!(
        (hold.lower, hold.upper, hold.taps.as_slice()),
        (0, 1, &[0][..])
    );
}

#[test]
fn equally_near_tap_rows_hold_a_row_by_the_lower_at_every_step() {
    // Where a row's two tap rows each hold it alone, as near, the lower
    // holds it at every step, whatever the rows are called
    // (decisions/rows.md, "As a lowering spreads the rows, ...").
    let near = Furthest {
        distance: 3000.0,
        x: 0.0,
        y: 0.0,
        tolerance: ::taps::TOLERANCE_NM,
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
fn a_slack_leaves_out_the_tolerance_that_its_measure_carries() {
    // Each reach leaves out of the limit the tolerance that its measure
    // carries, by which that measure, taken again, may exceed the furthest
    // point's distance (decisions/rows.md, "As a lowering spreads the rows,
    // ..."): the nearer tap row's alone, and of two that hold the row
    // together, `both`'s, in L - t - F and in 2(L - t) - S alike, never the
    // sum's own. Tolerances other than the search's show which is read.
    let at = |distance: f64, tolerance: f64| Furthest {
        distance,
        x: 0.0,
        y: 0.0,
        tolerance,
    };
    let alone = |tolerance: f64| Held {
        row: 1,
        limit: 6000,
        sides: vec![0],
        alone: vec![at(3000.0, tolerance)],
        both: None,
        summed: None,
        actual: at(3000.0, tolerance),
    };
    for (tolerance, slack) in [(0.0, 3000), (7.5, 2992), (250.0, 2750)] {
        let [hold] = &holds(&[alone(tolerance)]).unwrap()[..] else {
            panic!("one hold");
        };
        assert_eq!(hold.slack, slack, "{tolerance}");
    }
    // Neither tap row holds the row alone, 7 um from each against 6 um.
    let together = |both: f64, summed: f64| Held {
        row: 1,
        limit: 6000,
        sides: vec![0, 2],
        alone: vec![at(7000.0, 1.0), at(7000.0, 1.0)],
        both: Some(at(5000.0, both)),
        summed: Some(at(9000.0, summed)),
        actual: at(5000.0, both),
    };
    // max(6000 - 100 - 5000, 2 (6000 - 100) - 9000) = 2800, which the
    // sum's tolerance, 1 nm, would make 2998.
    for (both, summed, slack) in [(100.0, 1.0, 2800), (0.0, 100.0, 3000)] {
        let [hold] = &holds(&[together(both, summed)]).unwrap()[..] else {
            panic!("one hold");
        };
        assert_eq!(hold.slack, slack, "{both} {summed}");
    }
    // Without the sum, L - t - F alone: 6000 - 100 - 5000.
    let mut far = together(100.0, 1.0);
    far.summed = None;
    let [hold] = &holds(&[far]).unwrap()[..] else {
        panic!("one hold");
    };
    assert_eq!(hold.slack, 900);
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
            uncontacted: Vec::new(),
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

#[test]
fn a_held_row_is_measured_from_both_taps_independently_of_the_limit() {
    // The same symmetric geometry measures the same joint distance whether
    // neither tap holds alone or each does, as the row's description
    // reports it (`actual`). Its holds still use the two-sided or
    // one-sided rule respectively. That the placement's description
    // reports it so is rows/native_test.py's.
    let rows = between();
    let tech = tech("sky130A");
    let found = held(&tech, &rows, &widened(&tech, 5000), &[2000, 2000]);
    let [below, n, above] = &found.placed[..] else {
        panic!("three rows");
    };
    let lower_gap = n.active.y0 - below.active.y1;
    let upper_gap = above.active.y0 - n.active.y1;
    // Compensate for the gate heads below the diffusion, so that both tap
    // rows stand equally far from the diffusion's nearer edge.
    let gaps = [
        2000 + (lower_gap - upper_gap).max(0),
        2000 + (upper_gap - lower_gap).max(0),
    ];
    let mut measures = Vec::new();
    for limit in [6000, 10_000] {
        let varied = at(limit);
        let found = held(&varied, &rows, &widened(&varied, 5000), &gaps);
        let [h] = &found.held[..] else {
            panic!("one row of transistors");
        };
        let [below, n, above] = &found.placed[..] else {
            panic!("three rows");
        };
        assert_eq!(
            n.active.y0 - below.active.y1,
            above.active.y0 - n.active.y1,
            "{limit}"
        );
        assert_eq!(h.alone[0].distance, h.alone[1].distance, "{limit}");
        let expected = Distances::new(found.drawn.clone()).furthest(&n.active);
        assert_eq!(h.actual, expected, "{limit}");
        measures.push(expected);
        let [hold] = &holds(&found.held).unwrap()[..] else {
            panic!("one hold");
        };
        let allowed = limit as f64;
        if limit == 6000 {
            assert!(h.alone.iter().all(|f| f.distance > allowed));
            assert_eq!(Some(h.actual), h.both);
            assert_eq!(hold.taps, h.sides);
        } else {
            assert!(h.alone.iter().all(|f| f.distance <= allowed));
            assert_eq!((h.both, h.summed), (None, None));
            assert!(h.actual.distance < furthest(h).unwrap().distance);
            assert_eq!(hold.taps, [h.sides[0]]);
        }
        // How often the rows solve for a furthest point, two single-tap
        // solves and one joint solve, and none again at the least
        // placement, is a_row_is_solved_for_once_alone_and_once_together's.
    }
    assert_eq!(measures[0], measures[1]);
}

/// `count` points from `start` to `stop`, both included, as NumPy's
/// `linspace`.
fn linspace(start: i64, stop: i64, count: usize) -> Vec<f64> {
    let step = (stop - start) as f64 / (count - 1) as f64;
    (0..count)
        .map(|i| {
            if i == count - 1 {
                stop as f64
            } else {
                start as f64 + i as f64 * step
            }
        })
        .collect()
}

/// Each of a grid of the points of row `i`'s diffusion is no further
/// `after` from tap row `j`'s contacts than `before` and the gaps between
/// the two rows widened.
fn lengthened_by_no_more(before: &Held3, after: &Held3, i: usize, j: usize, case: &str) {
    let (rows, moved) = (&before.placed, &after.placed);
    let (active, there) = (rows[i].active, moved[i].active);
    assert_eq!((there.x0, there.x1), (active.x0, active.x1), "{case}");
    let widened = ((there.y0 - moved[j].active.y0) - (active.y0 - rows[j].active.y0)).abs();
    let (xs, ys) = (
        linspace(active.x0, active.x1, 41),
        linspace(active.y0, active.y1, 9),
    );
    let (px, py): (Vec<f64>, Vec<f64>) = ys
        .iter()
        .flat_map(|&y| xs.iter().map(move |&x| (x, y)))
        .unzip();
    let dy = (there.y0 - active.y0) as f64;
    let raised: Vec<f64> = py.iter().map(|y| y + dy).collect();
    let was = from(&before.drawn, &rows[j]).at(&active, &px, &py);
    let now = from(&after.drawn, &moved[j]).at(&there, &px, &raised);
    assert!(was.iter().all(|d| d.is_finite()), "{case}");
    assert!(now.iter().all(|d| d.is_finite()), "{case}");
    let most = now
        .iter()
        .zip(&was)
        .map(|(n, w)| n - w)
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(most <= widened as f64 + 1e-6, "{case}: {most} > {widened}");
}

#[test]
fn widened_gaps_lengthen_a_distance_to_a_tap_row_by_no_more() {
    // The premise of `holds`: placed again with its gaps widened, as a
    // lowering places the rows, each point of a row's diffusion is no
    // further from each tap row that holds it than it was and the gaps
    // between them widened. The rows move up whole, and the wells are
    // drawn again over the same runs of rows, from edge to edge of the
    // rows, so that a well that spans a widened gap stretches. Random
    // widenings, seeded, of rows held by tap rows either side of them and
    // on one side, in a well and outside wells, with wells beyond them.
    let pictures = [
        // A PMOS row between well taps, in one well, and NMOS rows between
        // substrate taps, the well beyond the upper one.
        (
            "tap vdd\nM3 | M4\ntap vdd\ntap vss\nM1 | M2\nM5 | M5\ntap vss",
            false,
        ),
        // An NMOS row above a PMOS row, whose well runs down to its tap
        // below it, and NMOS rows below that, each above a substrate tap,
        // the well between them and the upper tap row. (Without the tap
        // between them, the upper of the two is beyond sky130A's 6 um once
        // the gaps widen.)
        (
            "tap vss\nM6 | M7\nM3 | M4\ntap vdd\nM1 | M2\ntap vss\nM5 | M5\ntap vss",
            true,
        ),
    ];
    // The Python test's seed and draws, so that the gaps are its.
    let mut random = PyRandom::new("widened gaps");
    let mut draws = 0;
    let mut stretched = false;
    let mut regions = BTreeSet::new();
    for name in PDKS {
        let tech = tech(name);
        for (picture, cascoded) in pictures {
            let rows = crate::fixtures::picture(picture, Some("up"));
            let devices = mirror_load(tech.pdk(), cascoded);
            let before = held(&tech, &rows, &devices, &vec![0; rows.len() - 1]);
            for k in 0..4 {
                let gaps: Vec<i64> = (1..rows.len())
                    .map(|_| random.randrange(0, 3000, tech.grid()))
                    .collect();
                if draws == 0 {
                    // CPython's first gaps of the seed.
                    assert_eq!(gaps, [210, 1525, 2660, 2615, 1245, 2025]);
                }
                draws += 1;
                let after = held(&tech, &rows, &devices, &gaps);
                stretched |= before
                    .drawn
                    .wells
                    .iter()
                    .zip(&after.drawn.wells)
                    .any(|(b, a)| b.height() != a.height());
                assert_eq!(before.drawn.wells.len(), after.drawn.wells.len());
                let spaces = Distances::new(before.drawn.clone());
                for h in &before.held {
                    regions.insert(spaces.region(&before.placed[h.row].active).is_some());
                    for &j in &h.sides {
                        let case = format!("{name} {picture:?} {k} row {} tap {j}", h.row);
                        lengthened_by_no_more(&before, &after, h.row, j, &case);
                    }
                }
            }
        }
    }
    assert!(stretched);
    assert_eq!(regions, BTreeSet::from([false, true]));
}

#[test]
fn the_tap_rows_that_reach_a_row() {
    // MN's tap below reaches it, and the one above doesn't, beyond the PMOS
    // row's well.
    let tech = tech("sky130A");
    let (rows, _) = planned(
        "tap vss\nMP\ntap vdd\nMN\ntap vss",
        &inverter(tech.pdk(), 1),
    );
    let drawn = upright(&tech, &rows);
    let none = BTreeSet::new();
    assert_eq!(reaching(&rows, &drawn, 1, "vss", &none), Ok(vec![0]));
    assert_eq!(reaching(&rows, &drawn, 3, "vdd", &none), Ok(vec![2]));
}

#[test]
fn a_pdk_that_gives_no_latch_up_distance_is_refused() {
    // Rather than allowing any distance: the rows draw their taps by the
    // figure. That the whole placement refuses it is rows/native_test.py's.
    let tech = varied("sky130A", |pdk| {
        pdk.signoff
            .get_or_insert_default()
            .tap_distance
            .get_or_insert_default()
            .answer = Some(Answer::Unchecked(
            Unchecked {
                reason: "a test's".to_string(),
                ..Default::default()
            }
            .into(),
        ));
    });
    let (rows, _) = planned("MN\ntap vss", &inverter(tech.pdk(), 1));
    let drawn: Vec<Stacked> = upright(&tech, &rows)
        .into_iter()
        .map(Stacked::Row)
        .collect();
    let offsets = stacking::native_offsets(&tech, LeastRows::default(), &drawn, &[0]).unwrap();
    let placed: Vec<mos::Row> = drawn
        .iter()
        .zip(offsets)
        .map(|(r, y)| match r {
            Stacked::Row(r) => building::shifted(r, 0, y),
            Stacked::Drawing(_) | Stacked::Cells(_) => unreachable!("rows of transistors and taps"),
        })
        .collect();
    let stacked: Vec<Stacked> = placed.iter().cloned().map(Stacked::Row).collect();
    let found = check_distances(
        &tech,
        &rows,
        &placed,
        &drawing(&tech, &stacked).unwrap(),
        &BTreeSet::new(),
    );
    assert_eq!(
        found,
        Err(Error::tech(
            "sky130A's tap distance (signoff.tap_distance) is answered as unchecked; this \
             reader requires figures"
        ))
    );
}
