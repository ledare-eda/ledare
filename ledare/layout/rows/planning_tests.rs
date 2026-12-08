// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The planning of the rows: the ways of turning a row's groups (`flips`,
//! `turnings`), the rows bottom up and turned as declared, fingers split
//! between places, mirrored rows' images, taps' kinds and wells, what the
//! planning refuses, and rows turned for the same current direction of a
//! group that asks for it, on rows declared in code and on the tests'
//! pictures, random ones among them (rows/testing.py's, drawn as Python's
//! `random` draws them).

use circuit_rust_proto::ledare::Mosfet;

use super::*;
use crate::checking::Grounds;
use crate::declarations::{Taps, Transistors};
use crate::fixtures as fx;
use crate::fixtures::PyRandom;

/// An NMOS of one finger, its drain on `d` and source on `s`, gate on "g"
/// and bulk on "vss", `width` wide.
fn mosfet(s: &str, d: &str, width: i64) -> Mosfet {
    Mosfet {
        d: d.to_string(),
        g: "g".to_string(),
        s: s.to_string(),
        b: "vss".to_string(),
        cell: "n".to_string(),
        device_class: "core".to_string(),
        polarity: circuit_rust_proto::ledare::Polarity::NMOS.into(),
        finger_width_nm: width,
        length_nm: 150,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    }
}

/// Groups M0, M1, ... of `fingers` fingers, each of its (source, drain).
fn groups(nets: &[(&str, &str)], fingers: i64) -> Vec<Group> {
    nets.iter()
        .enumerate()
        .map(|(i, (s, d))| group(&format!("M{i}"), &mosfet(s, d, 1000), fingers, false, false))
        .collect()
}

fn regions(groups: &[Group]) -> Vec<Vec<String>> {
    groups
        .iter()
        .map(|g| {
            (0..=g.fingers)
                .map(|i| g.region(i).unwrap().to_string())
                .collect()
        })
        .collect()
}

fn flipped(groups: &[Group]) -> Vec<bool> {
    groups.iter().map(|g| g.flipped).collect()
}

fn marks(marks: &[&str]) -> Vec<String> {
    marks.iter().map(|m| m.to_string()).collect()
}

fn plain(groups: &[Group], axis_net: Option<&str>) -> Vec<Group> {
    flips(groups, axis_net, None, &BTreeSet::new(), &[], false).unwrap()
}

fn marked(groups: &[Group], given: &[&str]) -> Vec<Group> {
    flips(groups, None, None, &BTreeSet::new(), &marks(given), false).unwrap()
}

#[test]
fn neighbours_share_diffusion() {
    let two = groups(&[("x", "y"), ("x", "z")], 1);
    assert_eq!(regions(&plain(&two, None)), [["y", "x"], ["x", "z"]]);
    let chain = groups(&[("a", "b"), ("c", "b"), ("c", "e")], 1);
    assert_eq!(
        regions(&plain(&chain, None)),
        [["a", "b"], ["b", "c"], ["c", "e"]]
    );
}

#[test]
fn groups_stay_unflipped_when_it_makes_no_difference() {
    let two = groups(&[("p", "q"), ("r", "u")], 1);
    assert_eq!(flipped(&plain(&two, None)), [false, false]);
}

#[test]
fn groups_of_different_widths_dont_share_but_with_a_sharing_mark() {
    let two = vec![
        group("M0", &mosfet("x", "y", 1000), 1, false, false),
        group("M1", &mosfet("x", "z", 2000), 1, false, false),
    ];
    assert_eq!(flipped(&plain(&two, None)), [false, false]);
    let turned = marked(&two, &["~"]);
    assert_eq!(regions(&turned), [["y", "x"], ["x", "z"]]);
    assert!(mos::shares(&turned[0], &turned[1], "~").unwrap());
}

#[test]
fn a_sharing_mark_pins_the_turnings() {
    let abc = vec![
        group("A", &mosfet("a", "b", 1000), 1, false, false),
        group("B", &mosfet("b", "c", 1000), 2, false, false),
        group("C", &mosfet("c", "d", 1000), 1, false, false),
    ];
    assert_eq!(
        regions(&plain(&abc, None)),
        vec![vec!["a", "b"], vec!["b", "c", "b"], vec!["c", "d"]]
    );
    assert_eq!(
        regions(&marked(&abc, &["", "~"])),
        vec![vec!["a", "b"], vec!["c", "b", "c"], vec!["c", "d"]]
    );
}

#[test]
fn a_break_mark_keeps_neighbours_apart() {
    let two = groups(&[("x", "y"), ("x", "z")], 1);
    let turned = marked(&two, &["/"]);
    assert_eq!(flipped(&turned), [false, false]);
    assert!(!mos::shares(&turned[0], &turned[1], "/").unwrap());
}

#[test]
fn the_last_group_prefers_the_axis_net_at_its_end() {
    let single = groups(&[("s", "d")], 1);
    assert_eq!(regions(&plain(&single, Some("s"))), [["d", "s"]]);
    assert_eq!(regions(&plain(&single, Some("d"))), [["s", "d"]]);
    let two = groups(&[("s", "d")], 2);
    assert_eq!(regions(&plain(&two, Some("d"))), [["d", "s", "d"]]);
}

#[test]
fn groups_flip_together_to_share_diffusion_as_often_as_they_can() {
    let pair = groups(&[("m", "out"), ("vss", "m")], 1);
    assert_eq!(regions(&plain(&pair, None)), [["out", "m"], ["m", "vss"]]);
    let row = groups(&[("x", "b"), ("a", "b"), ("b", "a"), ("a", "b")], 1);
    assert_eq!(
        regions(&plain(&row, None)),
        [["x", "b"], ["b", "a"], ["a", "b"], ["b", "a"]]
    );
}

#[test]
fn a_sharing_mark_that_no_way_meets_is_unshared_with_its_facing_nets() {
    // B's ends are on c and d, which A's, on a and b, never meet.
    let two = groups(&[("a", "b"), ("c", "d")], 1);
    assert_eq!(
        flips(&two, None, None, &BTreeSet::new(), &marks(&["~"]), false),
        Err(Error::Unshared {
            index: 1,
            facing: vec!["a".to_string(), "b".to_string()]
        })
    );
    // A ~ B pins B to end on a; C needs b.
    let three = groups(&[("x", "a"), ("a", "y"), ("b", "z")], 1);
    assert_eq!(
        flips(
            &three,
            None,
            None,
            &BTreeSet::new(),
            &marks(&["~", "~"]),
            false
        ),
        Err(Error::Unshared {
            index: 2,
            facing: vec!["y".to_string()]
        })
    );
    let message = unshared(&three, &marks(&["~", "~"]), 2, &["y".to_string()]).unwrap();
    assert_eq!(
        message,
        "M1 ~ M2: no way of turning the row's devices puts one net between M1 and M2, so \
         they can't share diffusion there: M1's ends are on a and y, M2's on b and z"
    );
}

/// A generator of the tests' random rows, xorshift64*, seeded.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn coin(&mut self) -> bool {
        self.next() & 1 == 1
    }
}

/// Of random rows, `flips`'s way of turning the groups is one of those that
/// `turnings` rates highest, which share as often, or end on the bulk as
/// often first, as a butted row's; and it finds none where `flips` finds a
/// sharing mark that no way meets.
#[test]
fn turnings_rate_as_flips_does() {
    let mut random = Random(0x7475_726e_696e_6773);
    let nets = ["a", "b", "c", "vss"];
    let mut unshared = 0;
    for _ in 0..2000 {
        let count = 1 + random.below(6);
        let row: Vec<Group> = (0..count)
            .map(|i| {
                let width = [1000, 2000][random.below(2)];
                let (s, d) = (nets[random.below(4)], nets[random.below(4)]);
                let fingers = 1 + random.below(3) as i64;
                group(
                    &format!("M{i}"),
                    &mosfet(s, d, width),
                    fingers,
                    false,
                    false,
                )
            })
            .collect();
        let given: Vec<String> = if random.coin() {
            (1..count)
                .map(|_| MARKS[random.below(3)].to_string())
                .collect()
        } else {
            Vec::new()
        };
        let axis_net = [None, Some("a"), Some("b"), Some("c"), Some("vss")][random.below(5)];
        let bulk = [None, Some("vss")][random.below(2)];
        let own: BTreeSet<String> = nets
            .iter()
            .filter(|_| random.coin())
            .map(|n| n.to_string())
            .collect();
        let first = bulk.is_some() && random.coin();
        let ways = turnings(&row, axis_net, bulk, &own, &given, first).unwrap();
        match flips(&row, axis_net, bulk, &own, &given, first) {
            Err(Error::Unshared { .. }) => {
                unshared += 1;
                assert!(ways.is_empty());
            }
            Ok(chosen) => assert!(ways.contains(&chosen)),
            Err(other) => panic!("{other:?}"),
        }
    }
    assert!(unshared > 0);
}

#[test]
fn a_row_of_more_groups_than_the_most_has_no_turnings() {
    let row = groups(&vec![("a", "b"); MOST_GROUPS + 1], 1);
    let none = turnings(&row, None, None, &BTreeSet::new(), &[], false).unwrap();
    assert!(none.is_empty());
    let most = groups(&vec![("a", "b"); MOST_GROUPS], 1);
    let some = turnings(&most, None, None, &BTreeSet::new(), &[], false).unwrap();
    assert!(!some.is_empty());
}

#[test]
fn turnings_come_in_the_order_of_the_products_flips() {
    // Two groups that share nothing whichever way: all four ways, the first
    // group's turning slowest.
    let row = groups(&[("a", "b"), ("c", "d")], 1);
    let ways = turnings(&row, None, None, &BTreeSet::new(), &[], false).unwrap();
    let found: Vec<Vec<bool>> = ways.iter().map(|w| flipped(w)).collect();
    assert_eq!(
        found,
        [[false, false], [false, true], [true, false], [true, true]]
    );
}

#[test]
fn an_empty_row_is_an_index_error_and_a_zip_of_unequal_lengths_a_value_error() {
    let none: Vec<Group> = Vec::new();
    assert_eq!(
        flips(&none, None, None, &BTreeSet::new(), &[], false),
        Err(out_of_range())
    );
    let two = groups(&[("a", "b"), ("b", "c")], 1);
    assert_eq!(
        shared(&two, &[], &marks(&["", ""])),
        Err(Error::Value(
            "zip() argument 3 is longer than arguments 1-2".to_string()
        ))
    );
    assert_eq!(
        shared(&two, &two[..1], &[]),
        Err(Error::Value(
            "zip() argument 3 is longer than arguments 1-2".to_string()
        ))
    );
    let three = groups(&[("a", "b"), ("b", "c"), ("c", "d")], 1);
    assert_eq!(
        shared(&three, &[], &marks(&[""])),
        Err(Error::Value(
            "zip() argument 3 is shorter than arguments 1-2".to_string()
        ))
    );
}

#[test]
fn shared_counts_both_halves_and_the_axis() {
    let left = groups(&[("a", "b"), ("b", "t")], 1);
    assert_eq!(shared(&left, &[], &[]), Ok(1));
    assert_eq!(shared(&left, &left, &[]), Ok(3));
    let mut wider = left.clone();
    wider[1].width = 2000;
    // Neither half shares between widths, nor the axis.
    assert_eq!(shared(&left, &wider, &[]), Ok(1));
    assert_eq!(shared(&left, &wider, &marks(&["~"])), Ok(2));
}

#[test]
fn directions_keep_the_order_that_the_devices_come_in() {
    let mut row = groups(&[("a", "b"), ("c", "c"), ("d", "e")], 3);
    row[0].device = "Z".to_string();
    row[2].flipped = true;
    let images = vec![row[2].clone(), row[0].clone()];
    assert_eq!(
        directions(&row, &images),
        vec![
            ("Z".to_string(), (2 + 1, 6)),
            ("M2".to_string(), (1 + 2, 6))
        ]
    );
}

/// `n` written in decimal, as Python writes an int.
fn decimal(n: &Whole) -> String {
    let mut digits = Vec::new();
    let mut rest = n.clone();
    while !rest.is_zero() {
        let (quotient, digit) = rest.divided(10);
        digits.push(char::from(b'0' + digit as u8));
        rest = quotient;
    }
    if digits.is_empty() {
        return "0".to_string();
    }
    digits.iter().rev().collect()
}

fn whole(n: u128) -> Whole {
    Whole::of((n >> 64) as u64)
        .times(1 << 32)
        .times(1 << 32)
        .plus(&Whole::of(n as u64))
}

/// The odd primes to 101.
const PRIMES: [u64; 25] = [
    3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41, 43, 47, 53, 59, 61, 67, 71, 73, 79, 83, 89, 97,
    101,
];

#[test]
fn whole_numbers_compute_exactly_past_128_bits() {
    let mut random = Random(0x77_686f_6c65);
    for _ in 0..2000 {
        let (a, b) = (random.next(), random.next());
        let (x, y) = (u128::from(a) << 63 | u128::from(b), u128::from(b));
        let m = random.next() >> 1;
        assert_eq!(whole(x).cmp(&whole(y)), x.cmp(&y));
        assert_eq!(
            whole(x).plus(&whole(y)),
            whole(x.wrapping_add(y)).max(whole(x + y))
        );
        assert_eq!(whole(x).minus(&whole(y)), whole(x - y));
        let d = m.max(1);
        let (quotient, rest) = whole(x).divided(d);
        assert_eq!(
            (quotient, u128::from(rest)),
            (whole(x / u128::from(d)), x % u128::from(d))
        );
        assert_eq!(whole(y).times(m), whole(y * u128::from(m)));
    }
    // Past i128: Python's 2 * 3 * 5 * ... * 101.
    let product = lcm(PRIMES.iter().map(|p| 2 * p));
    assert_eq!(decimal(&product), "232862364358497360900063316880507363070");
    assert!(product > whole(i128::MAX as u128));
    assert_eq!(product.minus(&product), Whole::default());
    assert_eq!(decimal(&product.times(0)), "0");
}

#[test]
fn the_scale_is_the_finger_counts_lcm_and_apart_counts_in_it() {
    assert_eq!(lcm([]), Whole::of(1));
    assert_eq!(lcm([4, 6]), Whole::of(12));
    assert_eq!(lcm([4, 0, 6]), Whole::default());
    let mut counts: Totals = [("A".to_string(), (1, 2)), ("B".to_string(), (1, 3))]
        .into_iter()
        .collect();
    let current = vec![
        vec!["A".to_string(), "B".to_string()],
        vec!["A".to_string(), "D".to_string()],
    ];
    let found = scale(&counts, &current);
    assert_eq!(found, Whole::of(6));
    // 1/2 and 1/3 differ by 1/6, one scaled; D has no fingers counted.
    assert_eq!(apart(&counts, &current, &found), (1, Whole::of(1)));
    // A member counted with no fingers makes the scale 0, as math.lcm does,
    // and is left out.
    counts.insert("C".to_string(), (0, 0));
    let current = vec![vec!["A".to_string(), "B".to_string(), "C".to_string()]];
    assert_eq!(scale(&counts, &current), Whole::default());
    assert_eq!(
        apart(&counts, &current, &Whole::default()),
        (0, Whole::default())
    );
}

#[test]
fn a_scale_past_i128_is_exact() {
    // Pairs of 2 * p fingers each, half their sources on the left, beside
    // A and B, 1/2 and 1/3: the scale is 2 * 3 * ... * 101, and the spread
    // A's and B's sixth of it.
    let mut counts: Totals = [("A".to_string(), (1, 2)), ("B".to_string(), (1, 3))]
        .into_iter()
        .collect();
    let mut current = vec![vec!["A".to_string(), "B".to_string()]];
    for p in PRIMES {
        let p = p as i64;
        counts.insert(format!("A{p}"), (p, 2 * p));
        counts.insert(format!("B{p}"), (p, 2 * p));
        current.push(vec![format!("A{p}"), format!("B{p}")]);
    }
    let found = scale(&counts, &current);
    assert_eq!(decimal(&found), "232862364358497360900063316880507363070");
    let (sixth, rest) = found.divided(6);
    assert_eq!(rest, 0);
    assert_eq!(apart(&counts, &current, &found), (1, sixth));
}

/// A plan's rows: a row of transistors `left`, mirrored to `right`, with
/// its options.
fn transistors(left: &[&str], right: Option<&[&str]>, given: &[&str]) -> CellRow {
    CellRow::Transistors(Transistors {
        name: String::new(),
        left: left.iter().map(|n| n.to_string()).collect(),
        right: right.map(|r| r.iter().map(|n| n.to_string()).collect()),
        marks: marks(given),
        sd: Value::from("up"),
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("a.py:3".to_string()),
    })
}

fn taps(net: &str) -> CellRow {
    let mut taps = Taps::on(net);
    taps.source = Some("a.py:4".to_string());
    CellRow::Taps(taps)
}

fn mosfets(given: &[(&str, &str, &str, i32)]) -> Devices {
    given
        .iter()
        .map(|(name, s, d, fingers)| {
            let mut m = mosfet(s, d, 1000);
            m.fingers = *fingers;
            (name.to_string(), m)
        })
        .collect()
}

fn planned(rows: &[CellRow], devices: &Devices, current: &[Vec<String>]) -> Result<Vec<Row>> {
    let sky = fx::tech("sky130A");
    let none = BTreeMap::new();
    plan(
        rows,
        &Given {
            tech: &sky,
            devices,
            net_image: &none,
            device_image: &none,
            matched: &BTreeSet::new(),
            current,
            grounds: &BTreeSet::new(),
        },
    )
}

#[test]
fn rows_are_turned_together_for_the_same_current_direction() {
    // `rows_are_turned_together`'s rows, declared in code: M1 shares x with
    // MA, which leaves it its source on the right; alone in its row, M2
    // turns over to have its source there too.
    let devices = mosfets(&[
        ("MA", "x", "q", 1),
        ("M1", "t", "x", 1),
        ("M2", "t", "y", 1),
    ]);
    let rows = [
        transistors(&["MA", "M1"], None, &[]),
        transistors(&["M2"], None, &[]),
        taps("vss"),
    ];
    let current = vec![vec!["M1".to_string(), "M2".to_string()]];
    let plain = planned(&rows, &devices, &[]).unwrap();
    let turned = planned(&rows, &devices, &current).unwrap();
    let Row::Mos(m2) = &turned[1] else {
        panic!("a transistor row");
    };
    assert_eq!(flipped(&m2.groups), [true]);
    assert_eq!(turned[2], plain[2]);
    let Row::Tap(tap) = &turned[0] else {
        panic!("a tap row");
    };
    assert_eq!(tap.kind, "ptap");
}

#[test]
fn of_ways_together_that_rank_alike_the_first_in_the_products_order_wins() {
    // Two rows, each of a member and a device on one net, which counts no
    // direction: turning either row puts the members' sources on one side,
    // at one cost, a row turned and one group unflipped. Of the product's
    // order, the last row fastest, the first such is the second row's
    // turning, which Python's strict `<` keeps.
    let member =
        |name: &str, flipped: bool| group(name, &mosfet("a", "b", 1000), 1, flipped, false);
    let other = |name: &str, flipped: bool| group(name, &mosfet("c", "c", 1000), 1, flipped, false);
    let row = |groups: Vec<Group>| {
        Row::Mos(MosRow {
            source: None,
            groups,
            symmetric: false,
            images: Vec::new(),
            up: true,
            dummies: 0,
            butted: false,
            marks: Vec::new(),
            uncontacted: Vec::new(),
        })
    };
    let mut planned = vec![
        row(vec![member("M1", false), other("X1", true)]),
        row(vec![member("M2", true), other("X2", false)]),
    ];
    let ways: BTreeMap<usize, Vec<Way>> = [
        (
            0,
            vec![
                (vec![member("M1", false), other("X1", true)], Vec::new()),
                (vec![member("M1", true), other("X1", false)], Vec::new()),
            ],
        ),
        (
            1,
            vec![
                (vec![member("M2", true), other("X2", false)], Vec::new()),
                (vec![member("M2", false), other("X2", true)], Vec::new()),
            ],
        ),
    ]
    .into_iter()
    .collect();
    let current = vec![vec!["M1".to_string(), "M2".to_string()]];
    parallel(&mut planned, &ways, &current);
    let turnings: Vec<Vec<bool>> = planned
        .iter()
        .map(|r| match r {
            Row::Mos(r) => flipped(&r.groups),
            Row::Tap(_) => Vec::new(),
        })
        .collect();
    assert_eq!(turnings, [[false, true], [false, true]]);
}

#[test]
fn planning_refuses_missing_devices_invalid_splits_marks_and_dummies() {
    let devices = mosfets(&[("M1", "a", "b", 2), ("M2", "a", "c", 1)]);
    // A device that the schematic lacks.
    assert_eq!(
        planned(&[transistors(&["M9"], None, &[])], &devices, &[]),
        Err(Error::Rows(
            "M9 is not a MOSFET of the schematic".to_string()
        ))
    );
    // A split that isn't even.
    assert_eq!(
        planned(&[transistors(&["M2", "M2"], None, &[])], &devices, &[]),
        Err(Error::Rows(
            "M2 has 1 fingers, which can't be split evenly between its 2 places in the rows"
                .to_string()
        ))
    );
    // Marks that don't fit the row, as Python's tuple writes them.
    assert_eq!(
        planned(
            &[transistors(&["M1", "M2"], None, &["~", "~"])],
            &devices,
            &[]
        ),
        Err(Error::Rows(
            "a.py:3: its marks are ('~', '~'); a row has one between each two neighbouring \
             devices of its left half, each one of ('', '~', '/', '.'), or none"
                .to_string()
        ))
    );
    // A mirrored row whose images aren't given: Python's KeyError.
    assert_eq!(
        planned(&[transistors(&["M1"], Some(&["M1"]), &[])], &devices, &[]),
        Err(Error::Key("M1".to_string()))
    );
    // A ring around a ring that no tap row is: Python's StopIteration.
    let mut around = Taps::on("vss");
    around.around = "nowhere".to_string();
    assert_eq!(
        planned(
            &[transistors(&["M1"], None, &[]), CellRow::Taps(around)],
            &devices,
            &[]
        ),
        Err(Error::StopIteration)
    );
    // Dummies that are no whole number, by their repr.
    let CellRow::Transistors(mut row) = transistors(&["M1"], None, &[]) else {
        unreachable!();
    };
    row.dummies = Value::Bool(true);
    assert_eq!(
        planned(&[CellRow::Transistors(row)], &devices, &[]),
        Err(Error::Rows(
            "a.py:3: dummies is True; a row's dummies are a whole number from 0, the dummy \
             fingers at each of its ends"
                .to_string()
        ))
    );
}

#[test]
fn a_substrate_tie_of_pmos_rows_is_the_substrates_taps() {
    // A tap row of a ground port that no transistor's bulk is: p-taps,
    // outside the PMOS row's well, where a tap row of no bulk is refused
    // without the port.
    let mut p = mosfet("a", "c", 1000);
    p.polarity = circuit_rust_proto::ledare::Polarity::PMOS.into();
    p.b = "vdd".to_string();
    let devices: Devices = [("P1".to_string(), p)].into();
    let rows = [taps("vss"), taps("vdd"), transistors(&["P1"], None, &[])];
    let sky = fx::tech("sky130A");
    let none = BTreeMap::new();
    let matched = BTreeSet::new();
    let given = |grounds| Given {
        tech: &sky,
        devices: &devices,
        net_image: &none,
        device_image: &none,
        matched: &matched,
        current: &[],
        grounds,
    };
    let grounds: Grounds = ["vss".to_string()].into();
    let found = plan(&rows, &given(&grounds)).unwrap();
    let kinds: Vec<&str> = found
        .iter()
        .filter_map(|r| match r {
            Row::Tap(tap) => Some(tap.kind.as_str()),
            Row::Mos(_) => None,
        })
        .collect();
    // Bottom up: the well's taps, then the tie.
    assert_eq!(kinds, ["ntap", "ptap"]);
    assert_eq!(
        plan(&rows, &given(&BTreeSet::new())),
        Err(Error::Rows(
            "a.py:4: tap(\"vss\") must be the bulk of NMOS or of PMOS transistors in the rows"
                .to_string()
        ))
    );
}

#[test]
fn a_tap_row_of_both_polarities_or_of_a_well_without_pmos_is_refused() {
    let mut devices = mosfets(&[("M1", "a", "b", 1)]);
    let mut p = mosfet("a", "c", 1000);
    p.polarity = circuit_rust_proto::ledare::Polarity::PMOS.into();
    p.b = "vss".to_string();
    devices.insert("P1".to_string(), p);
    let rows = [
        transistors(&["M1"], None, &[]),
        transistors(&["P1"], None, &[]),
        taps("vss"),
    ];
    assert_eq!(
        planned(&rows, &devices, &[]),
        Err(Error::Rows(
            "a.py:4: tap(\"vss\") must be the bulk of NMOS or of PMOS transistors in the rows"
                .to_string()
        ))
    );
    let mut p_only = mosfets(&[]);
    let mut p = mosfet("a", "c", 1000);
    p.polarity = circuit_rust_proto::ledare::Polarity::PMOS.into();
    p.b = "vdd".to_string();
    p_only.insert("P1".to_string(), p);
    p_only.insert("M1".to_string(), mosfet("a", "b", 1000));
    // The well's taps are apart from its PMOS row by an NMOS row.
    let rows = [
        transistors(&["P1"], None, &[]),
        transistors(&["M1"], None, &[]),
        taps("vdd"),
        taps("vss"),
    ];
    assert_eq!(
        planned(&rows, &p_only, &[]),
        Err(Error::Rows(
            "a.py:4: tap(\"vdd\") is a well's tap, but no PMOS row is in its well: put it next \
             to one"
                .to_string()
        ))
    );
}

/// For each odd prime p to 101, a row, `Ap / Bp`, each of 2 * p
/// fingers, its sources half on the left; and every pair asking for the
/// same current direction.
fn coprime() -> (Vec<CellRow>, Devices, Vec<Vec<String>>) {
    let mut devices = Devices::new();
    let mut rows = Vec::new();
    let mut current = Vec::new();
    for p in PRIMES {
        let (a, b) = (format!("A{p}"), format!("B{p}"));
        for (name, s, d) in [(&a, "t", "x"), (&b, "t", "y")] {
            let mut m = mosfet(s, d, 1000);
            m.fingers = 2 * p as i32;
            devices.insert(name.clone(), m);
        }
        rows.push(transistors(&[&a, &b], None, &["/"]));
        current.push(vec![a, b]);
    }
    rows.push(taps("vss"));
    (rows, devices, current)
}

#[test]
fn groups_of_coprime_finger_counts_that_already_agree_keep_their_rows() {
    let (rows, devices, current) = coprime();
    let plain = planned(&rows, &devices, &[]).unwrap();
    assert_eq!(planned(&rows, &devices, &current).unwrap(), plain);
}

#[test]
fn rows_turn_for_a_group_beside_groups_of_coprime_finger_counts() {
    // rows_are_turned_together_for_the_same_current_direction's rows, with
    // the coprime rows beside them: M2 turns over as it does alone, on a scale past
    // i128.
    let (mut rows, mut devices, mut current) = coprime();
    devices.extend(mosfets(&[
        ("MA", "x", "q", 1),
        ("M1", "t", "x", 1),
        ("M2", "t", "y", 1),
    ]));
    rows.insert(0, transistors(&["M2"], None, &[]));
    rows.insert(0, transistors(&["MA", "M1"], None, &[]));
    current.push(vec!["M1".to_string(), "M2".to_string()]);
    let plain = planned(&rows, &devices, &[]).unwrap();
    let turned = planned(&rows, &devices, &current).unwrap();
    let flips_of = |row: &Row| match row {
        Row::Mos(row) => flipped(&row.groups),
        Row::Tap(_) => Vec::new(),
    };
    let last = turned.len() - 1;
    assert_eq!(flips_of(&plain[last - 1]), [false]);
    assert_eq!(flips_of(&turned[last - 1]), [true]);
    assert_eq!(turned[..last - 1], plain[..last - 1]);
    assert_eq!(turned[last], plain[last]);
}

// The rows turned for the same current direction of a group that asks
// for it (`parallel`), on sky130A's MOSFETs: so that a matched group has
// the same fraction of each member's fingers with its source on the left,
// as the matching test measures it, among the ways that share diffusion
// as often as drawn.

/// sky130A's descriptor and rules, which these draw on.
fn sky() -> (pdk_rust_proto::ledare::Pdk, tech::Tech) {
    (fx::descriptor("sky130A"), fx::tech("sky130A"))
}

/// A group that asks for the same current direction, its members in
/// order: Python gave them as sets, whose order the planning doesn't read.
fn asking(a: &str, b: &str) -> Vec<String> {
    let mut found = vec![a.to_string(), b.to_string()];
    found.sort();
    found
}

/// The transistor rows of `picture`, bottom up, turned as `sd` says,
/// planned for the groups of `current`.
fn planned_mos(picture: &str, devices: &Devices, current: &[Vec<String>], sd: &str) -> Vec<MosRow> {
    let rows = fx::picture(picture, Some(sd));
    let (planned, _) = fx::plan_rows(&rows, devices, &[], current).expect("the rows plan");
    fx::mos_rows(&planned)
}

/// The rows of `picture` planned with its mirror images, every row open.
fn plan_picture(picture: &str, devices: &Devices) -> Result<Vec<Row>> {
    fx::plan_rows(&fx::picture(picture, None), devices, &[], &[]).map(|(rows, _)| rows)
}

/// The words of a planning's `RowsError`, which the test expects.
fn refused<T: std::fmt::Debug>(found: Result<T>) -> String {
    match found {
        Err(Error::Rows(words)) => words,
        other => panic!("not a RowsError: {other:?}"),
    }
}

/// `row`, which the test knows is a transistor row.
fn mos_row(row: &Row) -> &MosRow {
    match row {
        Row::Mos(row) => row,
        Row::Tap(row) => panic!("a tap row: {row:?}"),
    }
}

/// By device, its fingers in `rows` with their source on the left, and
/// all of them (`directions`), added up.
fn added_counts(rows: &[MosRow]) -> BTreeMap<String, (i64, i64)> {
    let mut out: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for row in rows {
        for (device, (left, total)) in directions(&row.groups, &row.images) {
            let found = out.entry(device).or_insert((0, 0));
            found.0 += left;
            found.1 += total;
        }
    }
    out
}

/// Counts by device, as a test writes them.
fn by_device(given: &[(&str, (i64, i64))]) -> BTreeMap<String, (i64, i64)> {
    given.iter().map(|(d, c)| (d.to_string(), *c)).collect()
}

/// A fraction, its denominator above 0, which compares and adds exactly,
/// as Python's `Fraction`.
#[derive(Clone, Copy, Debug)]
struct Fraction(i128, i128);

impl Fraction {
    fn plus(self, other: Fraction) -> Fraction {
        Fraction(self.0 * other.1 + other.0 * self.1, self.1 * other.1)
    }

    fn minus(self, other: Fraction) -> Fraction {
        Fraction(self.0 * other.1 - other.0 * self.1, self.1 * other.1)
    }
}

impl PartialEq for Fraction {
    fn eq(&self, other: &Self) -> bool {
        self.0 * other.1 == other.0 * self.1
    }
}

impl PartialOrd for Fraction {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        (self.0 * other.1).partial_cmp(&(other.0 * self.1))
    }
}

/// How far apart the groups of `current` are in the fractions of their
/// members' fingers, by `counts`, that have their source on the left, as
/// the matching test's current direction measures them: how many groups'
/// fractions differ, and the differences, the highest less the lowest,
/// added up. A member with no fingers counted is left out.
fn spread(counts: &BTreeMap<String, (i64, i64)>, current: &[Vec<String>]) -> (i64, Fraction) {
    let (mut differ, mut spread) = (0, Fraction(0, 1));
    for members in current {
        let fractions: Vec<Fraction> = members
            .iter()
            .filter_map(|m| counts.get(m))
            .filter(|(_, total)| *total != 0)
            .map(|&(left, total)| Fraction(i128::from(left), i128::from(total)))
            .collect();
        let Some(&first) = fractions.first() else {
            continue;
        };
        let (mut highest, mut lowest) = (first, first);
        for &f in &fractions {
            if f > highest {
                highest = f;
            }
            if f < lowest {
                lowest = f;
            }
        }
        if highest != lowest {
            differ += 1;
            spread = spread.plus(highest.minus(lowest));
        }
    }
    (differ, spread)
}

/// How many runs of diffusion `row` draws (`building::build_mos`): its
/// shapes of diffusion, regions and channels, joined where they touch,
/// counted apart from what planning says it shares.
fn runs(tech: &tech::Tech, row: &MosRow) -> usize {
    let widths = crate::building::Widths::of(row);
    let drawn =
        crate::building::build_mos(tech, tech::LeastRows::default(), row, &[], &widths, &[])
            .expect("the row draws");
    let mut spans: Vec<(i64, i64)> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "diff")
        .map(|s| (s.rect.x0, s.rect.x1))
        .collect();
    spans.sort();
    let (mut count, mut end) = (0, None::<i64>);
    for (x0, x1) in spans {
        match end {
            Some(e) if x0 <= e => end = Some(e.max(x1)),
            _ => {
                count += 1;
                end = Some(x1);
            }
        }
    }
    count
}

/// Each of `rows` draws as many runs of diffusion as its row of `plain`,
/// and so shares it as often.
fn same_runs(tech: &tech::Tech, rows: &[MosRow], plain: &[MosRow]) {
    let count = |rows: &[MosRow]| rows.iter().map(|r| runs(tech, r)).collect::<Vec<_>>();
    assert_eq!(count(rows), count(plain));
}

/// Whether each pair of neighbouring fingers of `row`, left to right, is
/// joined by its diffusion as building draws it (`building::build_mos`): a
/// region of its diffusion on a net touches both channels, `diff` without a
/// net.
fn joined(tech: &tech::Tech, row: &MosRow) -> Vec<bool> {
    let widths = crate::building::Widths::of(row);
    let drawn =
        crate::building::build_mos(tech, tech::LeastRows::default(), row, &[], &widths, &[])
            .expect("the row draws");
    let mut channels: Vec<geometry::Rect> = drawn
        .shapes
        .iter()
        .filter(|s| s.layer == "diff" && s.net.is_empty())
        .map(|s| s.rect)
        .collect();
    channels.sort_by_key(|r| r.x0);
    channels
        .windows(2)
        .map(|pair| {
            drawn
                .shapes
                .iter()
                .filter(|s| s.layer == "diff" && !s.net.is_empty())
                .any(|s| s.rect.touches(&pair[0]) && s.rect.touches(&pair[1]))
        })
        .collect()
}

/// Whether each pair of neighbouring fingers of `row`, left to right,
/// shares its diffusion as `mos::shares` says of neighbouring groups, by
/// the marks between them: a group's own fingers always, and a dummy with
/// its neighbour; a mirrored row's right half as its images, mirrored; and
/// its halves at the axis where both end on one net, with fingers of one
/// width.
fn sharing(row: &MosRow) -> Vec<bool> {
    let mark = |k: usize| row.marks.get(k).map_or("", String::as_str);
    let half = |groups: &[Group]| -> Vec<bool> {
        let mut pairs = Vec::new();
        for (k, group) in groups.iter().enumerate() {
            if k > 0 {
                pairs.push(mos::shares(&groups[k - 1], group, mark(k - 1)).expect("its regions"));
            }
            pairs.extend(std::iter::repeat_n(true, (group.fingers - 1) as usize));
        }
        pairs
    };
    let dummies = std::iter::repeat_n(true, row.dummies as usize);
    let mut found: Vec<bool> = dummies.clone().collect();
    found.extend(half(&row.groups));
    if row.symmetric {
        let (last, image) = (
            &row.groups[row.groups.len() - 1],
            &row.images[row.images.len() - 1],
        );
        found.push(
            last.last().expect("its regions") == image.last().expect("its regions")
                && last.width == image.width,
        );
        found.extend(half(&row.images).into_iter().rev());
    }
    found.extend(dummies);
    found
}

/// Building draws each row's neighbours in one run of diffusion where they
/// share it, and apart where they don't, as `mos::shares` says by the
/// marks between them: on each PDK, of rows/testing.py's pictures and
/// random pictures, and of rows_check_test.py's `marked`, whose sharing
/// marks join neighbours of two widths, stepped, in a row and across the
/// axis, and whose break keeps two of one width apart. fingers_test.py
/// reads the runs from the drawing, as the crate draws them.
#[test]
fn the_rows_draw_their_runs_where_their_neighbours_share() {
    let marked = fx::devices([
        ("M1", fx::mosfet("m1", "a", 2000, "g1", "vss", 1)),
        ("M2", fx::mosfet("c", "m1", 1000, "g2", "vss", 1)),
        ("M3", fx::mosfet("e", "m2", 1000, "g3", "vss", 2)),
        ("M4", fx::mosfet("f", "m2", 3000, "g3", "vss", 2)),
        ("M5", fx::mosfet("q", "p", 1000, "g5", "vss", 1)),
        ("M6", fx::mosfet("r", "q", 1000, "g6", "vss", 1)),
        ("M7", fx::mosfet("n1", "x1", 1000, "h", "vss", 1)),
        ("M8", fx::mosfet("t", "n1", 2000, "k", "vss", 1)),
        ("M9", fx::mosfet("t", "n2", 2000, "k", "vss", 1)),
        ("M10", fx::mosfet("n2", "x2", 1000, "h", "vss", 1)),
    ]);
    for name in fx::PDKS {
        let pdk = fx::descriptor(name);
        let tech = fx::tech(name);
        let mut cases: Vec<(String, String, Devices)> = fx::pictures(&pdk)
            .into_iter()
            .map(|(case, picture, devices)| (case.to_string(), picture.to_string(), devices))
            .collect();
        cases.push((
            "marked".to_string(),
            "tap vss\nM1 ~ M2\nM3 ~ M4\ntap vss\nM5 / M6\nM7 ~ M8 | M9 ~ M10\ntap vss".to_string(),
            marked.clone(),
        ));
        for (case, picture, drawn) in random_pictures(name) {
            let given: Vec<(&str, &str, &str, &str, i32)> = drawn
                .iter()
                .map(|(n, d, g, s, f)| (n.as_str(), *d, *g, *s, *f))
                .collect();
            cases.push((case, picture, fx::nmos(&pdk, &given)));
        }
        let (mut rows, mut pairs, mut apart, mut stepped) = (0, 0, 0, 0);
        for (case, picture, devices) in &cases {
            let declared = fx::picture(picture, Some("up"));
            let Ok((planned, _)) = fx::plan_rows(&declared, devices, &[], &[]) else {
                continue;
            };
            for row in fx::mos_rows(&planned) {
                let expected = sharing(&row);
                assert_eq!(joined(&tech, &row), expected, "{name}, {case}: {row:?}");
                rows += 1;
                pairs += expected.len();
                apart += expected.iter().filter(|&&shared| !shared).count();
                let widths: Vec<i64> = row.groups.iter().map(|g| g.width).collect();
                stepped += usize::from(widths.windows(2).any(|w| w[0] != w[1]));
            }
        }
        // Every kind of neighbour is among them.
        assert!(
            rows > 300 && apart > 0 && stepped > 0,
            "{name}: {rows} rows, {pairs} pairs"
        );
    }
}

/// A pair on a tail, each of `fingers` fingers.
fn quad(pdk: &pdk_rust_proto::ledare::Pdk, fingers: i32) -> Devices {
    fx::nmos(
        pdk,
        &[
            ("M1", "outn", "inp", "tail", fingers),
            ("M2", "outp", "inn", "tail", fingers),
        ],
    )
}

/// `M1 M2 | M1 M2`, three fingers a place: `flips` shares the tail between
/// M1 and M2 in each half, so that M1 has 2 of its 6 sources on the left
/// and M2 4. Turning both halves over would share it once, at the axis, a
/// run of diffusion more, so the row is kept, and the check shows the
/// shortfall. With a `/` between M1 and M2, which gives up sharing there,
/// the rows turn M1 over too, to share the tail at the axis, 3 of 6 each,
/// as many runs as `flips`'s.
#[test]
fn a_quad_that_would_share_less_is_kept() {
    let (pdk, tech) = sky();
    let pair = [asking("M1", "M2")];
    let picture = "M1 M2 | M1 M2\ntap vss";
    let plain = planned_mos(picture, &quad(&pdk, 6), &[], "up");
    assert_eq!(
        added_counts(&plain),
        by_device(&[("M1", (2, 6)), ("M2", (4, 6))])
    );
    assert_eq!(planned_mos(picture, &quad(&pdk, 6), &pair, "up"), plain);
    assert_eq!(runs(&tech, &plain[0]), 2);
    let marked = "M1 / M2 | M1 / M2\ntap vss";
    let plain = planned_mos(marked, &quad(&pdk, 6), &[], "up");
    assert_eq!(
        added_counts(&plain),
        by_device(&[("M1", (4, 6)), ("M2", (2, 6))])
    );
    let rows = planned_mos(marked, &quad(&pdk, 6), &pair, "up");
    assert_eq!(
        added_counts(&rows),
        by_device(&[("M1", (3, 6)), ("M2", (3, 6))])
    );
    assert_eq!(
        regions(&rows[0].groups),
        [
            ["outn", "tail", "outn", "tail"],
            ["outp", "tail", "outp", "tail"]
        ]
    );
    same_runs(&tech, &rows, &plain);
    assert_eq!(runs(&tech, &rows[0]), 3);
}

/// The transistors of `rows_are_turned_together`.
const TOGETHER: [(&str, &str, &str, &str, i32); 3] = [
    ("MA", "q", "a", "x", 1),
    ("M1", "x", "g", "t", 1),
    ("M2", "y", "g", "t", 1),
];

/// M1 shares x with MA, which leaves it its source on the right; alone in
/// its row, M2 turns over to have its source there too.
#[test]
fn rows_are_turned_together() {
    let (pdk, tech) = sky();
    let devices = fx::nmos(&pdk, &TOGETHER);
    let picture = "MA M1\nM2\ntap vss";
    let plain = planned_mos(picture, &devices, &[], "up");
    assert_eq!(
        added_counts(&plain),
        by_device(&[("MA", (0, 1)), ("M1", (0, 1)), ("M2", (1, 1))])
    );
    let rows = planned_mos(picture, &devices, &[asking("M1", "M2")], "up");
    assert_eq!(
        added_counts(&rows),
        by_device(&[("MA", (0, 1)), ("M1", (0, 1)), ("M2", (0, 1))])
    );
    same_runs(&tech, &rows, &plain);
    // MA's row, which already has M1's source where M2's goes, is kept.
    assert_eq!(rows[1], plain[1]);
}

/// For each odd prime p to 101, a row `Ap / Bp` of 2 * p fingers each, half
/// their sources on the left, every pair asking: the rows are kept, though
/// the scale of the fractions, 2 * 3 * ... * 101, passes a signed 128-bit
/// int. Beside them, `rows_are_turned_together`'s rows turn as they do
/// alone.
#[test]
fn finger_counts_whose_scale_passes_a_signed_128_bit_int() {
    let (pdk, _) = sky();
    let primes: Vec<u64> = (3..102u64)
        .step_by(2)
        .filter(|p| (3..*p).step_by(2).all(|k| p % k != 0))
        .collect();
    assert_eq!(primes, PRIMES);
    let names: Vec<(String, String)> = primes
        .iter()
        .map(|p| (format!("A{p}"), format!("B{p}")))
        .collect();
    let mut pairs: Vec<(&str, &str, &str, &str, i32)> = Vec::new();
    for ((a, b), p) in names.iter().zip(&primes) {
        let fingers = 2 * *p as i32;
        pairs.push((a, "x", "g", "t", fingers));
        pairs.push((b, "y", "g", "t", fingers));
    }
    let lines: Vec<String> = names.iter().map(|(a, b)| format!("{a} / {b}")).collect();
    let picture = format!("{}\ntap vss", lines.join("\n"));
    let mut current: Vec<Vec<String>> = names.iter().map(|(a, b)| asking(a, b)).collect();
    let devices = fx::nmos(&pdk, &pairs);
    let plain = planned_mos(&picture, &devices, &[], "up");
    assert_eq!(planned_mos(&picture, &devices, &current, "up"), plain);
    pairs.extend(TOGETHER);
    let devices = fx::nmos(&pdk, &pairs);
    let picture = format!("MA M1\nM2\n{picture}");
    let plain = planned_mos(&picture, &devices, &[], "up");
    current.push(asking("M1", "M2"));
    let rows = planned_mos(&picture, &devices, &current, "up");
    let n = rows.len();
    assert_eq!(
        added_counts(&rows[n - 2..]),
        by_device(&[("MA", (0, 1)), ("M1", (0, 1)), ("M2", (0, 1))])
    );
    assert_eq!(rows[..n - 2], plain[..n - 2]);
    assert_eq!(rows[n - 1], plain[n - 1]);
    assert_ne!(rows[n - 2], plain[n - 2]);
}

/// Rows are turned only for a group that asks, where its fractions differ
/// and turning makes them nearer: not for a group that doesn't ask, nor a
/// common centroid that shares its diffusion, whose members already have
/// half each way, nor a plain mirrored pair of three fingers each, whose
/// image has its fingers turned the other way whatever the turning, nor
/// ABAB of a finger a place, which shares its tail twice only one way.
#[test]
fn rows_that_need_no_turning_or_cant_be_turned_are_kept() {
    let (pdk, _) = sky();
    let cases = [
        (
            "not asked",
            "M1 / M2 | M1 / M2\ntap vss",
            6,
            asking("M2", "M9"),
        ),
        (
            "common centroid",
            "M1 M2 M2 M1\ntap vss",
            2,
            asking("M1", "M2"),
        ),
        ("plain mirrored", "M1 | M2\ntap vss", 3, asking("M1", "M2")),
        ("ABAB", "M1 M2 M1 M2\ntap vss", 2, asking("M1", "M2")),
    ];
    for (name, picture, fingers, current) in &cases {
        let devices = quad(&pdk, *fingers);
        let plain = planned_mos(picture, &devices, &[], "up");
        let asked = planned_mos(picture, &devices, std::slice::from_ref(current), "up");
        assert_eq!(asked, plain, "{name}");
    }
    let counted =
        |k: usize| added_counts(&planned_mos(cases[k].1, &quad(&pdk, cases[k].2), &[], "up"));
    assert_eq!(counted(1), by_device(&[("M1", (1, 2)), ("M2", (1, 2))]));
    assert_eq!(counted(2), by_device(&[("M1", (1, 3)), ("M2", (2, 3))]));
    assert_eq!(counted(3), by_device(&[("M1", (0, 2)), ("M2", (2, 2))]));
}

/// A row turned over, its sources and drains down, keeps its left and
/// right, so the rows turn its groups as they do the row's upright and
/// only `up` differs.
#[test]
fn rows_turned_over_are_turned_alike() {
    let (pdk, _) = sky();
    let picture = "M1 / M2 | M1 / M2\ntap vss";
    let pair = [asking("M1", "M2")];
    let [up]: [MosRow; 1] = planned_mos(picture, &quad(&pdk, 6), &pair, "up")
        .try_into()
        .expect("one row");
    let [down]: [MosRow; 1] = planned_mos(picture, &quad(&pdk, 6), &pair, "down")
        .try_into()
        .expect("one row");
    assert!(!down.up);
    let mut turned = down.clone();
    turned.up = true;
    assert_eq!(turned, up);
    assert_eq!(
        added_counts(&[down]),
        by_device(&[("M1", (3, 6)), ("M2", (3, 6))])
    );
}

/// A random picture's transistor: (name, drain, gate, source, fingers), as
/// `fx::nmos` takes it.
type Drawn = (String, &'static str, &'static str, &'static str, i32);

/// Nets of random pictures: pairs that mirror to each other, then nets
/// that are their own images, in testing.py's order.
const NETS: [&str; 8] = ["p", "q", "r", "s", "u", "w", "t", "vss"];

/// The net of a terminal's image: mostly `net`'s mirror image.
fn image_of(rng: &mut PyRandom, net: &'static str) -> &'static str {
    if rng.random() < 0.1 {
        return rng.choice(&NETS);
    }
    match net {
        "p" => "q",
        "q" => "p",
        "r" => "s",
        "s" => "r",
        "u" => "w",
        "w" => "u",
        own => own,
    }
}

/// A picture of two to `most` rows of NMOS transistors above a tap row
/// (and below another, if `tap_above`), each row mirrored or not, of one
/// finger or two, on random nets, with its transistors, drawn as
/// testing.py's `random_picture` draws it, draw for draw.
fn random_picture(rng: &mut PyRandom, most: u32, tap_above: bool) -> (String, Vec<Drawn>) {
    let mut devices: Vec<Drawn> = Vec::new();
    let mut lines: Vec<String> = if tap_above {
        vec!["tap vss".to_string()]
    } else {
        Vec::new()
    };
    for _ in 0..rng.randint(2, most) {
        if rng.random() < 0.6 {
            let (mut left, mut right) = (Vec::new(), Vec::new());
            for k in 0..rng.randint(1, 2) {
                let (d, g, s) = (rng.choice(&NETS), rng.choice(&NETS), rng.choice(&NETS));
                let fingers = rng.randint(1, 2) as i32;
                let name = format!("M{}", devices.len());
                if k == 0 && rng.random() < 0.15 {
                    devices.push((name.clone(), d, g, s, 2 * fingers));
                    left.push(name.clone());
                    right.push(name);
                    continue;
                }
                devices.push((name.clone(), d, g, s, fingers));
                let other = format!("M{}", devices.len());
                let d2 = image_of(rng, d);
                let g2 = image_of(rng, g);
                let s2 = image_of(rng, s);
                devices.push((other.clone(), d2, g2, s2, fingers));
                left.push(name);
                right.push(other);
            }
            right.reverse();
            lines.push(format!("{} | {}", left.join(" "), right.join(" ")));
        } else {
            let name = format!("M{}", devices.len());
            let (d, g, s) = (rng.choice(&NETS), rng.choice(&NETS), rng.choice(&NETS));
            let fingers = rng.randint(1, 2) as i32;
            devices.push((name.clone(), d, g, s, fingers));
            lines.push(name);
        }
    }
    lines.push("tap vss".to_string());
    let used: BTreeSet<&str> = devices.iter().flat_map(|d| [d.1, d.2, d.3]).collect();
    // Some of the nets were drawn as ports, which nothing reads now; the
    // draws stay, so that each seed gives the pictures that it gave.
    for _ in &used {
        rng.random();
    }
    (lines.join("\n"), devices)
}

/// The random pictures of testing.py's `RANDOM_FAMILIES` on PDK `name`, by
/// name ("random 17", "tall 4"), each with its transistors.
fn random_pictures(name: &str) -> Vec<(String, String, Vec<Drawn>)> {
    let mut found = Vec::new();
    for (family, count, seed, most, tap_above) in [
        ("random", 300, name.to_string(), 4, false),
        ("tall", 100, format!("{name} tall"), 6, true),
    ] {
        let mut rng = PyRandom::new(&seed);
        for k in 0..count {
            let (picture, devices) = random_picture(&mut rng, most, tap_above);
            found.push((format!("{family} {k}"), picture, devices));
        }
    }
    found
}

/// CPython's wrapper rules evaluated on raw MT19937 words. Sharing only
/// bits(32), held independently by the seed/refill anchors below, keeps an
/// error in PyRandom's random/randint/choice out of the picture oracle.
struct PictureDraws(PyRandom);

impl PictureDraws {
    fn fraction(&mut self) -> f64 {
        // CPython random(): 27 high bits then 26 high bits, an exact
        // 53-bit integer divided by 2^53. Neither wrapper is called here.
        let high = u64::from(self.0.bits(32) >> 5);
        let low = u64::from(self.0.bits(32) >> 6);
        ((high << 26) | low) as f64 / ((1u64 << 53) as f64)
    }

    fn index(&mut self, count: u32) -> u32 {
        // CPython _randbelow(n) uses bit_length(n), including at powers
        // of two and n=1, and rejects equality as well as larger draws.
        let bits = u32::BITS - count.leading_zeros();
        loop {
            let drawn = self.0.bits(32) >> (32 - bits);
            if drawn < count {
                return drawn;
            }
        }
    }

    fn inclusive(&mut self, low: u32, high: u32) -> u32 {
        // [low,high] has high-low+1 indices; high is included.
        low + self.index(high - low + 1)
    }

    fn net(&mut self) -> &'static str {
        NETS[self.index(NETS.len() as u32) as usize]
    }
}

/// Check each construction rule with the independent wrapper arithmetic
/// above. No expected picture is generated by this checker.
fn check_random_picture(
    rng: &mut PictureDraws,
    most: u32,
    tap_above: bool,
    picture: &str,
    devices: &[Drawn],
) {
    let lines: Vec<&str> = picture.lines().collect();
    let rows = rng.inclusive(2, most) as usize;
    // One bottom tap, and one top tap only for the tall family.
    assert_eq!(lines.len(), rows + 1 + usize::from(tap_above));
    assert_eq!(lines.last(), Some(&"tap vss"));
    if tap_above {
        assert_eq!(lines[0], "tap vss");
    }
    let mut at = 0;
    for line in &lines[usize::from(tap_above)..usize::from(tap_above) + rows] {
        let mirrored = rng.fraction() < 0.6;
        assert_eq!(line.contains('|'), mirrored);
        let groups = if mirrored { rng.inclusive(1, 2) } else { 1 };
        let halves: Vec<Vec<&str>> = line
            .split('|')
            .map(|half| half.split_whitespace().collect())
            .collect();
        assert_eq!(halves[0].len(), groups as usize);
        if mirrored {
            assert_eq!(halves[1].len(), groups as usize);
        }
        for k in 0..groups as usize {
            // The declaration order is drain, gate, source, then fingers.
            // Distinct net draws make a d/g swap observable across the corpus.
            let d = rng.net();
            let g = rng.net();
            let source = rng.net();
            let fingers = rng.inclusive(1, 2) as i32;
            let shared = mirrored && k == 0 && rng.fraction() < 0.15;
            let name = format!("M{at}");
            assert_eq!(halves[0][k], name);
            assert_eq!(
                devices[at],
                (
                    name.clone(),
                    d,
                    g,
                    source,
                    if shared { 2 * fingers } else { fingers }
                )
            );
            at += 1;
            if mirrored {
                // Right partners appear in reverse group order around the axis.
                // A shared first group reuses the device and doubles its fingers.
                let right = halves[1][groups as usize - 1 - k];
                if shared {
                    assert_eq!(right, name);
                } else {
                    // Adjacent entries of NETS form the three mirror pairs;
                    // t and vss are their own images. Each terminal first draws
                    // the 10% exception coin, and only then its optional net.
                    let mut image = |net| {
                        if rng.fraction() < 0.1 {
                            rng.net()
                        } else {
                            let i = NETS.iter().position(|&n| n == net).expect("a net");
                            NETS[if i < 6 { i ^ 1 } else { i }]
                        }
                    };
                    let expected = (format!("M{at}"), image(d), image(g), image(source), fingers);
                    assert_eq!(right, expected.0);
                    assert_eq!(devices[at], expected);
                    at += 1;
                }
            }
        }
    }
    assert_eq!(devices.len(), at);
    // Port decisions consume one random() per distinct used net, even though
    // no port text remains. Omitting these draws changes the next picture.
    let used: BTreeSet<_> = devices.iter().flat_map(|d| [d.1, d.2, d.3]).collect();
    for _ in used {
        rng.fraction();
    }
}

#[test]
fn seeded_pictures_keep_random_draws_and_generated_device_order() {
    // CPython v3.12.0 Lib/random.py's string seed is the big-endian integer
    // of UTF-8 bytes followed by SHA-512(bytes); _randommodule.c splits it
    // into low 32-bit words and applies MT19937 init_by_array and tempering.
    // Let W_i be those words for "sky130A". The first calls below use
    // W0=4248315071, W1=1174481913: ((W0>>5)*2^26+(W1>>6))/2^53
    // = 8909362401117359/2^53, an exactly representable 53-bit fraction.
    // W2=356003130: W2>>30=0, so randint returns 2+0=2.
    // W3=2877510460 is the next full word. For choice, W4=1442458405:
    // W4>>28=5 is below 8, so select index 5, 'f'.
    let mut rng = PyRandom::new("sky130A");
    assert_eq!(rng.random(), 0.9891379272450161);
    assert_eq!(rng.randint(2, 4), 2);
    assert_eq!(rng.bits(32), 2877510460);
    assert_eq!(rng.choice(&['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h']), 'f');
    // Anchor each family's distinct string seed and the first state refill.
    // W0=T(twist(init_by_array(key))[0]); W624=T(twist(twist(initial))[0]),
    // where key is UTF-8||SHA-512 split into low words, and T is the four
    // xor/shift/mask tempering steps of CPython's genrand_uint32. These
    // recurrence values prevent the rule checker below from validating a
    // generator that silently substitutes one seed for another or reuses
    // the first 624 words forever.
    for (seed, first, refilled) in [
        ("sky130A", 4248315071, 4250718175),
        ("sky130A tall", 2506668760, 2938457402),
        ("gf180mcuD", 1301691001, 1959839742),
        ("gf180mcuD tall", 3161824609, 708937023),
    ] {
        let mut stream = PyRandom::new(seed);
        assert_eq!(stream.bits(32), first, "{seed}, W0");
        for _ in 1..624 {
            stream.bits(32);
        }
        assert_eq!(stream.bits(32), refilled, "{seed}, W624");
    }
    for pdk in ["sky130A", "gf180mcuD"] {
        let found = random_pictures(pdk);
        // Each PDK has 300 ordinary pictures then 100 tall ones: 300+100=400.
        assert_eq!(found.len(), 400);
        for (offset, family, count, seed, most, tap_above) in [
            (0, "random", 300, pdk.to_string(), 4, false),
            (300, "tall", 100, format!("{pdk} tall"), 6, true),
        ] {
            let mut replay = PictureDraws(PyRandom::new(&seed));
            for k in 0..count {
                let (name, picture, devices) = &found[offset + k];
                assert_eq!(name, &format!("{family} {k}"));
                check_random_picture(&mut replay, most, tap_above, picture, devices);
            }
        }
    }
}

/// The random pictures on sky130A, every pair of mirror images a group
/// that asks, and each device with the one two after it in the picture's
/// names: each row draws as many runs of diffusion as `flips` turns it, or
/// fewer, where a turning shares the axis on a net that isn't its own
/// image, which `flips` doesn't count; the groups' fractions are never
/// further apart than `flips` turns them; and where they are the same
/// already, the rows are `flips`'s.
#[test]
fn random_pictures_turn_for_the_same_current_direction() {
    let (pdk, tech) = sky();
    let mut turned = 0;
    for (name, picture, drawn) in random_pictures("sky130A") {
        let given: Vec<(&str, &str, &str, &str, i32)> = drawn
            .iter()
            .map(|(n, d, g, s, f)| (n.as_str(), *d, *g, *s, *f))
            .collect();
        let devices = fx::nmos(&pdk, &given);
        let rows = fx::picture(&picture, None);
        let (device_image, net_image) =
            crate::mirroring::mirror_map(&rows, &devices).unwrap_or_else(|e| panic!("{name}: {e}"));
        // The mirror images, which no turning moves, and each device with
        // the one two after it, of its row or another.
        let mut current: Vec<Vec<String>> = device_image
            .iter()
            .filter(|(a, b)| a < b)
            .map(|(a, b)| asking(a, b))
            .collect();
        for k in 0..devices.len() {
            current.push(asking(&format!("M{k}"), &format!("M{}", k + 2)));
        }
        let device_image = fx::images_of(device_image);
        let net_image = fx::images_of(net_image);
        let sky = fx::tech("sky130A");
        let none = BTreeSet::new();
        let plan_for = |current: &[Vec<String>]| {
            plan(
                &rows,
                &Given {
                    tech: &sky,
                    devices: &devices,
                    net_image: &net_image,
                    device_image: &device_image,
                    matched: &none,
                    current,
                    grounds: &BTreeSet::new(),
                },
            )
        };
        let plain = match plan_for(&[]) {
            Ok(plain) => plain,
            Err(Error::Rows(_)) => continue,
            Err(other) => panic!("{name}: {other:?}"),
        };
        let asked = plan_for(&current).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(asked.len(), plain.len(), "{name}");
        for (p, a) in plain.iter().zip(&asked) {
            // A transistor row that the asking changed stays a transistor
            // row, which draws as many runs of diffusion as it did, or
            // fewer.
            if let Row::Mos(p) = p
                && Row::Mos(p.clone()) != *a
            {
                let Row::Mos(a) = a else {
                    panic!("{name}: a transistor row planned as {a:?}");
                };
                assert!(runs(&tech, a) <= runs(&tech, p), "{name}");
            }
        }
        let before = spread(&added_counts(&fx::mos_rows(&plain)), &current);
        let after = spread(&added_counts(&fx::mos_rows(&asked)), &current);
        assert!(
            after.0 < before.0 || (after.0 == before.0 && after.1 <= before.1),
            "{name}: {after:?} after, {before:?} before"
        );
        if before.0 == 0 && before.1 == Fraction(0, 1) {
            assert_eq!(asked, plain, "{name}");
        }
        turned += usize::from(asked != plain);
    }
    // Some of them are turned.
    assert!(turned > 0);
}

// The planning of pictures' rows and of rows declared in code: the rows
// bottom up and turned as declared, fingers split between places,
// marks, a mirrored row's images, taps' kinds and wells, and what the
// planning refuses, with the words that it refuses them in.

/// MOSFETs as testing.py's `mosfet` makes them: (name, source, drain,
/// gate, width, fingers) each.
fn made(given: &[(&'static str, &str, &str, &str, i64, i32)]) -> Devices {
    fx::devices(
        given.iter().map(|&(name, s, d, g, width, fingers)| {
            (name, fx::mosfet(s, d, width, g, "vss", fingers))
        }),
    )
}

/// sky130A's M1 of four fingers, two a multiplier.
fn four_fingers(pdk: &pdk_rust_proto::ledare::Pdk) -> Devices {
    fx::devices([(
        "M1",
        fx::nfet(pdk, (2000, 150, 2, 2), ("d", "g", "vss", "vss")),
    )])
}

/// A row of transistors declared in code.
fn declared(left: &[&str], right: Option<&[&str]>, sd: Value, given: &[&str]) -> Transistors {
    Transistors {
        name: String::new(),
        left: left.iter().map(|n| n.to_string()).collect(),
        right: right.map(|r| r.iter().map(|n| n.to_string()).collect()),
        marks: marks(given),
        sd,
        dummies: Value::Int(0),
        butted: Value::Bool(false),
        source: Some("a.py:3".to_string()),
    }
}

/// `rows` planned with the images given.
fn plan_with(
    rows: &[CellRow],
    devices: &Devices,
    net_image: &BTreeMap<String, String>,
    device_image: &BTreeMap<String, String>,
) -> Result<Vec<Row>> {
    let sky = fx::tech("sky130A");
    plan(
        rows,
        &Given {
            tech: &sky,
            devices,
            net_image,
            device_image,
            matched: &BTreeSet::new(),
            current: &[],
            grounds: &BTreeSet::new(),
        },
    )
}

/// `rows` planned with their mirror images (`mirror_map`).
fn plan_mapped(rows: &[CellRow], devices: &Devices) -> Result<Vec<Row>> {
    fx::plan_rows(rows, devices, &[], &[]).map(|(rows, _)| rows)
}

#[test]
fn rows_are_bottom_up_and_keep_their_sources() {
    let (pdk, _) = sky();
    let planned = plan_picture("tap vdd\nMP\nMN\ntap vss", &fx::inverter(&pdk, 1)).unwrap();
    let found: Vec<(Option<String>, String)> = planned
        .iter()
        .map(|row| match row {
            Row::Tap(row) => (row.source.clone(), row.net.clone()),
            Row::Mos(row) => (row.source.clone(), row.groups[0].device.clone()),
        })
        .collect();
    let line = |n: &str, what: &str| (Some(format!("line {n}")), what.to_string());
    assert_eq!(
        found,
        [
            line("4", "vss"),
            line("3", "MN"),
            line("2", "MP"),
            line("1", "vdd")
        ]
    );
}

/// Sources and drains up for "up", and down for "down".
#[test]
fn rows_are_turned_as_the_plan_says() {
    let (pdk, _) = sky();
    let devices = fx::inverter(&pdk, 1);
    let rows = [
        CellRow::Taps(Taps::on("vdd")),
        CellRow::Transistors(declared(&["MP"], None, Value::from("up"), &[])),
        CellRow::Transistors(declared(&["MN"], None, Value::from("down"), &[])),
        CellRow::Taps(Taps::on("vss")),
    ];
    let (_, image) = crate::mirroring::mirror_map(&rows, &devices).unwrap();
    let planned = plan_with(&rows, &devices, &fx::images_of(image), &BTreeMap::new()).unwrap();
    let ups: Vec<bool> = fx::mos_rows(&planned).iter().map(|r| r.up).collect();
    assert_eq!(ups, [false, true]);
}

#[test]
fn fingers_are_split_between_places() {
    let (pdk, _) = sky();
    let planned = plan_picture("M1 M1\ntap vss", &four_fingers(&pdk)).unwrap();
    let fingers: Vec<i64> = mos_row(&planned[1])
        .groups
        .iter()
        .map(|g| g.fingers)
        .collect();
    assert_eq!(fingers, [2, 2]);
}

/// M0's places on both sides of the axis and M1's on two lines each get
/// their share of its four fingers.
#[test]
fn fingers_are_split_across_lines_and_the_axis() {
    let devices = made(&[
        ("M0", "vss", "t", "g", 1000, 4),
        ("M1", "t", "o", "g", 1000, 4),
    ]);
    let planned = plan_picture("M1\nM1\nM0 | M0\ntap vss", &devices).unwrap();
    let tail = mos_row(&planned[1]);
    let fingers: Vec<i64> = tail
        .groups
        .iter()
        .chain(&tail.images)
        .map(|g| g.fingers)
        .collect();
    assert_eq!(fingers, [2, 2]);
    let fingers: Vec<i64> = planned[2..]
        .iter()
        .flat_map(|row| mos_row(row).groups.iter().map(|g| g.fingers))
        .collect();
    assert_eq!(fingers, [2, 2]);
}

#[test]
fn a_rows_marks_reach_its_plan() {
    let devices = made(&[
        ("M1", "a", "y", "g", 1000, 1),
        ("M2", "y", "b", "g", 2000, 1),
        ("M3", "b", "c", "g", 1000, 1),
    ]);
    let planned = plan_picture("M1 ~ M2 / M3\ntap vss", &devices).unwrap();
    let row = mos_row(&planned[1]);
    assert_eq!(row.marks, ["~", "/"]);
    assert_eq!(regions(&row.groups), [["a", "y"], ["y", "b"], ["b", "c"]]);
}

/// M1 and M2 have no net in common; M3's two fingers end on one net either
/// way, which a mark on each side of it can't both share.
#[test]
fn a_sharing_mark_that_no_turning_meets() {
    let devices = made(&[
        ("M1", "a", "b", "g", 1000, 1),
        ("M2", "c", "d", "g", 1000, 1),
        ("M3", "b", "c", "g", 1000, 2),
    ]);
    assert_eq!(
        refused(plan_picture("M1 ~ M2\ntap vss", &devices)),
        "line 1: M1 ~ M2: no way of turning the row's devices puts one net between M1 and M2, \
         so they can't share diffusion there: M1's ends are on a and b, M2's on c and d"
    );
}

/// M3 ~ M2 alone could share c, but M1 ~ M3 puts M3's ends on b, and M0 ~
/// M1 ~ M3 the same: the refusal names the marks that pin it.
#[test]
fn a_sharing_mark_that_the_marks_before_it_rule_out() {
    let devices = made(&[
        ("M0", "z", "a", "g", 1000, 1),
        ("M1", "a", "b", "g", 1000, 1),
        ("M2", "c", "d", "g", 1000, 1),
        ("M3", "b", "c", "g", 1000, 2),
    ]);
    for (row, chain) in [
        ("M1 ~ M3 ~ M2", "M1 ~ M3"),
        ("M0 ~ M1 ~ M3 ~ M2", "M0 ~ M1 ~ M3"),
        ("M0 / M1 ~ M3 ~ M2", "M1 ~ M3"),
    ] {
        assert_eq!(
            refused(plan_picture(&format!("{row}\ntap vss"), &devices)),
            format!(
                "line 1: M3 ~ M2: no way of turning the row's devices puts one net between M3 \
                 and M2, so they can't share diffusion there: {chain} puts M3's end beside M2 \
                 on b, and M2's ends are on c and d"
            ),
            "{row}"
        );
    }
}

/// M9's source and drain are the other way round from M8's, its image:
/// turned as M7 ~ M8 shares n1, M9 and M10 face each other on t and n2, so
/// the right half's mark can't hold.
#[test]
fn a_mirrored_rows_images_that_a_sharing_mark_cant_join() {
    let devices = made(&[
        ("M7", "x1", "n1", "g", 1000, 1),
        ("M8", "n1", "t", "g", 2000, 1),
        ("M9", "t", "n2", "g", 2000, 1),
        ("M10", "x2", "n2", "g", 1000, 1),
    ]);
    assert_eq!(
        refused(plan_picture("M7 ~ M8 | M9 ~ M10\ntap vss", &devices)),
        "line 1: M9 ~ M10, the image of M7 ~ M8: turned as M7 and M8 are, M9's end beside M10 \
         is on t, and M10's beside M9 on n2, so they can't share diffusion there: M9's source \
         and drain are the other way round from M8's, or M10's from M7's"
    );
}

/// A row's marks, which its declaration's parser checks, are checked again
/// where planning reads them: one between each two neighbours, each a mark.
#[test]
fn marks_that_dont_fit_the_row() {
    let devices = made(&[
        ("M1", "a", "y", "g", 1000, 1),
        ("M2", "y", "b", "g", 1000, 1),
    ]);
    for (given, written) in [(&["~", "~"][..], "('~', '~')"), (&["x"][..], "('x',)")] {
        let rows = [
            CellRow::Transistors(declared(&["M1", "M2"], None, Value::None, given)),
            CellRow::Taps(Taps::on("vss")),
        ];
        assert_eq!(
            refused(plan_mapped(&rows, &devices)),
            format!(
                "a.py:3: its marks are {written}; a row has one between each two neighbouring \
                 devices of its left half, each one of ('', '~', '/', '.'), or none"
            )
        );
    }
}

#[test]
fn fingers_must_split_evenly() {
    let (pdk, _) = sky();
    assert_eq!(
        refused(plan_picture("M1 M1 M1\ntap vss", &four_fingers(&pdk))),
        "M1 has 4 fingers, which can't be split evenly between its 3 places in the rows"
    );
}

#[test]
fn names_must_be_core_mosfets() {
    let (pdk, _) = sky();
    assert_eq!(
        refused(plan_picture("M1 M9\ntap vss", &four_fingers(&pdk))),
        "M9 is not a MOSFET of the schematic"
    );
    let thick = pdk
        .device_classes
        .iter()
        .find(|c| c.name == "thick_oxide")
        .expect("sky130A has thick-oxide devices");
    let m1 = Mosfet {
        d: "d".to_string(),
        g: "g".to_string(),
        s: "s".to_string(),
        b: "s".to_string(),
        cell: thick.nmos.cell.clone(),
        device_class: "thick_oxide".to_string(),
        polarity: circuit_rust_proto::ledare::Polarity::NMOS.into(),
        finger_width_nm: 1000,
        length_nm: 500,
        fingers: 1,
        multiplier: 1,
        ..Default::default()
    };
    assert_eq!(
        refused(plan_picture("M1\ntap s", &fx::devices([("M1", m1)]))),
        "M1 is a thick_oxide device, which sky130A's layout rules give no layout; its rows draw \
         core"
    );
}

/// Which `mirror_map` would find first, so this plans without it.
#[test]
fn names_right_of_the_axis_must_be_mosfets() {
    let (pdk, _) = sky();
    let none = BTreeMap::new();
    let rows = fx::picture("M1 | M9\ntap vss", None);
    assert_eq!(
        refused(plan_with(&rows, &four_fingers(&pdk), &none, &none)),
        "M9 is not a MOSFET of the schematic"
    );
}

/// The right half's groups are the left half's images, in the left half's
/// order: M4 first, flipped as M3 is to share x1 with M1.
#[test]
fn a_mirrored_row_holds_its_images_flipped_as_the_left_half() {
    let devices = made(&[
        ("M3", "x1", "a", "g", 1000, 1),
        ("M1", "x1", "c", "g", 1000, 1),
        ("M2", "x2", "e", "g", 1000, 1),
        ("M4", "x2", "b", "g", 1000, 1),
    ]);
    let planned = plan_picture("M3 M1 | M2 M4\ntap vss", &devices).unwrap();
    let row = mos_row(&planned[1]);
    assert!(row.symmetric);
    let of = |groups: &[Group]| {
        groups
            .iter()
            .map(|g| (g.device.clone(), g.fingers, g.flipped))
            .collect::<Vec<_>>()
    };
    let named = |given: [(&str, i64, bool); 2]| given.map(|(d, f, t)| (d.to_string(), f, t));
    assert_eq!(of(&row.groups), named([("M3", 1, true), ("M1", 1, false)]));
    assert_eq!(of(&row.images), named([("M4", 1, true), ("M2", 1, false)]));
    assert_eq!(regions(&row.images), [["b", "x2"], ["x2", "e"]]);
}

#[test]
fn mirror_images_have_as_many_fingers_per_place() {
    let (pdk, _) = sky();
    assert!(
        refused(plan_picture("M1 | M2\nM1\ntap vss", &fx::pair(&pdk, 2000)))
            .contains("line 1: M1 and M2 are mirror images but have 1 and 2 fingers per place")
    );
}

/// M1's source t is its own image, so M1 puts it at the axis, where it
/// shares diffusion with M2's; a net whose image is another net can't
/// share there, so M1 isn't flipped for it, nor is M3, a cascoded mirror's
/// diode, for o1, which has no image: o1 would mirror to both o2 (the
/// drains) and itself (the gates).
#[test]
fn the_last_group_turns_a_net_that_is_its_own_image_to_the_axis() {
    let devices = made(&[
        ("M1", "t", "o1", "i1", 1000, 1),
        ("M2", "t", "o2", "i2", 1000, 1),
    ]);
    let planned = plan_picture("M1 | M2\ntap vss", &devices).unwrap();
    let row = mos_row(&planned[1]);
    assert_eq!(regions(&row.groups[..1]), [["o1", "t"]]);
    assert_eq!(regions(&row.images[..1]), [["o2", "t"]]);
    let devices = made(&[
        ("M1", "t1", "o1", "i1", 1000, 1),
        ("M2", "t2", "o2", "i2", 1000, 1),
    ]);
    let planned = plan_picture("M1 | M2\ntap vss", &devices).unwrap();
    assert_eq!(regions(&mos_row(&planned[1]).groups[..1]), [["t1", "o1"]]);
    let devices = made(&[
        ("M3", "x1", "o1", "o1", 1000, 2),
        ("M4", "x2", "o2", "o1", 1000, 2),
    ]);
    let planned = plan_picture("M3 | M4\ntap vss", &devices).unwrap();
    assert_eq!(
        regions(&mos_row(&planned[1]).groups[..1]),
        [["x1", "o1", "x1"]]
    );
}

/// The nets of a row's outer ends, where its dummies stand: its left and
/// right ends', or each half's end away from the axis if it is mirrored.
fn ends(row: &MosRow) -> [String; 2] {
    let first = row.groups[0].region(0).unwrap().to_string();
    if row.symmetric {
        return [first, row.images[0].region(0).unwrap().to_string()];
    }
    let last = row.groups.last().unwrap().region(-1).unwrap().to_string();
    [first, last]
}

/// The mirror bank's top row, a finger a place: without dummies the last
/// group puts its source, vss, at the axis, and the row ends on outd; with
/// them, of the ways that share as often (the axis is shared either way,
/// outd being its own image too), the one whose outer end is the bulk,
/// which the dummy's terminals are then all on. A row that isn't mirrored
/// prefers it at both ends: M5's two fingers, flipped, put its drain, vss,
/// at both. And no end is worth a share: M6 and M7 share vss between them,
/// rather than end on it at both ends of the row.
#[test]
fn a_row_with_dummies_ends_on_its_bulk_where_it_can() {
    let devices = made(&[("M4", "vss", "outd", "ibias", 1000, 6)]);
    let bank = declared(
        &["M4", "M4", "M4"],
        Some(&["M4", "M4", "M4"]),
        Value::from("up"),
        &[],
    );
    let rows = [CellRow::Transistors(bank.clone())];
    let (device_image, image) = crate::mirroring::mirror_map(&rows, &devices).unwrap();
    let (device_image, image) = (fx::images_of(device_image), fx::images_of(image));
    let plain = plan_with(&rows, &devices, &image, &device_image).unwrap();
    assert_eq!(
        regions(&mos_row(&plain[0]).groups),
        [["outd", "vss"], ["vss", "outd"], ["outd", "vss"]]
    );
    let mut dummied = bank;
    dummied.dummies = Value::Int(1);
    let rows = [CellRow::Transistors(dummied)];
    let planned = plan_with(&rows, &devices, &image, &device_image).unwrap();
    let row = mos_row(&planned[0]);
    assert_eq!(
        regions(&row.groups),
        [["vss", "outd"], ["outd", "vss"], ["vss", "outd"]]
    );
    assert_eq!(ends(row), ["vss", "vss"]);
    let none = BTreeMap::new();
    let two = made(&[("M5", "a", "vss", "g", 1000, 2)]);
    for (dummies, expected) in [(0, ["a", "a"]), (1, ["vss", "vss"])] {
        let mut single = declared(&["M5"], None, Value::from("up"), &[]);
        single.dummies = Value::Int(dummies);
        let planned = plan_with(&[CellRow::Transistors(single)], &two, &none, &none).unwrap();
        assert_eq!(ends(mos_row(&planned[0])), expected, "{dummies} dummies");
    }
    let sides = made(&[
        ("M6", "vss", "a", "g", 1000, 1),
        ("M7", "vss", "b", "g", 1000, 1),
    ]);
    let mut both = declared(&["M6", "M7"], None, Value::from("up"), &[]);
    both.dummies = Value::Int(1);
    let planned = plan_with(&[CellRow::Transistors(both)], &sides, &none, &none).unwrap();
    assert_eq!(
        regions(&mos_row(&planned[0]).groups),
        [["a", "vss"], ["vss", "b"]]
    );
}

#[test]
fn tap_kinds_come_from_the_bulks() {
    let (pdk, _) = sky();
    let planned = plan_picture(fx::INVERTER, &fx::inverter(&pdk, 1)).unwrap();
    // Bottom up.
    let kinds: Vec<&str> = planned
        .iter()
        .filter_map(|row| match row {
            Row::Tap(row) => Some(row.kind.as_str()),
            Row::Mos(_) => None,
        })
        .collect();
    assert_eq!(kinds, ["ptap", "ntap"]);
}

#[test]
fn a_tap_is_the_bulk_of_one_polarity() {
    let (pdk, _) = sky();
    let mut devices = fx::inverter(&pdk, 1);
    assert!(
        refused(plan_picture("tap vdd\nMP\nMN\ntap y", &devices))
            .contains("line 4: tap(\"y\") must be the bulk of NMOS or of PMOS transistors")
    );
    devices.get_mut("MP").unwrap().b = "vss".to_string();
    assert!(
        refused(plan_picture("tap vss\nMP\nMN", &devices))
            .contains("line 1: tap(\"vss\") must be the bulk of")
    );
}

/// A well tap's well holds the rows next to it that are in wells: its PMOS
/// row can be below or above it, beyond another well tap, as the top row
/// or the bottom one, but not beyond a row outside wells.
#[test]
fn a_well_tap_needs_a_pmos_row_in_its_well() {
    let (pdk, _) = sky();
    let devices = fx::inverter(&pdk, 1);
    for picture in [
        "MP\ntap vdd\ntap vdd\nMN\ntap vss",
        "tap vdd\ntap vdd\nMP\nMN\ntap vss",
        "tap vss\nMN\ntap vdd\nMP",
    ] {
        plan_picture(picture, &devices).unwrap_or_else(|e| panic!("{picture}: {e:?}"));
    }
    for (picture, line) in [
        ("tap vdd\nMN\nMP\ntap vss", 1),
        ("tap vdd\ntap vss\nMP\nMN\ntap vss", 1),
        ("MP\ntap vdd\nMN\ntap vss\ntap vdd", 5),
    ] {
        let words = refused(plan_picture(picture, &devices));
        assert!(
            words.contains(&format!(
                "line {line}: tap(\"vdd\") is a well's tap, but no PMOS row is in its well: put \
                 it next to one"
            )),
            "{picture}: {words}"
        );
    }
}

#[test]
fn a_planned_rows_bulk_is_its_first_groups() {
    // The old mirrored_test.py's cases of `MosRow.bulk`'s copy, its Python
    // (native.py's `self.groups[0].mosfet.b`) gone: planned rows of no
    // group, one and two, of bulks of every name, the first group's bulk,
    // or None where the Python raised its IndexError.
    let names = ["vss", "vdd", "µ", ""];
    let mut rows: Vec<Vec<&str>> = vec![Vec::new()];
    for &a in &names {
        rows.push(vec![a]);
    }
    for &a in &names {
        for &b in &names {
            rows.push(vec![a, b]);
        }
    }
    assert_eq!(rows.len(), 21);
    for bulks in rows {
        let row = MosRow {
            source: None,
            groups: (bulks.iter().enumerate())
                .map(|(k, b)| Group {
                    device: format!("M{k}"),
                    d: "d".into(),
                    g: "g".into(),
                    s: "s".into(),
                    b: (*b).to_string(),
                    fingers: 1,
                    ..Group::default()
                })
                .collect(),
            symmetric: false,
            images: Vec::new(),
            up: true,
            dummies: 0,
            butted: false,
            marks: Vec::new(),
            uncontacted: Vec::new(),
        };
        assert_eq!(row.bulk(), bulks.first().copied(), "{bulks:?}");
    }
}
