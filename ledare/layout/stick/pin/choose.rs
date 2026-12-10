// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which of a lowering's choices a scope's pins state, from what one
//! drawing chose (choices.proto's `DiagramChoices`) and what its expansion
//! made (`Expanded`), and which it leaves to the lowering, and why
//! (stick_format.md, "Pinning the lowering's choices").
//!
//! A room of vias' cuts is pinned whole or not at all: a statement of two
//! cuts names every via of a group that no other statement names, and the
//! lowering refuses one that names some (decisions/routing.md, "A via's
//! group follows from the IR by a fixed rule, ..."), and a join's `cuts`
//! names every via that the join makes, which the lowering refuses where
//! one of them makes no connection by one cut. So a room is pinned where
//! the solve chose two cuts' room, no statement gives it, and each of its
//! vias' joins can take its way: a join that the report writes, without a
//! `cuts` of its own, whose vias are all of rooms that are pinned and chose
//! one way. A room of which a via is a construction's of two rows' joins
//! that face each other (`Expanded.constructions`) is left open, and so is
//! every room of its vias' joins: the lowering chooses the construction's
//! alternative and its vias' cuts together, and a `cuts` on such a join
//! would name the construction's via slots too, which would change what it
//! offers (proposals/lowering_construction_choices.md, step 4). A gap is
//! pinned where no statement of the diagram's names its two bands or frames
//! and a statement can name both.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use choices_rust_proto::ledare::stick::{DiagramChoices, Place};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::node;
use lowering_rust_proto::ledare::lowering::cut_choice::Way;

/// A text range in the text that a drawing's places are of.
pub type Range = (u32, u32);

/// What of a scope's choices its pins state.
#[derive(Debug, Default, PartialEq)]
pub struct Decided {
    /// The way to write on each join, by its slot (`joins::slots`):
    /// `"two_x"` or `"two_y"`.
    pub cuts: BTreeMap<usize, String>,
    /// How many rooms those state.
    pub rooms: usize,
    /// Each gap's statement to write, in the order that the drawing
    /// reported them, between bands and then between frames.
    pub gaps: Vec<Gap>,
    /// What is left to the lowering, and why.
    pub skipped: Vec<Skip>,
    /// The rooms that the diagram's statements give.
    pub stated_rooms: usize,
}

/// A gap's pin: `exact_gap(a, b, nm, when = <switch>)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gap {
    /// The upper band's label, or the left frame's.
    pub a: String,
    /// The lower band's label, or the right frame's.
    pub b: String,
    /// The gap, in nm.
    pub nm: i64,
    /// Whether it is between frames.
    pub frames: bool,
}

/// A choice left to the lowering.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Skip {
    /// A join that takes no pin, by its slot where the diagram writes it,
    /// else its place in the drawing's text.
    Join {
        /// Its slot.
        slot: Option<usize>,
        /// Its place, where it has no slot.
        range: Range,
        /// Why.
        why: String,
    },
    /// A room left open whole, by the slot of its first via's join, where
    /// that is one.
    Room {
        /// The slot of its first via's join.
        slot: Option<usize>,
        /// What its first via is, in the diagram's words.
        what: String,
        /// Why.
        why: RoomWhy,
    },
    /// A gap left open.
    Gap {
        /// Its two bands' labels, or its two frames', or their names where
        /// they have none.
        a: String,
        /// The other.
        b: String,
        /// Whether it is between frames.
        frames: bool,
        /// The statement of the diagram's that names it, by its index in
        /// the scope's statements, where one does.
        statement: Option<usize>,
        /// Why.
        why: String,
    },
}

/// Why a room is left open whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoomWhy {
    /// The solve chose one cut's room.
    OneCut,
    /// A join of its vias takes no pin, by its slot where it has one, which
    /// the skipped joins list.
    Join(Option<usize>),
    /// A join of its vias makes vias of another room that is left open, by
    /// the join's slot.
    Shared(usize),
    /// A via of it is a construction's, whose alternative and cuts the
    /// lowering chooses together.
    Construction,
}

/// A scope's gap statement of the diagram's own, `least_gap` or
/// `exact_gap`, between the two labels that it names, by its index in the
/// scope's statements, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    /// Its index in the scope's statements.
    pub index: usize,
    /// One label that it names.
    pub a: String,
    /// The other.
    pub b: String,
    /// Its word, `least_gap` or `exact_gap`.
    pub word: &'static str,
}

/// A join of the scope as the pins see it: its slot, and whether it
/// writes a `cuts` of its own.
pub struct Joins<'a> {
    /// Each join's slot, by its range in the drawing's text.
    pub slots: &'a HashMap<Range, usize>,
    /// The slots of the joins that write a `cuts` of their own.
    pub own_cuts: &'a BTreeSet<usize>,
    /// The slots of the joins that a run never pins, parts of sets
    /// (`joins::Slot::pinnable`).
    pub unpinnable: &'a BTreeSet<usize>,
}

/// The `cuts` word of a room's way, two cuts' room along an axis; `None`
/// of one cut's room, which no pin states, and of none.
fn two_cuts(way: Option<Way>) -> Option<&'static str> {
    match way {
        Some(Way::X) => Some("two_x"),
        Some(Way::Y) => Some("two_y"),
        _ => None,
    }
}

/// Why a join takes no pin, of its own.
fn join_refusal(slot: Option<usize>, written: &str, joins: &Joins<'_>) -> Option<String> {
    let Some(slot) = slot else {
        return Some(
            "the drawing places one of its vias at no join of the diagram's that a `cuts` \
             is written on"
                .to_string(),
        );
    };
    if joins.own_cuts.contains(&slot) {
        return Some("it writes a `cuts` of its own".to_string());
    }
    if written.is_empty() || joins.unpinnable.contains(&slot) {
        return Some(
            "the choices report gives no join with a `cuts` for it, as of a part of a set \
             (`inner`, `outer`), which states the cuts of a part's vias alone"
                .to_string(),
        );
    }
    None
}

/// The pins of one scope, of what its drawing chose, `choices`, and what
/// its expansion made, `expanded`, whose places are those of `joins`; the
/// scope's own gap statements are `stated`.
pub fn decided(
    choices: &DiagramChoices,
    expanded: &Expanded,
    joins: &Joins<'_>,
    stated: &[Stated],
) -> Decided {
    let mut found = Decided::default();
    // Each via's place, the last of a name, as the report reads it, and
    // each join's vias, of the graph's vias that the expansion traced to
    // it.
    let vias: BTreeSet<&str> = expanded
        .graph
        .as_option()
        .map(|graph| {
            graph
                .nodes
                .iter()
                .filter_map(|n| match &n.kind {
                    Some(node::Kind::Via(v)) => Some(v.name.as_str()),
                    _ => None,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut traced: HashMap<&str, Range> = HashMap::new();
    for origin in &expanded.provenance {
        traced.insert(origin.name.as_str(), (origin.start, origin.end));
    }
    let mut made: HashMap<Range, BTreeSet<&str>> = HashMap::new();
    for (name, range) in &traced {
        if vias.contains(name) {
            made.entry(*range).or_default().insert(name);
        }
    }

    // The rooms that no statement gives, and the ways that they took.
    struct Open<'c> {
        way: Option<&'static str>,
        first: Option<&'c Place>,
        joins: Vec<(Range, &'c str)>,
        vias: BTreeSet<&'c str>,
    }
    let mut open: Vec<Open<'_>> = Vec::new();
    // Of each join's place, the rooms of its vias, open or stated.
    let mut rooms_at: BTreeMap<Range, BTreeSet<usize>> = BTreeMap::new();
    let mut stated_at: BTreeSet<Range> = BTreeSet::new();
    // A construction's item, by its name's prefix, the construction's and a
    // dot; and the places of the joins of its rooms' vias.
    let constructed = |name: &str| {
        expanded.constructions.iter().any(|c| {
            name.strip_prefix(c.as_str())
                .is_some_and(|rest| rest.starts_with('.'))
        })
    };
    let mut construction_joins: BTreeSet<Range> = BTreeSet::new();
    // Their rooms, listed after the joins, as every other room is.
    let mut construction_rooms: Vec<Skip> = Vec::new();
    for room in &choices.rooms {
        let taken = room.taken.as_option();
        let stated_room = taken.is_some_and(|t| t.stated);
        let places: Vec<(Range, &str)> = room
            .vias
            .iter()
            .map(|v| {
                let place = v.via.as_option();
                (place.map_or((0, 0), |p| (p.start, p.end)), v.join.as_str())
            })
            .collect();
        if stated_room {
            found.stated_rooms += 1;
            stated_at.extend(places.iter().map(|(range, _)| *range));
            continue;
        }
        let of_construction = room
            .vias
            .iter()
            .filter_map(|v| v.via.as_option())
            .any(|p| constructed(&p.name))
            || taken.is_some_and(|t| t.vias.iter().any(|v| constructed(&v.via)));
        if of_construction {
            construction_joins.extend(places.iter().map(|(range, _)| *range));
            construction_rooms.push(Skip::Room {
                slot: places
                    .first()
                    .and_then(|(range, _)| joins.slots.get(range).copied()),
                what: room
                    .vias
                    .first()
                    .and_then(|v| v.via.as_option())
                    .map_or_else(String::new, |p| p.what.clone()),
                why: RoomWhy::Construction,
            });
            continue;
        }
        let index = open.len();
        for (range, _) in &places {
            rooms_at.entry(*range).or_default().insert(index);
        }
        open.push(Open {
            way: two_cuts(taken.and_then(|t| t.way.as_known())),
            first: room.vias.first().and_then(|v| v.via.as_option()),
            joins: places,
            vias: taken
                .map(|t| t.vias.iter().map(|v| v.via.as_str()).collect())
                .unwrap_or_default(),
        });
    }

    // Why each join takes no pin of its own, by its place, the rooms aside.
    let mut refused: BTreeMap<Range, String> = BTreeMap::new();
    for range in &construction_joins {
        refused.insert(
            *range,
            "it makes a via of a construction of two rows' joins that face each other, whose \
             cuts the lowering chooses with its alternative"
                .to_string(),
        );
    }
    for (range, rooms) in &rooms_at {
        if refused.contains_key(range) {
            continue;
        }
        let written = open[*rooms.iter().next().expect("a room")]
            .joins
            .iter()
            .find(|(r, _)| r == range)
            .map_or("", |(_, j)| j);
        let slot = joins.slots.get(range).copied();
        if let Some(why) = join_refusal(slot, written, joins) {
            refused.insert(*range, why);
            continue;
        }
        if stated_at.contains(range) {
            refused.insert(
                *range,
                "a statement gives the room of some of its vias, which its `cuts` would name too"
                    .to_string(),
            );
            continue;
        }
        let ways: BTreeSet<&str> = rooms.iter().filter_map(|r| open[*r].way).collect();
        if ways.len() > 1 {
            refused.insert(
                *range,
                format!(
                    "its vias' rooms chose different ways ({}), which one `cuts` can't state",
                    ways.into_iter().collect::<Vec<_>>().join(", ")
                ),
            );
            continue;
        }
        let chosen: BTreeSet<&str> = rooms
            .iter()
            .flat_map(|r| open[*r].vias.iter().copied())
            .collect();
        let others: Vec<&str> = made
            .get(range)
            .map(|all| {
                all.iter()
                    .copied()
                    .filter(|v| !chosen.contains(v))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(other) = others.first() {
            refused.insert(
                *range,
                format!(
                    "it makes a via whose cuts the lowering chooses no room for ({other}), \
                     which its `cuts` would name too"
                ),
            );
        }
    }

    // A room is pinned where it took two cuts' room and every join of its
    // vias takes a pin, each of whose rooms is pinned too: until nothing
    // more drops out.
    let mut pinned: BTreeSet<usize> = (0..open.len()).filter(|r| open[*r].way.is_some()).collect();
    let mut why_open: BTreeMap<usize, RoomWhy> = (0..open.len())
        .filter(|r| open[*r].way.is_none())
        .map(|r| (r, RoomWhy::OneCut))
        .collect();
    loop {
        let mut dropped = Vec::new();
        for r in &pinned {
            for (range, _) in &open[*r].joins {
                let slot = joins.slots.get(range).copied();
                if refused.contains_key(range) {
                    dropped.push((*r, RoomWhy::Join(slot)));
                    break;
                }
                let blocked = rooms_at[range].iter().find(|o| !pinned.contains(o));
                if let (Some(_), Some(slot)) = (blocked, slot) {
                    dropped.push((*r, RoomWhy::Shared(slot)));
                    break;
                }
            }
        }
        if dropped.is_empty() {
            break;
        }
        for (r, why) in dropped {
            pinned.remove(&r);
            why_open.entry(r).or_insert(why);
        }
    }

    for (range, why) in &refused {
        found.skipped.push(Skip::Join {
            slot: joins.slots.get(range).copied(),
            range: *range,
            why: why.clone(),
        });
    }
    found.skipped.extend(construction_rooms);
    for (r, why) in why_open {
        let room = &open[r];
        found.skipped.push(Skip::Room {
            slot: room
                .joins
                .first()
                .and_then(|(range, _)| joins.slots.get(range).copied()),
            what: room.first.map_or_else(String::new, |p| p.what.clone()),
            why,
        });
    }
    for r in &pinned {
        let way = open[*r].way.expect("a pinned room's way");
        for (range, _) in &open[*r].joins {
            let slot = joins.slots[range];
            found.cuts.insert(slot, way.to_string());
        }
    }
    found.rooms = pinned.len();

    // The gaps, each where a statement can name both of its ends and none
    // of the diagram's names them.
    let named = |a: &str, b: &str| {
        stated
            .iter()
            .find(|s| (s.a == a && s.b == b) || (s.a == b && s.b == a))
    };
    let mut gap = |a: String, b: String, nm: i64, frames: bool, unlabelled: Option<String>| {
        if let Some(why) = unlabelled {
            found.skipped.push(Skip::Gap {
                a,
                b,
                frames,
                statement: None,
                why,
            });
        } else if let Some(statement) = named(&a, &b) {
            found.skipped.push(Skip::Gap {
                why: format!("the diagram's `{}` of them states it", statement.word),
                a,
                b,
                frames,
                statement: Some(statement.index),
            });
        } else {
            found.gaps.push(Gap { a, b, nm, frames });
        }
    };
    for g in &choices.gaps {
        let Some(taken) = g.taken.as_option() else {
            continue;
        };
        match labels(&g.statement) {
            Some((a, b)) => gap(a, b, taken.nm, false, None),
            None => gap(
                taken.upper.clone(),
                taken.lower.clone(),
                taken.nm,
                false,
                Some("a band without a label, which a statement can't name".to_string()),
            ),
        }
    }
    for g in &choices.frame_gaps {
        let Some(taken) = g.taken.as_option() else {
            continue;
        };
        match labels(&g.statement) {
            Some((a, b)) if a != LABEL && b != LABEL => gap(a, b, taken.nm, true, None),
            _ => gap(
                taken.left.clone(),
                taken.right.clone(),
                taken.nm,
                true,
                Some(
                    "a frame without a label, which a statement can't name: label it \
                     (`<label> := frame(...)`) to pin its gap"
                        .to_string(),
                ),
            ),
        }
    }
    found
}

/// What the report writes in a frame's gap's statement in the stead of a
/// frame's label where it has none.
const LABEL: &str = "<label>";

/// The two labels of a gap's statement as the report writes it,
/// `exact_gap(a, b, nm)`; `None` of "" or of another text.
fn labels(statement: &str) -> Option<(String, String)> {
    let inner = statement.strip_prefix("exact_gap(")?.strip_suffix(')')?;
    let mut parts = inner.split(", ");
    let a = parts.next()?;
    let b = parts.next()?;
    parts.next()?;
    if parts.next().is_some() || a.is_empty() || b.is_empty() {
        return None;
    }
    Some((a.to_string(), b.to_string()))
}

#[cfg(test)]
mod tests {
    use super::labels;

    #[test]
    fn a_gaps_statement_gives_its_labels() {
        assert_eq!(
            labels("exact_gap(load, quad1, 1260)"),
            Some(("load".to_string(), "quad1".to_string()))
        );
        assert_eq!(labels(""), None);
        assert_eq!(labels("exact_gap(a, b)"), None);
    }
}
