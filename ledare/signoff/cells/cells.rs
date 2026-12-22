// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sign-off checks of a layout's cells read of the cells' message as a
//! tree (`cell_tree::Tree`), with no Python, each on the crates that its
//! module calls (proposals/done/layout_in_rust.md, steps 15g2 to 15g4): the
//! taps' checks, the tap distance, the tap contacts and the butted taps,
//! which share the cell's MOSFET fingers (the crate `fingers`) and its taps'
//! drawing (the crate `taps`); the checks of its conductors, the contact
//! coverage and the redundant cuts, which read its shapes by layer, its nets
//! as cell.py's `Nets` names them and the descriptor's cuts; and the matched
//! cuts and the routing over resistors, which read the passives too
//! (matched.rs, step 15g4). The sign-off program calls them
//! (signoff/program), and reads the fingers here for the other checks too,
//! so that a report finds them once; the checks' tests read their packages'
//! fixtures through it (step 15j).
//!
//! `Cells` reads what main.py's `measure`, the Python program that step
//! 15g6b deleted, read where it read it: the cells
//! and the rules when made, with the taps' drawing of the cell's every
//! shape, as main.py drew it before it found the fingers, a shape moved
//! past 64 bits refused there; the circuit, then the fingers, when a check
//! first asks for them, once, as fingers.py read them; the cell's shapes by
//! layer when a check of its conductors first asks. Each check then reads
//! as its module's `findings` read: its answer first, then its inputs, each
//! refused as the Python refused it (`Failure`).
//!
//! What the modules took from the caller is read here from the tree as the
//! Python's objects gave it: the flat shapes as `Cell.flat` and the placed
//! cells as `Cell.walk` give them, as fingers.py hands them to the crate
//! `fingers` (core_extension.rs' `fingers_reading`); each cell's dummies
//! and instances as cell_tree.py's `indexed` gave them to the tap
//! distance; the top's own taps as butted_taps.py's `_taps` gave them; and
//! the cells' statements of single cuts, and the cuts that their named vias
//! drew, as the redundant cuts' Python's `_stated` walked them.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use std::sync::{Arc, Mutex, OnceLock};

use buffa::Message;
use cell_tree::{Nets, Overflow, Tree};
use circuit_rust_proto::ledare::{Mosfet, Package};
use fingers::Found;
use geometry::{Empty, Rect};
use pdk_rust_proto::ledare::{Pdk, tap_distance as tap_answer};
use report_rust_proto::ledare::{
    ContactCoveragePart, CutEdit, FindingNet, FindingPart, FindingVia, SignoffFinding,
    StatedCutPart, StatedSingleCuts, finding_part,
};
use signoff_rust_proto::ledare::{ButtedTaps, ContactCoverage, RedundantCuts, TapContacts};
use taps::{Distances, Drawing};
use tech::{TapError, Tech};
pub use tree_fingers::FingerError;
use tree_fingers::{FlatShape, reads_layer};

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;

#[path = "holders.rs"]
mod holders;

#[path = "matched.rs"]
mod matched;
pub use matched::{
    MatchedCut, StripError, passive_units_of, passive_units_with_modules, recorded_units_of,
};
pub use sources::Source;

#[path = "rings.rs"]
mod rings;

#[path = "sources.rs"]
mod sources;

#[path = "python.rs"]
pub mod python;

/// Why a check of the cells didn't measure them, as the Python raised it:
/// a coordinate past 64 bits (OverflowError); a library, a circuit or a
/// descriptor that doesn't decode, in its words (ValueError); one of the
/// rules' errors (`tech::Error`, a missing rule the Python's TechError); a
/// well space grown empty (ValueError); fingers that aren't the circuit's
/// (fingers.py's FingerError); a cell placed within itself
/// (RecursionError); a device of no class, by its path and name, and a
/// module that the circuit doesn't have, by its name (KeyError); a limit of
/// 0 (ZeroDivisionError); matched resistors whose strips aren't
/// found (ValueError, as the matched cuts' Python's StripError was one);
/// passives that aren't the circuit's (passive_units.py's UnitError); a
/// strip's covered area past
/// 128 bits (OverflowError); a key that the Python looked up and didn't
/// find (KeyError); a drawing's error, as the layout's extension raised it
/// of no class of its own (`devices::Error`); a guard ring's rectangle that
/// the Python's `Rect` refused, or a placement past 64 bits
/// (`guard_rings::Error`); the well bias's (the Python's WellBiasError,
/// and Python's own); a cell that bounds nothing (cell.py's CellError, by
/// the cell's name); a row or a tap drawn again that isn't the cell's
/// (ValueError, as the source taps' Python's RebuildError was one); a
/// row's drawing's error, as the rows'
/// binding raised it (`rows::Error`); Python's AssertionError and
/// ValueError, in their words; the KeyError of a tap that no part drew,
/// by its rectangle; and a `Rect`'s edge past 64 bits, in its words
/// (OverflowError).
#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
    Overflow,
    Unread(String),
    Tech(tech::Error),
    Empty(Empty),
    Fingers(FingerError),
    Cycle,
    Missing(String, String),
    NoModule(String),
    ZeroDivision,
    Strips(StripError),
    Units(passive_units::UnitError),
    Area,
    Key(String),
    Drawn(devices::Error),
    Rings(guard_rings::Error),
    Bias(well_bias::Error),
    CellEmpty(String),
    Rebuild(String),
    Rows(rows::Error),
    Assertion(String),
    Value(String),
    KeyRect(Rect),
    Edge(String),
}

impl From<Overflow> for Failure {
    fn from(_: Overflow) -> Failure {
        Failure::Overflow
    }
}

impl From<tech::Error> for Failure {
    fn from(error: tech::Error) -> Failure {
        Failure::Tech(error)
    }
}

/// The cells of a layout, read once, which the checks read: shared, as a
/// check made in one thread may be released in another.
pub struct Cells {
    tree: Tree,
    holders: holders::TopInstances,
    /// The circuit's bytes, decoded when the fingers are first asked for,
    /// where fingers.py first read it.
    circuit: Vec<u8>,
    package: OnceLock<Result<Package, Failure>>,
    tech: Tech,
    /// The shapes that the recognition reads, until it has read them.
    flat: Mutex<Option<Vec<FlatShape>>>,
    /// The taps' contacts, in the drawing's order, and the drawing's
    /// distances.
    contacts: Vec<Rect>,
    /// Lazy per-contact, per-well-region, and per-child-well holder provenance
    /// computed only when `tap_contacts` runs, using spatial sweeps rather than
    /// unconditional O(N^2) scans in `Cells::of`.
    tap_provenance: OnceLock<Result<TapProvenance, Failure>>,
    /// Walk serial of each MOSFET channel shape keyed by `(flat_path, rect)`,
    /// or `None` if two placements with colliding paths drew channels at the
    /// same rectangle with different level-1 holders.
    channel_serials: HashMap<Arc<str>, HashMap<Rect, Option<u64>>>,
    distances: Distances,
    fingers: OnceLock<Result<Vec<Found>, Failure>>,
    /// The matched devices' cuts and holder maps, found when first asked.
    matched: OnceLock<Result<matched::MatchedCache, Failure>>,
    /// Whether the descriptor's layout rules' bytes decode and encode back
    /// to themselves, which the passives' units ask of them
    /// (`rules_read`).
    rules_read: bool,
}

/// Lazily computed tap-contact and n-well holder provenance for `tap_contacts`.
#[derive(Clone, Debug, Default)]
struct TapProvenance {
    contact_holders: Vec<Option<usize>>,
    well_region_holders: HashMap<usize, Option<usize>>,
    child_wells: HashMap<usize, Vec<Rect>>,
}

/// The number of the descriptor's field of its layout rules (pdk.proto's
/// `Pdk.layout`).
const LAYOUT_FIELD: u64 = 11;

/// Whether the layout rules of `descriptor`, a `Pdk`'s bytes as protobuf's
/// serializer wrote them, decode and encode back to themselves, as
/// passive_units.py's binding asked of `tech.rules.SerializeToString()`,
/// with that binding's options: the bytes of the descriptor's field of
/// them, its last, which a serializer writes once, or none.
fn rules_read(descriptor: &[u8]) -> bool {
    layout_field(descriptor).is_some_and(|layout| {
        decoded::<pdk_rust_proto::ledare::LayoutRules>(layout, "the layout rules")
            .is_ok_and(|rules| rules.encode_to_vec() == layout)
    })
}

/// The bytes of the last of `message`'s fields of the layout rules, a
/// `Pdk`'s, or none, where its fields are read whole; None where they
/// aren't. A group, which a serializer keeps of an unknown field as it was
/// read, is skipped to the end of its own, groups within it among its
/// fields, by a stack of the groups open, so that no group's depth nests a
/// call.
fn layout_field(message: &[u8]) -> Option<&[u8]> {
    fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
        let mut value = 0u64;
        for count in 0..10 {
            let byte = *bytes.get(*at)?;
            *at += 1;
            value |= u64::from(byte & 0x7f) << (7 * count);
            if byte < 0x80 {
                return Some(value);
            }
        }
        None
    }
    let mut at = 0;
    let mut layout: &[u8] = &[];
    // The numbers of the groups open, the innermost last.
    let mut open: Vec<u64> = Vec::new();
    while at < message.len() {
        let tag = varint(message, &mut at)?;
        let (number, wire) = (tag >> 3, tag & 7);
        let end = match wire {
            0 => varint(message, &mut at).map(|_| at),
            1 => at.checked_add(8),
            2 => varint(message, &mut at)
                .and_then(|length| usize::try_from(length).ok())
                .and_then(|length| at.checked_add(length)),
            3 => {
                open.push(number);
                Some(at)
            }
            4 => (open.pop() == Some(number)).then_some(at),
            5 => at.checked_add(4),
            _ => None,
        };
        let end = end.filter(|&end| end <= message.len())?;
        if open.is_empty() && number == LAYOUT_FIELD && wire == 2 {
            layout = &message[at..end];
        }
        at = end;
    }
    open.is_empty().then_some(layout)
}

/// A rectangle as a message keeps it.
fn proto_rect(r: &Rect) -> cell_rust_proto::ledare::Rect {
    cell_rust_proto::ledare::Rect {
        x0: r.x0,
        y0: r.y0,
        x1: r.x1,
        y1: r.y1,
        ..Default::default()
    }
}

/// The numbers of a `SignoffReport`'s findings and stated single cuts
/// (report.proto).
const FINDINGS_FIELD: u64 = 3;
const STATED_FIELD: u64 = 8;

/// `message` written to `out` as protobuf writes an element of a repeated
/// field of number `field`: its tag, its length and its bytes.
fn written(out: &mut Vec<u8>, field: u64, message: &impl Message) {
    let bytes = message.encode_to_vec();
    for mut value in [(field << 3) | 2, bytes.len() as u64] {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend(bytes);
}

/// `bytes` decoded as `M`, `what`'s, to no limit of buffa's (`build_decode`).
fn decoded<M: Message>(bytes: &[u8], what: &str) -> Result<M, Failure> {
    build_decode::decode(bytes).map_err(|e| Failure::Unread(format!("{what} doesn't decode: {e}")))
}

impl Cells {
    /// The cells of `library`, a `Library`'s bytes, whose circuit is
    /// `circuit`, a `Package`'s, on the rules of `descriptor`, a `Pdk`'s,
    /// with the taps' drawing of the cell's every shape (main.py's
    /// `taps.Drawing.of(s for _, s in cell.flat())`). The tree refuses no
    /// library that `from_library` made but one that buffa reads apart from
    /// protobuf (`Tree::read`). The circuit is read where fingers.py read it,
    /// when the fingers are first asked for (`package`).
    pub fn read(library: Vec<u8>, circuit: Vec<u8>, descriptor: &[u8]) -> Result<Cells, Failure> {
        let tree = Tree::read(library)
            .map_err(|refusal| Failure::Unread(format!("the cells: {refusal}")))?;
        let pdk: Pdk = decoded(descriptor, "the descriptor")?;
        let mut cells = Cells::of(tree, circuit, Tech::new(pdk)?)?;
        cells.rules_read = rules_read(descriptor);
        Ok(cells)
    }

    /// The cells of `tree`, whose circuit's bytes are `circuit`, on
    /// `tech`'s rules, as `read` makes them: the taps drawn of the cell's
    /// every shape, and the shapes that the recognition reads kept, of its
    /// layers alone, by their places among them all.
    pub fn of(tree: Tree, circuit: Vec<u8>, tech: Tech) -> Result<Cells, Failure> {
        let holders = holders::TopInstances::of(&tree);
        let has_instances = !tree.cells()[0].instances.is_empty();
        let mut flat = Vec::new();
        let mut drawn: Vec<(taps::Layer, Rect)> = Vec::new();
        let mut channel_serials: HashMap<Arc<str>, HashMap<Rect, Option<u64>>> = HashMap::new();
        let mut paths = Paths::default();
        let classes = fingers::Classes::of(&tech.pdk().layout);
        for (index, shape) in tree.flat(0).enumerate() {
            let shape = shape?;
            let message = shape.message(&tree);
            if let Some(layer) = taps::Layer::of(&message.layer) {
                drawn.push((layer, shape.rect));
            }
            if !reads_layer(&message.layer, &classes) {
                continue;
            }
            let path = paths.of(&shape.path);
            if has_instances && message.layer == "diff" && message.net.is_empty() {
                let holder = holders.holder_of(&tree, shape.serial);
                let by_rect = channel_serials.entry(path.clone()).or_default();
                by_rect
                    .entry(shape.rect)
                    .and_modify(|existing| {
                        if let Some(prev_serial) = *existing
                            && holders.holder_of(&tree, prev_serial) != holder
                        {
                            *existing = None;
                        }
                    })
                    .or_insert(Some(shape.serial));
            }
            flat.push(FlatShape::of(index, path, shape.rect, message));
        }
        let read = taps::read(&drawn);
        let picked =
            |indices: &[usize]| -> Vec<Rect> { indices.iter().map(|&i| drawn[i].1).collect() };
        let drawing = Drawing {
            wells: picked(&read.wells),
            contacts: picked(&read.contacts),
            ncomp: picked(&read.ncomp),
        };
        let contacts = drawing.contacts.clone();
        Ok(Cells {
            tree,
            holders,
            circuit,
            package: OnceLock::new(),
            tech,
            flat: Mutex::new(Some(flat)),
            contacts,
            tap_provenance: OnceLock::new(),
            channel_serials,
            distances: Distances::new(drawing),
            fingers: OnceLock::new(),
            matched: OnceLock::new(),
            rules_read: true,
        })
    }

    /// The cells of `tree`, read already, whose circuit's bytes are
    /// `circuit`, on `tech`'s rules, those of `descriptor`, a `Pdk`'s bytes,
    /// as `read` makes them of a library's bytes.
    pub fn of_descriptor(
        tree: Tree,
        circuit: Vec<u8>,
        descriptor: &[u8],
        tech: Tech,
    ) -> Result<Cells, Failure> {
        let mut cells = Cells::of(tree, circuit, tech)?;
        cells.rules_read = rules_read(descriptor);
        Ok(cells)
    }

    /// The rules that the cells are read on.
    pub fn tech(&self) -> &Tech {
        &self.tech
    }

    /// The circuit, decoded when first asked, as fingers.py took it: a
    /// circuit whose bytes don't decode and encode back to themselves, as
    /// protobuf's serializer writes them, refused in its words.
    fn package(&self) -> Result<&Package, Failure> {
        self.package
            .get_or_init(|| match build_decode::decode::<Package>(&self.circuit) {
                Ok(package) if package.encode_to_vec() == self.circuit => Ok(package),
                _ => Err(Failure::Unread(
                    "package's bytes don't decode and encode back to themselves, as \
                     protobuf's serializer writes them"
                        .to_string(),
                )),
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Every MOSFET finger of the cell and of the cells placed in it, flat,
    /// as fingers.py's `fingers` gives them, found when first asked, once,
    /// after the circuit is read; or why they aren't the circuit's. The
    /// shapes that the recognition read are released once read.
    pub fn fingers(&self) -> Result<&[Found], Failure> {
        self.fingers
            .get_or_init(|| self.recognised())
            .as_ref()
            .map(Vec::as_slice)
            .map_err(Clone::clone)
    }

    fn recognised(&self) -> Result<Vec<Found>, Failure> {
        let package = self.package()?;
        let held = self
            .flat
            .lock()
            .map_err(|_| Failure::Unread("the cells' shapes were lost".to_string()))?
            .take()
            .unwrap_or_default();
        let classes = fingers::Classes::of(&self.tech.pdk().layout);
        tree_fingers::recognised(&self.tree, package, &held, &classes).map_err(|refused| {
            match refused {
                tree_fingers::Refused::Fingers(error) => Failure::Fingers(error),
                tree_fingers::Refused::Overflow => Failure::Overflow,
            }
        })
    }

    /// The shapes that the recognition is yet to read, for a test.
    #[cfg(test)]
    fn kept(&self) -> usize {
        self.flat
            .lock()
            .map(|flat| flat.as_ref().map_or(0, Vec::len))
            .unwrap_or(0)
    }

    /// The dummies that the cell made at `at` reports, each its name and its
    /// MOSFET, in its order (`Cell.dummies`); the tree refused a dummy that
    /// isn't a MOSFET.
    fn dummies(&self, at: usize) -> Vec<(String, Mosfet)> {
        tree_fingers::dummies(&self.tree, at)
    }

    /// The fingers, refused as the checks' modules refused them where they
    /// found them themselves.
    fn found(&self) -> Result<&[Found], Failure> {
        self.fingers()
    }

    /// Each cell made, its name, its dummies with their classes and its
    /// instances by the cells' places, as cell_tree.py's `indexed` gives the
    /// tap distance them.
    fn dummy_classes(&self) -> Vec<tap_distance::Cell> {
        (0..self.tree.cells().len())
            .map(|at| tap_distance::Cell {
                name: self.tree.name(at).to_string(),
                dummies: self
                    .dummies(at)
                    .into_iter()
                    .map(|(name, mosfet)| (name, mosfet.device_class))
                    .collect(),
                instances: self.tree.cells()[at]
                    .instances
                    .iter()
                    .map(|i| (i.name.clone(), i.cell))
                    .collect(),
            })
            .collect()
    }

    /// The tap distance's findings (`tap_distance::findings`), by the
    /// descriptor's own answer: none where it doesn't answer by its figures
    /// or the cell has no finger; else the devices' classes, then each run
    /// measured on the cell's taps by the crate `taps`.
    pub fn tap_distance(&self) -> Result<Vec<SignoffFinding>, Failure> {
        let hazard = &self.tech.pdk().signoff.tap_distance;
        if !matches!(hazard.answer, Some(tap_answer::Answer::Limits(_))) {
            return Ok(Vec::new());
        }
        let found = self.found()?;
        let fingers: Vec<tap_distance::Finger> = found
            .iter()
            .map(|f| tap_distance::Finger {
                path: f.path.clone(),
                device: f.device.clone(),
                diffusion: f.diffusion,
            })
            .collect();
        tap_distance_of(
            &fingers,
            &self.dummy_classes(),
            self.package()?,
            |run, class| measure(&self.tech, &self.distances, run, class),
            &hazard.source,
            hazard.guideline,
        )
    }

    /// The tap contacts' findings (`tap_contacts::findings`) by
    /// `hazard`, of every region with `every`.
    pub fn tap_contacts(
        &self,
        hazard: &TapContacts,
        every: bool,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        if !matches!(
            hazard.answer,
            Some(signoff_rust_proto::ledare::tap_contacts::Answer::Limits(_))
        ) {
            return Ok(Vec::new());
        }
        let found = self.found()?;
        if found.is_empty() {
            return Ok(Vec::new());
        }
        // Each contact's region, then each channel's, as the Python read
        // them.
        let contacts: Vec<(Rect, Option<usize>)> = self
            .contacts
            .iter()
            .map(|c| (*c, self.distances.region(c)))
            .collect();
        let mut finger_prov: Vec<Option<(usize, String)>> = Vec::with_capacity(found.len());
        let fingers: Vec<tap_contacts::Finger> = found
            .iter()
            .map(|f| {
                let prov = self.channel_holder(&f.path, &f.channel, &f.device);
                finger_prov.push(prov);
                tap_contacts::Finger {
                    path: f.path.clone(),
                    device: f.device.clone(),
                    channel: f.channel,
                    region: self.distances.region(&f.channel),
                }
            })
            .collect();
        let instances: Vec<tap_contacts::HolderInstance> =
            (0..self.tree.cells()[0].instances.len())
                .map(|inst_idx| tap_contacts::HolderInstance {
                    name: self.holders.instance_name(&self.tree, inst_idx).to_owned(),
                    inverse: self.holders.inverse(&self.tree, inst_idx),
                    transform: self.holders.proto_transform(&self.tree, inst_idx),
                })
                .collect();
        let tap_prov = self.tap_provenance()?;
        let provenance = tap_contacts::Provenance {
            fingers: finger_prov,
            contacts: tap_prov.contact_holders.clone(),
            wells: tap_prov.well_region_holders.clone(),
            instances,
            child_wells: tap_prov.child_wells.clone(),
        };
        Ok(tap_contacts::findings_with_provenance(
            &fingers,
            &contacts,
            &provenance,
            hazard,
            every,
        ))
    }

    /// Lazily computes per-contact, per-n-well-region, and per-child-well
    /// holder provenance via spatial sweeps when `tap_contacts` actually runs.
    fn tap_provenance(&self) -> Result<&TapProvenance, Failure> {
        self.tap_provenance
            .get_or_init(|| {
                if self.tree.cells()[0].instances.is_empty() {
                    return Ok(TapProvenance {
                        contact_holders: vec![None; self.contacts.len()],
                        well_region_holders: HashMap::new(),
                        child_wells: HashMap::new(),
                    });
                }
                let mut wells: Vec<Rect> = Vec::new();
                let mut well_holders: Vec<Option<usize>> = Vec::new();
                let mut taps: Vec<Rect> = Vec::new();
                let mut tap_holders: Vec<Option<usize>> = Vec::new();
                let mut nplus: Vec<Rect> = Vec::new();
                let mut nplus_holders: Vec<Option<usize>> = Vec::new();
                let mut pplus: Vec<Rect> = Vec::new();
                let mut pplus_holders: Vec<Option<usize>> = Vec::new();
                let mut all_contacts: Vec<Rect> = Vec::new();
                let mut all_contact_holders: Vec<Option<usize>> = Vec::new();
                for shape in self.tree.flat(0) {
                    let shape = shape?;
                    let msg = shape.message(&self.tree);
                    let Some(layer) = taps::Layer::of(&msg.layer) else {
                        continue;
                    };
                    let holder = self.holders.holder_of(&self.tree, shape.serial);
                    match layer {
                        taps::Layer::Nwell => {
                            wells.push(shape.rect);
                            well_holders.push(holder);
                        }
                        taps::Layer::Tap => {
                            taps.push(shape.rect);
                            tap_holders.push(holder);
                        }
                        taps::Layer::Nplus => {
                            nplus.push(shape.rect);
                            nplus_holders.push(holder);
                        }
                        taps::Layer::Pplus => {
                            pplus.push(shape.rect);
                            pplus_holders.push(holder);
                        }
                        taps::Layer::Contact => {
                            all_contacts.push(shape.rect);
                            all_contact_holders.push(holder);
                        }
                        taps::Layer::Diff => {}
                    }
                }
                let mut under_nplus = vec![false; taps.len()];
                let mut under_pplus = vec![false; taps.len()];
                let mut under_well = vec![false; taps.len()];
                let mut tap_crossed = vec![false; taps.len()];
                meeting::each(&taps, &nplus, 0, |t, i| {
                    if taps[t].overlaps(&nplus[i]) {
                        under_nplus[t] = true;
                        if tap_holders[t].is_some() && nplus_holders[i] != tap_holders[t] {
                            tap_crossed[t] = true;
                        }
                    }
                });
                meeting::each(&taps, &pplus, 0, |t, i| {
                    if taps[t].overlaps(&pplus[i]) {
                        under_pplus[t] = true;
                        if tap_holders[t].is_some() && pplus_holders[i] != tap_holders[t] {
                            tap_crossed[t] = true;
                        }
                    }
                });
                meeting::each(&taps, &wells, 0, |t, w| {
                    if taps[t].overlaps(&wells[w]) {
                        under_well[t] = true;
                        if tap_holders[t].is_some() && well_holders[w] != tap_holders[t] {
                            tap_crossed[t] = true;
                        }
                    }
                });
                let mut valid_taps: Vec<Rect> = Vec::new();
                for t in 0..taps.len() {
                    if (under_pplus[t] && !under_well[t]) || (under_nplus[t] && under_well[t]) {
                        valid_taps.push(taps[t]);
                    }
                }
                let mut is_tap_contact = vec![false; all_contacts.len()];
                meeting::each(&all_contacts, &valid_taps, 0, |c, vt| {
                    if all_contacts[c].overlaps(&valid_taps[vt]) {
                        is_tap_contact[c] = true;
                    }
                });
                let mut rec_contacts: Vec<Rect> = Vec::new();
                let mut rec_holders: Vec<Option<usize>> = Vec::new();
                for (c, &kept) in is_tap_contact.iter().enumerate() {
                    if kept {
                        rec_contacts.push(all_contacts[c]);
                        rec_holders.push(all_contact_holders[c]);
                    }
                }
                let mut contact_crossed = vec![false; rec_contacts.len()];
                meeting::each(&rec_contacts, &taps, 0, |c, t| {
                    if rec_contacts[c].overlaps(&taps[t])
                        && let Some(inst) = rec_holders[c]
                        && (tap_holders[t] != Some(inst) || tap_crossed[t])
                    {
                        contact_crossed[c] = true;
                    }
                });
                let contact_holders: Vec<Option<usize>> = rec_holders
                    .into_iter()
                    .zip(contact_crossed)
                    .map(|(h, crossed)| if crossed { None } else { h })
                    .collect();
                let mut well_region_holders: HashMap<usize, Option<usize>> = HashMap::new();
                if !wells.is_empty() {
                    for group in geometry::regions(&wells) {
                        let mut merged: Option<Option<usize>> = None;
                        for &w in &group {
                            holders::merge_holder(&mut merged, well_holders[w]);
                        }
                        well_region_holders.insert(group[0], merged.flatten());
                    }
                }
                let mut child_wells: HashMap<usize, Vec<Rect>> = HashMap::new();
                for (w_rect, &h) in wells.iter().zip(&well_holders) {
                    if let Some(inst_idx) = h {
                        child_wells.entry(inst_idx).or_default().push(*w_rect);
                    }
                }
                Ok(TapProvenance {
                    contact_holders,
                    well_region_holders,
                    child_wells,
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Resolves `(inst_idx, local_device_in_holder_frame)` for a recognised
    /// MOSFET finger using its channel shape's walk serial.
    pub(crate) fn channel_holder(
        &self,
        path: &str,
        channel: &Rect,
        device: &str,
    ) -> Option<(usize, String)> {
        let serial = self.channel_serials.get(path)?.get(channel).copied()??;
        let inst_idx = self.holders.holder_of(&self.tree, serial)?;
        let rel = self.holders.relative_segments(&self.tree, inst_idx, serial);
        Some((inst_idx, signoff_items::device(&rel, device)))
    }

    /// The fingers as the butted taps read them, the top's own taps by their
    /// nets, the top's own recorded transistor rows in the top's frame, and
    /// the top's own drawn `"diff"` shapes by drawing scope.
    fn butted_inputs(&self) -> Result<ButtedInputs, Failure> {
        let fingers = butted_fingers(&self.tree, self.found()?);
        let recorded = own_transistor_rows(&self.tree)?;
        Ok((
            fingers,
            own_taps(&self.tree),
            recorded,
            own_active_shapes(&self.tree),
        ))
    }

    /// The butted taps' findings and how many devices the check holds
    /// (`butted_taps::measure`) by `hazard`: skips measuring rows when the
    /// PDK leaves the hazard unchecked.
    pub fn butted_measured(
        &self,
        hazard: &ButtedTaps,
    ) -> Result<(Vec<SignoffFinding>, usize), Failure> {
        if !matches!(
            hazard.answer,
            Some(signoff_rust_proto::ledare::butted_taps::Answer::Limits(_))
        ) {
            return Ok((Vec::new(), 0));
        }
        let (fingers, taps, recorded, active) = self.butted_inputs()?;
        butted_taps::measure(&fingers, self.package()?, &taps, &recorded, &active, hazard)
            .map_err(butted_error)
    }

    /// The butted taps' findings (`butted_taps::findings`) by `hazard`.
    pub fn butted_taps(&self, hazard: &ButtedTaps) -> Result<Vec<SignoffFinding>, Failure> {
        Ok(self.butted_measured(hazard)?.0)
    }

    /// How many devices of the block the butted taps hold
    /// (`butted_taps::held`).
    pub fn butted_held(&self) -> Result<usize, Failure> {
        let (fingers, taps, recorded, active) = self.butted_inputs()?;
        butted_taps::held(&fingers, self.package()?, &taps, &recorded, &active)
            .map_err(butted_error)
    }

    /// The rows' outer ends that the butted taps hold (`butted_taps::ends`),
    /// each with whether a tap butts it, which the check's tests read.
    pub fn butted_ends(&self) -> Result<Vec<butted_taps::End>, Failure> {
        let (fingers, taps, recorded, active) = self.butted_inputs()?;
        butted_taps::ends(&fingers, self.package()?, &taps, &recorded, &active)
            .map_err(butted_error)
    }
}

/// The fingers as the butted taps read them, the top's own taps by their
/// nets, the top's own recorded transistor rows, and the top's own drawn
/// `"diff"` shapes by drawing scope.
type ButtedInputs = (
    Vec<butted_taps::Finger>,
    Vec<(String, Rect)>,
    Vec<butted_taps::RecordedRow>,
    Vec<(String, Rect)>,
);

fn butted_error(e: butted_taps::Error) -> Failure {
    match e {
        butted_taps::Error::Missing(name) => Failure::NoModule(name),
        butted_taps::Error::Ambiguous(message) => Failure::Rebuild(message),
    }
}

/// The words of a gate's direction, fingers.py's `Direction`.
pub fn direction_word(direction: fingers::Direction) -> &'static str {
    match direction {
        fingers::Direction::X => "x",
        fingers::Direction::Y => "y",
    }
}

/// A channel's side by fingers.py's `Side`.
pub fn side_word(side: fingers::Side) -> &'static str {
    match side {
        fingers::Side::Left => "left",
        fingers::Side::Right => "right",
        fingers::Side::Bottom => "bottom",
        fingers::Side::Top => "top",
    }
}

/// The words of how a channel lies against the n-wells, geometry.py's
/// `Within`.
pub fn within_word(within: geometry::Within) -> &'static str {
    match within {
        geometry::Within::In => "in",
        geometry::Within::Out => "out",
        geometry::Within::Across => "across",
    }
}

/// `found` as the butted taps read them, with each own finger's drawing
/// scope from its channel shape in `tree`'s top cell.
fn butted_fingers(tree: &Tree, found: &[Found]) -> Vec<butted_taps::Finger> {
    let geometry = tree.geometry(0);
    let mut own_channels: Vec<(Rect, &str)> = geometry
        .shapes
        .iter()
        .zip(&tree.cells()[0].rects)
        .filter(|(s, _)| s.layer == "diff" && s.net.is_empty())
        .map(|(s, &r)| (r, s.scope.as_str()))
        .collect();
    own_channels.sort_by_key(|(r, _)| (r.y0, r.x0));
    let mut own_at = 0usize;
    found
        .iter()
        .map(|f| {
            let scope = if f.path.is_empty() {
                let matched = own_channels.get(own_at).filter(|(r, _)| *r == f.channel);
                debug_assert!(matched.is_some(), "own finger channel order matches tree");
                own_at += 1;
                matched.map_or("", |&(_, s)| s).to_string()
            } else {
                String::new()
            };
            butted_taps::Finger {
                path: f.path.clone(),
                scope,
                device: f.device.clone(),
                direction: direction_word(f.direction).to_string(),
                channel: f.channel,
                diffusion: f.diffusion,
            }
        })
        .collect()
}

/// The top's own taps, by their nets, in its shapes' order.
fn own_taps(tree: &Tree) -> Vec<(String, Rect)> {
    tree.geometry(0)
        .shapes
        .iter()
        .zip(&tree.cells()[0].rects)
        .filter(|(s, _)| s.layer == "tap")
        .map(|(s, r)| (s.net.clone(), *r))
        .collect()
}

/// The top's own drawn active (`"diff"`) shapes, each with its drawing scope.
fn own_active_shapes(tree: &Tree) -> Vec<(String, Rect)> {
    tree.geometry(0)
        .shapes
        .iter()
        .zip(&tree.cells()[0].rects)
        .filter(|(s, _)| s.layer == "diff")
        .map(|(s, r)| (s.scope.clone(), *r))
        .collect()
}

fn recorded_row(
    scope: String,
    active: Rect,
    direction: &'static str,
    row: &cell_rust_proto::ledare::TransistorRow,
) -> butted_taps::RecordedRow {
    let mut devices: Vec<String> = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for g in row.groups.iter().chain(&row.images) {
        if seen.insert(g.device.as_str()) {
            devices.push(g.device.clone());
        }
    }
    let has_dummies = (!devices.is_empty()).then_some(row.dummies > 0);
    butted_taps::RecordedRow {
        scope,
        active,
        direction: Some(direction),
        devices,
        has_dummies,
    }
}

/// The top cell's own recorded transistor rows, its own and its flattened
/// subcells', each placed in the top cell's frame with its drawing scope,
/// direction, and plan (keeping the last entry per subcell path in
/// first-seen order, as `sources::parts_of` reads them).
fn own_transistor_rows(tree: &Tree) -> Result<Vec<butted_taps::RecordedRow>, Failure> {
    let geometry = tree.geometry(0);
    let mut rows: Vec<butted_taps::RecordedRow> = geometry
        .transistor_rows
        .iter()
        .map(|row| {
            recorded_row(
                String::new(),
                cell_tree::rect(row.active.as_option()),
                "y",
                row,
            )
        })
        .collect();
    let mut by_path: HashMap<&str, usize> = HashMap::new();
    let mut order: Vec<&str> = Vec::new();
    for (k, scope) in geometry.subcells.iter().enumerate() {
        if by_path.insert(&scope.path, k).is_none() {
            order.push(&scope.path);
        }
    }
    for path in order {
        let scope = &geometry.subcells[by_path[path]];
        let placement = geometry::Transform {
            x: scope.x,
            y: scope.y,
            rotation: scope.rotation,
            mirror: scope.mirror,
        };
        let direction = if scope.rotation.rem_euclid(180) == 90 {
            "x"
        } else {
            "y"
        };
        for row in &scope.transistor_rows {
            let active = cell_tree::rect(row.active.as_option());
            let placed = placement.checked_rect(&active).ok_or(Failure::Overflow)?;
            rows.push(recorded_row(scope.path.clone(), placed, direction, row));
        }
    }
    Ok(rows)
}

/// `run`'s tap distance, of a transistor of `class`, against what `tech`'s
/// rules allow at its space to an n-well in `distances` (the old taps.py's
/// `measure`): the limit, then the furthest point.
fn measure(
    tech: &Tech,
    distances: &Distances,
    run: &Rect,
    class: &str,
) -> Result<tap_distance::Measured, TapError<Empty>> {
    let limit = taps::limit(tech, distances, run, class)?;
    let far = distances.furthest(run);
    Ok(tap_distance::Measured {
        distance: far.distance,
        x: far.x,
        y: far.y,
        limit: limit.allowed,
        well_space: limit.space.map(|(space, _)| space),
        within: limit.space.map(|(_, within)| within),
    })
}

/// The tap contacts' findings of `fingers` and `contacts`, given as data,
/// each with its region, by `hazard`, of every region with `every`.
pub fn tap_contacts_of(
    fingers: &[tap_contacts::Finger],
    contacts: &[(Rect, Option<usize>)],
    hazard: &TapContacts,
    every: bool,
) -> Vec<SignoffFinding> {
    tap_contacts::findings(fingers, contacts, hazard, every)
}

/// The tap distance's findings of `fingers`, given as data, of the devices
/// of `cells` and `package`, each run measured by `measure`, with the
/// hazard's `source` and `guideline`, after its answer: none where there
/// is no finger; else the classes, a cell placed within itself refused
/// before any run is measured, then the runs. Each is of its device
/// (`devices`), but a dummy that a cell reports and the circuit doesn't
/// have (`tap_distance::findings_of`).
pub fn tap_distance_of(
    fingers: &[tap_distance::Finger],
    cells: &tap_distance::Cells,
    package: &Package,
    measure: impl FnMut(&Rect, &str) -> Result<tap_distance::Measured, TapError<Empty>>,
    source: &str,
    guideline: bool,
) -> Result<Vec<SignoffFinding>, Failure> {
    if fingers.is_empty() {
        return Ok(Vec::new());
    }
    let devices = tap_distance::devices(cells, package).map_err(|_| Failure::Cycle)?;
    tap_distance::findings_of(
        fingers,
        &devices.classes,
        &devices.drawn,
        measure,
        source,
        guideline,
    )
    .map_err(|e| match e {
        tap_distance::Error::Missing(path, device) => Failure::Missing(path, device),
        tap_distance::Error::ZeroDivision => Failure::ZeroDivision,
        tap_distance::Error::Measure(TapError::Tech(error)) => Failure::Tech(error),
        tap_distance::Error::Measure(TapError::WellSpace(empty)) => Failure::Empty(empty),
    })
}

/// The contact coverage's figure of a layer, against which its items'
/// values are ranked, with its unit and its words.
struct Ranking<'h> {
    limit: f64,
    unit: &'static str,
    context: String,
    hazard: &'h ContactCoverage,
}

/// Per-shape metadata parallel to `Reading::items_with_meta`'s rectangles.
struct CoverageShapeMeta {
    holder: Option<usize>,
    serial: u64,
    local_net: String,
}

/// Builds `ContactCoveragePart`s for one item's selected runs, carrying each
/// disconnected run's own segment sub-rectangles, bounding cut rectangles,
/// beside channel rectangles, and exact doubled diffusion span in the holder's
/// coordinate frame.
#[allow(clippy::too_many_arguments)]
fn coverage_parts(
    tree: &Tree,
    holders: &holders::TopInstances,
    child_nets: &mut holders::ChildNets<'_>,
    layer_name: &str,
    item: &str,
    by_squares: bool,
    limit_nm: i64,
    limit_squares: f64,
    rects: &[Rect],
    meta: &[CoverageShapeMeta],
    runs: &[&contact_coverage::DetailedRun],
) -> Vec<FindingPart> {
    type RectKeys = Vec<(i64, i64, i64, i64)>;
    type PartKey = (String, String, RectKeys, RectKeys, RectKeys, RectKeys);
    struct BestPart {
        inst: Option<usize>,
        shapes: Vec<Rect>,
        segments: Vec<Rect>,
        cuts: Vec<Rect>,
        channels: Vec<Rect>,
        span_half_nm: Option<i64>,
        run: contact_coverage::Run,
        key: f64,
    }
    let limit_half_nm = limit_nm.checked_mul(2);
    let mut best_by_key: BTreeMap<PartKey, BestPart> = BTreeMap::new();
    for dr in runs {
        let exact_half_ok = by_squares || (dr.span_half_nm.is_some() && limit_half_nm.is_some());
        let candidate = dr.holder.filter(|_| exact_half_ok).and_then(|inst_idx| {
            let inv = holders.inverse(tree, inst_idx)?;
            let cell = holders.cell_of(tree, inst_idx);
            let mut local_net: Option<String> = None;
            let mut local_rects: Vec<Rect> = Vec::with_capacity(dr.shapes.len());
            for &s_idx in &dr.shapes {
                let m = &meta[s_idx];
                let rel_path = holders.relative_path(tree, inst_idx, m.serial);
                let resolved = child_nets.net(cell, &rel_path, &m.local_net);
                match &local_net {
                    None => local_net = Some(resolved),
                    Some(prev) if *prev != resolved => return None,
                    Some(_) => {}
                }
                local_rects.push(inv.checked_rect(&rects[s_idx])?);
            }
            let local_net = local_net?;
            let local_segments: Option<Vec<Rect>> =
                dr.segments.iter().map(|r| inv.checked_rect(r)).collect();
            let local_cuts: Option<Vec<Rect>> =
                dr.cuts.iter().map(|r| inv.checked_rect(r)).collect();
            let local_channels: Option<Vec<Rect>> =
                dr.channels.iter().map(|r| inv.checked_rect(r)).collect();
            Some((
                inst_idx,
                signoff_checks::item_keys::format_net_layer(&local_net, layer_name),
                local_rects,
                local_segments?,
                local_cuts?,
                local_channels?,
            ))
        });
        let (inst, instance, local_item, mut part_rects, mut part_segs, mut part_cuts, mut part_ch) =
            match candidate {
                Some((inst_idx, local_item, local_rects, local_segs, local_cuts, local_ch)) => (
                    Some(inst_idx),
                    holders.instance_name(tree, inst_idx).to_owned(),
                    local_item,
                    local_rects,
                    local_segs,
                    local_cuts,
                    local_ch,
                ),
                None => (
                    None,
                    String::new(),
                    item.to_owned(),
                    dr.shapes.iter().map(|&s| rects[s]).collect(),
                    dr.segments.clone(),
                    dr.cuts.clone(),
                    dr.channels.clone(),
                ),
            };
        for list in [
            &mut part_rects,
            &mut part_segs,
            &mut part_cuts,
            &mut part_ch,
        ] {
            list.sort_by_key(holders::rect_key);
            list.dedup();
        }
        let rect_keys: RectKeys = part_rects.iter().map(holders::rect_key).collect();
        let seg_keys: RectKeys = part_segs.iter().map(holders::rect_key).collect();
        let cut_keys: RectKeys = part_cuts.iter().map(holders::rect_key).collect();
        let ch_keys: RectKeys = part_ch.iter().map(holders::rect_key).collect();
        let metric = if by_squares {
            dr.run.squares
        } else {
            dr.run.length
        };
        let key = (instance, local_item, seg_keys, cut_keys, ch_keys, rect_keys);
        match best_by_key.get_mut(&key) {
            Some(existing) if existing.key >= metric => {}
            Some(existing) => {
                existing.run = dr.run;
                existing.span_half_nm = dr.span_half_nm;
                existing.key = metric;
            }
            None => {
                best_by_key.insert(
                    key,
                    BestPart {
                        inst,
                        shapes: part_rects,
                        segments: part_segs,
                        cuts: part_cuts,
                        channels: part_ch,
                        span_half_nm: dr.span_half_nm,
                        run: dr.run,
                        key: metric,
                    },
                );
            }
        }
    }
    best_by_key
        .into_iter()
        .map(|((instance, local_item, ..), best)| {
            let (span_half_nm, limit_half_nm) = if by_squares {
                (0, 0)
            } else {
                match (best.span_half_nm, limit_half_nm) {
                    (Some(span), Some(limit)) => (span, limit),
                    _ => (0, 0),
                }
            };
            FindingPart {
                instance,
                local_item,
                transform: best
                    .inst
                    .map(|inst_idx| holders.proto_transform(tree, inst_idx))
                    .into(),
                detail: Some(finding_part::Detail::ContactCoverage(Box::new(
                    ContactCoveragePart {
                        layer: layer_name.to_owned(),
                        shapes: best.shapes.iter().map(proto_rect).collect(),
                        by_squares,
                        span_half_nm,
                        limit_half_nm,
                        squares: if by_squares { best.run.squares } else { 0.0 },
                        limit_squares: if by_squares { limit_squares } else { 0.0 },
                        segments: best.segments.iter().map(proto_rect).collect(),
                        cuts: best.cuts.iter().map(proto_rect).collect(),
                        channels: best.channels.iter().map(proto_rect).collect(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }
        })
        .collect()
}

/// As [`ranked`], attaching `ContactCoveragePart`s to each emitted finding so
/// failing runs from different holders never hide one another.
#[allow(clippy::too_many_arguments)]
fn ranked_with_parts(
    tree: &Tree,
    holders: &holders::TopInstances,
    child_nets: &mut holders::ChildNets<'_>,
    layer_name: &str,
    by_squares: bool,
    limit_nm: i64,
    limit_squares: f64,
    layer_items: &[(String, Vec<Rect>)],
    item_meta: &[Vec<CoverageShapeMeta>],
    measured: Vec<contact_coverage::MeasuredItem>,
    ranking: &Ranking<'_>,
    every: bool,
) -> Result<Vec<SignoffFinding>, Failure> {
    if !measured.is_empty() && ranking.limit == 0.0 {
        return Err(Failure::ZeroDivision);
    }
    let by_item_idx: HashMap<&str, usize> = layer_items
        .iter()
        .enumerate()
        .map(|(idx, (item, _))| (item.as_str(), idx))
        .collect();
    let mut entries: Vec<(SignoffFinding, contact_coverage::MeasuredItem)> = measured
        .into_iter()
        .map(|m| {
            let finding = SignoffFinding {
                hazard: "contact_coverage".to_string(),
                item: m.item.clone(),
                x_um: Some(m.widest.x / 1000.0),
                y_um: Some(m.widest.y / 1000.0),
                value: m.value,
                limit: ranking.limit,
                ratio: m.value / ranking.limit,
                unit: ranking.unit.to_string(),
                source: ranking.hazard.source.clone(),
                guideline: ranking.hazard.guideline,
                context: ranking.context.clone(),
                ..Default::default()
            };
            (finding, m)
        })
        .collect();
    entries.sort_by(|(a, _), (b, _)| {
        if a.ratio.is_nan() || b.ratio.is_nan() {
            return std::cmp::Ordering::Equal;
        }
        (-a.ratio)
            .partial_cmp(&-b.ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.item.cmp(&b.item))
    });
    let kept: Vec<(SignoffFinding, contact_coverage::MeasuredItem)> = if every {
        entries
    } else {
        let falling: Vec<_> = entries
            .iter()
            .filter(|(f, _)| f.ratio > 1.0)
            .cloned()
            .collect();
        if falling.is_empty() {
            entries.into_iter().take(1).collect()
        } else {
            falling
        }
    };
    let mut out = Vec::with_capacity(kept.len());
    for (mut finding, m) in kept {
        let idx = by_item_idx[finding.item.as_str()];
        let rects = &layer_items[idx].1;
        let meta = &item_meta[idx];
        let failing = finding.ratio > 1.0;
        let selected: Vec<&contact_coverage::DetailedRun> = if failing {
            m.runs
                .iter()
                .filter(|dr| {
                    let v = if by_squares {
                        dr.run.squares
                    } else {
                        dr.run.length / 1000.0
                    };
                    v / ranking.limit > 1.0
                })
                .collect()
        } else if every {
            m.runs.iter().collect()
        } else {
            // Single nearest passing finding: attach its worst run.
            let key = |r: &contact_coverage::Run| if by_squares { r.squares } else { r.length };
            let mut widest: Option<&contact_coverage::DetailedRun> = None;
            for dr in &m.runs {
                if widest.is_none_or(|w| key(&dr.run) > key(&w.run)) {
                    widest = Some(dr);
                }
            }
            widest.into_iter().collect()
        };
        finding.parts = coverage_parts(
            tree,
            holders,
            child_nets,
            layer_name,
            &finding.item,
            by_squares,
            limit_nm,
            limit_squares,
            rects,
            meta,
            &selected,
        );
        out.push(finding);
    }
    Ok(out)
}

/// The findings of `measured`, each item's widest stretch and its value,
/// against `ranking`'s limit (the contact coverage's Python's `_ranked`): those that
/// fall short, worst first, or the one that comes nearest, or, with
/// `every`, each, worst first. A limit of 0 is the Python's float division
/// by zero, where an item is measured. Ranked by ratio, the greatest first,
/// then by item, as Python's sort of `(-ratio, item)` ranks them: of a NaN
/// limit, which makes every ratio NaN, each before none, in the items'
/// order, as Python's comparisons of NaNs, all false, keep it.
#[cfg(test)]
fn ranked(
    measured: Vec<(String, contact_coverage::Run, f64)>,
    ranking: &Ranking<'_>,
    every: bool,
) -> Result<Vec<SignoffFinding>, Failure> {
    if !measured.is_empty() && ranking.limit == 0.0 {
        return Err(Failure::ZeroDivision);
    }
    let mut found: Vec<SignoffFinding> = measured
        .into_iter()
        .map(|(item, run, value)| SignoffFinding {
            hazard: "contact_coverage".to_string(),
            item,
            x_um: Some(run.x / 1000.0),
            y_um: Some(run.y / 1000.0),
            value,
            limit: ranking.limit,
            ratio: value / ranking.limit,
            unit: ranking.unit.to_string(),
            source: ranking.hazard.source.clone(),
            guideline: ranking.hazard.guideline,
            context: ranking.context.clone(),
            ..Default::default()
        })
        .collect();
    found.sort_by(|a, b| {
        if a.ratio.is_nan() || b.ratio.is_nan() {
            return std::cmp::Ordering::Equal;
        }
        (-a.ratio)
            .partial_cmp(&-b.ratio)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.item.cmp(&b.item))
    });
    if every {
        return Ok(found);
    }
    let falling: Vec<SignoffFinding> = found.iter().filter(|f| f.ratio > 1.0).cloned().collect();
    if falling.is_empty() {
        found.truncate(1);
        Ok(found)
    } else {
        Ok(falling)
    }
}

/// What the cells' drawings state of single cuts, as the crate
/// `redundant_cuts` reads it (the redundant cuts' Python's `_stated`).
type Said = redundant_cuts::Statements;

/// A visit of the statements' walk: its cell, the instance that placed it,
/// by its parent's place and its own among the parent's instances, and its
/// transform, none at the top; its next instance; whether its path is
/// empty; and whether its path may be another visit's, as a name on it
/// holds a "/" or it is empty below the top.
struct Visit {
    cell: usize,
    name: Option<(usize, usize)>,
    transform: Option<geometry::Transform>,
    next: usize,
    empty: bool,
    shared: bool,
    serial: u64,
}

/// The paths of shapes flat, each held once for the shapes that share its
/// text, as `Cell.flat` gives them in runs, the top's own "" among them.
#[derive(Default)]
struct Paths {
    last: Option<(std::rc::Rc<str>, Arc<str>)>,
}

impl Paths {
    fn of(&mut self, path: &std::rc::Rc<str>) -> Arc<str> {
        if let Some((of, held)) = &self.last
            && (std::rc::Rc::ptr_eq(of, path) || **of == **path)
        {
            return held.clone();
        }
        #[cfg(test)]
        PATHS.with(|made| made.set(made.get() + 1));
        let held: Arc<str> = Arc::from(&**path);
        self.last = Some((path.clone(), held.clone()));
        held
    }
}

#[cfg(test)]
thread_local! {
    /// The paths that the walks of the shapes made, the shapes that a check
    /// of the conductors kept, and the bytes of the paths that the
    /// statements' walk made, for the count tests.
    static PATHS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static KEPT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PATH_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// The cells that the walks of the boxes bounded.
    static BOUNDED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A shape of the cell flat, as `Cell.flat` gives it: its path, its cell's
/// place among the cells made and its shape's among the cell's, its
/// rectangle where it is, and the placement that it is in, by the walk's
/// count of its entries (`cell_tree::Flat::serial`).
struct Placed {
    path: Arc<str>,
    cell: usize,
    shape: usize,
    rect: Rect,
    serial: u64,
}

impl Placed {
    fn message<'t>(&self, tree: &'t Tree) -> &'t cell_rust_proto::ledare::Shape {
        &tree.geometry(self.cell).shapes[self.shape]
    }
}

/// The cell's shapes flat on the layers that a check reads, and each
/// layer's, by their places among them, in their order, as the contact
/// coverage and the redundant cuts read `Cell.flat` by layer.
struct Shapes {
    flat: Vec<Placed>,
    by_layer: HashMap<String, Vec<usize>>,
}

type GroupedCoverageShapes = (Vec<(String, Vec<Rect>)>, Vec<Vec<CoverageShapeMeta>>);

/// What a check of the cells' conductors reads: the tree, its shapes flat
/// and its nets as cell.py's `Nets` names them, made for the check, as its
/// module made them.
struct Reading<'c> {
    tree: &'c Tree,
    shapes: Shapes,
    nets: Nets,
}

impl Reading<'_> {
    /// The places among the flat shapes of `layer`'s, in their order.
    fn on(&self, layer: &str) -> &[usize] {
        self.shapes.by_layer.get(layer).map_or(&[], Vec::as_slice)
    }

    fn shape(&self, k: usize) -> &Placed {
        &self.shapes.flat[k]
    }

    /// The rectangles and direct holders of the layers of `cuts`, each cut's in
    /// the descriptor's order, each layer's in the flat order.
    fn cut_rects_with_holders<'c>(
        &self,
        holders: &holders::TopInstances,
        cuts: impl Iterator<Item = &'c str>,
    ) -> (Vec<Rect>, Vec<Option<usize>>) {
        let mut rects = Vec::new();
        let mut cut_holders = Vec::new();
        for name in cuts {
            for &k in self.on(name) {
                let s = self.shape(k);
                rects.push(s.rect);
                cut_holders.push(holders.holder_of(self.tree, s.serial));
            }
        }
        (rects, cut_holders)
    }

    /// Each net's shapes of `shapes`, places among the flat shapes, on
    /// `layer`, by the net and the layer as an item names them, in the order
    /// of their first (the contact coverage's Python's `_items`), alongside
    /// parallel per-shape holder/serial/local-net metadata.
    fn items_with_meta(
        &self,
        holders: &holders::TopInstances,
        layer: &str,
        shapes: impl Iterator<Item = usize>,
    ) -> GroupedCoverageShapes {
        let mut at: HashMap<String, usize> = HashMap::new();
        let mut found: Vec<(String, Vec<Rect>)> = Vec::new();
        let mut meta: Vec<Vec<CoverageShapeMeta>> = Vec::new();
        for k in shapes {
            let shape = self.shape(k);
            let local_net = &shape.message(self.tree).net;
            let item = signoff_checks::item_keys::format_net_layer(
                &self.nets.net(&shape.path, local_net),
                layer,
            );
            let place = *at.entry(item.clone()).or_insert_with(|| {
                found.push((item, Vec::new()));
                meta.push(Vec::new());
                found.len() - 1
            });
            found[place].1.push(shape.rect);
            meta[place].push(CoverageShapeMeta {
                holder: holders.holder_of(self.tree, shape.serial),
                serial: shape.serial,
                local_net: local_net.clone(),
            });
        }
        (found, meta)
    }

    /// What the crate `redundant_cuts` reads of each cut layer of `held`
    /// (the redundant cuts' Python's `_layers`): its name, the layers that it joins
    /// below and above, its cuts, each by its path, its drawing's scope, its
    /// rectangle and its net as its cell names it and as the nets name it,
    /// and, where any is drawn, the conductors of each layer below and
    /// above; a cut layer that the rules don't have refused at its turn.
    fn cut_layers(
        &self,
        holders: &holders::TopInstances,
        tech: &Tech,
        held: &[String],
    ) -> Result<Vec<redundant_cuts::Layer>, Failure> {
        let nets = &self.nets;
        let shapes = |layer: &str| -> (Vec<(Rect, String)>, Vec<Option<usize>>) {
            let indices = self.on(layer);
            let mut rects = Vec::with_capacity(indices.len());
            let mut shape_holders = Vec::with_capacity(indices.len());
            for &k in indices {
                let shape = self.shape(k);
                let net = &shape.message(self.tree).net;
                let named = if net.is_empty() {
                    String::new()
                } else {
                    nets.net(&shape.path, net)
                };
                rects.push((shape.rect, named));
                shape_holders.push(holders.holder_of(self.tree, shape.serial));
            }
            (rects, shape_holders)
        };
        let mut layers = Vec::new();
        for name in held {
            let cut = tech.cut(name)?;
            let drawn = self.on(name);
            let cuts = drawn
                .iter()
                .map(|&k| {
                    let shape = self.shape(k);
                    let message = shape.message(self.tree);
                    redundant_cuts::Cut {
                        path: shape.path.to_string(),
                        cell: self.tree.message(shape.cell).name.clone(),
                        scope: message.scope.clone(),
                        rect: shape.rect,
                        net: message.net.clone(),
                        named: nets.net(&shape.path, &message.net),
                        serial: shape.serial,
                        holder: holders.holder_of(self.tree, shape.serial),
                    }
                })
                .collect();
            let (lows, highs, low_holders, high_holders) = if drawn.is_empty() {
                (Vec::new(), Vec::new(), Vec::new(), Vec::new())
            } else {
                let mut lows = Vec::with_capacity(cut.below.len());
                let mut low_holders = Vec::with_capacity(cut.below.len());
                for l in &cut.below {
                    let (r, h) = shapes(l);
                    lows.push((l.clone(), r));
                    low_holders.push((l.clone(), h));
                }
                let (highs, high_holders) = shapes(&cut.above);
                (lows, highs, low_holders, high_holders)
            };
            layers.push(redundant_cuts::Layer {
                name: name.clone(),
                below: cut.below.clone(),
                above: cut.above.clone(),
                cuts,
                lows,
                highs,
                low_holders,
                high_holders,
            });
        }
        Ok(layers)
    }
}

impl Cells {
    /// The cell's shapes flat on `layers`, by layer, read for a check of
    /// its conductors, by their places among themselves, each layer's in the
    /// flat order, as its module read `Cell.flat` by layer: no other layer's
    /// kept, nor kept past the check.
    fn shapes_of(&self, layers: Option<&HashSet<&str>>) -> Result<Shapes, Failure> {
        let mut flat = Vec::new();
        let mut by_layer: HashMap<String, Vec<usize>> = HashMap::new();
        let mut paths = Paths::default();
        for shape in self.tree.flat(0) {
            let shape = shape?;
            let layer = &shape.message(&self.tree).layer;
            if layers.is_some_and(|layers| !layers.contains(layer.as_str())) {
                continue;
            }
            by_layer.entry(layer.clone()).or_default().push(flat.len());
            flat.push(Placed {
                path: paths.of(&shape.path),
                cell: shape.cell,
                shape: shape.shape,
                rect: shape.rect,
                serial: shape.serial,
            });
        }
        #[cfg(test)]
        KEPT.with(|kept| kept.set(flat.len()));
        Ok(Shapes { flat, by_layer })
    }

    /// What a check of the conductors reads of `layers`, its nets made for
    /// it.
    fn reading(&self, layers: Option<&HashSet<&str>>) -> Result<Reading<'_>, Failure> {
        let package = self.package()?;
        Ok(Reading {
            tree: &self.tree,
            shapes: self.shapes_of(layers)?,
            nets: Nets::new(&self.tree, 0, package),
        })
    }
}

impl Cells {
    /// The contact coverage's findings (the contact coverage's Python's `findings`)
    /// by `hazard`, on the descriptor's cuts: of the sources and drains,
    /// then of each conductor that the figures name; of every item with
    /// `every`. With `recorded`, where the sources' and drains' figure is
    /// Ledare's estimate, whose subject is how a contacted region is fed
    /// along its width, the regions that the rows record as drawn without
    /// a contact are left out before the shapes are read by net, each
    /// shape of a region's net within its area among its own placement's
    /// shapes of its scope, however the cell tiles it (`uncontacted_regions`), as no
    /// contact feeds them: a region drawn without a contact that no record
    /// lists, another cell's shape over a recorded region among them, is read
    /// as any other.
    pub fn contact_coverage(
        &self,
        hazard: &ContactCoverage,
        every: bool,
        recorded: bool,
    ) -> Result<Vec<SignoffFinding>, Failure> {
        use signoff_rust_proto::ledare::contact_coverage::Answer;
        let Some(Answer::Limits(rules)) = &hazard.answer else {
            return Ok(Vec::new());
        };
        let cuts = &self.tech.pdk().layout.cuts;
        // Diffusion and its contacts, and each conductor that the figures
        // name and the cuts below and above it.
        let mut layers: HashSet<&str> = HashSet::from(["diff"]);
        for cut in cuts {
            let touches = |layer: &str| cut.below.iter().any(|b| b == layer) || cut.above == layer;
            if cut.below.iter().any(|b| b == "diff")
                || rules.conductors.iter().any(|c| touches(&c.layer))
            {
                layers.insert(&cut.name);
            }
        }
        layers.extend(rules.conductors.iter().map(|c| c.layer.as_str()));
        let skipped = if recorded {
            self.uncontacted_regions()?
        } else {
            Vec::new()
        };
        let reading = self.reading(Some(&layers))?;
        let mut child_nets = holders::ChildNets::new(&self.tree, self.package()?);
        let mut found = Vec::new();
        let diff = reading.on("diff");
        let net_of = |k: usize| reading.shape(k).message(&self.tree).net.is_empty();
        // A shape of a recorded region's own placement of its cell and its
        // scope, of its net, within its area, however the cell tiles the
        // region, is of the region; a shape of another cell, of another
        // placement of the same cell or of another scope never is, whatever
        // its net's name.
        let recorded_region = |k: usize| {
            let shape = reading.shape(k);
            let message = shape.message(&self.tree);
            skipped.iter().any(|r| {
                r.serial == shape.serial
                    && r.cell == shape.cell
                    && r.scope == message.scope
                    && r.net == message.net
                    && r.area.contains(&shape.rect)
            })
        };
        let sources: Vec<usize> = diff
            .iter()
            .copied()
            .filter(|&k| !net_of(k) && !recorded_region(k))
            .collect();
        if !sources.is_empty() {
            let mut channels = Vec::new();
            let mut channel_holders = Vec::new();
            for &k in diff {
                if net_of(k) {
                    let s = reading.shape(k);
                    channels.push(s.rect);
                    channel_holders.push(self.holders.holder_of(&self.tree, s.serial));
                }
            }
            let (items, item_meta) =
                reading.items_with_meta(&self.holders, "diff", sources.into_iter());
            let (cut_rects, cut_holders) = reading.cut_rects_with_holders(
                &self.holders,
                cuts.iter()
                    .filter(|c| c.below.iter().any(|b| b == "diff"))
                    .map(|c| c.name.as_str()),
            );
            let layer_holders = contact_coverage::Holders {
                items: item_meta
                    .iter()
                    .map(|m| m.iter().map(|s| s.holder).collect())
                    .collect(),
                cuts: cut_holders,
                channels: Some(channel_holders),
            };
            let layer = contact_coverage::Layer {
                items,
                cuts: cut_rects,
                channels: Some(channels),
                by_squares: false,
            };
            let ranking = Ranking {
                limit: python_format::true_divide(rules.diffusion_without_contact_nm, 1000),
                unit: "um",
                context: String::new(),
                hazard,
            };
            let measured = contact_coverage::measured_runs(&layer, Some(&layer_holders));
            found.extend(ranked_with_parts(
                &self.tree,
                &self.holders,
                &mut child_nets,
                "diff",
                false,
                rules.diffusion_without_contact_nm,
                0.0,
                &layer.items,
                &item_meta,
                measured,
                &ranking,
                every,
            )?);
        }
        for conductor in &rules.conductors {
            let name = conductor.layer.as_str();
            let (items, item_meta) =
                reading.items_with_meta(&self.holders, name, reading.on(name).iter().copied());
            let (cut_rects, cut_holders) = reading.cut_rects_with_holders(
                &self.holders,
                cuts.iter()
                    .filter(|c| c.below.iter().any(|b| b == name) || c.above == name)
                    .map(|c| c.name.as_str()),
            );
            let layer_holders = contact_coverage::Holders {
                items: item_meta
                    .iter()
                    .map(|m| m.iter().map(|s| s.holder).collect())
                    .collect(),
                cuts: cut_holders,
                channels: None,
            };
            let layer = contact_coverage::Layer {
                items,
                cuts: cut_rects,
                channels: None,
                by_squares: true,
            };
            let ranking = Ranking {
                limit: conductor.at_most_squares,
                unit: "squares",
                context: format!("over the {name}'s width"),
                hazard,
            };
            let measured = contact_coverage::measured_runs(&layer, Some(&layer_holders));
            found.extend(ranked_with_parts(
                &self.tree,
                &self.holders,
                &mut child_nets,
                name,
                true,
                0,
                conductor.at_most_squares,
                &layer.items,
                &item_meta,
                measured,
                &ranking,
                every,
            )?);
        }
        Ok(found)
    }

    /// What the cells' drawings state of single cuts (the redundant cuts' Python's
    /// `_stated`): by each cell's path and each drawing's scope, the nets
    /// that the drawing states keep single cuts at every connection, each
    /// with the statement's reason; and the cuts that the vias that its
    /// statements name drew, where they are in the top, each moved by its
    /// drawing's frame and then by each placement from its own cell's up,
    /// as `Cell.flat` moves a shape, a move past 64 bits refused there; the
    /// cells walked from the top down, depth first, on a stack of their own.
    ///
    /// A drawing that states none is kept as none, where the Python kept an
    /// empty dict, as a cut's path and scope that hold none read as none;
    /// but it clears what an earlier visit of the same path stated, as the
    /// Python's later dict replaced the earlier. A frame holds no path: a
    /// path's text is made only where a drawing states one, a named via's
    /// cut needs it, or the path may be another visit's, so that a deep
    /// chain that states nothing makes none.
    fn statements(&self) -> Result<Said, Failure> {
        let mut said = Said::default();
        said.origins.tracked = true;
        let mut next_serial = 0u64;
        let mut frames = vec![Visit {
            cell: 0,
            name: None,
            transform: None,
            next: 0,
            empty: true,
            shared: false,
            serial: 0,
        }];
        // The paths of what visits that may share a path stated, each of
        // which a later visit of that path may clear.
        let mut shared: HashSet<String> = HashSet::new();
        self.say(&mut said, &frames, &mut shared)?;
        while let Some(frame) = frames.last_mut() {
            let Some(instance) = self.tree.cells()[frame.cell].instances.get(frame.next) else {
                frames.pop();
                continue;
            };
            let (parent, at) = (frame.cell, frame.next);
            frame.next += 1;
            let (empty, sharing) = (frame.empty, frame.shared);
            let name = &instance.name;
            // A path is empty where its parent's is and its name is; it may
            // be another visit's where a name on it holds a "/", or it is
            // empty below the top, as "" is the top's.
            let empty = empty && name.is_empty();
            next_serial += 1;
            frames.push(Visit {
                cell: instance.cell,
                name: Some((parent, at)),
                transform: Some(instance.transform),
                next: 0,
                empty,
                shared: sharing || name.contains('/') || empty,
                serial: next_serial,
            });
            self.say(&mut said, &frames, &mut shared)?;
        }
        Ok(said)
    }

    /// The path of the last of `frames`, as `Cell.flat` names it, made of
    /// its instances' names.
    fn path_of(&self, frames: &[Visit]) -> String {
        let mut path = String::new();
        for (parent, at) in frames.iter().filter_map(|f| f.name) {
            let name = &self.tree.cells()[parent].instances[at].name;
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(name);
        }
        #[cfg(test)]
        PATH_BYTES.with(|made| made.set(made.get() + path.len()));
        path
    }

    /// What the drawings of the cell of the last of `frames` state, the
    /// cell's own then each subcell's, placed by the transforms of `frames`,
    /// the walk's down to it; `shared` the paths of what visits that may
    /// share a path stated.
    fn say(
        &self,
        said: &mut Said,
        frames: &[Visit],
        shared: &mut HashSet<String>,
    ) -> Result<(), Failure> {
        let visit = &frames[frames.len() - 1];
        let geometry = self.tree.geometry(visit.cell);
        let identity = geometry::Transform {
            x: 0,
            y: 0,
            rotation: 0,
            mirror: false,
        };
        let mut drawings = vec![(
            "",
            &geometry.single_cuts,
            &geometry.named_cuts,
            &geometry.sized_cuts,
            identity,
        )];
        for scope in &geometry.subcells {
            // The tree refused every turn of none of the four.
            let frame = geometry::Transform::checked(
                scope.x,
                scope.y,
                i64::from(scope.rotation),
                scope.mirror,
            )
            .unwrap_or(identity);
            drawings.push((
                &scope.path,
                &scope.single_cuts,
                &scope.named_cuts,
                &scope.sized_cuts,
                frame,
            ));
        }
        let mut path: Option<String> = None;
        let mut path_of =
            |cells: &Cells| -> String { path.get_or_insert_with(|| cells.path_of(frames)).clone() };
        // The cell's source layout, its drawings' statements of single cuts
        // with each named via's net where the drawing records its cut, read
        // once a cell.
        let name = self.tree.message(visit.cell).name.clone();
        if !said.sources.contains_key(&name) {
            let mut source = redundant_cuts::Source {
                procedural: geometry.procedural,
                ..Default::default()
            };
            for (scope, statements, cuts, _, _) in &drawings {
                // The rows' heads that the drawing names by their pins: a
                // name of `at` that one is, is the head's, whatever via the
                // routing names alike, which a script's host refuses.
                let heads: HashSet<&str> = cuts
                    .iter()
                    .filter(|c| c.head)
                    .map(|c| c.via.as_str())
                    .collect();
                // Each name's net, a head's of its head's records alone.
                let nets: HashMap<&str, &str> = cuts
                    .iter()
                    .filter(|c| c.head || !heads.contains(c.via.as_str()))
                    .filter_map(|c| {
                        c.cut
                            .as_option()
                            .map(|cut| (c.via.as_str(), cut.net.as_str()))
                    })
                    .collect();
                for stated in statements.iter() {
                    source.statements.push(redundant_cuts::Recorded {
                        subcell: scope.to_string(),
                        nets: stated.nets.clone(),
                        why: stated.why.clone().unwrap_or_default(),
                        at: stated
                            .at
                            .iter()
                            .map(|v| (v.clone(), nets.get(v.as_str()).map(|n| n.to_string())))
                            .collect(),
                        heads: (stated.at.iter())
                            .filter(|v| heads.contains(v.as_str()))
                            .cloned()
                            .collect(),
                    });
                }
            }
            said.sources.insert(name.clone(), source);
        }
        // Where each record's cut is in the top, moved by its drawing's frame
        // and then by each placement from its own cell's up.
        let placed = |frame: &geometry::Transform,
                      cut: Option<&cell_rust_proto::ledare::Shape>|
         -> Result<(String, Rect), Failure> {
            let mut at = frame
                .checked_rect(&cell_tree::rect(cut.and_then(|c| c.rect.as_option())))
                .ok_or(Failure::Overflow)?;
            for placed in frames.iter().rev().filter_map(|f| f.transform) {
                at = placed.checked_rect(&at).ok_or(Failure::Overflow)?;
            }
            Ok((cut.map_or("", |c| c.layer.as_str()).to_string(), at))
        };
        for (scope, statements, cuts, sized, frame) in drawings {
            let mut whole: HashMap<String, String> = HashMap::new();
            for stated in statements.iter().filter(|s| s.at.is_empty()) {
                for net in &stated.nets {
                    whole.insert(net.clone(), stated.why.clone().unwrap_or_default());
                }
            }
            if !whole.is_empty() {
                let key = (path_of(self), scope.to_string());
                if visit.shared {
                    shared.insert(key.0.clone());
                }
                let serials: HashMap<String, u64> = whole
                    .keys()
                    .map(|net| (net.clone(), visit.serial))
                    .collect();
                said.origins.stated_serial.insert(key.clone(), serials);
                said.stated.insert(key, whole);
            } else if visit.shared || !shared.is_empty() {
                let at = path_of(self);
                if visit.shared || shared.contains(&at) {
                    let key = (at, scope.to_string());
                    said.origins.stated_serial.remove(&key);
                    said.stated.remove(&key);
                }
            }
            let mut why: HashMap<&str, &str> = HashMap::new();
            for stated in statements {
                for via in &stated.at {
                    why.insert(via, stated.why.as_deref().unwrap_or(""));
                }
            }
            // A name of `at` that names a head names its records alone: a
            // via's cut recorded under it isn't covered, as a statement names
            // a head or a via, never both by one name.
            let heads: HashSet<&str> = cuts
                .iter()
                .filter(|c| c.head)
                .map(|c| c.via.as_str())
                .collect();
            for named in cuts {
                let (layer, at) = placed(&frame, named.cut.as_option())?;
                let shown = if scope.is_empty() {
                    named.via.clone()
                } else {
                    format!("{scope}/{}", named.via)
                };
                let key = (path_of(self), scope.to_string(), layer, at);
                let net = named
                    .cut
                    .as_option()
                    .map_or(String::new(), |c| c.net.clone());
                let covered = named.head || !heads.contains(named.via.as_str());
                let Some(reason) = why.get(named.via.as_str()).filter(|_| covered) else {
                    // A via that no statement names, which a finding names
                    // by its own name, with its drawing apart: the placed
                    // block's path and the subcell's.
                    let via = redundant_cuts::Via {
                        name: named.via.clone(),
                        block: key.0.clone(),
                        subcell: scope.to_string(),
                        net,
                        cell: name.clone(),
                    };
                    said.vias.entry(key).or_insert(via);
                    continue;
                };
                said.named.entry(key.clone()).or_insert_with(|| {
                    said.origins.named_serial.insert(key, visit.serial);
                    (shown, (*reason).to_string())
                });
            }
            for record in sized {
                let (layer, at) = placed(&frame, record.cut.as_option())?;
                let path = path_of(self);
                let device = if record.device.is_empty() {
                    record.device.clone()
                } else {
                    signoff_items::flat_device(&path, &record.device)
                };
                let key = (path, scope.to_string(), layer, at);
                said.sized.entry(key.clone()).or_insert_with(|| {
                    said.origins.sized_serial.insert(key, visit.serial);
                    redundant_cuts::Sized {
                        device,
                        local_device: record.device.clone(),
                        terminal: record.terminal.clone(),
                    }
                });
            }
        }
        Ok(())
    }

    /// Into `sources`, each source layout that `found` names, the mirror
    /// images of its nets under its module's symmetry, as `Layout.state`
    /// reads them (`symmetry::partial`), each net whose image is another;
    /// none where the circuit has no such module, or its symmetry is none.
    fn images(
        &self,
        found: &[redundant_cuts::Finding],
        sources: &mut BTreeMap<String, redundant_cuts::Source>,
    ) -> Result<(), Failure> {
        let cells: BTreeSet<String> = found
            .iter()
            .flat_map(|f| {
                f.vias
                    .iter()
                    .map(|v| v.cell.clone())
                    .chain(f.unnamed.iter().map(|u| u.cell.clone()))
            })
            .collect();
        if cells.is_empty() {
            return Ok(());
        }
        let package = self.package()?;
        let modules = circuit::modules::Modules::of(package);
        for cell in cells {
            let Some(source) = sources.get_mut(&cell) else {
                continue;
            };
            if let Ok(images) = circuit::symmetry::partial(&modules, &cell) {
                source.images = images
                    .into_iter()
                    .filter(|(net, image)| net != image)
                    .collect();
            }
        }
        Ok(())
    }

    /// The redundant cuts' findings (the redundant cuts' Python's `findings`) by
    /// `hazard`, read as the Python read them, the nets, the statements, then
    /// the shapes: each net and cut layer with a connection by one cut, and
    /// apart, the items whose single cuts their cells state keep them.
    pub fn redundant_cuts(
        &self,
        hazard: &RedundantCuts,
    ) -> Result<(Vec<SignoffFinding>, Vec<StatedSingleCuts>), Failure> {
        let mut findings = Vec::new();
        let mut stated = Vec::new();
        self.each_redundant(hazard, |f| findings.push(f), |s| stated.push(s))?;
        Ok((findings, stated))
    }

    /// `redundant_cuts`' findings and stated single cuts as the bytes of a
    /// `SignoffReport` that holds them alone, each written as it is made,
    /// none held but in the bytes.
    pub fn redundant_cuts_report(&self, hazard: &RedundantCuts) -> Result<Vec<u8>, Failure> {
        let mut findings = Vec::new();
        let mut stated = Vec::new();
        self.each_redundant(
            hazard,
            |f| written(&mut findings, FINDINGS_FIELD, &f),
            |s| written(&mut stated, STATED_FIELD, &s),
        )?;
        findings.extend(stated);
        Ok(findings)
    }

    /// `redundant_cuts`, each finding handed to `finding` and each stated
    /// single cut to `said` as it is made, the crate's inputs released
    /// before.
    fn each_redundant(
        &self,
        hazard: &RedundantCuts,
        mut finding: impl FnMut(SignoffFinding),
        mut said: impl FnMut(StatedSingleCuts),
    ) -> Result<(), Failure> {
        use signoff_rust_proto::ledare::redundant_cuts::Answer;
        let Some(Answer::Limits(limits)) = &hazard.answer else {
            return Ok(());
        };
        let (found, answers) = {
            // Each held cut layer and the conductors that it joins, of those
            // that the rules have; one that they don't is refused at its
            // turn.
            let mut layers: HashSet<&str> = HashSet::new();
            for name in &limits.cuts {
                layers.insert(name);
                if let Ok(cut) = self.tech.cut(name) {
                    layers.extend(cut.below.iter().map(String::as_str));
                    layers.insert(&cut.above);
                }
            }
            let reading = self.reading(Some(&layers))?;
            let mut stated = self.statements()?;
            let layers = reading.cut_layers(&self.holders, &self.tech, &limits.cuts)?;
            let (mut found, answers) = redundant_cuts::findings_with_singles(&layers, &stated);
            self.images(&found, &mut stated.sources)?;
            redundant_cuts::advise(&mut found, &stated.sources);
            (found, answers)
        };
        let mut child_nets = holders::ChildNets::new(&self.tree, self.package()?);
        for f in found {
            finding(SignoffFinding {
                hazard: redundant_cuts::HAZARD.to_string(),
                item: f.item,
                x_um: Some(f.x_um),
                y_um: Some(f.y_um),
                source: hazard.source.clone(),
                guideline: hazard.guideline,
                context: f.context,
                vias: f
                    .vias
                    .into_iter()
                    .map(|v| FindingVia {
                        name: v.name,
                        block: v.block,
                        subcell: v.subcell,
                        net: v.net,
                        cell: v.cell,
                        ..Default::default()
                    })
                    .collect(),
                unnamed: f
                    .unnamed
                    .into_iter()
                    .map(|u| {
                        Ok(FindingNet {
                            net: u.net,
                            block: u.block,
                            subcell: u.subcell,
                            cuts: i32::try_from(u.cuts).map_err(|_| {
                                Failure::Unread(format!("Value out of range: {}", u.cuts))
                            })?,
                            cell: u.cell,
                            ..Default::default()
                        })
                    })
                    .collect::<Result<_, Failure>>()?,
                edits: f.edits.into_iter().map(cut_edit).collect(),
                ..Default::default()
            });
        }
        for (a, singles) in answers {
            let cuts = i32::try_from(a.cuts)
                .map_err(|_| Failure::Unread(format!("Value out of range: {}", a.cuts)))?;
            let parts = stated_cut_parts(
                &self.tree,
                &self.holders,
                &mut child_nets,
                &a.item,
                &singles,
            );
            said(StatedSingleCuts {
                item: a.item,
                cuts,
                why: a.why,
                at: a.at,
                singles: a.singles.iter().map(proto_rect).collect(),
                parts,
                ..Default::default()
            });
        }
        Ok(())
    }
}

/// Builds canonical sorted `StatedCutPart`s for one `StatedSingleCuts` group.
fn stated_cut_parts(
    tree: &Tree,
    holders: &holders::TopInstances,
    child_nets: &mut holders::ChildNets<'_>,
    top_item: &str,
    singles: &[redundant_cuts::Single],
) -> Vec<StatedCutPart> {
    #[derive(PartialEq, Eq, PartialOrd, Ord)]
    struct PartKey {
        instance: String,
        local_item: String,
        layer: String,
        block: String,
        subcell: String,
        cell: String,
        via: String,
        sized: bool,
        sized_device: String,
        sized_terminal: String,
    }
    let mut grouped: BTreeMap<PartKey, (Option<usize>, Vec<Rect>)> = BTreeMap::new();
    for s in singles {
        let transformed = s.holder.and_then(|inst_idx| {
            let inv = holders.inverse(tree, inst_idx)?;
            let rect = inv.checked_rect(&s.cut)?;
            Some((inst_idx, rect))
        });
        let (inst, key, rect) = match transformed {
            Some((inst_idx, local_rect)) => {
                let rel_segs = holders.relative_segments(tree, inst_idx, s.serial);
                let block = rel_segs.join("/");
                let cell_idx = holders.cell_of(tree, inst_idx);
                let local_net = child_nets.net(cell_idx, &block, &s.local);
                let local_item = signoff_checks::item_keys::format_net_layer(&local_net, &s.layer);
                let (sized, sized_device, sized_terminal) = match &s.sized {
                    Some((dev, term)) => (
                        true,
                        if dev.is_empty() {
                            String::new()
                        } else {
                            signoff_items::device(&rel_segs, dev)
                        },
                        term.clone(),
                    ),
                    None => (false, String::new(), String::new()),
                };
                (
                    Some(inst_idx),
                    PartKey {
                        instance: holders.instance_name(tree, inst_idx).to_owned(),
                        local_item,
                        layer: s.layer.clone(),
                        block,
                        subcell: s.scope.clone(),
                        cell: s.cell.clone(),
                        via: s.via.clone(),
                        sized,
                        sized_device,
                        sized_terminal,
                    },
                    local_rect,
                )
            }
            None => {
                let (sized, sized_device, sized_terminal) = match &s.sized {
                    Some((dev, term)) => (
                        true,
                        if dev.is_empty() {
                            dev.clone()
                        } else {
                            signoff_items::flat_device(&s.path, dev)
                        },
                        term.clone(),
                    ),
                    None => (false, String::new(), String::new()),
                };
                (
                    None,
                    PartKey {
                        instance: String::new(),
                        local_item: top_item.to_owned(),
                        layer: s.layer.clone(),
                        block: s.path.clone(),
                        subcell: s.scope.clone(),
                        cell: s.cell.clone(),
                        via: s.via.clone(),
                        sized,
                        sized_device,
                        sized_terminal,
                    },
                    s.cut,
                )
            }
        };
        grouped
            .entry(key)
            .or_insert_with(|| (inst, Vec::new()))
            .1
            .push(rect);
    }
    grouped
        .into_iter()
        .map(|(key, (inst, mut cuts))| {
            cuts.sort_by_key(holders::rect_key);
            StatedCutPart {
                instance: key.instance,
                local_item: key.local_item,
                layer: key.layer,
                cuts: cuts.iter().map(proto_rect).collect(),
                block: key.block,
                subcell: key.subcell,
                cell: key.cell,
                via: key.via,
                sized: key.sized,
                sized_device: key.sized_device,
                sized_terminal: key.sized_terminal,
                transform: inst
                    .map(|inst_idx| holders.proto_transform(tree, inst_idx))
                    .into(),
                ..Default::default()
            }
        })
        .collect()
}

/// An edit of the redundant cuts' advice as report.proto's `CutEdit`.
fn cut_edit(edit: redundant_cuts::Edit) -> CutEdit {
    use report_rust_proto::ledare::cut_edit::Edit as Kind;
    use report_rust_proto::ledare::{AloneVias, CutConflict, EntryEdit, WholeNets};
    let (cell, subcell, procedural, kind) = match edit {
        redundant_cuts::Edit::Whole(w) => (
            w.cell,
            w.subcell,
            w.procedural,
            Kind::Whole(Box::new(WholeNets {
                nets: w.nets,
                mirrored: w.mirrored.iter().map(|(net, _)| net.clone()).collect(),
                images: w.mirrored.into_iter().map(|(_, image)| image).collect(),
                items: w.items,
                dropped: w.dropped,
                dropped_heads: w.dropped_heads,
                entries: w
                    .entries
                    .into_iter()
                    .map(|e| EntryEdit {
                        nets: e.nets,
                        why: e.why,
                        at: e.at,
                        remove_nets: e.remove_nets,
                        remove_at: e.remove_at,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })),
        ),
        redundant_cuts::Edit::Alone(a) => (
            a.cell,
            a.subcell,
            a.procedural,
            Kind::Alone(Box::new(AloneVias {
                vias: a
                    .vias
                    .into_iter()
                    .map(|v| FindingVia {
                        name: v.name,
                        block: v.block,
                        subcell: v.subcell,
                        net: v.net,
                        cell: v.cell,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })),
        ),
        redundant_cuts::Edit::Conflict(c) => (
            c.cell,
            c.subcell,
            c.procedural,
            Kind::Conflict(Box::new(CutConflict {
                nets: c.nets,
                words: c.words,
                ..Default::default()
            })),
        ),
    };
    CutEdit {
        cell,
        subcell,
        procedural,
        edit: Some(kind),
        ..Default::default()
    }
}
