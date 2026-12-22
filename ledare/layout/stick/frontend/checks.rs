// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a variant that read the [`Variant`] that `resolve` builds
//! (stick_format.md, "Each variant checks"): the order of joins, the nets,
//! which rows a wire names, the pins, the gaps, the orders, and each
//! statement's checks, as stick_format.md's "Intents, and where each
//! statement is checked" assigns them to `resolve`. The symmetry
//! statements' are [`crate::symmetry`]'s.
//!
//! None of them knows a distance, a shape or a gate: they read the written
//! order. A column's place left to right is its place in its frame's
//! `columns`, frames left to right, and a band's left and right ends the
//! places of its `left_end` and `right_end`; a line's height is its place in
//! its frame's `rows`, a row's own tracks around it, and a column's height
//! runs from the highest line that joins it to the lowest, and on to an
//! edge that it reaches.
//!
//! What they read of the written order is an [`Index`] (index.rs):
//! heights.rs and vertical_order.rs tell what heights a column reaches, and
//! forced_apart.rs which columns can't stand at one x. The checks are a
//! [`Checker`]'s, in the order that [`Checker::run`] gives them: the joins
//! (joins.rs) and the sets that they take (sets.rs), the symmetry statements
//! (symmetries.rs), the other statements (statements.rs, relations.rs and
//! clears.rs) with their line expressions (line_expressions.rs), the
//! interface (interface.rs and access.rs), and what can't be drawn
//! (drawable.rs).

mod access;
mod clears;
mod drawable;
mod forced_apart;
mod heights;
mod index;
mod interface;
mod joins;
mod line_expressions;
mod relations;
mod sets;
mod statements;
mod symmetries;
mod vertical_order;

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::document::Span;
use crate::facts::Facts;
use crate::variant::*;

use forced_apart::ForcedApart;
pub(crate) use index::{Index, X, bound};
pub(crate) use interface::{SubcellInterfaceInfo, ports_pinned};

pub(crate) fn check_with_subcells(
    variant: &Variant,
    facts: &Facts,
    subcell_interfaces: &BTreeMap<String, SubcellInterfaceInfo>,
) -> Vec<Diagnostic> {
    let index = Index::new(variant, facts);
    let mut checker = Checker {
        v: variant,
        facts,
        ix: &index,
        subcell_interfaces,
        diagnostics: Vec::new(),
    };
    checker.run();
    checker.diagnostics
}

struct Checker<'a> {
    v: &'a Variant,
    facts: &'a Facts,
    ix: &'a Index<'a>,
    subcell_interfaces: &'a BTreeMap<String, SubcellInterfaceInfo>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Checker<'a> {
    fn fail(&mut self, range: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    fn name(&self, id: Id) -> String {
        self.v.name(id)
    }

    /// The label of `id`, as a diagram writes it; "" where it has none, as
    /// a band never has.
    fn label(&self, id: Id) -> String {
        self.v.thing(id).label.clone().unwrap_or_default()
    }

    /// `ids` in the diagram's words, joined by "and".
    fn names(&self, ids: &[Id]) -> String {
        let names: Vec<String> = ids.iter().map(|&id| self.name(id)).collect();
        names.join(" and ")
    }

    fn run(&mut self) {
        for (id, thing) in self.v.things.iter().enumerate() {
            let id = Id(id as u32);
            match &thing.def {
                Def::Wire(wire) => self.wire(id, wire),
                Def::Rail(rail) => self.rail(id, rail),
                Def::Column(column) => self.column(id, column),
                _ => {}
            }
        }
        for strap in all_straps(self.v) {
            self.strap(strap);
        }
        let mut mirror_y_equalities: BTreeMap<usize, Vec<(Id, Id, Span)>> = BTreeMap::new();
        for (f, symmetry) in all_symmetry(self.v) {
            if let Some((a, b)) = &symmetry.about {
                self.contact_set(a);
                self.contact_set(b);
            }
            self.over_parts(symmetry);
            // A statement speaks of its frame: the lines that it names are
            // its frame's.
            let named = symmetry
                .within
                .iter()
                .flat_map(|&(a, b)| [a, b])
                .chain(symmetry.about_track);
            for line in named {
                if self.ix.height(line).is_some_and(|(lf, _)| lf != f) {
                    self.fail(
                        symmetry.range,
                        format!(
                            "{} is a line of another frame than this statement's, which speaks \
                             of its own",
                            self.name(line)
                        ),
                    );
                }
            }
            let mut other_frame_cols: BTreeSet<Id> = BTreeSet::new();
            for &(a, b) in &symmetry.columns {
                for col in [a, b] {
                    if self.ix.column.get(&col).is_some_and(|&(cf, _)| cf != f)
                        && other_frame_cols.insert(col)
                    {
                        self.fail(
                            symmetry.range,
                            format!(
                                "{} is a column of another frame than this statement's, which \
                                 speaks of its own",
                                self.name(col)
                            ),
                        );
                    }
                }
            }
            if symmetry.kind == SymmetryKind::MirrorY {
                for &(a, b) in &symmetry.columns {
                    // Only pairs that actually matched at least one point pair
                    // (interior join or top/bottom edge) hold a.x == b.x.
                    let effective = a != b
                        && symmetry.judged.images.iter().any(|(p, q)| {
                            matches!(
                                (&p.place, &q.place),
                                (crate::variant::Place::Column(x), crate::variant::Place::Column(y))
                                    if (*x == a && *y == b) || (*x == b && *y == a)
                            )
                        });
                    if !effective {
                        continue;
                    }
                    if let Some((left, right, why)) = self.ix.columns_forced_apart(a, b) {
                        let reason = match why {
                            ForcedApart::Overlap(layers) => format!(
                                "their metal on {} overlaps in height, so `columns` orders {} \
                                 left of {}",
                                layers.join(", "),
                                self.name(left),
                                self.name(right)
                            ),
                            ForcedApart::LeftOf => format!(
                                "a `left_of` statement orders {} left of {}",
                                self.name(left),
                                self.name(right)
                            ),
                            ForcedApart::BoundChain => format!(
                                "the bound order forces {} left of {}",
                                self.name(left),
                                self.name(right)
                            ),
                        };
                        self.fail(
                            symmetry.range,
                            format!(
                                "{} and {} are paired by this `mirror_y`, which holds them at \
                                 one x, but {reason}",
                                self.name(a),
                                self.name(b)
                            ),
                        );
                    } else {
                        mirror_y_equalities
                            .entry(f)
                            .or_default()
                            .push((a, b, symmetry.range));
                    }
                }
            }
            if let Some(row) = symmetry.axis_cells {
                self.axis_cells(f, symmetry, row);
            }
        }
        for (f, equalities) in mirror_y_equalities {
            for (span, message) in self.ix.mirror_y_transitive_conflicts(f, &equalities) {
                self.fail(span, message);
            }
        }
        self.continues_joins();
        self.statements();
        self.drawable();
    }
}

/// Every strap: each frame's, then the layout's.
pub(crate) fn all_straps(variant: &Variant) -> impl Iterator<Item = &Strap> {
    variant
        .frames
        .iter()
        .flat_map(|&f| variant.frame(f).straps.iter())
        .chain(&variant.straps)
}

/// Every symmetry statement, with its frame's index.
pub(crate) fn all_symmetry(variant: &Variant) -> impl Iterator<Item = (usize, &Symmetry)> {
    variant
        .frames
        .iter()
        .enumerate()
        .flat_map(move |(i, &f)| variant.frame(f).symmetry.iter().map(move |s| (i, s)))
}

/// The width that column `id` is drawn at, in nm: its own `width`, else
/// that of a `width` statement that sizes its net on its layer, which sizes
/// the metals from m2 up, else its layer's least; `None` where the PDK
/// states no least.
pub(crate) fn column_width(v: &Variant, facts: &Facts, id: Id) -> Option<i64> {
    let column = v.column(id);
    let routed = facts.pdk.metals.iter().skip(1).any(|m| *m == column.layer);
    let stated = v
        .statements
        .iter()
        .find_map(|statement| match &statement.kind {
            StatementKind::Width {
                nets,
                value,
                layers,
            } if routed
                && nets.contains(&column.net)
                && layers.as_ref().is_none_or(|l| l.contains(&column.layer)) =>
            {
                Some(*value)
            }
            _ => None,
        });
    column
        .width
        .or(stated)
        .or_else(|| facts.pdk.min_widths.get(&column.layer).copied())
}
