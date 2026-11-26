//! Sign-off's sparse solve: a grounded Laplacian, the conductance matrix of
//! a resistor network with the nodes held at 0 V left out, factored and
//! solved by a crate from crates.io, faer, which only this crate names
//! (decisions/verification.md, "Resistances between terminals come from a
//! sparse factorization of the net's network."; the crate was chosen by
//! trial, proposals/layout_in_rust.md, step 16a).
//!
//! The matrix is symmetric positive definite, so it is factored as
//! `L Lᵀ`, by Cholesky, its rows and columns ordered by approximate
//! minimum degree, which keeps the factor sparse. The factorization is
//! faer's simplicial one, on one thread: its supernodal one multiplies
//! dense blocks with kernels that faer chooses by the processor's
//! instruction sets as it runs, and its parallel one splits the work by
//! the threads, either of which may change a figure's last bits, where a
//! sign-off report is the same bytes on every machine and in every run.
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
//! A [`Factored`] solves for any number of right-hand sides, columns of
//! injected currents given in one slice, column after column, giving each
//! node's potential; a right-hand side that isn't finite, or a solution
//! that overflows, is an error.

use faer::dyn_stack::{MemBuffer, MemStack, StackReq};
use faer::linalg::cholesky::llt::factor::LltRegularization;
use faer::sparse::linalg::SupernodalThreshold;
use faer::sparse::linalg::cholesky::{
    CholeskySymbolicParams, LltRef, SymbolicCholesky, SymmetricOrdering,
    factorize_symbolic_cholesky,
};
use faer::sparse::{SparseColMatRef, SymbolicSparseColMatRef};
use faer::{Conj, MatMut, Par, Side};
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
    /// The matrix isn't numerically positive definite.
    NotPositiveDefinite,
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
            Error::NotPositiveDefinite => write!(f, "not positive definite"),
            Error::NotFinite(why) => write!(f, "not finite: {why}"),
            Error::OutOfMemory => write!(f, "the factor doesn't fit in memory"),
        }
    }
}

impl std::error::Error for Error {}

/// A grounded Laplacian, factored.
pub struct Factored {
    n: usize,
    symbolic: SymbolicCholesky<usize>,
    values: Vec<f64>,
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
    // Each entry by its column in the lower triangle: its row, whether the
    // caller gave it above the diagonal, and its value.
    let mut columns: Vec<Vec<(usize, bool, f64)>> = vec![Vec::new(); n];
    for j in 0..n {
        for p in col_ptr[j]..col_ptr[j + 1] {
            let (i, value) = (row_idx[p], values[p]);
            if i != j && value == 0.0 {
                continue;
            }
            columns[i.min(j)].push((i.max(j), i < j, value));
        }
    }
    let mut lower = Lower {
        col_ptr: Vec::with_capacity(n + 1),
        row_idx: Vec::new(),
        values: Vec::new(),
    };
    lower.col_ptr.push(0);
    for (j, mut column) in columns.into_iter().enumerate() {
        // The lower triangle's entry first, where both give one.
        column.sort_by_key(|&(row, above, _)| (row, above));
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
    let mut named = vec![false; n];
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
    let mut parent: Vec<usize> = (0..n).collect();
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
    let mut reached = vec![false; n];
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
    /// empty one of any unknown among them, and
    /// [`Error::NotPositiveDefinite`] for a matrix that isn't positive
    /// definite otherwise.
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
        // SAFETY: `lower` writes compressed sparse columns from the checked
        // arrays, each row below `n` and rising strictly in its column,
        // which `new_unchecked` requires.
        let symbolic = unsafe {
            SymbolicSparseColMatRef::new_unchecked(
                n,
                n,
                &canonical.col_ptr,
                None,
                &canonical.row_idx,
            )
        };
        let matrix = SparseColMatRef::new(symbolic, &canonical.values);
        let factored = factorize_symbolic_cholesky(
            symbolic,
            Side::Lower,
            SymmetricOrdering::Amd,
            CholeskySymbolicParams {
                supernodal_flop_ratio_threshold: SupernodalThreshold::FORCE_SIMPLICIAL,
                ..Default::default()
            },
        )
        .map_err(|_| Error::OutOfMemory)?;
        let mut mem = MemBuffer::try_new(
            factored.factorize_numeric_llt_scratch::<f64>(Par::Seq, Default::default()),
        )
        .map_err(|_| Error::OutOfMemory)?;
        let mut values = vec![0.0; factored.len_val()];
        factored
            .factorize_numeric_llt::<f64>(
                &mut values,
                matrix,
                Side::Lower,
                LltRegularization::default(),
                Par::Seq,
                MemStack::new(&mut mem),
                Default::default(),
            )
            .map_err(|_| Error::NotPositiveDefinite)?;
        Ok(Factored {
            n,
            symbolic: factored,
            values,
        })
    }

    /// The matrix's size.
    pub fn n(&self) -> usize {
        self.n
    }

    /// Solves the system for each of `columns` right-hand sides, which
    /// `rhs` holds column after column, `n` values each, in place: the
    /// potentials of the nodes for the currents injected at them. Raises
    /// [`Error::Shape`] for a slice of another length, and
    /// [`Error::NotFinite`] for a right-hand side that isn't finite or a
    /// solution that overflows.
    pub fn solve(&self, rhs: &mut [f64], columns: usize) -> Result<(), Error> {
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
                at / self.n.max(1),
                at % self.n.max(1),
                rhs[at]
            )));
        }
        if rhs.is_empty() {
            return Ok(());
        }
        let mut mem = MemBuffer::try_new(StackReq::any_of(&[self
            .symbolic
            .solve_in_place_scratch::<f64>(columns, Par::Seq)]))
        .map_err(|_| Error::OutOfMemory)?;
        LltRef::new(&self.symbolic, &self.values).solve_in_place_with_conj(
            Conj::No,
            MatMut::from_column_major_slice_mut(rhs, self.n, columns),
            Par::Seq,
            MemStack::new(&mut mem),
        );
        if let Some(at) = rhs.iter().position(|value| !value.is_finite()) {
            return Err(Error::NotFinite(format!(
                "solution {}'s value {} overflowed to {}",
                at / self.n,
                at % self.n,
                rhs[at]
            )));
        }
        Ok(())
    }

    /// Solves the system for one right-hand side, `rhs`, in place.
    pub fn solve_one(&self, rhs: &mut [f64]) -> Result<(), Error> {
        self.solve(rhs, 1)
    }
}
