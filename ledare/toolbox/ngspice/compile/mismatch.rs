// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Mismatch dealt by device in Monte Carlo samples (`ledare/sim/mismatch.py`'s
//! docstring says how; proposals/done/measurement_api.md, Decided 4).
//!
//! Each device unit's standard normal value is derived solely from the sample's
//! seed and the unit's identity via an 8-byte (64-bit) RFC 7693 BLAKE2b digest
//! (`@sim_crates//:blake2`), mapped to a 52-bit half-step uniform strictly in
//! `(0, 1)`, and transformed by [`normal_inv_cdf`]. A multi-unit device's draw
//! sums its units' normals with [`exact_sum`], divides by `sqrt(n)`, and rounds
//! to 12 significant digits via `python_format::format_general`.
//!
//! # Independent algorithm provenance (not translations)
//!
//! - [`normal_inv_cdf`]: independently written in pure Rust from the published
//!   three-region minimax rational-approximation method and `PPND16`
//!   coefficient tables of Michael J. Wichura, "Algorithm AS 241: The
//!   Percentage Points of the Normal Distribution," *Applied Statistics* 37(3),
//!   1988, pp. 477–484 (~1e-16 relative accuracy across `(0, 1)`). Not
//!   translated from the paper's printed Fortran listing or from CPython's
//!   `statistics.NormalDist.inv_cdf`.
//! - [`exact_sum`]: independently written in pure Rust from Jonathan R.
//!   Shewchuk, "Adaptive Precision Floating-Point Arithmetic and Fast Robust
//!   Geometric Predicates," *Discrete & Computational Geometry* 18(3), 1997,
//!   pp. 305–363 (Theorem 7 `Two-Sum`, Theorem 12 `Grow-Expansion`, Theorem 23
//!   `Compress`), with exact IEEE-754 round-to-nearest-even extraction from the
//!   compressed nonoverlapping expansion. Not translated from CPython's
//!   `math_fsum` and does not depend on `//third_party/cpython:math`.
//!
//! Both entries are recorded under `## Not translations` in
//! `third_party/licenses/README.md`.

use std::collections::BTreeSet;

use blake2::digest::consts::U8;
use blake2::{Blake2b, Digest};
use compile_rust_proto::ledare::sim as compile;
use python_format::{format_g, format_general};

type Blake2b64 = Blake2b<U8>;

/// The deck's parameter that each dealt value is written times: `1`, and `-1`
/// in the read-back of a sample's circuit with every dealt value negated
/// (ledare/sim/readback.py).
pub const SIGN: &str = deck_words::SIGN;

/// Scale factor for 52-bit half-step uniforms: `2^52`.
const UNIFORM_SCALE: f64 = (1u64 << 52) as f64;

/// Central region half-width for Wichura's AS 241 `PPND16` (`|p - 0.5| <= 0.425`).
const AS241_CENTRAL_LIMIT: f64 = 0.425;
/// `0.425^2 = 0.180625`, origin of the central rational approximation variable.
const AS241_CENTRAL_OFFSET: f64 = 0.180625;
/// Boundary between intermediate and extreme tail regions (`r = sqrt(-ln(t)) <= 5`).
const AS241_TAIL_SPLIT: f64 = 5.0;
/// Shift for intermediate tail variable `u = r - 1.6`.
const AS241_MID_SHIFT: f64 = 1.6;

// Published Wichura (1988) AS 241 `PPND16` rational coefficients, ordered from
// degree 0 to degree 7 and rounded to exact binary64 literals.
const AS241_A: [f64; 8] = [
    3.3871328727963665,
    133.14166789178438,
    1971.5909503065513,
    13731.69376550946,
    45921.95393154987,
    67265.7709270087,
    33430.57558358813,
    2509.0809287301227,
];
const AS241_B: [f64; 8] = [
    1.0,
    42.31333070160091,
    687.1870074920579,
    5394.196021424751,
    21213.794301586597,
    39307.89580009271,
    28729.085735721943,
    5226.495278852854,
];
const AS241_C: [f64; 8] = [
    1.4234371107496835,
    4.630337846156546,
    5.769497221460691,
    3.6478483247632045,
    1.2704582524523684,
    0.2417807251774506,
    0.022723844989269184,
    0.0007745450142783414,
];
const AS241_D: [f64; 8] = [
    1.0,
    2.053191626637759,
    1.6763848301838038,
    0.6897673349851,
    0.14810397642748008,
    0.015198666563616457,
    0.0005475938084995345,
    1.0507500716444169e-09,
];
const AS241_E: [f64; 8] = [
    6.657904643501103,
    5.463784911164114,
    1.7848265399172913,
    0.29656057182850487,
    0.026532189526576124,
    0.0012426609473880784,
    2.7115555687434876e-05,
    2.0103343992922881e-07,
];
const AS241_F: [f64; 8] = [
    1.0,
    0.599832206555888,
    0.1369298809227358,
    0.014875361290850615,
    0.0007868691311456133,
    1.8463183175100548e-05,
    1.421511758316446e-07,
    2.0442631033899397e-15,
];

/// Evaluates `sum_{k=0}^{n-1} coeffs[k] * x^k` by Horner's rule.
#[inline]
fn horner(x: f64, coeffs: &[f64]) -> f64 {
    let mut acc = 0.0;
    for &c in coeffs.iter().rev() {
        acc = acc * x + c;
    }
    acc
}

/// Evaluates the standard normal quantile function `Phi^{-1}(p)` for `p`
/// strictly in `(0, 1)` using Wichura's three-region AS 241 (`PPND16`)
/// rational approximation.
pub fn normal_inv_cdf(p: f64) -> Result<f64, String> {
    if !p.is_finite() || p <= 0.0 || p >= 1.0 {
        return Err(format!("probability must lie strictly in (0, 1), got {p}"));
    }
    let q = p - 0.5;
    if q.abs() <= AS241_CENTRAL_LIMIT {
        let r = AS241_CENTRAL_OFFSET - q * q;
        return Ok(q * horner(r, &AS241_A) / horner(r, &AS241_B));
    }
    let tail = if q < 0.0 { p } else { 1.0 - p };
    let r = (-tail.ln()).sqrt();
    let magnitude = if r <= AS241_TAIL_SPLIT {
        let u = r - AS241_MID_SHIFT;
        horner(u, &AS241_C) / horner(u, &AS241_D)
    } else {
        let u = r - AS241_TAIL_SPLIT;
        horner(u, &AS241_E) / horner(u, &AS241_F)
    };
    Ok(if q < 0.0 { -magnitude } else { magnitude })
}

/// Knuth/Shewchuk error-free `Two-Sum` (Shewchuk 1997, Theorem 7): for finite
/// `a` and `b`, returns `(hi, lo)` such that `a + b == hi + lo` exactly over R,
/// or returns `Err` on intermediate binary64 overflow rather than propagating
/// `±inf` into `sum - a` (which would turn into `NaN`).
#[inline]
fn two_sum(a: f64, b: f64) -> Result<(f64, f64), String> {
    let sum = a + b;
    if !sum.is_finite() {
        return Err("intermediate overflow in exact_sum".to_string());
    }
    let b_virtual = sum - a;
    let a_virtual = sum - b_virtual;
    if !b_virtual.is_finite() || !a_virtual.is_finite() {
        return Err("intermediate overflow in exact_sum".to_string());
    }
    let b_roundoff = b - b_virtual;
    let a_roundoff = a - a_virtual;
    let lo = a_roundoff + b_roundoff;
    if !lo.is_finite() {
        return Err("intermediate overflow in exact_sum".to_string());
    }
    Ok((sum, lo))
}

/// Shewchuk `Grow-Expansion` (Theorem 12), discarding zero components while
/// maintaining the exact real sum of `expansion`. Returns `Err` if any
/// intermediate `two_sum` overflows binary64 range.
fn grow_expansion(expansion: &mut Vec<f64>, mut carry: f64) -> Result<(), String> {
    let mut write = 0usize;
    for read in 0..expansion.len() {
        let (hi, lo) = two_sum(carry, expansion[read])?;
        if lo != 0.0 {
            expansion[write] = lo;
            write += 1;
        }
        carry = hi;
    }
    expansion.truncate(write);
    if carry != 0.0 {
        expansion.push(carry);
    }
    Ok(())
}

/// Single Shewchuk `Compress` pass (Theorem 23): top-down then bottom-up
/// `two_sum` sweeps reducing adjacent overlap in `expansion`.
fn compress_once(expansion: &mut Vec<f64>) -> Result<(), String> {
    if expansion.len() <= 1 {
        return Ok(());
    }
    // Top-down pass: collect from most significant to least significant.
    let mut top_down = Vec::with_capacity(expansion.len());
    let mut q = *expansion.last().expect("non-empty");
    for &e in expansion[..expansion.len() - 1].iter().rev() {
        let (hi, lo) = two_sum(q, e)?;
        if lo != 0.0 {
            top_down.push(hi);
            q = lo;
        } else {
            q = hi;
        }
    }
    if q != 0.0 {
        top_down.push(q);
    }
    top_down.reverse();

    // Bottom-up pass: re-sweep from least significant to most significant.
    expansion.clear();
    let Some((&first, rest)) = top_down.split_first() else {
        return Ok(());
    };
    let mut q = first;
    for &e in rest {
        let (hi, lo) = two_sum(e, q)?;
        if lo != 0.0 {
            expansion.push(lo);
        }
        q = hi;
    }
    if q != 0.0 {
        expansion.push(q);
    }
    Ok(())
}

/// Computes the exact IEEE-754 round-to-nearest-even sum of `values` using
/// Shewchuk's adaptive floating-point expansion arithmetic, matching Python's
/// `math.fsum` (including `+0.0` for empty or all-zero slices) on its finite
/// domain.
///
/// # Domain
///
/// The domain is finite binary64 inputs whose intermediate partial sums and
/// final rounded result stay within finite binary64 range (`[-f64::MAX,
/// f64::MAX]`), covering arbitrary cancellation, ill-conditioned ordering,
/// subnormals, and exact half-ULP midpoint ties (including below powers of
/// two). Outside that domain — on any `NaN` or infinite input, or on
/// intermediate or final overflow — `exact_sum` returns `Err`, where Python's
/// `math.fsum` returns or raises in an order-dependent way. Mismatch only ever
/// sums finite normal draws; reproducing CPython's order-dependent
/// special-value handling would copy its algorithm rather than implement
/// Shewchuk's sum.
pub fn exact_sum(values: &[f64]) -> Result<f64, String> {
    if values.is_empty() {
        return Ok(0.0);
    }
    for &value in values {
        if !value.is_finite() {
            return Err(format!("non-finite input {value} in exact_sum"));
        }
    }
    let mut expansion: Vec<f64> = Vec::with_capacity(values.len().min(32));
    for &value in values {
        if value != 0.0 {
            grow_expansion(&mut expansion, value)?;
        }
    }
    if expansion.is_empty() {
        return Ok(0.0);
    }
    loop {
        let prev_len = expansion.len();
        let prev_bits: Vec<u64> = expansion.iter().map(|x| x.to_bits()).collect();
        compress_once(&mut expansion)?;
        if expansion.len() == prev_len
            && expansion
                .iter()
                .zip(prev_bits)
                .all(|(x, b)| x.to_bits() == b)
        {
            break;
        }
    }
    let m = expansion.len();
    if m == 0 {
        return Ok(0.0);
    }
    let h = expansion[m - 1];
    if m < 3 {
        return Ok(h);
    }
    // After compression to fixed point, `h + l == h` in round-to-nearest-even,
    // so `|l| <= 0.5 * |ulp(h in direction of l)|`. The only case where the
    // remaining tail `T` (whose exact sign equals `expansion[m - 3].signum()`)
    // changes the rounded result is an exact half-ULP tie pushed away from `h`
    // by a same-sign tail.
    let l = expansion[m - 2];
    let tail_sign = expansion[m - 3];
    if (l > 0.0) == (tail_sign > 0.0) {
        let neighbor = if l > 0.0 { h.next_up() } else { h.next_down() };
        let is_exact_half = if neighbor.is_infinite() {
            let step = if l > 0.0 {
                (h - h.next_down()).abs()
            } else {
                (h.next_up() - h).abs()
            };
            l.abs() == 0.5 * step
        } else {
            let ulp = neighbor - h;
            2.0 * l == ulp
        };
        if is_exact_half {
            if neighbor.is_infinite() {
                return Err("intermediate overflow in exact_sum".to_string());
            }
            return Ok(neighbor);
        }
    }
    Ok(h)
}

/// Computes the 8-byte (64-bit) RFC 7693 BLAKE2b digest of `data`, matching
/// Python's `hashlib.blake2b(data, digest_size=8).digest()`.
pub fn blake2b_64(data: &[u8]) -> [u8; 8] {
    let mut hasher = Blake2b64::new();
    hasher.update(data);
    hasher.finalize().into()
}

/// The identity of `parameter` of unit `index` of `device`, a path of
/// instances from the testbench (`"DUT/X1/M1#3:vth0"`).
pub fn unit(device: &str, index: i32, parameter: &str) -> String {
    format!("{device}#{index}:{parameter}")
}

/// The 52-bit half-step uniform value strictly in `(0, 1)` derived from the
/// 8-byte BLAKE2b hash of `"{seed}\0{identity}"`, its top 52 bits half a
/// step from either end.
pub fn uniform(seed: u32, identity: &str) -> f64 {
    let mut hasher = Blake2b64::new();
    hasher.update(seed.to_string().as_bytes());
    hasher.update(b"\0");
    hasher.update(identity.as_bytes());
    let digest: [u8; 8] = hasher.finalize().into();
    let bits = u64::from_be_bytes(digest) >> 12;
    (bits as f64 + 0.5) / UNIFORM_SCALE
}

/// The standard normal value of `identity` in Monte Carlo sample `seed`,
/// the inverse normal of its uniform value.
pub fn normal(seed: u32, identity: &str) -> f64 {
    normal_inv_cdf(uniform(seed, identity))
        .expect("52-bit half-step uniform lies strictly in (0, 1)")
}

/// The random value of an instance parameter: the sum of its units' standard
/// normal values over the square root of their number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Draw {
    pub parameter: String,
    pub units: Vec<String>,
}

impl Draw {
    /// Evaluates this draw at `seed`, rounded to 12 significant digits via
    /// `python_format::format_general(x, 12)`, as the deck writes it.
    pub fn value(&self, seed: u32) -> f64 {
        let normals: Vec<f64> = self.units.iter().map(|u| normal(seed, u)).collect();
        let total = exact_sum(&normals).expect("bounded standard normal draws cannot overflow");
        let scaled = total / (self.units.len() as f64).sqrt();
        round_12g(scaled)
    }
}

/// Rounds `value` to 12 significant digits as Python's `float(f"{value:.12g}")`
/// does, preserving signed zero (`-0.0`).
pub fn round_12g(value: f64) -> f64 {
    format_general(value, 12)
        .parse::<f64>()
        .expect("format_general of a finite float parses back")
}

/// Ledare's estimate of a mismatch that a cell's models do not draw
/// (`ledare/sim/mismatch.py`'s `Estimated`).
#[derive(Clone, Debug, PartialEq)]
pub struct Estimated {
    pub name: String,
    pub cell: String,
    pub parameter: String,
    pub parallel: String,
    pub scale: Option<f64>,
}

impl Estimated {
    pub fn from_proto(message: &compile::Estimate) -> Self {
        Self {
            name: message.name.clone(),
            cell: message.cell.clone(),
            parameter: message.parameter.clone(),
            parallel: message.parallel.clone(),
            scale: message.scale,
        }
    }
}

/// Gives each dealt instance parameter a deck parameter of its own in order,
/// and records which estimates and added mismatch cells were encountered,
/// so that a report can say which tests rest on each.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Dealer {
    pub draws: Vec<Draw>,
    pub estimates: BTreeSet<String>,
    pub added: BTreeSet<String>,
}

impl Dealer {
    /// Deals a new deck parameter (`ledare_mm_<n>`) for `units` and returns its
    /// SPICE expression (`{ledare_sign*ledare_mm_17}` or
    /// `{ledare_sign*3.47e-08*ledare_mm_17}`). Refuses an empty `units` list.
    pub fn deal(&mut self, units: Vec<String>, scale: Option<f64>) -> Result<String, String> {
        if units.is_empty() {
            return Err("a draw needs at least one unit".to_string());
        }
        let parameter = deck_words::mismatch_parameter(self.draws.len());
        self.draws.push(Draw {
            parameter: parameter.clone(),
            units,
        });
        Ok(match scale {
            None => format!("{{{SIGN}*{parameter}}}"),
            Some(scale) => format!("{{{SIGN}*{}*{parameter}}}", format_g(scale)),
        })
    }
}

/// A device of an extracted netlist of a cell that varies: a unit of a
/// schematic device (`ledare/sim/mismatch.py`'s `Unit`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unit {
    pub instance: String,
    pub device: String,
    pub index: i32,
    pub cell: String,
}

impl Unit {
    pub fn from_proto(message: &compile::Unit) -> Self {
        Self {
            instance: message.instance.clone(),
            device: message.device.clone(),
            index: message.index,
            cell: message.cell.clone(),
        }
    }
}
