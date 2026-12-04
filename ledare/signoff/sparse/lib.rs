// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Sign-off's sparse solve: a grounded Laplacian, the conductance matrix of
//! a resistor network with the nodes held at 0 V left out, factored and
//! solved by a crate from crates.io, faer, which only this crate names
//! (decisions/signoff.md, "Resistances between terminals come from a
//! sparse factorization of the net's network."; the crate was chosen by
//! trial, proposals/done/layout_in_rust.md, step 16a).
//!
//! The matrix is factored as `P A Q = L U` by faer's simplicial LU, on one
//! thread, whose arithmetic is scalar, its rows pivoted by the largest
//! magnitude of each column, the first of equals, as SuperLU's partial
//! pivoting pivots but for SuperLU's preference of the diagonal on a tie,
//! which faer's offers no way to ask for. Its columns are in the order that
//! SciPy's SuperLU gives them by default: COLAMD's, its rows and columns
//! counted dense past SuperLU's cutoff, max(16, 10 √n), postordered by the
//! column elimination tree as SuperLU's `sp_preorder` does (`lu.rs`). So a
//! figure is as accurate as the Python's, within 4.8e-11 of SciPy's on the
//! largest electromigration system recorded, though rarely the same bits:
//! SuperLU's supernodes order the arithmetic otherwise. A Cholesky factor
//! `L Lᵀ`, which a symmetric positive definite matrix allows, was rejected:
//! its square roots lose the digits of a ground many decades below a
//! node's neighbours that SuperLU's division keeps (1e6 ohms to the ground
//! and 0.001001 on: SciPy 1.5e-9 from the exact figure, the Cholesky factor
//! 2.3e-7), and rounding leaves it no positive pivot of networks that
//! SuperLU solves (decisions/signoff.md). faer's supernodal LU
//! multiplies dense blocks with kernels that faer chooses by the
//! processor's instruction sets as it runs, and a parallel one splits the
//! work by the threads, either of which may change a figure's last bits,
//! where a sign-off report is the same bytes on every machine and in every
//! run.
//!
//! A structurally grounded network of positive, finite conductances is
//! nonsingular, so a pivot of exactly zero, or one whose reciprocal, which
//! faer multiplies by, overflows, is rounding's, or the scale's: where the
//! matrix is such a network's, a grounded Laplacian (`laplacian`), it is
//! then factored again equilibrated, `D^-1/2 A D^-1/2` of D its diagonal,
//! and its solutions scaled back. Any other matrix, and one whose second
//! attempt fails too, is refused: as singular where a pivot is exactly zero
//! ([`Error::Singular`]), as SuperLU refused one, as not finite where a
//! pivot isn't, and as out of memory where an array of the factor doesn't
//! fit ([`Error::OutOfMemory`]), each apart. Equilibrating first was
//! rejected: it left 1,715 of 4,318 ill-conditioned networks beyond the
//! tolerance, where the matrix as it is leaves 146.
//!
//! What is factored, and in what order, depends on the matrix alone, not on
//! how a caller stores it: the entries may be given whole, or as either
//! triangle, with stored zeros or without, and [`Factored::new`] factors
//! the lower triangle of the matrix's nonzeros in sorted columns (the
//! canonical form), whose pattern is what the ordering reads. Where both
//! triangles give an entry, `lower` at `(i, j)` and `upper` at `(j, i)`,
//! both nonzero, they must satisfy `|lower - upper| <= 8 * f64::EPSILON *
//! max(|lower|, |upper|)`, as a caller's sums of a node's parallel
//! conductances in another order leave them (at most 1.7 epsilons apart on
//! every block's systems, step 16a's trial), and the lower one is kept;
//! outside that bound the matrix is refused as not symmetric
//! ([`Error::Shape`]). A mirror that is missing, or stored as zero, is
//! absent, and the entry that the other triangle gives is kept. So whenever
//! an input is accepted, its solution's bits are those of the lower
//! triangle that it keeps, given alone, whatever the threads, the machine
//! or the form, as this crate's tests hold (`the_bits_are_pinned`,
//! `the_form_moves_no_bit`).
//!
//! Every piece of the network must reach ground, which the caller states:
//! [`Factored::new`] takes the unknowns that its assembly joined to a node
//! held at 0 V (`grounded`), and refuses a connected component of the
//! matrix's off-diagonal pattern that holds none of them
//! ([`Error::Ungrounded`]). That is structural, never read from the values,
//! as no margin on the rounding of a row's sums tells a ground from parallel
//! conductances summed in another order: such a piece is singular, which
//! rounding may leave a pivot of and a solution of no meaning, where SciPy's
//! LU meets an exact zero pivot and raises.
//!
//! A matrix that isn't positive definite, as of a negative conductance, is
//! factored all the same where its pivots allow.
//!
//! A [`Factored`] solves for any number of right-hand sides, columns of
//! injected currents given in one slice, column after column, giving each
//! node's potential; a right-hand side that isn't finite, or a solution
//! that overflows, is an error.

use faer::dyn_stack::{MemBuffer, MemStack, StackReq};
use faer::perm::PermRef;
use faer::sparse::linalg::LuError;
use faer::sparse::linalg::colamd;
use faer::sparse::linalg::lu::simplicial::{
    SimplicialLu, factorize_simplicial_numeric_lu, factorize_simplicial_numeric_lu_scratch,
    solve_in_place_scratch,
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par};

mod lu;

use lu::{Failed, Full};
use std::fmt;

#[cfg(test)]
mod tests;

/// Why a matrix can't be factored, or a system solved.
#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The arrays aren't a square symmetric matrix in compressed sparse
    /// columns, or the right-hand sides aren't its columns: the reason.
    Shape(String),
    /// A piece of the network reaches no node held at 0 V: the piece by a
    /// node of it, as its row and column.
    Ungrounded(usize),
    /// The LU meets a pivot of exactly zero, as SuperLU refused it.
    Singular,
    /// A right-hand side isn't finite, or a solution overflowed: the
    /// reason.
    NotFinite(String),
    /// The factor wouldn't fit in memory.
    OutOfMemory,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Shape(why) => write!(f, "not a square symmetric sparse matrix: {why}"),
            Error::Ungrounded(node) => write!(
                f,
                "the piece of the network that holds node {node} reaches no node held at 0 V"
            ),
            Error::Singular => write!(f, "singular"),
            Error::NotFinite(why) => write!(f, "not finite: {why}"),
            Error::OutOfMemory => write!(f, "the factor doesn't fit in memory"),
        }
    }
}

impl std::error::Error for Error {}

/// Reusable scratch memory for solving right-hand sides against a [`Factored`]
/// matrix without reallocating per call.
pub struct Workspace {
    n: usize,
    columns: usize,
    mem: MemBuffer,
}

/// A grounded Laplacian, factored: its LU, and, where the matrix was
/// equilibrated, the scale `D^-1/2` of each unknown.
pub struct Factored {
    n: usize,
    lu: SimplicialLu<usize, f64>,
    rows: (Vec<usize>, Vec<usize>),
    columns: (Vec<usize>, Vec<usize>),
    scale: Option<Vec<f64>>,
}

/// A matrix's lower triangle of its nonzeros, the diagonal with it, in
/// compressed sparse columns with rows rising strictly in each.
struct Lower {
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
}

fn shape<T>(why: String) -> Result<T, Error> {
    Err(Error::Shape(why))
}

/// Holds `col_ptr`, `row_idx` and `values` to be an `n` by `n` matrix in
/// compressed sparse columns: `n + 1` column pointers from 0, never
/// falling, to the number of entries, each checked before any is read as a
/// bound; each row below `n`, rising strictly in its column; each value
/// finite.
fn check(n: usize, col_ptr: &[usize], row_idx: &[usize], values: &[f64]) -> Result<(), Error> {
    let Some(pointers) = n.checked_add(1) else {
        return shape(format!("{n} columns, too many to point to"));
    };
    if col_ptr.len() != pointers {
        return shape(format!("{} column pointers for {n} columns", col_ptr.len()));
    }
    if row_idx.len() != values.len() {
        return shape(format!(
            "{} rows and {} values",
            row_idx.len(),
            values.len()
        ));
    }
    if col_ptr[0] != 0 {
        return shape(format!("the first column pointer is {}, not 0", col_ptr[0]));
    }
    for j in 0..n {
        if col_ptr[j + 1] < col_ptr[j] {
            return shape(format!("column {j}'s pointer falls"));
        }
        if col_ptr[j + 1] > row_idx.len() {
            return shape(format!(
                "column {j} ends at {}, past the {} rows",
                col_ptr[j + 1],
                row_idx.len()
            ));
        }
    }
    if col_ptr[n] != row_idx.len() {
        return shape(format!(
            "the column pointers end at {}, for {} rows",
            col_ptr[n],
            row_idx.len()
        ));
    }
    for j in 0..n {
        let rows = &row_idx[col_ptr[j]..col_ptr[j + 1]];
        if let Some(&row) = rows.iter().find(|&&row| row >= n) {
            return shape(format!("row {row} in column {j}, of {n} rows"));
        }
        if rows.windows(2).any(|pair| pair[0] >= pair[1]) {
            return shape(format!("column {j}'s rows don't rise strictly"));
        }
    }
    if let Some(at) = values.iter().position(|value| !value.is_finite()) {
        return shape(format!("value {at} is {}", values[at]));
    }
    Ok(())
}

/// How far an entry and its mirror across the diagonal, both nonzero, may
/// differ, in epsilons of the larger magnitude: `|lower - upper| <=
/// MIRROR_EPSILONS * f64::EPSILON * max(|lower|, |upper|)`. A caller that
/// sums a node's parallel conductances into each triangle in its own order,
/// as SciPy's sum of duplicates does, leaves them at most 1.7 epsilons
/// apart on every block's systems (step 16a's trial).
const MIRROR_EPSILONS: f64 = 8.0;

/// The canonical form of the symmetric matrix that the checked arrays
/// hold: each nonzero entry `(i, j)` as `(max, min)`, the lower triangle;
/// an entry given nonzero in both triangles once, as the lower triangle
/// gives it, the two within `MIRROR_EPSILONS` of each other; off-diagonal
/// zeros dropped, so that the pattern that the ordering reads is the
/// matrix's alone, and a mirror stored as zero is absent.
fn lower(n: usize, col_ptr: &[usize], row_idx: &[usize], values: &[f64]) -> Result<Lower, Error> {
    // Each entry by its column in the lower triangle, its row, whether the
    // caller gave it above the diagonal, and its value: counted, then placed
    // in arrays reserved fallibly.
    let kept = |i: usize, j: usize, value: f64| i == j || value != 0.0;
    let mut starts = lu::filled(n + 1, 0usize)?;
    for j in 0..n {
        for p in col_ptr[j]..col_ptr[j + 1] {
            let i = row_idx[p];
            if kept(i, j, values[p]) {
                starts[i.min(j) + 1] += 1;
            }
        }
    }
    for j in 0..n {
        starts[j + 1] += starts[j];
    }
    let mut next = lu::copied(&starts)?;
    let mut entries = lu::filled(starts[n], (0usize, false, 0.0f64))?;
    for j in 0..n {
        for p in col_ptr[j]..col_ptr[j + 1] {
            let (i, value) = (row_idx[p], values[p]);
            if kept(i, j, value) {
                let column = i.min(j);
                entries[next[column]] = (i.max(j), i < j, value);
                next[column] += 1;
            }
        }
    }
    let mut lower = Lower {
        col_ptr: Vec::new(),
        row_idx: Vec::new(),
        values: Vec::new(),
    };
    lu::reserve(&mut lower.col_ptr, n + 1)?;
    lu::reserve(&mut lower.row_idx, starts[n])?;
    lu::reserve(&mut lower.values, starts[n])?;
    lower.col_ptr.push(0);
    for j in 0..n {
        let column = &mut entries[starts[j]..starts[j + 1]];
        // The lower triangle's entry first, where both give one; each key
        // once per triangle, as `check` holds each column's rows rising.
        column.sort_unstable_by_key(|&(row, above, _)| (row, above));
        for (k, &(row, _, value)) in column.iter().enumerate() {
            if k > 0 && column[k - 1].0 == row {
                let kept = column[k - 1].2;
                let bound = MIRROR_EPSILONS * f64::EPSILON * kept.abs().max(value.abs());
                if (kept - value).abs() > bound {
                    return shape(format!(
                        "({row}, {j}) is {kept} and ({j}, {row}) is {value}: not symmetric"
                    ));
                }
                continue;
            }
            lower.row_idx.push(row);
            lower.values.push(value);
        }
        lower.col_ptr.push(lower.row_idx.len());
    }
    Ok(lower)
}

/// Refuses `grounded`, the unknowns that the caller joined to a node held
/// at 0 V, where it names one twice or one at or past `n`, and a connected
/// component of `m`'s off-diagonal pattern that holds none of them, naming
/// the component's lowest node, as an empty `grounded` does of a matrix
/// that has any unknown.
fn reaches_ground(n: usize, m: &Lower, grounded: &[usize]) -> Result<(), Error> {
    let mut named = lu::filled(n, false)?;
    for &node in grounded {
        if node >= n {
            return shape(format!("grounded node {node}, of {n} unknowns"));
        }
        if named[node] {
            return shape(format!("grounded node {node} named twice"));
        }
        named[node] = true;
    }
    // Union-find over the off-diagonal pattern, by the lower root.
    let mut parent = lu::filled(n, 0usize)?;
    for (node, up) in parent.iter_mut().enumerate() {
        *up = node;
    }
    fn root(parent: &mut [usize], mut node: usize) -> usize {
        while parent[node] != node {
            parent[node] = parent[parent[node]];
            node = parent[node];
        }
        node
    }
    for j in 0..n {
        for p in m.col_ptr[j]..m.col_ptr[j + 1] {
            let i = m.row_idx[p];
            if i != j {
                let (a, b) = (root(&mut parent, i), root(&mut parent, j));
                if a != b {
                    parent[a.max(b)] = a.min(b);
                }
            }
        }
    }
    let mut reached = lu::filled(n, false)?;
    for &node in grounded {
        let at = root(&mut parent, node);
        reached[at] = true;
    }
    for node in 0..n {
        let at = root(&mut parent, node);
        if !reached[at] {
            return Err(Error::Ungrounded(at));
        }
    }
    Ok(())
}

/// Both triangles of the symmetric matrix whose canonical lower triangle is
/// `m`, of `n` unknowns, each column's rows rising: the upper entries, of
/// the earlier columns, first, then the column's own lower ones.
fn full(n: usize, m: &Lower) -> Result<Full, Failed> {
    let mut counts = lu::filled(n + 1, 0usize)?;
    for j in 0..n {
        for p in m.col_ptr[j]..m.col_ptr[j + 1] {
            let i = m.row_idx[p];
            counts[j + 1] += 1;
            if i != j {
                counts[i + 1] += 1;
            }
        }
    }
    for j in 0..n {
        counts[j + 1] += counts[j];
    }
    let total = counts[n];
    let mut next = lu::copied(&counts)?;
    let mut row_idx = lu::filled(total, 0usize)?;
    let mut values = lu::filled(total, 0.0f64)?;
    for j in 0..n {
        for p in m.col_ptr[j]..m.col_ptr[j + 1] {
            let (i, value) = (m.row_idx[p], m.values[p]);
            // Column j's own, row i >= j, after the upper entries that the
            // earlier columns gave it.
            row_idx[next[j]] = i;
            values[next[j]] = value;
            next[j] += 1;
            if i != j {
                row_idx[next[i]] = j;
                values[next[i]] = value;
                next[i] += 1;
            }
        }
    }
    Ok(Full {
        col_ptr: counts,
        row_idx,
        values,
    })
}

/// COLAMD's order of `a`'s columns, its dense rows and columns those past
/// SuperLU's cutoff, max(16, 10 √n), postordered by the column elimination
/// tree as SuperLU's `sp_preorder` does.
fn ordered(n: usize, a: &Full) -> Result<Vec<usize>, Failed> {
    // SAFETY: `full` writes each column's rows below `n`, rising strictly:
    // the earlier columns' upper entries in their order, then its own.
    let symbolic =
        unsafe { SymbolicSparseColMatRef::new_unchecked(n, n, &a.col_ptr, None, &a.row_idx) };
    let mut forward = lu::filled(n, 0usize)?;
    let mut inverse = lu::filled(n, 0usize)?;
    let mut mem = MemBuffer::try_new(colamd::order_scratch::<usize>(n, n, a.row_idx.len()))
        .map_err(|_| Failed::OutOfMemory)?;
    // faer's COLAMD counts a row or column dense past max(16, control × n).
    let cutoff = ((10.0 * (n as f64).sqrt()).floor() + 0.5) / (n.max(1) as f64);
    colamd::order(
        &mut forward,
        &mut inverse,
        symbolic,
        colamd::Control {
            dense_row: cutoff,
            dense_col: cutoff,
            ..Default::default()
        },
        MemStack::new(&mut mem),
    )
    .map_err(|_| Failed::OutOfMemory)?;
    lu::postordered(a, forward)
}

/// A matrix's values equilibrated, and the scale of each unknown.
type Scaled = (Vec<f64>, Vec<f64>);

/// The values of `a` equilibrated, `D^-1/2 A D^-1/2` of D its diagonal, on
/// `a`'s own pattern, and the scale `D^-1/2`; None where a diagonal entry
/// isn't positive.
fn equilibrated(a: &Full) -> Result<Option<Scaled>, Failed> {
    let n = a.col_ptr.len() - 1;
    let mut scale = lu::filled(n, 0.0f64)?;
    for (j, scaled) in scale.iter_mut().enumerate() {
        let range = a.col_ptr[j]..a.col_ptr[j + 1];
        let diagonal = a.row_idx[range.clone()]
            .iter()
            .zip(&a.values[range])
            .find(|(row, _)| **row == j)
            .map_or(0.0, |(_, value)| *value);
        // Not positive, NaN among them.
        if diagonal.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return Ok(None);
        }
        *scaled = 1.0 / diagonal.sqrt();
    }
    let mut values = lu::filled(a.values.len(), 0.0f64)?;
    for j in 0..n {
        for p in a.col_ptr[j]..a.col_ptr[j + 1] {
            values[p] = scale[a.row_idx[p]] * a.values[p] * scale[j];
        }
    }
    Ok(Some((values, scale)))
}

/// A factor of faer's simplicial LU, and its rows' and its columns'
/// permutations, each forward and inverse.
type Lu = (
    SimplicialLu<usize, f64>,
    (Vec<usize>, Vec<usize>),
    (Vec<usize>, Vec<usize>),
);

/// faer's simplicial LU of `a`, its columns in `order`, its rows pivoted by
/// the largest magnitude: a failure where a pivot is exactly zero, where
/// one isn't finite or its reciprocal, which faer multiplies by, overflows,
/// or where its arrays don't fit in memory.
fn lu(a: &Full, values: &[f64], order: &[usize]) -> Result<Lu, Failed> {
    let n = order.len();
    // SAFETY: `full` writes each column's rows below `n`, rising strictly.
    let symbolic =
        unsafe { SymbolicSparseColMatRef::new_unchecked(n, n, &a.col_ptr, None, &a.row_idx) };
    let matrix = SparseColMatRef::new(symbolic, values);
    let mut inverse = lu::filled(n, 0usize)?;
    for (k, &column) in order.iter().enumerate() {
        inverse[column] = k;
    }
    let forward = lu::copied(order)?;
    let mut mem = MemBuffer::try_new(factorize_simplicial_numeric_lu_scratch::<usize, f64>(n, n))
        .map_err(|_| Failed::OutOfMemory)?;
    let mut lu = SimplicialLu::new();
    let mut row_forward = lu::filled(n, 0usize)?;
    let mut row_inverse = lu::filled(n, 0usize)?;
    factorize_simplicial_numeric_lu(
        &mut row_forward,
        &mut row_inverse,
        &mut lu,
        matrix,
        PermRef::new_checked(&forward, &inverse, n),
        MemStack::new(&mut mem),
    )
    .map_err(|error| match error {
        LuError::SymbolicSingular { index } => Failed::Zero(index),
        LuError::Generic(_) => Failed::OutOfMemory,
    })?;
    // Each column's pivot, U's diagonal: faer takes a zero as any other.
    let u = lu.u_factor_unsorted();
    for j in 0..n {
        let pivot = u
            .row_idx_of_col_raw(j)
            .iter()
            .zip(u.val_of_col(j))
            .find(|(row, _)| **row == j)
            .map_or(0.0, |(_, value)| *value);
        if pivot == 0.0 {
            return Err(Failed::Zero(j));
        }
        if !pivot.is_finite() || !(1.0 / pivot).is_finite() {
            return Err(Failed::NotFinite(j));
        }
    }
    Ok((lu, (row_forward, row_inverse), (forward, inverse)))
}

/// Whether the symmetric matrix whose canonical lower triangle is `m` is a
/// grounded Laplacian of positive conductances: each off-diagonal entry
/// negative, and each diagonal one positive and at least the sum of its
/// row's off-diagonal magnitudes, but for the rounding of the sums of a
/// node's conductances, an epsilon a term. Such a matrix is nonsingular
/// where every piece reaches ground, as `reaches_ground` holds.
fn laplacian(n: usize, m: &Lower) -> Result<bool, Failed> {
    let mut sums = lu::filled(n, 0.0f64)?;
    let mut terms = lu::filled(n, 1usize)?;
    let mut diagonal = lu::filled(n, 0.0f64)?;
    for (j, own) in diagonal.iter_mut().enumerate() {
        for p in m.col_ptr[j]..m.col_ptr[j + 1] {
            let (i, value) = (m.row_idx[p], m.values[p]);
            if i == j {
                *own = value;
            } else if value < 0.0 {
                for k in [i, j] {
                    sums[k] += -value;
                    terms[k] += 1;
                }
            } else {
                return Ok(false);
            }
        }
    }
    Ok((0..n).all(|k| {
        diagonal[k] > 0.0 && diagonal[k] >= sums[k] * (1.0 - terms[k] as f64 * f64::EPSILON)
    }))
}

/// The LU of the symmetric matrix whose canonical lower triangle is `m`, of
/// `n` unknowns, as the crate's documentation says: the matrix as it is,
/// and, where its LU meets a pivot of exactly zero or one that isn't
/// finite and the matrix is a grounded Laplacian of positive conductances,
/// which can't be singular, the matrix equilibrated. Refused as the last
/// attempt failed.
fn factored(n: usize, m: &Lower) -> Result<Factored, Error> {
    let a = full(n, m)?;
    let order = ordered(n, &a)?;
    let mut last = Failed::Zero(0);
    for equilibrate in [false, true] {
        let attempt = if equilibrate {
            if !laplacian(n, m)? {
                break;
            }
            match equilibrated(&a)? {
                Some((values, scale)) => lu(&a, &values, &order).map(|f| (f, Some(scale))),
                None => continue,
            }
        } else {
            lu(&a, &a.values, &order).map(|f| (f, None))
        };
        match attempt {
            Ok(((lu, rows, columns), scale)) => {
                return Ok(Factored {
                    n,
                    lu,
                    rows,
                    columns,
                    scale,
                });
            }
            Err(Failed::OutOfMemory) => return Err(Error::OutOfMemory),
            Err(failed) => last = failed,
        }
    }
    Err(last.into())
}

impl Factored {
    /// Factors the `n` by `n` grounded Laplacian whose compressed sparse
    /// columns are `col_ptr`, `row_idx` and `values`: the whole matrix, or
    /// either triangle of it, with the diagonal, its form changing no bit
    /// of a solution (the crate's documentation). `grounded` names, once
    /// each, the unknowns that the caller's assembly joined by a conductance
    /// to a node held at 0 V, which it knows from the network, never from
    /// the values: every connected piece of the network must hold one.
    /// Raises [`Error::Shape`] for arrays that are no such matrix or a
    /// `grounded` that names a node twice or out of range,
    /// [`Error::Ungrounded`] for a piece that holds none of `grounded`, an
    /// empty one of any unknown among them, and [`Error::Singular`] for a
    /// matrix whose LU meets a pivot of exactly zero (the crate's
    /// documentation).
    pub fn new(
        n: usize,
        col_ptr: &[usize],
        row_idx: &[usize],
        values: &[f64],
        grounded: &[usize],
    ) -> Result<Factored, Error> {
        check(n, col_ptr, row_idx, values)?;
        let canonical = lower(n, col_ptr, row_idx, values)?;
        reaches_ground(n, &canonical, grounded)?;
        factored(n, &canonical)
    }

    /// The matrix's size.
    pub fn n(&self) -> usize {
        self.n
    }

    /// Allocates reusable scratch memory for solving `columns` right-hand
    /// sides at a time against this factorization.
    pub fn workspace(&self, columns: usize) -> Result<Workspace, Error> {
        let req = if self.n == 0 || columns == 0 {
            StackReq::EMPTY
        } else {
            // Validate padded matrix dimensions before calling into faer,
            // whose `solve_in_place_scratch` panics on `checked_mul` overflow
            // or sizes past `isize::MAX`.
            let padded = self
                .n
                .checked_next_multiple_of(64)
                .ok_or(Error::OutOfMemory)?;
            let elems = padded.checked_mul(columns).ok_or(Error::OutOfMemory)?;
            let bytes = elems
                .checked_mul(std::mem::size_of::<f64>())
                .ok_or(Error::OutOfMemory)?;
            if bytes > (isize::MAX as usize) / 4 {
                return Err(Error::OutOfMemory);
            }
            StackReq::any_of(&[solve_in_place_scratch::<usize, f64>(
                self.n,
                columns,
                Par::Seq,
            )])
        };
        let mem = MemBuffer::try_new(req).map_err(|_| Error::OutOfMemory)?;
        Ok(Workspace {
            n: self.n,
            columns,
            mem,
        })
    }

    fn check_rhs(&self, rhs: &[f64], columns: usize, column_offset: usize) -> Result<(), Error> {
        if self.n.checked_mul(columns) != Some(rhs.len()) {
            return shape(format!(
                "{} values for {columns} right-hand sides of {} unknowns",
                rhs.len(),
                self.n
            ));
        }
        if let Some(at) = rhs.iter().position(|value| !value.is_finite()) {
            return Err(Error::NotFinite(format!(
                "right-hand side {}'s value {} is {}",
                column_offset + at / self.n.max(1),
                at % self.n.max(1),
                rhs[at]
            )));
        }
        Ok(())
    }

    fn solve_checked(
        &self,
        rhs: &mut [f64],
        columns: usize,
        column_offset: usize,
        mem: &mut MemBuffer,
    ) -> Result<(), Error> {
        if let Some(scale) = &self.scale {
            // D^-1/2 A D^-1/2 y = D^-1/2 b, then x = D^-1/2 y.
            for (k, b) in rhs.iter_mut().enumerate() {
                *b *= scale[k % self.n];
            }
        }
        self.lu.solve_in_place_with_conj(
            PermRef::new_checked(&self.rows.0, &self.rows.1, self.n),
            PermRef::new_checked(&self.columns.0, &self.columns.1, self.n),
            Conj::No,
            MatMut::from_column_major_slice_mut(rhs, self.n, columns),
            Par::Seq,
            MemStack::new(mem),
        );
        if let Some(scale) = &self.scale {
            for (k, x) in rhs.iter_mut().enumerate() {
                *x *= scale[k % self.n];
            }
        }
        if let Some(at) = rhs.iter().position(|value| !value.is_finite()) {
            return Err(Error::NotFinite(format!(
                "solution {}'s value {} overflowed to {}",
                column_offset + at / self.n,
                at % self.n,
                rhs[at]
            )));
        }
        Ok(())
    }

    /// Solves the system for each of `columns` right-hand sides, which
    /// `rhs` holds column after column, `n` values each, in place: the
    /// potentials of the nodes for the currents injected at them. Raises
    /// [`Error::Shape`] for a slice of another length, and
    /// [`Error::NotFinite`] for a right-hand side that isn't finite or a
    /// solution that overflows.
    pub fn solve(&self, rhs: &mut [f64], columns: usize) -> Result<(), Error> {
        self.check_rhs(rhs, columns, 0)?;
        if rhs.is_empty() {
            return Ok(());
        }
        let mut workspace = self.workspace(columns)?;
        self.solve_checked(rhs, columns, 0, &mut workspace.mem)
    }

    /// Solves the system for `columns` right-hand sides in place using a
    /// reusable [`Workspace`] sized for `(self.n(), at least columns)`, tagging
    /// any [`Error::NotFinite`] diagnostic with logical column index
    /// `column_offset + col`.
    pub fn solve_columns_with(
        &self,
        rhs: &mut [f64],
        columns: usize,
        column_offset: usize,
        workspace: &mut Workspace,
    ) -> Result<(), Error> {
        if column_offset.checked_add(columns).is_none() {
            return shape(format!(
                "column offset {column_offset} plus {columns} columns overflows"
            ));
        }
        if workspace.n != self.n || columns > workspace.columns {
            return shape(format!(
                "workspace for {} unknowns and {} columns, expected {} and at least {columns}",
                workspace.n, workspace.columns, self.n
            ));
        }
        self.check_rhs(rhs, columns, column_offset)?;
        if rhs.is_empty() {
            return Ok(());
        }
        let req = solve_in_place_scratch::<usize, f64>(self.n, columns, Par::Seq);
        if !MemStack::new(&mut workspace.mem).can_hold(req) {
            return shape(format!(
                "workspace scratch too small for {} unknowns and {columns} columns",
                self.n
            ));
        }
        self.solve_checked(rhs, columns, column_offset, &mut workspace.mem)
    }

    /// Solves the system for `columns` right-hand sides in place using a
    /// reusable [`Workspace`] sized for `(self.n(), columns)`.
    pub fn solve_with(
        &self,
        rhs: &mut [f64],
        columns: usize,
        workspace: &mut Workspace,
    ) -> Result<(), Error> {
        self.check_rhs(rhs, columns, 0)?;
        if workspace.n != self.n || workspace.columns != columns {
            return shape(format!(
                "workspace for {} unknowns and {} columns, expected {} and {columns}",
                workspace.n, workspace.columns, self.n
            ));
        }
        if rhs.is_empty() {
            return Ok(());
        }
        self.solve_checked(rhs, columns, 0, &mut workspace.mem)
    }

    /// Solves the system for one right-hand side, `rhs`, in place.
    pub fn solve_one(&self, rhs: &mut [f64]) -> Result<(), Error> {
        self.solve(rhs, 1)
    }

    /// Solves the system for one right-hand side, `rhs`, in place using a
    /// reusable [`Workspace`] sized for `(self.n(), 1)`.
    pub fn solve_one_with(&self, rhs: &mut [f64], workspace: &mut Workspace) -> Result<(), Error> {
        self.solve_column_with(rhs, 0, workspace)
    }

    /// Solves the system for one right-hand side, `rhs`, in place using a
    /// reusable [`Workspace`] sized for `(self.n(), 1)`, tagging any
    /// [`Error::NotFinite`] diagnostic with logical column index `column`.
    pub fn solve_column_with(
        &self,
        rhs: &mut [f64],
        column: usize,
        workspace: &mut Workspace,
    ) -> Result<(), Error> {
        self.check_rhs(rhs, 1, column)?;
        if workspace.n != self.n || workspace.columns != 1 {
            return shape(format!(
                "workspace for {} unknowns and {} columns, expected {} and 1",
                workspace.n, workspace.columns, self.n
            ));
        }
        if rhs.is_empty() {
            return Ok(());
        }
        self.solve_checked(rhs, 1, column, &mut workspace.mem)
    }
}
