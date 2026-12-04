// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Piece-local scaled exact-integer (`i128`) and centered `f64` coordinate
//! representations, exact dyadic decomposition of `h_fine`, exact rational
//! line keys, world `f64` cell-edge emission with collapse detection, exact
//! piece-local overlap areas and doubled-integer pin containment, and a static
//! 2D BVH over emitted piece-local cells.

use std::cmp::Ordering;

use geometry::Rect;

use super::strip_bvh::partition_symmetric_f64;
use crate::exact::S384;
use crate::{Amount, Raised};

/// Maximum binary fraction shift `m + p_max` kept in exact scaled `i128`
/// coordinates (`scale = 4 * 2^(m + p_max)`). Beyond this (or for non-dyadic
/// sizes such as `0.3`), piece-local geometry uses centered `f64` coordinates.
pub(crate) const MAX_EXACT_FRAC_BITS: u32 = 40;

/// Safe magnitude ceiling for scaled `i128` coordinates so additions,
/// midpoints, and aspect-split numerators (`p <= MOST_CELLS = 2^24`) never
/// overflow `i128`.
pub(crate) const MAX_EXACT_SCALED_MAG: i128 = 1i128 << 96;

/// Exact positive dyadic decomposition `value = k / 2^m` with `k > 0` odd and
/// `m >= 0` minimal, when representable within [`MAX_EXACT_FRAC_BITS`] and
/// `i128` headroom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Dyadic {
    pub(crate) k: i128,
    pub(crate) m: u32,
}

impl Dyadic {
    pub(crate) fn from_positive_f64(value: f64) -> Option<Self> {
        if !value.is_finite() || value <= 0.0 {
            return None;
        }
        let bits = value.to_bits();
        let biased_exp = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (mut mant, mut exp) = if biased_exp == 0 {
            (frac, -1074i32)
        } else {
            ((1u64 << 52) | frac, biased_exp - 1023 - 52)
        };
        let tz = mant.trailing_zeros() as i32;
        mant >>= tz;
        exp += tz;
        if exp >= 0 {
            let shift = exp as u32;
            if shift > 62 {
                return None;
            }
            let k = i128::from(mant).checked_shl(shift)?;
            (k < MAX_EXACT_SCALED_MAG).then_some(Self { k, m: 0 })
        } else {
            let m = (-exp) as u32;
            if m > MAX_EXACT_FRAC_BITS {
                return None;
            }
            Some(Self {
                k: i128::from(mant),
                m,
            })
        }
    }
}

fn gcd_u128(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        let r = a % b;
        a = b;
        b = r;
    }
    a
}

/// Canonical reduced rational coordinate `num / den` (`den > 0`, `gcd(|num|, den) == 1`)
/// in piece-local nanometres relative to `origin = (bx0, by0)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct ExactCoord {
    pub(crate) num: i128,
    pub(crate) den: i128,
}

impl ExactCoord {
    pub(crate) fn from_int(v: i128) -> Self {
        Self { num: v, den: 1 }
    }

    pub(crate) fn from_scaled(val: i128, scale_shift: u32) -> Self {
        if val == 0 {
            return Self { num: 0, den: 1 };
        }
        let tz = val.trailing_zeros().min(scale_shift);
        Self {
            num: val >> tz,
            den: 1i128 << (scale_shift - tz),
        }
    }

    pub(crate) fn from_ratio(num: i128, den: i128) -> Self {
        debug_assert!(den > 0);
        if num == 0 {
            return Self { num: 0, den: 1 };
        }
        let g = gcd_u128(num.unsigned_abs(), den as u128) as i128;
        Self {
            num: num / g,
            den: den / g,
        }
    }

    pub(crate) fn from_sub_edge(
        base: i128,
        span: i128,
        idx: u32,
        count: u32,
        scale_shift: u32,
    ) -> Self {
        if count == 1 {
            let v = if idx == 0 { base } else { base + span };
            return Self::from_scaled(v, scale_shift);
        }
        let num = base * i128::from(count) + span * i128::from(idx);
        let den = i128::from(count) << scale_shift;
        Self::from_ratio(num, den)
    }

    pub(crate) fn to_local_f64(self) -> f64 {
        if self.den == 1 {
            return self.num as f64;
        }
        if (self.den as u128).is_power_of_two() && self.num.unsigned_abs() <= (1u128 << 53) {
            return (self.num as f64) / (self.den as f64);
        }
        python_format::true_divide_wide(self.num, self.den)
    }

    /// Converts piece-local `self` to centered `f64` relative to `span / 2`
    /// (`num / den - span / 2 = (2 * num - span * den) / (2 * den)`) with single
    /// rounding so reflections negate the result bit-for-bit.
    pub(crate) fn to_centered_f64(self, span: i128) -> f64 {
        if let (Some(n2), Some(sd), Some(d2)) = (
            self.num.checked_mul(2),
            span.checked_mul(self.den),
            self.den.checked_mul(2),
        ) && let Some(diff) = n2.checked_sub(sd)
        {
            if (d2 as u128).is_power_of_two() && diff.unsigned_abs() <= (1u128 << 53) {
                return (diff as f64) / (d2 as f64);
            }
            return python_format::true_divide_wide(diff, d2);
        }
        self.to_local_f64() - (span as f64) * 0.5
    }

    /// Converts piece-local `self` plus integer `origin` to world `f64` with
    /// single IEEE-754 rounding whenever `(origin + quot) * den + rem` fits in
    /// `i128` (exact across `|world_coord| <= 2^(53 - q_emit)` for all dyadic
    /// denominators dividing `2^q_emit`).
    pub(crate) fn to_world_f64(self, origin: i64) -> f64 {
        if self.den == 1 {
            return (i128::from(origin) + self.num) as f64;
        }
        let quot = self.num.div_euclid(self.den);
        let rem = self.num.rem_euclid(self.den);
        let world_int = i128::from(origin) + quot;
        if rem == 0 {
            return world_int as f64;
        }
        if let Some(total) = world_int
            .checked_mul(self.den)
            .and_then(|v| v.checked_add(rem))
        {
            if (self.den as u128).is_power_of_two() && total.unsigned_abs() <= (1u128 << 53) {
                (total as f64) / (self.den as f64)
            } else {
                python_format::true_divide_wide(total, self.den)
            }
        } else {
            world_int as f64 + python_format::true_divide_wide(rem, self.den)
        }
    }
}

impl Ord for ExactCoord {
    fn cmp(&self, other: &Self) -> Ordering {
        if self.den == other.den {
            return self.num.cmp(&other.num);
        }
        if let (Some(lhs), Some(rhs)) = (
            self.num.checked_mul(other.den),
            other.num.checked_mul(self.den),
        ) {
            return lhs.cmp(&rhs);
        }
        let lhs = S384::from_i128(self.num).mul(S384::from_i128(other.den));
        let rhs = S384::from_i128(other.num).mul(S384::from_i128(self.den));
        lhs.cmp(&rhs)
    }
}

impl PartialOrd for ExactCoord {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Exact side (`-1`, `0`, `+1`) of the midpoint `(lo + hi) / 2` relative to `at`.
pub(crate) fn exact_midpoint_side_of_axis(lo: ExactCoord, hi: ExactCoord, at: ExactCoord) -> i8 {
    let sum_num = S384::from_i128(lo.num)
        .mul(S384::from_i128(hi.den))
        .add(S384::from_i128(hi.num).mul(S384::from_i128(lo.den)));
    let lhs = sum_num.mul(S384::from_i128(at.den));
    let rhs = S384::from_i128(at.num)
        .mul(S384::from_i128(lo.den))
        .mul(S384::from_i128(hi.den))
        .mul(S384::from_u64(2));
    match lhs.cmp(&rhs) {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Exact side (`-1`, `0`, `+1`) of the midpoint `((ex0+ex1)/2, (ey0+ey1)/2)`
/// relative to the diagonal `(x0, y0) -> (x1, y1)` (`x0 < x1`, `y0 != y1`).
pub(crate) fn exact_midpoint_side_of_diagonal(
    box_ex: [ExactCoord; 4],
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    rising: bool,
    origin: (i64, i64),
) -> i8 {
    let [ex0, ey0, ex1, ey1] = box_ex;
    let y_lo = y0.min(y1);
    let y_hi = y0.max(y1);
    let dx = i128::from(x1) - i128::from(x0);
    let h = i128::from(y_hi) - i128::from(y_lo);
    let sx_diag = (i128::from(x0) - i128::from(origin.0)) + (i128::from(x1) - i128::from(origin.0));
    let sy_diag =
        (i128::from(y_lo) - i128::from(origin.1)) + (i128::from(y_hi) - i128::from(origin.1));
    let x_den = S384::from_i128(ex0.den).mul(S384::from_i128(ex1.den));
    let y_den = S384::from_i128(ey0.den).mul(S384::from_i128(ey1.den));
    let ox = S384::from_i128(ex0.num)
        .mul(S384::from_i128(ex1.den))
        .add(S384::from_i128(ex1.num).mul(S384::from_i128(ex0.den)))
        .sub(S384::from_i128(sx_diag).mul(x_den));
    let oy = S384::from_i128(ey0.num)
        .mul(S384::from_i128(ey1.den))
        .add(S384::from_i128(ey1.num).mul(S384::from_i128(ey0.den)))
        .sub(S384::from_i128(sy_diag).mul(y_den));
    let tx = ox.mul(S384::from_i128(h)).mul(y_den);
    let ty = oy.mul(S384::from_i128(dx)).mul(x_den);
    let ord = if rising {
        tx.cmp(&ty)
    } else {
        tx.add(ty).cmp(&S384::ZERO)
    };
    match ord {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Canonical total-order key for a vertical or horizontal mesh-face line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LineKey {
    Exact(ExactCoord),
    Float(u64),
}

impl LineKey {
    pub(crate) fn from_f64(v: f64) -> Self {
        let norm = if v == 0.0 { 0.0 } else { v };
        Self::Float(norm.to_bits())
    }

    pub(crate) fn to_local_f64(self) -> f64 {
        match self {
            Self::Exact(c) => c.to_local_f64(),
            Self::Float(bits) => f64::from_bits(bits),
        }
    }

    pub(crate) fn to_centered_f64(self, space: &CoordSpace, along_x: bool) -> f64 {
        match self {
            Self::Exact(c) => c.to_centered_f64(if along_x { space.width } else { space.height }),
            Self::Float(bits) => f64::from_bits(bits),
        }
    }

    pub(crate) fn span_f64(lo: Self, hi: Self) -> f64 {
        match (lo, hi) {
            (Self::Exact(a), Self::Exact(b)) => {
                if a.den == b.den {
                    return python_format::true_divide_wide(b.num - a.num, a.den);
                }
                if let (Some(bn), Some(an), Some(den)) = (
                    b.num.checked_mul(a.den),
                    a.num.checked_mul(b.den),
                    a.den.checked_mul(b.den),
                ) && let Some(num) = bn.checked_sub(an)
                {
                    return python_format::true_divide_wide(num, den);
                }
                let qa = a.num.div_euclid(a.den);
                let ra = a.num.rem_euclid(a.den);
                let qb = b.num.div_euclid(b.den);
                let rb = b.num.rem_euclid(b.den);
                let int_diff = qb - qa;
                let frac_diff = python_format::true_divide_wide(rb, b.den)
                    - python_format::true_divide_wide(ra, a.den);
                (int_diff as f64) + frac_diff
            }
            (Self::Float(a), Self::Float(b)) => f64::from_bits(b) - f64::from_bits(a),
            _ => hi.to_local_f64() - lo.to_local_f64(),
        }
    }

    pub(crate) fn to_world_f64(self, space: &CoordSpace, along_x: bool) -> f64 {
        match self {
            Self::Exact(c) => c.to_world_f64(if along_x {
                space.origin.0
            } else {
                space.origin.1
            }),
            Self::Float(bits) => space.centered_f64_to_world(f64::from_bits(bits), along_x),
        }
    }
}

impl Ord for LineKey {
    fn cmp(&self, other: &Self) -> Ordering {
        match (*self, *other) {
            (Self::Exact(a), Self::Exact(b)) => a.cmp(&b),
            (Self::Float(a), Self::Float(b)) => f64::from_bits(a).total_cmp(&f64::from_bits(b)),
            (Self::Exact(_), Self::Float(_)) => Ordering::Less,
            (Self::Float(_), Self::Exact(_)) => Ordering::Greater,
        }
    }
}

impl PartialOrd for LineKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Coordinate frame of one meshed piece.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CoordSpace {
    pub(crate) origin: (i64, i64),
    pub(crate) width: i128,
    pub(crate) height: i128,
    /// `Some(scale_shift)` in exact `i128` mode (`scale = 1 << scale_shift`,
    /// coordinates relative to `origin`); `None` in centered `f64` mode
    /// (coordinates centered on `(bx0 + bx1) / 2, (by0 + by1) / 2`).
    pub(crate) scale_shift: Option<u32>,
}

impl Default for CoordSpace {
    fn default() -> Self {
        Self {
            origin: (0, 0),
            width: 0,
            height: 0,
            scale_shift: Some(2),
        }
    }
}

/// Left-shifts a signed `i128` without truncating any significant bits.
fn checked_shl_no_loss(v: i128, shift: u32) -> Option<i128> {
    if v == 0 {
        return Some(0);
    }
    if shift >= 127 {
        return None;
    }
    let abs = v.unsigned_abs();
    if shift >= abs.leading_zeros() {
        return None;
    }
    let shifted = abs << shift;
    if shifted >= (1u128 << 127) {
        return None;
    }
    Some(if v < 0 {
        -(shifted as i128)
    } else {
        shifted as i128
    })
}

/// Exact single-rounding evaluation of `half_int / 2 + val` for `|half_int| <= 2^66`
/// and any finite `val`, avoiding intermediate rounding of `half_int / 2` near
/// or past `2^53`.
pub(super) fn sum_half_int_and_f64(half_int: i128, val: f64) -> f64 {
    if !val.is_finite() {
        return val;
    }
    if val == 0.0 {
        return if half_int & 1 == 0 {
            (half_int >> 1) as f64
        } else {
            python_format::true_divide_wide(half_int, 2)
        };
    }
    if half_int == 0 {
        return val;
    }
    let bits = val.to_bits();
    let neg = (bits >> 63) != 0;
    let biased_exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1u64 << 52) - 1);
    let (mut mant, mut exp) = if biased_exp == 0 {
        (frac, -1074i32)
    } else {
        ((1u64 << 52) | frac, biased_exp - 1023 - 52)
    };
    let tz = mant.trailing_zeros() as i32;
    mant >>= tz;
    exp += tz;
    let signed_mant = if neg {
        -i128::from(mant)
    } else {
        i128::from(mant)
    };
    if exp >= -1 {
        let shift = (exp + 1) as u32;
        if let Some(scaled) = checked_shl_no_loss(signed_mant, shift)
            && let Some(total2) = half_int.checked_add(scaled)
        {
            return if total2 & 1 == 0 {
                (total2 >> 1) as f64
            } else {
                python_format::true_divide_wide(total2, 2)
            };
        }
        return (half_int as f64) * 0.5 + val;
    }
    let shift = (-exp) as u32;
    if shift < 127
        && let Some(scaled_h) = checked_shl_no_loss(half_int, shift - 1)
        && let Some(num) = scaled_h.checked_add(signed_mant)
    {
        return python_format::true_divide_wide(num, 1i128 << shift);
    }
    if half_int.unsigned_abs() <= (1u128 << 53) {
        return (half_int as f64) * 0.5 + val;
    }
    // `|val| / |half_int / 2| < 2^-72`, so `val` only contributes a nonzero
    // sticky bit below the half-ULP midpoint (`>= 0.5` for `|half_int| > 2^53`).
    let sticky = if neg { -1i128 } else { 1i128 };
    if let Some(num) = half_int.checked_mul(4).and_then(|v| v.checked_add(sticky)) {
        return python_format::true_divide_wide(num, 8);
    }
    (half_int as f64) * 0.5 + val
}

impl CoordSpace {
    pub(crate) fn new_exact(bound: Rect, scale_shift: u32) -> Self {
        Self {
            origin: (bound.x0, bound.y0),
            width: i128::from(bound.x1) - i128::from(bound.x0),
            height: i128::from(bound.y1) - i128::from(bound.y0),
            scale_shift: Some(scale_shift),
        }
    }

    pub(crate) fn new_float(bound: Rect) -> Self {
        Self {
            origin: (bound.x0, bound.y0),
            width: i128::from(bound.x1) - i128::from(bound.x0),
            height: i128::from(bound.y1) - i128::from(bound.y0),
            scale_shift: None,
        }
    }

    pub(crate) fn local_int_to_centered_f64(&self, v: i128, along_x: bool) -> f64 {
        let span = if along_x { self.width } else { self.height };
        (2 * v - span) as f64 * 0.5
    }

    pub(crate) fn world_int_to_centered_f64(&self, world: i64, along_x: bool) -> f64 {
        let orig = if along_x {
            self.origin.0
        } else {
            self.origin.1
        };
        self.local_int_to_centered_f64(i128::from(world) - i128::from(orig), along_x)
    }

    pub(crate) fn world_f64_to_centered_f64(&self, world: f64, along_x: bool) -> f64 {
        let (orig, span) = if along_x {
            (self.origin.0, self.width)
        } else {
            (self.origin.1, self.height)
        };
        let o2 = 2 * i128::from(orig) + span;
        sum_half_int_and_f64(-o2, world)
    }

    pub(crate) fn centered_f64_to_world(&self, local: f64, along_x: bool) -> f64 {
        let (orig, span) = if along_x {
            (self.origin.0, self.width)
        } else {
            (self.origin.1, self.height)
        };
        let o2 = 2 * i128::from(orig) + span;
        sum_half_int_and_f64(o2, local)
    }

    pub(crate) fn doubled_world_to_centered_f64(&self, world2: i128, along_x: bool) -> f64 {
        let (orig, span) = if along_x {
            (self.origin.0, self.width)
        } else {
            (self.origin.1, self.height)
        };
        let o2 = 2 * i128::from(orig) + span;
        (world2 - o2) as f64 * 0.5
    }
}

/// Piece-local geometry of one emitted mesh cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum LocalCell {
    Exact {
        base_x: i128,
        span_x: i128,
        s: u32,
        p: u32,
        base_y: i128,
        span_y: i128,
        t: u32,
        q: u32,
    },
    Float([f64; 4]),
}

fn exact_interval_nums(base: i128, span: i128, idx: u32, count: u32) -> (i128, i128) {
    let p = i128::from(count);
    let lo = base * p + span * i128::from(idx);
    let hi = lo + span;
    (lo, hi)
}

fn exact_closed_contains_1d(
    base: i128,
    span: i128,
    idx: u32,
    count: u32,
    d2: i128,
    scale_shift: u32,
) -> bool {
    let (lo, hi) = exact_interval_nums(base, span, idx, count);
    let target = S384::from_i128(d2)
        .mul(S384::from_u64(u64::from(count)))
        .mul(S384::from_i128(1i128 << (scale_shift - 1)));
    S384::from_i128(lo) <= target && target <= S384::from_i128(hi)
}

fn exact_open_overlaps_1d(
    base: i128,
    span: i128,
    idx: u32,
    count: u32,
    r0: i128,
    r1: i128,
    scale_shift: u32,
) -> bool {
    let (lo, hi) = exact_interval_nums(base, span, idx, count);
    let scale_p = S384::from_u64(u64::from(count)).mul(S384::from_i128(1i128 << scale_shift));
    let qr0 = S384::from_i128(r0).mul(scale_p);
    let qr1 = S384::from_i128(r1).mul(scale_p);
    S384::from_i128(lo) < qr1 && qr0 < S384::from_i128(hi)
}

fn exact_overlap_1d(
    base: i128,
    span: i128,
    idx: u32,
    count: u32,
    r0: i128,
    r1: i128,
    scale_shift: u32,
) -> Option<(i128, i128)> {
    let (lo, hi) = exact_interval_nums(base, span, idx, count);
    let den = i128::from(count) << scale_shift;
    let qr0 = r0.checked_mul(den)?;
    let qr1 = r1.checked_mul(den)?;
    let o0 = lo.max(qr0);
    let o1 = hi.min(qr1);
    if o1 <= o0 {
        return Some((0, den));
    }
    Some((o1 - o0, den))
}

impl LocalCell {
    /// Returns the cell's normal-axis interval `[a0 - at, a1 - at]` relative
    /// to `at`, keeping full `f64` precision for small offsets (`0.5 nm`) even
    /// near `±2^53 nm` on `2^54 nm` pieces.
    pub(crate) fn normal_bounds_rel_to(
        &self,
        space: &CoordSpace,
        along_x: bool,
        at: LineKey,
    ) -> (f64, f64) {
        if let (
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            },
            LineKey::Exact(at_ec),
        ) = (*self, at)
        {
            let sh = space.scale_shift.expect("exact scale");
            let (base, span, idx, count) = if along_x {
                (base_x, span_x, s, p)
            } else {
                (base_y, span_y, t, q)
            };
            let e0 = ExactCoord::from_sub_edge(base, span, idx, count, sh);
            let e1 = ExactCoord::from_sub_edge(base, span, idx + 1, count, sh);
            return (
                LineKey::span_f64(LineKey::Exact(at_ec), LineKey::Exact(e0)),
                LineKey::span_f64(LineKey::Exact(at_ec), LineKey::Exact(e1)),
            );
        }
        let b = self.centered_f64_box(space);
        let at_c = at.to_centered_f64(space, along_x);
        if along_x {
            (b[0] - at_c, b[2] - at_c)
        } else {
            (b[1] - at_c, b[3] - at_c)
        }
    }

    /// Returns the cell's transverse-axis endpoints as exact `LineKey::Exact`
    /// when `exact_trans` is true (preserving 1 nm chords even on `2^54 + 8`
    /// pieces where centered `f64` endpoints would collapse) or centered
    /// `LineKey::Float` otherwise.
    pub(crate) fn transverse_keys(
        &self,
        space: &CoordSpace,
        along_x: bool,
        exact_trans: bool,
    ) -> (LineKey, LineKey) {
        if exact_trans
            && let Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } = *self
        {
            let sh = space.scale_shift.expect("exact scale");
            let (base, span, idx, count) = if along_x {
                (base_y, span_y, t, q)
            } else {
                (base_x, span_x, s, p)
            };
            return (
                LineKey::Exact(ExactCoord::from_sub_edge(base, span, idx, count, sh)),
                LineKey::Exact(ExactCoord::from_sub_edge(base, span, idx + 1, count, sh)),
            );
        }
        let b = self.centered_f64_box(space);
        if along_x {
            (LineKey::from_f64(b[1]), LineKey::from_f64(b[3]))
        } else {
            (LineKey::from_f64(b[0]), LineKey::from_f64(b[2]))
        }
    }

    pub(crate) fn local_f64_box(&self, space: &CoordSpace) -> [f64; 4] {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let x0 = ExactCoord::from_sub_edge(base_x, span_x, s, p, sh).to_local_f64();
                let x1 = ExactCoord::from_sub_edge(base_x, span_x, s + 1, p, sh).to_local_f64();
                let y0 = ExactCoord::from_sub_edge(base_y, span_y, t, q, sh).to_local_f64();
                let y1 = ExactCoord::from_sub_edge(base_y, span_y, t + 1, q, sh).to_local_f64();
                [x0, y0, x1, y1]
            }
            Self::Float(b) => b,
        }
    }

    pub(crate) fn to_world_f64_checked(self, space: &CoordSpace) -> Result<[f64; 4], Raised> {
        let [wx0, wy0, wx1, wy1] = match self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let x0 = ExactCoord::from_sub_edge(base_x, span_x, s, p, sh)
                    .to_world_f64(space.origin.0);
                let x1 = ExactCoord::from_sub_edge(base_x, span_x, s + 1, p, sh)
                    .to_world_f64(space.origin.0);
                let y0 = ExactCoord::from_sub_edge(base_y, span_y, t, q, sh)
                    .to_world_f64(space.origin.1);
                let y1 = ExactCoord::from_sub_edge(base_y, span_y, t + 1, q, sh)
                    .to_world_f64(space.origin.1);
                [x0, y0, x1, y1]
            }
            Self::Float([x0, y0, x1, y1]) => [
                space.centered_f64_to_world(x0, true),
                space.centered_f64_to_world(y0, false),
                space.centered_f64_to_world(x1, true),
                space.centered_f64_to_world(y1, false),
            ],
        };
        if !wx0.is_finite()
            || !wy0.is_finite()
            || !wx1.is_finite()
            || !wy1.is_finite()
            || wx1 <= wx0
            || wy1 <= wy0
        {
            return Err(Raised::Overflow(
                "a mesh's cell edges fall or collapse, its coordinates past what a float \
                 holds to the nanometre"
                    .to_string(),
            ));
        }
        Ok([wx0, wy0, wx1, wy1])
    }

    pub(crate) fn contains_exact_doubled(
        &self,
        world_x2: i128,
        world_y2: i128,
        space: &CoordSpace,
    ) -> bool {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let dx2 = world_x2 - 2 * i128::from(space.origin.0);
                let dy2 = world_y2 - 2 * i128::from(space.origin.1);
                exact_closed_contains_1d(base_x, span_x, s, p, dx2, sh)
                    && exact_closed_contains_1d(base_y, span_y, t, q, dy2, sh)
            }
            Self::Float([x0, y0, x1, y1]) => {
                let px = space.doubled_world_to_centered_f64(world_x2, true);
                let py = space.doubled_world_to_centered_f64(world_y2, false);
                x0 <= px && px <= x1 && y0 <= py && py <= y1
            }
        }
    }

    /// Symmetric piece-centered `f64` box `[-W/2, +W/2] × [-H/2, +H/2]` for
    /// `D_4`-invariant spatial tree keys.
    pub(crate) fn centered_f64_box(&self, space: &CoordSpace) -> [f64; 4] {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let edge_c = |base: i128, span: i128, idx: u32, cnt: u32, piece: i128| -> f64 {
                    let c128 = i128::from(cnt);
                    let scaled = base.checked_mul(c128).and_then(|a| {
                        i128::from(idx)
                            .checked_mul(span)
                            .and_then(|b| a.checked_add(b))
                    });
                    let w_scaled = piece.checked_shl(sh).and_then(|w| w.checked_mul(c128));
                    let den = c128.checked_shl(sh + 1);
                    if let (Some(sc), Some(ws), Some(d)) = (scaled, w_scaled, den)
                        && let Some(n2) = sc.checked_mul(2)
                        && let Some(num) = n2.checked_sub(ws)
                    {
                        return python_format::true_divide_wide(num, d);
                    }
                    let local = python_format::true_divide_wide(
                        base * c128 + i128::from(idx) * span,
                        c128 << sh,
                    );
                    local - (piece as f64) * 0.5
                };
                [
                    edge_c(base_x, span_x, s, p, space.width),
                    edge_c(base_y, span_y, t, q, space.height),
                    edge_c(base_x, span_x, s + 1, p, space.width),
                    edge_c(base_y, span_y, t + 1, q, space.height),
                ]
            }
            Self::Float(b) => b,
        }
    }

    pub(crate) fn overlaps_world_rect(&self, rect: &Rect, space: &CoordSpace) -> bool {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let rx0 = i128::from(rect.x0) - i128::from(space.origin.0);
                let rx1 = i128::from(rect.x1) - i128::from(space.origin.0);
                let ry0 = i128::from(rect.y0) - i128::from(space.origin.1);
                let ry1 = i128::from(rect.y1) - i128::from(space.origin.1);
                exact_open_overlaps_1d(base_x, span_x, s, p, rx0, rx1, sh)
                    && exact_open_overlaps_1d(base_y, span_y, t, q, ry0, ry1, sh)
            }
            Self::Float([x0, y0, x1, y1]) => {
                let rx0 = space.world_int_to_centered_f64(rect.x0, true);
                let rx1 = space.world_int_to_centered_f64(rect.x1, true);
                let ry0 = space.world_int_to_centered_f64(rect.y0, false);
                let ry1 = space.world_int_to_centered_f64(rect.y1, false);
                x0 < rx1 && rx0 < x1 && y0 < ry1 && ry0 < y1
            }
        }
    }

    /// Exact piece-local overlap area between this cell and `rect`, preserving
    /// translation invariance even past `2^52 nm`.
    pub(crate) fn local_overlap_area(&self, rect: &Rect, space: &CoordSpace) -> Amount {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let rx0 = i128::from(rect.x0) - i128::from(space.origin.0);
                let rx1 = i128::from(rect.x1) - i128::from(space.origin.0);
                let ry0 = i128::from(rect.y0) - i128::from(space.origin.1);
                let ry1 = i128::from(rect.y1) - i128::from(space.origin.1);
                if let (Some((ow, xd)), Some((oh, yd))) = (
                    exact_overlap_1d(base_x, span_x, s, p, rx0, rx1, sh),
                    exact_overlap_1d(base_y, span_y, t, q, ry0, ry1, sh),
                ) {
                    if ow == 0 || oh == 0 {
                        return Amount::Int(0);
                    }
                    if ow % xd == 0
                        && oh % yd == 0
                        && let Some(area) = (ow / xd).checked_mul(oh / yd)
                    {
                        return Amount::Int(area);
                    }
                    return Amount::Float(
                        python_format::true_divide_wide(ow, xd)
                            * python_format::true_divide_wide(oh, yd),
                    );
                }
                let b = self.local_f64_box(space);
                let w = (b[2].min(rx1 as f64) - b[0].max(rx0 as f64)).max(0.0);
                let h = (b[3].min(ry1 as f64) - b[1].max(ry0 as f64)).max(0.0);
                Amount::Float(w * h)
            }
            Self::Float([x0, y0, x1, y1]) => {
                let rx0 = space.world_int_to_centered_f64(rect.x0, true);
                let rx1 = space.world_int_to_centered_f64(rect.x1, true);
                let ry0 = space.world_int_to_centered_f64(rect.y0, false);
                let ry1 = space.world_int_to_centered_f64(rect.y1, false);
                if x0 <= rx0 && rx1 <= x1 && y0 <= ry0 && ry1 <= y1 {
                    let (w, h) = rect.spans();
                    if let Some(area) = w.checked_mul(h) {
                        return Amount::Int(area);
                    }
                }
                let ow = (x1.min(rx1) - x0.max(rx0)).max(0.0);
                let oh = (y1.min(ry1) - y0.max(ry0)).max(0.0);
                Amount::Float(ow * oh)
            }
        }
    }

    /// Exact side (`-1` Low, `0` Tied, `+1` High) of this cell's center relative
    /// to the diagonal `(x0, y0) -> (x1, y1)` (`x0 < x1`, `y0 != y1`).
    pub(crate) fn side_of_diagonal(
        &self,
        x0: i64,
        y0: i64,
        x1: i64,
        y1: i64,
        rising: bool,
        space: &CoordSpace,
    ) -> i8 {
        let y_lo = y0.min(y1);
        let y_hi = y0.max(y1);
        let dx = i128::from(x1) - i128::from(x0);
        let h = i128::from(y_hi) - i128::from(y_lo);
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                let (cx0, cx1) = exact_interval_nums(base_x, span_x, s, p);
                let (cy0, cy1) = exact_interval_nums(base_y, span_y, t, q);
                let sx_diag = (i128::from(x0) - i128::from(space.origin.0))
                    + (i128::from(x1) - i128::from(space.origin.0));
                let sy_diag = (i128::from(y_lo) - i128::from(space.origin.1))
                    + (i128::from(y_hi) - i128::from(space.origin.1));
                let scale_x = S384::from_u64(u64::from(p)).mul(S384::from_i128(1i128 << sh));
                let scale_y = S384::from_u64(u64::from(q)).mul(S384::from_i128(1i128 << sh));
                let ox = S384::from_i128(cx0)
                    .add(S384::from_i128(cx1))
                    .sub(S384::from_i128(sx_diag).mul(scale_x));
                let oy = S384::from_i128(cy0)
                    .add(S384::from_i128(cy1))
                    .sub(S384::from_i128(sy_diag).mul(scale_y));
                let tx = ox.mul(S384::from_i128(h)).mul(S384::from_u64(u64::from(q)));
                let ty = oy
                    .mul(S384::from_i128(dx))
                    .mul(S384::from_u64(u64::from(p)));
                let ord = if rising {
                    tx.cmp(&ty)
                } else {
                    tx.add(ty).cmp(&S384::ZERO)
                };
                match ord {
                    Ordering::Less => -1,
                    Ordering::Equal => 0,
                    Ordering::Greater => 1,
                }
            }
            Self::Float([cx0, cy0, cx1, cy1]) => {
                let xp = space.world_int_to_centered_f64(x0, true);
                let xq = space.world_int_to_centered_f64(x1, true);
                let yl = space.world_int_to_centered_f64(y_lo, false);
                let yh = space.world_int_to_centered_f64(y_hi, false);
                let ox = (cx0 - xp) + (cx1 - xq);
                let oy = (cy0 - yl) + (cy1 - yh);
                let val = if rising {
                    ox * (h as f64) - oy * (dx as f64)
                } else {
                    ox * (h as f64) + oy * (dx as f64)
                };
                if val < 0.0 {
                    -1
                } else if val > 0.0 {
                    1
                } else {
                    0
                }
            }
        }
    }

    pub(crate) fn exact_bounds(&self, space: &CoordSpace) -> Option<[ExactCoord; 4]> {
        match *self {
            Self::Exact {
                base_x,
                span_x,
                s,
                p,
                base_y,
                span_y,
                t,
                q,
            } => {
                let sh = space.scale_shift.expect("exact scale");
                Some([
                    ExactCoord::from_sub_edge(base_x, span_x, s, p, sh),
                    ExactCoord::from_sub_edge(base_y, span_y, t, q, sh),
                    ExactCoord::from_sub_edge(base_x, span_x, s + 1, p, sh),
                    ExactCoord::from_sub_edge(base_y, span_y, t + 1, q, sh),
                ])
            }
            Self::Float(_) => None,
        }
    }

    pub(crate) fn side_of_line_key(&self, at: LineKey, along_x: bool, space: &CoordSpace) -> i8 {
        match (*self, at) {
            (
                Self::Exact {
                    base_x,
                    span_x,
                    s,
                    p,
                    base_y,
                    span_y,
                    t,
                    q,
                },
                LineKey::Exact(coord),
            ) => {
                let sh = space.scale_shift.expect("exact scale");
                let (base, span, idx, count) = if along_x {
                    (base_x, span_x, s, p)
                } else {
                    (base_y, span_y, t, q)
                };
                let (lo, hi) = exact_interval_nums(base, span, idx, count);
                let cell_den = S384::from_u64(u64::from(count)).mul(S384::from_i128(1i128 << sh));
                let s_lo = S384::from_i128(lo).mul(S384::from_i128(coord.den));
                let s_hi = S384::from_i128(hi).mul(S384::from_i128(coord.den));
                let s_at = S384::from_i128(coord.num).mul(cell_den);
                if s_hi <= s_at {
                    -1
                } else if s_lo >= s_at {
                    1
                } else {
                    match s_lo.add(s_hi).cmp(&s_at.add(s_at)) {
                        Ordering::Less => -1,
                        Ordering::Equal => 0,
                        Ordering::Greater => 1,
                    }
                }
            }
            (Self::Float([x0, y0, x1, y1]), LineKey::Float(bits)) => {
                let (lo, hi) = if along_x { (x0, x1) } else { (y0, y1) };
                let at_f = f64::from_bits(bits);
                if hi <= at_f {
                    -1
                } else if lo >= at_f {
                    1
                } else {
                    let diff = (lo - at_f) + (hi - at_f);
                    if diff < 0.0 {
                        -1
                    } else if diff > 0.0 {
                        1
                    } else {
                        0
                    }
                }
            }
            _ => {
                let b = self.local_f64_box(space);
                let (lo, hi) = if along_x { (b[0], b[2]) } else { (b[1], b[3]) };
                let at_f = at.to_local_f64();
                if hi <= at_f {
                    -1
                } else if lo >= at_f {
                    1
                } else {
                    let diff = (lo - at_f) + (hi - at_f);
                    if diff < 0.0 {
                        -1
                    } else if diff > 0.0 {
                        1
                    } else {
                        0
                    }
                }
            }
        }
    }

    pub(crate) fn open_overlaps_axis_chord(
        &self,
        at: LineKey,
        lo_int: i128,
        hi_int: i128,
        along_x: bool,
        space: &CoordSpace,
    ) -> bool {
        match (*self, at) {
            (
                Self::Exact {
                    base_x,
                    span_x,
                    s,
                    p,
                    base_y,
                    span_y,
                    t,
                    q,
                },
                LineKey::Exact(coord),
            ) => {
                let sh = space.scale_shift.expect("exact scale");
                let ((ab, aspan, ai, ac), (tb, tspan, ti, tc)) = if along_x {
                    ((base_x, span_x, s, p), (base_y, span_y, t, q))
                } else {
                    ((base_y, span_y, t, q), (base_x, span_x, s, p))
                };
                if !exact_open_overlaps_1d(tb, tspan, ti, tc, lo_int, hi_int, sh) {
                    return false;
                }
                let (alo, ahi) = exact_interval_nums(ab, aspan, ai, ac);
                let aden = S384::from_u64(u64::from(ac)).mul(S384::from_i128(1i128 << sh));
                let s_at = S384::from_i128(coord.num).mul(aden);
                S384::from_i128(alo).mul(S384::from_i128(coord.den)) < s_at
                    && s_at < S384::from_i128(ahi).mul(S384::from_i128(coord.den))
            }
            (Self::Float([x0, y0, x1, y1]), LineKey::Float(bits)) => {
                let at_f = f64::from_bits(bits);
                let lo_f = space.local_int_to_centered_f64(lo_int, !along_x);
                let hi_f = space.local_int_to_centered_f64(hi_int, !along_x);
                if along_x {
                    x0 < at_f && at_f < x1 && y0 < hi_f && lo_f < y1
                } else {
                    y0 < at_f && at_f < y1 && x0 < hi_f && lo_f < x1
                }
            }
            _ => false,
        }
    }
}

/// Static `D_4`-symmetric 2D BVH over emitted piece-local cells for `O(log N)`
/// point, box, chord, and diagonal overlap queries.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LocalCellBvh {
    nodes: Vec<LocalCellBvhNode>,
    child_pool: Vec<usize>,
    leaf_items: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LocalCellBvhNode {
    bbox: [f64; 4],
    start: u32,
    len: u32,
    is_leaf: bool,
}

/// Piece-centered `f64` representation of a diagonal chord `(x0, y0) -> (x1, y1)`
/// anchored at the diagonal's own centered midpoint `(mx, my)` so bounding-box
/// and signed-distance predicates stay bit-for-bit invariant across all eight
/// `D_4` symmetries.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LocalDiagLine {
    pub(crate) query: [f64; 4],
    mx: f64,
    my: f64,
    dx: f64,
    h: f64,
    span_x: f64,
    span_y: f64,
    rising: bool,
}

impl LocalDiagLine {
    pub(crate) fn new(
        space: &CoordSpace,
        x0: i64,
        y0: i64,
        x1: i64,
        y1: i64,
        rising: bool,
    ) -> Self {
        let y_lo = y0.min(y1);
        let y_hi = y0.max(y1);
        let bx0 = space.world_int_to_centered_f64(x0, true);
        let by0 = space.world_int_to_centered_f64(y_lo, false);
        let bx1 = space.world_int_to_centered_f64(x1, true);
        let by1 = space.world_int_to_centered_f64(y_hi, false);
        let cx0_2 = 2 * (i128::from(x0) - i128::from(space.origin.0)) - space.width;
        let cx1_2 = 2 * (i128::from(x1) - i128::from(space.origin.0)) - space.width;
        let cy0_2 = 2 * (i128::from(y_lo) - i128::from(space.origin.1)) - space.height;
        let cy1_2 = 2 * (i128::from(y_hi) - i128::from(space.origin.1)) - space.height;
        let mx = ((cx0_2 + cx1_2) as f64) * 0.25;
        let my = ((cy0_2 + cy1_2) as f64) * 0.25;
        let span_x = space.width as f64;
        let span_y = space.height as f64;
        let pad = (span_x.max(span_y) * 1e-11).max(1e-9);
        Self {
            query: [bx0 - pad, by0 - pad, bx1 + pad, by1 + pad],
            mx,
            my,
            dx: (i128::from(x1) - i128::from(x0)) as f64,
            h: (i128::from(y_hi) - i128::from(y_lo)) as f64,
            span_x,
            span_y,
            rising,
        }
    }

    fn signed_bounds(&self, bbox: &[f64; 4]) -> Option<(f64, f64, f64)> {
        let [x0, y0, x1, y1] = *bbox;
        let (g_min, g_max) = if self.rising {
            (
                (x0 - self.mx) * self.h - (y1 - self.my) * self.dx,
                (x1 - self.mx) * self.h - (y0 - self.my) * self.dx,
            )
        } else {
            (
                (x0 - self.mx) * self.h + (y0 - self.my) * self.dx,
                (x1 - self.mx) * self.h + (y1 - self.my) * self.dx,
            )
        };
        if !g_min.is_finite() || !g_max.is_finite() {
            return None;
        }
        let scale = (2.0 * self.span_x * self.h + 2.0 * self.span_y * self.dx).max(1.0);
        Some((g_min, g_max, scale * 1e-9))
    }

    /// Conservative predicate: returns `true` whenever `bbox` overlaps the
    /// diagonal's bounding box and its closure intersects (within float
    /// rounding slack) the infinite diagonal line.
    pub(crate) fn box_may_cross(&self, bbox: &[f64; 4]) -> bool {
        if !f64_boxes_overlap(bbox, &self.query) {
            return false;
        }
        let Some((g_min, g_max, eps)) = self.signed_bounds(bbox) else {
            return true;
        };
        g_min <= eps && g_max >= -eps
    }

    /// Returns `true` only when every corner of `bbox` lies strictly on the
    /// `Low` (`-1`) side of the diagonal line beyond float rounding slack.
    pub(crate) fn box_strictly_low(&self, bbox: &[f64; 4]) -> bool {
        self.signed_bounds(bbox)
            .is_some_and(|(_, g_max, eps)| g_max < -eps)
    }

    /// Returns `true` only when every corner of `bbox` lies strictly on the
    /// `High` (`+1`) side of the diagonal line beyond float rounding slack.
    pub(crate) fn box_strictly_high(&self, bbox: &[f64; 4]) -> bool {
        self.signed_bounds(bbox)
            .is_some_and(|(g_min, _, eps)| g_min > eps)
    }
}

fn f64_boxes_touch(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn f64_boxes_overlap(a: &[f64; 4], b: &[f64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn f64_box_union(a: &[f64; 4], b: &[f64; 4]) -> [f64; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

impl LocalCellBvh {
    pub(crate) fn build(cells: &[LocalCell], space: &CoordSpace) -> Self {
        let mut items: Vec<([f64; 4], [f64; 4], usize)> = cells
            .iter()
            .enumerate()
            .map(|(k, c)| {
                let cb = c.centered_f64_box(space);
                (
                    cb,
                    [cb[0] + cb[2], cb[1] + cb[3], cb[2] - cb[0], cb[3] - cb[1]],
                    k,
                )
            })
            .collect();
        let mut nodes = Vec::with_capacity(items.len().saturating_mul(2));
        let mut child_pool = Vec::with_capacity(items.len().saturating_mul(2));
        let mut leaf_items = Vec::with_capacity(items.len());
        if !items.is_empty() {
            Self::build_slice(&mut items, &mut nodes, &mut child_pool, &mut leaf_items);
        }
        Self {
            nodes,
            child_pool,
            leaf_items,
        }
    }

    fn build_slice(
        items: &mut [([f64; 4], [f64; 4], usize)],
        nodes: &mut Vec<LocalCellBvhNode>,
        child_pool: &mut Vec<usize>,
        leaf_items: &mut Vec<usize>,
    ) -> usize {
        let mut bbox = items[0].0;
        for &(r, _, _) in &items[1..] {
            bbox = f64_box_union(&bbox, &r);
        }
        let (ranges, n_ranges) = if items.len() <= 1 {
            let mut r = [(0usize, 0usize); 9];
            r[0] = (0, items.len());
            (r, 1)
        } else {
            partition_symmetric_f64(items, |it| it.1)
        };
        if n_ranges <= 1 {
            let start = leaf_items.len() as u32;
            for &(_, _, item) in items.iter() {
                leaf_items.push(item);
            }
            let idx = nodes.len();
            nodes.push(LocalCellBvhNode {
                bbox,
                start,
                len: items.len() as u32,
                is_leaf: true,
            });
            return idx;
        }
        let idx = nodes.len();
        nodes.push(LocalCellBvhNode {
            bbox,
            start: 0,
            len: 0,
            is_leaf: false,
        });
        let mut children = [0usize; 9];
        for (ci, &(lo, hi)) in ranges[..n_ranges].iter().enumerate() {
            children[ci] = Self::build_slice(&mut items[lo..hi], nodes, child_pool, leaf_items);
        }
        let start = child_pool.len() as u32;
        child_pool.extend_from_slice(&children[..n_ranges]);
        nodes[idx].start = start;
        nodes[idx].len = n_ranges as u32;
        idx
    }

    fn push_children(&self, node: &LocalCellBvhNode, stack: &mut Vec<usize>) {
        let slice = &self.child_pool[node.start as usize..(node.start + node.len) as usize];
        for &child in slice.iter().rev() {
            stack.push(child);
        }
    }

    fn leaf_slice(&self, node: &LocalCellBvhNode) -> &[usize] {
        &self.leaf_items[node.start as usize..(node.start + node.len) as usize]
    }

    pub(crate) fn collect_touching(&self, query: &[f64; 4], out: &mut Vec<usize>) -> usize {
        if self.nodes.is_empty() {
            return 0;
        }
        let mut visited = 0usize;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            visited += 1;
            let node = &self.nodes[idx];
            if !f64_boxes_touch(&node.bbox, query) {
                continue;
            }
            if node.is_leaf {
                out.extend_from_slice(self.leaf_slice(node));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        visited
    }

    pub(crate) fn collect_touching_budgeted(
        &self,
        query: &[f64; 4],
        out: &mut Vec<usize>,
        visits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if *visits_left == 0 {
                return false;
            }
            *visits_left -= 1;
            let node = &self.nodes[idx];
            if !f64_boxes_touch(&node.bbox, query) {
                continue;
            }
            if node.is_leaf {
                let items = self.leaf_slice(node);
                let extra = items.len().saturating_sub(1);
                if extra > *visits_left {
                    *visits_left = 0;
                    return false;
                }
                *visits_left -= extra;
                out.extend_from_slice(items);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        true
    }

    /// Budgeted variant of [`Self::collect_overlapping`], charging both BVH
    /// node visits and emitted cell indices.
    pub(crate) fn collect_overlapping_budgeted(
        &self,
        query: &[f64; 4],
        out: &mut Vec<usize>,
        visits_left: &mut usize,
        hits_left: &mut usize,
    ) -> bool {
        if self.nodes.is_empty() {
            return true;
        }
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            if *visits_left == 0 {
                return false;
            }
            *visits_left -= 1;
            let node = &self.nodes[idx];
            if !f64_boxes_overlap(&node.bbox, query) {
                continue;
            }
            if node.is_leaf {
                let items = self.leaf_slice(node);
                if items.len() > *hits_left {
                    *hits_left = 0;
                    return false;
                }
                *hits_left -= items.len();
                out.extend_from_slice(items);
            } else {
                self.push_children(node, &mut stack);
            }
        }
        true
    }

    /// Collects cells overlapping `line.query` whose closure may intersect the
    /// diagonal line `line`, returning the number of visited BVH nodes.
    pub(crate) fn collect_overlapping_diagonal_line(
        &self,
        line: &LocalDiagLine,
        out: &mut Vec<usize>,
    ) -> usize {
        if self.nodes.is_empty() {
            return 0;
        }
        let mut visited = 0usize;
        let mut stack = Vec::with_capacity(64);
        stack.push(0usize);
        while let Some(idx) = stack.pop() {
            visited += 1;
            let node = &self.nodes[idx];
            if !line.box_may_cross(&node.bbox) {
                continue;
            }
            if node.is_leaf {
                out.extend_from_slice(self.leaf_slice(node));
            } else {
                self.push_children(node, &mut stack);
            }
        }
        visited
    }
}
