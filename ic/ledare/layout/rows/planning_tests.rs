use circuit_rust_proto::ledare::Mosfet;

use super::*;
use crate::declarations::{Taps, Transistors};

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
fn a_whole_number_computes_as_pythons_int() {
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
fn the_scale_is_pythons_lcm_and_apart_counts_in_it() {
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
    let none = BTreeMap::new();
    plan(
        rows,
        &Given {
            devices,
            net_image: &none,
            device_image: &none,
            matched: &BTreeSet::new(),
            current,
        },
    )
}

#[test]
fn rows_are_turned_together_for_the_same_current_direction() {
    // planning_test.py's: M1 shares x with MA, which leaves it its source on
    // the right; alone in its row, M2 turns over to have its source there
    // too.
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
fn a_planning_raises_what_python_raised() {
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
             devices of its left half, each one of ('', '~', '/'), or none"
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
