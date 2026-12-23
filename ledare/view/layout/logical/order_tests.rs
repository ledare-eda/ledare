// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of [`super`]: the sides, the distances and what is reported.

use std::collections::{BTreeMap, BTreeSet};

use super::{Constraint, Placed, Problem, place};

fn order(a: &str, b: &str, gap: f64) -> Constraint {
    Constraint {
        a: a.to_owned(),
        b: b.to_owned(),
        gap,
        what: format!("left_to_right({a}, {b})"),
    }
}

/// Places `keys` with estimates `est`, mates `pairs`, the places `fixed`
/// fixed, about an axis at 0 where `axis`.
fn solve(
    est: &[(&str, f64)],
    pairs: &[(&str, &str)],
    fixed: &[&str],
    hard: &[Constraint],
    axis: bool,
) -> Placed {
    let keys: Vec<String> = est.iter().map(|&(k, _)| k.to_owned()).collect();
    let est: BTreeMap<String, f64> = est.iter().map(|&(k, x)| (k.to_owned(), x)).collect();
    let mut mates = BTreeMap::new();
    for &(a, b) in pairs {
        mates.insert(a.to_owned(), b.to_owned());
        mates.insert(b.to_owned(), a.to_owned());
    }
    let fixed: BTreeSet<String> = fixed.iter().map(|&k| k.to_owned()).collect();
    let columns = BTreeSet::new();
    let base = |_: &str| 10.0;
    place(&Problem {
        keys: &keys,
        est: &est,
        axis: axis.then_some(0.0),
        mates: &mates,
        fixed: &fixed,
        hard,
        columns: &columns,
        col_pitch: 24.0,
        base: &base,
    })
}

fn holds(placed: &Placed, hard: &[Constraint]) {
    for c in hard {
        assert!(
            placed.x[&c.b] - placed.x[&c.a] >= c.gap - 1e-9,
            "{} on {:?}",
            c.what,
            placed.x
        );
    }
}

#[test]
fn a_satisfiable_input_whose_greedy_repair_oscillated_is_placed_and_reported_clean() {
    // The review's case 4: free p and q, z fixed on the axis; p < q < z.
    let hard = [order("p", "q", 17.0), order("q", "z", 17.0)];
    let placed = solve(
        &[("p", 10.0), ("q", -10.0), ("z", 0.0)],
        &[],
        &["z"],
        &hard,
        true,
    );
    assert!(placed.conflicts.is_empty(), "{:?}", placed.conflicts);
    holds(&placed, &hard);
    assert_eq!(placed.x["z"], 0.0);
    assert!(placed.x["q"] < 0.0 && placed.x["p"] < placed.x["q"]);
}

#[test]
fn orders_that_contradict_a_mirroring_are_reported() {
    // The review's case 3: pairs (aL, aR) and (bL, bR), aR < bR and
    // aL < bL; mirrored, on either sides, the two can't both hold.
    let hard = [order("aR", "bR", 17.0), order("aL", "bL", 17.0)];
    let placed = solve(
        &[("aL", -10.0), ("aR", 10.0), ("bL", -30.0), ("bR", 30.0)],
        &[("aL", "aR"), ("bL", "bR")],
        &[],
        &hard,
        true,
    );
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
    let c = &placed.conflicts[0];
    assert!(
        c.contains("left_to_right(aR, bR)") && c.contains("left_to_right(aL, bL)"),
        "{c}"
    );
    assert!(c.contains("mirror each other"), "{c}");
    // Still mirrored.
    assert_eq!(placed.x["aL"], -placed.x["aR"]);
    assert_eq!(placed.x["bL"], -placed.x["bR"]);
}

#[test]
fn a_pair_is_mirrored_on_the_sides_that_its_orders_need_and_an_axis_place_stays() {
    // `vL` is estimated right of `vR`, but ordered left of it.
    let hard = [order("vL", "vR", 17.0), order("z", "w", 17.0)];
    let placed = solve(
        &[("vL", 20.0), ("vR", -20.0), ("z", 0.0), ("w", 0.0)],
        &[("vL", "vR"), ("z", "z")],
        &[],
        &hard,
        true,
    );
    assert!(placed.conflicts.is_empty(), "{:?}", placed.conflicts);
    holds(&placed, &hard);
    assert!(placed.x["vL"] < 0.0);
    assert_eq!(placed.x["vL"], -placed.x["vR"]);
    assert_eq!(placed.x["z"], 0.0, "a self-mate stays on the axis");
    // A free place estimated on the axis takes a side, never the axis.
    assert!(placed.x["w"] > 0.0);
}

#[test]
fn ties_duplicate_and_self_orders_change_nothing_and_a_cycle_is_named() {
    let est = [("a", 0.0), ("b", 5.0), ("c", 5.0)];
    let plain = solve(&est, &[], &[], &[order("a", "b", 18.0)], false);
    let again = solve(
        &est,
        &[],
        &[],
        &[
            order("a", "b", 18.0),
            order("a", "b", 2.0),
            order("c", "c", 5.0),
        ],
        false,
    );
    assert_eq!(plain.x, again.x);
    assert!(again.conflicts.is_empty(), "{:?}", again.conflicts);
    let cycle = [
        order("a", "b", 18.0),
        order("b", "c", 18.0),
        order("c", "a", 18.0),
    ];
    let placed = solve(&est, &[], &[], &cycle, false);
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
    for c in &cycle {
        assert!(
            placed.conflicts[0].contains(&c.what),
            "{:?}",
            placed.conflicts
        );
    }
}

#[test]
fn sides_that_no_assignment_gives_are_named() {
    // p must be right of the axis place z and left of it.
    let hard = [order("z", "p", 17.0), order("p", "z", 17.0)];
    let placed = solve(&[("p", 5.0), ("z", 0.0)], &[], &["z"], &hard, true);
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
    assert!(
        placed.conflicts[0].contains("left_to_right(z, p)"),
        "{:?}",
        placed.conflicts
    );
    assert!(
        placed.conflicts[0].contains("left_to_right(p, z)"),
        "{:?}",
        placed.conflicts
    );
}

#[test]
fn two_placements_of_one_input_are_equal() {
    let hard = [order("vL", "vR", 17.0), order("p", "vR", 20.0)];
    let est = [("vL", -20.0), ("vR", 20.0), ("p", 3.0), ("z", 0.0)];
    let first = solve(&est, &[("vL", "vR"), ("z", "z")], &[], &hard, true);
    let second = solve(&est, &[("vL", "vR"), ("z", "z")], &[], &hard, true);
    assert_eq!(first.x, second.x);
    assert_eq!(first.conflicts, second.conflicts);
}

#[test]
fn the_fixed_order_holds_across_tied_places() {
    // The review's case 1: a and b tied at 10, c at 100, all fixed right of
    // the axis; an order puts c left of a, against the fixed order.
    let hard = [order("c", "a", 17.0)];
    let placed = solve(
        &[("a", 10.0), ("b", 10.0), ("c", 100.0)],
        &[],
        &["a", "b", "c"],
        &hard,
        true,
    );
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
    let c = &placed.conflicts[0];
    assert!(c.contains("left_to_right(c, a)"), "{c}");
    assert!(
        c.contains("`a` left of `c` as the layout fixes them"),
        "{c}"
    );
    // Without the order, both tied places stand left of c.
    let free = solve(
        &[("a", 10.0), ("b", 10.0), ("c", 100.0)],
        &[],
        &["a", "b", "c"],
        &[],
        true,
    );
    assert!(free.conflicts.is_empty(), "{:?}", free.conflicts);
    assert!(free.x["a"] <= free.x["c"] && free.x["b"] <= free.x["c"]);
}

#[test]
fn a_fixed_pair_that_cant_be_mirrored_is_reported() {
    // The review's case 2: mates fixed at 10 and 20, both right of the axis.
    let placed = solve(
        &[("a", 10.0), ("b", 20.0)],
        &[("a", "b")],
        &["a", "b"],
        &[],
        true,
    );
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
    assert!(
        placed.conflicts[0].contains("`a` and `b` mirror each other"),
        "{:?}",
        placed.conflicts
    );
}

#[test]
fn a_place_that_orders_hold_on_the_axis_stands_there() {
    // The review's case 3: p ordered both ways with z, fixed on the axis, at
    // gap 0; p equals z, which isn't a contradiction.
    let hard = [order("p", "z", 0.0), order("z", "p", 0.0)];
    let placed = solve(&[("p", 5.0), ("z", 0.0)], &[], &["z"], &hard, true);
    assert!(placed.conflicts.is_empty(), "{:?}", placed.conflicts);
    holds(&placed, &hard);
    assert_eq!(placed.x["p"], 0.0);
    // So does a pair's place, through its mate: q's mate r is ordered right
    // of z and q right of z; q stands both sides, so the pair can't stand
    // apart, and that is reported.
    let pair = [order("z", "q", 0.0), order("z", "r", 0.0)];
    let placed = solve(
        &[("q", 5.0), ("r", -5.0), ("z", 0.0)],
        &[("q", "r")],
        &["z"],
        &pair,
        true,
    );
    assert_eq!(placed.conflicts.len(), 1, "{:?}", placed.conflicts);
}

/// A seeded generator (splitmix64), so that the property test is the same
/// on every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// An integer in `lo..=hi`.
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % ((hi - lo + 1) as u64)) as i64
    }

    fn chance(&mut self, num: u64, den: u64) -> bool {
        self.next() % den < num
    }
}

/// One generated input of [`place`], about an axis at 0 where `axis`.
struct Instance {
    keys: Vec<String>,
    est: BTreeMap<String, f64>,
    mates: BTreeMap<String, String>,
    fixed: BTreeSet<String>,
    hard: Vec<Constraint>,
    base: BTreeMap<String, f64>,
    axis: bool,
}

impl Instance {
    fn place(&self) -> Placed {
        let columns = BTreeSet::new();
        let base = |k: &str| self.base[k];
        place(&Problem {
            keys: &self.keys,
            est: &self.est,
            axis: self.axis.then_some(0.0),
            mates: &self.mates,
            fixed: &self.fixed,
            hard: &self.hard,
            columns: &columns,
            col_pitch: 3.0,
            base: &base,
        })
    }

    /// The model, written apart from the solver: where `x` breaks it, what.
    fn breaks(&self, x: &BTreeMap<String, f64>) -> Option<String> {
        let eps = 1e-6;
        let side = |v: f64| -> i8 {
            if v.abs() < 1.0 {
                0
            } else if v > 0.0 {
                1
            } else {
                -1
            }
        };
        // An order of a place with itself says nothing.
        for c in self.hard.iter().filter(|c| c.a != c.b) {
            if x[&c.b] - x[&c.a] < c.gap - eps {
                return Some(c.what.clone());
            }
        }
        for a in &self.fixed {
            for b in &self.fixed {
                if self.est[b] - self.est[a] > 2.0 && x[a] > x[b] + eps {
                    return Some(format!("fixed {a} before {b}"));
                }
            }
        }
        if !self.axis {
            return None;
        }
        for k in &self.keys {
            let v = x[k];
            if let Some(m) = self.mates.get(k) {
                if m == k && v.abs() > eps {
                    return Some(format!("{k} off the axis"));
                }
                if m != k && ((v + x[m]).abs() > eps || (v - x[m]).abs() < 0.5) {
                    return Some(format!("{k} and {m} not mirrored apart"));
                }
            }
            if self.fixed.contains(k) {
                let got = if v.abs() < eps { 0 } else { side(v) };
                if got != side(self.est[k]) {
                    return Some(format!("{k} on the wrong side"));
                }
            }
            if v.abs() > eps && v.abs() < self.base[k] - eps {
                return Some(format!("{k} nearer the axis than its least"));
            }
        }
        None
    }

    /// A placement on the whole numbers in `-bound..=bound` that keeps the
    /// model, by a search of every one.
    fn search(&self, bound: i64) -> Option<BTreeMap<String, f64>> {
        let n = self.keys.len();
        let ix: BTreeMap<&str, usize> = self
            .keys
            .iter()
            .enumerate()
            .map(|(i, k)| (k.as_str(), i))
            .collect();
        let mut x: Vec<i64> = vec![0; n];
        fn go(
            inst: &Instance,
            ix: &BTreeMap<&str, usize>,
            x: &mut Vec<i64>,
            i: usize,
            bound: i64,
        ) -> bool {
            let n = inst.keys.len();
            if i == n {
                return true;
            }
            let k = &inst.keys[i];
            let mate = inst.mates.get(k).and_then(|m| ix.get(m.as_str()).copied());
            let (lo, hi) = match mate {
                Some(j) if j < i => (-x[j], -x[j]),
                _ => (-bound, bound),
            };
            for v in lo..=hi {
                x[i] = v;
                let mut partial: BTreeMap<String, f64> = BTreeMap::new();
                for (j, key) in inst.keys.iter().enumerate().take(i + 1) {
                    partial.insert(key.clone(), x[j] as f64);
                }
                if inst.breaks_partial(&partial) {
                    continue;
                }
                if go(inst, ix, x, i + 1, bound) {
                    return true;
                }
            }
            false
        }
        go(self, &ix, &mut x, 0, bound).then(|| {
            self.keys
                .iter()
                .zip(&x)
                .map(|(k, &v)| (k.clone(), v as f64))
                .collect()
        })
    }

    /// Whether the places in `x` (some of the keys) already break the model.
    fn breaks_partial(&self, x: &BTreeMap<String, f64>) -> bool {
        let sub = Instance {
            keys: self
                .keys
                .iter()
                .filter(|k| x.contains_key(*k))
                .cloned()
                .collect(),
            est: self.est.clone(),
            mates: self
                .mates
                .iter()
                .filter(|(a, b)| x.contains_key(*a) && x.contains_key(*b))
                .map(|(a, b)| (a.clone(), b.clone()))
                .collect(),
            fixed: self
                .fixed
                .iter()
                .filter(|k| x.contains_key(*k))
                .cloned()
                .collect(),
            hard: self
                .hard
                .iter()
                .filter(|c| x.contains_key(&c.a) && x.contains_key(&c.b))
                .cloned()
                .collect(),
            base: self.base.clone(),
            axis: self.axis,
        };
        sub.breaks(x).is_some()
    }
}

/// An estimate that keeps the order and the side of `x`, with ties.
fn monotone(x: i64, scale: i64) -> f64 {
    if x == 0 {
        0.0
    } else {
        (x.signum() * scale * (1 + 3 * (x.abs() / 2))) as f64
    }
}

/// An instance drawn from a placement, so that it can be kept: places on
/// the axis, pairs, fixed and free places at whole numbers, ties and zeros
/// among them, and orders that the placement keeps, of gap 0 and more, on
/// one side and across.
fn drawn(rng: &mut Rng, axis: bool) -> Instance {
    let mut keys = Vec::new();
    let mut at: BTreeMap<String, i64> = BTreeMap::new();
    let mut est = BTreeMap::new();
    let mut mates = BTreeMap::new();
    let mut fixed = BTreeSet::new();
    let scale = rng.int(1, 2);
    let units = rng.int(1, 4);
    for u in 0..units {
        let kind = if axis { rng.int(0, 3) } else { 0 };
        let mut add = |rng: &mut Rng, k: String, x: i64, fix: bool| {
            keys.push(k.clone());
            at.insert(k.clone(), x);
            if fix {
                fixed.insert(k.clone());
                est.insert(k, monotone(x, scale));
            } else {
                est.insert(k, rng.int(-6, 6) as f64);
            }
        };
        match kind {
            // A place of its own, free or fixed, on the axis or off it.
            0 => {
                let x = if axis && rng.chance(1, 4) {
                    0
                } else {
                    rng.int(-6, 6)
                };
                let fix = rng.chance(1, 2);
                add(rng, format!("s{u}"), x, fix);
            }
            // A pair, free, one fixed or both.
            1 | 2 => {
                let x = rng.int(1, 6);
                let (l, r) = (format!("l{u}"), format!("r{u}"));
                let (fl, fr) = (rng.chance(1, 3), rng.chance(1, 3));
                // Which of the two stands right is the draw's.
                let flip = rng.chance(1, 2);
                add(rng, l.clone(), if flip { x } else { -x }, fl);
                add(rng, r.clone(), if flip { -x } else { x }, fr);
                mates.insert(l.clone(), r.clone());
                mates.insert(r, l);
            }
            // Its own mirror image.
            _ => {
                let k = format!("z{u}");
                let fix = rng.chance(1, 2);
                add(rng, k.clone(), 0, fix);
                mates.insert(k.clone(), k);
            }
        }
    }
    let base: BTreeMap<String, f64> = keys
        .iter()
        .map(|k| {
            let x = at[k].abs();
            let b = if axis { rng.int(1, 2) } else { 0 };
            let b = if x > 0 { b.min(x) } else { b };
            (k.clone(), b as f64)
        })
        .collect();
    let mut hard = Vec::new();
    for _ in 0..rng.int(0, 6) {
        let a = keys[rng.int(0, keys.len() as i64 - 1) as usize].clone();
        let b = keys[rng.int(0, keys.len() as i64 - 1) as usize].clone();
        let (a, b) = if at[&a] <= at[&b] { (a, b) } else { (b, a) };
        let room = at[&b] - at[&a];
        let gap = match rng.int(0, 2) {
            0 => 0,
            1 => room,
            _ => rng.int(0, room),
        };
        hard.push(order(&a, &b, gap as f64));
        if room == 0 && rng.chance(1, 2) {
            hard.push(order(&b, &a, 0.0));
        }
    }
    Instance {
        keys,
        est,
        mates,
        fixed,
        hard,
        base,
        axis,
    }
}

/// An instance with no placement known: the same kinds of places, any
/// estimates, any orders.
fn random(rng: &mut Rng) -> Instance {
    let mut inst = drawn(rng, true);
    for k in &inst.keys {
        if inst.fixed.contains(k) && rng.chance(1, 3) {
            inst.est.insert(k.clone(), rng.int(-6, 6) as f64);
        }
    }
    inst.hard.clear();
    for _ in 0..rng.int(1, 5) {
        let a = rng.int(0, inst.keys.len() as i64 - 1) as usize;
        let b = rng.int(0, inst.keys.len() as i64 - 1) as usize;
        let gap = rng.int(0, 2);
        let (a, b) = (inst.keys[a].clone(), inst.keys[b].clone());
        inst.hard.push(order(&a, &b, gap as f64));
    }
    inst
}

fn show(inst: &Instance) -> String {
    format!(
        "est {:?} mates {:?} fixed {:?} base {:?} orders {:?}",
        inst.est,
        inst.mates,
        inst.fixed,
        inst.base,
        inst.hard
            .iter()
            .map(|c| format!("{}+{}<={}", c.a, c.gap, c.b))
            .collect::<Vec<_>>()
    )
}

#[test]
fn every_instance_drawn_from_a_placement_is_placed_with_no_conflict() {
    let mut rng = Rng(1);
    for i in 0..20_000 {
        let inst = drawn(&mut rng, i % 5 != 0);
        let placed = inst.place();
        assert!(
            placed.conflicts.is_empty(),
            "instance {i}: {:?} on {}",
            placed.conflicts,
            show(&inst)
        );
        if let Some(why) = inst.breaks(&placed.x) {
            panic!("instance {i}: {why} in {:?} on {}", placed.x, show(&inst));
        }
    }
}

#[test]
fn a_conflict_is_reported_only_where_no_placement_exists() {
    let mut rng = Rng(2);
    let (mut feasible, mut reported) = (0, 0);
    for i in 0..5_000 {
        let inst = random(&mut rng);
        let placed = inst.place();
        let bound = 2 + inst.hard.iter().map(|c| c.gap as i64).sum::<i64>();
        let found = inst.search(bound);
        if let Some(x) = &found {
            feasible += 1;
            assert!(
                placed.conflicts.is_empty(),
                "instance {i}: {:?}, but {x:?} keeps {}",
                placed.conflicts,
                show(&inst)
            );
        }
        if placed.conflicts.is_empty() {
            if let Some(why) = inst.breaks(&placed.x) {
                panic!("instance {i}: {why} in {:?} on {}", placed.x, show(&inst));
            }
        } else {
            reported += 1;
        }
    }
    // Both kinds are many, so that the test means something.
    assert!(feasible > 1_000 && reported > 500, "{feasible} {reported}");
}
