//! A stick diagram's variant on its placed rows, as the routing IR's graph
//! with each name's provenance (proposals/stick_blocks.md, "Step 2 in
//! detail"): [`expand`].
//!
//! It makes, of each wire, in the order of the text:
//!
//! - of each contact that a `contacts` join takes, an access as a
//!   collector's (`Design.collect`): the contact's pin, which keeps the
//!   rows' name, a via from its metal up to the wire's layer on the wire's
//!   track, and the escape on the contact's metal from the pin up or down to
//!   the via, on the side of the row that the track stands on, as a
//!   picture's arrow gives it, not the contact's own `up`. Its pin's native
//!   area is `auto`, as a bundle's (`Design.bundle`), and its envelope the
//!   vias of every contact that the wire takes, which share its track;
//! - of each gate strap that a `gate` join takes, an access alone
//!   (`Design.access`): the same, with no envelope;
//! - where a contact of the row above and one of the row below face each
//!   other on the wire, their windows overlapping across x, one via for the
//!   two (stick_format.md, "Wires and joins"), the upper one's;
//! - of each terminal of a passive row of a neighbouring frame that it
//!   takes, the terminal's pin, on the wire's run where the wire is on the
//!   terminal's metal, else under a via from that metal up to the wire's;
//! - the run: a segment on the wire's layer between each two of those vias
//!   and pins that stand next to each other, left to right as the rows
//!   place them.
//!
//! A wire that takes one terminal alone, on the terminal's metal, would draw
//! nothing beyond it, and is refused: a picture's run that starts at a
//! terminal always runs on to something, and the lowering refuses a pin
//! that nothing meets.
//!
//! The rest of what a diagram says comes with the steps after 2a
//! (stick_blocks.md, "The MRs"): until then, `expand` refuses it at its
//! place, so that no graph leaves out what its diagram says, a `contacts`
//! or `gate` join's own `cuts` among it (2f).
//!
//! Every name comes from the diagram's labels and words, never from a count
//! (decisions/authored_routing.md, "The expansion names what it makes of the
//! graph and the statements from the diagram's labels, ..."):
//!
//! | What | Named | For instance |
//! | -- | -- | -- |
//! | A wire with a label | its label | `bias_wire` |
//! | A wire without one | its track and its net, and where the track holds two wires of the net, its first join | `t_tail.tail`, `t_vdd.vdd.input.left.gate` |
//! | A join, in a wire's name | a column by its label, or its via's; `contacts(of, net)` by its `of`; `gate(of, net)` by its `of` and `gate`; `of` by its band's label, and a half after it | `pair`, `pair.left.gate` |
//! | What a join makes of one contact, gate strap or terminal | the wire, `/`, the rows' name of the contact: its access so, its via and its escape after it | `t_tail.tail/pair.tail.sd.4`, `.via`, `.escape` |
//! | A piece of a wire's run | the wire, `/`, the rows' names of the contacts at its two ends, joined by `-` | `t_tail.tail/pair.tail.sd.1-pair.tail.sd.4` |
//!
//! A pin keeps the rows' name of its contact, which a later join that takes
//! the contact shares. A name that two things would share is refused at
//! both their places.

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{Expanded, Origin};
use graph_rust_proto::ledare::routing::{
    Graph, NativeAccess, Node, Pin, Segment, Via, native_access, node, pin, segment,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact::Kind};
use stick_frontend::variant::{
    Def, Half, Id, Item, Join, Of, RailJoin, Side, StatementKind, Variant,
};
use stick_frontend::{Diagnostic, Facts, Span};

use crate::contacts::{Placed, layer_of, window};

/// The graph that `variant` makes on `rows`, the rows as the rows'
/// placement places step 1's declarations of it, before any lowering
/// widens a gap, with `facts`, what its checks read of its block; or the
/// diagnostics, at the diagram's places, of what it refuses.
pub fn expand(variant: &Variant, rows: &Rows, facts: &Facts) -> Result<Expanded, Vec<Diagnostic>> {
    let mut expander = Expander {
        variant,
        placed: Placed::new(rows),
        metals: &facts.pdk.metals,
        graph: Graph::default(),
        nodes: Vec::new(),
        segments: Vec::new(),
        accesses: Vec::new(),
        names: BTreeMap::new(),
        pins: BTreeSet::new(),
        diagnostics: not_yet(variant),
    };
    if !expander.diagnostics.is_empty() {
        return Err(expander.diagnostics);
    }
    let mut wires: Vec<Id> = (0..variant.things.len())
        .map(|i| Id(i as u32))
        .filter(|&id| matches!(variant.thing(id).def, Def::Wire(_)))
        .collect();
    wires.sort_by_key(|&id| variant.thing(id).range.start);
    for id in wires {
        expander.wire(id);
    }
    if !expander.diagnostics.is_empty() {
        return Err(expander.diagnostics);
    }
    let provenance = [expander.nodes, expander.segments, expander.accesses].concat();
    Ok(Expanded {
        graph: MessageField::some(expander.graph),
        provenance,
        ..Default::default()
    })
}

/// What the steps after 2a expand, which `expand` refuses until they do,
/// each at its place.
fn not_yet(variant: &Variant) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    let mut refuse = |range: Span, what: &str, step: &str| {
        found.push(Diagnostic::new(
            range,
            format!(
                "the expansion doesn't draw {what} yet, which step {step} of \
                 proposals/stick_blocks.md adds"
            ),
        ));
    };
    for thing in &variant.things {
        match &thing.def {
            Def::Column(_) => refuse(thing.range, "a column", "2b"),
            Def::Wire(wire) => {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        Join::End(range) => refuse(*range, "a free end", "2b"),
                        // A wire's own `cuts` reaches its joins with
                        // columns alone, which are refused with the columns.
                        Join::Contacts(c) if c.cuts.is_some() => {
                            refuse(c.range, "a join's `cuts`", "2f");
                        }
                        Join::Gate(g) if g.cuts.is_some() => {
                            refuse(g.range, "a join's `cuts`", "2f");
                        }
                        _ => {}
                    }
                }
                if !wire.to.is_empty() || wire.pin.is_some() {
                    refuse(thing.range, "a wire's `to` or `pin`", "2b");
                }
            }
            Def::Rail(rail) => {
                for join in &rail.joins {
                    if let RailJoin::Contacts(contacts) = join {
                        refuse(contacts.range, "a rail's contacts", "2b");
                    }
                }
                if !rail.to.is_empty() || rail.pin.is_some() {
                    refuse(thing.range, "a rail's `to` or `pin`", "2b");
                }
            }
            Def::Frame(frame) => {
                for strap in &frame.straps {
                    refuse(strap.range, "a strap", "2b");
                }
                for symmetry in &frame.symmetry {
                    refuse(symmetry.range, "a symmetry statement", "2e");
                }
            }
            _ => {}
        }
    }
    for strap in &variant.straps {
        refuse(strap.range, "a strap", "2b");
    }
    for statement in &variant.statements {
        match statement.kind {
            // The rows' declarations state the gaps (step 1).
            StatementKind::LeastGap { .. } | StatementKind::ExactGap { .. } => {}
            StatementKind::LeftOf { .. } | StatementKind::Above { .. } => {
                refuse(statement.range, "an order", "2d");
            }
            _ => refuse(statement.range, "this statement", "2f"),
        }
    }
    found.sort_by_key(|d| (d.range.start, d.range.end));
    found
}

/// A contact, gate strap or terminal that a wire takes.
struct Taken<'a> {
    /// The placed contact.
    contact: &'a Contact,
    /// A transistor's contact or gate strap, escaping up or down to the
    /// wire's track; `None` for a passive device's terminal.
    side: Option<Side>,
    /// Whether it is a source or drain contact, of a `contacts` join.
    sd: bool,
    /// The band, for the contacts of two rows that face each other.
    band: Id,
    /// The join's call.
    range: Span,
    /// Its set in the diagram's words: "`pair`'s contacts of \"tail\"".
    set: String,
}

/// A node on a wire's track: a via, or a terminal's pin on the wire's
/// layer.
struct Stop {
    /// The node.
    node: String,
    /// Its part of a run's piece's name: the rows' name of its contact.
    key: String,
    /// The middle of its contact's window, which orders the run.
    x: i64,
}

struct Expander<'a> {
    variant: &'a Variant,
    placed: Placed<'a>,
    metals: &'a [String],
    graph: Graph,
    /// The provenance of the nodes, the segments and the accesses, each in
    /// the graph's order.
    nodes: Vec<Origin>,
    segments: Vec<Origin>,
    accesses: Vec<Origin>,
    /// Every name made, with the place of what made it.
    names: BTreeMap<String, Span>,
    /// The rows' contacts whose pins the graph holds.
    pins: BTreeSet<String>,
    diagnostics: Vec<Diagnostic>,
}

fn origin(name: &str, range: Span, what: String) -> Origin {
    Origin {
        name: name.to_string(),
        start: range.start,
        end: range.end,
        what,
        ..Default::default()
    }
}

impl<'a> Expander<'a> {
    fn fail(&mut self, range: Span, text: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, text));
    }

    /// Takes `name` for what the text at `range` makes, or refuses it at
    /// both places where something has it already.
    fn claim(&mut self, name: &str, range: Span) -> bool {
        if let Some(&other) = self.names.get(name) {
            let message = format!(
                "the expansion names two things {name:?}, of this entry and another, which \
                 its rule of names doesn't tell apart"
            );
            self.fail(other, message.clone());
            self.fail(range, message);
            return false;
        }
        self.names.insert(name.to_string(), range);
        true
    }

    /// The label of `id`, or its word where it has none, which a band and
    /// a track always have.
    fn label(&self, id: Id) -> String {
        let thing = self.variant.thing(id);
        thing
            .label
            .clone()
            .unwrap_or_else(|| thing.def.word().to_string())
    }

    /// `of` in a name: its band's label, and its half after it.
    fn of_name(&self, of: &Of) -> String {
        let band = self.label(of.band);
        match of.half {
            None => band,
            Some(Half::Left) => format!("{band}.left"),
            Some(Half::Right) => format!("{band}.right"),
        }
    }

    /// `of`'s set of `what` on `net`, in the diagram's words.
    fn set_words(&self, of: &Of, what: &str, net: &str) -> String {
        let band = self.variant.name(of.band);
        let half = match of.half {
            None => "",
            Some(Half::Left) => " in its left half",
            Some(Half::Right) => " in its right half",
        };
        format!("{band}'s {what} of {net:?}{half}")
    }

    /// The name of wire `id`: its label, or its track's and its net, and
    /// its first join where its track holds two wires of its net.
    fn wire_name(&self, id: Id) -> String {
        let variant = self.variant;
        if let Some(label) = &variant.thing(id).label {
            return label.clone();
        }
        let wire = variant.wire(id);
        let track = variant.track(wire.track);
        let base = format!("{}.{}", self.label(wire.track), wire.net);
        let shared = track
            .wires
            .iter()
            .filter(|&&w| variant.wire(w).net == wire.net)
            .count()
            > 1;
        let first = wire.joins.first().and_then(|item| item.joins().first());
        match first {
            Some(join) if shared => format!("{base}.{}", self.join_name(join)),
            _ => base,
        }
    }

    /// A join in a wire's name.
    fn join_name(&self, join: &Join) -> String {
        match join {
            Join::Via(via) => match &self.variant.thing(*via).label {
                Some(label) => label.clone(),
                None => self.label(self.variant.via(*via).column),
            },
            Join::Contacts(contacts) => self.of_name(&contacts.of),
            Join::Gate(gate) => format!("{}.gate", self.of_name(&gate.of)),
            Join::End(_) => "end".to_string(),
        }
    }

    /// The bands and tracks of the frame that holds `track`, top to bottom,
    /// a row's own tracks above and below it.
    fn heights(&self, track: Id) -> Vec<Id> {
        let variant = self.variant;
        for &frame in &variant.frames {
            let mut found = Vec::new();
            for &id in &variant.frame(frame).rows {
                match &variant.thing(id).def {
                    Def::Row(row) => {
                        found.extend(&row.above);
                        found.push(id);
                        found.extend(&row.below);
                    }
                    _ => found.push(id),
                }
            }
            if found.contains(&track) {
                return found;
            }
        }
        Vec::new()
    }

    /// The index of `layer` among the metals, bottom up.
    fn metal(&self, layer: &str) -> Option<usize> {
        self.metals.iter().position(|m| m == layer)
    }

    /// The placed row of band `band`, or a diagnostic at `range`.
    fn row(&mut self, band: Id, range: Span) -> Option<&'a Row> {
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        let found = self.placed.row(&name);
        if found.is_none() {
            let message = format!(
                "{} isn't among the placed rows that the expansion was given",
                self.variant.name(band)
            );
            self.fail(range, message);
        }
        found
    }

    /// What a wire's `contacts` or `gate` join takes, left to right as
    /// placed; refused where it takes nothing as placed.
    fn take(
        &mut self,
        wire: Id,
        heights: &[Id],
        of: &Of,
        net: &str,
        gate: bool,
        range: Span,
    ) -> Vec<Taken<'a>> {
        let variant = self.variant;
        let passive = matches!(
            variant.thing(of.band).def,
            Def::Resistors(_) | Def::Capacitors(_)
        );
        let (kind, what) = match (passive, gate) {
            (true, _) => (Kind::TERMINAL, "terminals"),
            (false, false) => (Kind::SD, "contacts"),
            (false, true) => (Kind::GATE, "gate straps"),
        };
        let set = self.set_words(of, what, net);
        let side = if passive {
            None
        } else {
            let track = variant.wire(wire).track;
            let at = |id: Id| heights.iter().position(|&h| h == id);
            match (at(track), at(of.band)) {
                (Some(t), Some(b)) => Some(if t < b { Side::Up } else { Side::Down }),
                _ => {
                    self.fail(
                        range,
                        format!(
                            "{} stands in another frame than the wire's track, {}",
                            variant.name(of.band),
                            variant.name(track)
                        ),
                    );
                    return Vec::new();
                }
            }
        };
        let Some(row) = self.row(of.band, range) else {
            return Vec::new();
        };
        let contacts = self.placed.select(row, kind, net, of.half);
        if contacts.is_empty() {
            self.fail(range, format!("{set} are none as the rows are placed"));
            return Vec::new();
        }
        contacts
            .into_iter()
            .map(|contact| Taken {
                contact,
                side,
                sd: kind == Kind::SD,
                band: of.band,
                range,
                set: set.clone(),
            })
            .collect()
    }

    fn node(&mut self, kind: node::Kind, name: &str, range: Span, what: String) {
        self.graph.nodes.push(Node {
            kind: Some(kind),
            ..Default::default()
        });
        self.nodes.push(origin(name, range, what));
    }

    #[allow(clippy::too_many_arguments)]
    fn segment(
        &mut self,
        name: &str,
        layer: &str,
        start: &str,
        end: &str,
        direction: segment::Direction,
        range: Span,
        what: String,
    ) {
        self.graph.segments.push(Segment {
            name: name.to_string(),
            layer: layer.to_string(),
            start: start.to_string(),
            end: end.to_string(),
            direction: EnumValue::from(direction),
            ..Default::default()
        });
        self.segments.push(origin(name, range, what));
    }

    /// The pin of `taken`'s contact, once in the graph.
    fn pin(&mut self, taken: &Taken) {
        let name = &taken.contact.name;
        if !self.pins.insert(name.clone()) {
            return;
        }
        if !self.claim(name, taken.range) {
            return;
        }
        let area = if taken.side.is_some() {
            pin::NativeArea::AUTO
        } else {
            pin::NativeArea::OFF
        };
        let kind = node::Kind::Pin(Box::new(Pin {
            name: name.clone(),
            source: name.clone(),
            native_area: EnumValue::from(area),
            ..Default::default()
        }));
        self.node(kind, name, taken.range, format!("one of {}", taken.set));
    }

    fn via(&mut self, name: &str, bottom: &str, top: &str, at: Option<&str>) -> node::Kind {
        node::Kind::Via(Box::new(Via {
            name: name.to_string(),
            bottom: bottom.to_string(),
            top: top.to_string(),
            at: at.map(String::from),
            ..Default::default()
        }))
    }

    /// Expands wire `id`.
    fn wire(&mut self, id: Id) {
        let variant = self.variant;
        let wire = variant.wire(id);
        let name = self.wire_name(id);
        let range = variant.thing(id).range;
        if !self.claim(&name, range) {
            return;
        }
        let words = format!("the wire of {:?} on {}", wire.net, variant.name(wire.track));
        let heights = self.heights(wire.track);
        let mut taken: Vec<Taken<'a>> = Vec::new();
        for join in wire.joins.iter().flat_map(Item::joins) {
            let found = match join {
                Join::Contacts(c) => self.take(id, &heights, &c.of, &c.net, false, c.range),
                Join::Gate(g) => self.take(id, &heights, &g.of, &g.net, true, g.range),
                // Refused until 2b (not_yet).
                Join::Via(_) | Join::End(_) => Vec::new(),
            };
            taken.extend(found);
        }
        let wire_layer = wire.layer.clone();
        let top = self.metal(&wire_layer);
        // Each contact of the row below that faces one of the row above:
        // its via is the upper one's.
        let mut shared: BTreeMap<usize, usize> = BTreeMap::new();
        for (k, lower) in taken.iter().enumerate() {
            if !lower.sd || lower.side != Some(Side::Up) {
                continue;
            }
            let w = window(lower.contact);
            if let Some(u) = taken.iter().position(|upper| {
                let v = window(upper.contact);
                upper.sd
                    && upper.side == Some(Side::Down)
                    && upper.band != lower.band
                    && v.x0 < w.x1
                    && w.x0 < v.x1
                    && !shared.values().any(|&s| s == k)
            }) {
                shared.insert(k, u);
            }
        }
        let mut stops: Vec<Stop> = Vec::new();
        // The joins refused, each once.
        let mut refused: BTreeSet<u32> = BTreeSet::new();
        let mut vias: Vec<Option<String>> = Vec::new();
        for (k, t) in taken.iter().enumerate() {
            self.pin(t);
            let contact = &t.contact.name;
            let base = format!("{name}/{contact}");
            let layer = layer_of(t.contact).to_string();
            let x = {
                let w = window(t.contact);
                (w.x0 + w.x1) / 2
            };
            if t.side.is_some() {
                if top.is_none_or(|top| Some(top) <= self.metal(&layer)) {
                    vias.push(None);
                    if !refused.insert(t.range.start) {
                        continue;
                    }
                    self.fail(
                        t.range,
                        format!(
                            "{} escape on {layer} to a via up to the wire's layer, which \
                             {wire_layer} isn't above",
                            t.set
                        ),
                    );
                    continue;
                }
                if let Some(&u) = shared.get(&k) {
                    vias.push(vias[u].clone());
                    continue;
                }
                let via = format!("{base}.via");
                if !self.claim(&via, t.range) {
                    vias.push(None);
                    continue;
                }
                let what = match shared.iter().find(|&(_, &u)| u == k) {
                    Some((&lower, _)) => format!(
                        "the via of {words} over one of {} and the one of {} that faces it",
                        t.set, taken[lower].set
                    ),
                    None => format!("the via of {words} over one of {}", t.set),
                };
                let kind = self.via(&via, &layer, &wire_layer, None);
                self.node(kind, &via, t.range, what);
                stops.push(Stop {
                    node: via.clone(),
                    key: contact.clone(),
                    x,
                });
                vias.push(Some(via));
            } else {
                vias.push(None);
                if refused.contains(&t.range.start) {
                    continue;
                }
                let (Some(top), Some(bottom)) = (top, self.metal(&layer)) else {
                    refused.insert(t.range.start);
                    self.fail(t.range, format!("{} are on {layer}, no metal", t.set));
                    continue;
                };
                if top < bottom {
                    refused.insert(t.range.start);
                    self.fail(
                        t.range,
                        format!(
                            "{} are on {layer}, above the wire's layer, {wire_layer}, which a \
                             via from their metal up to the wire can't reach",
                            t.set
                        ),
                    );
                    continue;
                }
                if top == bottom {
                    stops.push(Stop {
                        node: contact.clone(),
                        key: contact.clone(),
                        x,
                    });
                    continue;
                }
                let via = format!("{base}.via");
                if !self.claim(&via, t.range) {
                    continue;
                }
                let kind = self.via(&via, &layer, &wire_layer, Some(contact));
                self.node(
                    kind,
                    &via,
                    t.range,
                    format!("the via of {words} on one of {}", t.set),
                );
                stops.push(Stop {
                    node: via,
                    key: contact.clone(),
                    x,
                });
            }
        }
        // The escapes, then the run.
        for (t, via) in taken.iter().zip(&vias) {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            let escape = format!("{name}/{}.escape", t.contact.name);
            if !self.claim(&escape, t.range) {
                continue;
            }
            let direction = match side {
                Side::Up => segment::Direction::UP,
                Side::Down => segment::Direction::DOWN,
            };
            self.segment(
                &escape,
                layer_of(t.contact),
                &t.contact.name,
                via,
                direction,
                t.range,
                format!("the escape from one of {} to {words}", t.set),
            );
        }
        stops.sort_by_key(|s| s.x);
        // A wire that takes one terminal alone, on the terminal's own
        // metal, would be its pin and nothing else: no via, escape or run,
        // which the lowering refuses as a terminal that nothing meets.
        if let [stop] = &stops[..]
            && stop.node == stop.key
            && taken.len() == 1
        {
            self.fail(
                taken[0].range,
                format!(
                    "{words} takes one of {} alone, on its own metal, {wire_layer}, so it draws \
                     nothing beyond the terminal",
                    taken[0].set
                ),
            );
            return;
        }
        for pair in stops.windows(2) {
            let piece = format!("{name}/{}-{}", pair[0].key, pair[1].key);
            if !self.claim(&piece, range) {
                continue;
            }
            self.segment(
                &piece,
                &wire_layer,
                &pair[0].node,
                &pair[1].node,
                segment::Direction::RIGHT,
                range,
                format!("a piece of {words}"),
            );
        }
        // The accesses: a contact's envelope the vias of every contact
        // that the wire takes, a gate strap's none.
        let mut envelope: Vec<String> = Vec::new();
        for (t, via) in taken.iter().zip(&vias) {
            if let (true, Some(via)) = (t.sd, via)
                && !envelope.contains(via)
            {
                envelope.push(via.clone());
            }
        }
        for (t, via) in taken.iter().zip(&vias) {
            let (Some(side), Some(via)) = (t.side, via) else {
                continue;
            };
            let access = format!("{name}/{}", t.contact.name);
            if !self.claim(&access, t.range) {
                continue;
            }
            self.graph.accesses.push(NativeAccess {
                name: access.clone(),
                pin: t.contact.name.clone(),
                landing: via.clone(),
                side: EnumValue::from(match side {
                    Side::Up => native_access::Side::UP,
                    Side::Down => native_access::Side::DOWN,
                }),
                envelope: if t.sd { envelope.clone() } else { Vec::new() },
                ..Default::default()
            });
            self.accesses.push(origin(
                &access,
                t.range,
                format!("the access from {words} to one of {}", t.set),
            ));
        }
    }
}

#[cfg(test)]
#[path = "expand_tests.rs"]
mod tests;
