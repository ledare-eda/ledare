// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A stick diagram's statements as the layout's (statements.proto), which
//! its caller states on the layout as `Layout.state` states a picture's
//! (stick_format.md, "Other statements" and "Stating a choice";
//! proposals/done/stick_blocks.md, step 2f): each is today's statement of its
//! name, with its meaning.
//!
//! - [`rows_statements`]: those that the rows draw by, `least_spaces` of
//!   `"poly"` or `"diff"` and `single_cuts` of nets, whose heads then hold
//!   one cut, which are stated before the rows are placed, as `Layout.state`
//!   takes them then, so that `stick_declarations` writes them beside the
//!   rows' declarations.
//! - [`stated`]: the layout's statement of each other statement but the
//!   orders, the gaps, `abut`, `pins_at` and `require`, which
//!   the expansion gives in its `Expanded` ([`crate::expand`]), with the
//!   vias' cuts that its joins state and the gaps that its symmetry
//!   statements hold equal.
//!
//! The nets, layers and devices are as the diagram writes them, in its
//! order: `resolve` has checked them, and the layout's checks read them as
//! sets.

use parameters_rust_proto::ledare::SingleCuts;
use statements_rust_proto::ledare::{
    Cleared, SameMetal, Shielded, Spaced, Statement, Widened, same_metal, statement,
};
use stick_frontend::variant::{self, Coverage, StatementKind, Variant};

/// The reason that a statement of single cuts gives, which the layout
/// requires: a diagram writes none of its own, as the block's exceptions
/// file is to give it (decisions/routing.md, "A stick diagram states cuts in
/// the forms of today's statements, ...").
pub const SINGLE_CUTS_WHY: &str =
    "the block's stick diagram states it; the block's exceptions file gives the reason";

/// The statements of `variant` that the rows draw by, in the order of the
/// text, which the caller states before it places the rows: each
/// `least_spaces` of the rows' poly or diffusion figures, which `resolve`
/// keeps apart from a metal's or a net's, and each `single_cuts` of nets.
pub fn rows_statements(variant: &Variant) -> Vec<Statement> {
    variant
        .statements
        .iter()
        .filter(|s| draws_rows(&s.kind))
        .filter_map(|s| stated(variant, s))
        .collect()
}

/// Whether the rows draw by a statement of `kind`.
pub(crate) fn draws_rows(kind: &StatementKind) -> bool {
    match kind {
        StatementKind::LeastSpaces { layers, .. } => layers
            .iter()
            .any(|layer| layer == "poly" || layer == "diff"),
        StatementKind::SingleCuts { .. } => true,
        _ => false,
    }
}

/// The layout's statement of `written`, of `variant`; `None` for one that
/// the graph's orders, the rows' declarations or the expansion's own fields
/// hold: the orders, the gaps, `abut` and `pins_at`, and a row of
/// cells' `meet`, `line_up`, `pass_through` and `exclude_fill`; and for
/// a `no_end_pads` that names joins (`at`), whose vias only the expansion
/// knows, which states it (`Expander::written`).
pub(crate) fn stated(variant: &Variant, written: &variant::Statement) -> Option<Statement> {
    let why = || written.why.clone().unwrap_or_default();
    let kind = match &written.kind {
        StatementKind::Spacing { a, b, times } => statement::Kind::Spaced(Box::new(Spaced {
            a: a.clone(),
            b: b.clone(),
            times: *times,
            ..Default::default()
        })),
        StatementKind::LeastSpaces { nets, layers } => {
            statement::Kind::LeastSpaces(Box::new(cell_rust_proto::ledare::RelaxationStatement {
                nets: nets.clone(),
                layers: layers.clone(),
                why: why(),
                ..Default::default()
            }))
        }
        StatementKind::LeastWidths { nets, layers } => {
            statement::Kind::LeastWidths(Box::new(cell_rust_proto::ledare::RelaxationStatement {
                nets: nets.clone(),
                layers: layers.clone(),
                why: why(),
                ..Default::default()
            }))
        }
        // One that names joins names their vias, which the expansion knows
        // (`Expander::written`).
        StatementKind::NoEndPads { at, .. } if !at.is_empty() => return None,
        StatementKind::NoEndPads { nets, layers, .. } => {
            statement::Kind::NoEndPads(Box::new(cell_rust_proto::ledare::RelaxationStatement {
                nets: nets.clone(),
                layers: layers.clone(),
                why: why(),
                ..Default::default()
            }))
        }
        StatementKind::Clear { first, last } => statement::Kind::Cleared(Box::new(Cleared {
            rows: cleared(variant, *first, *last),
            ..Default::default()
        })),
        StatementKind::SameMetal { devices, coverage } => {
            statement::Kind::SameMetal(Box::new(SameMetal {
                members: devices.clone(),
                coverage: buffa::EnumValue::from(match coverage {
                    Coverage::None => same_metal::Coverage::NONE,
                    Coverage::Equal => same_metal::Coverage::EQUAL,
                }),
                ..Default::default()
            }))
        }
        StatementKind::Width {
            nets,
            value,
            layers,
        } => statement::Kind::Widened(Box::new(Widened {
            nets: nets.clone(),
            nm: *value,
            layers: layers.clone().unwrap_or_default(),
            ..Default::default()
        })),
        StatementKind::Shield { net, by } => statement::Kind::Shielded(Box::new(Shielded {
            net: net.clone(),
            by: by.clone(),
            ..Default::default()
        })),
        StatementKind::AllowUnrelatedConductors { devices } => {
            statement::Kind::AllowUnrelatedConductors(Box::new(
                cell_rust_proto::ledare::AllowUnrelatedConductors {
                    members: devices.clone(),
                    why: why(),
                    ..Default::default()
                },
            ))
        }
        StatementKind::SingleCuts { nets } => statement::Kind::SingleCuts(Box::new(SingleCuts {
            nets: nets.clone(),
            why: Some(SINGLE_CUTS_WHY.to_string()),
            ..Default::default()
        })),
        StatementKind::Abut { .. }
        | StatementKind::PinsAt { .. }
        | StatementKind::LeftOf { .. }
        | StatementKind::LeftOfContacts { .. }
        | StatementKind::Above { .. }
        | StatementKind::LeastGap { .. }
        | StatementKind::ExactGap { .. }
        | StatementKind::MostGap { .. } => return None,
        // A row of cells' statements: the rows' declarations place a
        // meet and a line-up, and the expansion's own fields will carry the
        // pins passed through and the fill's exclusions
        // (proposals/done/stick_hierarchy.md, "Steps", step 4); until then
        // the expansion refuses each at its place (`expand_freeing`).
        StatementKind::Meet { .. }
        | StatementKind::LineUp { .. }
        | StatementKind::PassThrough { .. }
        | StatementKind::ExcludeFill { .. }
        | StatementKind::AlignAxes { .. }
        | StatementKind::AlignLines { .. }
        | StatementKind::LineAt(_) => return None,
    };
    Some(Statement {
        kind: Some(kind),
        ..Default::default()
    })
}

/// The rows that `clear(first, last)` keeps clear, as the rows'
/// declarations name them: every band of their frame from `first` to
/// `last`, top to bottom, its rows and rails, no track, as `cleared_rows`
/// takes every row from the first to the last.
fn cleared(variant: &Variant, first: variant::Id, last: variant::Id) -> Vec<String> {
    let Some(frame) = variant.thing(first).frame else {
        return Vec::new();
    };
    let bands = crate::gaps::bands(variant, variant.frames[frame]);
    let at = |id| bands.iter().position(|&b| b == id);
    let (Some(a), Some(b)) = (at(first), at(last)) else {
        return Vec::new();
    };
    bands[a.min(b)..=a.max(b)]
        .iter()
        .map(|&band| variant.thing(band).label.clone().unwrap_or_default())
        .collect()
}
