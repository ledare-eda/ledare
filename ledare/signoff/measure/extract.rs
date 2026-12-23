// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What sign-off's own measurements read of their simulations' results, as
//! ledare/signoff/symmetry/operating_point.py and ledare/signoff/channels.py,
//! which step 8 deleted, and electromigration/entering.py read them:
//!
//! - an analysis's vectors, as a measurement type's `Result` reads them
//!   (`Analysis`), each by its label, Ledare's name of it, which the
//!   simulation's bindings give each name that a reader binds (`Names`);
//!   each simulation's plots read from their Arrow files as its stage's index
//!   places them, through `spec_decode`'s `stages`, which keeps no session's
//!   result, and held by its caller's check before they are decoded
//!   (`session_analyses`, prepared.rs's `data_of`);
//! - each device's terminals' currents and voltages at a held DC state
//!   (`read_currents`, `read_voltages`) and over a metered transient
//!   (`metered_currents`, `metered_voltages`), by the device's name in the
//!   block's flat netlist and the terminal;
//! - each MOSFET's channel current over a period (`channel_vector`,
//!   `channels_of`), and two passive units' values (`passive_values`);
//! - the period that an activity's transient ends with, each value
//!   interpolated linearly at its start (`period`);
//! - of a period that names its plot's rows rather than copies them
//!   (readings.proto's `Stored`), the plot mapped and where it is
//!   (`session_plots`), its columns by name (`Columns`), each series' recipe
//!   (`Recipe`), its rows (`stored_rows`) and its first point
//!   (`first_value`), each read of the map, no series copied.
//!
//! What the Python raised, these fail with, by its class and its words
//! (`Raised`); what a check reports, an `ElectromigrationError`, is
//! `Failure::Reported`.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use circuit::devices::Kind;
use circuit_rust_proto::ledare::{Device, Package, port};
use ledare_literals::quoted;
use python_format::{format_g, is_space};
use raw_plot::{Plot, Vector};
/// Where a period's rows are in its plot (`stored_rows`), as the readings'
/// crate finds them, the report's scan too.
pub use signoff_readings::Rows;
use signoff_readings::{
    Class, Dict, Failure, Raised, channel_current, first_point, rows_of, wired_current,
};
use spec_decode::results::{Unread, raw_plot_of};
use spec_decode::stages::{self, Session, Simulated, Stages};
use waveforms_read::{ReadError, Waveforms};

use crate::extracted::{CARD, Extraction, PORTS, device_of};
use crate::transform::{
    FREQUENCY_HZ, GROUND, Metering, Under, flat_devices, flat_net, meter, placed_in, port_meter,
    port_nets,
};

/// The labels by which a simulation's readers find its vectors, which its
/// bindings, the compile program's, give the names that they bind
/// (proposals/done/pdk_packages.md, "The index"): the voltage of each of its
/// testbench's own nets and of each net inside its instances that it
/// probes, by its instances and its name; the current of each of its
/// testbench's own voltage sources, by its name; and the vectors of each
/// device that it keeps, by the device's path.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    voltages: HashMap<Vec<String>, String>,
    currents: HashMap<String, String>,
    kept: Vec<(Vec<String>, Vec<String>)>,
}

impl Names {
    /// The labels of `simulated`'s bindings; or why they aren't its
    /// simulation's, a ValueError.
    pub fn of(simulated: &Simulated) -> Result<Names, Raised> {
        let kept: Vec<Vec<String>> = simulated
            .simulation
            .kept
            .iter()
            .map(|kept| kept.device.clone())
            .collect();
        Names::bound(simulated.bindings, &kept)
    }

    /// The labels of `bindings`, of a simulation that keeps the devices of
    /// the paths `kept`, in order; or why they aren't its, a ValueError.
    pub fn bound(
        bindings: &index_rust_proto::ledare::sim::Bindings,
        kept: &[Vec<String>],
    ) -> Result<Names, Raised> {
        let refused = |words: String| Raised::new(Class::ValueError, words);
        let label = |quantity: &str, path: &[String]| {
            sim_label::label(quantity, path).map_err(|error| refused(error.to_string()))
        };
        let mut found = Names::default();
        for bound in bindings.probes.iter().chain(&bindings.nets) {
            found
                .voltages
                .entry(bound.name.clone())
                .or_insert(label("voltage", &bound.path)?);
        }
        for bound in &bindings.sources {
            let [name] = bound.name.as_slice() else {
                return Err(refused(format!(
                    "a voltage source of the testbench's own bound as {:?}",
                    bound.name
                )));
            };
            found
                .currents
                .insert(name.clone(), label("current", &bound.path)?);
        }
        if kept.len() != bindings.kept.len() {
            return Err(refused(format!(
                "a simulation of {} kept devices, bound as {}",
                kept.len(),
                bindings.kept.len()
            )));
        }
        for (device, vectors) in kept.iter().zip(&bindings.kept) {
            let mut labels = Vec::with_capacity(vectors.vectors.len());
            for vector in &vectors.vectors {
                labels.push(label(&vector.quantity, &vector.path)?);
            }
            found.kept.push((device.clone(), labels));
        }
        Ok(found)
    }

    /// The label of the voltage of `net` inside the instances `inside`,
    /// outermost first, where the simulation binds it.
    fn voltage(&self, net: &str, inside: &[String]) -> Option<&str> {
        let mut name = inside.to_vec();
        name.push(net.to_string());
        self.voltages.get(&name).map(String::as_str)
    }

    /// The label of the current through the testbench's own voltage source
    /// `source`, where the simulation binds it.
    fn current(&self, source: &str) -> Option<&str> {
        self.currents.get(source).map(String::as_str)
    }

    /// The labels of the vectors that hold the kept device `device`, of its
    /// path, where the simulation keeps it.
    fn kept(&self, device: &[String]) -> Option<&[String]> {
        self.kept
            .iter()
            .find(|(found, _)| found.as_slice() == device)
            .map(|(_, labels)| labels.as_slice())
    }
}

/// What a reader that finds no binding of a net's voltage names it: the
/// label of its path, its instances and its name (`sim_label::label`); or,
/// of a path that no label names, as of an empty part, why, a ValueError.
fn unbound_voltage(net: &str, inside: &[String]) -> Result<String, Raised> {
    let mut path = inside.to_vec();
    path.push(net.to_string());
    unbound("voltage", &path)
}

/// The label of `quantity` of `path` that a reader finds no binding of
/// names it by (`sim_label::label`); or why no label names it, a
/// ValueError.
fn unbound(quantity: &str, path: &[String]) -> Result<String, Raised> {
    sim_label::label(quantity, path)
        .map_err(|error| Raised::new(Class::ValueError, error.to_string()))
}

/// The vectors of one analysis, as a measurement type's `Result` reads them:
/// its plot's, each by its label, a later vector of a label in an earlier
/// one's place, a complex plot's values as Python's `re + 1j * im` makes
/// them (`python_complex`); and the labels of what its simulation's
/// readers bind (`Names`).
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    plot: Plot,
    /// Each label once, in the order of its first variable (the dict's).
    names: Vec<String>,
    /// The index of each label's last variable.
    last: HashMap<String, usize>,
    bound: Names,
}

impl Analysis {
    /// The analysis of `plot`, whose simulation's bindings give `bound`.
    pub fn of(plot: Plot, bound: Names) -> Analysis {
        let mut names = Vec::new();
        let mut last = HashMap::new();
        for (index, variable) in plot.variables.iter().enumerate() {
            if last.insert(variable.name.clone(), index).is_none() {
                names.push(variable.name.clone());
            }
        }
        Analysis {
            plot,
            names,
            last,
            bound,
        }
    }

    /// The vectors' labels, each once, in the order of their first
    /// variables (`list(result.plot.vectors)`).
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The vector labelled `name`, as `Result._vector` finds it; a KeyError
    /// naming the vectors that the results have where they lack it.
    pub fn vector(&self, name: &str) -> Result<Vector, Raised> {
        match self.last.get(name) {
            Some(&index) => Ok(match self.plot.vector(index) {
                Vector::Complex(values) => {
                    Vector::Complex(values.into_iter().map(python_complex).collect())
                }
                real => real,
            }),
            None => Err(missing_vector(name, &self.names)),
        }
    }

    /// The swept variable, time, frequency or the DC sweep's value, its
    /// real parts (`Result.x`): the vector of the first variable's name.
    pub fn x(&self) -> Result<Vec<f64>, Raised> {
        let first = self
            .plot
            .variables
            .first()
            .ok_or_else(|| Raised::new(Class::IndexError, "list index out of range"))?;
        Ok(real(self.vector(&first.name)?))
    }

    /// The voltage of `net`, inside the instances `inside`, outermost
    /// first, by the label that its binding gives it (`Result.v`): of the
    /// testbench's ground, zeros.
    pub fn v(&self, net: &str, inside: &[String]) -> Result<Vector, Raised> {
        if net == GROUND && inside.is_empty() {
            let first = self
                .plot
                .variables
                .first()
                .ok_or_else(|| Raised::new(Class::IndexError, "list index out of range"))?;
            let points = self.plot.vector(self.last[&first.name]);
            let count = match points {
                Vector::Real(values) => values.len(),
                Vector::Complex(values) => values.len(),
            };
            return Ok(Vector::Real(vec![0.0; count]));
        }
        match self.bound.voltage(net, inside) {
            Some(label) => self.vector(label),
            None => Err(missing_vector(&unbound_voltage(net, inside)?, &self.names)),
        }
    }

    /// The current through voltage source `source`, from p through the
    /// source to n, by the label that its binding gives it (`Result.i`).
    pub fn i(&self, source: &str) -> Result<Vector, Raised> {
        match self.bound.current(source) {
            Some(label) => self.vector(label),
            None => Err(missing_vector(
                &unbound("current", &[source.to_string()])?,
                &self.names,
            )),
        }
    }

    /// The labels of what its simulation's readers bind.
    pub fn bound(&self) -> &Names {
        &self.bound
    }

    /// The voltage of `net` in an operating point, its first value's real
    /// part (`Result.scalar_v`).
    pub fn scalar_v(&self, net: &str, inside: &[String]) -> Result<f64, Raised> {
        first(real(self.v(net, inside)?))
    }

    /// The current through source `source` in an operating point
    /// (`Result.scalar_i`).
    pub fn scalar_i(&self, source: &str) -> Result<f64, Raised> {
        first(real(self.i(source)?))
    }
}

/// The KeyError of the vector `name` that results of the vectors `names`
/// lack, as `Result._vector` raised it: the names that they have, sorted.
fn missing_vector(name: &str, names: &[String]) -> Raised {
    let mut known: Vec<&str> = names.iter().map(String::as_str).collect();
    known.sort_unstable();
    Raised::new(
        Class::KeyError,
        format!(
            "no vector {} in the results (they have: {}); nets inside instances must be named \
             in the simulation's probes",
            quoted(name),
            known.join(", ")
        ),
    )
}

/// The vectors of a mapped plot by label, as [`Analysis`] finds them, which
/// a period that names its plot's rows reads (`stored_rows`): each label
/// once, in the order of its first vector, and the position of each label's
/// last vector, which is its column of a real plot; and the labels of what
/// its simulation's readers bind (`Names`).
#[derive(Clone, Debug, PartialEq)]
pub struct Columns {
    names: Vec<String>,
    last: HashMap<String, usize>,
    bound: Names,
}

impl Columns {
    /// The vectors of `plot`, whose simulation's bindings give `bound`.
    pub fn of(plot: &Waveforms, bound: &Names) -> Columns {
        let mut names = Vec::new();
        let mut last = HashMap::new();
        for (index, vector) in plot.vectors().iter().enumerate() {
            if last.insert(vector.name.clone(), index).is_none() {
                names.push(vector.name.clone());
            }
        }
        Columns {
            names,
            last,
            bound: bound.clone(),
        }
    }

    /// The vectors' names, each once, in the order of their first vectors,
    /// as [`Analysis::names`] gives them.
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The position of the vector labelled `name`, as [`Analysis::vector`]
    /// finds it, and refused in its words.
    pub fn vector(&self, name: &str) -> Result<usize, Raised> {
        self.last
            .get(name)
            .copied()
            .ok_or_else(|| missing_vector(name, &self.names))
    }

    /// The labels of what its simulation's readers bind.
    pub fn bound(&self) -> &Names {
        &self.bound
    }

    /// The position of the swept variable, as [`Analysis::x`] reads it: of
    /// the first vector's name, the last vector.
    pub fn x(&self) -> Result<usize, Raised> {
        let first = self
            .names
            .first()
            .ok_or_else(|| Raised::new(Class::IndexError, "list index out of range"))?;
        self.vector(first)
    }

    /// The position of the current through voltage source `source`, as
    /// [`Analysis::i`] finds it.
    pub fn i(&self, source: &str) -> Result<usize, Raised> {
        match self.bound.current(source) {
            Some(label) => self.vector(label),
            None => Err(missing_vector(
                &unbound("current", &[source.to_string()])?,
                &self.names,
            )),
        }
    }

    /// The position of the voltage of `net` at the top of the testbench,
    /// as [`Analysis::v`] finds it of a net that isn't its ground.
    pub fn v(&self, net: &str) -> Result<usize, Raised> {
        match self.bound.voltage(net, &[]) {
            Some(label) => self.vector(label),
            None => Err(missing_vector(&unbound_voltage(net, &[])?, &self.names)),
        }
    }
}

/// A complex sample of a raw file, its real and imaginary parts, as
/// Python's `re + 1j * im` makes it, by the textbook complex product
/// and sum: `1j * im` is `(0·im − 1·0) + (0·0 + 1·im)i`, which `re + 0i`
/// is added to. So a part's negative zero beside the other's positive one
/// reads as a positive zero, and an infinite imaginary part makes the real
/// part NaN, as the Python's values are.
fn python_complex((re, im): (f64, f64)) -> (f64, f64) {
    let real = 0.0 * im - 0.0;
    let imaginary = 0.0 * 0.0 + im;
    (re + real, 0.0 + imaginary)
}

/// The real parts of `vector` (`np.real`).
fn real(vector: Vector) -> Vec<f64> {
    match vector {
        Vector::Real(values) => values,
        Vector::Complex(values) => values.into_iter().map(|(re, _)| re).collect(),
    }
}

/// The IndexError of the first value of a vector of `size` values, as
/// NumPy words it.
fn out_of_bounds(size: usize) -> Raised {
    Raised::new(
        Class::IndexError,
        format!("index 0 is out of bounds for axis 0 with size {size}"),
    )
}

/// `values`' first.
fn first(values: Vec<f64>) -> Result<f64, Raised> {
    values.first().copied().ok_or_else(|| out_of_bounds(0))
}

/// Why a session's analyses can't be read: what `Results` couldn't give,
/// of the data or of the machine, which it keeps apart; or what reading
/// them raised, as the Python's `data_of` raised it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unreadable {
    Unread(Unread),
    Raised(Raised),
}

/// Python's whitespace of bytes, which `bytes.strip()` strips.
fn byte_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0b' | b'\x0c')
}

/// Python's `int` of a header's value, stripped, of any size: its sign and
/// its digits, without leading zeros, "0" of zero.
struct PythonInt {
    negative: bool,
    digits: String,
}

impl PythonInt {
    /// The int of `text`: ASCII digits, a sign, and single underscores
    /// between digits; none of another value.
    fn parse(text: &str) -> Option<PythonInt> {
        let digits = text.strip_prefix(['+', '-']).unwrap_or(text);
        if digits.is_empty()
            || digits.starts_with('_')
            || digits.ends_with('_')
            || digits.contains("__")
            || !digits.chars().all(|c| c.is_ascii_digit() || c == '_')
        {
            return None;
        }
        let digits: String = digits.chars().filter(|c| *c != '_').collect();
        let digits = match digits.trim_start_matches('0') {
            "" => "0".to_string(),
            kept => kept.to_string(),
        };
        let negative = text.starts_with('-') && digits != "0";
        Some(PythonInt { negative, digits })
    }

    /// Its value, where it fits.
    fn small(&self) -> Option<i128> {
        let magnitude: i128 = self.digits.parse().ok()?;
        Some(if self.negative { -magnitude } else { magnitude })
    }

    /// As Python writes it.
    fn written(&self) -> String {
        format!("{}{}", if self.negative { "-" } else { "" }, self.digits)
    }
}

/// The words of the RawFileError that rawfile.py's `read` raised of `data`,
/// walking its plots' headers as it did: each line read as ASCII, another
/// byte its replacement character, its fields a dict by their stripped
/// keys, its variables' lines split at Python's whitespace, its counts
/// Python's ints, of any size. None where it raises none, or no
/// RawFileError, as of a negative count of points.
fn raw_file_words(data: &[u8]) -> Option<String> {
    let mut offset = 0usize;
    while offset < data.len() {
        if data[offset..].iter().all(|&byte| byte_space(byte)) {
            return None;
        }
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut variables: i128 = 0;
        let mut in_variables = false;
        loop {
            let Some(end) = data[offset..].iter().position(|&byte| byte == b'\n') else {
                return Some("unterminated header".to_string());
            };
            let line: String = data[offset..offset + end]
                .iter()
                .map(|&byte| {
                    if byte < 0x80 {
                        char::from(byte)
                    } else {
                        '\u{fffd}'
                    }
                })
                .collect();
            offset += end + 1;
            if line.starts_with("Binary:") {
                break;
            }
            if line.starts_with("Values:") {
                return Some("ASCII raw files are not supported".to_string());
            }
            if in_variables && (line.starts_with('\t') || line.starts_with(' ')) {
                if line.split(is_space).filter(|part| !part.is_empty()).count() < 2 {
                    return Some(format!("bad variable line {}", quoted(&line)));
                }
                variables += 1;
                continue;
            }
            in_variables = false;
            let (key, value) = line.split_once(':').unwrap_or((line.as_str(), ""));
            let (key, value) = (key.trim_matches(is_space), value.trim_matches(is_space));
            match fields.iter_mut().find(|(found, _)| found == key) {
                Some(field) => field.1 = value.to_string(),
                None => fields.push((key.to_string(), value.to_string())),
            }
            if key == "Variables" {
                in_variables = true;
            }
        }
        let field = |key: &str| {
            fields
                .iter()
                .find(|(found, _)| found == key)
                .and_then(|(_, value)| PythonInt::parse(value))
        };
        let (Some(count), Some(points)) = (field("No. Variables"), field("No. Points")) else {
            let shown: Vec<String> = fields
                .iter()
                .map(|(key, value)| format!("{}: {}", quoted(key), quoted(value)))
                .collect();
            return Some(format!("bad header: {{{}}}", shown.join(", ")));
        };
        if count.small() != Some(variables) {
            return Some(format!(
                "expected {} variables, found {variables}",
                count.written()
            ));
        }
        if points.negative {
            // The Python reads no data then, but raises no RawFileError.
            return None;
        }
        let complex = fields
            .iter()
            .any(|(key, value)| key == "Flags" && value.contains("complex"));
        // A point's bytes, of as many variables as its lines name.
        let width = variables * if complex { 16 } else { 8 };
        let size = if width == 0 || points.digits == "0" {
            0
        } else {
            match points.small().and_then(|points| points.checked_mul(width)) {
                Some(size) => size,
                None => return Some("truncated data".to_string()),
            }
        };
        let at = i128::try_from(offset)
            .ok()
            .and_then(|offset| offset.checked_add(size));
        match at.and_then(|at| usize::try_from(at).ok()) {
            Some(at) if at <= data.len() => offset = at,
            _ => return Some("truncated data".to_string()),
        }
    }
    None
}

/// Whether `raw_plot` reads each plot of `data` within its bytes: its own
/// walk of the plots' headers, by its own rules, in checked arithmetic, so
/// that the counts checked are the ones that it reads. Each line read
/// lossily as UTF-8, its fields' keys and values trimmed of Rust's
/// whitespace, the last field of a key the one read, its variables' lines
/// split at Rust's whitespace, its counts `usize`s. False where a plot's
/// data would end past the file's end, or past what a `usize` holds, which
/// `raw_plot` would compute unchecked (`start + size`); true where it reads
/// every plot within the file, or refuses one by its own check first.
fn within(data: &[u8]) -> bool {
    let mut offset = 0usize;
    while offset < data.len() {
        if data[offset..].iter().all(u8::is_ascii_whitespace) {
            return true;
        }
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut variables = 0usize;
        let mut in_variables = false;
        loop {
            let Some(end) = data[offset..].iter().position(|&byte| byte == b'\n') else {
                return true;
            };
            let line = String::from_utf8_lossy(&data[offset..offset + end]).into_owned();
            offset += end + 1;
            if line.starts_with("Binary:") {
                break;
            }
            if line.starts_with("Values:") {
                return true;
            }
            if in_variables && (line.starts_with('\t') || line.starts_with(' ')) {
                if line.split_whitespace().count() < 2 {
                    return true;
                }
                variables += 1;
                continue;
            }
            in_variables = false;
            let (key, value) = line.split_once(':').unwrap_or((line.as_str(), ""));
            let key = key.trim();
            if key == "Variables" {
                in_variables = true;
            }
            fields.push((key.to_string(), value.trim().to_string()));
        }
        let field = |key: &str| {
            fields
                .iter()
                .rev()
                .find(|(found, _)| found == key)
                .map(|(_, value)| value.as_str())
        };
        let count = field("No. Variables").and_then(|value| value.parse::<usize>().ok());
        let points = field("No. Points").and_then(|value| value.parse::<usize>().ok());
        let (Some(count), Some(points)) = (count, points) else {
            return true;
        };
        if variables != count {
            return true;
        }
        let complex = field("Flags").is_some_and(|flags| flags.contains("complex"));
        let Some(size) = count
            .checked_mul(if complex { 2 } else { 1 })
            .and_then(|width| points.checked_mul(width))
            .and_then(|values| values.checked_mul(8))
        else {
            return true;
        };
        match offset.checked_add(size) {
            Some(end) if end <= data.len() => offset = end,
            _ => return false,
        }
    }
    true
}

/// The plots of a raw file, `data`, as `raw_plot` reads them; refused as
/// rawfile.py's `read` refused it, a RawFileError in its words, which a
/// walk of its headers as the Python reads them finds first
/// (`raw_file_words`), as ngspice writes them. A file that `raw_plot`
/// would read past its end, by its own reading of a header that ngspice
/// never writes, is refused as truncated before `raw_plot` reads it
/// (`within`), so that no header's count makes it overflow or allocate;
/// and `raw_plot` refuses the rest of what it can't read in its own words.
pub fn read_plots(data: &[u8]) -> Result<Vec<Plot>, Raised> {
    let refused = |words: String| Raised::new(Class::RawFileError, words);
    if let Some(words) = raw_file_words(data) {
        return Err(refused(words));
    }
    if !within(data) {
        return Err(refused("truncated data".to_string()));
    }
    raw_plot::read(data).map_err(|error| refused(error.0))
}

/// The analyses of `simulated`, of its session in `stages`, held by
/// `verify` before anything of them is decoded, as prepared.rs's `data_of`
/// holds a session's read-back of the stress that its simulator simulated:
/// each its plot, its file as its stage's index names it, read whole from
/// its Arrow file, of its analysis's role, and named by its bindings
/// (`Names`). `verify` is given the session that is decoded, and what it
/// raises is the reading's error.
pub fn session_analyses(
    stages: &Stages,
    simulated: &Simulated,
    verify: impl FnOnce(&Session) -> Result<(), Raised>,
) -> Result<Vec<Analysis>, Unreadable> {
    let session = held_result(stages, simulated, verify)?;
    let names = Names::of(simulated).map_err(Unreadable::Raised)?;
    analysis_plots(simulated, &session, |plot, _| {
        Ok(Analysis::of(
            raw_plot_of(&plot).map_err(unparsed)?,
            names.clone(),
        ))
    })
}

/// Where a session's plot is, as a period that names its rows names it
/// (readings.proto's `Stored`): the position of the results directory that
/// holds its session in the list of the pool's (`Session::found_in`), the
/// session's directory's name, and the plot's file in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub results: usize,
    pub session: String,
    pub file: String,
}

/// An analysis's plot, mapped, where it is, and the labels of what its
/// simulation's readers bind.
#[derive(Debug)]
pub struct Mapped {
    pub plot: Waveforms,
    pub place: Place,
    pub names: Names,
}

/// The plots of `simulated`'s analyses, of its session in `stages`, held by
/// `verify` before anything of them is decoded, refused as
/// `session_analyses` refuses them, in its order and its words; each
/// mapped, none of its values read, with its place.
pub fn session_plots(
    stages: &Stages,
    simulated: &Simulated,
    verify: impl FnOnce(&Session) -> Result<(), Raised>,
) -> Result<Vec<Mapped>, Unreadable> {
    let session = held_result(stages, simulated, verify)?;
    let names = Names::of(simulated).map_err(Unreadable::Raised)?;
    let results = session.found_in().unwrap_or_default();
    let name = session.name().to_string();
    analysis_plots(simulated, &session, |plot, file| {
        Ok(Mapped {
            plot,
            place: Place {
                results,
                session: name.clone(),
                file: file.to_string(),
            },
            names: names.clone(),
        })
    })
}

/// A ValueError of `words`, as a session's analyses are refused.
fn refused(words: String) -> Unreadable {
    Unreadable::Raised(Raised::new(Class::ValueError, words))
}

/// A plot that the reader refuses: a RawFileError, as a raw plot that
/// rawfile.py's reader refused was, so that a reading records the class that
/// it recorded; its words are the reader's.
fn unparsed(words: String) -> Unreadable {
    Unreadable::Raised(Raised::new(Class::RawFileError, words))
}

/// The session of `simulated` in `stages`, held by `verify` before anything
/// of it is decoded.
fn held_result(
    stages: &Stages,
    simulated: &Simulated,
    verify: impl FnOnce(&Session) -> Result<(), Raised>,
) -> Result<Session, Unreadable> {
    let session = stages
        .session(simulated.member, false)
        .map_err(Unreadable::Unread)?;
    verify(&session).map_err(Unreadable::Raised)?;
    Ok(session)
}

/// What `found` makes of each analysis's plot of `simulated`, of its session
/// `session`, mapped, with its file's name, in its analyses' order: refused
/// where its analyses and its plots don't pair, or a plot is missing, of no
/// bytes, as a raw file of none held no plot, of another analysis's role,
/// or isn't a plot that the reader reads.
fn analysis_plots<T>(
    simulated: &Simulated,
    session: &Session,
    mut found: impl FnMut(Waveforms, &str) -> Result<T, Unreadable>,
) -> Result<Vec<T>, Unreadable> {
    let key = &simulated.member.key;
    let analyses = &simulated.simulation.analyses;
    let files: &[String] = simulated
        .located
        .outputs
        .as_option()
        .map(|outputs| outputs.analyses.as_slice())
        .unwrap_or_default();
    if analyses.len() != files.len() {
        return Err(refused("invalid session analysis metadata".to_string()));
    }
    let fault = |unread: Unread| match unread {
        Unread::Data(words) => unparsed(words),
        unread => Unreadable::Unread(unread),
    };
    let mut each = Vec::with_capacity(files.len());
    for (analysis, file) in analyses.iter().zip(files) {
        let invalid = || format!("invalid analysis {file} in {key}");
        let role = stages::role(analysis).map_err(|_| refused(invalid()))?;
        let plot = match session.plot(file).map_err(fault)? {
            Some(spec_decode::results::Opened::Plot(plot)) => plot,
            Some(spec_decode::results::Opened::Empty) => return Err(refused(invalid())),
            None => return Err(refused(format!("missing analysis {file} in {key}"))),
        };
        if plot.plot() != role {
            return Err(refused(invalid()));
        }
        each.push(found(plot, file)?);
    }
    Ok(each)
}

/// A value of each terminal of each device of the block, by the device's
/// name in its flat netlist and the terminal, in the order of
/// `flat_devices` and of its terminals.
pub type Terminals<T> = Dict<String, Dict<String, T>>;

/// Of each device of `dut` placed in `bench` matching `keep`, the value that
/// `read` gives each terminal of the device numbered `k` (its original index
/// in `flat_devices`).
fn each_matching<'a, T>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    mut keep: impl FnMut(&Device) -> bool,
    mut read: impl FnMut(usize, &str) -> Result<T, Raised>,
) -> Result<Terminals<T>, Raised> {
    let (_, found) = placed_in(bench, dut)?;
    let mut values = Dict::new();
    for (k, placed) in found.iter().enumerate() {
        if !keep(&placed.device) {
            continue;
        }
        let mut terminals = Dict::new();
        for (terminal, _) in &placed.nets {
            terminals.insert(terminal.clone(), read(k, terminal)?);
        }
        values.insert(placed.flat.clone(), terminals);
    }
    Ok(values)
}

/// Of each device of `dut` placed in `bench`, the value that `read` gives
/// each terminal of the device numbered `k`.
fn each<'a, T>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    read: impl FnMut(usize, &str) -> Result<T, Raised>,
) -> Result<Terminals<T>, Raised> {
    each_matching(bench, dut, |_| true, read)
}

/// The current into each terminal of each device of `dut`, in amperes, at
/// the operating point of `result`, of `held_devices(bench, dut, ...)`: the
/// current out of its source, which flows from p, the held net, through it
/// to ground (operating_point.py's `read_currents`).
pub fn read_currents<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
) -> Result<Terminals<f64>, Raised> {
    each(bench, dut, |k, terminal| {
        Ok(-result.scalar_i(&format!("V{k}_{terminal}"))?)
    })
}

/// The voltage of each terminal of each device of `dut`, in volts, at the
/// operating point of `result`, of `held_devices(bench, dut, ...)`: its held
/// net's, `n<k>_<terminal>` (operating_point.py's `read_voltages`).
pub fn read_voltages<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
) -> Result<Terminals<f64>, Raised> {
    each(bench, dut, |k, terminal| {
        result.scalar_v(&format!("n{k}_{terminal}"), &[])
    })
}

/// The current into each terminal of each device of `dut`, in amperes, at
/// each time of `result`, a transient of `metered(bench, dut)`: its 0 V
/// source's, which flows from p, the net, through it to the terminal
/// (operating_point.py's `metered_currents`).
pub fn metered_currents<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
) -> Result<Terminals<Vec<f64>>, Raised> {
    metered_currents_with_mode(bench, dut, result, Metering::All)
}

/// Like [`metered_currents`], reading only devices metered under `mode`
/// (preserving each device's `flat_devices` index `k`).
pub fn metered_currents_with_mode<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
    mode: Metering,
) -> Result<Terminals<Vec<f64>>, Raised> {
    each_matching(
        bench,
        dut,
        |device| mode.meters(device),
        |k, terminal| Ok(real(result.i(&format!("VMETERED{k}_{terminal}"))?)),
    )
}

/// `values`, of the units of the block's devices, by device: what `sum` makes
/// of each terminal's of all of a device's units, in their order. A device's
/// own values, before layout, are those of its one unit.
pub fn by_device<T, U>(values: Terminals<T>, sum: impl Fn(Vec<T>) -> U) -> Terminals<U> {
    let mut gathered: Dict<String, Dict<String, Vec<T>>> = Dict::new();
    for (name, terminals) in values {
        let device = device_of(&name).to_string();
        if gathered.get(&device).is_none() {
            gathered.insert(device.clone(), Dict::new());
        }
        let found = gathered.get_mut(&device).expect("inserted above");
        for (terminal, value) in terminals {
            match found.get_mut(&terminal) {
                Some(units) => units.push(value),
                None => {
                    found.insert(terminal, vec![value]);
                }
            }
        }
    }
    gathered
        .into_iter()
        .map(|(device, terminals)| {
            let summed = terminals
                .into_iter()
                .map(|(terminal, units)| (terminal, sum(units)))
                .collect();
            (device, summed)
        })
        .collect()
}

/// Ground port names of `bench`'s top module.
fn ground_nets(bench: &Package) -> HashSet<&str> {
    bench
        .modules
        .iter()
        .find(|m| m.name == bench.top)
        .map(|m| {
            m.ports
                .iter()
                .filter(|p| p.role.as_known() == Some(port::Role::GROUND))
                .map(|p| p.name.as_str())
                .collect()
        })
        .unwrap_or_default()
}

/// Whether terminal net path `at` is connected to a ground port of `bench`.
fn is_ground(at: &[String], grounds: &HashSet<&str>) -> bool {
    at.len() == 1 && grounds.contains(at[0].as_str())
}

/// The voltage of each terminal of each device of `dut`, in volts, at each
/// time of `result`, a transient of `metered(bench, dut)`: the net on the
/// circuit side of its 0 V source (`flat_net`), or 0 V for a terminal on the
/// testbench's ground.
pub fn metered_voltages<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
) -> Result<Terminals<Vec<f64>>, Raised> {
    let dut = dut.into();
    let (_, found) = placed_in(bench, dut)?;
    let grounds = ground_nets(bench);
    let mut ground_len: Option<usize> = None;
    let mut values = Dict::new();
    let mut ports = Dict::new();
    for (port, net) in port_nets(bench, dut)? {
        let volts = if grounds.contains(net.as_str()) {
            vec![0.0; result.x()?.len()]
        } else {
            real(result.v(&net, &[])?)
        };
        ports.insert(port, volts);
    }
    for placed in &found {
        let mut terminals = Dict::new();
        for (terminal, at) in &placed.nets {
            let volts = if is_ground(at, &grounds) {
                let len = match ground_len {
                    Some(n) => n,
                    None => {
                        let n = result.x()?.len();
                        ground_len = Some(n);
                        n
                    }
                };
                vec![0.0; len]
            } else {
                real(result.v(&flat_net(at), &[])?)
            };
            terminals.insert(terminal.clone(), volts);
        }
        values.insert(placed.flat.clone(), terminals);
    }
    if dut.extracted.is_some() {
        values.insert(PORTS.to_string(), ports);
    }
    Ok(values)
}

/// A terminal's series of a period that names its plot's rows, as a recipe
/// over the plot's columns (readings.proto's `StoredTerminal`): identically
/// zero (a terminal on the testbench's ground); a column's values; or a
/// channel's current, its static drain current's column, a magnitude, signed
/// at each row by its drain's voltage less its source's (`channel_current`,
/// where `None` on either side denotes ground, 0 V), as `channels_of`
/// computes it; or the sum of several.
#[derive(Clone, Debug, PartialEq)]
pub enum Recipe {
    Zero,
    Column(usize),
    /// The sum of the columns, two or more: the current into a terminal of
    /// several units, each metered.
    Sum(Vec<usize>),
    /// `own`'s sum, and `weight` of the current into the wiring of its net,
    /// `wire`, the `at`th of the period's (`wired_current_columns`).
    Wired {
        own: Vec<usize>,
        weight: f64,
        at: usize,
        wire: Rc<WireColumns>,
    },
    Signed {
        magnitude: usize,
        drain: Option<usize>,
        source: Option<usize>,
    },
}

impl Recipe {
    /// Its column index when this recipe reads a single plot column, or `None`
    /// when it is `Zero`.
    fn voltage_column(&self) -> Option<usize> {
        match self {
            Recipe::Zero => None,
            Recipe::Column(col) => Some(*col),
            Recipe::Sum(_) | Recipe::Wired { .. } | Recipe::Signed { .. } => {
                unreachable!("a voltage recipe is Zero or Column")
            }
        }
    }

    /// Its value at `row` of `plot`, each column's value read of its batch.
    pub fn value(&self, plot: &Waveforms, row: usize) -> Result<f64, Raised> {
        let at = |column: usize| plot.value(column, row).map_err(read_error);
        Ok(match self {
            Recipe::Zero => 0.0,
            Recipe::Column(column) => at(*column)?,
            Recipe::Sum(columns) => {
                let mut sum = 0.0;
                for &column in columns {
                    sum += at(column)?;
                }
                sum
            }
            Recipe::Wired {
                own, weight, wire, ..
            } => {
                let all = |columns: &[usize]| -> Result<Vec<f64>, Raised> {
                    columns.iter().map(|&column| at(column)).collect()
                };
                let port = wire.port.map(at).transpose()?;
                wired_current(all(own)?, *weight, port, all(&wire.taken)?)
            }
            Recipe::Signed {
                magnitude,
                drain,
                source,
            } => {
                let d = match drain {
                    Some(col) => at(*col)?,
                    None => 0.0,
                };
                let s = match source {
                    Some(col) => at(*col)?,
                    None => 0.0,
                };
                channel_current(d, s, at(*magnitude)?)
            }
        })
    }
}

/// Of each device of `dut` placed in `bench`, the column of `columns`, a
/// mapped transient of `metered(bench, dut)`, of each terminal's current,
/// as `metered_currents` reads them, refused as it refuses them.
pub fn metered_current_columns<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    columns: &Columns,
) -> Result<Terminals<usize>, Raised> {
    metered_current_columns_with_mode(bench, dut, columns, Metering::All)
}

/// Like [`metered_current_columns`], reading only devices metered under `mode`
/// (preserving each device's `flat_devices` index `k`).
pub fn metered_current_columns_with_mode<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    columns: &Columns,
    mode: Metering,
) -> Result<Terminals<usize>, Raised> {
    each_matching(
        bench,
        dut,
        |device| mode.meters(device),
        |k, terminal| columns.i(&format!("VMETERED{k}_{terminal}")),
    )
}

/// The columns whose sum is the current into a net's wiring: what enters the
/// block at its port of the net, none of a net inside it, less what enters each
/// unit on it.
#[derive(Clone, Debug, PartialEq)]
pub struct WireColumns {
    pub port: Option<usize>,
    pub taken: Vec<usize>,
}

/// Of each device of `extracted`, for each terminal its units' values of their
/// own meters, the place of its net among the extraction's (`wires`) and its
/// part of what the net's wiring takes; and of each of those nets, its port's
/// value and its units'. `read` gives a 0 V source's value by its name.
#[allow(clippy::type_complexity)]
fn wired<T: Clone>(
    circuit: &Package,
    extracted: &Extraction,
    read: impl Fn(&str) -> Result<T, Raised>,
) -> Result<(Terminals<(Vec<T>, f64, usize)>, Vec<(Option<T>, Vec<T>)>), Raised> {
    let devices = flat_devices(circuit)?;
    let mut found: Terminals<(Vec<T>, f64, usize)> = Dict::new();
    let mut nets = Vec::new();
    for (at, wire) in extracted.wires.iter().enumerate() {
        let mut taken = Vec::with_capacity(wire.pins.len());
        for &(unit, pin, part) in &wire.pins {
            let of = &extracted.units[unit];
            let terminal = &of.pins[pin].0;
            let value = read(&meter(unit, terminal))?;
            taken.push(value.clone());
            let flat = &devices[of.device].flat;
            if found.get(flat).is_none() {
                found.insert(flat.clone(), Dict::new());
            }
            let terminals = found.get_mut(flat).expect("inserted above");
            match terminals.get_mut(terminal) {
                Some((own, weight, _)) => {
                    own.push(value);
                    *weight += part;
                }
                None => {
                    terminals.insert(terminal.clone(), (vec![value], part, at));
                }
            }
        }
        let port = wire.port.map(|port| read(&port_meter(port))).transpose()?;
        nets.push((port, taken));
    }
    Ok((found, nets))
}

/// Of each device of the extraction `extracted` of `circuit`, the recipe over
/// `columns`, a mapped transient of its metered testbench, of the current into
/// each terminal with what its net's wiring takes nearest it; and the columns of
/// each net's wiring's current.
pub fn wired_current_columns(
    circuit: &Package,
    extracted: &Extraction,
    columns: &Columns,
) -> Result<(Terminals<Recipe>, Vec<Rc<WireColumns>>), Raised> {
    let (found, nets) = wired(circuit, extracted, |source| columns.i(source))?;
    let wires: Vec<Rc<WireColumns>> = nets
        .into_iter()
        .map(|(port, taken)| Rc::new(WireColumns { port, taken }))
        .collect();
    let recipes = found
        .into_iter()
        .map(|(device, terminals)| {
            let recipes = terminals
                .into_iter()
                .map(|(terminal, (own, weight, at))| {
                    let wire = Rc::clone(&wires[at]);
                    let recipe = Recipe::Wired {
                        own,
                        weight,
                        at,
                        wire,
                    };
                    (terminal, recipe)
                })
                .collect();
            (device, recipes)
        })
        .collect();
    Ok((recipes, wires))
}

/// As [`wired_current_columns`], of `result` held whole: the currents.
pub fn wired_currents(
    circuit: &Package,
    extracted: &Extraction,
    result: &Analysis,
) -> Result<Terminals<Vec<f64>>, Raised> {
    let (found, nets) = wired(circuit, extracted, |source| Ok(real(result.i(source)?)))?;
    let times = result.x()?.len();
    let series = |(own, weight, at): (Vec<Vec<f64>>, f64, usize)| {
        let (port, taken) = &nets[at];
        (0..times)
            .map(|row| {
                wired_current(
                    own.iter().map(|unit| unit[row]),
                    weight,
                    port.as_ref().map(|port| port[row]),
                    taken.iter().map(|unit| unit[row]),
                )
            })
            .collect()
    };
    Ok(found
        .into_iter()
        .map(|(device, terminals)| {
            let terminals = terminals
                .into_iter()
                .map(|(terminal, value)| (terminal, series(value)))
                .collect();
            (device, terminals)
        })
        .collect())
}

/// Of each device of `dut` placed in `bench`, the voltage recipe of `columns`
/// for each terminal, as `metered_voltages` reads them: `Recipe::Zero` for a
/// terminal on the testbench's ground, else `Recipe::Column` of `flat_net`.
pub fn metered_voltage_columns<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    columns: &Columns,
) -> Result<Terminals<Recipe>, Raised> {
    let dut = dut.into();
    let (_, found) = placed_in(bench, dut)?;
    let grounds = ground_nets(bench);
    let mut values = Dict::new();
    let mut ports = Dict::new();
    for (port, net) in port_nets(bench, dut)? {
        let recipe = if grounds.contains(net.as_str()) {
            Recipe::Zero
        } else {
            Recipe::Column(columns.v(&net)?)
        };
        ports.insert(port, recipe);
    }
    for placed in &found {
        let mut terminals = Dict::new();
        for (terminal, at) in &placed.nets {
            let recipe = if is_ground(at, &grounds) {
                Recipe::Zero
            } else {
                Recipe::Column(columns.v(&flat_net(at))?)
            };
            terminals.insert(terminal.clone(), recipe);
        }
        values.insert(placed.flat.clone(), terminals);
    }
    if dut.extracted.is_some() {
        values.insert(PORTS.to_string(), ports);
    }
    Ok(values)
}

/// Each MOSFET's channel of `columns`, a mapped transient of the metered
/// copy of testbench `bench` whose block under test is `dut`, as recipes
/// (`Recipe`), in the order and with the refusals of `channels_of` before
/// it reads the times: its current, signed; its drain's voltage; its
/// source's. A device without a drain has no channel.
pub fn channel_recipes<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    columns: &Columns,
) -> Result<Dict<String, [Recipe; 3]>, Failure> {
    let volts = metered_voltage_columns(bench, dut, columns)?;
    let mut found = Dict::new();
    for (k, (flat, terminals)) in volts.iter().enumerate() {
        let Some(drain) = terminals.get(&"d".to_string()) else {
            continue;
        };
        let magnitude = columns.vector(channel_vector(columns.bound(), k)?)?;
        let source = terminals
            .get(&"s".to_string())
            .ok_or_else(|| Raised::key("s"))?;
        found.insert(
            flat.clone(),
            [
                Recipe::Signed {
                    magnitude,
                    drain: drain.voltage_column(),
                    source: source.voltage_column(),
                },
                drain.clone(),
                source.clone(),
            ],
        );
    }
    Ok(found)
}

/// The label of the static drain current of the device that the metered
/// testbench places as its `k`th (`metered`), `METERED<k>`, of what its
/// simulation keeps (`kept_channels` in ledare/toolbox/signoff/pools/
/// em_plan.rs), as `bound` names it: the one vector that the compile
/// program bound it to, `METERED<k>[channel_current]` (channels.py's
/// `channel_vector`). A ChannelsError where it keeps none, or several, as a
/// cell of two MOSFETs gives.
pub fn channel_vector(bound: &Names, k: usize) -> Result<&str, Raised> {
    let device = [format!("METERED{k}"), CARD.to_string()];
    let found = bound
        .kept(&device[..1])
        .or_else(|| bound.kept(&device))
        .unwrap_or_default();
    match found {
        [one] => Ok(one.as_str()),
        _ => Err(Raised::new(
            Class::ChannelsError,
            format!(
                "the metered device {k} has {} channel currents, not one: {}",
                found.len(),
                if found.is_empty() {
                    "none".to_string()
                } else {
                    found.join(", ")
                }
            ),
        )),
    }
}

/// A MOSFET's channel over a period: its current, signed by its V_DS, as
/// it runs from the higher of its drain and its source to the lower, and
/// its drain's and its source's voltages, at each of the period's times.
#[derive(Clone, Debug, PartialEq)]
pub struct Channel {
    pub amperes: Vec<f64>,
    pub drain_volts: Vec<f64>,
    pub source_volts: Vec<f64>,
}

/// Each MOSFET's channel over a period, by its name in the block's flat
/// netlist, in the order of `flat_devices`, and the period's times, in
/// seconds (channels.py's `ActivityChannels`).
#[derive(Clone, Debug, PartialEq)]
pub struct Channels {
    pub times: Vec<f64>,
    pub channels: Dict<String, Channel>,
}

/// Each MOSFET's channel current and terminals' voltages over the period
/// from `start` to `stop` of `result`, a transient of the metered copy of
/// testbench `bench` (`metered`), whose block under test is `dut`: its
/// static drain current (`channel_vector`), a magnitude, signed by its
/// V_DS, as the channel's current runs from the higher of its drain and its
/// source to the lower (channels.py's `channels_of`). A device without a
/// drain has no channel.
pub fn channels_of<'a>(
    bench: &Package,
    dut: impl Into<Under<'a>>,
    result: &Analysis,
    start: f64,
    stop: f64,
) -> Result<Channels, Failure> {
    let volts = metered_voltages(bench, dut, result)?;
    let mut series: Dict<String, Dict<String, Vec<f64>>> = Dict::new();
    for (k, (flat, terminals)) in volts.iter().enumerate() {
        let Some(drain) = terminals.get(&"d".to_string()) else {
            continue;
        };
        let current = real(result.vector(channel_vector(result.bound(), k)?)?);
        let source = terminals
            .get(&"s".to_string())
            .ok_or_else(|| Raised::key("s"))?;
        let id: Vec<f64> = drain
            .iter()
            .zip(source)
            .zip(&current)
            .map(|((d, s), i)| channel_current(*d, *s, *i))
            .collect();
        let mut channel = Dict::new();
        channel.insert("id".to_string(), id);
        channel.insert("d".to_string(), drain.clone());
        channel.insert("s".to_string(), source.clone());
        series.insert(flat.clone(), channel);
    }
    let (times, kept) = period(&result.x()?, &series, start, stop)?;
    let channels = kept
        .into_iter()
        .map(|(flat, mut channel)| {
            let mut take = |name: &str| {
                std::mem::take(
                    channel
                        .get_mut(&name.to_string())
                        .expect("a channel's series"),
                )
            };
            let found = Channel {
                amperes: take("id"),
                drain_volts: take("d"),
                source_volts: take("s"),
            };
            (flat, found)
        })
        .collect();
    Ok(Channels { times, channels })
}

/// The two units' values in `result`, of `passive_bench(unit)` at
/// `passive_analyses(unit)`, from the current of each one's source, `V1`
/// and `V2`: ohms of resistors, 1 V over the current, farads of
/// capacitors, the current's imaginary part over 2π times
/// `FREQUENCY_HZ` (operating_point.py's `passive_values`).
pub fn passive_values(unit: &Device, result: &Analysis) -> Result<(f64, f64), Raised> {
    let kind = circuit::devices::kind(unit).ok_or_else(|| {
        Raised::new(
            Class::ValueError,
            format!("device {} has no kind", quoted(&unit.name)),
        )
    })?;
    let mut values = Vec::with_capacity(2);
    for source in ["V1", "V2"] {
        let (re, im) = match result.i(source)? {
            Vector::Real(values) => (*values.first().ok_or_else(|| out_of_bounds(0))?, 0.0),
            Vector::Complex(values) => *values.first().ok_or_else(|| out_of_bounds(0))?,
        };
        values.push(match kind {
            Kind::PdkResistor => {
                if re == 0.0 {
                    return Err(Raised::new(
                        Class::ZeroDivisionError,
                        "float division by zero",
                    ));
                }
                1.0 / re.abs()
            }
            Kind::PdkCapacitor => im.abs() / (2.0 * std::f64::consts::PI * FREQUENCY_HZ),
            Kind::Mosfet
            | Kind::PdkDiode
            | Kind::IdealResistor
            | Kind::IdealCapacitor
            | Kind::IdealInductor
            | Kind::VoltageSource
            | Kind::CurrentSource
            | Kind::Vcvs
            | Kind::Vccs
            | Kind::Switch => {
                return Err(Raised::new(
                    Class::ValueError,
                    format!("{} has no units to compare", kind.name()),
                ));
            }
        });
    }
    Ok((values[0], values[1]))
}

/// `values` at `x`, of samples at `times`, increasing as a transient's
/// are, between which a value is linear: at a sample, its value, of the
/// last of several samples there; before the first and after the last,
/// theirs; between two, the left one's value and the slope between them
/// times the distance from it, where both are finite. Of two where one is
/// infinite and the other finite, the infinite one; of two equal
/// infinities, that one; of opposite infinities or a NaN, the line's NaN,
/// as NumPy's `interp` is observed to give them.
fn interpolated(x: f64, times: &[f64], values: &[f64]) -> f64 {
    // The last sample at or before `x`.
    let after = times.partition_point(|&t| t <= x);
    signoff_readings::interpolated_after(x, after, times.len(), |i| times[i], |i| values[i])
}

/// The check's error of a period from `start` to `stop` that isn't within
/// a transient from `first` to `last`.
fn outside(start: f64, stop: f64, first: f64, last: f64) -> Failure {
    Failure::Reported(format!(
        "the period from {} s to {} s isn't within the transient's {} s to {} s",
        format_g(start),
        format_g(stop),
        format_g(first),
        format_g(last)
    ))
}

/// Whether a period from `start` to `stop` is within a transient from
/// `first` to `last`, its stop within its last time by a relative 1e-9.
fn in_transient(start: f64, stop: f64, first: f64, last: f64) -> bool {
    first <= start && start < stop && stop <= last * (1.0 + 1e-9)
}

/// A reader's error of a plot that it opened, which no plot that it opened
/// gives: a RawFileError, as a plot that it refuses is.
fn read_error(error: ReadError) -> Raised {
    Raised::new(Class::RawFileError, error.0)
}

/// Where the period from `start` to `stop` is in `plot`, whose times are
/// its column `time`, as `period` keeps it of the times held whole: refused
/// as `period` refuses it, of no times its IndexError and of a period
/// outside the transient the check's error; then where its rows are, as
/// `rows_of` finds them, which a period names: the rows at or before the
/// start a prefix of the plot, those after it a suffix, and none but rows
/// whose times aren't numbers between them; none where they aren't, as
/// where a time decreases to the start or below after one past it, or a
/// time that isn't a number comes before a row at or before the start or
/// after a row after it, so that the period is held whole, as `period`
/// chooses its rows one by one. Reads the times a batch at a time,
/// borrowed from the map.
pub fn stored_rows(
    plot: &Waveforms,
    time: usize,
    start: f64,
    stop: f64,
) -> Result<Option<Rows>, Failure> {
    let points = plot.points();
    if points == 0 {
        return Err(out_of_bounds(0).into());
    }
    let first = plot.value(time, 0).map_err(read_error)?;
    let last = plot.value(time, points - 1).map_err(read_error)?;
    if !in_transient(start, stop, first, last) {
        return Err(outside(start, stop, first, last));
    }
    let times = plot.column(time).map_err(read_error)?;
    Ok(rows_of(&times, start))
}

/// The value at `start` of a series of `plot`'s rows that `value` gives,
/// row by row, as `period` interpolates it over the plot's whole time
/// column, `time` (`interpolated_after`), of `rows`, the period's: the rows
/// that the interpolation reads alone, each read of its batch.
pub fn first_value(
    plot: &Waveforms,
    time: usize,
    rows: Rows,
    start: f64,
    value: impl Fn(usize) -> Result<f64, Raised>,
) -> Result<f64, Raised> {
    first_point(
        rows,
        start,
        |row| plot.value(time, row).map_err(read_error),
        value,
    )
}

/// The times of a transient, `times`, from `start` to `stop`, its last
/// time, and `series` at them, each interpolated linearly at `start`
/// (`interpolated`), as a waveform is between a transient's times
/// (entering.py's `period`): the period that an activity's transient ends
/// with, whose currents the electromigration check holds and whose voltages
/// the voltage check. Reports a period that isn't within the transient as
/// the check's error (an ElectromigrationError).
#[allow(clippy::type_complexity)]
pub fn period(
    times: &[f64],
    series: &Dict<String, Dict<String, Vec<f64>>>,
    start: f64,
    stop: f64,
) -> Result<(Vec<f64>, Dict<String, Dict<String, Vec<f64>>>), Failure> {
    let (Some(&first), Some(&last)) = (times.first(), times.last()) else {
        return Err(out_of_bounds(0).into());
    };
    if !in_transient(start, stop, first, last) {
        return Err(outside(start, stop, first, last));
    }
    let keep: Vec<usize> = (0..times.len()).filter(|&i| times[i] > start).collect();
    let mut kept_times = Vec::with_capacity(keep.len() + 1);
    kept_times.push(start);
    kept_times.extend(keep.iter().map(|&i| times[i]));
    let mut kept = Dict::new();
    for (device, terminals) in series.iter() {
        let mut values = Dict::new();
        for (terminal, waveform) in terminals.iter() {
            if waveform.len() != times.len() {
                return Err(Raised::new(
                    Class::ValueError,
                    "fp and xp are not of the same length.",
                )
                .into());
            }
            let mut at = Vec::with_capacity(keep.len() + 1);
            at.push(interpolated(start, times, waveform));
            at.extend(keep.iter().map(|&i| waveform[i]));
            values.insert(terminal.clone(), at);
        }
        kept.insert(device.clone(), values);
    }
    Ok((kept_times, kept))
}

#[cfg(test)]
#[path = "extract_tests.rs"]
mod tests;
