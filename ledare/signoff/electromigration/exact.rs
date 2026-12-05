// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Crate-internal exact integer arithmetic, exact rational/ray comparisons,
//! IEEE-754 boundary helpers, and step-budgeted sorting/counting utilities
//! shared across `mesh`, `diagonal_groups`, `measuring`, and `network`.

use std::cmp::Ordering;

use crate::Raised;

/// Fixed-width unsigned 384-bit integer (little-endian limbs), sufficient for
/// exact rational point comparisons on arbitrary `i64` segment coordinates
/// (`|num| < 2^194`, `den < 2^129`, cross-product `< 2^323 < 2^384`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct U384([u64; 6]);

impl U384 {
    pub(crate) const ZERO: Self = Self([0; 6]);
    pub(crate) const ONE: Self = Self([1, 0, 0, 0, 0, 0]);

    pub(crate) fn from_u64(v: u64) -> Self {
        Self([v, 0, 0, 0, 0, 0])
    }

    pub(crate) fn from_u128(v: u128) -> Self {
        Self([v as u64, (v >> 64) as u64, 0, 0, 0, 0])
    }

    pub(crate) fn is_zero(self) -> bool {
        self.0 == [0; 6]
    }

    pub(crate) fn checked_add(self, other: Self) -> Option<Self> {
        let mut out = [0u64; 6];
        let mut carry = 0u128;
        for (o, (&a, &b)) in out.iter_mut().zip(self.0.iter().zip(&other.0)) {
            let s = u128::from(a) + u128::from(b) + carry;
            *o = s as u64;
            carry = s >> 64;
        }
        (carry == 0).then_some(Self(out))
    }

    pub(crate) fn bit_len(self) -> u32 {
        for i in (0..6).rev() {
            if self.0[i] != 0 {
                return (i as u32) * 64 + (64 - self.0[i].leading_zeros());
            }
        }
        0
    }

    pub(crate) fn add(self, other: Self) -> Self {
        let mut out = [0u64; 6];
        let mut carry = 0u128;
        for (o, (&a, &b)) in out.iter_mut().zip(self.0.iter().zip(&other.0)) {
            let s = u128::from(a) + u128::from(b) + carry;
            *o = s as u64;
            carry = s >> 64;
        }
        debug_assert_eq!(carry, 0, "U384 addition overflow");
        Self(out)
    }

    pub(crate) fn sub(self, other: Self) -> Self {
        let mut out = [0u64; 6];
        let mut borrow = 0i128;
        for (o, (&a, &b)) in out.iter_mut().zip(self.0.iter().zip(&other.0)) {
            let d = i128::from(a) - i128::from(b) - borrow;
            if d < 0 {
                *o = (d + (1i128 << 64)) as u64;
                borrow = 1;
            } else {
                *o = d as u64;
                borrow = 0;
            }
        }
        debug_assert_eq!(borrow, 0, "U384 subtraction underflow");
        Self(out)
    }

    pub(crate) fn shl(self, shift: u32) -> Self {
        if shift == 0 || self.is_zero() {
            return self;
        }
        debug_assert!(shift < 384, "U384 shift out of range");
        let word_shift = (shift / 64) as usize;
        let bit_shift = shift % 64;
        let mut out = [0u64; 6];
        for i in 0..6 {
            let v = self.0[i];
            if v == 0 {
                continue;
            }
            let dst = i + word_shift;
            debug_assert!(dst < 6, "U384 shift overflow");
            if bit_shift == 0 {
                out[dst] |= v;
            } else {
                out[dst] |= v << bit_shift;
                let carry = v >> (64 - bit_shift);
                if carry != 0 {
                    debug_assert!(dst + 1 < 6, "U384 shift carry overflow");
                    out[dst + 1] |= carry;
                }
            }
        }
        Self(out)
    }

    pub(crate) fn to_u128(self) -> Option<u128> {
        if self.0[2] == 0 && self.0[3] == 0 && self.0[4] == 0 && self.0[5] == 0 {
            Some(u128::from(self.0[0]) | (u128::from(self.0[1]) << 64))
        } else {
            None
        }
    }

    pub(crate) fn to_decimal_string(self) -> String {
        if let Some(v) = self.to_u128() {
            return v.to_string();
        }
        const BASE: u128 = 1_000_000_000;
        let mut cur = self;
        let mut chunks: Vec<u32> = Vec::new();
        while !cur.is_zero() {
            let mut rem = 0u128;
            for limb in cur.0.iter_mut().rev() {
                let val = (rem << 64) | u128::from(*limb);
                *limb = (val / BASE) as u64;
                rem = val % BASE;
            }
            chunks.push(rem as u32);
        }
        let mut out = chunks.pop().expect("non-zero").to_string();
        for chunk in chunks.into_iter().rev() {
            use std::fmt::Write;
            let _ = write!(&mut out, "{chunk:09}");
        }
        out
    }

    /// Exact integer division `(quotient, remainder)` for `0 < divisor < 2^383`.
    pub(crate) fn div_rem(self, divisor: Self) -> (Self, Self) {
        debug_assert!(!divisor.is_zero(), "U384 division by zero");
        debug_assert!(divisor.0[5] < (1u64 << 63), "U384 divisor headroom");
        let mut q = Self::ZERO;
        let mut r = Self::ZERO;
        for bit in (0..384).rev() {
            r = r.shl(1);
            if ((self.0[bit / 64] >> (bit % 64)) & 1) != 0 {
                r.0[0] |= 1;
            }
            if r >= divisor {
                r = r.sub(divisor);
                q.0[bit / 64] |= 1u64 << (bit % 64);
            }
        }
        (q, r)
    }

    /// Exact integer ceiling division `ceil(self / divisor)` for `0 < divisor < 2^383`.
    pub(crate) fn div_ceil(self, divisor: Self) -> Self {
        let (q, r) = self.div_rem(divisor);
        if r.is_zero() { q } else { q.add(Self::ONE) }
    }

    /// Correctly rounded (round-to-nearest-even) IEEE-754 `f64` quotient
    /// `num / den` for positive `num, den < 2^255` (normal finite result).
    pub(crate) fn div_to_f64(num: Self, den: Self) -> f64 {
        debug_assert!(!den.is_zero(), "U384 division by zero");
        debug_assert!(num.bit_len() <= 255 && den.bit_len() <= 255);
        if num.is_zero() {
            return 0.0;
        }
        let mut exp = num.bit_len() as i32 - den.bit_len() as i32;
        let less = if exp >= 0 {
            num < den.shl(exp as u32)
        } else {
            num.shl((-exp) as u32) < den
        };
        if less {
            exp -= 1;
        }
        let shift = 52 - exp;
        let (a, b) = if shift >= 0 {
            (num.shl(shift as u32), den)
        } else {
            (num, den.shl((-shift) as u32))
        };
        let (q_u384, r) = a.div_rem(b);
        let mut q = q_u384.0[0];
        match r.shl(1).cmp(&b) {
            Ordering::Greater => q += 1,
            Ordering::Equal if (q & 1) != 0 => q += 1,
            Ordering::Less | Ordering::Equal => {}
        }
        if q == (1u64 << 53) {
            q >>= 1;
            exp += 1;
        }
        let exp_bits = ((exp + 1023) as u64) << 52;
        let frac_bits = q & ((1u64 << 52) - 1);
        f64::from_bits(exp_bits | frac_bits)
    }

    pub(crate) fn checked_mul(self, other: Self) -> Option<Self> {
        let mut out = [0u64; 6];
        for i in 0..6 {
            let ai = u128::from(self.0[i]);
            if ai == 0 {
                continue;
            }
            let mut carry = 0u128;
            for j in 0..6 {
                let bj = u128::from(other.0[j]);
                if i + j < 6 {
                    let prod = ai * bj + u128::from(out[i + j]) + carry;
                    out[i + j] = prod as u64;
                    carry = prod >> 64;
                } else if bj != 0 || carry != 0 {
                    return None;
                }
            }
            if carry != 0 {
                return None;
            }
        }
        Some(Self(out))
    }

    pub(crate) fn mul(self, other: Self) -> Self {
        let mut out = [0u64; 6];
        for i in 0..6 {
            let ai = u128::from(self.0[i]);
            if ai == 0 {
                continue;
            }
            let mut carry = 0u128;
            for j in 0..6 {
                let bj = u128::from(other.0[j]);
                if i + j < 6 {
                    let prod = ai * bj + u128::from(out[i + j]) + carry;
                    out[i + j] = prod as u64;
                    carry = prod >> 64;
                } else {
                    debug_assert_eq!(bj, 0, "U384 multiplication overflow");
                    debug_assert_eq!(carry, 0, "U384 multiplication carry overflow");
                }
            }
            debug_assert_eq!(carry, 0, "U384 multiplication tail carry overflow");
        }
        Self(out)
    }
}

impl Ord for U384 {
    fn cmp(&self, other: &Self) -> Ordering {
        for i in (0..6).rev() {
            match self.0[i].cmp(&other.0[i]) {
                Ordering::Equal => {}
                ord => return ord,
            }
        }
        Ordering::Equal
    }
}

impl PartialOrd for U384 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Sign-magnitude exact 384-bit integer with canonical non-negative zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct S384 {
    pub(crate) neg: bool,
    pub(crate) mag: U384,
}

impl S384 {
    pub(crate) const ZERO: Self = Self {
        neg: false,
        mag: U384::ZERO,
    };

    pub(crate) fn from_i64(v: i64) -> Self {
        Self {
            neg: v < 0,
            mag: U384::from_u64(v.unsigned_abs()),
        }
    }

    pub(crate) fn from_u64(v: u64) -> Self {
        Self {
            neg: false,
            mag: U384::from_u64(v),
        }
    }

    pub(crate) fn from_i128(v: i128) -> Self {
        Self {
            neg: v < 0,
            mag: U384::from_u128(v.unsigned_abs()),
        }
    }

    pub(crate) fn diff_i64(a: i64, b: i64) -> Self {
        Self::from_i128(i128::from(a) - i128::from(b))
    }

    pub(crate) fn negate(self) -> Self {
        if self.mag.is_zero() {
            Self::ZERO
        } else {
            Self {
                neg: !self.neg,
                mag: self.mag,
            }
        }
    }

    pub(crate) fn add(self, other: Self) -> Self {
        if self.neg == other.neg {
            let mag = self.mag.add(other.mag);
            Self {
                neg: !mag.is_zero() && self.neg,
                mag,
            }
        } else {
            match self.mag.cmp(&other.mag) {
                Ordering::Greater => Self {
                    neg: self.neg,
                    mag: self.mag.sub(other.mag),
                },
                Ordering::Less => Self {
                    neg: other.neg,
                    mag: other.mag.sub(self.mag),
                },
                Ordering::Equal => Self::ZERO,
            }
        }
    }

    pub(crate) fn sub(self, other: Self) -> Self {
        self.add(other.negate())
    }

    pub(crate) fn mul(self, other: Self) -> Self {
        let mag = self.mag.mul(other.mag);
        Self {
            neg: !mag.is_zero() && (self.neg != other.neg),
            mag,
        }
    }

    pub(crate) fn mul_u384(self, other: U384) -> Self {
        let mag = self.mag.mul(other);
        Self {
            neg: !mag.is_zero() && self.neg,
            mag,
        }
    }
}

impl Ord for S384 {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self.neg, other.neg) {
            (true, false) => Ordering::Less,
            (false, true) => Ordering::Greater,
            (false, false) => self.mag.cmp(&other.mag),
            (true, true) => other.mag.cmp(&self.mag),
        }
    }
}

impl PartialOrd for S384 {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Exact product `u * v` as `(hi, lo)` where `u < 2^65` and `v: u64`.
pub(crate) fn mul_u65_u64(u: u128, v: u64) -> (u128, u128) {
    let u_hi = u >> 64;
    let u_lo = u as u64 as u128;
    let p0 = u_lo * u128::from(v);
    if u_hi == 0 {
        (0, p0)
    } else {
        let (lo, c) = p0.overflowing_add(u128::from(v) << 64);
        (u128::from(c), lo)
    }
}

/// Exact product `a * b` as `(hi, lo)` where `val = hi * 2^128 + lo`, for any
/// `a, b <= 2^64` (such as differences between `f64`-rounded `i64` coordinates).
pub(crate) fn mul_u65_u65(a: u128, b: u128) -> (u128, u128) {
    let (a_hi, a_lo) = (a >> 64, a as u64 as u128);
    let (b_hi, b_lo) = (b >> 64, b as u64 as u128);
    let lo_lo = a_lo * b_lo;
    let mid = a_hi * b_lo + b_hi * a_lo + (lo_lo >> 64);
    let hi = a_hi * b_hi + (mid >> 64);
    let lo = ((mid & u128::from(u64::MAX)) << 64) | (lo_lo as u64 as u128);
    (hi, lo)
}

/// Exact positive run/rise ratio `(dx, dy)` (`dy > 0`, both `<= 2^64`).
pub(crate) type Ray = (u128, u128);

/// Exact comparison of two run/rise ratios `a.0 / a.1` vs `b.0 / b.1`
/// (`a.1 > 0`, `b.1 > 0`, all `<= 2^64`) with zero overflow.
pub(crate) fn cmp_ray(a: Ray, b: Ray) -> Ordering {
    mul_u65_u65(a.0, b.1).cmp(&mul_u65_u65(b.0, a.1))
}

/// Exact comparison of two signed/unsigned products `a * b` vs `c * d` where
/// `|a|, |c|, b, d <= 2^64`, with zero overflow.
pub(crate) fn cmp_signed_prod(a: i128, b: u128, c: i128, d: u128) -> Ordering {
    match (a < 0, c < 0) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => mul_u65_u65(a.unsigned_abs(), b).cmp(&mul_u65_u65(c.unsigned_abs(), d)),
        (true, true) => mul_u65_u65(c.unsigned_abs(), d).cmp(&mul_u65_u65(a.unsigned_abs(), b)),
    }
}

/// Exact sign (-1 low, 0 on line, +1 high) of a point given in doubled integer
/// coordinates `(px2, py2) = (2 * x, 2 * y)` relative to the diagonal segment
/// `(x0, y0) -> (x1, y1)` (`x0 < x1`, `y0 != y1`), with zero overflow for any
/// `i64` coordinates.
pub(crate) fn sign_side_doubled(px2: i128, py2: i128, x0: i64, y0: i64, x1: i64, y1: i64) -> i8 {
    let dx = x1.abs_diff(x0);
    let dy = y1.abs_diff(y0);
    let a = px2 - 2 * i128::from(x0);
    let c = if y1 > y0 {
        py2 - 2 * i128::from(y0)
    } else {
        2 * i128::from(y0) - py2
    };
    let (sa, sc) = (a.signum(), c.signum());
    let ord = match sa.cmp(&sc) {
        Ordering::Equal if sa == 0 => Ordering::Equal,
        Ordering::Equal => {
            let lhs = mul_u65_u64(a.unsigned_abs(), dy);
            let rhs = mul_u65_u64(c.unsigned_abs(), dx);
            if sa > 0 { lhs.cmp(&rhs) } else { rhs.cmp(&lhs) }
        }
        other => other,
    };
    match ord {
        Ordering::Less => -1,
        Ordering::Equal => 0,
        Ordering::Greater => 1,
    }
}

/// Exact worst-case comparison count for `slice::partition_point` /
/// `slice::binary_search_by` on a slice of length `len`: `ceil(log2(len)) + 1`
/// (0 for an empty slice).
pub(crate) fn binary_search_steps(len: usize) -> usize {
    if len == 0 {
        0
    } else {
        (usize::BITS - (len - 1).leading_zeros()) as usize + 1
    }
}

/// Exact total item visits across every slice of a balanced binary split
/// (`mid = len / 2`) over `n` items: `n * (floor(log2(n)) + 1) + 2 * (n - 2^floor(log2(n)))`.
pub(crate) fn bvh_build_steps(n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    let k = (usize::BITS - 1 - n.leading_zeros()) as usize;
    n.saturating_mul(k + 1)
        .saturating_add(2usize.saturating_mul(n - (1usize << k)))
}

/// Conservative upper bound on item visits and partition work performed by the
/// `D_4`-symmetric rank-partitioned BVH builder (`partition_symmetric_*` plus
/// `group_by_bucket`) over `n` items: `n` initial item setups, `2n` leaf
/// visits, and `14` item operations per internal visit (`bbox`, spread scan,
/// up to two axis coordinate extractions, introselect + even-half max scan,
/// bucket count, scratch copy, and redistribution) across all halving levels
/// (`bvh_build_steps(n) - n`) plus up to three non-halving coordinate-collapse
/// levels (`3n` when `n >= 2`).
pub(crate) fn symmetric_bvh_build_steps(n: usize) -> usize {
    if n == 0 {
        return 0;
    }
    if n == 1 {
        return 3;
    }
    let internal = bvh_build_steps(n).saturating_sub(n);
    let collapse_levels = n.saturating_mul(3);
    internal
        .saturating_add(collapse_levels)
        .saturating_mul(14)
        .saturating_add(n.saturating_mul(3))
}

/// Merges two adjacent natural runs `stack[idx]` and `stack[idx + 1]` in place,
/// copying only the shorter run into `buf` and charging `charge()` on every
/// comparison.
fn merge_runs<T: Copy>(
    slice: &mut [T],
    stack: &mut Vec<(usize, usize)>,
    idx: usize,
    buf: &mut Vec<T>,
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
    charge: &mut impl FnMut() -> Result<(), Raised>,
) -> Result<(), Raised> {
    let (a, len1) = stack[idx];
    let (b, len2) = stack[idx + 1];
    let c = b + len2;
    if len1 <= len2 {
        buf.clear();
        buf.extend_from_slice(&slice[a..b]);
        let (mut li, mut ri, mut out) = (0usize, b, a);
        while li < len1 && ri < c {
            charge()?;
            if cmp(&slice[ri], &buf[li]) == Ordering::Less {
                slice[out] = slice[ri];
                ri += 1;
            } else {
                slice[out] = buf[li];
                li += 1;
            }
            out += 1;
        }
        if li < len1 {
            slice[out..c].copy_from_slice(&buf[li..len1]);
        }
    } else {
        buf.clear();
        buf.extend_from_slice(&slice[b..c]);
        let (mut li, mut ri, mut out) = (b, len2, c);
        while li > a && ri > 0 {
            charge()?;
            if cmp(&buf[ri - 1], &slice[li - 1]) == Ordering::Less {
                out -= 1;
                li -= 1;
                slice[out] = slice[li];
            } else {
                out -= 1;
                ri -= 1;
                slice[out] = buf[ri];
            }
        }
        if ri > 0 {
            slice[a..a + ri].copy_from_slice(&buf[..ri]);
        }
    }
    stack[idx].1 = len1 + len2;
    stack.remove(idx + 1);
    Ok(())
}

/// Scans the next maximal monotone run starting at `start`, reversing strictly
/// descending runs in place so the returned end index bounds a sorted slice.
fn scan_next_run<T: Copy>(
    slice: &mut [T],
    start: usize,
    cmp: &mut impl FnMut(&T, &T) -> Ordering,
    charge: &mut impl FnMut() -> Result<(), Raised>,
) -> Result<usize, Raised> {
    let n = slice.len();
    if start + 1 == n {
        return Ok(n);
    }
    charge()?;
    let mut i = start + 2;
    if cmp(&slice[start + 1], &slice[start]) == Ordering::Less {
        while i < n {
            charge()?;
            if cmp(&slice[i], &slice[i - 1]) == Ordering::Less {
                i += 1;
            } else {
                break;
            }
        }
        slice[start..i].reverse();
    } else {
        while i < n {
            charge()?;
            if cmp(&slice[i], &slice[i - 1]) != Ordering::Less {
                i += 1;
            } else {
                break;
            }
        }
    }
    Ok(i)
}

/// Natural merge sort charging `charge()` on every element comparison so
/// sorting stops immediately on budget exhaustion, takes `n - 1` comparisons
/// with zero scratch allocation on already-sorted input, bounds total work to
/// `O(comparisons)` (merging only the shorter run into a reusable buffer), and
/// uses `O(n log n)` comparisons on any input or toolchain.
pub(crate) fn sort_budgeted_by<T: Copy>(
    slice: &mut [T],
    mut cmp: impl FnMut(&T, &T) -> Ordering,
    mut charge: impl FnMut() -> Result<(), Raised>,
) -> Result<(), Raised> {
    let n = slice.len();
    if n <= 1 {
        return Ok(());
    }
    let mut stack: Vec<(usize, usize)> = Vec::new();
    let mut buf: Vec<T> = Vec::new();
    let mut i = 0usize;
    while i < n {
        let start = i;
        i = scan_next_run(slice, start, &mut cmp, &mut charge)?;
        stack.push((start, i - start));
        while stack.len() > 1 {
            let m = stack.len();
            if (m >= 3 && stack[m - 3].1 <= stack[m - 2].1 + stack[m - 1].1)
                || (m >= 4 && stack[m - 4].1 <= stack[m - 3].1 + stack[m - 2].1)
            {
                let target = if stack[m - 3].1 < stack[m - 1].1 {
                    m - 3
                } else {
                    m - 2
                };
                merge_runs(slice, &mut stack, target, &mut buf, &mut cmp, &mut charge)?;
            } else if stack[m - 2].1 <= stack[m - 1].1 {
                merge_runs(slice, &mut stack, m - 2, &mut buf, &mut cmp, &mut charge)?;
            } else {
                break;
            }
        }
    }
    while stack.len() > 1 {
        let mut m = stack.len() - 2;
        if m > 0 && stack[m - 1].1 < stack[m + 1].1 {
            m -= 1;
        }
        merge_runs(slice, &mut stack, m, &mut buf, &mut cmp, &mut charge)?;
    }
    Ok(())
}

/// Order-independent `O(n log n)` upper-bound step charge for sorting `n`
/// elements, ensuring budget exhaustion is invariant under input reflection or
/// rotation.
pub(crate) fn sort_step_cost(n: usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let bits = (usize::BITS - (n - 1).leading_zeros()) as usize;
    n.saturating_mul(bits)
}

/// Smallest `f64` strictly greater than positive finite `x` (or `INFINITY`
/// if `x` is already `f64::MAX` or non-finite).
pub(crate) fn next_up_pos(x: f64) -> f64 {
    if !x.is_finite() {
        return f64::INFINITY;
    }
    if x <= 0.0 {
        return f64::from_bits(1);
    }
    f64::from_bits(x.to_bits() + 1)
}
