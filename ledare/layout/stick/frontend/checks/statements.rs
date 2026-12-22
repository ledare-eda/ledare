// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the layout's statements ([`Checker::statements`]): of the
//! nets that they size, space, shield and cut, of the matched groups that
//! they name, and of the fill's rows. A statement that relates two things is
//! checked in relations.rs, a `clear` in clears.rs, and a line's in
//! line_expressions.rs.

use std::collections::{BTreeMap, BTreeSet};

use crate::document::Span;
use crate::facts::DeviceKind;
use crate::variant::*;

use super::{Checker, all_straps, all_symmetry};

#[cfg(test)]
#[path = "statements_tests.rs"]
mod tests;

/// A statement's layers as a set: their order and repeats mean nothing.
fn same_layers(layers: &[String]) -> BTreeSet<&str> {
    layers.iter().map(String::as_str).collect()
}

impl<'a> Checker<'a> {
    pub(super) fn statements(&mut self) {
        let statements = &self.v.statements;
        let mut widths: BTreeMap<&str, Span> = BTreeMap::new();
        let mut single: BTreeMap<&str, Span> = BTreeMap::new();
        let mut shields: BTreeMap<&str, &str> = BTreeMap::new();
        // The sets that meet and the rows that the fill keeps out of, each
        // once.
        let mut met: Vec<&ContactSet> = Vec::new();
        let mut excluded: BTreeSet<Id> = BTreeSet::new();
        let mut duplicate_excluded = false;
        let metals = &self.facts.pdk.metals;
        let routed: BTreeSet<&str> = metals.iter().skip(1).map(String::as_str).collect();
        for s in statements {
            let range = s.range;
            match &s.kind {
                StatementKind::Width {
                    nets,
                    value,
                    layers,
                } => {
                    if nets.is_empty() {
                        self.fail(range, "this `min_width` names no net");
                    }
                    if *value <= 0 {
                        self.fail(
                            range,
                            format!("a width of {value} nm: a width is more than 0 nm"),
                        );
                    }
                    if let Some(layers) = layers {
                        if layers.is_empty() {
                            self.fail(
                                range,
                                "`layers = []` names no layer, which would read as every metal: \
                                 leave `layers` out for every metal from m2 up",
                            );
                        }
                        for layer in layers {
                            if !routed.contains(layer.as_str()) {
                                self.fail(
                                    range,
                                    format!(
                                        "{layer:?} is no layer that a width sizes: the PDK's metals \
                                         from m2 up"
                                    ),
                                );
                            }
                        }
                    }
                    for net in nets {
                        if widths.contains_key(net.as_str()) {
                            self.fail(
                                range,
                                format!(
                                    "{net:?} is sized by another `min_width` too, where one sizes \
                                     a net"
                                ),
                            );
                        }
                        widths.insert(net, range);
                        // Settled by the route's layers, as a landing on a
                        // cell's pins rises to its route ([`Index::pinned`]):
                        // nothing after the front end checks a width's net
                        // or its partner's.
                        if !self.routed(net) {
                            self.fail(
                                range,
                                format!("{net:?} has no metal from m2 up in the diagram for a width to size"),
                            );
                        }
                        for (_, symmetry) in all_symmetry(self.v) {
                            let partner = symmetry.partner(net);
                            if partner == net || !self.routed(partner) {
                                continue;
                            }
                            let sized = statements.iter().any(|o| {
                                matches!(&o.kind, StatementKind::Width { nets: n, value: v, layers: l }
                                    if n.iter().any(|x| x == partner) && v == value
                                        && l.as_deref().map(same_layers) == layers.as_deref().map(same_layers))
                            });
                            if !sized {
                                self.fail(
                                    range,
                                    format!(
                                        "{net:?}'s partner under {}, {partner:?}, isn't sized alike: \
                                         state a `min_width` of it of the same value and layers",
                                        symmetry.kind.word()
                                    ),
                                );
                            }
                        }
                    }
                }
                StatementKind::Spacing { a, b, times } => {
                    if a.is_empty() || b.is_empty() {
                        self.fail(range, "each list of a `spacing` names a net");
                    }
                    let both: Vec<&String> = a.iter().filter(|n| b.contains(n)).collect();
                    if !both.is_empty() {
                        self.fail(
                            range,
                            format!("{both:?} are in both lists of this `spacing`"),
                        );
                    }
                    if *times < 2 {
                        self.fail(
                            range,
                            format!("times = {times}: a whole number of each layer's least spacing, at least 2"),
                        );
                    }
                    let layers = |of: &BTreeMap<String, BTreeSet<String>>,
                                  nets: &[String]|
                     -> BTreeSet<String> {
                        nets.iter()
                            .flat_map(|n| of.get(n).into_iter().flatten())
                            .filter(|l| routed.contains(l.as_str()))
                            .cloned()
                            .collect()
                    };
                    // Each list's metal from m2 up that may be, as a
                    // landing on a cell's pins may hold the layers below its
                    // route: a list that has none maybe has none, as its
                    // routes are below m2, and two lists that share no layer
                    // maybe share none. Where they share one maybe and none
                    // for certain, a pin's layer decides, which the front end
                    // doesn't know: it leaves the spacing to the lowering
                    // (routing/lowering/rules/spacings.rs), which counts each via
                    // stack's metal, keeps the two apart on each layer that
                    // they share, and refuses the spacing where the drawn
                    // metal shares no layer, as `Layout.finish` does.
                    let (ma, mb) = (layers(&self.ix.maybe, a), layers(&self.ix.maybe, b));
                    if ma.is_empty() || mb.is_empty() {
                        self.fail(
                            range,
                            "a list of this `spacing` has no metal from m2 up in the diagram, which \
                             it would keep apart",
                        );
                    } else if ma.is_disjoint(&mb) {
                        self.fail(
                            range,
                            "the two lists of this `spacing` have metal on no layer from m2 up alike, \
                             where it would keep them apart",
                        );
                    }
                    for o in statements {
                        if let StatementKind::Shield { net, by } = &o.kind
                            && ((a.contains(net) && b.contains(by))
                                || (b.contains(net) && a.contains(by)))
                        {
                            self.fail(
                                range,
                                format!(
                                    "{by:?} shields {net:?}, within room for another wire of it, \
                                     which a spacing of the two contradicts: state one or the other"
                                ),
                            );
                        }
                    }
                }
                StatementKind::Shield { net, by } => {
                    let mut refused = false;
                    if !self.facts.is_power(by) {
                        self.fail(
                            range,
                            format!("{by:?} is no supply or ground port, which a shield is"),
                        );
                        refused = true;
                    }
                    if net == by {
                        self.fail(range, "a net can't shield itself");
                        refused = true;
                    }
                    match shields.get(net.as_str()) {
                        Some(other) if other != by => {
                            self.fail(
                                range,
                                format!("{net:?} is shielded by {other:?} already: one net shields a net"),
                            );
                            refused = true;
                        }
                        _ => {
                            shields.insert(net, by);
                        }
                    }
                    // The written order beside its columns, of a shield that
                    // could hold.
                    if !refused {
                        crate::shield::check(
                            self.ix,
                            self.facts,
                            net,
                            by,
                            range,
                            &mut self.diagnostics,
                        );
                    }
                }
                StatementKind::Clear { first, last } => self.clear(*first, *last, range),
                // Which diagram draws each device is the call tree's to
                // check (`parts::check_tree`): the block's own layout may
                // name the devices that its subcells draw.
                StatementKind::SameMetal { devices, coverage } => {
                    self.group(devices, range, Some(*coverage));
                }
                StatementKind::AllowUnrelatedConductors { devices } => {
                    self.group(devices, range, None);
                }
                StatementKind::LeastSpaces { nets, layers } => {
                    let rows_figures = layers.iter().any(|l| l == "poly" || l == "diff");
                    for layer in layers {
                        if !(metals.contains(layer) || layer == "poly" || layer == "diff") {
                            self.fail(
                                range,
                                format!(
                                    "{layer:?} is none of the PDK's metals, \"poly\" or \"diff\""
                                ),
                            );
                        }
                    }
                    if rows_figures
                        && (!nets.is_empty() || layers.iter().any(|l| metals.contains(l)))
                    {
                        self.fail(
                            range,
                            "the rows' poly and diffusion figures are the block's, of no net and of \
                             no metal: state them apart",
                        );
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::LeastSpaces { nets: n, layers: l } = &o.kind else {
                            continue;
                        };
                        let nets_meet =
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x));
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `least_spaces` covers some of the same nets on the same \
                                 layers: a line is kept at the least by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::LeastSpaces { nets: n, layers: l }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `least_spaces` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::LeastWidths { nets, layers } => {
                    for layer in layers {
                        if !metals.contains(layer) {
                            self.fail(range, format!("{layer:?} is none of the PDK's metals"));
                        }
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::LeastWidths { nets: n, layers: l } = &o.kind else {
                            continue;
                        };
                        let nets_meet =
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x));
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `least_widths` covers some of the same nets on the same \
                                 layers: a line is kept at the least by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::LeastWidths { nets: n, layers: l }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `least_widths` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::NoEndPads { nets, layers, at } => {
                    for layer in layers {
                        if !metals.contains(layer) {
                            self.fail(range, format!("{layer:?} is none of the PDK's metals"));
                        }
                    }
                    for o in statements {
                        if std::ptr::eq(o, s) {
                            break;
                        }
                        let StatementKind::NoEndPads {
                            nets: n,
                            layers: l,
                            at: a,
                        } = &o.kind
                        else {
                            continue;
                        };
                        // Two that name joins meet at a join that both name;
                        // one that names joins meets one of nets at their
                        // nets, as it releases the vias of its joins' nets.
                        let nets_meet = if !at.is_empty() && !a.is_empty() {
                            at.iter().any(|x| a.contains(x))
                        } else {
                            nets.is_empty() || n.is_empty() || nets.iter().any(|x| n.contains(x))
                        };
                        let layers_meet = layers.is_empty()
                            || l.is_empty()
                            || layers.iter().any(|x| l.contains(x));
                        if nets_meet && layers_meet {
                            self.fail(
                                range,
                                "another `no_end_pads` covers some of the same nets on the same \
                                 layers: a line's end pads are released by one statement",
                            );
                        }
                    }
                    for net in nets {
                        let image = self.facts.image(net);
                        if image == net {
                            continue;
                        }
                        let covered = statements.iter().any(|o| {
                            matches!(&o.kind, StatementKind::NoEndPads { nets: n, layers: l, .. }
                                if same_layers(l) == same_layers(layers)
                                    && (n.is_empty() || n.iter().any(|x| x == image)))
                        });
                        if !covered {
                            self.fail(
                                range,
                                format!(
                                    "{net:?}'s image under the schematic's pairs, {image:?}, needs \
                                     the same `no_end_pads` on the same layers"
                                ),
                            );
                        }
                    }
                }
                StatementKind::SingleCuts { nets } => {
                    if nets.is_empty() {
                        self.fail(range, "this `single_cuts` names no net");
                    }
                    for net in nets {
                        if single.insert(net, range).is_some() {
                            self.fail(
                                range,
                                format!("{net:?} is named by another `single_cuts` too"),
                            );
                        }
                    }
                }
                StatementKind::LeftOf { a, b, .. } | StatementKind::Above { a, b, .. } => {
                    self.ordered(&s.kind, *a, *b, range);
                }
                // The contacts exist; the column's order against them, which
                // no written order binds, is the solve's to hold.
                StatementKind::LeftOfContacts { contacts, .. } => self.contact_set(contacts),
                StatementKind::LeastGap { a, b, .. } | StatementKind::ExactGap { a, b, .. } => {
                    self.gap(*a, *b, range);
                }
                StatementKind::MostGap { a, b, length } => self.most_gap(*a, *b, *length, range),
                StatementKind::Meet { a, b } => {
                    if self.meet(a, b, range) {
                        for set in [a, b] {
                            let mut overlapped = false;
                            for earlier in &met {
                                if earlier.of.band != set.of.band || earlier.net != set.net {
                                    continue;
                                }
                                let same_filter = match (&earlier.pins, &set.pins) {
                                    (None, None) => true,
                                    (Some(x), Some(y)) => x.same(y),
                                    _ => false,
                                };
                                if earlier.of.half == set.of.half && same_filter {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already: a set \
                                             meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                                if let Some((dev, term)) = self.shared_pin(
                                    earlier.of,
                                    earlier.pins.as_ref(),
                                    set.of,
                                    set.pins.as_ref(),
                                    &set.net,
                                ) {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already (pin \
                                             \"{dev}.{term}\"): a pin meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                                // Subcell rows have no schematic devices for `shared_pin`, so
                                // compare whole-vs-half directly when neither side uses
                                // site-level filtering (`only_sites`/`without_sites`). Distinct
                                // site-filtered `meet` calls on the same private row and net are
                                // checked for overlap on resolved placed sites during placement.
                                let has_site_filter =
                                    earlier.pins.as_ref().is_some_and(PinFilter::uses_sites)
                                        || set.pins.as_ref().is_some_and(PinFilter::uses_sites);
                                if !has_site_filter
                                    && matches!(
                                        &self.v.thing(set.of.band).def,
                                        Def::Cells(c) if c.subcell.is_some()
                                    )
                                    && !matches!(
                                        (earlier.of.half, set.of.half),
                                        (Some(Half::Left), Some(Half::Right))
                                            | (Some(Half::Right), Some(Half::Left))
                                    )
                                {
                                    self.fail(
                                        set.range,
                                        format!(
                                            "the pins of {:?} of {} meet others already: a set \
                                             meets one other",
                                            set.net,
                                            self.whose(set.of)
                                        ),
                                    );
                                    overlapped = true;
                                    break;
                                }
                            }
                            if !overlapped {
                                met.push(set);
                            }
                        }
                    }
                }
                StatementKind::LineUp { a, b } => self.line_up(a, b, range),
                StatementKind::ExcludeFill { rows } => {
                    for &row in rows {
                        if !excluded.insert(row) {
                            duplicate_excluded = true;
                            self.fail(
                                range,
                                format!(
                                    "{} is excluded from the fill twice: name each row once, in \
                                     one `exclude_fill`",
                                    self.name(row)
                                ),
                            );
                        }
                    }
                }
                StatementKind::AlignLines { lines } => {
                    for line in lines {
                        self.check_line_expr(line);
                    }
                }
                StatementKind::LineAt(spec) => {
                    self.check_line_at(spec);
                }
            }
        }
        if !duplicate_excluded {
            self.exclude_fill_spans();
        }
        self.check_align_lines();
        self.check_interface();
        // The nets of `single_cuts`: no `cuts` on their joins, and their
        // partners and images named too.
        for (net, &range) in &single {
            for (_, symmetry) in all_symmetry(self.v) {
                let partner = symmetry.partner(net);
                if !single.contains_key(partner) {
                    self.fail(
                        range,
                        format!(
                            "{net:?}'s partner under {}, {partner:?}, keeps two cuts: name it too, \
                             as mirror images take their cuts alike",
                            symmetry.kind.word()
                        ),
                    );
                }
            }
            let image = self.facts.image(net);
            if !single.contains_key(image) {
                self.fail(
                    range,
                    format!(
                        "{net:?}'s image under the schematic's pairs, {image:?}, keeps two cuts: \
                         name it too, as mirror images take their cuts alike"
                    ),
                );
            }
        }
        if !single.is_empty() {
            self.cuts_of_single(&single);
        }
    }

    /// A statement naming passive rows draws one box from its first named
    /// passive row to its last. Where another statement's passive row stands
    /// between them in one frame's stack, refuse at the statement before
    /// anything is drawn. Mixed block+passive spans and blocks-only bridges
    /// are left to `finish`'s geometric check.
    fn exclude_fill_spans(&mut self) {
        let is_passive = |row: Id| {
            matches!(
                self.v.thing(row).def,
                Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_)
            )
        };
        let mut fills: Vec<(&str, Span, &[Id], usize)> = Vec::new();
        let mut passive_owner: BTreeMap<Id, usize> = BTreeMap::new();
        for s in &self.v.statements {
            let StatementKind::ExcludeFill { rows } = &s.kind else {
                continue;
            };
            let idx = fills.len();
            let mut passive_count = 0usize;
            for &r in rows {
                if is_passive(r) {
                    passive_count += 1;
                    passive_owner.entry(r).or_insert(idx);
                }
            }
            fills.push((s.text.as_str(), s.range, rows.as_slice(), passive_count));
        }
        for (idx, &(text, range, rows, passive_count)) in fills.iter().enumerate() {
            if passive_count < 2 {
                continue;
            }
            for &frame in &self.v.frames {
                let stack = &self.v.frame(frame).rows;
                let positions: Vec<usize> = stack
                    .iter()
                    .enumerate()
                    .filter(|(_, r)| rows.contains(r) && is_passive(**r))
                    .map(|(k, _)| k)
                    .collect();
                let (Some(&first), Some(&last)) = (positions.first(), positions.last()) else {
                    continue;
                };
                if first + 1 >= last {
                    continue;
                }
                for mid in (first + 1)..last {
                    let mid_row = stack[mid];
                    if rows.contains(&mid_row) {
                        continue;
                    }
                    if let Some(&other_idx) = passive_owner.get(&mid_row)
                        && other_idx != idx
                    {
                        let other_text = fills[other_idx].0;
                        self.fail(
                            range,
                            format!(
                                "{text} spans {}, which {other_text} names: a statement with a \
                                 passive row draws one box from {} to {}, which would cover {}'s \
                                 exclusion",
                                self.name(mid_row),
                                self.name(stack[first]),
                                self.name(stack[last]),
                                self.name(mid_row),
                            ),
                        );
                    }
                }
            }
        }
    }

    /// Whether `net` has metal from m2 up in the diagram. Its layers
    /// settle it: a landing on a cell's pins may add only layers below its
    /// route's, which has m2 up where they have ([`Index::pinned`]).
    fn routed(&self, net: &str) -> bool {
        let routed: BTreeSet<&str> = self
            .facts
            .pdk
            .metals
            .iter()
            .skip(1)
            .map(String::as_str)
            .collect();
        self.ix
            .layers
            .get(net)
            .is_some_and(|l| l.iter().any(|x| routed.contains(x.as_str())))
    }

    /// The joins of single cuts' nets that write a `cuts`, and their gate
    /// joins that write a `head_cuts`, whose heads hold one cut already.
    fn cuts_of_single(&mut self, single: &BTreeMap<&str, Span>) {
        let mut found = Vec::new();
        for thing in &self.v.things {
            if let Def::Via(via) = &thing.def
                && via.cuts.is_some()
            {
                let net = &self.v.column(via.column).net;
                if single.contains_key(net.as_str()) {
                    found.push((thing.range, net.clone()));
                }
            }
        }
        let mut sets = Vec::new();
        for thing in &self.v.things {
            if let Def::Wire(wire) = &thing.def {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        Join::Contacts(c) if c.cuts.is_some() => {
                            sets.push((c.range, c.net.clone()))
                        }
                        Join::Gate(g) if g.cuts.is_some() => sets.push((g.range, g.net.clone())),
                        _ => {}
                    }
                }
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                match join {
                    StrapJoin::Contacts(c) if c.cuts.is_some() => {
                        sets.push((c.range, c.net.clone()))
                    }
                    StrapJoin::Gate(g) if g.cuts.is_some() => sets.push((g.range, g.net.clone())),
                    StrapJoin::Rail(landing) if landing.cuts.is_some() => {
                        sets.push((landing.range, strap.net.clone()))
                    }
                    _ => {}
                }
            }
        }
        // Every gate join that states its heads' cuts: a wire's, a rail's
        // and a strap's.
        let mut heads = Vec::new();
        for thing in &self.v.things {
            match &thing.def {
                Def::Wire(wire) => {
                    for join in wire.joins.iter().flat_map(Item::joins) {
                        if let Join::Gate(g) = join
                            && g.head_cuts.is_some()
                        {
                            heads.push((g.range, g.net.clone()));
                        }
                    }
                }
                Def::Rail(rail) => {
                    for join in &rail.joins {
                        if let RailJoin::Gate(g) = join
                            && g.head_cuts.is_some()
                        {
                            heads.push((g.range, g.net.clone()));
                        }
                    }
                }
                _ => {}
            }
        }
        for strap in all_straps(self.v) {
            for join in strap.joins.iter().flat_map(Item::joins) {
                if let StrapJoin::Gate(g) = join
                    && g.head_cuts.is_some()
                {
                    heads.push((g.range, g.net.clone()));
                }
            }
        }
        for (range, net) in heads {
            if single.contains_key(net.as_str()) {
                self.fail(
                    range,
                    format!(
                        "{net:?} keeps single cuts by `single_cuts`, its heads among them, so its \
                         gate joins state no `head_cuts`"
                    ),
                );
            }
        }
        for (range, net) in found {
            self.fail(
                range,
                format!("{net:?} keeps single cuts by `single_cuts`, so its joins state no `cuts`"),
            );
        }
        for (range, net) in sets {
            if single.contains_key(net.as_str()) {
                self.fail(
                    range,
                    format!(
                        "{net:?} keeps single cuts by `single_cuts`, so its joins state no `cuts`"
                    ),
                );
            }
        }
    }

    /// `same_metal`'s, of `coverage`, or `allow_unrelated_conductors`'
    /// devices, where `coverage` is None: none twice, MOSFETs for
    /// `same_metal`, and exactly the members of one matched group that asks
    /// for what the statement serves, but a subcell's `same_metal` at
    /// coverage "none", which may name part of one, whose other members
    /// other diagrams draw, as the call tree checks, with the block's own
    /// statement of it whole (`parts::unrowed_same_metal`); of a placed
    /// block's group, named by its members' paths, [`Checker::placed_group`].
    fn group(&mut self, devices: &[String], range: Span, coverage: Option<Coverage>) {
        let same_metal = coverage.is_some();
        if devices.iter().any(|d| d.contains('/')) {
            self.placed_group(devices, range, same_metal);
            return;
        }
        let mut seen = BTreeSet::new();
        for device in devices {
            if !seen.insert(device) {
                self.fail(range, format!("{device:?} is named twice"));
            }
            if same_metal
                && let Some(d) = self.facts.devices.get(device)
                && d.kind != DeviceKind::Mosfet
            {
                self.fail(
                    range,
                    format!(
                        "{device:?} is {}, where `same_metal` names MOSFETs",
                        d.kind.what()
                    ),
                );
            }
        }
        let mut members: Vec<String> = seen.into_iter().cloned().collect();
        members.sort();
        let asking: Vec<&crate::facts::MatchGroup> = self
            .facts
            .groups
            .iter()
            .filter(|g| {
                if same_metal {
                    g.equal_metal_coverage
                } else {
                    g.no_unrelated_conductors
                }
            })
            .collect();
        // Which group a `same_metal` means, by the one resolution that
        // `Layout.state`, the lowering and the call tree's checks make
        // (`cuts::same_metal_group`): a group whole, or a subcell's part of
        // one at "none", which the call tree holds (`parts`).
        let meant = coverage.map(|coverage| {
            let groups: Vec<cuts::MatchedGroup> = (self.facts.groups.iter())
                .map(|g| cuts::MatchedGroup {
                    members: g.members.iter().map(String::as_str).collect(),
                    same_metal: g.equal_metal_coverage,
                })
                .collect();
            let set: BTreeSet<&str> = members.iter().map(String::as_str).collect();
            let none = coverage == Coverage::None;
            match cuts::same_metal_group(&set, &groups, self.facts.cut, none) {
                cuts::Meant::Whole | cuts::Meant::Part(_) => Ok(()),
                cuts::Meant::PartEqual(group) => {
                    Err(Some(circuit_references::group(group.iter().copied())))
                }
                _ => Err(None),
            }
        });
        match meant {
            Some(Ok(())) => return,
            Some(Err(Some(group))) => {
                let named = match members.as_slice() {
                    [one] => format!("the device {one} is"),
                    _ => format!("the devices {} are", members.join(", ")),
                };
                self.fail(
                    range,
                    format!(
                        "{named} part of the matched group {group}, which a subcell states at \
                         coverage \"none\" alone: the members' shares compared across separate \
                         solves can't be held by either solve, so the block's own layout states \
                         the group's equal coverage whole"
                    ),
                );
                return;
            }
            _ => {}
        }
        if same_metal || !asking.iter().any(|g| g.members == members) {
            let (what, property) = if same_metal {
                ("the same metal", "EqualMetalCoverage")
            } else {
                ("no unrelated conductors", "NoUnrelatedConductors")
            };
            let groups: Vec<String> = (asking.iter())
                .map(|g| circuit_references::group(&g.members))
                .collect();
            self.fail(
                range,
                format!(
                    "the devices {} aren't exactly the members of one matched group of the \
                     schematic's that asks for {what} ({property}); those that do: {}",
                    members.join(", "),
                    if groups.is_empty() {
                        "none".to_string()
                    } else {
                        groups.join(", ")
                    }
                ),
            );
        }
    }

    /// `same_metal`'s or `allow_unrelated_conductors`' devices where they
    /// name a placed block's group by its members' paths ("XC/M1"): each a
    /// path, as a statement names one group, the block's own or a placed
    /// block's; none twice; exactly the members of one group of a block that
    /// the schematic places, at any depth, that asks for what the statement
    /// serves, of those that a parent's lowering holds ([`Facts::placed`]);
    /// and MOSFETs for `same_metal`. Which diagram places the block is the
    /// call tree's to check (`parts::unplaced_paths`).
    fn placed_group(&mut self, devices: &[String], range: Span, same_metal: bool) {
        let own: Vec<&str> = (devices.iter())
            .filter(|d| !d.contains('/'))
            .map(String::as_str)
            .collect();
        if !own.is_empty() {
            self.fail(
                range,
                format!(
                    "{} {} the block's own beside a placed block's devices named by their paths: \
                     a statement names one matched group, of the block's own devices or of a \
                     block that it places, by all its members' paths",
                    own.iter()
                        .map(|d| format!("{d:?}"))
                        .collect::<Vec<_>>()
                        .join(" and "),
                    if own.len() == 1 { "is" } else { "are" },
                ),
            );
            return;
        }
        let mut seen = BTreeSet::new();
        for device in devices {
            if !seen.insert(device.as_str()) {
                self.fail(range, format!("{device:?} is named twice"));
            }
        }
        let asking: Vec<&crate::facts::PlacedGroup> = (self.facts.placed.iter())
            .filter(|g| {
                if same_metal {
                    g.equal_metal_coverage
                } else {
                    g.no_unrelated_conductors
                }
            })
            .collect();
        let found = asking.iter().find(|g| {
            g.members
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                == seen
        });
        let Some(group) = found else {
            let (what, property) = if same_metal {
                ("the same metal", "EqualMetalCoverage")
            } else {
                ("no unrelated conductors", "NoUnrelatedConductors")
            };
            let groups: Vec<&str> = asking.iter().map(|g| g.group.as_str()).collect();
            self.fail(
                range,
                format!(
                    "the devices {} aren't exactly the members of one matched group of a block \
                     that the schematic places that asks for {what} ({property}); those that do: \
                     {}",
                    seen.iter().copied().collect::<Vec<_>>().join(", "),
                    if groups.is_empty() {
                        "none".to_string()
                    } else {
                        groups.join(", ")
                    }
                ),
            );
            return;
        };
        if same_metal {
            for device in devices {
                if !group.mosfets.contains(device) {
                    self.fail(
                        range,
                        format!(
                            "{device:?} is no MOSFET of its block, where `same_metal` names MOSFETs"
                        ),
                    );
                }
            }
        }
    }
}
