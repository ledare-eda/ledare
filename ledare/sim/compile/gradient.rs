// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Gradients across a block: where its MOSFET fingers are, and how a netlist
//! shifts each finger under a gradient (`ledare/sim/gradient.py`'s data).

use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;
use python_format::format_g;

/// Metres per nanometre, matching `ledare/sim/gradient.py`'s `_M_PER_NM`.
pub const M_PER_NM: f64 = 1e-9;

/// Polarity of a MOSFET finger or a gradient (`nmos` or `pmos`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Polarity {
    Nmos,
    Pmos,
}

impl Polarity {
    /// Parses `"nmos"` or `"pmos"`, refusing any other string in the words of
    /// `ledare/spec/measurements/framework/protocol.py`'s `_polarity`.
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "nmos" => Ok(Self::Nmos),
            "pmos" => Ok(Self::Pmos),
            _ => Err(format!(
                "a polarity of {}, neither nmos nor pmos",
                quoted(value)
            )),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Nmos => "nmos",
            Self::Pmos => "pmos",
        }
    }

    pub fn upper(self) -> &'static str {
        match self {
            Self::Nmos => "NMOS",
            Self::Pmos => "PMOS",
        }
    }
}

/// What a gradient changes: a finger's threshold voltage, or its current factor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Parameter {
    Threshold,
    CurrentFactor,
}

/// Where a MOSFET finger is: the centre of its channel, from the centre of its
/// block's cell, in nm (`ledare/sim/gradient.py`'s `Place`).
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub device: String,
    pub polarity: Polarity,
    pub x: f64,
    pub y: f64,
    pub instance: String,
}

impl Place {
    /// Converts a `ledare.sim.Place` proto message into a [`Place`], converting
    /// `x` and `y` to nanometres via `quantity::value_in`.
    pub fn from_proto(message: &compile::Place) -> Result<Self, String> {
        let polarity = Polarity::parse(&message.polarity)?;
        let x = quantity::value_in(&message.x, "nm").map_err(|e| e.to_string())?;
        let y = quantity::value_in(&message.y, "nm").map_err(|e| e.to_string())?;
        Ok(Self {
            device: message.device.clone(),
            polarity,
            x,
            y,
            instance: message.instance.clone(),
        })
    }
}

/// A linear gradient across a block, about the centre of its cell, of one
/// parameter of one polarity's fingers (`ledare/sim/gradient.py`'s `Gradient`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gradient {
    pub parameter: Parameter,
    pub polarity: Polarity,
    pub dx: f64,
    pub dy: f64,
    pub size: f64,
}

/// Knuth error-free `TwoSum` for finite binary64 operands.
#[inline]
fn two_sum(a: f64, b: f64) -> (f64, f64) {
    let s = a + b;
    let bb = s - a;
    (s, (a - (s - bb)) + (b - bb))
}

/// Dekker/Veltkamp error-free `TwoSquare`: for `|a|` in `[1e-100, 2.0]`,
/// `a * a == hi + lo` exactly over R without overflow or subnormal underflow.
#[inline]
fn two_square(a: f64) -> (f64, f64) {
    let hi = a * a;
    let c = 134_217_729.0 * a; // (2^27 + 1) * a
    let a_hi = c - (c - a);
    let a_lo = a - a_hi;
    let lo = ((a_hi * a_hi - hi) + 2.0 * a_hi * a_lo) + a_lo * a_lo;
    (hi, lo)
}

/// Rust's own near-correctly-rounded Euclidean norm for the unit-vector check
/// `abs(norm - 1) > 1e-9`:
/// - `±inf` with anything (including `NaN`) gives `+inf` (rejected);
/// - `NaN` with a finite partner gives `NaN` (accepted, as `NaN > 1e-9` is false);
/// - near the unit circle (`max(|dx|, |dy|) in [0.5, 2.0]`), evaluates
///   `sqrt(dx^2 + dy^2)` in double-double precision, avoiding glibc's
///   1-ULP-approximate `hypot` and agreeing with Python's `math.hypot` except
///   possibly within about an ULP of the `1 ± 1e-9` boundary (CPython scales
///   coordinates and sums from `1.0` with separate corrections, so the
///   operation order differs; we keep an independent pure-Rust norm rather
///   than pulling CPython-derived code into `sim_compile`).
fn hypot_for_unit_check(dx: f64, dy: f64) -> f64 {
    let (mut ax, mut ay) = (dx.abs(), dy.abs());
    if ax.is_infinite() || ay.is_infinite() {
        return f64::INFINITY;
    }
    if ax.is_nan() || ay.is_nan() {
        return f64::NAN;
    }
    if ax < ay {
        std::mem::swap(&mut ax, &mut ay);
    }
    if !(0.5..=2.0).contains(&ax) {
        return ax.hypot(ay);
    }
    if ay < 1e-100 {
        return ax;
    }
    let (x2_hi, x2_lo) = two_square(ax);
    let (y2_hi, y2_lo) = two_square(ay);
    let (s_hi, mut s_lo) = two_sum(x2_hi, y2_hi);
    s_lo += x2_lo + y2_lo;
    let h = s_hi.sqrt();
    let (h2_hi, h2_lo) = two_square(h);
    let (r_hi, r_lo) = two_sum(s_hi, -h2_hi);
    let rem = r_hi + (r_lo - h2_lo + s_lo);
    h + rem / (2.0 * h)
}

impl Gradient {
    /// Constructs a [`Gradient`], checking `abs(norm - 1) > 1e-9` using
    /// Rust's own near-correctly-rounded norm ([`hypot_for_unit_check`]),
    /// which agrees with Python's `Gradient.__post_init__` (including `NaN`
    /// and `±inf`) except possibly within about an ULP of the `1 ± 1e-9`
    /// boundary.
    pub fn new(
        parameter: Parameter,
        polarity: Polarity,
        dx: f64,
        dy: f64,
        size: f64,
    ) -> Result<Self, String> {
        if (hypot_for_unit_check(dx, dy) - 1.0).abs() > 1e-9 {
            return Err(format!(
                "a gradient's direction is a unit vector, not ({}, {})",
                ledare_literals::float(dx),
                ledare_literals::float(dy),
            ));
        }
        Ok(Self {
            parameter,
            polarity,
            dx,
            dy,
            size,
        })
    }

    /// Converts a `ledare.sim.Gradient` proto message into a [`Gradient`],
    /// matching `ledare/spec/measurements/framework/protocol.py`'s
    /// `condition_of`.
    pub fn from_proto(message: &compile::Gradient) -> Result<Self, String> {
        let polarity = Polarity::parse(&message.polarity)?;
        let (parameter, size) = match &message.size {
            Some(compile::gradient::Size::Threshold(q)) => (
                Parameter::Threshold,
                quantity::value_in(q, "V/m").map_err(|e| e.to_string())?,
            ),
            Some(compile::gradient::Size::CurrentFactor(q)) => (
                Parameter::CurrentFactor,
                quantity::value_in(q, "1/m").map_err(|e| e.to_string())?,
            ),
            None => return Err("a gradient without its size".to_string()),
        };
        Self::new(parameter, polarity, message.dx, message.dy, size)
    }

    /// The shift of the finger at `place`: of `|Vth|` in volts, or the fraction
    /// by which its current factor falls; `0.0` for a finger of the other
    /// polarity.
    pub fn shift(&self, place: &Place) -> f64 {
        if place.polarity != self.polarity {
            return 0.0;
        }
        self.size * (self.dx * place.x + self.dy * place.y) * M_PER_NM
    }

    /// Human-readable description matching `Gradient.describe` in
    /// `ledare/sim/gradient.py`.
    pub fn describe(&self) -> String {
        let (unit, name) = match self.parameter {
            Parameter::Threshold => ("V/m", "threshold"),
            Parameter::CurrentFactor => ("/m", "current factor"),
        };
        format!(
            "{} {name} gradient {} {unit} along ({}, {})",
            self.polarity.upper(),
            format_g(self.size),
            format_g(self.dx),
            format_g(self.dy),
        )
    }
}

/// A finger as a netlist writes it under a gradient: its nodes, its instance
/// multiplier's factor and the lines of the sources that it needs.
#[derive(Clone, Debug, PartialEq)]
pub struct Shifted {
    pub nodes: [String; 4],
    pub scale: f64,
    pub lines: Vec<String>,
}

/// The finger at `place`, which is SPICE instance `instance` on `nodes`
/// (drain, gate, source, bulk), under `gradient`: a source at its gate for a
/// threshold's shift, a factor of its multiplier for a current factor's.
pub fn shifted(
    gradient: &Gradient,
    place: &Place,
    instance: &str,
    nodes: [&str; 4],
    gate: Option<&str>,
    source: Option<&str>,
) -> Shifted {
    if place.polarity != gradient.polarity {
        return Shifted {
            nodes: nodes.map(str::to_string),
            scale: 1.0,
            lines: Vec::new(),
        };
    }
    let shift = gradient.shift(place);
    if gradient.parameter == Parameter::CurrentFactor {
        return Shifted {
            nodes: nodes.map(str::to_string),
            scale: 1.0 - shift,
            lines: Vec::new(),
        };
    }
    let [d, g, s, b] = nodes;
    let gate_name = match gate {
        Some(name) => name.to_string(),
        None => format!("{instance}_gradient_gate"),
    };
    let source_name = match source {
        Some(name) => name.to_string(),
        None => format!("V{instance}_gradient"),
    };
    let sign = match place.polarity {
        Polarity::Nmos => 1.0,
        Polarity::Pmos => -1.0,
    };
    let line = format!(
        "{source_name} {g} {gate_name} DC {}",
        ledare_literals::float(sign * shift),
    );
    Shifted {
        nodes: [d.to_string(), gate_name, s.to_string(), b.to_string()],
        scale: 1.0,
        lines: vec![line],
    }
}
