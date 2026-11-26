//! The sign-off checks of a layout's cells read of the cells' message as a
//! tree (`cell_tree::Tree`), with no Python, each on the crates that its
//! module calls (proposals/layout_in_rust.md, step 15g2): the taps' checks,
//! the tap distance, the tap contacts and the butted taps, which share the
//! cell's MOSFET fingers (the crate `fingers`) and its taps' drawing (the
//! crate `taps`). main.py calls them through the sign-off report's
//! extension, `ledare.signoff._report`'s `Cells`, and reads the fingers
//! there for the other checks too, so that a `measure` finds them once, as
//! 15g's program will call them itself; the checks' modules keep their
//! Python inputs, which their own tests give, until the tests run the
//! program.
//!
//! `Cells` reads what main.py's `measure` read where it read it: the cells,
//! the circuit and the rules when made, with the taps' drawing of the
//! cell's every shape, as main.py drew it before it found the fingers, a
//! shape moved past 64 bits refused there; the fingers when a check first
//! asks for them, once. Each check then reads as its module's `findings`
//! read: its answer first, then the fingers, then its own inputs, each
//! refused as the Python refused it (`Failure`).
//!
//! What the modules took from the caller is read here from the tree as the
//! Python's objects gave it: the flat shapes as `Cell.flat` and the placed
//! cells as `Cell.walk` give them, as fingers.py hands them to the crate
//! `fingers` (core_extension.rs' `fingers_reading`); each cell's dummies
//! and instances as cell_tree.py's `indexed` gives them to the tap
//! distance; and the top's own taps as butted_taps.py's `_taps`.

use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};

use buffa::{DecodeOptions, Message};
use cell_tree::{Overflow, Tree};
use circuit_rust_proto::ledare::{Mosfet, Package, device, module};
use fingers::Found;
use geometry::{Empty, Rect};
use pdk_rust_proto::ledare::{Pdk, tap_distance as tap_answer};
use report_rust_proto::ledare::SignoffFinding;
use signoff_items::{Digits, NotAnInt};
use signoff_rust_proto::ledare::{ButtedTaps, TapContacts};
use taps::{Distances, Drawing};
use tech::{TapError, Tech};

#[cfg(test)]
#[path = "cells_tests.rs"]
mod tests;

/// Why a check of the cells didn't measure them, as the Python raised it:
/// a coordinate past 64 bits (OverflowError); a library, a circuit or a
/// descriptor that doesn't decode, in its words (ValueError); one of the
/// rules' errors (`tech::Error`, a missing rule the Python's TechError); a
/// well space grown empty (ValueError); fingers that aren't the circuit's
/// (fingers.py's FingerError); a cell placed within itself
/// (RecursionError); a device of no class, by its path and name, and a
/// module that the circuit doesn't have, by its name (KeyError); a limit of
/// 0 (ZeroDivisionError); and a name whose digits Python's `int` refuses
/// (`NotAnInt`, its ValueError).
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
    NotAnInt(NotAnInt),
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

/// Channels of a cell that aren't fingers of one device, or devices with
/// other than their fingers in the cell, as fingers.py's FingerError gives
/// them: the top's name and every problem (`fingers::recognised`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FingerError {
    pub cell: String,
    pub problems: Vec<String>,
}

impl fmt::Display for FingerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: its fingers aren't the schematic's MOSFETs':\n  {}",
            self.cell,
            self.problems.join("\n  ")
        )
    }
}

/// A shape of the cell flat that the recognition reads, of its layers
/// alone (`fingers_reading::FlatShape`): its place among the cell's every
/// shape flat, as `Cell.flat` gives them, by which a finger names its source's
/// and its drain's diffusion; its path; its layer; its rectangle; and the net
/// of diffusion and poly and the scope of diffusion, else "".
struct FlatShape {
    index: usize,
    path: Arc<str>,
    layer: &'static str,
    rect: Rect,
    net: String,
    scope: String,
}

/// The layer of a shape as the recognition reads it: diffusion, poly, an
/// n-well or an implant; none of another.
fn read_layer(layer: &str) -> Option<&'static str> {
    ["diff", "poly", "nwell", "nplus", "pplus"]
        .into_iter()
        .find(|l| *l == layer)
}

/// The cells of a layout, read once, which the checks read: shared, as a
/// check made in one thread may be released in another.
pub struct Cells {
    tree: Tree,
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
    distances: Distances,
    fingers: OnceLock<Result<Vec<Found>, Failure>>,
}

/// `bytes` decoded as `M`, `what`'s, whose repeated fields may hold as many
/// elements as a block has.
fn decoded<M: Message>(bytes: &[u8], what: &str) -> Result<M, Failure> {
    DecodeOptions::new()
        .with_element_memory_limit(usize::MAX)
        .decode_from_slice(bytes)
        .map_err(|e| Failure::Unread(format!("{what} doesn't decode: {e}")))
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
        Cells::of(tree, circuit, Tech::new(pdk)?)
    }

    /// The cells of `tree`, whose circuit's bytes are `circuit`, on
    /// `tech`'s rules, as `read` makes them: the taps drawn of the cell's
    /// every shape, and the shapes that the recognition reads kept, of its
    /// layers alone, by their places among them all.
    pub fn of(tree: Tree, circuit: Vec<u8>, tech: Tech) -> Result<Cells, Failure> {
        let mut flat = Vec::new();
        let mut drawn: Vec<(taps::Layer, Rect)> = Vec::new();
        // The path of the last shape, held once for the shapes of its cell.
        let mut held: Option<(std::rc::Rc<str>, Arc<str>)> = None;
        for (index, shape) in tree.flat(0).enumerate() {
            let shape = shape?;
            let message = shape.message(&tree);
            if let Some(layer) = taps::Layer::of(&message.layer) {
                drawn.push((layer, shape.rect));
            }
            let Some(layer) = read_layer(&message.layer) else {
                continue;
            };
            let path = match &held {
                Some((of, path)) if std::rc::Rc::ptr_eq(of, &shape.path) => path.clone(),
                _ => {
                    let path: Arc<str> = Arc::from(&*shape.path);
                    held = Some((shape.path.clone(), path.clone()));
                    path
                }
            };
            // The nets of diffusion and poly, and the scopes of diffusion,
            // are read; no other.
            flat.push(FlatShape {
                index,
                path,
                layer,
                rect: shape.rect,
                net: if matches!(layer, "diff" | "poly") {
                    message.net.clone()
                } else {
                    String::new()
                },
                scope: if layer == "diff" {
                    message.scope.clone()
                } else {
                    String::new()
                },
            });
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
            circuit,
            package: OnceLock::new(),
            tech,
            flat: Mutex::new(Some(flat)),
            contacts,
            distances: Distances::new(drawing),
            fingers: OnceLock::new(),
        })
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
            .get_or_init(|| match Package::decode_from_slice(&self.circuit) {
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
        let flat: Vec<fingers::Flat<'_>> = held
            .iter()
            .map(|s| fingers::Flat {
                path: &s.path,
                layer: s.layer,
                rect: s.rect,
                net: &s.net,
                scope: &s.scope,
            })
            .collect();
        let walked: Vec<(std::rc::Rc<str>, usize)> = self.tree.walk(0, "").collect();
        let walk: Vec<fingers::Placed<'_>> = walked
            .iter()
            .map(|(path, at)| {
                let external = self.tree.external(*at).is_some();
                fingers::Placed {
                    path,
                    name: self.tree.name(*at),
                    external,
                    dummies: if external {
                        Vec::new()
                    } else {
                        self.dummies(*at)
                    },
                }
            })
            .collect();
        let mut found =
            fingers::recognised(&flat, &walk, &modules(package)).map_err(|problems| {
                Failure::Fingers(FingerError {
                    cell: self.tree.name(0).to_string(),
                    problems,
                })
            })?;
        // Each finger's diffusion by its place among the cell's every shape.
        for finger in &mut found {
            finger.source_diffusion = held[finger.source_diffusion].index;
            finger.drain_diffusion = held[finger.drain_diffusion].index;
        }
        Ok(found)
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
        self.tree
            .geometry(at)
            .dummies
            .iter()
            .map(|d| {
                let mosfet = match &d.kind {
                    Some(device::Kind::Mosfet(m)) => (**m).clone(),
                    _ => Mosfet::default(),
                };
                (d.name.clone(), mosfet)
            })
            .collect()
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

    /// The tap distance's findings (tap_distance.py's `findings`), by the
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

    /// The tap contacts' findings (tap_contacts.py's `findings`) by
    /// `hazard`, of every region with `every`, the devices' names read by
    /// `digits`.
    pub fn tap_contacts(
        &self,
        hazard: &TapContacts,
        every: bool,
        digits: &impl Digits,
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
        let fingers: Vec<tap_contacts::Finger> = found
            .iter()
            .map(|f| tap_contacts::Finger {
                path: f.path.clone(),
                device: f.device.clone(),
                channel: f.channel,
                region: self.distances.region(&f.channel),
            })
            .collect();
        tap_contacts_of(&fingers, &contacts, hazard, every, digits)
    }

    /// The fingers as the butted taps read them, and the top's own taps by
    /// their nets (butted_taps.py's `_fingers` and `_taps`).
    fn butted_inputs(&self) -> Result<ButtedInputs, Failure> {
        let fingers = butted_fingers(self.found()?);
        Ok((fingers, own_taps(&self.tree)))
    }

    /// The butted taps' findings (butted_taps.py's `findings`) by `hazard`.
    pub fn butted_taps(&self, hazard: &ButtedTaps) -> Result<Vec<SignoffFinding>, Failure> {
        if !matches!(
            hazard.answer,
            Some(signoff_rust_proto::ledare::butted_taps::Answer::Limits(_))
        ) {
            return Ok(Vec::new());
        }
        let (fingers, taps) = self.butted_inputs()?;
        butted_taps::findings(&fingers, self.package()?, &taps, hazard).map_err(butted_error)
    }

    /// How many devices of the block the butted taps hold
    /// (butted_taps.py's `held`).
    pub fn butted_held(&self) -> Result<usize, Failure> {
        let (fingers, taps) = self.butted_inputs()?;
        butted_taps::held(&fingers, self.package()?, &taps).map_err(butted_error)
    }
}

/// The fingers as the butted taps read them, and the top's own taps by
/// their nets.
type ButtedInputs = (Vec<butted_taps::Finger>, Vec<(String, Rect)>);

fn butted_error(e: butted_taps::Error) -> Failure {
    match e {
        butted_taps::Error::Missing(name) => Failure::NoModule(name),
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

/// `found` as the butted taps read them.
fn butted_fingers(found: &[Found]) -> Vec<butted_taps::Finger> {
    found
        .iter()
        .map(|f| butted_taps::Finger {
            path: f.path.clone(),
            device: f.device.clone(),
            direction: direction_word(f.direction).to_string(),
            channel: f.channel,
            diffusion: f.diffusion,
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

/// The circuit's modules, each its name and its MOSFETs, by name, in its
/// devices' order (`fingers_reading::modules`).
fn modules(package: &Package) -> Vec<(&str, Vec<(String, Mosfet)>)> {
    package
        .modules
        .iter()
        .map(|m| {
            let mosfets = match &m.body {
                Some(module::Body::Netlist(netlist)) => netlist
                    .devices
                    .iter()
                    .filter_map(|d| match &d.kind {
                        Some(device::Kind::Mosfet(mosfet)) => {
                            Some((d.name.clone(), (**mosfet).clone()))
                        }
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            (m.name.as_str(), mosfets)
        })
        .collect()
}

/// `run`'s tap distance, of a transistor of `class`, against what `tech`'s
/// rules allow at its space to an n-well in `distances` (taps.py's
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
/// each with its region, by `hazard`, of every region with `every`, the
/// devices' names read by `digits` (tap_contacts.py's `findings` after its
/// fingers): a name whose digits Python's `int` refuses its `NotAnInt`.
pub fn tap_contacts_of(
    fingers: &[tap_contacts::Finger],
    contacts: &[(Rect, Option<usize>)],
    hazard: &TapContacts,
    every: bool,
    digits: &impl Digits,
) -> Result<Vec<SignoffFinding>, Failure> {
    tap_contacts::findings(fingers, contacts, hazard, every, digits).map_err(Failure::NotAnInt)
}

/// The tap distance's findings of `fingers`, given as data, of the devices
/// of `cells` and `package`, each run measured by `measure`, with the
/// hazard's `source` and `guideline` (tap_distance.py's `findings` after
/// its answer): none where there is no finger; else the classes, a cell
/// placed within itself refused before any run is measured, then the runs.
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
    let classes = tap_distance::classes(cells, package).map_err(|_| Failure::Cycle)?;
    tap_distance::findings(fingers, &classes, measure, source, guideline).map_err(|e| match e {
        tap_distance::Error::Missing(path, device) => Failure::Missing(path, device),
        tap_distance::Error::ZeroDivision => Failure::ZeroDivision,
        tap_distance::Error::Measure(TapError::Tech(error)) => Failure::Tech(error),
        tap_distance::Error::Measure(TapError::WellSpace(empty)) => Failure::Empty(empty),
    })
}
