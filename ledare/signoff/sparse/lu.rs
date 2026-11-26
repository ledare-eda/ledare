//! What the crate gives faer's LU: both triangles of the matrix, the
//! column order postordered by the column elimination tree as SuperLU's
//! `sp_preorder` does, and arrays reserved fallibly, so that a matrix too
//! large for memory is an error, not an abort.
//!
//! `column_tree` and `postorder` are derived from SuperLU's
//! SRC/sp_coletree.c (`sp_coletree`, `TreePostorder`, `nr_etdfs`), as
//! SciPy 1.16.1 ships it: Copyright (c) 2003, The Regents of the
//! University of California, through Lawrence Berkeley National Laboratory
//! (subject to receipt of any required approvals from U.S. Dept. of
//! Energy), All rights reserved; under the BSD licence in
//! third_party/licenses/SuperLU-License.txt, as
//! third_party/licenses/README.md says. And, as the file carries it:
//!
//!   -- SuperLU routine (version 3.1) --
//!   Univ. of California Berkeley, Xerox Palo Alto Research Center,
//!   and Lawrence Berkeley National Lab.
//!   August 1, 2008
//!
//!   Copyright (c) 1994 by Xerox Corporation.  All rights reserved.
//!
//!   THIS MATERIAL IS PROVIDED AS IS, WITH ABSOLUTELY NO WARRANTY
//!   EXPRESSED OR IMPLIED.  ANY USE IS AT YOUR OWN RISK.
//!
//!   Permission is hereby granted to use or copy this program for any
//!   purpose, provided the above notices are retained on all copies.
//!   Permission to modify the code and to distribute modified code is
//!   granted, provided the above notices are retained, and a notice that
//!   the code was modified is included with the above copyright notice.
//!
//! Modified: translated into Rust, of a column order `order` of a matrix
//! whose columns hold both triangles, its arrays reserved fallibly; the
//! disjoint sets' path halving written as a loop, and the postorder's
//! depth-first walk on a stack of its own; the parent of a root `n`.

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

impl Full {
    fn column(&self, j: usize) -> (&[usize], &[f64]) {
        let range = self.col_ptr[j]..self.col_ptr[j + 1];
        (&self.row_idx[range.clone()], &self.values[range])
    }
}

/// No node: a root's parent's absence, or no child.
const NONE: usize = usize::MAX;

/// The column elimination tree of `a`'s columns in `order`, the tree of
/// `(A Q)ᵀ (A Q)`, by Liu's algorithm as SuperLU's `sp_coletree` finds it:
/// each position's parent, or `n` for a root.
fn column_tree(a: &Full, order: &[usize]) -> Result<Vec<usize>, Failed> {
    let n = order.len();
    // Each row's first column in the order.
    let mut first = filled(n, n)?;
    for (k, &column) in order.iter().enumerate() {
        for &row in a.column(column).0 {
            first[row] = first[row].min(k);
        }
    }
    let mut parent = filled(n, n)?;
    // A forest of sets, each by its representative, and each set's root.
    let mut set = filled(n, 0usize)?;
    let mut root = filled(n, 0usize)?;
    fn find(set: &mut [usize], mut node: usize) -> usize {
        while set[node] != node {
            set[node] = set[set[node]];
            node = set[node];
        }
        node
    }
    for (k, &column) in order.iter().enumerate() {
        set[k] = k;
        let mut current = k;
        root[current] = k;
        for &row in a.column(column).0 {
            let at = first[row];
            if at >= k {
                continue;
            }
            let other = find(&mut set, at);
            let top = root[other];
            if top != k {
                parent[top] = k;
                set[other] = current;
                current = find(&mut set, current);
                root[current] = k;
            }
        }
    }
    Ok(parent)
}

/// The postorder of the forest `parent`, each node's children in their
/// order, as SuperLU's `TreePostorder` numbers it: each node's number.
fn postorder(parent: &[usize]) -> Result<Vec<usize>, Failed> {
    let n = parent.len();
    let mut first_kid = filled(n + 1, NONE)?;
    let mut next_kid = filled(n, NONE)?;
    for v in (0..n).rev() {
        let dad = parent[v];
        next_kid[v] = first_kid[dad];
        first_kid[dad] = v;
    }
    let mut number = filled(n, 0usize)?;
    let mut count = 0;
    // A depth-first walk from the virtual root `n`, on a stack of its own:
    // each node and the next of its children to walk.
    let mut stack: Vec<(usize, usize)> = Vec::new();
    reserve(&mut stack, n + 1)?;
    stack.push((n, first_kid[n]));
    while let Some(&mut (node, ref mut kid)) = stack.last_mut() {
        if *kid != NONE {
            let child = *kid;
            *kid = next_kid[child];
            stack.push((child, first_kid[child]));
        } else {
            stack.pop();
            if node != n {
                number[node] = count;
                count += 1;
            }
        }
    }
    Ok(number)
}

/// COLAMD's order of `order`, postordered by its column elimination tree,
/// as SuperLU's `sp_preorder` permutes it.
pub(crate) fn postordered(a: &Full, order: Vec<usize>) -> Result<Vec<usize>, Failed> {
    let number = postorder(&column_tree(a, &order)?)?;
    let mut found = filled(order.len(), 0usize)?;
    for (k, &column) in order.iter().enumerate() {
        found[number[k]] = column;
    }
    Ok(found)
}
