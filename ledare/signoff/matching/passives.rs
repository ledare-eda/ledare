// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching rules as they hold a group of PDK resistors or of MIM
//! capacitors, measured from their units, a resistor's strips and a
//! capacitor's top plates, where a group of transistors' measure fingers,
//! as matching_passives.py's rules measured them: the unit devices, the current direction, the
//! dummies, and why a rule that guards against what a kind lacks doesn't
//! apply to it. The rules that read the units' places alone are the
//! crate's own, as for fingers.

use std::collections::{HashMap, HashSet};

use geometry::Rect;
use static_bvh::StaticBvh;

use super::python_numbers::{Num, in_words, max_float, min_float, three_digits, um};
use super::{
    Axis, CURRENT_DIRECTION, DUMMIES, Held, Kind, Measured, Ordered, Rule, Side, UNIT_DEVICES,
    Unit, of_units, rule, thousandth,
};

/// Why each rule that guards against what a kind lacks doesn't apply to
/// it, by the rule, as matching_passives.py stated them.
const RESISTOR: [(&str, &str); 3] = [
    (
        super::SAME_DIFFUSION_LENGTHS,
        "a strip has no diffusion beside a gate, whose stress the rule weighs as BSIM4's SA and \
         SB do",
    ),
    (
        super::SAME_WELL_EDGES,
        "the well's proximity, which the rule weighs as BSIM4 does, moves a channel's threshold, \
         not a strip's resistance",
    ),
    (
        super::SAME_CONTACTS,
        "a strip has no source or drain beside a gate, where the rule compares where the \
         contacts stand",
    ),
];

const CAPACITOR: [(&str, &str); 7] = [
    (
        super::GATE_DIRECTION,
        "a plate carries no current along it: unit devices holds its sides as drawn",
    ),
    (
        super::CURRENT_DIRECTION,
        "a capacitor's current crosses its dielectric, the same way in every plate",
    ),
    (
        super::SAME_WELL,
        "a MIM's plates are metal, with no well of their own",
    ),
    (
        super::SAME_CONTACTS,
        "a plate has no source or drain beside a gate, where the rule compares where the \
         contacts stand",
    ),
    (
        super::SAME_DIFFUSION_LENGTHS,
        "a plate has no diffusion beside a gate, whose stress the rule weighs as BSIM4's SA and \
         SB do",
    ),
    (
        super::SAME_WELL_EDGES,
        "the well's proximity, which the rule weighs as BSIM4 does, moves a channel's threshold, \
         not a plate's capacitance",
    ),
    (
        super::NO_MIM,
        "its members are MIM capacitors, whose top plates are the MIM that the guideline keeps \
         circuitry from under",
    ),
];

fn table(kind: Kind) -> &'static [(&'static str, &'static str)] {
    match kind {
        Kind::Resistor => &RESISTOR,
        Kind::Capacitor => &CAPACITOR,
    }
}

/// The rules that don't apply to a group of `kind`.
pub fn inapplicable_rules(kind: Kind) -> Vec<&'static str> {
    table(kind).iter().map(|(name, _)| *name).collect()
}

/// `rule` as it holds a group of `kind` that it doesn't apply to, passed,
/// with why; None where it applies (`inapplicable`).
pub(super) fn inapplicable(kind: Kind, rule: &str) -> Option<Rule> {
    let table = table(kind);
    let &(name, why) = table.iter().find(|(name, _)| *name == rule)?;
    let mut found = super::rule(name, 0.0, 0.0, "", true, format!("doesn't apply: {why}"));
    found.inapplicable = why;
    Some(found)
}

fn size(key: &(i128, i128)) -> String {
    format!(
        "{} x {} um",
        three_digits(thousandth(key.0)),
        three_digits(thousandth(key.1))
    )
}

fn counted(counts: &Ordered<&str, usize>) -> String {
    let named: Vec<String> = (counts.iter())
        .map(|(name, n)| format!("{n} of {name}"))
        .collect();
    in_words(&named)
}

fn cuts(cuts: &[i64]) -> String {
    let words: Vec<String> = cuts.iter().map(i64::to_string).collect();
    in_words(&words)
}

/// `unit_devices`: every unit one size, W x L as drawn, and a strip's heads
/// with the same cuts.
pub(super) fn unit_devices(kind: Kind, members: &[Held]) -> Rule {
    let noun = kind.words().unit;
    let mut sizes: Ordered<(i128, i128), Ordered<&str, usize>> = Ordered::new();
    let mut heads: Ordered<Vec<i64>, Ordered<&str, usize>> = Ordered::new();
    for m in members {
        for u in &m.units {
            *sizes
                .entry((u.width(), u.length()), Ordered::new)
                .entry(m.name, || 0) += 1;
            if kind == Kind::Resistor {
                let mut cuts = u.contacts.clone();
                cuts.sort_unstable();
                *heads.entry(cuts, Ordered::new).entry(m.name, || 0) += 1;
            }
        }
    }
    let keys = &sizes.keys;
    let value = (keys.iter().enumerate())
        .flat_map(|(i, a)| {
            (keys[i + 1..].iter()).map(move |b| (a.0 - b.0).abs().max((a.1 - b.1).abs()))
        })
        .max()
        .unwrap_or(0);
    let mut alike = Vec::new();
    if sizes.len() == 1 {
        alike.push(format!("every {noun} {}", size(&keys[0])));
    } else {
        let mut order: Vec<usize> = (0..keys.len()).collect();
        order.sort_by(|&a, &b| keys[b].cmp(&keys[a]));
        let described: Vec<String> = (order.iter())
            .map(|&i| format!("{} ({})", size(&keys[i]), counted(&sizes.values[i])))
            .collect();
        alike.push(format!(
            "{noun}s of {} sizes, W x L: {}",
            sizes.len(),
            described.join("; ")
        ));
    }
    if heads.len() == 1 {
        let each = &heads.keys[0];
        let distinct: HashSet<&i64> = each.iter().collect();
        if distinct.len() == 1 {
            let plural = if each[0] != 1 { "s" } else { "" };
            alike.push(format!("each head of {} cut{plural}", each[0]));
        } else {
            alike.push(format!("its heads of {} cuts", cuts(each)));
        }
    } else if !heads.is_empty() {
        let mut order: Vec<usize> = (0..heads.len()).collect();
        order.sort_by(|&a, &b| heads.keys[b].cmp(&heads.keys[a]));
        let described: Vec<String> = (order.iter())
            .map(|&i| format!("{} ({})", cuts(&heads.keys[i]), counted(&heads.values[i])))
            .collect();
        alike.push(format!(
            "heads of {} kinds, by their cuts: {}",
            heads.len(),
            described.join("; ")
        ));
    }
    let passed = sizes.len() == 1 && heads.len() <= 1;
    rule(
        UNIT_DEVICES,
        thousandth(value),
        0.0,
        "um",
        passed,
        alike.join(", "),
    )
}

/// `current_direction`: the fractions of the members' strips with terminal
/// a first (below, or on the left), the same for each; a dummy, whose ends
/// are one net, has none.
pub(super) fn current_direction(members: &[Held]) -> Rule {
    let along_x = (members.iter()).all(|m| m.units.iter().all(|u| u.direction == Some(Axis::X)));
    let side = if along_x { "on the left" } else { "below" };
    let mut fractions: Ordered<&str, f64> = Ordered::new();
    let mut counts: Vec<(usize, &str, usize)> = Vec::new();
    for m in members {
        let conducting: Vec<&&Unit> = m.units.iter().filter(|u| u.a_side.is_some()).collect();
        if conducting.is_empty() {
            continue;
        }
        let first = (conducting.iter())
            .filter(|u| matches!(u.a_side, Some(Side::Left | Side::Bottom)))
            .count();
        let fraction = python_format::true_divide(first as i64, conducting.len() as i64);
        fractions.insert(m.name, fraction);
        counts.push((first, m.name, conducting.len()));
    }
    let spread = match (
        max_float(fractions.values().copied()),
        min_float(fractions.values().copied()),
    ) {
        (Some(most), Some(least)) => most - least,
        _ => 0.0,
    };
    let detail = if counts.is_empty() {
        "every member's ends are one net".to_string()
    } else {
        format!(
            "terminal a {side}: {}, {} % apart",
            of_units(&counts, "strip"),
            three_digits(spread * 100.0)
        )
    };
    rule(
        CURRENT_DIRECTION,
        spread * 100.0,
        0.0,
        "%",
        spread < 1e-9,
        detail,
    )
}

/// Every side of a unit, passive_shapes.py's `SIDES`.
const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Bottom, Side::Top];

/// The sides of a unit that the dummies hold, across its current: a
/// strip's long sides, and a plate's four (`_sides`).
fn sides(u: &Unit) -> &'static [Side] {
    match u.direction {
        Some(Axis::Y) => &[Side::Left, Side::Right],
        Some(Axis::X) => &[Side::Bottom, Side::Top],
        None => &SIDES,
    }
}

/// The gap from `b` beyond its `side` to `o` where `o` faces it there,
/// overlapping it along that side: `_facing`'s test of one unit.
fn gap_to(b: &Rect, side: Side, o: &Rect) -> Option<i128> {
    let gap = match side {
        Side::Left | Side::Right => {
            if o.y1.min(b.y1) <= o.y0.max(b.y0) {
                return None;
            }
            if side == Side::Left {
                i128::from(b.x0) - i128::from(o.x1)
            } else {
                i128::from(o.x0) - i128::from(b.x1)
            }
        }
        Side::Bottom | Side::Top => {
            if o.x1.min(b.x1) <= o.x0.max(b.x0) {
                return None;
            }
            if side == Side::Bottom {
                i128::from(b.y0) - i128::from(o.y1)
            } else {
                i128::from(o.y0) - i128::from(b.y1)
            }
        }
    };
    (gap >= 0).then_some(gap)
}

/// `_facing`: the nearest of the units `others` facing unit `at` beyond
/// its `side`, overlapping it along that side, with the gap between them,
/// the first of the nearest; None if none does.
fn facing(at: usize, side: Side, others: &[usize], units: &[Unit]) -> Option<(usize, i128)> {
    let b = &units[at].body;
    let mut best: Option<(usize, i128)> = None;
    for &i in others {
        if i == at {
            continue;
        }
        let Some(gap) = gap_to(b, side, &units[i].body) else {
            continue;
        };
        if best.is_none_or(|(_, nearest)| gap < nearest) {
            best = Some((i, gap));
        }
    }
    best
}

/// The least gap from `b` beyond its `side` to a unit whose body's box lies
/// within `bbox`, None where none within it can face `b` there: each test
/// of `gap_to` on a body, relaxed to its box, which every edge of the body
/// lies within.
fn least_gap(b: &Rect, side: Side, bbox: &Rect) -> Option<i128> {
    let along = match side {
        Side::Left | Side::Right => bbox.y1 > b.y0 && bbox.y0 < b.y1,
        Side::Bottom | Side::Top => bbox.x1 > b.x0 && bbox.x0 < b.x1,
    };
    let beyond = match side {
        Side::Left => bbox.x0 <= b.x0,
        Side::Right => bbox.x1 >= b.x1,
        Side::Bottom => bbox.y0 <= b.y0,
        Side::Top => bbox.y1 >= b.y1,
    };
    if !(along && beyond) {
        return None;
    }
    let gap = match side {
        Side::Left => i128::from(b.x0) - i128::from(bbox.x1),
        Side::Right => i128::from(bbox.x0) - i128::from(b.x1),
        Side::Bottom => i128::from(b.y0) - i128::from(bbox.y1),
        Side::Top => i128::from(bbox.y0) - i128::from(b.y1),
    };
    Some(gap.max(0))
}

/// `facing` of the units that `tree` holds by their bodies' boxes: the
/// same unit, the nearest, and the first of the nearest in the units'
/// order however the tree meets them. A subtree whose least gap is past
/// the nearest found is passed over; one that ties it is read, for a
/// unit before the one found.
fn facing_in(
    tree: &StaticBvh<Rect, usize>,
    at: usize,
    side: Side,
    mut body: impl FnMut(usize) -> Rect,
) -> Option<(usize, i128)> {
    let b = &body(at);
    let mut best: Option<(usize, i128)> = None;
    let mut stack: Vec<usize> = if tree.is_empty() { Vec::new() } else { vec![0] };
    while let Some(n) = stack.pop() {
        let node = tree.node(n);
        let Some(least) = least_gap(b, side, &node.summary) else {
            continue;
        };
        if best.is_some_and(|(_, nearest)| least > nearest) {
            continue;
        }
        if !node.is_leaf {
            // Pop the closest box first. In a long row, walking left to
            // right for a left neighbour would visit every earlier strip.
            let start = stack.len();
            stack.extend_from_slice(tree.children(node));
            stack[start..].sort_unstable_by_key(|&child| {
                std::cmp::Reverse(least_gap(b, side, &tree.node(child).summary))
            });
            continue;
        }
        for &i in tree.leaf_items(node) {
            if i == at {
                continue;
            }
            let Some(gap) = gap_to(b, side, &body(i)) else {
                continue;
            };
            if best.is_none_or(|(first, nearest)| (gap, i) < (nearest, first)) {
                best = Some((i, gap));
            }
        }
    }
    best
}

/// `facing` of the cell's units of `kind`, by the tree of their bodies
/// where this query reads one.
fn facing_of_kind(measured: &Measured, kind: Kind, at: usize, side: Side) -> Option<(usize, i128)> {
    match measured.units_of_kind(kind) {
        (_, Some(tree)) => facing_in(tree, at, side, |i| measured.units[i].body),
        (same, None) => facing(at, side, same, &measured.units),
    }
}

/// `end_dummies`: an identical unit, aligned, beside every unit on each side
/// across its current, as near as the group's widest gap between its own
/// neighbouring units, of the cell's units of `kind`.
pub(super) fn dummies(kind: Kind, members: &[Held], measured: &Measured) -> Rule {
    let noun = kind.words().unit;
    let units = &measured.units;
    let own: HashSet<usize> = members
        .iter()
        .flat_map(|m| m.unit_indices.iter().copied())
        .collect();
    let mut nearest: HashMap<(usize, Side), Option<(usize, i128)>> = HashMap::new();
    let mut reach: i128 = 0;
    for m in members {
        for &i in m.unit_indices {
            for &side in sides(&units[i]) {
                let found = facing_of_kind(measured, kind, i, side);
                nearest.insert((i, side), found);
                if let Some((v, gap)) = found
                    && own.contains(&v)
                {
                    reach = reach.max(gap);
                }
            }
        }
    }
    if reach == 0 {
        // No member faces another across its current, as strips end to end
        // don't: the group's widest gap between its own facing units, on
        // any side, says how near beside is.
        let mine: Vec<usize> = members
            .iter()
            .flat_map(|m| m.unit_indices.iter().copied())
            .collect();
        for &i in &mine {
            for side in SIDES {
                if let Some((_, gap)) = facing(i, side, &mine, units) {
                    reach = reach.max(gap);
                }
            }
        }
    }
    let mut ends: Ordered<&str, usize> = Ordered::new();
    for m in members {
        let mut short = 0;
        for &i in m.unit_indices {
            let u = &units[i].body;
            let beside = |side: &Side| -> bool {
                let Some(Some((v, gap))) = nearest.get(&(i, *side)) else {
                    return false;
                };
                let o = &units[*v].body;
                let aligned = if matches!(side, Side::Left | Side::Right) {
                    (o.y0, o.y1) == (u.y0, u.y1)
                } else {
                    (o.x0, o.x1) == (u.x0, u.x1)
                };
                *gap <= reach && o.spans() == u.spans() && aligned
            };
            if !sides(&units[i]).iter().all(beside) {
                short += 1;
            }
        }
        ends.insert(m.name, short);
    }
    let count: usize = ends.values().sum();
    let within = format!(
        "within {}, the group's widest gap between its {noun}s",
        um(Num::Int(reach))
    );
    let detail = if count == 0 {
        format!("an identical {noun} beside every {noun} on each side, {within}")
    } else {
        let counts: Vec<(usize, &str, usize)> = (members.iter())
            .map(|m| {
                (
                    ends.get(&m.name).copied().unwrap_or(0),
                    m.name,
                    m.units.len(),
                )
            })
            .filter(|c| c.0 != 0)
            .collect();
        format!(
            "without an identical {noun} beside it {within}: {}",
            of_units(&counts, noun)
        )
    };
    rule(DUMMIES, count as f64, 0.0, "", count == 0, detail)
}

#[test]
fn nearest_strip_search_prunes_long_rows_and_columns() {
    for side in [Side::Left, Side::Bottom] {
        let bodies: Vec<_> = (0..1024)
            .map(|i| {
                let (x, y) = if side == Side::Left {
                    (2 * i, 0)
                } else {
                    (0, 2 * i)
                };
                Rect {
                    x0: x,
                    y0: y,
                    x1: x + 1,
                    y1: y + 1,
                }
            })
            .collect();
        let tree = static_bvh::rect_bvh(bodies.iter().enumerate().map(|(i, &r)| (r, i)).collect());
        let mut reads = 0;
        for at in 1..bodies.len() {
            let found = facing_in(&tree, at, side, |i| {
                reads += 1;
                bodies[i]
            });
            assert_eq!(found, Some((at - 1, 1)));
        }
        assert!(reads < 32 * bodies.len(), "{reads} body reads");
    }
}
