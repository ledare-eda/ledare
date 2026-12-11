// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The symmetry check's calibration, as its readings record it and
//! symmetry_readings.py reduces it (`Calibration`, `operating_of`,
//! `units_of`, `drops_unchecked`): the operating point at which the drops
//! of matched groups are compared, each MOSFET unit's spread looked up by
//! its serialization and its current, and each passive unit's by its
//! device's serialization; or, in process, asked request by request
//! (`Asking`), or collected in one pass, as the planner finds what the
//! comparison asks for (`Collecting`).
//!
//! A unit is looked up by its bytes, as Python's dict looked it up by
//! `SerializeToString(deterministic=True)`'s: buffa's encoding of the same
//! message, whose fields it writes in their numbers' order as upb's
//! deterministic serialization does. Neither `Mosfet` nor `Device` holds a
//! map, whose entries a deterministic serialization sorts, nor a float,
//! whose -0.0 and NaN would tell bytes from values apart; a test holds the
//! bytes to Python's. A sigma's current is a float key, found where it
//! equals the asked one, as Python's tuple compared it: -0.0 finds 0.0, and
//! NaN finds nothing.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use buffa::Message;
use circuit_rust_proto::ledare::{Device, Mosfet};
use symmetry_readings_rust_proto::ledare::SymmetryReadings;
use symmetry_readings_rust_proto::ledare::symmetry_readings::Terminals;

use crate::Raised;

/// Why the drops go unchecked without an operating point (mirror.py's).
pub const NO_SPEC: &str = "the block has no spec, which would declare its DC states";
pub const UNMEASURED: &str = "the block's spec declares DC states, but none was measured";

/// Why the drops of a block's matched groups go unchecked where no
/// operating point was measured (`drops_unchecked`): the block has no spec,
/// its spec refuses DC states for `no_operating_point`, or it declares
/// them and none was measured.
pub fn drops_unchecked(spec: bool, no_operating_point: Option<&str>) -> String {
    match (spec, no_operating_point) {
        (false, _) => NO_SPEC.to_string(),
        (true, None) => UNMEASURED.to_string(),
        (true, Some(reason)) => format!("the block's spec refuses DC states: {reason}"),
    }
}

/// What a group of resistors or capacitors is compared with: the random
/// spread of two of its units, a unit's value, and what the spread rests on
/// (`PassiveUnit`).
#[derive(Clone, Debug, PartialEq)]
pub struct PassiveUnit {
    pub spread: f64,
    pub value: f64,
    pub resting: String,
}

/// Each device's value at each of its terminals, by the device's name in
/// the flat netlist and the terminal's.
pub type ByTerminal = HashMap<String, HashMap<String, f64>>;

/// The operating point at which the drops are compared (`OperatingPoint`):
/// each terminal's current and voltage, and the units' spreads.
#[derive(Clone, Debug, Default)]
pub struct OperatingPoint {
    pub currents: ByTerminal,
    pub voltages: ByTerminal,
    sigmas: Spreads<HashMap<(Vec<u8>, u64), f64>>,
}

/// Where the units' spreads come from: the readings' calibration, keyed as
/// the action's readings key it; a calibration asked in process
/// (`Asking`), answered request by request; or one that the planner
/// collects in one pass (`Collecting`).
#[derive(Clone, Debug)]
enum Spreads<K> {
    Keyed(K),
    Asked(Rc<Asking>),
    Collecting(Rc<Collecting>),
}

impl<K: Default> Default for Spreads<K> {
    fn default() -> Self {
        Spreads::Keyed(K::default())
    }
}

/// A request of a calibration asked in process, or its answer: a MOSFET
/// unit's spread, the unit by its serialization, at a current
/// (`unit_sigma`), or a passive unit's, by its device's serialization.
#[derive(Clone, Debug, PartialEq)]
pub enum Asked {
    Sigma {
        unit: Vec<u8>,
        amperes: f64,
        sigma: f64,
    },
    Unit {
        device: Vec<u8>,
        unit: PassiveUnit,
    },
}

impl Asked {
    /// Whether `self` answers `request`: the same unit, at a current of the
    /// same bits; or the same device.
    fn answers(&self, request: &Asked) -> bool {
        match (self, request) {
            (
                Asked::Sigma { unit, amperes, .. },
                Asked::Sigma {
                    unit: asked,
                    amperes: at,
                    ..
                },
            ) => unit == asked && amperes.to_bits() == at.to_bits(),
            (Asked::Unit { device, .. }, Asked::Unit { device: asked, .. }) => device == asked,
            _ => false,
        }
    }
}

/// A calibration asked in process (symmetry_program.py), as a sweep and a
/// test give it: the answers given so far, one for each request in the order
/// that the comparison (`groups::compare_groups`) asks them, each
/// occurrence apart; and the first request past them,
/// which stops the comparison (`ASKED`), for the program to ask for
/// (`asked`), so that no request is asked that the answer would have
/// spared, nor any work done past it.
#[derive(Debug, Default)]
pub struct Asking {
    answers: Vec<Asked>,
    next: Cell<usize>,
    asked: RefCell<Option<Asked>>,
}

/// The class of the stop at a request past the answers given, which no
/// Python error has, and which the program never writes: it asks for the
/// request instead (`Asking::asked`).
pub const ASKED: &str = "<asked>";

impl Asking {
    pub fn new(answers: Vec<Asked>) -> Self {
        Asking {
            answers,
            ..Default::default()
        }
    }

    /// The request past the answers given, where the comparison stopped at
    /// one.
    pub fn asked(&self) -> Option<Asked> {
        self.asked.borrow().clone()
    }

    /// How many of the answers given the comparison didn't take.
    pub fn untaken(&self) -> usize {
        self.answers.len().saturating_sub(self.next.get())
    }

    /// The answer to `request`, the next asked: the next given, which must
    /// be of it, a RuntimeError where it isn't; or, past them, the stop
    /// (`ASKED`), `request` kept as asked.
    fn answer(&self, request: Asked) -> Result<Asked, Raised> {
        let at = self.next.get();
        self.next.set(at + 1);
        match self.answers.get(at) {
            Some(given) if given.answers(&request) => Ok(given.clone()),
            Some(_) => Err(Raised::new(
                "RuntimeError",
                format!("the calibration's answer {at} isn't of what the comparison asks"),
            )),
            None => {
                *self.asked.borrow_mut() = Some(request);
                Err(Raised::new(ASKED, "a request past the answers given"))
            }
        }
    }
}

/// How a calibration is given in process: asked (`Asking`), and whether the
/// passive units are given at all.
#[derive(Clone, Debug)]
pub struct InProcess {
    pub asking: Rc<Asking>,
    pub units: bool,
}

/// A request of the calibration that the comparison asks for, as the
/// planner records it (calibration.py's `plan`): a MOSFET unit's spread at a
/// current, the unit by its serialization, or a passive unit's, by its
/// device's.
#[derive(Clone, Debug, PartialEq)]
pub enum Request {
    Sigma { unit: Vec<u8>, amperes: f64 },
    Unit { device: Vec<u8> },
}

/// The spread that a request collected answers, which chooses no request:
/// which the comparison asks for depends on the currents and the circuit
/// alone (calibration.py's `plan`, whose `request` answered 1.0).
const COLLECTED_SIGMA: f64 = 1.0;

/// A calibration that the planner collects in one pass of the comparison
/// (`groups::compare_groups`), in process, as calibration.py's `plan`
/// collected it, a run of the report program a request, until step 8:
/// each request, the first time that the comparison asks it, in its order,
/// answered by a sigma of 1.0 and a unit of spread and value 1.0 resting on
/// nothing, as `plan`'s `request` and `request_units` answered. A MOSFET
/// unit's request is its first at a current equal to the asked one, as
/// Python's set of keys found it: -0.0 finds 0.0, and a NaN current
/// nothing, so that each is a request of its own.
#[derive(Debug, Default)]
pub struct Collecting {
    requests: RefCell<Vec<Request>>,
    sigmas: RefCell<HashSet<(Vec<u8>, u64)>>,
    devices: RefCell<HashSet<Vec<u8>>>,
}

impl Collecting {
    /// The requests collected, in the order that the comparison first
    /// asked each.
    pub fn requests(&self) -> Vec<Request> {
        self.requests.borrow().clone()
    }

    fn sigma(&self, unit: Vec<u8>, amperes: f64) -> f64 {
        let new = match current_key(amperes) {
            Some(at) => self.sigmas.borrow_mut().insert((unit.clone(), at)),
            None => true,
        };
        if new {
            self.requests
                .borrow_mut()
                .push(Request::Sigma { unit, amperes });
        }
        COLLECTED_SIGMA
    }

    fn unit(&self, device: Vec<u8>) -> PassiveUnit {
        if self.devices.borrow_mut().insert(device.clone()) {
            self.requests.borrow_mut().push(Request::Unit { device });
        }
        PassiveUnit {
            spread: 1.0,
            value: 1.0,
            resting: String::new(),
        }
    }
}

/// A current as a sigma's key holds it, which equals another where the
/// floats are equal: its bits, but 0.0's for -0.0, which equals 0.0; None
/// of NaN, which equals nothing.
fn current_key(amperes: f64) -> Option<u64> {
    if amperes.is_nan() {
        None
    } else if amperes == 0.0 {
        Some(0.0f64.to_bits())
    } else {
        Some(amperes.to_bits())
    }
}

impl OperatingPoint {
    /// An operating point of these currents and voltages, its units'
    /// spreads `sigmas`, each a unit's serialization, its current and its
    /// spread: kept as Python's dict built from them kept them, the last of
    /// two of equal keys, -0.0 and 0.0 among them, and none of a NaN
    /// current, which no lookup finds.
    pub fn new(
        currents: ByTerminal,
        voltages: ByTerminal,
        sigmas: Vec<(Vec<u8>, f64, f64)>,
    ) -> Self {
        let sigmas = sigmas
            .into_iter()
            .filter_map(|(unit, amperes, sigma)| Some(((unit, current_key(amperes)?), sigma)))
            .collect();
        OperatingPoint {
            currents,
            voltages,
            sigmas: Spreads::Keyed(sigmas),
        }
    }

    /// The spread of two units' gate voltages, each `unit` carrying
    /// `amperes` (`unit_sigma`): a KeyError where the calibration has none,
    /// its words the key's repr, as Python's dict raised it.
    pub fn unit_sigma(&self, unit: &Mosfet, amperes: f64) -> Result<f64, Raised> {
        let key = unit.encode_to_vec();
        let sigmas = match &self.sigmas {
            Spreads::Keyed(sigmas) => sigmas,
            Spreads::Asked(asking) => {
                let request = Asked::Sigma {
                    unit: key,
                    amperes,
                    sigma: 1.0,
                };
                return match asking.answer(request)? {
                    Asked::Sigma { sigma, .. } => Ok(sigma),
                    Asked::Unit { .. } => unreachable!("an answer of the request's kind"),
                };
            }
            Spreads::Collecting(collecting) => return Ok(collecting.sigma(key, amperes)),
        };
        current_key(amperes)
            .and_then(|at| sigmas.get(&(key.clone(), at)).copied())
            .ok_or_else(|| {
                Raised::new(
                    "KeyError",
                    format!(
                        "({}, {})",
                        bytes_repr(&key),
                        ledare_literals::float(amperes)
                    ),
                )
            })
    }
}

/// The passive units' spreads, by their devices' serializations (`units_of`).
#[derive(Clone, Debug, Default)]
pub struct Units {
    units: Spreads<HashMap<Vec<u8>, PassiveUnit>>,
}

impl Units {
    /// The units `units`, the last of two for one device, as a dict built
    /// from them kept.
    pub fn new(units: Vec<(Vec<u8>, PassiveUnit)>) -> Self {
        Units {
            units: Spreads::Keyed(units.into_iter().collect()),
        }
    }

    /// The spread of two units of `unit`, a device: a ValueError where the
    /// calibration has none.
    pub fn of(&self, unit: &Device) -> Result<PassiveUnit, Raised> {
        let device = unit.encode_to_vec();
        let units = match &self.units {
            Spreads::Keyed(units) => units,
            Spreads::Asked(asking) => {
                let request = Asked::Unit {
                    device,
                    unit: PassiveUnit {
                        spread: 1.0,
                        value: 1.0,
                        resting: String::new(),
                    },
                };
                return match asking.answer(request)? {
                    Asked::Unit { unit, .. } => Ok(unit),
                    Asked::Sigma { .. } => unreachable!("an answer of the request's kind"),
                };
            }
            Spreads::Collecting(collecting) => return Ok(collecting.unit(device)),
        };
        units.get(&device).cloned().ok_or_else(|| {
            Raised::new(
                "ValueError",
                format!("the calibration has no units of {}", unit.name),
            )
        })
    }
}

/// What the readings say of the calibration (`SymmetryReadings`' `operating`,
/// `units` and `without`).
#[derive(Clone, Debug, Default)]
pub struct Calibrated {
    /// The operating point, of the typical DC state; None where none was
    /// measured or nothing was calibrated.
    pub operating: Option<OperatingPoint>,
    /// The passive units' spreads; None where nothing was calibrated.
    pub units: Option<Units>,
    /// Why the drops go unchecked without an operating point.
    pub without: String,
}

/// Each device's values by terminal, as symmetry_readings.py's `_mapping`
/// zips them, strictly: a ValueError, in zip's words, where a device's
/// terminals and values differ in number. A device named twice keeps its
/// last, as a dict built from them did.
fn mapping(found: &[Terminals]) -> Result<ByTerminal, Raised> {
    let mut out = ByTerminal::new();
    for item in found {
        let (names, values) = (item.terminals.len(), item.values.len());
        if names != values {
            let words = if values < names { "shorter" } else { "longer" };
            return Err(Raised::new(
                "ValueError",
                format!("zip() argument 2 is {words} than argument 1"),
            ));
        }
        out.insert(
            item.device.clone(),
            item.terminals
                .iter()
                .cloned()
                .zip(item.values.iter().copied())
                .collect(),
        );
    }
    Ok(out)
}

/// The calibration of `readings` as it is given in process (`InProcess`):
/// its operating point of the readings' currents and voltages where they
/// hold one, its spreads asked, and its units where they are given; each
/// refusal as `calibrated`'s.
pub fn asked(readings: &SymmetryReadings, given: &InProcess) -> Result<Calibrated, Raised> {
    let without = drops_unchecked(readings.spec, readings.no_operating_point.as_deref());
    let currents = mapping(&readings.currents)?;
    let voltages = mapping(&readings.voltages)?;
    let operating = readings.has_operating_point.then(|| OperatingPoint {
        currents,
        voltages,
        sigmas: Spreads::Asked(Rc::clone(&given.asking)),
    });
    let units = given.units.then(|| Units {
        units: Spreads::Asked(Rc::clone(&given.asking)),
    });
    Ok(Calibrated {
        operating,
        units,
        without,
    })
}

/// The calibration of `readings` as the planner collects it in one pass
/// (`Collecting`): its operating point of the readings' currents and
/// voltages where they hold one, its spreads and its units collected; each
/// refusal as `asked`'s.
pub fn collecting(
    readings: &SymmetryReadings,
    collecting: &Rc<Collecting>,
) -> Result<Calibrated, Raised> {
    let without = drops_unchecked(readings.spec, readings.no_operating_point.as_deref());
    let currents = mapping(&readings.currents)?;
    let voltages = mapping(&readings.voltages)?;
    let operating = readings.has_operating_point.then(|| OperatingPoint {
        currents,
        voltages,
        sigmas: Spreads::Collecting(Rc::clone(collecting)),
    });
    Ok(Calibrated {
        operating,
        units: Some(Units {
            units: Spreads::Collecting(Rc::clone(collecting)),
        }),
        without,
    })
}

/// The calibration that `readings` record, as the report reads it: its
/// operating point first, then the drops' reason, then its units, each
/// failing as Python's properties failed in that order. A calibration whose
/// simulation failed (`SymmetryReadings.failed`) is a RuntimeError in its
/// words, which fails the report's action, as a check that can't run does
/// (proposals/done/looks.md, step 11).
pub fn calibrated(readings: &SymmetryReadings) -> Result<Calibrated, Raised> {
    if !readings.failed.is_empty() {
        return Err(Raised::new(
            "RuntimeError",
            format!(
                "the symmetry check's calibration failed: {}",
                readings.failed
            ),
        ));
    }
    let without = drops_unchecked(readings.spec, readings.no_operating_point.as_deref());
    if !readings.calibrated {
        return Ok(Calibrated {
            operating: None,
            units: None,
            without,
        });
    }
    let currents = mapping(&readings.currents)?;
    let voltages = mapping(&readings.voltages)?;
    let sigmas = readings
        .sigmas
        .iter()
        .map(|s| (s.unit.clone(), s.amperes, s.sigma))
        .collect();
    let units = readings
        .units
        .iter()
        .map(|u| {
            (
                u.device.clone(),
                PassiveUnit {
                    spread: u.spread,
                    value: u.value,
                    resting: u.resting.clone(),
                },
            )
        })
        .collect();
    let operating = readings
        .has_operating_point
        .then(|| OperatingPoint::new(currents, voltages, sigmas));
    Ok(Calibrated {
        operating,
        units: Some(Units::new(units)),
        without,
    })
}

/// `bytes` as Python's `repr` writes them: `b'...'`, single-quoted unless
/// they hold a single quote and no double one; a backslash, the quote, tab,
/// newline and carriage return escaped, the printable ASCII as they are,
/// and every other byte as `\xhh`.
pub fn bytes_repr(bytes: &[u8]) -> String {
    let quote = if bytes.contains(&b'\'') && !bytes.contains(&b'"') {
        '"'
    } else {
        '\''
    };
    let mut out = format!("b{quote}");
    for &byte in bytes {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'\t' => out.push_str("\\t"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            _ if char::from(byte) == quote => {
                out.push('\\');
                out.push(quote);
            }
            0x20..=0x7e => out.push(char::from(byte)),
            _ => out.push_str(&format!("\\x{byte:02x}")),
        }
    }
    out.push(quote);
    out
}
