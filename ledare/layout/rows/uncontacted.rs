// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which shared regions a row of transistors draws without a contact: the
//! rows' rule, which they apply when they place a row, after its groups are
//! planned (decisions/rows.md, "A row draws a shared region without a
//! contact where its net is a series node that nothing else joins, ...";
//! proposals/done/uncontacted_stacks.md, "Which regions"); and those regions as
//! the placed rows carry them to the routing's joins, which refuse a join on
//! one's net ([`regions`]).
//!
//! The rule reads the block's module, which the placement's request carries
//! for every row that the block draws, a subcell's too, the tap rows placed
//! with the row and the descriptor's figures; never the routing, so that a
//! wire added elsewhere changes nothing that it decides. Rules 1 to 7 judge
//! each row's regions ([`joins`]); rule 8 then keeps every matched group's
//! transistors contacted alike across the rows placed together
//! ([`alike`]).

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{Module, device, intent, module};
use devices::mos::{self, Group, SHARE};
use placed_rust_proto::ledare::rows as view;
use tech::Tech;

use crate::Result;
use crate::planning::MosRow;

/// The series nodes of `module`, by net, each with its two MOSFETs, sorted:
/// each net that is no port of the module (rule 1), on which the module has
/// exactly two terminals, the source or the drain of a MOSFET each (rule 2),
/// two MOSFETs of one gate each in the whole layout, their fingers times
/// their multiplier 1, so that the net stands in one region (rule 3). A
/// gate, a bulk, a passive's end, a diode's, an instance's port or an ideal
/// element's terminal on a net is a third thing to join, and so is a
/// MOSFET's other terminal on it.
pub fn series_nodes(module: &Module) -> BTreeMap<String, [String; 2]> {
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        return BTreeMap::new();
    };
    let ports: BTreeSet<&str> = module.ports.iter().map(|p| p.name.as_str()).collect();
    // By net, its terminals: each its device's or instance's name, and
    // whether it is the source or the drain of a MOSFET of one gate.
    let mut on: BTreeMap<&str, Vec<(&str, bool)>> = BTreeMap::new();
    for d in &netlist.devices {
        let Some(kind) = &d.kind else {
            continue;
        };
        // Its terminals' nets, each with whether it is a source or a drain
        // of a MOSFET of one gate.
        let terminals: Vec<(&String, bool)> = match kind {
            device::Kind::Mosfet(m) => {
                let single = i64::from(m.fingers) * i64::from(m.multiplier) == 1;
                vec![(&m.d, single), (&m.g, false), (&m.s, single), (&m.b, false)]
            }
            device::Kind::PdkResistor(r) => others([&r.a, &r.b, &r.body]),
            device::Kind::PdkCapacitor(c) => others([&c.a, &c.b]),
            device::Kind::PdkDiode(x) => others([&x.a, &x.c]),
            device::Kind::IdealResistor(r) => others([&r.a, &r.b]),
            device::Kind::IdealCapacitor(c) => others([&c.a, &c.b]),
            device::Kind::IdealInductor(l) => others([&l.a, &l.b]),
            device::Kind::VoltageSource(v) => others([&v.p, &v.n]),
            device::Kind::CurrentSource(i) => others([&i.p, &i.n]),
            device::Kind::Vcvs(e) => others([&e.p, &e.n, &e.cp, &e.cn]),
            device::Kind::Vccs(g) => others([&g.p, &g.n, &g.cp, &g.cn]),
            device::Kind::Switch(s) => others([&s.a, &s.b, &s.cp, &s.cn]),
        };
        for (net, sd) in terminals {
            on.entry(net.as_str())
                .or_default()
                .push((d.name.as_str(), sd));
        }
    }
    for instance in &netlist.instances {
        for connection in &instance.connections {
            on.entry(connection.net.as_str())
                .or_default()
                .push((instance.name.as_str(), false));
        }
    }
    on.into_iter()
        .filter(|(net, _)| !ports.contains(net))
        .filter_map(|(net, terminals)| match terminals[..] {
            [(a, true), (b, true)] if a != b => {
                let mut pair = [a.to_string(), b.to_string()];
                pair.sort();
                Some((net.to_string(), pair))
            }
            _ => None,
        })
        .collect()
}

/// What the rows' rule reads of the block's module ([`Circuit::of`]): its
/// series nodes ([`series_nodes`]), which rules 1 to 7 judge, and its
/// matched groups, each by its members, which rule 8 keeps contacted alike
/// ([`alike`]): every group, whatever its level or intents, as the matched
/// enclosure reads its members (circuit/intents.rs's `matched_members`),
/// read here of the module's intents, as the rows' crate depends on no
/// circuit library (BUILD.bazel, `rows_inputs_rust`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Circuit {
    pub series: BTreeMap<String, [String; 2]>,
    pub matched: Vec<BTreeSet<String>>,
}

impl Circuit {
    /// What the rule reads of `module`.
    pub fn of(module: &Module) -> Circuit {
        Circuit {
            series: series_nodes(module),
            matched: match &module.body {
                Some(module::Body::Netlist(netlist)) => (netlist.intents.iter())
                    .filter_map(|i| match &i.kind {
                        Some(intent::Kind::Match(group)) => {
                            Some(group.members.iter().cloned().collect())
                        }
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            },
        }
    }
}

/// Of `nodes`, the block's module's series nodes ([`series_nodes`]), those
/// that no tap row takes of `taps`, the nets of the tap rows of the whole
/// request, every frame's of a `place_frames` request (native/frames.rs's
/// `frames_placed`): a tap row of a net, a ring's among them, is a third
/// thing to join on it, as a gate, a bulk or an instance's port is (rule 2),
/// which the module doesn't hold where the net is no device's bulk, as an
/// outer ring's net that is no port. The rows know the taps that they place
/// together, so a tap row on the net in another placement, a parent's of a
/// subcell's row, is a join across the subcell's cut, refused there
/// ([`refusal`]).
pub fn untapped<'t>(
    nodes: &BTreeMap<String, [String; 2]>,
    taps: impl IntoIterator<Item = &'t str>,
) -> BTreeMap<String, [String; 2]> {
    let tapped: BTreeSet<&str> = taps.into_iter().collect();
    (nodes.iter())
        .filter(|(net, _)| !tapped.contains(net.as_str()))
        .map(|(net, pair)| (net.clone(), pair.clone()))
        .collect()
}

/// `nets`, each a terminal's that is no MOSFET's source or drain.
fn others<const N: usize>(nets: [&String; N]) -> Vec<(&String, bool)> {
    nets.into_iter().map(|net| (net, false)).collect()
}

/// Of `groups`, a row's or a mirrored row's half's, between which `marks`
/// stand (none for no mark anywhere), the joins, each by the left group's
/// index, whose shared region the rule takes: its two groups share it at one
/// width, with no mark or a SHARE (rule 4), neither a dummy (rule 5), and
/// are the two MOSFETs of a series node of `nodes` ([`series_nodes`]), whose
/// terminals there are their facing ends (rule 3); and the region is no
/// wider along its gate than `widest`, the PDK's widest source or drain
/// without a contact, where it publishes one (rule 7, 0 where it doesn't).
fn half(
    groups: &[Group],
    marks: &[String],
    nodes: &BTreeMap<String, [String; 2]>,
    widest: i64,
) -> Result<Vec<usize>> {
    let mut found = Vec::new();
    for (join, (a, b)) in groups.iter().zip(groups.iter().skip(1)).enumerate() {
        let mark = marks.get(join).map_or("", String::as_str);
        if !(mark.is_empty() || mark == SHARE) || a.dummy || b.dummy || a.width != b.width {
            continue;
        }
        let net = a.last()?;
        if net != b.first()? || (widest > 0 && a.width > widest) {
            continue;
        }
        let Some(pair) = nodes.get(net) else {
            continue;
        };
        let mut devices = [a.device.clone(), b.device.clone()];
        devices.sort();
        if devices == *pair {
            found.push(join);
        }
    }
    Ok(found)
}

/// The joins between `plan`'s groups, each by the left one's index, whose
/// shared regions the rows draw without a contact by the rule
/// (proposals/done/uncontacted_stacks.md, "Which regions"), of `nodes`, the
/// block's module's series nodes ([`series_nodes`]), on the PDK of `tech`,
/// sorted: of a mirrored row, those whose region and its image both qualify
/// (rule 6), so that the halves stay alike; none where the descriptor gives
/// no length for such a region, as every region is then drawn contacted
/// (`mos::uncontacted_joins`). A region at a mirrored row's axis is no join
/// of a half's, and keeps its contact (rule 5).
pub fn joins(
    tech: &Tech,
    plan: &MosRow,
    nodes: &BTreeMap<String, [String; 2]>,
) -> Result<Vec<usize>> {
    let figures = &tech.pdk().source_drain;
    if tech.uncontacted_nm() <= 0 || nodes.is_empty() {
        return Ok(Vec::new());
    }
    let widest = figures.widest_uncontacted_nm;
    let found = half(&plan.groups, &plan.marks, nodes, widest)?;
    let found = if plan.symmetric {
        let images = half(&plan.images, &plan.marks, nodes, widest)?;
        found.into_iter().filter(|j| images.contains(j)).collect()
    } else {
        found
    };
    let of = |groups: &[Group]| mos::uncontacted_joins(tech, groups, &plan.marks, &found);
    let kept = of(&plan.groups)?;
    if !plan.symmetric {
        return Ok(kept);
    }
    let images = of(&plan.images)?;
    Ok(kept.into_iter().filter(|j| images.contains(j)).collect())
}

/// `plan`'s groups, then a mirrored row's images, each of which a join of
/// the plan names by the same index.
fn halves(plan: &MosRow) -> impl Iterator<Item = &[Group]> {
    let images = if plan.symmetric {
        &plan.images[..]
    } else {
        &[]
    };
    [&plan.groups[..], images].into_iter()
}

/// Rule 8: each of `rows`' joins (`MosRow.uncontacted`, as [`joins`] judged
/// them, rules 1 to 7) kept contacted where it touches a transistor of a
/// group of `matched` ([`Circuit::matched`]) that they would draw contacted
/// unalike: some members' sources with a contact and others' without, or
/// some members' drains. `rows` are the transistor rows placed together, a
/// block's or a subcell's. A member that none of them draws, drawn by
/// another placement or no transistor, counts as unalike to a member that
/// they draw without a contact, so that two placements, which each judge
/// their own rows, never leave a group unalike between them. A join of a
/// mirrored row is its region and its image's, which rule 6 took together,
/// so the rule keeps both or neither. Keeping a region can leave another
/// group unalike, as it touches members of two, so the rule repeats until
/// nothing changes; it only keeps contacts, so it ends. Nothing is refused.
/// A `.` on one member's region keeps its partners' so too
/// (proposals/done/uncontacted_stacks.md, "Which regions").
pub fn alike(rows: &mut [&mut MosRow], matched: &[BTreeSet<String>]) -> Result<()> {
    if matched.is_empty() {
        return Ok(());
    }
    loop {
        // The members of the groups that the joins leave unalike.
        let mut unalike: BTreeSet<String> = BTreeSet::new();
        {
            // Each transistor that the rows draw, by name, with whether its
            // source and its drain are drawn without a contact.
            let mut sides: BTreeMap<&str, [bool; 2]> = BTreeMap::new();
            for row in rows.iter() {
                for group in halves(row).flatten() {
                    sides.entry(&group.device).or_default();
                }
                for &join in &row.uncontacted {
                    for groups in halves(row) {
                        let (Some(a), Some(b)) = (groups.get(join), groups.get(join + 1)) else {
                            continue;
                        };
                        let net = a.last()?;
                        for group in [a, b] {
                            let side = sides.entry(&group.device).or_default();
                            side[0] |= group.s == net;
                            side[1] |= group.d == net;
                        }
                    }
                }
            }
            for group in matched {
                let drawn: Vec<[bool; 2]> = (group.iter())
                    .filter_map(|member| sides.get(member.as_str()).copied())
                    .collect();
                if !drawn.iter().any(|side| side[0] || side[1]) {
                    continue;
                }
                if drawn.len() < group.len() || drawn.iter().any(|side| *side != drawn[0]) {
                    unalike.extend(group.iter().cloned());
                }
            }
        }
        if unalike.is_empty() {
            return Ok(());
        }
        let mut changed = false;
        for row in rows.iter_mut() {
            let touches = |join: usize| {
                halves(row).any(|groups| {
                    (groups.iter().skip(join).take(2)).any(|group| unalike.contains(&group.device))
                })
            };
            let kept: Vec<usize> = (row.uncontacted.iter().copied())
                .filter(|&join| !touches(join))
                .collect();
            changed |= kept.len() != row.uncontacted.len();
            row.uncontacted = kept;
        }
        if !changed {
            return Ok(());
        }
    }
}

/// A region that a row draws without a contact, as the placed rows carry
/// it (placed.proto's `Uncontacted`): its net, the two transistors that
/// share it, left to right as the row's string names them, and, of a
/// mirrored row, its image's net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub net: String,
    pub left: String,
    pub right: String,
    pub image: String,
}

/// The regions that `plan` draws without a contact (`MosRow.uncontacted`),
/// left to right as the row's string writes them: its left half's, or the
/// whole row's, then a mirrored row's right half's, each the image of a
/// join of the left half's, whose groups the right half draws mirrored. A
/// plan's joins are between its own groups, as [`joins`] keeps them, so
/// each names two.
pub fn regions(plan: &MosRow) -> Vec<Region> {
    let mut found = Vec::new();
    for &join in &plan.uncontacted {
        let Some((net, a, b)) = between(&plan.groups, join) else {
            continue;
        };
        let image = match between(&plan.images, join) {
            Some((image, ..)) if plan.symmetric => image,
            _ => String::new(),
        };
        found.push(Region {
            net,
            left: a.device.clone(),
            right: b.device.clone(),
            image,
        });
    }
    if plan.symmetric {
        for &join in plan.uncontacted.iter().rev() {
            let (Some((net, a, b)), Some((image, ..))) =
                (between(&plan.images, join), between(&plan.groups, join))
            else {
                continue;
            };
            found.push(Region {
                net,
                left: b.device.clone(),
                right: a.device.clone(),
                image,
            });
        }
    }
    found
}

/// The region of `net` that `rows`, the placed rows, draw without a contact
/// (placed.proto's `Row.uncontacted`), in the row named `row` or else in
/// any row, with that row, and its image's words at the mirrored place,
/// "" of a row that isn't mirrored. None where no row draws `net` so.
fn drawn<'r>(
    rows: &'r [view::Row],
    row: &str,
    net: &str,
) -> Option<(&'r view::Row, &'r view::Uncontacted, String)> {
    let drawn = |r: &&view::Row| r.uncontacted.iter().any(|u| u.net == net);
    let found = rows
        .iter()
        .find(|r| r.name == row)
        .filter(drawn)
        .or_else(|| rows.iter().find(drawn))?;
    let region = found.uncontacted.iter().find(|u| u.net == net)?;
    let image = found
        .uncontacted
        .iter()
        .find(|u| !region.image.is_empty() && u.net == region.image)
        .map(|u| {
            format!(
                ", and its image, {}, at the mirrored place, between {} and {}",
                u.net, u.left, u.right
            )
        })
        .unwrap_or_default();
    Some((found, region, image))
}

/// What a layout's ask for a contact of `net` says where the rows draw
/// `net`'s shared region without a contact, so that it finds none, as
/// `rows`, the placed rows, carry it (placed.proto's `Row.uncontacted`):
/// `join` names what asks, in its layout's words, a diagram's `the wire`,
/// `the strap` or `the statement ...`, a script's `this join`. The region
/// in the row named `row` that it names, or else in any row, its two
/// transistors, and the two ways out, `join` dropped or a `.` between the
/// two, which keeps the region's contact, and its image's at the mirrored
/// place. None where no row draws `net` so.
pub fn refusal(rows: &[view::Row], row: &str, net: &str, join: &str) -> Option<String> {
    let (found, region, image) = drawn(rows, row, net)?;
    Some(format!(
        "{net} is drawn without a contact, between {left} and {right} in the row `{row}`, as \
         nothing but those two transistors joins it, so {join} finds no contact of it: drop \
         {join}, or write \".\" between {left} and {right} in the row's string to keep its \
         contact{image}",
        left = region.left,
        right = region.right,
        row = found.name,
    ))
}

/// What a lookup of the placed rows' pin `name` says where it finds none,
/// as a script names a source's or drain's contact by its placed name,
/// `<row>.<net>.sd.<k>` (a terminal's `source`, a support's `pin`), where
/// the row draws that net's region without a contact, so that it holds no
/// such pin: the region's refusal ([`refusal`]), `by` naming what asks.
/// None of another name, whose miss keeps its own words.
pub fn missed_pin(rows: &[view::Row], name: &str, by: &str) -> Option<String> {
    rows.iter().find_map(|row| {
        let rest = name.strip_prefix(row.name.as_str())?.strip_prefix('.')?;
        let (net, index) = rest.rsplit_once(".sd.")?;
        index.parse::<u64>().ok()?;
        (row.uncontacted.iter())
            .any(|u| u.net == net)
            .then(|| refusal(rows, &row.name, net, by))
            .flatten()
    })
}

/// What `finish` adds to an open of `net`, a net in unconnected pieces,
/// where `rows`, the placed rows, draw `net`'s shared region without a
/// contact: the region, its two transistors and its row, that no metal of
/// `net` can reach it, as it has no contact, and the two ways out: a `.`
/// between the two, which keeps its contact, and its image's, with the
/// metal joined to that contact, which nothing joins it to yet, or the
/// metal removed. The layout's joins that ask for its contact are refused
/// before (`refusal`); this names metal of the net that no such ask
/// reaches, as a subcell's pin of it that stands alone. None where no row
/// draws `net` so, whose open keeps its own words.
pub fn open(rows: &[view::Row], net: &str) -> Option<String> {
    let (found, region, image) = drawn(rows, "", net)?;
    Some(format!(
        "{net} is drawn without a contact, between {left} and {right} in the row `{row}`, as \
         nothing but those two transistors joins it, so no metal of {net} can reach it: write \
         \".\" between {left} and {right} in the row's string to keep its contact{image}, and \
         join the metal of {net} to that contact, as a join of `contacts` on the row and {net} \
         does; or remove the metal of {net}",
        left = region.left,
        right = region.right,
        row = found.name,
    ))
}

/// The regions that the placed row `row` draws without a contact, in words,
/// each with the `.` that keeps its contact: what a refusal of two rows'
/// gate straps that one wire takes offers beside its own remedy, as such a
/// region moves the gates beside it (decisions/rows.md, "A join on the net
/// of a region drawn without a contact is refused where it is resolved,
/// ..."). None where it draws none.
pub fn gates_moved(row: &view::Row) -> Option<String> {
    if row.uncontacted.is_empty() {
        return None;
    }
    let each: Vec<String> = row
        .uncontacted
        .iter()
        .map(|u| format!("between {} and {}, of {}", u.left, u.right, u.net))
        .collect();
    let (them, stand, it) = if each.len() == 1 {
        ("a region", "stands", "it")
    } else {
        ("regions", "stand", "each")
    };
    Some(format!(
        "the row `{}` draws {them} without a contact, {}, which {stand} its gates nearer: write \
         \".\" there, on {it}, to draw the row with its contacts and its gates where they were",
        row.name,
        each.join("; ")
    ))
}

/// The net between `groups[join]` and the next, and the two groups; None
/// where `groups` hold no such join.
fn between(groups: &[Group], join: usize) -> Option<(String, &Group, &Group)> {
    let (a, b) = (groups.get(join)?, groups.get(join + 1)?);
    Some((a.last().ok()?.to_string(), a, b))
}

#[cfg(test)]
#[path = "uncontacted_tests.rs"]
mod tests;
