// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the crate gives faer's LU: both triangles of the matrix, the
//! column order from the SuperLU port, and arrays reserved fallibly, so that a matrix too
//! large for memory is an error, not an abort.

use crate::Error;

/// Why one attempt at the factor failed: faer's LU or the crate's arrays.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Failed {
    /// A pivot of exactly zero: the column `.0` of the order.
    Zero(usize),
    /// A pivot that isn't finite: the column `.0` of the order.
    NotFinite(usize),
    /// An array of the factor didn't fit in memory.
    OutOfMemory,
}

impl From<Failed> for Error {
    fn from(failed: Failed) -> Error {
        match failed {
            Failed::Zero(_) => Error::Singular,
            Failed::NotFinite(at) => {
                Error::NotFinite(format!("the factor's pivot {at} isn't finite"))
            }
            Failed::OutOfMemory => Error::OutOfMemory,
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The bytes that the factor's arrays may still take, in a test that
    /// holds them to a budget, as a cap on the address space would.
    pub(crate) static BUDGET: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) };
}

/// Reserves room in `v` for `extra` more items, or fails, as a cap on the
/// address space fails an allocation.
pub(crate) fn reserve<T>(v: &mut Vec<T>, extra: usize) -> Result<(), Failed> {
    #[cfg(test)]
    {
        if v.capacity() - v.len() < extra {
            let bytes = extra.saturating_mul(std::mem::size_of::<T>());
            let left = BUDGET.with(|b| b.get());
            if let Some(left) = left {
                if bytes > left {
                    return Err(Failed::OutOfMemory);
                }
                BUDGET.with(|b| b.set(Some(left - bytes)));
            }
        }
    }
    v.try_reserve(extra).map_err(|_| Failed::OutOfMemory)
}

/// A copy of `values`, or a failure where it doesn't fit.
pub(crate) fn copied<T: Clone>(values: &[T]) -> Result<Vec<T>, Failed> {
    let mut v = Vec::new();
    reserve(&mut v, values.len())?;
    v.extend_from_slice(values);
    Ok(v)
}

/// `n` copies of `value`, or a failure where they don't fit.
pub(crate) fn filled<T: Clone>(n: usize, value: T) -> Result<Vec<T>, Failed> {
    let mut v = Vec::new();
    reserve(&mut v, n)?;
    v.resize(n, value);
    Ok(v)
}

/// A matrix in compressed sparse columns, both triangles, each column's
/// rows rising.
pub(crate) struct Full {
    pub col_ptr: Vec<usize>,
    pub row_idx: Vec<usize>,
    pub values: Vec<f64>,
}

/// COLAMD's order, postordered by its column elimination tree.
pub(crate) fn postordered(a: &Full, order: Vec<usize>) -> Result<Vec<usize>, Failed> {
    let number = superlu_order::column_postorder(&a.col_ptr, &a.row_idx, &order, filled, reserve)?;
    let mut found = filled(order.len(), 0usize)?;
    for (k, &column) in order.iter().enumerate() {
        found[number[k]] = column;
    }
    Ok(found)
}
