// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! G13's finishing of the drawn cell (layout.py's `Layout._relax`), on a PDK
//! whose descriptor gives its figure, `finish`'s step `relax`: the cell's
//! least-width lines widened (`relaxed_widths`), the relaxed enclosures of
//! its cuts and its end pads at the ends of narrow lines (`relaxed_pads`),
//! each with the same-net fill that closes the notches that it would leave,
//! its gates' longer end caps (`relaxed_caps`), and what G13's check finds
//! of the finished cell, each recorded in the cell. The passes are step
//! 4's crates; this is the old relaxed_rules.py's and `_relax`'s glue, each room
//! made of the program's state as `Room` read the Python's.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use cell_rust_proto::ledare::{
    EndPadOutcome, EndPadStatus, G13Line, G13Outcome, RelaxedExplanation, RelaxedKind,
    shape::Source,
};
use draw_inputs::Failure;
use draw_rows::Object;
use geometry::{Intervals, Rect, Side};
use physical_interface_rust_proto::ledare::{ContributionKind, FinishingKind};
use relaxed_room::{Explained, KeepOff, Kept, Room};
use statements::{Relaxation, Relaxed, Stated};

use crate::cells::{self, Flat};
use crate::checks::{raised_in, rules_stop};
use crate::techniques_checks::metal;
use crate::{Finishing, Stop, devices, intents};

#[path = "finishing_relaxed/foreign_cuts.rs"]
mod foreign_cuts;
#[path = "finishing_relaxed/strips.rs"]
mod strips;

use foreign_cuts::{ForeignCutIndex, Recorded};

/// The old relaxed_rules.py's words that the pass rounds and records carry.
const STATED_PADS: &str = "no_end_pads";
const STATED_ENCLOSURES: &str = "least_enclosures";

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

/// Each net's mirror image, by net.
type Images = HashMap<String, String>;

#[cfg(test)]
thread_local! {
    /// The top plates that `capacitor_bases`' index gives a bottom plate,
    /// and the grown reaches that `plate_metal`'s gives a shape, on this
    /// thread, which the tests count to hold the room's making to the
    /// plates and reaches across each shape.
    pub(crate) static PLATES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static REACHES_READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts a reading of `counter` (`PLATES_READ`, `REACHES_READ`).
#[cfg(test)]
fn count(counter: &'static std::thread::LocalKey<std::cell::Cell<usize>>) {
    counter.with(|read| read.set(read.get() + 1));
}

/// The old relaxed_rules.py's `capacitor_spacing` of `shapes`: each shape of
/// a capacitor's bottom layer that overlaps a shape of its top plate's, by
/// its layer and rectangle, once, in the order first found, capacitor by
/// capacitor and shape by shape, with the largest of its capacitors'
/// spaces. Each capacitor's top plates are kept with their ends across x
/// (`geometry::Intervals`), which gives a bottom plate every top plate that
/// starts before its end and ends after its start, each then held to an
/// overlap exactly; and each key's place among those found is kept by key,
/// so that neither a plate nor a key is found by reading them all.
fn capacitor_bases(
    capacitors: &[pdk_rust_proto::ledare::CapacitorLayout],
    shapes: &[Flat],
) -> Vec<((String, Rect), i64)> {
    let mut bases: Vec<((String, Rect), i64)> = Vec::new();
    let mut places: BTreeMap<(&str, Rect), usize> = BTreeMap::new();
    for capacitor in capacitors {
        let plates: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == capacitor.plate)
            .map(|s| s.rect)
            .collect();
        let xs = Intervals::of(plates.iter().map(|p| (p.x0, p.x1)));
        for s in shapes {
            if s.layer != capacitor.bottom {
                continue;
            }
            let mut under = false;
            xs.within(s.rect.x0.into(), s.rect.x1.into(), |k| {
                #[cfg(test)]
                count(&PLATES_READ);
                under = under || s.rect.overlaps(&plates[k]);
            });
            if under {
                match places.entry((s.layer.as_str(), s.rect)) {
                    Entry::Occupied(place) => {
                        let held = &mut bases[*place.get()].1;
                        *held = (*held).max(capacitor.space_nm);
                    }
                    Entry::Vacant(place) => {
                        place.insert(bases.len());
                        bases.push(((s.layer.clone(), s.rect), capacitor.space_nm));
                    }
                }
            }
        }
    }
    bases
}

/// Why a plate's reach grown by its space fails, as `Rect` refuses it: an
/// edge past 64 bits, or an empty rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ungrown {
    Past64Bits,
    Empty(geometry::Empty),
}

/// The metal drawn near `plates` (`Room::plate_metal`): each of `shapes`, in
/// their order, once, that overlaps a reach of a plate of its layer grown
/// by the plate's space. Each plate's reaches are grown once each, plate by
/// plate in the order of its parts, the first that fails refusing, before
/// any shape is read; they are kept by layer with their ends across x
/// (`geometry::Intervals`), which gives a shape every grown reach of its
/// layer that starts before its end and ends after its start, each then
/// held to an overlap exactly, so that a shape reads neither every reach
/// nor every layer's name.
fn plate_metal(plates: &[relaxed_room::Plate], shapes: &[Flat]) -> Result<Vec<Kept>, Ungrown> {
    let mut grown: BTreeMap<&str, Vec<Rect>> = BTreeMap::new();
    for plate in plates {
        let mut seen: Vec<Rect> = Vec::new();
        for (_, reach) in &plate.parts {
            if seen.contains(reach) {
                continue;
            }
            seen.push(*reach);
            let window = reach
                .checked_grown(plate.space, plate.space)
                .ok_or(Ungrown::Past64Bits)?
                .map_err(Ungrown::Empty)?;
            grown.entry(plate.layer.as_str()).or_default().push(window);
        }
    }
    let layers: BTreeMap<&str, (Vec<Rect>, Intervals)> = grown
        .into_iter()
        .map(|(layer, windows)| {
            let xs = Intervals::of(windows.iter().map(|w| (w.x0, w.x1)));
            (layer, (windows, xs))
        })
        .collect();
    let mut found: Vec<Kept> = Vec::new();
    for s in shapes {
        let Some((windows, xs)) = layers.get(s.layer.as_str()) else {
            continue;
        };
        let mut near = false;
        xs.within(s.rect.x0.into(), s.rect.x1.into(), |k| {
            #[cfg(test)]
            count(&REACHES_READ);
            near = near || s.rect.overlaps(&windows[k]);
        });
        if near {
            found.push(kept(s));
        }
    }
    Ok(found)
}

/// A shape as the room keeps it.
fn kept(s: &Flat) -> Kept {
    Kept {
        layer: s.layer.clone(),
        rect: s.rect,
        net: s.net.clone(),
        relaxed_strip: s.relaxed_strip,
    }
}

/// A shape as the rounds read it: kept, with its scope, its source, and
/// whether the cell itself drew it (`own`).
fn scoped(s: &Flat, own: bool) -> relaxed_pads::Scoped {
    relaxed_pads::Scoped {
        shape: kept(s),
        scope: s.scope.clone(),
        source: s.source,
        own,
    }
}

/// `current` (from `self.flattened(true)`) in `in_order`'s canonical order,
/// tagged with whether each shape is the cell's own unscoped shape
/// (`idx < own_len && s.scope.is_empty()`).
fn obstacles_scoped(current: &[Flat], own_len: usize) -> Vec<relaxed_pads::Scoped> {
    let mut indexed: Vec<(usize, &Flat)> = current.iter().enumerate().collect();
    indexed.sort_by(|(_, a), (_, b)| {
        (
            &a.layer,
            a.rect.x0,
            a.rect.y0,
            a.rect.x1,
            a.rect.y1,
            &a.net,
            a.relaxed_strip,
            a.source,
        )
            .cmp(&(
                &b.layer,
                b.rect.x0,
                b.rect.y0,
                b.rect.x1,
                b.rect.y1,
                &b.net,
                b.relaxed_strip,
                b.source,
            ))
    });
    indexed
        .into_iter()
        .map(|(idx, s)| scoped(s, idx < own_len && s.scope.is_empty()))
        .collect()
}

/// A shape as the width pass reads it.
fn drawn_of(s: &Flat) -> relaxed_widths::Drawn {
    relaxed_widths::Drawn {
        shape: joined::Shape {
            layer: s.layer.clone(),
            rect: s.rect,
            net: s.net.clone(),
            relaxed_strip: s.relaxed_strip,
        },
        source: s.source,
        scope: s.scope.clone(),
    }
}

/// `shapes` in the old relaxed_rules.py's canonical order (`_in_order`): by layer,
/// rectangle and net, a drawn one before a relaxed strip, then by source;
/// a stable sort.
pub(crate) fn in_order(shapes: &[Flat]) -> Vec<Flat> {
    let mut sorted = shapes.to_vec();
    sorted.sort_by(|a, b| {
        (
            &a.layer,
            a.rect.x0,
            a.rect.y0,
            a.rect.x1,
            a.rect.y1,
            &a.net,
            a.relaxed_strip,
            a.source,
        )
            .cmp(&(
                &b.layer,
                b.rect.x0,
                b.rect.y0,
                b.rect.x1,
                b.rect.y1,
                &b.net,
                b.relaxed_strip,
                b.source,
            ))
    });
    sorted
}

/// Like [`in_order`], retaining each shape's original index in `shapes`
/// (its cell-0 `Geometry.shapes` index when called on `self.own_shapes()`).
fn in_order_indexed(shapes: &[Flat]) -> Vec<(u32, Flat)> {
    let mut indexed: Vec<(u32, Flat)> = shapes
        .iter()
        .enumerate()
        .filter_map(|(i, s)| u32::try_from(i).ok().map(|idx| (idx, s.clone())))
        .collect();
    indexed.sort_by(|(_, a), (_, b)| {
        (
            &a.layer,
            a.rect.x0,
            a.rect.y0,
            a.rect.x1,
            a.rect.y1,
            &a.net,
            a.relaxed_strip,
            a.source,
        )
            .cmp(&(
                &b.layer,
                b.rect.x0,
                b.rect.y0,
                b.rect.x1,
                b.rect.y1,
                &b.net,
                b.relaxed_strip,
                b.source,
            ))
    });
    indexed
}

/// A shape's message, of its layer, net and rectangle, as the records
/// write a line, a cut or a gate.
fn shape_message(
    layer: &str,
    net: &str,
    rect: &Rect,
    scope: &str,
) -> cell_rust_proto::ledare::Shape {
    cell_rust_proto::ledare::Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: rect_message(rect),
        scope: scope.to_string(),
        ..Default::default()
    }
}

pub(crate) fn rect_message(
    r: &Rect,
) -> buffa::MessageField<cell_rust_proto::ledare::Rect, buffa::Inline<cell_rust_proto::ledare::Rect>>
{
    buffa::MessageField::some(cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    })
}

/// The nets of `device` that a matched member's routing may take alone
/// (`_matched_nets`): a transistor's drain, gate and source, a resistor's
/// ends; none of another device.
pub(crate) fn matched_nets_of(device: &circuit_rust_proto::ledare::Device) -> Vec<String> {
    use circuit_rust_proto::ledare::device::Kind;
    // Every kind named, so that a new one is decided here.
    match &device.kind {
        Some(Kind::Mosfet(m)) => vec![m.d.clone(), m.g.clone(), m.s.clone()],
        Some(Kind::PdkResistor(r)) => vec![r.a.clone(), r.b.clone()],
        Some(
            Kind::PdkCapacitor(_)
            | Kind::PdkDiode(_)
            | Kind::IdealResistor(_)
            | Kind::IdealCapacitor(_)
            | Kind::IdealInductor(_)
            | Kind::VoltageSource(_)
            | Kind::CurrentSource(_)
            | Kind::Vcvs(_)
            | Kind::Vccs(_)
            | Kind::Switch(_),
        )
        | None => Vec::new(),
    }
}

/// What the rooms of a finishing share: the pins, the abutting sides with what may meet
/// them, the spacing statements' separations, the gates kept off, the
/// least rows and the `allow_min_space` statements.
struct Shared {
    pins: Vec<Kept>,
    abutting: Vec<Side>,
    allowed: Vec<(Side, Vec<Kept>)>,
    checked_abutment: Option<relaxed_room::CheckedAbutment>,
    separations: Vec<((String, String, String), i128)>,
    keep_off: Vec<KeepOff>,
    least: tech::LeastRows,
    spaces: Vec<Relaxation>,
    checked_sites: Vec<relaxed_room::CheckedSite>,
}

/// A rooms' failure of the layout `name` as the old relaxed_rules.py raised it: the
/// rules' (`rules_stop`), and an emptied rectangle the extension's
/// ValueError.
pub(crate) fn room_stop(name: &str, failure: relaxed_room::Failure) -> Stop {
    match failure {
        relaxed_room::Failure::Tech(error) => rules_stop(name, error),
        relaxed_room::Failure::Empty(empty) => Stop::RaisedAs("ValueError", empty.to_string()),
        relaxed_room::Failure::Past64Bits => raised_in(
            name,
            "OverflowError",
            "a coordinate past the 64 bits that a Rect or a Transform holds",
        ),
        relaxed_room::Failure::Edge(value) => raised_in(
            name,
            "OverflowError",
            &format!("{value}: an edge past the 64 bits that a Rect holds"),
        ),
        relaxed_room::Failure::TooLarge => raised_in(
            name,
            "OverflowError",
            "Python int too large to convert to C long",
        ),
    }
}

/// The rounds' stop of the layout `name` as the old relaxed_rules.py raised it: a
/// room's (`room_stop`), the rules' and an emptied rectangle's, the
/// extension's ValueError.
pub(crate) fn pads_stop(name: &str, stop: relaxed_pads::Stop<std::convert::Infallible>) -> Stop {
    use connectivity::Refusal;
    match stop {
        relaxed_pads::Stop::Room(failure) => room_stop(name, failure),
        relaxed_pads::Stop::Notches(refusal) => match refusal {
            Refusal::Rules(error) => rules_stop(name, error),
            Refusal::Grown => raised_in(
                name,
                "OverflowError",
                "a coordinate past the 64 bits that a Rect or a Transform holds",
            ),
            Refusal::Emptied(empty) => Stop::RaisedAs("ValueError", empty.to_string()),
            Refusal::Edge(value) => raised_in(
                name,
                "OverflowError",
                &format!("{value}: an edge past the 64 bits that a Rect holds"),
            ),
            Refusal::KLayout(words) => raised_in(name, "TypeError", &words),
            Refusal::Asked(never) => match never {},
        },
        relaxed_pads::Stop::Caller(never) => match never {},
    }
}

impl Finishing<'_, '_> {
    /// A rooms' failure as the old relaxed_rules.py raised it (`room_stop`).
    fn room_failed(&self, failure: relaxed_room::Failure) -> Stop {
        room_stop(&self.name, failure)
    }

    /// The rounds' stop as the old relaxed_rules.py raised it (`pads_stop`).
    fn pads_failed(&self, stop: relaxed_pads::Stop<std::convert::Infallible>) -> Stop {
        pads_stop(&self.name, stop)
    }

    /// The statements of `kind`, as the passes read them.
    fn relaxations(&self, kind: Relaxed) -> Vec<Relaxation> {
        self.stated()
            .filter_map(|s| match s {
                Stated::Relaxation(r) if r.kind == kind => Some(r.clone()),
                _ => None,
            })
            .collect()
    }

    /// Each net's mirror image, and those by which the finishing pairs pads
    /// and caps (`_finishing_images`): none where the symmetry is no
    /// symmetry, and the second none where the module states no symmetric
    /// or mirrored pairs.
    fn finishing_images(&self) -> Result<(Images, Images), Stop> {
        use circuit::symmetry;
        let package = &self.inputs.package;
        let modules = circuit::modules::Modules::of(package);
        let found = (|| {
            let images = symmetry::partial(&modules, &self.module.name)?;
            let stated = !symmetry::pairs(self.module)?.is_empty()
                || !symmetry::mirrored(self.module)?.is_empty();
            Ok::<_, symmetry::Failure>((images, stated))
        })();
        match found {
            Ok((images, stated)) => {
                let images: HashMap<String, String> = images.into_iter().collect();
                let pads = if stated {
                    images.clone()
                } else {
                    HashMap::new()
                };
                Ok((images, pads))
            }
            Err(symmetry::Failure::Symmetry(_)) => Ok((HashMap::new(), HashMap::new())),
            Err(other) => Err(self.raised("KeyError", &format!("{other:?}"))),
        }
    }

    /// The gates that G13 adds no metal over (`_kept_off_gates`): each
    /// member's of a statement of the same metal, of any net, by the gates
    /// recognised in the cell's own drawings or, of members named by their
    /// paths, the placed blocks' records; each of a matched group that asks
    /// for no unrelated conductors, of other nets than its own, but of a
    /// group that the layout's own waiver names whole.
    pub(crate) fn kept_off_gates(&self) -> Result<Vec<KeepOff>, Stop> {
        let drawings = self.drawings()?;
        let views: Vec<Vec<techniques::stated_metal::Metal<'_>>> = drawings
            .iter()
            .map(|d| d.iter().map(metal).collect())
            .collect();
        let mosfets = self.mosfets();
        let record = self.drawn_fingers()?;
        let groups = self.placed_groups()?;
        let gates = self.placed_gates()?;
        let mut found = Vec::new();
        for s in self.stated() {
            let Stated::SameMetal(statement) = s else {
                continue;
            };
            if statement.members.iter().any(|m| statements::by_path(m)) {
                for member in &statement.members {
                    let gates = gates
                        .iter()
                        .find(|(m, _)| m == member)
                        .map(|(_, (rects, _))| rects.clone())
                        .unwrap_or_default();
                    for rect in gates {
                        found.push(KeepOff {
                            rect,
                            nets: Vec::new(),
                        });
                    }
                }
                continue;
            }
            let stated = techniques::matched_gates::Stated {
                members: statement.members.clone(),
                coverage: match statement.coverage {
                    statements::Coverage::Nothing => "none".to_string(),
                    statements::Coverage::Equal => "equal".to_string(),
                },
            };
            let mut checked = || -> Result<(), Stop> { Ok(()) };
            let places = techniques::matched_gates::drawn_gates(
                &views,
                &stated,
                &record,
                &mosfets,
                &mut checked,
            )
            .map_err(|r| self.techniques_refused(r))?;
            for (_, at) in places {
                for (d, i) in at {
                    found.push(KeepOff {
                        rect: drawings[d][i].rect,
                        nets: Vec::new(),
                    });
                }
            }
        }
        let waived: Vec<BTreeSet<String>> = self
            .stated()
            .filter_map(|s| match s {
                Stated::AllowUnrelatedConductors(a) => Some(a.members.iter().cloned().collect()),
                _ => None,
            })
            .collect();
        // The block's own transistors' gates of a group that asks for no
        // unrelated conductors (`_unrelated_metal_gates`).
        let unrelated =
            circuit_rust_proto::ledare::match_group::Geometry::NO_UNRELATED_CONDUCTORS as i32;
        let mut members: Vec<(String, circuit_rust_proto::ledare::Mosfet)> = Vec::new();
        for intent in intents(self.module) {
            let Some(circuit_rust_proto::ledare::intent::Kind::Match(group)) = &intent.kind else {
                continue;
            };
            let set: BTreeSet<String> = group.members.iter().cloned().collect();
            if !group.geometry.iter().any(|g| g.to_i32() == unrelated) || waived.contains(&set) {
                continue;
            }
            for member in &group.members {
                if let Some((_, m)) = mosfets.iter().rev().find(|(n, _)| n == member) {
                    match members.iter_mut().find(|(n, _)| n == member) {
                        Some(held) => held.1 = m.clone(),
                        None => members.push((member.clone(), m.clone())),
                    }
                }
            }
        }
        if !members.is_empty() {
            for shapes in &drawings {
                let viewed: Vec<spacing::Shape<'_>> = crate::checks::spacing_shapes(shapes);
                for (device, channel) in fingers::channels(&viewed, &record, &mosfets) {
                    if let Some((_, m)) = members.iter().find(|(n, _)| *n == device) {
                        let mut nets: Vec<String> =
                            [&m.d, &m.g, &m.s, &m.b].into_iter().cloned().collect();
                        nets.sort();
                        nets.dedup();
                        found.push(KeepOff {
                            rect: channel,
                            nets,
                        });
                    }
                }
            }
        }
        // Each placed block's group's members, of a group that asks for no
        // unrelated conductors that no waiver names whole.
        for group in &groups {
            let set: BTreeSet<String> = group.members.iter().cloned().collect();
            if !group.no_unrelated_conductors || waived.contains(&set) {
                continue;
            }
            for member in &group.held {
                for channel in &member.channels {
                    let mut nets = member.nets.clone();
                    nets.sort();
                    nets.dedup();
                    found.push(KeepOff {
                        rect: cell_tree::rect(Some(channel)),
                        nets,
                    });
                }
            }
        }
        Ok(found)
    }

    /// A room of `shapes`, of what the rooms share, its capacitors' bottom
    /// plates' larger spaces and its MIM plates as their decks grow them
    /// (`Room`, `capacitor_spacing`, `grown_plates`).
    fn room_of(&self, shared: &Shared, box_: Rect, shapes: &[Flat]) -> Result<Room, Stop> {
        let tech = &self.inputs.tech;
        let rules = self.rules();
        let bases = capacitor_bases(&rules.capacitors, shapes);
        // grown_plates: the plates, and the metal within their space of a
        // reach.
        let viewed = crate::checks::spacing_shapes(shapes);
        let plates: Vec<relaxed_room::Plate> = spacing::deck_plates(tech, &viewed)
            .into_iter()
            .map(|p| relaxed_room::Plate {
                layer: p.layer.to_string(),
                space: p.space,
                parts: p
                    .parts
                    .iter()
                    .map(|(_, part, reach)| (*part, *reach))
                    .collect(),
            })
            .collect();
        let plate_metal = plate_metal(&plates, shapes).map_err(|ungrown| match ungrown {
            Ungrown::Past64Bits => self.raised(
                "OverflowError",
                "a coordinate past the 64 bits that a Rect or a Transform holds",
            ),
            Ungrown::Empty(empty) => Stop::RaisedAs("ValueError", empty.to_string()),
        })?;
        // The separations, each to 64 bits, as the old binding `RelaxedRoom` read them.
        let mut separations = Vec::with_capacity(shared.separations.len());
        for (key, nm) in &shared.separations {
            let held = i64::try_from(*nm).map_err(|_| {
                self.raised(
                    "OverflowError",
                    &format!("a separation is {nm}, past the 64 bits of a length in nm"),
                )
            })?;
            separations.push((key.clone(), held));
        }
        let wide_layers: HashSet<&str> = rules
            .layers
            .iter()
            .filter(|l| {
                tech.wide_stubs(&l.name)
                    .is_ok_and(|w| w != tech::WideStubs::Region)
            })
            .map(|l| l.name.as_str())
            .collect();
        let wide_metal: Vec<Kept> = if wide_layers.is_empty() {
            Vec::new()
        } else {
            shapes
                .iter()
                .filter(|s| wide_layers.contains(s.layer.as_str()))
                .map(kept)
                .collect()
        };
        Ok(Room {
            bbox: box_,
            least: shared.least,
            pins: shared.pins.clone(),
            abutting: shared.abutting.clone(),
            allowed: shared.allowed.clone(),
            checked_abutment: shared.checked_abutment.clone(),
            separations,
            keep_off: shared.keep_off.clone(),
            capacitor_bases: relaxed_room::Bases::new(bases),
            allow_min_space: shared.spaces.clone(),
            deck_plates: plates.into(),
            plate_metal: plate_metal.into(),
            wide_metal: wide_metal.into(),
            checked_sites: shared.checked_sites.clone(),
        })
    }

    /// G13's finishing of the cell (`Layout._relax`).
    pub(crate) fn relax(&mut self) -> Result<Vec<String>, Stop> {
        let tech = &self.inputs.tech;
        let (images, pad_images) = self.finishing_images()?;
        // A matched member's nets that no other member uses: its private
        // ones, which the widths pair; and each group's, by member.
        let matched = circuit::intents::matched_members(self.module);
        let mut uses: HashMap<String, usize> = HashMap::new();
        for device in devices(self.module) {
            if matched.contains(device.name.as_str()) {
                for net in matched_nets_of(device) {
                    *uses.entry(net).or_default() += 1;
                }
            }
        }
        let matched_nets: HashSet<String> = uses
            .iter()
            .filter(|(_, n)| **n == 1)
            .map(|(net, _)| net.clone())
            .collect();
        let by_name: HashMap<&str, &circuit_rust_proto::ledare::Device> = devices(self.module)
            .iter()
            .map(|d| (d.name.as_str(), d))
            .collect();
        let matched_groups: Vec<Vec<HashSet<String>>> = intents(self.module)
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(circuit_rust_proto::ledare::intent::Kind::Match(group)) => Some(
                    group
                        .members
                        .iter()
                        .filter_map(|m| by_name.get(m.as_str()))
                        .map(|d| {
                            matched_nets_of(d)
                                .into_iter()
                                .filter(|n| matched_nets.contains(n))
                                .collect()
                        })
                        .collect(),
                ),
                _ => None,
            })
            .collect();
        // The shapes that may reach each side (finishing_techniques.rs's `edge_shapes`).
        let allowed = self.edge_shapes()?;
        let allowed: Vec<(Side, Vec<Kept>)> = allowed
            .into_iter()
            .map(|(side, shapes)| {
                (
                    side,
                    shapes
                        .into_iter()
                        .map(|(layer, rect, net)| Kept {
                            layer,
                            rect,
                            net,
                            relaxed_strip: false,
                        })
                        .collect(),
                )
            })
            .collect();
        // The spacing statements' separations.
        let metals: Vec<String> = tech
            .pdk()
            .layout
            .as_option()
            .map(|l| l.metals.iter().skip(1).cloned().collect())
            .unwrap_or_default();
        // Each exact, as Python's ints hold them, the largest of a key's
        // and none below 0; held to 64 bits where a room reads them.
        let mut separations: Vec<((String, String, String), i128)> = Vec::new();
        let mut separation_at: HashMap<(String, String, String), usize> = HashMap::new();
        for s in self.stated() {
            let Stated::Spaced(spaced) = s else { continue };
            for a in &spaced.a {
                for b in &spaced.b {
                    let (x, y) = if a <= b { (a, b) } else { (b, a) };
                    for layer in &metals {
                        let space = tech.space(layer, None).map_err(|e| self.rules_failed(e))?;
                        let nm = i128::from(spaced.times) * i128::from(space);
                        let key = (x.clone(), y.clone(), layer.clone());
                        match separation_at.get(&key) {
                            Some(&at) => separations[at].1 = separations[at].1.max(nm),
                            None => {
                                separation_at.insert(key.clone(), separations.len());
                                separations.push((key, nm.max(0)));
                            }
                        }
                    }
                }
            }
        }
        let keep_off = self.kept_off_gates()?;
        let widths = self.relaxations(Relaxed::NoWidening);
        let pads = self.relaxations(Relaxed::NoEndPads);
        let unfilled = self.relaxations(Relaxed::NoNotchFill);
        let spaces = self.relaxations(Relaxed::AllowMinSpace);
        let enclosed = self.relaxations(Relaxed::LeastEnclosures);
        let capped = self.relaxations(Relaxed::LeastEndCaps);
        // The routing's vias' cuts that statements name.
        let mut cut_vias: HashMap<(String, Rect), String> = HashMap::new();
        for named in &self.drawing.own.named_cuts {
            let Object::Lowered(bytes) = named else {
                continue;
            };
            let cut = build_decode::decode::<cell_rust_proto::ledare::NamedCut>(bytes)
                .map_err(|error| Failure::Unread(format!("a named cut: {error}")))?;
            if let Some(shape) = cut.cut.as_option() {
                cut_vias.insert(
                    (shape.layer.clone(), cell_tree::rect(shape.rect.as_option())),
                    cut.via.clone(),
                );
            }
        }
        let own = self.own_shapes();
        let viewed: Vec<joined::Shape> = own.iter().map(|s| drawn_of(s).shape).collect();
        let lines: Vec<Flat> = relaxed_widths::least_width_lines(tech, &viewed)
            .map_err(|f| self.room_failed(f))?
            .into_iter()
            .map(|i| own[i].clone())
            .collect();
        let bbox = self.bbox()?;
        let box_ = Rect::bounding(
            std::iter::once(bbox).chain(self.drawing.own.reserved_pads.iter().copied()),
        )
        .unwrap_or(bbox);
        let pins: Vec<Kept> = self
            .drawing
            .cell
            .pins
            .iter()
            .map(|p| Kept {
                layer: p.layer.clone(),
                rect: cell_tree::rect(p.rect.as_option()),
                net: p.net.clone(),
                relaxed_strip: false,
            })
            .collect();
        let mut abutting: Vec<Side> = Vec::new();
        for edge in &self.drawing.own.abutting {
            let side = match edge.name() {
                "top" => Side::Top,
                "bottom" => Side::Bottom,
                "left" => Side::Left,
                _ => Side::Right,
            };
            if !abutting.contains(&side) {
                abutting.push(side);
            }
        }
        let checked_abutment = self.checked_eligible_abutment()?;
        let mut checked_sites: Vec<relaxed_room::CheckedSite> = Vec::new();
        if let Some(view) = crate::checks::RowsView::of(self)?
            && let Some(rows) = view.placed.rows.as_option()
        {
            for row in &rows.rows {
                for contact in &row.contacts {
                    if !contact.checked_site {
                        continue;
                    }
                    let (Some(shape), Some(proto_region)) =
                        (contact.shape.as_option(), contact.site_region.as_option())
                    else {
                        continue;
                    };
                    // Only nonrectangular checked child sites constrain G13
                    // finishing additions (preventing relaxed pads, notch
                    // fills, or widening strips from spilling into site
                    // notches/cavities). Rectangular checked sites already
                    // enforce required via-pad containment before finishing
                    // and retain standard G13 widening and relaxed enclosures.
                    if let Ok(region) =
                        physical_interface::Region::from_proto_normalized(proto_region)
                        && !region.is_empty()
                        && region.single_rect().is_none()
                    {
                        checked_sites.push(relaxed_room::CheckedSite {
                            layer: shape.layer.clone(),
                            net: shape.net.clone(),
                            region,
                        });
                    }
                }
            }
        }
        let shared = Shared {
            pins,
            abutting,
            allowed,
            checked_abutment,
            separations,
            keep_off,
            least: self.least_rows(),
            spaces,
            checked_sites,
        };
        // The width pass, on the cell's own lines among its shapes and its
        // children's, in the canonical order; its room the cell's own box.
        let mut widenings: Vec<(Flat, i64, bool)> = Vec::new();
        let mut width_outcomes: Vec<(Flat, String)> = Vec::new();
        if self.rules().relaxed_line_width_percent.is_some() {
            let obstacles = in_order(&self.flat()?);
            let originals = in_order_indexed(&own);
            let room = self.room_of(&shared, bbox, &obstacles)?;
            let drawn: Vec<relaxed_widths::Drawn> =
                originals.iter().map(|(_, s)| drawn_of(s)).collect();
            let obstacles_kept: Vec<Kept> = obstacles.iter().map(kept).collect();
            let images_set: HashMap<String, String> = images.clone();
            let found = relaxed_widths::widen_lines(
                tech,
                &room,
                &drawn,
                &obstacles_kept,
                &images_set,
                &matched_nets,
                &widths,
            )
            .map_err(|f| self.room_failed(f))?;
            for w in found.widened {
                let (orig_idx, line) = &originals[w.line];
                let (owner_id, origin_contrib_id) = self.finishing_origin(
                    Some(*orig_idx),
                    &line.scope,
                    &line.net,
                    "relaxed_line_width",
                );
                for strip in &w.strips {
                    let shape_index =
                        u32::try_from(self.drawing.cell.shapes.len()).map_err(|_| {
                            Stop::Failed(Failure::Unread("shapes past u32".to_string()))
                        })?;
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
                        Some(*orig_idx),
                        origin_contrib_id.as_deref(),
                    );
                }
                widenings.push((line.clone(), w.nm, w.partial));
            }
            for (number, why) in found.outcomes {
                width_outcomes.push((originals[number].1.clone(), why));
            }
        }
        self.drawing.cell.g13_outcomes = width_outcomes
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
        // The cuts that the cell's G13 relaxes enclosures on: its own,
        // Ledare's, and each other drawing's that its own unscoped conductor
        // shapes land on (pass_through copies carry their child's scope),
        // with newly reached foreign cuts discovered dynamically as pads and
        // fills are added.
        let current = self.flattened(true)?.shapes;
        let own_len = self.drawing.cell.shapes.len();
        // In the order first recorded, a cut recorded again in its place,
        // as a dict of the Python's holds them.
        let mut own_cuts = Recorded::default();
        let generated = Source::GENERATED as i32;
        let own_now = self.own_shapes();
        for cut in &own_now {
            if cut.source == generated && cut.scope.is_empty() && tech.is_cut(&cut.layer) {
                own_cuts.put(cut);
            }
        }
        let mut enclosure_index = ForeignCutIndex::build(
            tech,
            relaxed_fill::Reading::Enclosures,
            &current[own_len..],
            &own_cuts,
        )
        .map_err(|f| self.room_failed(f))?;
        let mut cuts_scoped: Vec<relaxed_pads::Scoped> = own_cuts
            .cuts
            .iter()
            .map(|c| scoped(c, true))
            .chain(
                enclosure_index
                    .discover_all(tech, &own_now)
                    .into_iter()
                    .map(|c| scoped(&c, false)),
            )
            .collect();
        // The metal of the cell and of what it places, by drawing.
        let blocks = cells::blocks_of(&self.inputs.package);
        let by_instance =
            cells::flat_by_instance(&self.drawing.cell, &self.placed, self.module, &blocks)
                .map_err(|u| self.unwalked(u))?;
        let mut drawn = relaxed_fill::Drawn::new();
        for (path, shape) in &by_instance {
            if !tech.is_cut(&shape.layer) && !path.is_empty() {
                drawn.push(&shape.layer, &shape.net, path.clone(), shape.rect);
            }
        }
        let directed = self.part().is_some() || self.placed.iter().any(|p| p.subcell());
        // The relaxed enclosures, then the end pads: each room of the
        // shapes as flattened, each pass's obstacles in the canonical order.
        let room = self.room_of(&shared, box_, &current)?;
        let mut reading = relaxed_pads::Landings {
            reading: relaxed_fill::Reading::Enclosures,
            drawn: &drawn,
            directed: false,
        };
        let pad_images_map = pad_images.clone();
        let options = relaxed_pads::Options {
            images: &pad_images_map,
            matched_groups: &matched_groups,
            no_end_pads: &enclosed,
            no_notch_fill: &unfilled,
            stated_why: STATED_ENCLOSURES,
            keep_pins: true,
            match_pads: true,
            cut_vias: None,
        };
        let obstacles = obstacles_scoped(&current, own_len);
        let enclosures = run_end_pads(
            self.pad_passes.as_mut(),
            tech,
            &room,
            &mut cuts_scoped,
            &obstacles,
            &options,
            &mut reading,
            &mut enclosure_index,
        )
        .map_err(|s| self.pads_failed(s))?;
        let mut filled: HashSet<Kept> = HashSet::new();
        for (outcome_idx, outcome) in enclosures.iter().enumerate() {
            let orig_idx = self.outcome_origin_shape_index(outcome, &cuts_scoped);
            if let Some(pad) = &outcome.pad {
                let fallback_scope = if pad.shape.net == outcome.line.shape.net {
                    outcome.line.scope.as_str()
                } else {
                    ""
                };
                let (pad_orig_idx, owner_id, origin_contrib_id) = self.resolve_finishing_origin(
                    orig_idx,
                    &pad.shape.layer,
                    &pad.shape.net,
                    &pad.shape.rect,
                    fallback_scope,
                    "relaxed_enclosure",
                );
                self.add_strip(
                    &pad.shape.layer,
                    &pad.shape.rect,
                    &pad.shape.net,
                    FinishingKind::FINISHING_END_PAD,
                    ContributionKind::CONTRIBUTION_END_PAD,
                    &owner_id,
                    "relaxed_enclosure",
                    pad_orig_idx,
                    origin_contrib_id.as_deref(),
                )?;
            }
            for fill in &outcome.fills {
                if filled.insert(fill.clone()) {
                    let owner_outcome = Self::fill_owner_outcome(outcome_idx, &enclosures, fill);
                    let primary_orig_idx = owner_outcome
                        .and_then(|o| self.outcome_origin_shape_index(o, &cuts_scoped));
                    let fallback_scope = owner_outcome
                        .filter(|o| fill.net == o.line.shape.net)
                        .map_or("", |o| o.line.scope.as_str());
                    let (fill_orig_idx, owner_id, origin_contrib_id) = self
                        .resolve_finishing_origin(
                            primary_orig_idx,
                            &fill.layer,
                            &fill.net,
                            &fill.rect,
                            fallback_scope,
                            "enclosure_notch_fill",
                        );
                    self.add_strip(
                        &fill.layer,
                        &fill.rect,
                        &fill.net,
                        FinishingKind::FINISHING_NOTCH_FILL,
                        ContributionKind::CONTRIBUTION_NOTCH_FILL,
                        &owner_id,
                        "enclosure_notch_fill",
                        fill_orig_idx,
                        origin_contrib_id.as_deref(),
                    )?;
                }
            }
        }
        let current = self.flattened(true)?.shapes;
        let own_len = self.drawing.cell.shapes.len();
        // The cuts that the cell's G13 end-pad pass judges: its own, Ledare's,
        // and each other drawing's whose end-pad conductor (poly or metal) has
        // the cell's own unscoped shape within the end-pad reading's reach
        // (Pass 1's own strips included), discovering newly reached foreign
        // cuts as pads and fills are added; `Landings::read` keeps only the
        // ends that the cell's own metal draws (`draws_end`).
        let own_after_enc = self.own_shapes();
        let mut pad_index = ForeignCutIndex::build(
            tech,
            relaxed_fill::Reading::EndPads,
            &current[own_len..],
            &own_cuts,
        )
        .map_err(|f| self.room_failed(f))?;
        let mut pad_cuts_scoped: Vec<relaxed_pads::Scoped> = own_cuts
            .cuts
            .iter()
            .map(|c| scoped(c, true))
            .chain(
                pad_index
                    .discover_all(tech, &own_after_enc)
                    .into_iter()
                    .map(|c| scoped(&c, false)),
            )
            .collect();
        let room = self.room_of(&shared, box_, &current)?;
        let mut reading = relaxed_pads::Landings {
            reading: relaxed_fill::Reading::EndPads,
            drawn: &drawn,
            directed: true,
        };
        let options = relaxed_pads::Options {
            images: &pad_images_map,
            matched_groups: &matched_groups,
            no_end_pads: &pads,
            no_notch_fill: &unfilled,
            stated_why: STATED_PADS,
            keep_pins: false,
            match_pads: false,
            cut_vias: Some(&cut_vias),
        };
        let obstacles = obstacles_scoped(&current, own_len);
        let end_pads = run_end_pads(
            self.pad_passes.as_mut(),
            tech,
            &room,
            &mut pad_cuts_scoped,
            &obstacles,
            &options,
            &mut reading,
            &mut pad_index,
        )
        .map_err(|s| self.pads_failed(s))?;
        for (outcome_idx, outcome) in end_pads.iter().enumerate() {
            let orig_idx = self.outcome_origin_shape_index(outcome, &pad_cuts_scoped);
            if let Some(pad) = &outcome.pad {
                let fallback_scope = if pad.shape.net == outcome.line.shape.net {
                    outcome.line.scope.as_str()
                } else {
                    ""
                };
                let (pad_orig_idx, owner_id, origin_contrib_id) = self.resolve_finishing_origin(
                    orig_idx,
                    &pad.shape.layer,
                    &pad.shape.net,
                    &pad.shape.rect,
                    fallback_scope,
                    "end_pad",
                );
                self.add_strip(
                    &pad.shape.layer,
                    &pad.shape.rect,
                    &pad.shape.net,
                    FinishingKind::FINISHING_END_PAD,
                    ContributionKind::CONTRIBUTION_END_PAD,
                    &owner_id,
                    "end_pad",
                    pad_orig_idx,
                    origin_contrib_id.as_deref(),
                )?;
            }
            for fill in &outcome.fills {
                if filled.insert(fill.clone()) {
                    let owner_outcome = Self::fill_owner_outcome(outcome_idx, &end_pads, fill);
                    let primary_orig_idx = owner_outcome
                        .and_then(|o| self.outcome_origin_shape_index(o, &pad_cuts_scoped));
                    let fallback_scope = owner_outcome
                        .filter(|o| fill.net == o.line.shape.net)
                        .map_or("", |o| o.line.scope.as_str());
                    let (fill_orig_idx, owner_id, origin_contrib_id) = self
                        .resolve_finishing_origin(
                            primary_orig_idx,
                            &fill.layer,
                            &fill.net,
                            &fill.rect,
                            fallback_scope,
                            "end_pad_notch_fill",
                        );
                    self.add_strip(
                        &fill.layer,
                        &fill.rect,
                        &fill.net,
                        FinishingKind::FINISHING_NOTCH_FILL,
                        ContributionKind::CONTRIBUTION_NOTCH_FILL,
                        &owner_id,
                        "end_pad_notch_fill",
                        fill_orig_idx,
                        origin_contrib_id.as_deref(),
                    )?;
                }
            }
        }
        let stated_why = |cut: &relaxed_pads::Scoped,
                          line: &relaxed_pads::Scoped,
                          statements: &[Relaxation]|
         -> String {
            statements
                .iter()
                .find(|s| relaxed_pads::covers(s, line, Some(cut), Some(&cut_vias)))
                .map(|s| s.why.clone())
                .unwrap_or_default()
        };
        let mut ends: HashMap<(String, Rect, String), usize> = HashMap::new();
        for outcome in &end_pads {
            let cut = &pad_cuts_scoped[outcome.cut].shape;
            *ends
                .entry((
                    cut.layer.clone(),
                    cut.rect,
                    outcome.line.shape.layer.clone(),
                ))
                .or_default() += 1;
        }
        self.drawing.cell.end_pad_outcomes = end_pads
            .iter()
            .map(|outcome| {
                let cut = &pad_cuts_scoped[outcome.cut];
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
                    || stated_why(cut, line, &pads),
                    || stated_why(cut, line, &unfilled),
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
        // The gates' end caps, a matched group's alike.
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
        let mosfets = self.mosfets();
        let own_now = self.own_shapes();
        let viewed_now = crate::checks::spacing_shapes(&own_now);
        let channels = fingers::channels(&viewed_now, &self.drawn_fingers()?, &mosfets);
        let matched_channels: Vec<Vec<Rect>> = intents(self.module)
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
            .collect();
        let current = self.flat()?;
        let room = self.room_of(&shared, box_, &current)?;
        let current = in_order(&current);
        let gates_kept: Vec<Kept> = gates.iter().map(|(_, g)| kept(g)).collect();
        let current_kept: Vec<Kept> = current.iter().map(kept).collect();
        let caps = relaxed_caps::end_caps(
            tech,
            tech,
            &room,
            &gates_kept,
            &current_kept,
            &pad_images_map,
            &matched_channels,
            &capped,
        )
        .map_err(|f| self.room_failed(f))?;
        for cap in &caps {
            if let Some(strip) = &cap.strip {
                let (gate_idx, gate) = &gates[cap.gate];
                let fallback_scope = if strip.net == gate.net {
                    gate.scope.as_str()
                } else {
                    ""
                };
                let (cap_orig_idx, owner_id, origin_contrib_id) = self.resolve_finishing_origin(
                    Some(*gate_idx),
                    &strip.layer,
                    &strip.net,
                    &strip.rect,
                    fallback_scope,
                    "gate_end_cap",
                );
                self.add_strip(
                    &strip.layer,
                    &strip.rect,
                    &strip.net,
                    FinishingKind::FINISHING_RELAXED_STRIP,
                    ContributionKind::CONTRIBUTION_RELAXED_STRIP,
                    &owner_id,
                    "gate_end_cap",
                    cap_orig_idx,
                    origin_contrib_id.as_deref(),
                )?;
            }
        }
        // What G13's check finds of the finished cell.
        let finished = self.flat()?;
        let room = self.room_of(&shared, box_, &finished)?;
        let finished = in_order(&finished);
        let finished_kept: Vec<Kept> = finished.iter().map(kept).collect();
        let mut near = relaxed_room::Near::new();
        for s in &finished_kept {
            near.add(s.clone());
        }
        let lines_drawn: Vec<relaxed_widths::Drawn> = lines.iter().map(drawn_of).collect();
        let widened: Vec<(joined::Shape, i64, bool)> = widenings
            .iter()
            .map(|(line, nm, partial)| (drawn_of(line).shape, *nm, *partial))
            .collect();
        let answers: Vec<(relaxed_widths::Drawn, String)> = width_outcomes
            .iter()
            .map(|(line, why)| (drawn_of(line), why.clone()))
            .collect();
        let mut g13: Vec<G13Line> = Vec::new();
        for f in relaxed_widths::room_findings(
            tech,
            tech,
            &room,
            &lines_drawn,
            &widened,
            &answers,
            &near,
            &widths,
        )
        .map_err(|f| self.room_failed(f))?
        {
            let line = &lines[f.line];
            let (explanation, why) = wire_explanation(f.explained);
            g13.push(G13Line {
                line: buffa::MessageField::some(shape_message(
                    &line.layer,
                    &line.net,
                    &line.rect,
                    &line.scope,
                )),
                target_width_nm: f.target,
                drawn_width_nm: f.drawn,
                explanation: explanation.into(),
                why,
                kind: RelaxedKind::RELAXED_WIDTH.into(),
                ..Default::default()
            });
        }
        let pad_outcomes: Vec<(Kept, String, String)> = enclosures
            .iter()
            .map(|o| {
                (
                    cuts_scoped[o.cut].shape.clone(),
                    o.line.shape.layer.clone(),
                    o.why.clone(),
                )
            })
            .collect();
        // Discover any foreign cuts newly overlapped by strips added after Pass 1
        // (e.g., end pads or end caps) so `enclosure_findings` checks every cut
        // overlapped by the finished own metal.
        let own_finished = self.own_shapes();
        cuts_scoped.extend(
            enclosure_index
                .discover_all(tech, &own_finished)
                .into_iter()
                .map(|c| scoped(&c, false)),
        );
        let finished_scoped = obstacles_scoped(
            &self.flattened(true)?.shapes,
            self.drawing.cell.shapes.len(),
        );
        let mut reading = relaxed_pads::Landings {
            reading: relaxed_fill::Reading::Enclosures,
            drawn: &drawn,
            directed: false,
        };
        let found = relaxed_pads::enclosure_findings::<std::convert::Infallible>(
            tech,
            tech,
            &room,
            &cuts_scoped,
            &finished_scoped,
            &pad_outcomes,
            &enclosed,
            &mut reading,
        )
        .map_err(|unread| match unread {
            relaxed_pads::Unread::Stop(stop) => self.pads_failed(stop),
            relaxed_pads::Unread::NoFigure => self.raised("AssertionError", ""),
        })?;
        for f in found {
            let (explanation, why) = wire_explanation(f.explained);
            g13.push(G13Line {
                line: buffa::MessageField::some(shape_message(
                    &f.line.layer,
                    &f.line.net,
                    &f.line.rect,
                    "",
                )),
                target_width_nm: f.target,
                drawn_width_nm: i64::try_from(f.drawn).map_err(|_| {
                    self.raised("OverflowError", "a width past the 64 bits of a record")
                })?,
                explanation: explanation.into(),
                why,
                kind: RelaxedKind::RELAXED_ENCLOSURE.into(),
                ..Default::default()
            });
        }
        let cap_outcomes: Vec<(Kept, String, String)> = caps
            .iter()
            .map(|c| (gates_kept[c.gate].clone(), c.end.to_string(), c.why.clone()))
            .collect();
        for f in relaxed_caps::end_cap_findings(
            tech,
            tech,
            &room,
            &gates_kept,
            &finished_kept,
            &cap_outcomes,
            &capped,
        )
        .map_err(|f| self.room_failed(f))?
        {
            let (_, gate) = &gates[f.shape];
            let (explanation, why) = wire_explanation(f.explained);
            g13.push(G13Line {
                line: buffa::MessageField::some(shape_message(
                    &gate.layer,
                    &gate.net,
                    &gate.rect,
                    &gate.scope,
                )),
                target_width_nm: f.target,
                drawn_width_nm: i64::try_from(f.drawn).map_err(|_| {
                    self.raised("OverflowError", "a width past the 64 bits of a record")
                })?,
                explanation: explanation.into(),
                why,
                kind: RelaxedKind::RELAXED_END_CAP.into(),
                ..Default::default()
            });
        }
        let by_instance =
            cells::flat_by_instance(&self.drawing.cell, &self.placed, self.module, &blocks)
                .map_err(|u| self.unwalked(u))?;
        let placed_shapes: Vec<relaxed_caps::Placed> = by_instance
            .iter()
            .enumerate()
            .map(|(k, (path, shape))| relaxed_caps::Placed {
                path: path.clone(),
                shape: kept(shape),
                source: shape.source,
                object: k,
            })
            .collect();
        for f in relaxed_caps::space_findings(tech, &room, &placed_shapes)
            .map_err(|f| self.room_failed(f))?
        {
            let (_, shape) = &by_instance[f.shape];
            let (explanation, why) = wire_explanation(f.explained);
            g13.push(G13Line {
                line: buffa::MessageField::some(shape_message(
                    &shape.layer,
                    &shape.net,
                    &shape.rect,
                    &shape.scope,
                )),
                target_width_nm: f.target,
                drawn_width_nm: i64::try_from(f.drawn).map_err(|_| {
                    self.raised("OverflowError", "a width past the 64 bits of a record")
                })?,
                explanation: explanation.into(),
                why,
                kind: RelaxedKind::RELAXED_SPACE.into(),
                ..Default::default()
            });
        }
        self.drawing.cell.g13_lines = g13;
        Ok(Vec::new())
    }
}

/// Calls `relaxed_pads::end_pads_discovering` and, when `pad_passes` is
/// `Some`, records the cuts (including any discovered during the rounds) and
/// obstacles slices it reads.
#[allow(clippy::too_many_arguments)]
fn run_end_pads(
    pad_passes: Option<&mut Vec<crate::PadPass>>,
    tech: &tech::Tech,
    room: &relaxed_room::Room,
    cuts: &mut Vec<relaxed_pads::Scoped>,
    obstacles: &[relaxed_pads::Scoped],
    options: &relaxed_pads::Options<'_>,
    reading: &mut dyn relaxed_pads::Candidates<std::convert::Infallible>,
    index: &mut ForeignCutIndex,
) -> Result<Vec<relaxed_pads::EndPad>, relaxed_pads::Stop<std::convert::Infallible>> {
    let mut discover = |added: &Kept| {
        index
            .affected(&added.net, &added.layer, &added.rect)
            .into_iter()
            .map(|c| scoped(&c, false))
            .collect()
    };
    let found = relaxed_pads::end_pads_discovering::<std::convert::Infallible>(
        tech,
        tech,
        room,
        cuts,
        obstacles,
        options,
        reading,
        &mut discover,
    )?;
    if let Some(passes) = pad_passes {
        passes.push(crate::PadPass {
            cuts: cuts.iter().map(crate::PadShape::from).collect(),
            obstacles: obstacles.iter().map(crate::PadShape::from).collect(),
        });
    }
    Ok(found)
}

#[cfg(test)]
#[path = "finishing_relaxed_tests.rs"]
mod tests;
