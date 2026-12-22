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

use geometry::{Intervals, Rect, Side};
use relaxed_fill::Reading;
use relaxed_room::{KeepOff, Kept, Room};
use statements::{Relaxation, Relaxed, Stated};

use crate::cells::Flat;
use crate::checks::{raised_in, rules_stop};
use crate::techniques_checks::metal;
use crate::{Finishing, Stop, intents};

#[path = "finishing_relaxed/findings.rs"]
mod findings;
#[path = "finishing_relaxed/foreign_cuts.rs"]
mod foreign_cuts;
#[path = "finishing_relaxed/given.rs"]
mod given;
#[path = "finishing_relaxed/passes.rs"]
mod passes;
#[path = "finishing_relaxed/strips.rs"]
mod strips;

use passes::Padding;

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

    /// G13's finishing of the cell (`Layout._relax`), its passes in their
    /// order: each draws into the cell and reads it where it starts, with what
    /// those before it drew. What a pass draws are strips alone, so the cell's
    /// own cuts and the placed metal are read once, and shared.
    pub(crate) fn relax(&mut self) -> Result<Vec<String>, Stop> {
        let given = self.given()?;
        let widths = self.widen_lines(&given)?;
        // The relaxed enclosures, then the end pads, whose reading takes in
        // the enclosures' own strips.
        let own_cuts = self.own_cuts();
        let judged = self.judged(Reading::Enclosures, &own_cuts)?;
        let placed = self.placed_metal()?;
        let mut filled: HashSet<Kept> = HashSet::new();
        let padding = Padding::enclosures(&given);
        let mut enclosures = self.pad_cuts(&given, &padding, judged, &placed, &mut filled)?;
        let judged = self.judged(Reading::EndPads, &own_cuts)?;
        let padding = Padding::end_pads(&given);
        let end_pads = self.pad_cuts(&given, &padding, judged, &placed, &mut filled)?;
        self.record_end_pads(&given, &end_pads);
        let capped = self.lengthen_end_caps(&given)?;
        self.drawing.cell.g13_lines =
            self.g13_findings(&given, &widths, &mut enclosures, &placed, &capped)?;
        Ok(Vec::new())
    }
}

#[cfg(test)]
#[path = "finishing_relaxed_tests.rs"]
mod tests;
