// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The orders that a diagram's `left_to_right(...)` and `top_to_bottom(...)`
//! state (stick_format.md, "Stating a choice"), as the graph's orders of two
//! items each ([`Expander::ordered_lists`]):
//!
//! - **A step**, two neighbours of a list, orders, on each of the list's
//!   layers, or else each layer that both have metal on, every join of the
//!   first with metal on the layer and its piece on the layer nearest the
//!   second, against every one of the second's, with their pads: so every
//!   shape of each on the layer, an interior join's too. A `top_to_bottom`
//!   of two joins of one column that the column's pieces already stand in
//!   that order, as one of its joins in two frames does, which orders the
//!   column ([`Expander::column_order`]), states nothing more. A step that
//!   orders nothing is refused, as the list would read as if it held the two.
//! - **Two items further apart** are ordered so on each layer that both have
//!   metal on and nothing between them in the list has, but where the steps
//!   between already put the two in order: where each step was stated, and
//!   each item from the one to the other stands at one place along the
//!   list's direction, all of its metal that the list orders
//!   ([`Expander::places`]). An order that the steps give already would add
//!   nothing but the space that the two nets need, even where the two stand
//!   clear of each other the other way.
//! - **A `left_to_right` of a column and contacts** orders the column
//!   against each contact ([`Expander::contacts_order`]).
//!
//! Each order is labelled by its list's text, and of a list of three items
//! or more by its two items' first, so that a reason says which two of the
//! list can't hold.

use std::collections::BTreeSet;

use expansion_rust_proto::ledare::stick::{OrderedItem, OrderedList};
use graph_rust_proto::ledare::routing::{node, spatial_order::Direction};
use stick_frontend::Span;
use stick_frontend::empty_step;
use stick_frontend::variant::{Id, Statement, StatementKind};

use super::{Expander, Pairs, Side, add};
use crate::expand::classes::{Classes, Shared};
use crate::expand::opposing::lands_on_track;

/// An ordered list of a statement's.
struct List<'v> {
    statement: &'v Statement,
    items: &'v [Id],
    layers: Option<&'v [String]>,
    /// Whether it orders left to right, a `left_to_right`.
    across: bool,
}

impl List<'_> {
    fn word(&self) -> &'static str {
        if self.across {
            "left_to_right"
        } else {
            "top_to_bottom"
        }
    }

    fn direction(&self) -> Direction {
        if self.across {
            Direction::LEFT_TO_RIGHT
        } else {
            Direction::TOP_TO_BOTTOM
        }
    }

    /// Whether the list orders a stepped via stack's lower via: a
    /// `top_to_bottom` that names no `layers` leaves it free to lift over a
    /// wire that crosses its escape.
    fn lower_vias(&self) -> bool {
        self.across || self.layers.is_some()
    }
}

/// The argument at place `k` of the call `text`, as it writes it.
fn argument(text: &str, k: usize) -> String {
    let inside = text.split_once('(').map_or("", |(_, rest)| rest);
    let mut depth = 0;
    let ends = |c: char| {
        depth += i32::from(c == '(' || c == '[') - i32::from(c == ')' || c == ']');
        depth < 0 || depth == 0 && c == ','
    };
    inside.split(ends).nth(k).unwrap_or("").trim().to_owned()
}

/// Two items of the graph that a list orders on a layer, the first's first.
struct Ordered {
    pair: (String, String),
    /// The layer that the two things have metal on.
    layer: String,
    /// Whether the layer is only a stepped via stack's bottom one, whose
    /// lower via the list leaves free, so that the stack's upper via stands
    /// for it on every layer.
    lifted: bool,
}

/// A pair of a list's items further apart than neighbours, by their places
/// in it, and what the list may order of them.
type Apart = (usize, usize, Vec<Ordered>);

impl Expander<'_> {
    /// States the orders of the diagram's lists: left to right, each with
    /// its statement's place and its label, given back for
    /// [`Expander::check_left_to_right_conflicts`].
    pub(super) fn ordered_lists(&mut self) -> Vec<(String, String, Span, String)> {
        let variant = self.variant;
        let mut left_to_right = Vec::new();
        for statement in &variant.statements {
            let (items, layers, across) = match &statement.kind {
                StatementKind::LeftToRight { items, layers } => (items, layers, true),
                StatementKind::TopToBottom { items, layers } => (items, layers, false),
                StatementKind::LeftToRightOfContacts {
                    column,
                    contacts,
                    column_first,
                } => {
                    self.contacts_order(*column, contacts, *column_first, statement);
                    continue;
                }
                _ => continue,
            };
            let list = List {
                statement,
                items,
                layers: layers.as_deref(),
                across,
            };
            self.ordered_list(&list, &mut left_to_right);
        }
        left_to_right
    }

    /// The diagram's lists as written, each item with what the graph or the
    /// placed rows hold of it.
    pub(in crate::expand) fn written_lists(&self) -> Vec<OrderedList> {
        (self.variant.statements.iter())
            .filter_map(|statement| {
                let (direction, items, layers) = match &statement.kind {
                    StatementKind::LeftToRight { items, layers } => {
                        (Direction::LEFT_TO_RIGHT, self.listed(items), layers)
                    }
                    StatementKind::TopToBottom { items, layers } => {
                        (Direction::TOP_TO_BOTTOM, self.listed(items), layers)
                    }
                    StatementKind::LeftToRightOfContacts {
                        column,
                        contacts,
                        column_first,
                    } => {
                        let set = self.resolve_contact_set_readonly(contacts);
                        let set = OrderedItem {
                            label: argument(&statement.text, usize::from(*column_first)),
                            contacts: set.iter().map(|c| c.name.clone()).collect(),
                            ..Default::default()
                        };
                        let mut items = self.listed(&[*column]);
                        items.insert(usize::from(*column_first), set);
                        (Direction::LEFT_TO_RIGHT, items, &None)
                    }
                    _ => return None,
                };
                Some(OrderedList {
                    direction: direction.into(),
                    text: statement.text.clone(),
                    start: statement.range.start,
                    end: statement.range.end,
                    layers: layers.clone().unwrap_or_default(),
                    items,
                    ..Default::default()
                })
            })
            .collect()
    }

    fn listed(&self, items: &[Id]) -> Vec<OrderedItem> {
        let item = |&id: &Id| {
            let (nodes, segments) = self.parts(id);
            OrderedItem {
                label: self.label(id),
                nodes,
                segments,
                ..Default::default()
            }
        };
        items.iter().map(item).collect()
    }

    /// The orders of `list`: its steps', each refused where it orders
    /// nothing, and then those of its items further apart that the steps
    /// don't settle.
    fn ordered_list(
        &mut self,
        list: &List,
        left_to_right: &mut Vec<(String, String, Span, String)>,
    ) {
        let items = list.items;
        // Of each item, the names of its metal that the list orders.
        let mut metal: Vec<BTreeSet<String>> = vec![BTreeSet::new(); items.len()];
        let mut steps: Vec<bool> = Vec::new();
        for (k, step) in items.windows(2).enumerate() {
            let (a, b) = (step[0], step[1]);
            if !list.across && self.column_stands(a, b) {
                metal[k].extend(self.parts(a).0);
                metal[k + 1].extend(self.parts(b).0);
                steps.push(true);
                continue;
            }
            let found = self.between(list, a, b);
            if found.is_empty() {
                self.refuse_empty(list, a, b);
                steps.push(false);
                continue;
            }
            metal[k].extend(self.metal_of(list, a, &found));
            metal[k + 1].extend(self.metal_of(list, b, &found));
            steps.push(self.state(list, a, b, found, left_to_right));
        }
        if items.len() < 3 {
            return;
        }
        let apart = self.further_apart(list);
        for (i, j, found) in &apart {
            metal[*i].extend(self.metal_of(list, items[*i], found));
            metal[*j].extend(self.metal_of(list, items[*j], found));
        }
        if apart.is_empty() {
            return;
        }
        let mut classes = self.places(list.across);
        let mut one: Vec<bool> = Vec::new();
        for names in &metal {
            let places: BTreeSet<String> = names.iter().map(|n| classes.class(n)).collect();
            one.push(places.len() == 1);
        }
        for (i, j, found) in apart {
            let settled = one[i..=j].iter().all(|&o| o) && steps[i..j].iter().all(|&s| s);
            if !settled {
                self.state(list, items[i], items[j], found, left_to_right);
            }
        }
    }

    /// Each two items of `list` further apart than neighbours that both
    /// have metal on a layer that nothing between them has, but two joins of
    /// one column that its pieces stand in that order.
    fn further_apart(&self, list: &List) -> Vec<Apart> {
        let items = list.items;
        let layers: Vec<BTreeSet<String>> = items
            .iter()
            .map(|&id| self.thing_layers(id, list.lower_vias()))
            .collect();
        let mut apart = Vec::new();
        for i in 0..items.len() {
            for j in i + 2..items.len() {
                if !list.across && self.column_stands(items[i], items[j]) {
                    continue;
                }
                let mut found = self.between(list, items[i], items[j]);
                found.retain(|o| !layers[i + 1..j].iter().any(|l| l.contains(&o.layer)));
                if !found.is_empty() {
                    apart.push((i, j, found));
                }
            }
        }
        apart
    }

    /// What `list` orders of `a` and `b`, the first before the second, taken
    /// alone.
    fn between(&self, list: &List, a: Id, b: Id) -> Vec<Ordered> {
        let (from, to) = if list.across {
            (Side::Right, Side::Left)
        } else {
            (Side::Bottom, Side::Top)
        };
        let lower = list.lower_vias();
        let on: Vec<String> = match list.layers {
            Some(named) => named.to_vec(),
            None => {
                let both = self
                    .thing_layers(a, lower)
                    .intersection(&self.thing_layers(b, lower))
                    .cloned()
                    .collect();
                self.bottom_up(both)
            }
        };
        let mut found = Vec::new();
        for layer in &on {
            for x in self.facing(a, from, layer, lower) {
                for y in self.facing(b, to, layer, lower) {
                    found.push(Ordered {
                        pair: (x.name.clone(), y.name.clone()),
                        layer: layer.clone(),
                        lifted: false,
                    });
                }
            }
        }
        if lower {
            return found;
        }
        // Without its lower via, a stepped stack may share no layer with a
        // wire that has metal on the stack's bottom one alone, as an m1 wire
        // from edge to edge that no column joins. The stack's upper via,
        // which stands on the track, is ordered against it on every layer,
        // so that the wire stays above or below the track while the lower
        // via stays free to lift.
        for ua in self.order_units(a) {
            let plain_a = self.thing_layers(ua, false);
            for ub in self.order_units(b) {
                let plain_b = self.thing_layers(ub, false);
                if !plain_a.is_disjoint(&plain_b) {
                    continue;
                }
                let stepped_both: BTreeSet<String> = self
                    .thing_layers(ua, true)
                    .intersection(&self.thing_layers(ub, true))
                    .cloned()
                    .collect();
                for layer in self.bottom_up(stepped_both) {
                    let side_items = |u: Id, side: Side| -> Vec<String> {
                        let plain: Vec<String> = self
                            .facing(u, side, &layer, false)
                            .into_iter()
                            .map(|m| m.name)
                            .collect();
                        if !plain.is_empty() {
                            return plain;
                        }
                        self.upper_vias(u, &layer)
                    };
                    let ys = side_items(ub, to);
                    for x in side_items(ua, from) {
                        for y in &ys {
                            found.push(Ordered {
                                pair: (x.clone(), y.clone()),
                                layer: layer.clone(),
                                lifted: true,
                            });
                        }
                    }
                }
            }
        }
        found
    }

    /// The upper vias of the stepped via stacks on `id` whose bottom metal
    /// is `layer`.
    fn upper_vias(&self, id: Id, layer: &str) -> Vec<String> {
        self.stepped_vias(id)
            .into_iter()
            .filter(|slots| slots.bottom == layer)
            .map(|slots| slots.high)
            .collect()
    }

    /// The names of `id`'s metal on the layers on which `list` orders it by
    /// `found`: every node and every piece of it there, not only those that
    /// face the other.
    fn metal_of(&self, list: &List, id: Id, found: &[Ordered]) -> BTreeSet<String> {
        let (nodes, pieces) = self.parts(id);
        let mut names = BTreeSet::new();
        for o in found {
            names.extend(
                (nodes.iter())
                    .filter(|n| self.node_layers(n).contains(&o.layer))
                    .cloned(),
            );
            names.extend(
                (self.graph.segments.iter())
                    .filter(|s| s.layer == o.layer && pieces.contains(&s.name))
                    .map(|s| s.name.clone()),
            );
            if list.lower_vias() {
                names.extend(
                    (self.stepped_vias(id).into_iter())
                        .filter(|slots| slots.bottom == o.layer || slots.mid == o.layer)
                        .map(|slots| slots.low),
                );
            }
            if o.lifted {
                names.extend(self.upper_vias(id, &o.layer));
            }
        }
        names
    }

    /// Which items of the graph stand at one place along a list's direction,
    /// at one x where `across` and else at one height, whatever places the
    /// lowering gives them: those that the graph holds so, and at a height,
    /// a track's landings and the via slots of its constructions, each of
    /// which every alternative lands on the track.
    fn places(&self, across: bool) -> Classes {
        if across {
            return Classes::of_graph(&self.graph, Shared::X, []);
        }
        let mut classes = Classes::of_graph(&self.graph, Shared::Y, []);
        for n in &self.graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind
                && let Some(on) = v.on.as_option()
            {
                classes.unite_known(&v.name, &on.first);
            }
        }
        let pairs = (self.opposing.iter())
            .filter(|o| lands_on_track(o.family))
            .filter_map(|o| Some((&o.site, o.track.as_ref()?)))
            .flat_map(|(site, track)| {
                ["upper_via", "lower_via"].map(|slot| (constructions::slot_name(site, slot), track))
            });
        let stacks = (self.stepped.iter())
            .map(|s| (constructions::slot_name(&s.site, "high_via"), &s.track));
        for (slot, (stop, _)) in pairs.chain(stacks).collect::<Vec<_>>() {
            classes.add(&slot);
            classes.unite_known(&slot, stop);
        }
        classes
    }

    /// Refuses `list`'s step from `a` to `b`, which orders nothing.
    fn refuse_empty(&mut self, list: &List, a: Id, b: Id) {
        let variant = self.variant;
        let on = |id: Id| self.bottom_up(self.thing_layers(id, true));
        let message = empty_step(
            list.word(),
            (&variant.name(a), &on(a)),
            (&variant.name(b), &on(b)),
            list.layers,
        );
        self.fail(list.statement.range, message);
    }

    /// States `found`, what `list` orders of `a` and `b`, as the graph's
    /// orders; whether the graph holds one of them after it.
    fn state(
        &mut self,
        list: &List,
        a: Id,
        b: Id,
        found: Vec<Ordered>,
        left_to_right: &mut Vec<(String, String, Span, String)>,
    ) -> bool {
        let statement = list.statement;
        let (label, what) = if list.items.len() == 2 {
            (
                statement.text.clone(),
                format!("the order that the statement {} states", statement.text),
            )
        } else {
            let two = format!("{}({}, {})", list.word(), self.label(a), self.label(b));
            (
                format!("{two} in {}", statement.text),
                format!(
                    "the order {two} that the statement {} states",
                    statement.text
                ),
            )
        };
        let mut pairs: Pairs = Vec::new();
        let mut lifted: Pairs = Vec::new();
        for o in found {
            if !o.lifted {
                add(&mut pairs, o.pair, &o.layer);
            } else if !lifted.iter().any(|(pair, _)| *pair == o.pair) {
                lifted.push((o.pair, Vec::new()));
            }
        }
        pairs.extend(lifted);
        let mut stated = false;
        for ((x, y), layers) in pairs {
            if list.across {
                left_to_right.push((x.clone(), y.clone(), statement.range, label.clone()));
            }
            let two = [x, y];
            self.order(
                list.direction(),
                &label,
                two.clone(),
                &layers,
                false,
                statement.range,
                what.clone(),
            );
            stated |= self
                .graph
                .orders
                .iter()
                .any(|o| o.direction == list.direction() && o.items[..] == two[..]);
        }
        stated
    }
}

#[cfg(test)]
#[path = "ordered_lists_tests.rs"]
mod tests;
