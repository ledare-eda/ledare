// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What sign-off's own measurements read of their simulations' results, as
//! ledare/signoff/symmetry/operating_point.py and ledare/signoff/channels.py,
//! which step 8 deleted, and electromigration/entering.py read them:
//!
//! - an analysis's vectors, as a measurement type's `Result` reads them of
//!   ngspice's raw plots (`Analysis`), each session's plots read from their
//!   Arrow files through `spec_decode`'s `Results`, which keeps no session's
//!   result, and held by its caller's check before they are decoded
//!   (`session_analyses`, prepared.rs's `data_of`);
//! - each device's terminals' currents and voltages at a held DC state
//!   (`read_currents`, `read_voltages`) and over a metered transient
//!   (`metered_currents`, `metered_voltages`), by the device's name in the
//!   block's flat netlist and the terminal;
//! - each MOSFET's channel current over a period (`channel_vector`,
//!   `channels_of`), and two passive units' values (`passive_values`);
//! - the period that an activity's transient ends with, each value
//!   interpolated linearly at its start (`period`).
//!
//! What the Python raised, these fail with, by its class and its words
//! (`Raised`); what a check reports, an `ElectromigrationError`, is
//! `Failure::Reported`.

use std::collections::HashMap;

use circuit::devices::Kind;
use circuit_rust_proto::ledare::{Device, Package};
use ledare_literals::quoted;
use python_format::{format_g, is_space};
use raw_plot::{Plot, Vector};
use signoff_readings::{Class, Dict, Failure, Raised};
use spec_decode::results::{Opened, Results, SessionFiles, Unread, raw_plot_of};

use crate::transform::{FREQUENCY_HZ, GROUND, placed_in};

/// A preparation's session, as the runner's crate of the plan holds it.
pub use preparation_rust_proto::ledare::spec::PreparedSession;

/// The vectors of one analysis, as a measurement type's `Result` reads them:
/// its raw plot's, each by its name in lower case, as ngspice writes it, a
/// later vector of a name in an earlier one's place, a complex plot's
/// values as Python's `re + 1j * im` makes them (`python_complex`).
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    plot: Plot,
    /// Each name once, in the order of its first variable (the dict's).
    names: Vec<String>,
    /// The index of each name's last variable.
    last: HashMap<String, usize>,
}

impl Analysis {
    /// The analysis of `plot`.
    pub fn of(plot: Plot) -> Analysis {
        let mut names = Vec::new();
        let mut last = HashMap::new();
        for (index, variable) in plot.variables.iter().enumerate() {
            if last.insert(variable.name.clone(), index).is_none() {
                names.push(variable.name.clone());
            }
        }
        Analysis { plot, names, last }
    }

    /// The vectors' names, each once, in the order of their first
    /// variables (`list(result.plot.vectors)`).
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// The vector `name`, in lower case, as `Result._vector` finds it; a
    /// KeyError naming the vectors that the results have where they lack
    /// it.
    pub fn vector(&self, name: &str) -> Result<Vector, Raised> {
        match self.last.get(&name.to_lowercase()) {
            Some(&index) => Ok(match self.plot.vector(index) {
                Vector::Complex(values) => {
                    Vector::Complex(values.into_iter().map(python_complex).collect())
                }
                real => real,
            }),
            None => {
                let mut known: Vec<&str> = self.names.iter().map(String::as_str).collect();
                known.sort_unstable();
                Err(Raised::new(
                    Class::KeyError,
                    format!(
                        "no vector {} in the results (they have: {}); nets inside instances \
                         must be named in the simulation's probes",
                        quoted(name),
                        known.join(", ")
                    ),
                ))
            }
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
    /// first, "v(xDUT.xX1.mid)" (`Result.v`): of the testbench's ground,
    /// zeros.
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
        let mut name: Vec<String> = inside.iter().map(|i| format!("x{i}")).collect();
        name.push(net.to_string());
        self.vector(&format!("v({})", name.join(".")))
    }

    /// The current through voltage source `source`, from p through the
    /// source to n (`Result.i`).
    pub fn i(&self, source: &str) -> Result<Vector, Raised> {
        self.vector(&format!("i(v{source})"))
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

/// The analyses of `session`, of its files in `results`, held by `verify`
/// before anything of them is decoded, as prepared.rs's `data_of` holds a
/// session's read-back of the stress that ngspice simulated: each its plot,
/// `<seed>_<index>.raw`, read whole from its Arrow file, whose name starts
/// with the analysis's prefix. `verify` is given the files that are
/// decoded, a request's own of a session of several, and what it raises is
/// the reading's error.
pub fn session_analyses(
    results: &mut Results,
    session: &PreparedSession,
    verify: impl FnOnce(&SessionFiles) -> Result<(), Raised>,
) -> Result<Vec<Analysis>, Unreadable> {
    let result = results
        .result(&session.digest, session.mismatch_models)
        .map_err(Unreadable::Unread)?;
    verify(&result).map_err(Unreadable::Raised)?;
    let refused = |words: String| Unreadable::Raised(Raised::new(Class::ValueError, words));
    // A plot that the reader refuses is a RawFileError, as a raw plot that
    // rawfile.py's reader refused was, so that a reading records the class
    // that it recorded; its words are the reader's. A file of no bytes holds
    // no plot, as a raw file of none, which `invalid` refuses as it did.
    let unparsed = |words: String| Unreadable::Raised(Raised::new(Class::RawFileError, words));
    if session.commands.len() != session.plot_prefixes.len() {
        return Err(refused("invalid session analysis metadata".to_string()));
    }
    let mut analyses = Vec::with_capacity(session.plot_prefixes.len());
    for (index, prefix) in session.plot_prefixes.iter().enumerate() {
        let name = format!("{}_{index}.raw", session.seed);
        let invalid = || format!("invalid analysis {name} in {}", session.digest);
        let plot = match result.plot(&name) {
            Ok(Some(Opened::Plot(plot))) => plot,
            Ok(Some(Opened::Empty)) => return Err(refused(invalid())),
            Ok(None) => {
                return Err(refused(format!(
                    "missing analysis {name} in {}",
                    session.digest
                )));
            }
            Err(Unread::Data(words)) => return Err(unparsed(words)),
            Err(unread) => return Err(Unreadable::Unread(unread)),
        };
        if !plot.plot().to_lowercase().starts_with(prefix.as_str()) {
            return Err(refused(invalid()));
        }
        let plot = raw_plot_of(&plot).map_err(unparsed)?;
        analyses.push(Analysis::of(plot));
    }
    Ok(analyses)
}

/// A value of each terminal of each device of the block, by the device's
/// name in its flat netlist and the terminal, in the order of
/// `flat_devices` and of its terminals.
pub type Terminals<T> = Dict<String, Dict<String, T>>;

/// Of each device of `dut` placed in `bench`, the value that `read` gives
/// each terminal of the device numbered `k`.
fn each<T>(
    bench: &Package,
    dut: &Package,
    mut read: impl FnMut(usize, &str) -> Result<T, Raised>,
) -> Result<Terminals<T>, Raised> {
    let (_, found) = placed_in(bench, dut)?;
    let mut values = Dict::new();
    for (k, placed) in found.iter().enumerate() {
        let mut terminals = Dict::new();
        for (terminal, _) in &placed.nets {
            terminals.insert(terminal.clone(), read(k, terminal)?);
        }
        values.insert(placed.flat.clone(), terminals);
    }
    Ok(values)
}

/// The current into each terminal of each device of `dut`, in amperes, at
/// the operating point of `result`, of `held_devices(bench, dut, ...)`: the
/// current out of its source, which flows from p, the held net, through it
/// to ground (operating_point.py's `read_currents`).
pub fn read_currents(
    bench: &Package,
    dut: &Package,
    result: &Analysis,
) -> Result<Terminals<f64>, Raised> {
    each(bench, dut, |k, terminal| {
        Ok(-result.scalar_i(&format!("V{k}_{terminal}"))?)
    })
}

/// The voltage of each terminal of each device of `dut`, in volts, at the
/// operating point of `result`, of `held_devices(bench, dut, ...)`: its held
/// net's, `n<k>_<terminal>` (operating_point.py's `read_voltages`).
pub fn read_voltages(
    bench: &Package,
    dut: &Package,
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
pub fn metered_currents(
    bench: &Package,
    dut: &Package,
    result: &Analysis,
) -> Result<Terminals<Vec<f64>>, Raised> {
    each(bench, dut, |k, terminal| {
        Ok(real(result.i(&format!("VMETERED{k}_{terminal}"))?))
    })
}

/// The voltage of each terminal of each device of `dut`, in volts, at each
/// time of `result`, a transient of `metered(bench, dut)`: its 0 V source's
/// net on the device's side, `metered<k>_<terminal>` (operating_point.py's
/// `metered_voltages`).
pub fn metered_voltages(
    bench: &Package,
    dut: &Package,
    result: &Analysis,
) -> Result<Terminals<Vec<f64>>, Raised> {
    each(bench, dut, |k, terminal| {
        Ok(real(result.v(&format!("metered{k}_{terminal}"), &[])?))
    })
}

/// Of `names`, a result's vectors, the static drain current of the device
/// that the metered testbench places as its `k`th (`metered`):
/// `i(@m.xmetered<k>.<its cell's device>[id])` of a cell that is a
/// subcircuit, `i(@mmetered<k>[id])` of one that isn't, its `i(...)`
/// optional (channels.py's `channel_vector`). A ChannelsError where none
/// is, or several are, as a cell of two MOSFETs would give.
pub fn channel_vector(names: &[String], k: usize) -> Result<&str, Raised> {
    let instance = format!("metered{k}");
    // `@m`, an optional `.` and `x`, the instance, and its `[id]`, after
    // `.` and a path without `[` where the device is inside a cell.
    let channel = |name: &str| -> bool {
        let Some(rest) = name.strip_prefix("@m") else {
            return false;
        };
        let rest = rest.strip_prefix('.').unwrap_or(rest);
        let rest = rest.strip_prefix('x').unwrap_or(rest);
        let Some(rest) = rest.strip_prefix(instance.as_str()) else {
            return false;
        };
        let Some(path) = rest.strip_suffix("[id]") else {
            return false;
        };
        path.is_empty() || (path.starts_with('.') && !path.contains('['))
    };
    let found: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(
            |name| match name.strip_prefix("i(").and_then(|n| n.strip_suffix(')')) {
                Some(inner) => channel(inner),
                None => channel(name),
            },
        )
        .collect();
    match found[..] {
        [one] => Ok(one),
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

/// The sign of `x`: 1 above zero, -1 below it, zero at either zero, and
/// NaN of NaN (NumPy's `sign`).
fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else if x == 0.0 {
        0.0
    } else {
        x
    }
}

/// Each MOSFET's channel current and terminals' voltages over the period
/// from `start` to `stop` of `result`, a transient of the metered copy of
/// testbench `bench` (`metered`), whose block under test is `dut`: its
/// static drain current (`channel_vector`), a magnitude, signed by its
/// V_DS, as the channel's current runs from the higher of its drain and its
/// source to the lower (channels.py's `channels_of`). A device without a
/// drain has no channel.
pub fn channels_of(
    bench: &Package,
    dut: &Package,
    result: &Analysis,
    start: f64,
    stop: f64,
) -> Result<Channels, Failure> {
    let volts = metered_voltages(bench, dut, result)?;
    let names = result.names();
    let mut series: Dict<String, Dict<String, Vec<f64>>> = Dict::new();
    for (k, (flat, terminals)) in volts.iter().enumerate() {
        let Some(drain) = terminals.get(&"d".to_string()) else {
            continue;
        };
        let current = real(result.vector(channel_vector(names, k)?)?);
        let source = terminals
            .get(&"s".to_string())
            .ok_or_else(|| Raised::key("s"))?;
        let id: Vec<f64> = drain
            .iter()
            .zip(source)
            .zip(&current)
            .map(|((d, s), i)| sign(d - s) * i.abs())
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
            | Kind::Vccs => {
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
    if after == 0 {
        return values[0];
    }
    let j = after - 1;
    if j == times.len() - 1 || times[j] == x {
        return values[j];
    }
    let (left, right) = (values[j], values[j + 1]);
    match (left.is_infinite(), right.is_infinite()) {
        (true, false) if !right.is_nan() => left,
        (false, true) if !left.is_nan() => right,
        (true, true) if left == right => left,
        _ => {
            let slope = (right - left) / (times[j + 1] - times[j]);
            slope * (x - times[j]) + left
        }
    }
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
    if !(first <= start && start < stop && stop <= last * (1.0 + 1e-9)) {
        return Err(Failure::Reported(format!(
            "the period from {} s to {} s isn't within the transient's {} s to {} s",
            format_g(start),
            format_g(stop),
            format_g(first),
            format_g(last)
        )));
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
