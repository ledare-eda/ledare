// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A quantity at each time of a period, as voltages.py held it in a numpy
//! array, and NumPy's rules of an operation on two of them: of the same
//! length, or one of length 1 taken at every time, as NumPy broadcasts a
//! one-dimensional array, or else the ValueError in NumPy's words; an
//! array indexed out of its bounds, or by a mask of another length, the
//! IndexError in its words. Each element's operation is one IEEE
//! operation, Rust's as NumPy's, and an invalid one's NaN x86's, on every
//! CPU (signoff_numpy's `subtract` and the others).

use signoff_readings::{Class, Raised};

/// A quantity at each time, in volts or seconds.
pub type Series = Vec<f64>;

/// The shapes of NumPy's error, of one-dimensional arrays of `lengths`, a
/// scalar's `None`: "(3,) (2,) () ".
fn shapes(lengths: &[Option<usize>]) -> String {
    lengths
        .iter()
        .map(|n| match n {
            Some(n) => format!("({n},) "),
            None => "() ".to_string(),
        })
        .collect()
}

/// NumPy's broadcasting error of operands of `lengths`.
pub fn unbroadcast(lengths: &[Option<usize>]) -> Raised {
    Raised::new(
        Class::ValueError,
        format!(
            "operands could not be broadcast together with shapes {}",
            shapes(lengths)
        ),
    )
}

/// The length that arrays of `lengths` broadcast to, a scalar's `None`
/// taken at every time: their common length, of those that aren't 1, or 1;
/// None where two that aren't 1 differ.
fn broadcast(lengths: &[Option<usize>]) -> Option<usize> {
    let mut found: Option<usize> = None;
    for n in lengths.iter().flatten().copied() {
        match found {
            None | Some(1) => found = Some(n),
            Some(m) if n == 1 || n == m => {}
            Some(_) => return None,
        }
    }
    Some(found.unwrap_or(1))
}

/// `a op b`, element by element, as NumPy broadcasts them.
pub fn zip<A: Copy, B: Copy, T>(
    a: &[A],
    b: &[B],
    op: impl Fn(A, B) -> T,
) -> Result<Vec<T>, Raised> {
    let mut found = Vec::new();
    zip_into(&mut found, a, b, op)?;
    Ok(found)
}

/// `zip`, into `out`, emptied first, so that a caller reuses its buffer.
pub fn zip_into<A: Copy, B: Copy, T>(
    out: &mut Vec<T>,
    a: &[A],
    b: &[B],
    op: impl Fn(A, B) -> T,
) -> Result<(), Raised> {
    let lengths = [Some(a.len()), Some(b.len())];
    let n = broadcast(&lengths).ok_or_else(|| unbroadcast(&lengths))?;
    let at = |s: &[A], k: usize| if s.len() == 1 { s[0] } else { s[k] };
    let bt = |s: &[B], k: usize| if s.len() == 1 { s[0] } else { s[k] };
    out.clear();
    out.extend((0..n).map(|k| op(at(a, k), bt(b, k))));
    Ok(())
}

/// `op` of each element of `a`.
pub fn map<A: Copy, T>(a: &[A], op: impl Fn(A) -> T) -> Vec<T> {
    a.iter().map(|&x| op(x)).collect()
}

/// `np.where(condition, a, scalar)`.
pub fn choose(condition: &[bool], a: &[f64], scalar: f64) -> Result<Series, Raised> {
    let lengths = [Some(condition.len()), Some(a.len()), None];
    broadcast(&lengths).ok_or_else(|| unbroadcast(&lengths))?;
    zip(condition, a, |c, x| if c { x } else { scalar })
}

/// `np.divide(a, b, out=np.zeros_like(b), where=condition)`: each
/// quotient where `condition` holds, 0.0 elsewhere.
pub fn divide_where(a: &[f64], b: &[f64], condition: &[bool]) -> Result<Series, Raised> {
    let lengths = [
        Some(a.len()),
        Some(b.len()),
        Some(b.len()),
        Some(condition.len()),
    ];
    let n = broadcast(&lengths).ok_or_else(|| unbroadcast(&lengths))?;
    if n != b.len() {
        // The output, `b`'s shape, can't take a broadcast to another.
        return Err(unbroadcast(&lengths));
    }
    let quotients = zip(a, b, signoff_numpy::divide)?;
    zip(&quotients, condition, |q, c| if c { q } else { 0.0 })
}

/// `array[k]` of an array of `length`: NumPy's IndexError past its bounds.
pub fn index(length: usize, k: isize) -> Result<usize, Raised> {
    let found = if k < 0 { length as isize + k } else { k };
    if found < 0 || found as usize >= length {
        return Err(Raised::new(
            Class::IndexError,
            format!("index {k} is out of bounds for axis 0 with size {length}"),
        ));
    }
    Ok(found as usize)
}

/// `array[mask]`: the elements where `mask` holds; NumPy's IndexError of a
/// mask of another length.
pub fn masked(array: &[f64], mask: &[bool]) -> Result<Series, Raised> {
    if array.len() != mask.len() {
        return Err(Raised::new(
            Class::IndexError,
            format!(
                "boolean index did not match indexed array along dimension 0; dimension is {} \
                 but corresponding boolean dimension is {}",
                array.len(),
                mask.len()
            ),
        ));
    }
    Ok(array
        .iter()
        .zip(mask)
        .filter(|(_, keep)| **keep)
        .map(|(x, _)| *x)
        .collect())
}

/// `np.diff(values)`.
pub fn diff(values: &[f64]) -> Series {
    values
        .windows(2)
        .map(|w| signoff_numpy::subtract(w[1], w[0]))
        .collect()
}

/// `np.argmax(values)`, NumPy's ValueError of an empty array.
pub fn argmax(values: &[f64]) -> Result<usize, Raised> {
    signoff_numpy::argmax(values).ok_or_else(|| {
        Raised::new(
            Class::ValueError,
            "attempt to get argmax of an empty sequence",
        )
    })
}

/// `np.max(values)`, NumPy's ValueError of an empty array.
pub fn max(values: &[f64]) -> Result<f64, Raised> {
    signoff_numpy::max(values).ok_or_else(|| {
        Raised::new(
            Class::ValueError,
            "zero-size array to reduction operation maximum which has no identity",
        )
    })
}
