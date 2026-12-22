// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What G13's check finds of the finished cell (`g13_findings`): its lines,
//! its cuts' enclosures, its gates' end caps and its spaces that have room for
//! the relaxed figure and stay short of it, each with what explains it.

use cell_rust_proto::ledare::{G13Line, RelaxedExplanation, RelaxedKind, Shape};
use relaxed_fill::Reading;
use relaxed_room::{Explained, Kept, Room};

use super::given::Given;
use super::passes::{Capped, Padded, Widths};
use super::{drawn_of, in_order, kept, obstacles_scoped, shape_message};
use crate::{Finishing, Stop};

/// Converts a finishing pass's typed [`Explained`] into the wire proto enum and
/// reason string.
fn wire_explanation(explained: Explained) -> (RelaxedExplanation, String) {
    match explained {
        Explained::Unexplained => (
            RelaxedExplanation::RELAXED_EXPLANATION_UNEXPLAINED,
            String::new(),
        ),
        Explained::Stated(why) => (RelaxedExplanation::RELAXED_EXPLANATION_STATED, why),
        Explained::Outcome(why) => (RelaxedExplanation::RELAXED_EXPLANATION_OUTCOME, why),
    }
}

/// A finding of `kind` as the cell records it: the shape, its relaxed figure
/// and the one drawn, in nm, and what explains it.
fn finding(
    kind: RelaxedKind,
    line: Shape,
    target: i64,
    drawn: i64,
    explained: Explained,
) -> G13Line {
    let (explanation, why) = wire_explanation(explained);
    G13Line {
        line: buffa::MessageField::some(line),
        target_width_nm: target,
        drawn_width_nm: drawn,
        explanation: explanation.into(),
        why,
        kind: kind.into(),
        ..Default::default()
    }
}

impl Finishing<'_, '_> {
    /// What G13's check finds of the finished cell: the lines, the
    /// enclosures, the end caps, then the spaces. `enclosures` takes in the
    /// foreign cuts that the strips drawn after its pass reach; `placed` is
    /// the metal of what the cell places, by drawing.
    pub(super) fn g13_findings(
        &self,
        given: &Given,
        widths: &Widths,
        enclosures: &mut Padded,
        placed: &relaxed_fill::Drawn,
        capped: &Capped,
    ) -> Result<Vec<G13Line>, Stop> {
        let finished = self.flat()?;
        let room = self.room_of(&given.shared, given.reserved_box, &finished)?;
        let finished: Vec<Kept> = in_order(&finished).iter().map(kept).collect();
        let mut found = self.width_findings(given, widths, &room, &finished)?;
        found.extend(self.enclosure_findings(given, enclosures, &room, placed)?);
        found.extend(self.end_cap_findings(given, capped, &room, &finished)?);
        found.extend(self.space_findings(&room)?);
        Ok(found)
    }

    /// A width that a check gives, in the 64 bits of a record.
    fn recorded_width(&self, width: i128) -> Result<i64, Stop> {
        i64::try_from(width)
            .map_err(|_| self.raised("OverflowError", "a width past the 64 bits of a record"))
    }

    /// The least-width lines that have room for the whole relaxed width.
    fn width_findings(
        &self,
        given: &Given,
        widths: &Widths,
        room: &Room,
        finished: &[Kept],
    ) -> Result<Vec<G13Line>, Stop> {
        let tech = &self.inputs.tech;
        let mut near = relaxed_room::Near::new();
        for s in finished {
            near.add(s.clone());
        }
        let lines: Vec<relaxed_widths::Drawn> = given.lines.iter().map(drawn_of).collect();
        let widened: Vec<(joined::Shape, i64, bool)> = widths
            .widened
            .iter()
            .map(|(line, nm, partial)| (drawn_of(line).shape, *nm, *partial))
            .collect();
        let answers: Vec<(relaxed_widths::Drawn, String)> = widths
            .outcomes
            .iter()
            .map(|(line, why)| (drawn_of(line), why.clone()))
            .collect();
        let found = relaxed_widths::room_findings(
            tech,
            tech,
            room,
            &lines,
            &widened,
            &answers,
            &near,
            &given.stated.no_widening,
        )
        .map_err(|f| self.room_failed(f))?;
        Ok(found
            .into_iter()
            .map(|f| {
                let line = &given.lines[f.line];
                finding(
                    RelaxedKind::RELAXED_WIDTH,
                    shape_message(&line.layer, &line.net, &line.rect, &line.scope),
                    f.target,
                    f.drawn,
                    f.explained,
                )
            })
            .collect())
    }

    /// The cuts whose enclosures have room for the relaxed one.
    fn enclosure_findings(
        &self,
        given: &Given,
        enclosures: &mut Padded,
        room: &Room,
        placed: &relaxed_fill::Drawn,
    ) -> Result<Vec<G13Line>, Stop> {
        let tech = &self.inputs.tech;
        let judged = &mut enclosures.judged;
        let outcomes: Vec<(Kept, String, String)> = enclosures
            .outcomes
            .iter()
            .map(|o| {
                (
                    judged.cuts[o.cut].shape.clone(),
                    o.line.shape.layer.clone(),
                    o.why.clone(),
                )
            })
            .collect();
        // Discover any foreign cuts newly overlapped by strips added after Pass 1
        // (e.g., end pads or end caps) so `enclosure_findings` checks every cut
        // overlapped by the finished own metal.
        judged.reach(tech, &self.own_shapes());
        let finished = obstacles_scoped(
            &self.flattened(true)?.shapes,
            self.drawing.cell.shapes.len(),
        );
        let mut landings = relaxed_pads::Landings {
            reading: Reading::Enclosures,
            drawn: placed,
            directed: false,
        };
        relaxed_pads::enclosure_findings::<std::convert::Infallible>(
            tech,
            tech,
            room,
            &judged.cuts,
            &finished,
            &outcomes,
            &given.stated.least_enclosures,
            &mut landings,
        )
        .map_err(|unread| match unread {
            relaxed_pads::Unread::Stop(stop) => self.pads_failed(stop),
            relaxed_pads::Unread::NoFigure => self.raised("AssertionError", ""),
        })?
        .into_iter()
        .map(|f| {
            Ok(finding(
                RelaxedKind::RELAXED_ENCLOSURE,
                shape_message(&f.line.layer, &f.line.net, &f.line.rect, ""),
                f.target,
                self.recorded_width(f.drawn)?,
                f.explained,
            ))
        })
        .collect()
    }

    /// The gates' free ends that have room for the relaxed end cap.
    fn end_cap_findings(
        &self,
        given: &Given,
        capped: &Capped,
        room: &Room,
        finished: &[Kept],
    ) -> Result<Vec<G13Line>, Stop> {
        let tech = &self.inputs.tech;
        let outcomes: Vec<(Kept, String, String)> = capped
            .caps
            .iter()
            .map(|c| {
                (
                    capped.kept[c.gate].clone(),
                    c.end.to_string(),
                    c.why.clone(),
                )
            })
            .collect();
        relaxed_caps::end_cap_findings(
            tech,
            tech,
            room,
            &capped.kept,
            finished,
            &outcomes,
            &given.stated.least_end_caps,
        )
        .map_err(|f| self.room_failed(f))?
        .into_iter()
        .map(|f| {
            let (_, gate) = &capped.gates[f.shape];
            Ok(finding(
                RelaxedKind::RELAXED_END_CAP,
                shape_message(&gate.layer, &gate.net, &gate.rect, &gate.scope),
                f.target,
                self.recorded_width(f.drawn)?,
                f.explained,
            ))
        })
        .collect()
    }

    /// The pairs of different nets' metal nearer than the relaxed space.
    fn space_findings(&self, room: &Room) -> Result<Vec<G13Line>, Stop> {
        let by_instance = self.flat_by_instance()?;
        let placed: Vec<relaxed_caps::Placed> = by_instance
            .iter()
            .enumerate()
            .map(|(k, (path, shape))| relaxed_caps::Placed {
                path: path.clone(),
                shape: kept(shape),
                source: shape.source,
                object: k,
            })
            .collect();
        relaxed_caps::space_findings(&self.inputs.tech, room, &placed)
            .map_err(|f| self.room_failed(f))?
            .into_iter()
            .map(|f| {
                let (_, shape) = &by_instance[f.shape];
                Ok(finding(
                    RelaxedKind::RELAXED_SPACE,
                    shape_message(&shape.layer, &shape.net, &shape.rect, &shape.scope),
                    f.target,
                    self.recorded_width(f.drawn)?,
                    f.explained,
                ))
            })
            .collect()
    }
}
