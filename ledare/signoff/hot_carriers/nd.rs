// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A period's series as hot_carriers.py held them, NumPy arrays of any
//! shape, and what the check did with them: element by element, broadcast
//! as NumPy broadcasts arrays of any dimensions, its ValueError in its
//! words where they don't broadcast; indexed by the first axis (`row`), its
//! IndexError in its words; and made a float (`float`), its TypeError of
//! more than one element. Ledare's channels are of one dimension, of which
//! each operation is the one-dimensional one; another shape that a caller
//! gives in process is measured as the Python measured it, or refused where
//! the Python refused it.

use signoff_readings::{Class, Raised};

/// An array, its values in C order and its shape; of no dimensions, an
/// array or NumPy's scalar (`scalar`), which an operation on arrays of no
/// dimensions gives, and which NumPy indexes in other words.
#[derive(Clone, Debug, PartialEq)]
pub struct Nd<T> {
    pub values: Vec<T>,
    pub shape: Vec<usize>,
    pub scalar: bool,
}

impl<T: Copy> Nd<T> {
    /// An array of `values` of `shape`.
    pub fn of(values: Vec<T>, shape: Vec<usize>) -> Nd<T> {
        Nd {
            values,
            shape,
            scalar: false,
        }
    }

    /// An array of one dimension, of `values`.
    pub fn line(values: Vec<T>) -> Nd<T> {
        let shape = vec![values.len()];
        Nd::of(values, shape)
    }

    /// `op` of each element, of the same shape, as a ufunc gives it: of no
    /// dimensions, NumPy's scalar.
    pub fn map<U>(&self, op: impl Fn(T) -> U) -> Nd<U> {
        Nd {
            values: self.values.iter().map(|&v| op(v)).collect(),
            shape: self.shape.clone(),
            scalar: self.shape.is_empty(),
        }
    }

    /// `self[k]`, of the first axis: NumPy's IndexError of an array or a
    /// scalar of no dimensions, or of `k` past the first axis.
    pub fn row(&self, k: usize) -> Result<Nd<T>, Raised> {
        let Some(&first) = self.shape.first() else {
            return Err(Raised::new(
                Class::IndexError,
                if self.scalar {
                    "invalid index to scalar variable."
                } else {
                    "too many indices for array: array is 0-dimensional, but 1 were indexed"
                },
            ));
        };
        if k >= first {
            return Err(Raised::new(
                Class::IndexError,
                format!("index {k} is out of bounds for axis 0 with size {first}"),
            ));
        }
        let inner: usize = self.shape[1..].iter().product();
        // A row of one dimension's array is NumPy's scalar.
        Ok(Nd {
            values: self.values[k * inner..(k + 1) * inner].to_vec(),
            shape: self.shape[1..].to_vec(),
            scalar: self.shape.len() == 1,
        })
    }
}

impl Nd<f64> {
    /// `float(self)`: its one element; NumPy's TypeError of an array of
    /// more or fewer.
    pub fn float(&self) -> Result<f64, Raised> {
        match self.values.as_slice() {
            [value] => Ok(*value),
            _ => Err(Raised::new(
                Class::TypeError,
                "only length-1 arrays can be converted to Python scalars",
            )),
        }
    }
}

/// A shape as NumPy's broadcasting error writes it: "(3,)", "(2,3)", "()".
fn written(shape: &[usize]) -> String {
    match shape {
        [] => "()".to_string(),
        [n] => format!("({n},)"),
        _ => format!(
            "({})",
            shape
                .iter()
                .map(usize::to_string)
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

/// The shape that `a` and `b` broadcast to, right-aligned, each dimension
/// equal or one of them 1: NumPy's ValueError of shapes that don't.
fn broadcast(a: &[usize], b: &[usize]) -> Result<Vec<usize>, Raised> {
    let n = a.len().max(b.len());
    let dim = |shape: &[usize], k: usize| {
        let offset = n - shape.len();
        if k < offset { 1 } else { shape[k - offset] }
    };
    let mut found = Vec::with_capacity(n);
    for k in 0..n {
        let (x, y) = (dim(a, k), dim(b, k));
        if x == y || y == 1 {
            found.push(x);
        } else if x == 1 {
            found.push(y);
        } else {
            return Err(Raised::new(
                Class::ValueError,
                format!(
                    "operands could not be broadcast together with shapes {} {} ",
                    written(a),
                    written(b)
                ),
            ));
        }
    }
    Ok(found)
}

/// The strides of `shape`, right-aligned to `n` dimensions of `out`, 0
/// where it is broadcast.
fn strides(shape: &[usize], out: &[usize]) -> Vec<usize> {
    let offset = out.len() - shape.len();
    let mut found = vec![0; out.len()];
    let mut stride = 1;
    for k in (0..shape.len()).rev() {
        if shape[k] != 1 || out[offset + k] == 1 {
            found[offset + k] = stride;
        }
        stride *= shape[k];
    }
    found
}

/// `a op b`, element by element, broadcast as NumPy broadcasts them.
pub fn zip<A: Copy, B: Copy, T>(
    a: &Nd<A>,
    b: &Nd<B>,
    op: impl Fn(A, B) -> T,
) -> Result<Nd<T>, Raised> {
    let shape = broadcast(&a.shape, &b.shape)?;
    if a.shape == shape && b.shape == shape {
        // The common case, of one shape: element by element.
        let scalar = shape.is_empty();
        return Ok(Nd {
            values: a
                .values
                .iter()
                .zip(&b.values)
                .map(|(&x, &y)| op(x, y))
                .collect(),
            shape,
            scalar,
        });
    }
    let size: usize = shape.iter().product();
    let (sa, sb) = (strides(&a.shape, &shape), strides(&b.shape, &shape));
    let mut index = vec![0usize; shape.len()];
    let mut values = Vec::with_capacity(size);
    for _ in 0..size {
        let at = |s: &[usize]| index.iter().zip(s).map(|(i, s)| i * s).sum::<usize>();
        values.push(op(a.values[at(&sa)], b.values[at(&sb)]));
        // The next index, the last axis fastest, as C order runs.
        for k in (0..shape.len()).rev() {
            index[k] += 1;
            if index[k] < shape[k] {
                break;
            }
            index[k] = 0;
        }
    }
    let scalar = shape.is_empty();
    Ok(Nd {
        values,
        shape,
        scalar,
    })
}

/// `np.flatnonzero(mask)`: the indices, in C order, of the elements that
/// hold.
pub fn flatnonzero(mask: &Nd<bool>) -> Vec<usize> {
    mask.values
        .iter()
        .enumerate()
        .filter(|(_, held)| **held)
        .map(|(k, _)| k)
        .collect()
}
