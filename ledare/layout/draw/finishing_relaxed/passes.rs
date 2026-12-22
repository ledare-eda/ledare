// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's passes, each drawing its strips into the cell: the lines widened
//! (`widen_lines`), the cuts padded (`pad_cuts`), once for the relaxed
//! enclosures and once for the end pads (`Padding`), and the gates' end caps
//! lengthened (`lengthen_end_caps`). Each reads the drawing where it starts, as
//! those before it left it.

use std::collections::{HashMap, HashSet};

use cell_rust_proto::ledare::shape::Source;
use cell_rust_proto::ledare::{EndPadOutcome, EndPadStatus, G13Outcome};
use draw_inputs::Failure;
use geometry::Rect;
use physical_interface_rust_proto::ledare::{ContributionKind, FinishingKind};
use relaxed_fill::Reading;
use relaxed_pads::{EndPad, Scoped};
use relaxed_room::Kept;
use statements::Relaxation;

use super::foreign_cuts::{ForeignCutIndex, Recorded};
use super::given::Given;
use super::strips::Strip;
use super::{
    drawn_of, in_order, in_order_indexed, kept, obstacles_scoped, rect_message, scoped,
    shape_message,
};
use crate::cells::{self, Flat};
use crate::{Finishing, Stop, intents};

/// The old relaxed_rules.py's words that the pass rounds and records carry.
const STATED_PADS: &str = "no_end_pads";
const STATED_ENCLOSURES: &str = "least_enclosures";

/// What the width pass did: each line that it widened, by how much, and
/// whether by less than the whole figure; and why each other wasn't widened
/// by the whole of it.
#[derive(Default)]
pub(super) struct Widths {
    pub(super) widened: Vec<(Flat, i64, bool)>,
    pub(super) outcomes: Vec<(Flat, String)>,
}

/// One of the two passes that pad cuts: the landings that it reads, each
/// another drawing's where that drawing's metal stands at the line's far
/// station, if `directed`, or else meets the cut; what its rounds read of the
/// statements, the nets' images and the matched groups; and the reasons that
/// its pads and its fills are recorded with.
pub(super) struct Padding<'a> {
    reading: Reading,
    directed: bool,
    options: relaxed_pads::Options<'a>,
    pad: &'static str,
    fill: &'static str,
}

impl<'a> Padding<'a> {
    /// The relaxed enclosures.
    pub(super) fn enclosures(given: &'a Given) -> Padding<'a> {
        Padding {
            reading: Reading::Enclosures,
            directed: false,
            options: relaxed_pads::Options {
                images: &given.pad_images,
                matched_groups: &given.matched_groups,
                no_end_pads: &given.stated.least_enclosures,
                no_notch_fill: &given.stated.no_notch_fill,
                stated_why: STATED_ENCLOSURES,
                keep_pins: true,
                match_pads: true,
                cut_vias: None,
            },
            pad: "relaxed_enclosure",
            fill: "enclosure_notch_fill",
        }
    }

    /// The end pads at the ends of narrow lines.
    pub(super) fn end_pads(given: &'a Given) -> Padding<'a> {
        Padding {
            reading: Reading::EndPads,
            directed: true,
            options: relaxed_pads::Options {
                images: &given.pad_images,
                matched_groups: &given.matched_groups,
                no_end_pads: &given.stated.no_end_pads,
                no_notch_fill: &given.stated.no_notch_fill,
                stated_why: STATED_PADS,
                keep_pins: false,
                match_pads: false,
                cut_vias: Some(&given.cut_vias),
            },
            pad: "end_pad",
            fill: "end_pad_notch_fill",
        }
    }
}

/// What a pass that pads cuts judges: its cuts, the cell's own first, then
/// each other drawing's that the cell's own metal reaches, as found; the
/// index that finds them; and the shapes that the pass finds drawn, the
/// first `own` of them the cell's.
pub(super) struct Judged {
    pub(super) cuts: Vec<Scoped>,
    foreign: ForeignCutIndex,
    shapes: Vec<Flat>,
    own: usize,
}

impl Judged {
    /// Adds the other drawings' cuts that `own_shapes`, the cell's own,
    /// reach and that no shape reached before.
    pub(super) fn reach(&mut self, tech: &tech::Tech, own_shapes: &[Flat]) {
        let found = self.foreign.discover_all(tech, own_shapes);
        self.cuts.extend(found.iter().map(|c| scoped(c, false)));
    }
}

/// A pass that padded cuts: what it judged, with the cuts that its own
/// strips reached, and the outcome of each end.
pub(super) struct Padded {
    pub(super) judged: Judged,
    pub(super) outcomes: Vec<EndPad>,
}

/// The gates whose end caps the pass judged, each with its index among the
/// cell's shapes, the same as the room reads them, and each end's outcome.
pub(super) struct Capped {
    pub(super) gates: Vec<(u32, Flat)>,
    pub(super) kept: Vec<Kept>,
    pub(super) caps: Vec<relaxed_caps::EndCap>,
}

/// Maps one end-pad pass outcome (`drawn`, `pass_why`) plus lazy statement
/// reason lookups into the wire `(EndPadStatus, why)` pair.
///
/// When `pass_why == relaxed_pads::STATED_FILL` but no `no_notch_fill`
/// statement directly covers this cut/line (e.g., an unscoped partner held
/// padless by another pad's statement in a shared notch-fill cluster or
/// mirror pair), emits `END_PAD_BLOCKED` with
/// `relaxed_pads::PARTNER_FILL_STATED` so the partner carries an explicit
/// blocker rather than a statement status with an empty `why`.
fn wire_end_pad_status(
    drawn: bool,
    pass_why: &str,
    pad_why: impl FnOnce() -> String,
    fill_why: impl FnOnce() -> String,
) -> (EndPadStatus, String) {
    if drawn {
        (EndPadStatus::END_PAD_DRAWN, String::new())
    } else if pass_why == relaxed_fill::COVERED {
        (EndPadStatus::END_PAD_ALREADY_COVERED, String::new())
    } else if pass_why == STATED_PADS {
        (EndPadStatus::END_PAD_STATED_NO_END_PADS, pad_why())
    } else if pass_why == relaxed_pads::STATED_FILL {
        let why = fill_why();
        if why.is_empty() {
            (
                EndPadStatus::END_PAD_BLOCKED,
                relaxed_pads::PARTNER_FILL_STATED.to_string(),
            )
        } else {
            (EndPadStatus::END_PAD_STATED_NO_NOTCH_FILL, why)
        }
    } else if !pass_why.is_empty() {
        (EndPadStatus::END_PAD_BLOCKED, pass_why.to_string())
    } else {
        (EndPadStatus::END_PAD_STATUS_UNSPECIFIED, String::new())
    }
}

/// The scope of the drawing that drew `line`, for a strip on `net` drawn
/// for it: none where the strip is on another net, its mirror image's.
fn scope_on<'a>(line: &'a Scoped, net: &str) -> &'a str {
    if line.shape.net == net {
        &line.scope
    } else {
        ""
    }
}

impl Finishing<'_, '_> {
    /// The width pass, on the cell's own lines among its shapes and its
    /// children's, in the canonical order; its room the cell's own box.
    /// Its outcomes are recorded in the cell (`g13_outcomes`), none where
    /// the PDK gives no figure.
    pub(super) fn widen_lines(&mut self, given: &Given) -> Result<Widths, Stop> {
        let mut widths = Widths::default();
        if self.rules().relaxed_line_width_percent.is_some() {
            let obstacles = in_order(&self.flat()?);
            let originals = in_order_indexed(&given.own);
            let room = self.room_of(&given.shared, given.bbox, &obstacles)?;
            let drawn: Vec<relaxed_widths::Drawn> =
                originals.iter().map(|(_, s)| drawn_of(s)).collect();
            let obstacles_kept: Vec<Kept> = obstacles.iter().map(kept).collect();
            let found = relaxed_widths::widen_lines(
                &self.inputs.tech,
                &room,
                &drawn,
                &obstacles_kept,
                &given.images,
                &given.matched_nets,
                &given.stated.no_widening,
            )
            .map_err(|f| self.room_failed(f))?;
            for w in found.widened {
                let (index, line) = &originals[w.line];
                self.draw_widening(*index, line, &w.strips)?;
                widths.widened.push((line.clone(), w.nm, w.partial));
            }
            for (number, why) in found.outcomes {
                widths.outcomes.push((originals[number].1.clone(), why));
            }
        }
        self.drawing.cell.g13_outcomes = widths
            .outcomes
            .iter()
            .map(|(line, reason)| G13Outcome {
                line: buffa::MessageField::some(shape_message(
                    &line.layer,
                    &line.net,
                    &line.rect,
                    "",
                )),
                reason: reason.clone(),
                ..Default::default()
            })
            .collect();
        Ok(widths)
    }

    /// `strips` drawn beside `line`, the shape at `index` of the cell, which
    /// they widen: each of the line's source, and recorded in the drawing's
    /// provenance as the line's owner's.
    fn draw_widening(&mut self, index: u32, line: &Flat, strips: &[Rect]) -> Result<(), Stop> {
        let (owner_id, origin_contrib_id) =
            self.finishing_origin(Some(index), &line.scope, &line.net, "relaxed_line_width");
        for strip in strips {
            let shape_index = u32::try_from(self.drawing.cell.shapes.len())
                .map_err(|_| Stop::Failed(Failure::Unread("shapes past u32".to_string())))?;
            self.drawing
                .cell
                .shapes
                .push(cell_rust_proto::ledare::Shape {
                    layer: line.layer.clone(),
                    net: line.net.clone(),
                    rect: rect_message(strip),
                    source: buffa::EnumValue::from(line.source),
                    relaxed_strip: true,
                    ..Default::default()
                });
            self.relaxed_origins
                .entry((line.layer.clone(), *strip, line.net.clone()))
                .or_default()
                .push(line.rect);
            self.drawing.provenance.record_finishing_shape(
                shape_index,
                FinishingKind::FINISHING_RELAXED_STRIP,
                ContributionKind::CONTRIBUTION_RELAXED_STRIP,
                &line.layer,
                &line.net,
                strip,
                &owner_id,
                "relaxed_line_width",
                Some(index),
                origin_contrib_id.as_deref(),
            );
        }
        Ok(())
    }

    /// The cell's own cuts that G13 pads, those that Ledare drew, in the
    /// order first recorded, a cut recorded again in its place, as a dict of
    /// the Python's holds them.
    pub(super) fn own_cuts(&self) -> Recorded {
        let tech = &self.inputs.tech;
        let generated = Source::GENERATED as i32;
        let mut own_cuts = Recorded::default();
        for cut in &self.own_shapes() {
            if cut.source == generated && cut.scope.is_empty() && tech.is_cut(&cut.layer) {
                own_cuts.put(cut);
            }
        }
        own_cuts
    }

    /// What a pass of `reading` judges of the cell as it now stands:
    /// `own_cuts`, and each other drawing's cut that the cell's own unscoped
    /// conductor shapes land on, or, of the end pads, whose end-pad
    /// conductor (poly or metal) has such a shape within the reading's reach
    /// (pass_through copies carry their child's scope), the strips of the
    /// passes before included.
    pub(super) fn judged(&self, reading: Reading, own_cuts: &Recorded) -> Result<Judged, Stop> {
        let tech = &self.inputs.tech;
        let shapes = self.flattened(true)?.shapes;
        let own = self.drawing.cell.shapes.len();
        let foreign = ForeignCutIndex::build(tech, reading, &shapes[own..], own_cuts)
            .map_err(|f| self.room_failed(f))?;
        let mut judged = Judged {
            cuts: own_cuts.cuts.iter().map(|c| scoped(c, true)).collect(),
            foreign,
            shapes,
            own,
        };
        judged.reach(tech, &self.own_shapes());
        Ok(judged)
    }

    /// Each shape of the cell and of what it places, where it stands, with
    /// the path of the drawing that drew it (`cells::flat_by_instance`).
    pub(super) fn flat_by_instance(&self) -> Result<Vec<(String, Flat)>, Stop> {
        let blocks = cells::blocks_of(&self.inputs.package);
        cells::flat_by_instance(&self.drawing.cell, &self.placed, self.module, &blocks)
            .map_err(|u| self.unwalked(u))
    }

    /// The metal of what the cell places, by drawing.
    pub(super) fn placed_metal(&self) -> Result<relaxed_fill::Drawn, Stop> {
        let tech = &self.inputs.tech;
        let mut drawn = relaxed_fill::Drawn::new();
        for (path, shape) in &self.flat_by_instance()? {
            if !tech.is_cut(&shape.layer) && !path.is_empty() {
                drawn.push(&shape.layer, &shape.net, path.clone(), shape.rect);
            }
        }
        Ok(drawn)
    }

    /// The pass `padding` over what it judges, its pads and fills drawn: its
    /// room of the shapes as flattened, its obstacles in the canonical
    /// order. A foreign cut that a pad or a fill newly reaches is judged
    /// too, and `Landings::read` keeps only the ends that the cell's own
    /// metal draws (`draws_end`). `placed` is the metal of what the cell
    /// places; `filled` holds the fills that the passes have drawn, each
    /// drawn once.
    pub(super) fn pad_cuts(
        &mut self,
        given: &Given,
        padding: &Padding<'_>,
        mut judged: Judged,
        placed: &relaxed_fill::Drawn,
        filled: &mut HashSet<Kept>,
    ) -> Result<Padded, Stop> {
        let tech = &self.inputs.tech;
        let room = self.room_of(&given.shared, given.reserved_box, &judged.shapes)?;
        let mut landings = relaxed_pads::Landings {
            reading: padding.reading,
            drawn: placed,
            directed: padding.directed,
        };
        let obstacles = obstacles_scoped(&judged.shapes, judged.own);
        let foreign = &mut judged.foreign;
        let mut discover = |added: &Kept| {
            foreign
                .affected(&added.net, &added.layer, &added.rect)
                .into_iter()
                .map(|c| scoped(&c, false))
                .collect()
        };
        let outcomes = relaxed_pads::end_pads_discovering::<std::convert::Infallible>(
            tech,
            tech,
            &room,
            &mut judged.cuts,
            &obstacles,
            &padding.options,
            &mut landings,
            &mut discover,
        )
        .map_err(|s| self.pads_failed(s))?;
        // The cuts, those discovered during the rounds among them, and the
        // obstacles that the pass read, where a caller asks for them.
        if let Some(passes) = &mut self.pad_passes {
            passes.push(crate::PadPass {
                cuts: judged.cuts.iter().map(crate::PadShape::from).collect(),
                obstacles: obstacles.iter().map(crate::PadShape::from).collect(),
            });
        }
        let padded = Padded { judged, outcomes };
        self.draw_pads(padding, &padded, filled)?;
        Ok(padded)
    }

    /// The pads and the fills of `padded` drawn, a fill that several pads
    /// share once, for the pad that it touches (`fill_owner_outcome`).
    fn draw_pads(
        &mut self,
        padding: &Padding<'_>,
        padded: &Padded,
        filled: &mut HashSet<Kept>,
    ) -> Result<(), Stop> {
        let (cuts, outcomes) = (&padded.judged.cuts, &padded.outcomes);
        for (number, outcome) in outcomes.iter().enumerate() {
            let origin = self.outcome_origin_shape_index(outcome, cuts);
            if let Some(pad) = &outcome.pad {
                self.draw_strip(&Strip {
                    shape: &pad.shape,
                    finishing: FinishingKind::FINISHING_END_PAD,
                    contribution: ContributionKind::CONTRIBUTION_END_PAD,
                    reason: padding.pad,
                    origin,
                    scope: scope_on(&outcome.line, &pad.shape.net),
                })?;
            }
            for fill in &outcome.fills {
                if !filled.insert(fill.clone()) {
                    continue;
                }
                let owner = Self::fill_owner_outcome(number, outcomes, fill);
                self.draw_strip(&Strip {
                    shape: fill,
                    finishing: FinishingKind::FINISHING_NOTCH_FILL,
                    contribution: ContributionKind::CONTRIBUTION_NOTCH_FILL,
                    reason: padding.fill,
                    origin: owner.and_then(|o| self.outcome_origin_shape_index(o, cuts)),
                    scope: owner.map_or("", |o| scope_on(&o.line, &fill.net)),
                })?;
            }
        }
        Ok(())
    }

    /// The end pads' outcomes recorded in the cell (`end_pad_outcomes`),
    /// each with why it isn't drawn, a statement's reason where one keeps it
    /// off, and with the way that its line runs where that tells ends apart:
    /// in a part or a cell that places subcells, of another drawing's line,
    /// and of a cut with several ends on a layer.
    pub(super) fn record_end_pads(&mut self, given: &Given, padded: &Padded) {
        let directed = self.part().is_some() || self.placed.iter().any(|p| p.subcell());
        let cuts = &padded.judged.cuts;
        let stated_why = |cut: &Scoped, line: &Scoped, statements: &[Relaxation]| -> String {
            statements
                .iter()
                .find(|s| relaxed_pads::covers(s, line, Some(cut), Some(&given.cut_vias)))
                .map(|s| s.why.clone())
                .unwrap_or_default()
        };
        let mut ends: HashMap<(String, Rect, String), usize> = HashMap::new();
        for outcome in &padded.outcomes {
            let cut = &cuts[outcome.cut].shape;
            *ends
                .entry((
                    cut.layer.clone(),
                    cut.rect,
                    outcome.line.shape.layer.clone(),
                ))
                .or_default() += 1;
        }
        self.drawing.cell.end_pad_outcomes = padded
            .outcomes
            .iter()
            .map(|outcome| {
                let cut = &cuts[outcome.cut];
                let line = &outcome.line;
                let r = line.shape.rect;
                let along = if directed
                    || !line.scope.is_empty()
                    || ends[&(
                        cut.shape.layer.clone(),
                        cut.shape.rect,
                        line.shape.layer.clone(),
                    )] > 1
                {
                    if r.height() > r.width() { "y" } else { "x" }
                } else {
                    ""
                };
                let (status, why) = wire_end_pad_status(
                    outcome.pad.is_some(),
                    &outcome.why,
                    || stated_why(cut, line, &given.stated.no_end_pads),
                    || stated_why(cut, line, &given.stated.no_notch_fill),
                );
                EndPadOutcome {
                    cut: buffa::MessageField::some(shape_message(
                        &cut.shape.layer,
                        &cut.shape.net,
                        &cut.shape.rect,
                        "",
                    )),
                    metal: line.shape.layer.clone(),
                    status: status.into(),
                    why,
                    along: along.to_string(),
                    ..Default::default()
                }
            })
            .collect();
    }

    /// The gates' end caps, a matched group's alike, drawn.
    pub(super) fn lengthen_end_caps(&mut self, given: &Given) -> Result<Capped, Stop> {
        let tech = &self.inputs.tech;
        let generated = Source::GENERATED as i32;
        let gates: Vec<(u32, Flat)> = self
            .own_shapes()
            .into_iter()
            .enumerate()
            .filter_map(|(i, s)| {
                (s.layer == "poly" && s.source == generated && !s.relaxed_strip)
                    .then(|| u32::try_from(i).ok().map(|idx| (idx, s)))
                    .flatten()
            })
            .collect();
        let matched = self.matched_channels()?;
        let current = self.flat()?;
        let room = self.room_of(&given.shared, given.reserved_box, &current)?;
        let current: Vec<Kept> = in_order(&current).iter().map(kept).collect();
        let gates_kept: Vec<Kept> = gates.iter().map(|(_, g)| kept(g)).collect();
        let caps = relaxed_caps::end_caps(
            tech,
            tech,
            &room,
            &gates_kept,
            &current,
            &given.pad_images,
            &matched,
            &given.stated.least_end_caps,
        )
        .map_err(|f| self.room_failed(f))?;
        for cap in &caps {
            if let Some(strip) = &cap.strip {
                let (index, gate) = &gates[cap.gate];
                self.draw_strip(&Strip {
                    shape: strip,
                    finishing: FinishingKind::FINISHING_RELAXED_STRIP,
                    contribution: ContributionKind::CONTRIBUTION_RELAXED_STRIP,
                    reason: "gate_end_cap",
                    origin: Some(*index),
                    scope: if strip.net == gate.net {
                        &gate.scope
                    } else {
                        ""
                    },
                })?;
            }
        }
        Ok(Capped {
            gates,
            kept: gates_kept,
            caps,
        })
    }

    /// Each matched group's channels, each once, as the fingers' records
    /// recognize them in the cell; no group without any.
    fn matched_channels(&self) -> Result<Vec<Vec<Rect>>, Stop> {
        let mosfets = self.mosfets();
        let own = self.own_shapes();
        let viewed = crate::checks::spacing_shapes(&own);
        let channels = fingers::channels(&viewed, &self.drawn_fingers()?, &mosfets);
        Ok(intents(self.module)
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(circuit_rust_proto::ledare::intent::Kind::Match(group)) => {
                    let mut found: Vec<Rect> = Vec::new();
                    for (device, channel) in &channels {
                        if group.members.contains(device) && !found.contains(channel) {
                            found.push(*channel);
                        }
                    }
                    Some(found)
                }
                _ => None,
            })
            .filter(|c| !c.is_empty())
            .collect())
    }
}

#[cfg(test)]
#[path = "passes_tests.rs"]
mod tests;
