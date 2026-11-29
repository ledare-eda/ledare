// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Logical placement across, solved exactly.
//!
//! The view's inputs give hard constraints between places, each `a` left of
//! `b` by a gap of at least 0 in Logical units: the routing's orders, a row's
//! contacts in the order in which they stand, a row's ends beyond its
//! contacts, a passive row's width and the frames side by side. To these
//! [`place`] adds the order in which the layout fixes its fixed places: `a`
//! left of `b` wherever `b`'s estimate stands more than 2 nm right of `a`'s.
//!
//! With a symmetry axis the model is this. A mirror pair's two places stand
//! mirrored and apart; a place that is its own mirror image stands on the
//! axis; a fixed place stands on the side of the axis where it stands in the
//! layout, on the axis within a nanometre of it. Any other place stands on
//! the axis, or off it by at least its least distance.
//!
//! The places that the inputs hold on the axis come first. Orders of gap 0
//! that make a cycle through a place on the axis hold every place on it there,
//! counting a pair's place as the negation of its mate's. Every other place's
//! side is a 2-SAT problem: a fixed place's or its mate's side is known, a
//! free place's or a free pair's is a variable, and an order between two
//! places is a clause on their sides. Unit propagation, then each variable
//! tried at the side that its estimate gives and propagated, the other where
//! that fails, finds an assignment exactly when one exists; where none does,
//! the orders on the two implication chains that contradict are named. A
//! place that may stand on the axis but isn't held there needs it in no
//! placement, so a side is chosen for it.
//!
//! On those sides the distances from the axis (a mirror pair's two places one
//! distance, a place on the axis held at 0) are a system of difference
//! constraints, and an order across the axis is a lower bound on a sum of two
//! distances. A longest-path solve places them exactly; its contradictions
//! are exactly its positive cycles, each named by its orders, and a positive
//! cycle is one in every choice of sides. What the inputs leave open (the
//! estimate's order of the places outward on each half, a pitch between
//! neighbouring columns) is added only along a topological order of the hard
//! constraints, each half's own; the two halves are solved apart and each
//! place's distance is the larger of the two, which keeps every constraint.
//!
//! So every hard constraint, every mirror relation, every fixed place's side
//! and the fixed places' order hold in the result, or the conflicts that
//! [`place`] returns name the inputs that can't hold together, and nothing
//! else is reported. A final check of all of these reports anything that
//! doesn't hold and isn't named.

use std::collections::{BTreeMap, BTreeSet};

/// A hard constraint: `a` left of `b` by at least `gap` (`b - a >= gap`,
/// `gap >= 0`), described by `what` for a conflict. An order of a place with
/// itself says nothing.
#[derive(Clone, Debug)]
pub(super) struct Constraint {
    pub(super) a: String,
    pub(super) b: String,
    pub(super) gap: f64,
    pub(super) what: String,
}

/// The placement's inputs.
pub(super) struct Problem<'a> {
    /// The places.
    pub(super) keys: &'a [String],
    /// Each place's estimate, in nanometres.
    pub(super) est: &'a BTreeMap<String, f64>,
    /// The symmetry axis, in nanometres, where there is one.
    pub(super) axis: Option<f64>,
    /// Mirror images, a place's mate (itself for a place on the axis).
    pub(super) mates: &'a BTreeMap<String, String>,
    /// The places that the layout fixes: each stands on the side of the
    /// axis where its estimate stands, and in its estimate's order with the
    /// others.
    pub(super) fixed: &'a BTreeSet<String>,
    pub(super) hard: &'a [Constraint],
    /// The places that are columns, between which a pitch is kept.
    pub(super) columns: &'a BTreeSet<String>,
    pub(super) col_pitch: f64,
    /// Each place's least distance from the axis (or from 0 without one).
    pub(super) base: &'a dyn Fn(&str) -> f64,
}

/// Each place's Logical x (about the axis at 0, where there is one), and the
/// conflicts.
pub(super) struct Placed {
    pub(super) x: BTreeMap<String, f64>,
    pub(super) conflicts: Vec<String>,
}

/// The Logical gap that a routing order of `kind` keeps with a symmetry
/// axis: the estimate's gaps are in nanometres.
pub(super) fn logical_gap(kind: &str) -> f64 {
    match kind {
        "wire" => 20.0,
        "order" => 17.0,
        "within" => 14.0,
        _ => 0.0,
    }
}

/// The same without a symmetry axis.
pub(super) fn logical_gap_flat(kind: &str) -> f64 {
    match kind {
        "order" => 18.0,
        "wire" => 17.0,
        "within" => 14.0,
        _ => 0.0,
    }
}

/// A place's mate, where the pairing is mutual.
fn mate_of<'a>(mates: &'a BTreeMap<String, String>, k: &str) -> Option<&'a str> {
    let m = mates.get(k)?;
    (mates.get(m).map(String::as_str) == Some(k)).then_some(m.as_str())
}

fn list(items: &BTreeSet<String>) -> String {
    items.iter().cloned().collect::<Vec<_>>().join("; ")
}

/// How far apart two fixed places' estimates stand, at most, for neither to
/// be fixed left of the other, in nanometres.
const TIE: f64 = 2.0;

/// A place's side of the axis as `x` gives it: on it within a nanometre.
fn side_at(x: f64, axis: f64) -> i8 {
    if (x - axis).abs() < 1.0 {
        0
    } else if x > axis {
        1
    } else {
        -1
    }
}

/// A mirror pair as a conflict names it, its places in the order of their
/// names.
fn pair_text(a: &str, b: &str) -> String {
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    format!("`{a}` and `{b}` mirror each other")
}

/// The fixed places' order: `a` left of `b` wherever `b`'s estimate stands
/// more than [`TIE`] right of `a`'s. Each place is ordered before every place
/// within [`TIE`] of the first that stands beyond it, and the rest follow by
/// transitivity, so that no relation across a tie is lost.
fn fixed_order(p: &Problem<'_>) -> Vec<Constraint> {
    let by_x = fixed_by_estimate(p);
    let mut out = Vec::new();
    let mut j = 0;
    for &(xa, a) in &by_x {
        while j < by_x.len() && by_x[j].0 - xa <= TIE {
            j += 1;
        }
        let Some(&(first, _)) = by_x.get(j) else {
            break;
        };
        for &(xb, b) in &by_x[j..] {
            if xb - first > TIE {
                break;
            }
            out.push(Constraint {
                a: a.to_owned(),
                b: b.to_owned(),
                gap: 0.0,
                what: fixed_text(a, b),
            });
        }
    }
    out
}

fn fixed_by_estimate<'a>(p: &Problem<'a>) -> Vec<(f64, &'a str)> {
    let mut by_x: Vec<(f64, &str)> = p
        .fixed
        .iter()
        .filter_map(|k| Some((*p.est.get(k)?, k.as_str())))
        .collect();
    by_x.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    by_x
}

fn fixed_text(a: &str, b: &str) -> String {
    format!("`{a}` left of `{b}` as the layout fixes them")
}

/// The fixed places' order in `x`, checked against the estimates directly:
/// each `(a, b)` that the estimates order and `x` doesn't.
fn fixed_order_broken(p: &Problem<'_>, x: &BTreeMap<String, f64>) -> Vec<(String, String)> {
    let by_x = fixed_by_estimate(p);
    let mut out = Vec::new();
    // The rightmost in `x` of the places more than TIE left of the current.
    let mut most: Option<(f64, &str)> = None;
    let mut j = 0;
    for &(xb, b) in &by_x {
        while j < by_x.len() && xb - by_x[j].0 > TIE {
            let k = by_x[j].1;
            if let Some(&v) = x.get(k)
                && most.is_none_or(|(m, _)| v > m)
            {
                most = Some((v, k));
            }
            j += 1;
        }
        if let (Some((m, a)), Some(&v)) = (most, x.get(b))
            && v < m - 1e-6
        {
            out.push((a.to_owned(), b.to_owned()));
        }
    }
    out
}

/// A place's side: known (−1, 0, 1), or a 2-SAT literal (variable, true for
/// the right).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Side {
    Known(i8),
    Lit(usize, bool),
}

/// The sides of the axis: a 2-SAT over the free places and pairs.
struct Sides {
    side: BTreeMap<String, i8>,
    conflicts: Vec<String>,
}

fn find(uf: &mut [usize], mut a: usize) -> usize {
    while uf[a] != a {
        uf[a] = uf[uf[a]];
        a = uf[a];
    }
    a
}

fn unite(uf: &mut [usize], a: usize, b: usize) {
    let (a, b) = (find(uf, a), find(uf, b));
    if a != b {
        uf[a.max(b)] = a.min(b);
    }
}

/// The places that the inputs hold on the axis: each place `i` as two nodes,
/// `2i` its x and `2i + 1` its negation, the axis `2n`; a pair's place one
/// node with its mate's negation, a place given on the axis (its own mirror
/// image, or fixed there) one with the axis. An order of gap 0 is an edge
/// from `a` to `b` and from `b`'s negation to `a`'s; a place is held on the
/// axis where it is in one cycle of such edges with the axis. For each place,
/// whether it is held there, and the orders that hold it.
fn held_on_axis(p: &Problem<'_>, axis: f64, hard: &[Constraint]) -> Vec<Option<BTreeSet<usize>>> {
    let n = p.keys.len();
    let ix: BTreeMap<&str, usize> = p
        .keys
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect();
    let ax = 2 * n;
    let mut uf: Vec<usize> = (0..=ax).collect();
    for (i, k) in p.keys.iter().enumerate() {
        let mate = mate_of(p.mates, k);
        if mate == Some(k.as_str()) || (p.fixed.contains(k) && side_at(p.est[k], axis) == 0) {
            unite(&mut uf, 2 * i, ax);
            unite(&mut uf, 2 * i + 1, ax);
        }
        if let Some(m) = mate
            && m != k
            && let Some(&j) = ix.get(m)
        {
            unite(&mut uf, 2 * i, 2 * j + 1);
            unite(&mut uf, 2 * i + 1, 2 * j);
        }
    }
    let mut fwd: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ax + 1];
    let mut bwd: Vec<Vec<(usize, usize)>> = vec![Vec::new(); ax + 1];
    for (ci, c) in hard.iter().enumerate() {
        if c.gap > 0.0 || c.a == c.b {
            continue;
        }
        let (Some(&a), Some(&b)) = (ix.get(c.a.as_str()), ix.get(c.b.as_str())) else {
            continue;
        };
        for (u, v) in [(2 * a, 2 * b), (2 * b + 1, 2 * a + 1)] {
            let (u, v) = (find(&mut uf, u), find(&mut uf, v));
            if u != v {
                fwd[u].push((v, ci));
                bwd[v].push((u, ci));
            }
        }
    }
    let root = find(&mut uf, ax);
    // Breadth first from the axis, each node's step back towards it.
    let reach = |adj: &[Vec<(usize, usize)>]| -> Vec<Option<(usize, usize)>> {
        let mut back: Vec<Option<(usize, usize)>> = vec![None; ax + 1];
        let mut seen = vec![false; ax + 1];
        seen[root] = true;
        let mut queue = std::collections::VecDeque::from([root]);
        while let Some(u) = queue.pop_front() {
            for &(v, ci) in &adj[u] {
                if !seen[v] {
                    seen[v] = true;
                    back[v] = Some((u, ci));
                    queue.push_back(v);
                }
            }
        }
        back
    };
    let (from_axis, to_axis) = (reach(&fwd), reach(&bwd));
    let path = |back: &[Option<(usize, usize)>], mut v: usize, out: &mut BTreeSet<usize>| {
        while let Some((u, ci)) = back[v] {
            out.insert(ci);
            v = u;
        }
    };
    (0..n)
        .map(|i| {
            let r = find(&mut uf, 2 * i);
            if r == root {
                return Some(BTreeSet::new());
            }
            if from_axis[r].is_none() || to_axis[r].is_none() {
                return None;
            }
            let mut why = BTreeSet::new();
            path(&from_axis, r, &mut why);
            path(&to_axis, r, &mut why);
            Some(why)
        })
        .collect()
}

fn sides(p: &Problem<'_>, axis: f64, hard: &[Constraint]) -> Sides {
    let held = held_on_axis(p, axis, hard);
    let named = |why: &BTreeSet<usize>| -> Vec<String> {
        why.iter().map(|&i| hard[i].what.clone()).collect()
    };
    let fixed_on_axis = |k: &str| p.fixed.contains(k) && side_at(p.est[k], axis) == 0;
    // Each place's side or literal; each variable's preferred value.
    let mut of: BTreeMap<&str, Side> = BTreeMap::new();
    let mut prefer: Vec<bool> = Vec::new();
    let mut conflicts = Vec::new();
    for (i, k) in p.keys.iter().enumerate() {
        if of.contains_key(k.as_str()) {
            continue;
        }
        let mate = mate_of(p.mates, k).filter(|m| *m != k && p.est.contains_key(*m));
        if let Some(why) = &held[i] {
            of.insert(k, Side::Known(0));
            let mut said: BTreeSet<String> = named(why).into_iter().collect();
            if let Some(m) = mate {
                of.insert(m, Side::Known(0));
                said.insert(pair_text(k, m));
                for x in [k.as_str(), m] {
                    if fixed_on_axis(x) {
                        said.insert(format!("the layout fixes `{x}` on the symmetry axis"));
                    }
                }
                conflicts.push(format!("these can't hold together: {}", list(&said)));
            } else if p.fixed.contains(k) && !fixed_on_axis(k) {
                said.insert(format!("the layout fixes `{k}` off the symmetry axis"));
                if mate_of(p.mates, k) == Some(k.as_str()) {
                    said.insert(format!("`{k}` is its own mirror image"));
                }
                conflicts.push(format!("these can't hold together: {}", list(&said)));
            }
            continue;
        }
        match mate {
            Some(m) => {
                let (kf, mf) = (p.fixed.contains(k), p.fixed.contains(m));
                let (sk, sm) = (side_at(p.est[k], axis), side_at(p.est[m], axis));
                if kf && mf {
                    if sk != -sm {
                        conflicts.push(format!(
                            "these can't hold together: {}; the layout fixes both on one side of the symmetry axis",
                            pair_text(k, m)
                        ));
                    }
                    of.insert(k, Side::Known(sk));
                    of.insert(m, Side::Known(sm));
                } else if kf || mf {
                    let s = if kf { sk } else { -sm };
                    of.insert(k, Side::Known(s));
                    of.insert(m, Side::Known(-s));
                } else {
                    let v = prefer.len();
                    prefer.push(p.est[k] >= p.est[m]);
                    of.insert(k, Side::Lit(v, true));
                    of.insert(m, Side::Lit(v, false));
                }
            }
            None => {
                if p.fixed.contains(k) {
                    of.insert(k, Side::Known(side_at(p.est[k], axis)));
                } else {
                    let v = prefer.len();
                    prefer.push(p.est[k] >= axis);
                    of.insert(k, Side::Lit(v, true));
                }
            }
        }
    }
    // Literals as indices: 2v true, 2v + 1 false.
    let lit = |v: usize, t: bool| -> usize { 2 * v + usize::from(!t) };
    let n = prefer.len();
    let mut imp: Vec<Vec<(usize, usize)>> = vec![Vec::new(); 2 * n];
    let mut units: Vec<(usize, usize)> = Vec::new();
    for (ci, c) in hard.iter().enumerate() {
        let (Some(&sa), Some(&sb)) = (of.get(c.a.as_str()), of.get(c.b.as_str())) else {
            continue;
        };
        if c.a == c.b {
            continue;
        }
        match (sa, sb) {
            (Side::Known(a), Side::Known(b)) => {
                if a > b || (a == 0 && b == 0 && c.gap > 0.0) {
                    conflicts.push(format!(
                        "{} can't hold: the two places stand {} as the layout fixes them",
                        c.what,
                        if a == 0 && b == 0 {
                            "on the symmetry axis"
                        } else {
                            "the other way round about the symmetry axis"
                        }
                    ));
                }
            }
            (Side::Known(a), Side::Lit(v, t)) => {
                if a >= 0 {
                    units.push((lit(v, t), ci));
                }
            }
            (Side::Lit(v, t), Side::Known(b)) => {
                if b <= 0 {
                    units.push((lit(v, !t), ci));
                }
            }
            (Side::Lit(va, ta), Side::Lit(vb, tb)) => {
                // ¬A ∨ B: A → B, ¬B → ¬A.
                let (la, lb) = (lit(va, ta), lit(vb, tb));
                imp[la].push((lb, ci));
                imp[lb ^ 1].push((la ^ 1, ci));
            }
        }
    }
    // Propagates `start` (with its reason) over the implications from the
    // assignment `val`, into a copy; on a contradiction, the constraints on
    // the two chains that meet. Each assigned literal's parent literal and
    // reason are kept for every literal that is committed, so that a
    // contradiction names the whole chain back to the orders that forced it.
    type Val = Vec<Option<bool>>;
    type Parents = BTreeMap<usize, (Option<usize>, Option<usize>)>;
    let propagate = |val: &Val,
                     parents: &Parents,
                     start: &[(usize, Option<usize>)]|
     -> Result<(Val, Parents), BTreeSet<usize>> {
        let mut val = val.clone();
        let mut parent: Parents = parents.clone();
        let chain = |parent: &Parents, mut l: usize| {
            let mut out = BTreeSet::new();
            while let Some(&(from, why)) = parent.get(&l) {
                if let Some(w) = why {
                    out.insert(w);
                }
                match from {
                    Some(f) => l = f,
                    None => break,
                }
            }
            out
        };
        let mut queue: Vec<usize> = Vec::new();
        for &(l, why) in start {
            let (v, t) = (l / 2, l % 2 == 0);
            match val[v] {
                Some(x) if x == t => {}
                Some(_) => {
                    let mut bad = chain(&parent, l ^ 1);
                    if let Some(w) = why {
                        bad.insert(w);
                    }
                    return Err(bad);
                }
                None => {
                    val[v] = Some(t);
                    parent.insert(l, (None, why));
                    queue.push(l);
                }
            }
        }
        while let Some(l) = queue.pop() {
            for &(m, why) in &imp[l] {
                let (v, t) = (m / 2, m % 2 == 0);
                match val[v] {
                    Some(x) if x == t => {}
                    Some(_) => {
                        let mut bad = chain(&parent, l);
                        bad.extend(chain(&parent, m ^ 1));
                        bad.insert(why);
                        return Err(bad);
                    }
                    None => {
                        val[v] = Some(t);
                        parent.insert(m, (Some(l), Some(why)));
                        queue.push(m);
                    }
                }
            }
        }
        Ok((val, parent))
    };
    let mut val: Val = vec![None; n];
    let mut parents: Parents = BTreeMap::new();
    // The units, one at a time, so that a contradiction among them names
    // its own orders and the others stand.
    for &(l, why) in &units {
        match propagate(&val, &parents, &[(l, Some(why))]) {
            Ok((v, ps)) => (val, parents) = (v, ps),
            Err(bad) => conflicts.push(format!(
                "these can't hold together with the sides of the symmetry axis that the layout fixes: {}",
                list(&bad.iter().map(|&i| hard[i].what.clone()).collect())
            )),
        }
    }
    for v in 0..n {
        if val[v].is_some() {
            continue;
        }
        let want = lit(v, prefer[v]);
        match propagate(&val, &parents, &[(want, None)]) {
            Ok((next, ps)) => (val, parents) = (next, ps),
            Err(first) => match propagate(&val, &parents, &[(want ^ 1, None)]) {
                Ok((next, ps)) => (val, parents) = (next, ps),
                Err(second) => {
                    let bad: BTreeSet<String> = first
                        .union(&second)
                        .map(|&i| hard[i].what.clone())
                        .collect();
                    conflicts.push(format!(
                        "these can't hold together on either side of the symmetry axis: {}",
                        list(&bad)
                    ));
                    val[v] = Some(prefer[v]);
                }
            },
        }
    }
    let side = of
        .iter()
        .map(|(k, s)| {
            let s = match *s {
                Side::Known(s) => s,
                Side::Lit(v, t) => {
                    if val[v].unwrap_or(prefer[v]) == t {
                        1
                    } else {
                        -1
                    }
                }
            };
            ((*k).to_owned(), s)
        })
        .collect();
    Sides { side, conflicts }
}

/// A distance edge between classes: `to >= from + gap`, of hard constraint
/// `why` (none for what the inputs leave open).
#[derive(Clone)]
struct Edge {
    from: usize,
    to: usize,
    gap: f64,
    why: Option<usize>,
}

/// Places every key: sides, then distances (see the module's doc).
pub(super) fn place(p: &Problem<'_>) -> Placed {
    let mut all_hard: Vec<Constraint> = p.hard.to_vec();
    all_hard.extend(fixed_order(p));
    let hard = &all_hard[..];
    let mut conflicts: Vec<String> = Vec::new();
    let side: BTreeMap<String, i8> = match p.axis {
        Some(axis) => {
            let s = sides(p, axis, hard);
            conflicts.extend(s.conflicts);
            s.side
        }
        None => p.keys.iter().map(|k| (k.clone(), 1)).collect(),
    };
    let axis = p.axis.unwrap_or(0.0);
    let out_of = |k: &str| -> f64 {
        if p.axis.is_some() {
            (p.est[k] - axis).abs()
        } else {
            p.est[k]
        }
    };
    // Classes: a mirror pair on opposite sides one, any other place its own.
    let class_name = |k: &str| -> String {
        match mate_of(p.mates, k) {
            Some(m) if m != k && side[k] != 0 && side.get(m).copied() == Some(-side[k]) => {
                k.min(m).to_owned()
            }
            _ => k.to_owned(),
        }
    };
    let mut class_ix: BTreeMap<String, usize> = BTreeMap::new();
    let mut members: Vec<Vec<String>> = Vec::new();
    let mut of: BTreeMap<String, usize> = BTreeMap::new();
    for k in p.keys {
        let c = class_name(k);
        let i = *class_ix.entry(c).or_insert_with(|| {
            members.push(Vec::new());
            members.len() - 1
        });
        members[i].push(k.clone());
        of.insert(k.clone(), i);
    }
    let n = members.len();
    let pinned: Vec<bool> = (0..n)
        .map(|i| p.axis.is_some() && members[i].iter().all(|k| side[k] == 0))
        .collect();
    // A class's least distance; off the axis at least 1, so that a pair's
    // two places stand apart.
    let least = if p.axis.is_some() { 1.0 } else { 0.0 };
    let base: Vec<f64> = (0..n)
        .map(|i| {
            if pinned[i] {
                0.0
            } else {
                members[i].iter().map(|k| (p.base)(k)).fold(least, f64::max)
            }
        })
        .collect();

    // The hard constraints as distance edges on the sides; across the axis,
    // a sum of two distances.
    let mut edges: Vec<Edge> = Vec::new();
    let mut across: Vec<(usize, usize, f64, usize)> = Vec::new();
    for (ci, c) in hard.iter().enumerate() {
        let (Some(&a), Some(&b)) = (of.get(&c.a), of.get(&c.b)) else {
            continue;
        };
        if c.a == c.b {
            continue;
        }
        let (sa, sb) = (side[&c.a], side[&c.b]);
        let edge = |from: usize, to: usize| Edge {
            from,
            to,
            gap: c.gap,
            why: Some(ci),
        };
        match (sa, sb) {
            (1, 1) | (0, 1) => edges.push(edge(a, b)),
            (-1, -1) | (-1, 0) => edges.push(edge(b, a)),
            (-1, 1) => across.push((a, b, c.gap, ci)),
            // Both on the axis, at 0, which holds where its gap is 0; or
            // against the sides: `sides` has reported either.
            _ => {}
        }
    }

    // Positive cycles: each named by its constraints, one of them dropped,
    // until none is left.
    let mut dropped: BTreeSet<usize> = BTreeSet::new();
    loop {
        let live: Vec<&Edge> = edges
            .iter()
            .filter(|e| e.why.is_none_or(|w| !dropped.contains(&w)))
            .collect();
        match positive_cycle(n, &base, &pinned, &live) {
            None => break,
            Some(cycle) => {
                let whys: BTreeSet<usize> = cycle.iter().filter_map(|e| e.why).collect();
                let mut said: BTreeSet<String> =
                    whys.iter().map(|&i| hard[i].what.clone()).collect();
                for e in &cycle {
                    for &c in &[e.from, e.to] {
                        if members[c].len() == 2 {
                            said.insert(pair_text(&members[c][0], &members[c][1]));
                        }
                        if pinned[c] {
                            said.insert(format!("`{}` stands on the symmetry axis", members[c][0]));
                        }
                    }
                }
                conflicts.push(format!("these can't hold together: {}", list(&said)));
                match whys.iter().next_back() {
                    Some(&w) => {
                        dropped.insert(w);
                    }
                    None => break,
                }
            }
        }
    }
    let hard_live: Vec<Edge> = edges
        .iter()
        .filter(|e| e.why.is_none_or(|w| !dropped.contains(&w)))
        .cloned()
        .collect();

    // The distances: longest paths from each class's least, over the hard
    // edges, `soft` and the sums across the axis.
    let solve = |soft: &[Edge]| -> Vec<f64> {
        let mut d = base.clone();
        let all: Vec<&Edge> = hard_live.iter().chain(soft.iter()).collect();
        for _ in 0..(n + 2) {
            let mut changed = false;
            for e in &all {
                let want = d[e.from] + e.gap;
                if want > d[e.to] + 1e-9 && !pinned[e.to] {
                    d[e.to] = want;
                    changed = true;
                }
            }
            for &(a, b, g, ci) in &across {
                if dropped.contains(&ci) {
                    continue;
                }
                let want = g - d[a];
                if want > d[b] + 1e-9 && !pinned[b] {
                    d[b] = want;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        d
    };

    // What the inputs leave open, each half's own: its places outward from
    // the axis by their estimates (the places on the axis first), ties by the
    // estimate's order of the names outward, along a topological order of
    // the hard constraints' components, so that it never contradicts them.
    // Estimates to a thousandth of a nanometre, as an order needs whole keys.
    let comp = components(n, &hard_live);
    let mut by_est: Vec<&String> = p.keys.iter().collect();
    by_est.sort_by(|a, b| p.est[*a].total_cmp(&p.est[*b]).then_with(|| a.cmp(b)));
    let rank: BTreeMap<&str, i64> = by_est
        .iter()
        .enumerate()
        .map(|(r, k)| (k.as_str(), r as i64))
        .collect();
    let halves: &[i8] = if p.axis.is_some() { &[1, -1] } else { &[1] };
    let mut d: Vec<f64> = vec![0.0; n];
    for &half in halves {
        let on_half = |i: usize| -> &str {
            members[i]
                .iter()
                .find(|k| side[k.as_str()] == half || side[k.as_str()] == 0)
                .unwrap_or(&members[i][0])
                .as_str()
        };
        let order = extension(n, &comp, &hard_live, |i| {
            let k = on_half(i);
            (
                u8::from(!pinned[i]),
                (out_of(k) * 1000.0).round() as i64,
                i64::from(half) * rank[k],
            )
        });
        let seq: Vec<usize> = order
            .iter()
            .copied()
            .filter(|&i| pinned[i] || members[i].iter().any(|k| side[k] == half))
            .collect();
        let mut soft: Vec<Edge> = Vec::new();
        for w in seq.windows(2) {
            if comp[w[0]] != comp[w[1]] {
                soft.push(Edge {
                    from: w[0],
                    to: w[1],
                    gap: 0.0,
                    why: None,
                });
            }
        }
        let cols: Vec<usize> = seq
            .iter()
            .copied()
            .filter(|&i| members[i].iter().any(|k| p.columns.contains(k)))
            .collect();
        for w in cols.windows(2) {
            if comp[w[0]] != comp[w[1]]
                && (out_of(on_half(w[0])) - out_of(on_half(w[1]))).abs() > 2.0
            {
                soft.push(Edge {
                    from: w[0],
                    to: w[1],
                    gap: p.col_pitch,
                    why: None,
                });
            }
        }
        // Each half's solve keeps every hard constraint, and so does the
        // larger of the two distances: an edge's lower bound and a sum's
        // hold for the larger where they hold for each.
        for (di, si) in d.iter_mut().zip(solve(&soft)) {
            *di = di.max(si);
        }
    }
    let x: BTreeMap<String, f64> = p
        .keys
        .iter()
        .map(|k| {
            let s = if p.axis.is_some() {
                f64::from(side[k])
            } else {
                1.0
            };
            (k.clone(), s * d[of[k]])
        })
        .collect();

    // Every hard constraint, mirror relation, fixed side and the fixed
    // places' order hold, or a conflict above names them; checked here on
    // the result, against the inputs as given.
    let mut broken: Vec<String> = Vec::new();
    {
        let named = |s: &str| conflicts.iter().any(|c| c.contains(s));
        for (ci, c) in hard.iter().enumerate() {
            if let (Some(xa), Some(xb)) = (x.get(&c.a), x.get(&c.b))
                && c.a != c.b
                && xb - xa < c.gap - 1e-6
                && !dropped.contains(&ci)
                && !named(&c.what)
            {
                broken.push(format!("{} isn't held", c.what));
            }
        }
        for (a, b) in fixed_order_broken(p, &x) {
            let what = fixed_text(&a, &b);
            if !named(&what) && !named(&format!("`{b}`")) {
                broken.push(format!("{what} isn't held"));
            }
        }
        if let Some(axis) = p.axis {
            for k in p.keys {
                match mate_of(p.mates, k) {
                    Some(m) if m == k => {
                        if x[k].abs() > 1e-6 && !named(&format!("`{k}`")) {
                            broken.push(format!(
                                "`{k}` is its own mirror image, off the symmetry axis"
                            ));
                        }
                    }
                    Some(m) if k.as_str() < m && x.contains_key(m) => {
                        let t = pair_text(k, m);
                        if ((x[k] + x[m]).abs() > 1e-6 || (x[k] - x[m]).abs() < 0.5) && !named(&t) {
                            broken.push(format!("{t}, which isn't held"));
                        }
                    }
                    _ => {}
                }
                if p.fixed.contains(k) {
                    let got: i8 = if x[k].abs() < 1e-6 {
                        0
                    } else if x[k] > 0.0 {
                        1
                    } else {
                        -1
                    };
                    if got != side_at(p.est[k], axis) && !named(&format!("`{k}`")) {
                        broken.push(format!("the layout fixes `{k}` on the other side of the symmetry axis, which isn't held"));
                    }
                }
            }
        }
    }
    conflicts.extend(broken);
    Placed { x, conflicts }
}

/// A positive cycle of `edges` from the least distances `base` (classes
/// `pinned` at 0 don't move), as its edges, where there is one.
fn positive_cycle<'a>(
    n: usize,
    base: &[f64],
    pinned: &[bool],
    edges: &[&'a Edge],
) -> Option<Vec<&'a Edge>> {
    let mut d = base.to_vec();
    let mut pred: Vec<Option<usize>> = vec![None; n];
    let mut last = None;
    for _ in 0..=n {
        last = None;
        for (ei, e) in edges.iter().enumerate() {
            let want = d[e.from] + e.gap;
            if want > d[e.to] + 1e-9 {
                if pinned[e.to] {
                    // An edge that would move a place off the axis: a cycle
                    // through the axis, as its own.
                    return Some(vec![e]);
                }
                d[e.to] = want;
                pred[e.to] = Some(ei);
                last = Some(e.to);
            }
        }
        last?;
    }
    // Walk back n steps to land on the cycle, then around it.
    let mut v = last?;
    for _ in 0..n {
        v = edges[pred[v]?].from;
    }
    let start = v;
    let mut cycle = Vec::new();
    loop {
        let e = edges[pred[v]?];
        cycle.push(e);
        v = e.from;
        if v == start {
            break;
        }
    }
    Some(cycle)
}

/// Each class's strongly connected component of `edges` (Tarjan's, kept
/// iterative).
fn components(n: usize, edges: &[Edge]) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in edges {
        adj[e.from].push(e.to);
    }
    let mut index = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on = vec![false; n];
    let mut stack = Vec::new();
    let mut comp = vec![usize::MAX; n];
    let mut next = 0;
    let mut count = 0;
    for root in 0..n {
        if index[root] != usize::MAX {
            continue;
        }
        let mut work: Vec<(usize, usize)> = vec![(root, 0)];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(root);
        on[root] = true;
        while let Some(&mut (v, ref mut i)) = work.last_mut() {
            if *i < adj[v].len() {
                let w = adj[v][*i];
                *i += 1;
                if index[w] == usize::MAX {
                    index[w] = next;
                    low[w] = next;
                    next += 1;
                    stack.push(w);
                    on[w] = true;
                    work.push((w, 0));
                } else if on[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                work.pop();
                if let Some(&(u, _)) = work.last() {
                    low[u] = low[u].min(low[v]);
                }
                if low[v] == index[v] {
                    while let Some(w) = stack.pop() {
                        on[w] = false;
                        comp[w] = count;
                        if w == v {
                            break;
                        }
                    }
                    count += 1;
                }
            }
        }
    }
    comp
}

/// A topological order of the components of `edges`, each class with its
/// component, ties by `key`.
fn extension<K: Ord + Clone>(
    n: usize,
    comp: &[usize],
    edges: &[Edge],
    key: impl Fn(usize) -> K,
) -> Vec<usize> {
    let nc = comp.iter().copied().max().map_or(0, |m| m + 1);
    let mut succ: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); nc];
    for e in edges {
        if comp[e.from] != comp[e.to] {
            succ[comp[e.from]].insert(comp[e.to]);
        }
    }
    let mut indeg = vec![0usize; nc];
    for s in &succ {
        for &t in s {
            indeg[t] += 1;
        }
    }
    let mut inside: Vec<Vec<usize>> = vec![Vec::new(); nc];
    for i in 0..n {
        inside[comp[i]].push(i);
    }
    let ckey: Vec<K> = (0..nc)
        .map(|c| {
            inside[c]
                .iter()
                .map(|&i| key(i))
                .min()
                .expect("a component has a class")
        })
        .collect();
    let mut ready: BTreeSet<(K, usize)> = (0..nc)
        .filter(|&c| indeg[c] == 0)
        .map(|c| (ckey[c].clone(), c))
        .collect();
    let mut out = Vec::with_capacity(n);
    while let Some((_, c)) = ready.pop_first() {
        let mut cls = inside[c].clone();
        cls.sort_by_key(|&i| key(i));
        out.extend(cls);
        for &t in &succ[c] {
            indeg[t] -= 1;
            if indeg[t] == 0 {
                ready.insert((ckey[t].clone(), t));
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
