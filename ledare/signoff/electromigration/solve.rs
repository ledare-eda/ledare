// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A piece of a net's network with an exit's nodes at 0 V, its unknowns'
//! conductance matrix assembled and factored by sign-off's sparse crate
//! (`sparse`, 16a's LU, as SuperLU pivots), as solving.py's `factor` factored it
//! with SciPy's LU (proposals/done/layout_in_rust.md, step 16g): its figures
//! within the tolerance that the step's MR states (Decided 8), as a
//! factorization's rounding moves them.

pub use sparse::{Error, Factored, Workspace};

struct Assembled {
    size: usize,
    node_of: Vec<usize>,
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    ground: Vec<usize>,
}

/// Assembles the lower-triangle conductance matrix of `component`'s unknowns
/// in compressed sparse columns by aggregating unique off-diagonal pairs in a
/// flat fallibly-allocated hash table in exact input order, scattering
/// directly into CSC buffers, and sorting each column's unique rows in place.
fn assemble(
    nodes: usize,
    a: &[i64],
    b: &[i64],
    component: &[usize],
    grounded: &[usize],
    conductances: &[f64],
) -> Result<Option<Assembled>, Error> {
    Ok(
        assemble_with_table_capacity(nodes, a, b, component, grounded, conductances)?
            .map(|(assembled, _)| assembled),
    )
}

struct UnknownIndex {
    size: usize,
    within: Vec<bool>,
    index: Vec<usize>,
    node_of: Vec<usize>,
}

struct AccumulatedEdges {
    diag: Vec<f64>,
    has_diag: Vec<bool>,
    touching: Vec<bool>,
    off_table: EdgeTable,
}

fn build_unknown_index(
    nodes: usize,
    component: &[usize],
    grounded: &[usize],
) -> Result<Option<UnknownIndex>, Error> {
    let mut within = filled(nodes, false)?;
    for &node in component {
        if node >= nodes {
            return Err(Error::Shape(format!("node {node} of {nodes}")));
        }
        within[node] = true;
    }
    let mut unknown = filled(nodes, false)?;
    unknown.copy_from_slice(&within);
    for &node in grounded {
        if node >= nodes {
            return Err(Error::Shape(format!("node {node} of {nodes}")));
        }
        unknown[node] = false;
    }
    let size = unknown.iter().filter(|&&u| u).count();
    if size == 0 {
        return Ok(None);
    }
    let mut index = filled(nodes, usize::MAX)?;
    // Each row's node, the inverse of `index`.
    let mut node_of = Vec::new();
    node_of
        .try_reserve_exact(size)
        .map_err(|_| Error::OutOfMemory)?;
    for (node, &is_unknown) in unknown.iter().enumerate() {
        if is_unknown {
            index[node] = node_of.len();
            node_of.push(node);
        }
    }
    drop(unknown);
    Ok(Some(UnknownIndex {
        size,
        within,
        index,
        node_of,
    }))
}

/// Single pass over input edges: validate endpoints and NaNs in order,
/// accumulate diagonals and ground touches, and aggregate parallel
/// off-diagonal edges in input order into a flat hash table sized by unique
/// pairs rather than edge multiplicity.
fn accumulate_conductances(
    nodes: usize,
    size: usize,
    a: &[i64],
    b: &[i64],
    conductances: &[f64],
    within: Vec<bool>,
    index: Vec<usize>,
) -> Result<AccumulatedEdges, Error> {
    let end = |node: i64| -> Result<usize, Error> {
        usize::try_from(node)
            .ok()
            .filter(|&n| n < nodes)
            .ok_or_else(|| Error::Shape(format!("node {node} of {nodes}")))
    };
    let mut diag = filled(size, 0.0f64)?;
    let mut has_diag = filled(size, false)?;
    let mut touching = filled(size, false)?;
    let mut off_table = EdgeTable::new();
    for e in 0..a.len() {
        let (from, to) = (end(a[e])?, end(b[e])?);
        // An edge from a node to itself adds its conductance to the
        // diagonal twice and takes it off twice, as SciPy's sum of the
        // entries did: nothing.
        if !within[from] || from == to {
            continue;
        }
        let g = conductances[e];
        if g.is_nan() {
            return Err(Error::NotFinite(format!(
                "edge {e}'s conductance, from node {from} to node {to}, is {g}"
            )));
        }
        let (i, j) = (index[from], index[to]);
        if i != usize::MAX {
            diag[i] += g;
            has_diag[i] = true;
        }
        if j != usize::MAX {
            diag[j] += g;
            has_diag[j] = true;
        }
        match (i != usize::MAX, j != usize::MAX) {
            (true, true) => {
                let (low, high) = (i.min(j), i.max(j));
                off_table.subtract(low, high, g)?;
            }
            // An unknown joined to a node held at 0 V, by an edge that
            // conducts: one of 0 S joins nothing.
            (true, false) => touching[i] |= g != 0.0,
            (false, true) => touching[j] |= g != 0.0,
            (false, false) => {}
        }
    }
    drop(within);
    drop(index);
    Ok(AccumulatedEdges {
        diag,
        has_diag,
        touching,
        off_table,
    })
}

struct ScatteredCsc {
    col_ptr: Vec<usize>,
    row_idx: Vec<usize>,
    values: Vec<f64>,
    table_capacity: usize,
}

/// Counts, scatters, and sorts the lower-triangle CSC matrix in place,
/// dropping intermediate buffers as soon as they are consumed.
fn scatter_csc(
    size: usize,
    diag: Vec<f64>,
    has_diag: Vec<bool>,
    off_table: EdgeTable,
) -> Result<ScatteredCsc, Error> {
    let table_capacity = off_table.capacity();
    let mut col_ptr = filled(size + 1, 0usize)?;
    for col in 0..size {
        if has_diag[col] {
            col_ptr[col + 1] += 1;
        }
    }
    for &(low, _, _) in &off_table.slots {
        if low != EdgeTable::EMPTY {
            col_ptr[low + 1] += 1;
        }
    }
    for col in 0..size {
        col_ptr[col + 1] += col_ptr[col];
    }
    let nnz = col_ptr[size];
    let mut next = Vec::new();
    next.try_reserve_exact(size)
        .map_err(|_| Error::OutOfMemory)?;
    next.extend_from_slice(&col_ptr[..size]);
    let mut row_idx = filled(nnz, 0usize)?;
    let mut values = filled(nnz, 0.0f64)?;
    for col in 0..size {
        if has_diag[col] {
            let at = next[col];
            row_idx[at] = col;
            values[at] = diag[col];
            next[col] = at + 1;
        }
    }
    drop(diag);
    for &(low, high, val) in &off_table.slots {
        if low != EdgeTable::EMPTY {
            let at = next[low];
            row_idx[at] = high;
            values[at] = val;
            next[low] = at + 1;
        }
    }
    drop(off_table);
    drop(next);
    // Every off-diagonal row in a column is now unique, so in-place sorting
    // requires zero scratch memory and uniquely orders each column.
    for col in 0..size {
        let mut start = col_ptr[col];
        let finish = col_ptr[col + 1];
        if has_diag[col] {
            start += 1;
        }
        sort_col_in_place(&mut row_idx[start..finish], &mut values[start..finish]);
    }
    drop(has_diag);
    Ok(ScatteredCsc {
        col_ptr,
        row_idx,
        values,
        table_capacity,
    })
}

fn collect_ground_indices(touching: &[bool]) -> Result<Vec<usize>, Error> {
    let ground_len = touching.iter().filter(|&&t| t).count();
    let mut ground = Vec::new();
    ground
        .try_reserve_exact(ground_len)
        .map_err(|_| Error::OutOfMemory)?;
    for (k, &t) in touching.iter().enumerate() {
        if t {
            ground.push(k);
        }
    }
    Ok(ground)
}

fn assemble_with_table_capacity(
    nodes: usize,
    a: &[i64],
    b: &[i64],
    component: &[usize],
    grounded: &[usize],
    conductances: &[f64],
) -> Result<Option<(Assembled, usize)>, Error> {
    if a.len() != b.len() || a.len() != conductances.len() {
        return Err(Error::Shape(format!(
            "{} edges from, {} to and {} conductances",
            a.len(),
            b.len(),
            conductances.len()
        )));
    }
    let Some(UnknownIndex {
        size,
        within,
        index,
        node_of,
    }) = build_unknown_index(nodes, component, grounded)?
    else {
        return Ok(None);
    };
    let AccumulatedEdges {
        diag,
        has_diag,
        touching,
        off_table,
    } = accumulate_conductances(nodes, size, a, b, conductances, within, index)?;
    let ScatteredCsc {
        col_ptr,
        row_idx,
        values,
        table_capacity,
    } = scatter_csc(size, diag, has_diag, off_table)?;
    let ground = collect_ground_indices(&touching)?;
    Ok(Some((
        Assembled {
            size,
            node_of,
            col_ptr,
            row_idx,
            values,
            ground,
        },
        table_capacity,
    )))
}

/// The factored conductance matrix of the unknowns of the piece
/// `component` of a network of `nodes` nodes, whose edges run from `a` to
/// `b` at `conductances`, with the nodes of `grounded` held at 0 V: the
/// piece's other nodes, in the order of the network's, each a row; every
/// edge with an end in the piece, its conductance on the diagonal of each
/// unknown end and off it between two. None where no node is unknown.
/// Refuses, as `Error`s: a node outside the network and arrays of other
/// lengths (`Shape`); a NaN conductance of the piece's, naming its edge
/// (`NotFinite`); a piece that no edge of a conductance joins to a node at
/// 0 V, naming a node of it (`Ungrounded`, by the network's node, not the
/// matrix's row), as SciPy's LU met its singular matrix; and a network too
/// large to hold (`OutOfMemory`).
pub fn factor(
    nodes: usize,
    a: &[i64],
    b: &[i64],
    component: &[usize],
    grounded: &[usize],
    conductances: &[f64],
) -> Result<Option<Factored>, Error> {
    let Some(Assembled {
        size,
        node_of,
        col_ptr,
        row_idx,
        values,
        ground,
    }) = assemble(nodes, a, b, component, grounded, conductances)?
    else {
        return Ok(None);
    };
    Factored::new(size, &col_ptr, &row_idx, &values, &ground)
        .map(Some)
        .map_err(|error| match error {
            Error::Ungrounded(row) => Error::Ungrounded(node_of[row]),
            other => other,
        })
}

/// The Python's error of `error`, as solving.py's binding raised it: its
/// class's name and its words. A ValueError of arrays that aren't a
/// network's, a MemoryError of one too large to hold, and a RuntimeError of
/// a matrix that won't factor, in SciPy's words where a piece reaches no
/// node at 0 V, naming a node of it.
pub fn python(error: &Error) -> (&'static str, String) {
    match error {
        Error::Shape(_) => ("ValueError", error.to_string()),
        Error::OutOfMemory => ("MemoryError", error.to_string()),
        Error::Singular => ("RuntimeError", "Factor is exactly singular".to_string()),
        Error::Ungrounded(node) => (
            "RuntimeError",
            format!(
                "Factor is exactly singular: the piece of the network that holds node {node} \
                 reaches no node held at 0 V"
            ),
        ),
        _ => ("RuntimeError", error.to_string()),
    }
}

/// Flat fallibly-allocated open-addressing map from unique lower-triangle
/// `(low, high)` unknown pairs to their summed off-diagonal conductance
/// (`0.0 - g_0 - g_1 - ...`), preserving exact input-order summation while
/// sizing temporary storage by unique pairs rather than edge multiplicity.
struct EdgeTable {
    slots: Vec<(usize, usize, f64)>,
    len: usize,
}

impl EdgeTable {
    const EMPTY: usize = usize::MAX;

    fn new() -> Self {
        Self {
            slots: Vec::new(),
            len: 0,
        }
    }

    fn capacity(&self) -> usize {
        self.slots.len()
    }

    #[inline]
    fn hash(low: usize, high: usize) -> usize {
        let mut x = (low as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ (high as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 30;
        x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 27;
        x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
        x ^= x >> 31;
        x as usize
    }

    fn grow(&mut self) -> Result<(), Error> {
        let new_cap = if self.slots.is_empty() {
            8
        } else {
            self.slots.len().checked_mul(2).ok_or(Error::OutOfMemory)?
        };
        let mut new_slots = filled(new_cap, (Self::EMPTY, 0usize, 0.0f64))?;
        let mask = new_cap - 1;
        for &(low, high, val) in &self.slots {
            if low == Self::EMPTY {
                continue;
            }
            let mut idx = Self::hash(low, high) & mask;
            while new_slots[idx].0 != Self::EMPTY {
                idx = (idx + 1) & mask;
            }
            new_slots[idx] = (low, high, val);
        }
        self.slots = new_slots;
        Ok(())
    }

    fn subtract(&mut self, low: usize, high: usize, g: f64) -> Result<(), Error> {
        if self.slots.is_empty() {
            self.grow()?;
        }
        let mask = self.slots.len() - 1;
        let mut idx = Self::hash(low, high) & mask;
        loop {
            let slot = &mut self.slots[idx];
            if slot.0 == low && slot.1 == high {
                slot.2 -= g;
                return Ok(());
            }
            if slot.0 == Self::EMPTY {
                break;
            }
            idx = (idx + 1) & mask;
        }
        // Keep load factor strictly below 0.75 (guaranteeing EMPTY slots).
        if self.len + 1 >= self.slots.len() - self.slots.len() / 4 {
            self.grow()?;
            let new_mask = self.slots.len() - 1;
            idx = Self::hash(low, high) & new_mask;
            while self.slots[idx].0 != Self::EMPTY {
                idx = (idx + 1) & new_mask;
            }
        }
        self.slots[idx] = (low, high, 0.0 - g);
        self.len += 1;
        Ok(())
    }
}

/// Non-recursive in-place sort of unique `(row, value)` entries in a single
/// CSC column by ascending `row`, using zero scratch memory.
fn sort_col_in_place(rows: &mut [usize], vals: &mut [f64]) {
    let len = rows.len();
    if len <= 1 {
        return;
    }
    if len <= 16 {
        for i in 1..len {
            let r = rows[i];
            let v = vals[i];
            let mut j = i;
            while j > 0 && rows[j - 1] > r {
                rows[j] = rows[j - 1];
                vals[j] = vals[j - 1];
                j -= 1;
            }
            rows[j] = r;
            vals[j] = v;
        }
        return;
    }
    let sift_down = |rows: &mut [usize], vals: &mut [f64], mut root: usize, end: usize| {
        loop {
            let left = 2 * root + 1;
            if left >= end {
                break;
            }
            let right = left + 1;
            let largest = if right < end && rows[right] > rows[left] {
                right
            } else {
                left
            };
            if rows[largest] <= rows[root] {
                break;
            }
            rows.swap(root, largest);
            vals.swap(root, largest);
            root = largest;
        }
    };
    for start in (0..len / 2).rev() {
        sift_down(rows, vals, start, len);
    }
    for end in (1..len).rev() {
        rows.swap(0, end);
        vals.swap(0, end);
        sift_down(rows, vals, 0, end);
    }
}

/// `n` of `value`, or `OutOfMemory` where they don't fit, before anything
/// is allocated past what does.
fn filled<T: Clone>(n: usize, value: T) -> Result<Vec<T>, Error> {
    let mut found = Vec::new();
    found.try_reserve_exact(n).map_err(|_| Error::OutOfMemory)?;
    found.resize(n, value);
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A chain of three 1 S resistors from node 0, held at 0 V: an ampere
    /// into its far end raises it 3 V.
    #[test]
    fn a_chain_s_far_end() {
        let factored = factor(
            4,
            &[0, 1, 2],
            &[1, 2, 3],
            &[0, 1, 2, 3],
            &[0],
            &[1.0, 1.0, 1.0],
        )
        .expect("factored")
        .expect("unknowns");
        let mut rhs = vec![0.0, 0.0, 1.0];
        factored.solve_one(&mut rhs).expect("solved");
        for (found, expected) in rhs.iter().zip([1.0, 2.0, 3.0]) {
            assert!((found - expected).abs() < 1e-12, "{found}");
        }
    }

    /// Edges of another piece are left out; a piece of no unknown is None.
    #[test]
    fn another_piece_and_none_unknown() {
        let found = factor(4, &[0, 2], &[1, 3], &[2, 3], &[2, 3], &[1.0, 1.0]).expect("no error");
        assert!(found.is_none());
        let factored = factor(4, &[0, 2], &[1, 3], &[2, 3], &[2], &[1.0, 2.0])
            .expect("factored")
            .expect("one unknown");
        let mut rhs = vec![1.0];
        factored.solve_one(&mut rhs).expect("solved");
        assert!((rhs[0] - 0.5).abs() < 1e-12);
    }

    /// A piece that reaches no node at 0 V is refused, as SciPy's LU meets
    /// an exact zero pivot, in its words (`python`).
    #[test]
    fn an_ungrounded_piece() {
        let found = factor(3, &[0, 1], &[1, 2], &[0, 1, 2], &[], &[1.0, 1.0]);
        assert!(matches!(found, Err(Error::Ungrounded(_))));
        let (class, words) = python(&found.err().expect("refused"));
        assert_eq!(class, "RuntimeError");
        assert!(words.contains("reaches no node held at 0 V"), "{words}");
    }

    /// An edge of 0 S joins nothing to the node at 0 V: what it alone joins
    /// is refused, by a node of the network, the island's, not a row.
    #[test]
    fn an_edge_of_no_conductance_joins_nothing() {
        let found = factor(3, &[0, 1], &[1, 2], &[0, 1, 2], &[0], &[0.0, 0.5]);
        assert!(
            matches!(found, Err(Error::Ungrounded(1))),
            "{:?}",
            found.err()
        );
        let island = factor(4, &[0, 2], &[1, 3], &[0, 1, 2, 3], &[0], &[1.0, 1.0]);
        assert!(
            matches!(island, Err(Error::Ungrounded(2))),
            "{:?}",
            island.err()
        );
    }

    /// A NaN conductance of the piece's is refused, naming its edge.
    #[test]
    fn a_nan_conductance_is_refused() {
        let found = factor(2, &[0], &[1], &[0, 1], &[0], &[f64::NAN]);
        assert!(
            matches!(&found, Err(Error::NotFinite(words)) if words.starts_with("edge 0's")),
            "{:?}",
            found.err()
        );
    }

    /// An edge is the piece's by the node it runs from: one from outside
    /// the piece into it is left out, though it ends on one of its nodes.
    #[test]
    fn an_edge_is_the_piece_s_by_its_start() {
        let factored = factor(4, &[0, 3], &[1, 1], &[0, 1], &[0], &[1.0, 1.0])
            .expect("factored")
            .expect("one unknown");
        let mut rhs = vec![1.0];
        factored.solve_one(&mut rhs).expect("solved");
        assert_eq!(rhs, vec![1.0]);
    }

    /// A network too large to hold is refused before it is allocated.
    #[test]
    fn a_network_too_large_to_hold() {
        let found = factor(1 << 62, &[0], &[1], &[0, 1], &[0], &[1.0]);
        assert!(
            matches!(found, Err(Error::OutOfMemory)),
            "{:?}",
            found.err()
        );
    }

    /// A long chain's potentials are its exact ones, within 1e-7 of the
    /// largest.
    #[test]
    fn a_long_chain_is_exact() {
        let n = 100_000;
        let a: Vec<i64> = (0..n as i64 - 1).collect();
        let b: Vec<i64> = (1..n as i64).collect();
        let piece: Vec<usize> = (0..n).collect();
        let g: Vec<f64> = (0..n - 1).map(|k| 1.0 + (k % 7) as f64).collect();
        let factored = factor(n, &a, &b, &piece, &[0], &g)
            .expect("factored")
            .expect("unknowns");
        let mut rhs = vec![0.0; n - 1];
        rhs[n - 2] = 1.0;
        factored.solve_one(&mut rhs).expect("solved");
        let mut exact = 0.0;
        let largest: f64 = g.iter().map(|g| 1.0 / g).sum();
        for (k, found) in rhs.iter().enumerate() {
            exact += 1.0 / g[k];
            assert!(
                (found - exact).abs() <= 1e-7 * largest,
                "{k}: {found} {exact}"
            );
        }
    }

    /// An edge from a node to itself is nothing, as it was to SciPy; an
    /// edge to a node past the network's, or arrays of other lengths, are
    /// refused.
    #[test]
    fn a_loop_and_what_is_refused() {
        let factored = factor(2, &[0, 1], &[1, 1], &[0, 1], &[0], &[2.0, 5.0])
            .expect("factored")
            .expect("one unknown");
        let mut rhs = vec![1.0];
        factored.solve_one(&mut rhs).expect("solved");
        assert!((rhs[0] - 0.5).abs() < 1e-15);
        let past = factor(2, &[0], &[2], &[0, 1], &[0], &[1.0]);
        assert!(matches!(past, Err(Error::Shape(_))));
        let negative = factor(2, &[-1], &[1], &[0, 1], &[0], &[1.0]);
        assert!(matches!(negative, Err(Error::Shape(_))));
        let lengths = factor(2, &[0], &[1], &[0, 1], &[0], &[1.0, 1.0]);
        assert!(matches!(lengths, Err(Error::Shape(_))));
        let node = factor(2, &[0], &[1], &[0, 2], &[0], &[1.0]);
        assert!(matches!(node, Err(Error::Shape(_))));
        // A node outside a network of four, its words naming it, as
        // solving_test.py's pattern searched them.
        let outside = factor(4, &[0, 1, 2], &[1, 2, 3], &[0, 4], &[0], &[1.0; 3]);
        let (class, words) = python(&outside.err().expect("refused"));
        assert_eq!(class, "ValueError");
        assert!(words.contains("node 4 of 4"), "{words}");
    }

    /// A chain of 1, 2 and 4 S from node 0, held at 0 V: an ampere into its
    /// far end raises its nodes 1, 1.5 and 1.75 V; with an edge of 8 S from
    /// node 2 to itself, the same, bit for bit (solving_test.py's
    /// `test_misaligned_arrays_and_a_loop_solve_as_before`'s loop).
    #[test]
    fn a_chain_with_a_loop_solves_bit_for_bit_as_without() {
        let solved = |a: &[i64], b: &[i64], g: &[f64]| {
            let factored = factor(4, a, b, &[0, 1, 2, 3], &[0], g)
                .expect("factored")
                .expect("unknowns");
            let mut rhs = vec![0.0, 0.0, 1.0];
            factored.solve_one(&mut rhs).expect("solved");
            rhs
        };
        let plain = solved(&[0, 1, 2], &[1, 2, 3], &[1.0, 2.0, 4.0]);
        for (found, expected) in plain.iter().zip([1.0, 1.5, 1.75]) {
            assert!((found - expected).abs() <= 1e-7 * expected, "{found}");
        }
        let looped = solved(&[0, 1, 2, 2], &[1, 2, 3, 2], &[1.0, 2.0, 4.0, 8.0]);
        assert_eq!(
            looped.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            plain.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
    }

    /// A small deterministic generator, so the test needs no crate.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1);
            self.0 >> 33
        }
    }

    /// Random pieces, with parallel edges, edges into the ground in either
    /// direction and nodes of another piece, solve the system that the
    /// Python assembled: each unknown's current out, by Kirchhoff, is what
    /// entered it.
    #[test]
    fn random_pieces_obey_kirchhoff() {
        let mut random = Lcg(7);
        for _ in 0..200 {
            let nodes = 2 + (random.next() % 30) as usize;
            // Nodes of the piece: all but the last, another piece's.
            let piece: Vec<usize> = (0..nodes - 1).collect();
            let mut a = Vec::new();
            let mut b = Vec::new();
            let mut g = Vec::new();
            // A spanning chain, so the piece is connected, then more.
            for n in 1..nodes - 1 {
                a.push(n as i64 - 1);
                b.push(n as i64);
                g.push(1.0 + (random.next() % 1000) as f64);
            }
            for _ in 0..random.next() % 40 {
                let (x, y) = (
                    random.next() as usize % (nodes - 1),
                    random.next() as usize % (nodes - 1),
                );
                a.push(x as i64);
                b.push(y as i64);
                g.push(1e-3 + (random.next() % 1000) as f64 / 7.0);
            }
            // The other piece's edge, which is left out.
            a.push(nodes as i64 - 1);
            b.push(nodes as i64 - 1);
            g.push(3.0);
            let grounded = [random.next() as usize % (nodes - 1)];
            let factored = factor(nodes, &a, &b, &piece, &grounded, &g).expect("factored");
            let Some(factored) = factored else {
                assert_eq!(nodes, 2);
                continue;
            };
            let unknowns: Vec<usize> = piece
                .iter()
                .copied()
                .filter(|&n| n != grounded[0])
                .collect();
            assert_eq!(factored.n(), unknowns.len());
            let entering: Vec<f64> = (0..unknowns.len())
                .map(|_| (random.next() % 100) as f64 / 10.0)
                .collect();
            let mut potentials = entering.clone();
            factored.solve_one(&mut potentials).expect("solved");
            let mut volts = vec![0.0; nodes];
            for (k, &n) in unknowns.iter().enumerate() {
                volts[n] = potentials[k];
            }
            let mut out = vec![0.0; nodes];
            // The largest of the currents that a node's sum cancels, which
            // the rounding is relative to.
            let mut scale = 1.0f64;
            for e in 0..a.len() - 1 {
                let (x, y) = (a[e] as usize, b[e] as usize);
                let current = g[e] * (volts[x] - volts[y]);
                scale = scale.max(g[e] * (volts[x].abs() + volts[y].abs()));
                out[x] += current;
                out[y] -= current;
            }
            for (k, &n) in unknowns.iter().enumerate() {
                let found = (out[n] - entering[k]).abs();
                assert!(
                    found <= 1e-12 * scale,
                    "{} {} of {scale}",
                    out[n],
                    entering[k]
                );
            }
        }
    }

    /// A chain of a million edges, its matrix assembled in time linear in
    /// its edges, factors on a thread of a 128 KiB stack: nothing recurses.
    #[test]
    fn a_long_chain_on_a_small_stack() {
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(|| {
                let nodes = 1_000_001;
                let a: Vec<i64> = (0..nodes as i64 - 1).collect();
                let b: Vec<i64> = (1..nodes as i64).collect();
                let piece: Vec<usize> = (0..nodes).collect();
                let g = vec![1.0; nodes - 1];
                let factored = factor(nodes, &a, &b, &piece, &[0], &g)
                    .expect("factored")
                    .expect("unknowns");
                let mut rhs = vec![0.0; nodes - 1];
                rhs[nodes - 2] = 1.0;
                factored.solve_one(&mut rhs).expect("solved");
                // Within the chain's conditioning, its length squared times
                // a double's rounding: this test holds the stack, and
                // `a_long_chain_is_exact` the accuracy.
                let far = (nodes - 1) as f64;
                assert!(
                    (rhs[nodes - 2] - far).abs() <= 1e-5 * far,
                    "{}",
                    rhs[nodes - 2]
                );
            })
            .expect("spawned")
            .join()
            .expect("joined");
    }

    /// Reference `BTreeMap` CSC assembly for bit-for-bit equivalence checks.
    fn reference_assemble(
        nodes: usize,
        a: &[i64],
        b: &[i64],
        component: &[usize],
        grounded: &[usize],
        conductances: &[f64],
    ) -> Result<Option<Assembled>, Error> {
        use std::collections::BTreeMap;
        if a.len() != b.len() || a.len() != conductances.len() {
            return Err(Error::Shape(format!(
                "{} edges from, {} to and {} conductances",
                a.len(),
                b.len(),
                conductances.len()
            )));
        }
        let mut within = filled(nodes, false)?;
        for &node in component {
            if node >= nodes {
                return Err(Error::Shape(format!("node {node} of {nodes}")));
            }
            within[node] = true;
        }
        let mut unknown = within.clone();
        for &node in grounded {
            if node >= nodes {
                return Err(Error::Shape(format!("node {node} of {nodes}")));
            }
            unknown[node] = false;
        }
        let mut index = filled(nodes, usize::MAX)?;
        let mut node_of = Vec::new();
        for node in 0..nodes {
            if unknown[node] {
                index[node] = node_of.len();
                node_of.push(node);
            }
        }
        let size = node_of.len();
        if size == 0 {
            return Ok(None);
        }
        let end = |node: i64| -> Result<usize, Error> {
            usize::try_from(node)
                .ok()
                .filter(|&n| n < nodes)
                .ok_or_else(|| Error::Shape(format!("node {node} of {nodes}")))
        };
        let mut columns: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); size];
        let mut touching = vec![false; size];
        for e in 0..a.len() {
            let (from, to) = (end(a[e])?, end(b[e])?);
            if !within[from] || from == to {
                continue;
            }
            let g = conductances[e];
            if g.is_nan() {
                return Err(Error::NotFinite(format!(
                    "edge {e}'s conductance, from node {from} to node {to}, is {g}"
                )));
            }
            let (i, j) = (index[from], index[to]);
            let (i, j) = (
                (i != usize::MAX).then_some(i),
                (j != usize::MAX).then_some(j),
            );
            if let Some(i) = i {
                *columns[i].entry(i).or_insert(0.0) += g;
            }
            if let Some(j) = j {
                *columns[j].entry(j).or_insert(0.0) += g;
            }
            match (i, j) {
                (Some(i), Some(j)) => {
                    let (low, high) = (i.min(j), i.max(j));
                    *columns[low].entry(high).or_insert(0.0) -= g;
                }
                (Some(k), None) | (None, Some(k)) => touching[k] |= g != 0.0,
                (None, None) => {}
            }
        }
        let mut col_ptr = Vec::with_capacity(size + 1);
        let mut row_idx = Vec::new();
        let mut values = Vec::new();
        col_ptr.push(0);
        for column in columns {
            for (row, value) in column {
                row_idx.push(row);
                values.push(value);
            }
            col_ptr.push(row_idx.len());
        }
        let ground: Vec<usize> = (0..size).filter(|&k| touching[k]).collect();
        Ok(Some(Assembled {
            size,
            node_of,
            col_ptr,
            row_idx,
            values,
            ground,
        }))
    }

    /// Flat linear CSC assembly matches the `BTreeMap` assembly bit for bit
    /// across parallel edges with non-associative floats, self-loops, 0 S
    /// edges, isolated unknowns, and error precedence.
    #[test]
    fn flat_csc_assembly_matches_btree_reference_bit_for_bit() {
        // Explicit edge-order sensitivity: 1.0 + 1e-16 + 1e-16 != (1e-16 + 1e-16) + 1.0.
        let a = [0, 1, 2, 1, 2, 1, 3, 2, 5];
        let b = [1, 2, 1, 2, 1, 1, 2, 3, 2];
        let g = [1.0, 1.0, 1e-16, 1e-16, 0.0, 99.0, 0.0, 0.25, f64::NAN];
        let piece = [0, 1, 2, 3, 4]; // node 4 is isolated; node 5 is outside `within`
        let grounded = [0];
        let got = assemble(6, &a, &b, &piece, &grounded, &g)
            .expect("assembled")
            .expect("unknowns");
        let want = reference_assemble(6, &a, &b, &piece, &grounded, &g)
            .expect("ref assembled")
            .expect("ref unknowns");
        assert_eq!(got.size, want.size);
        assert_eq!(got.node_of, want.node_of);
        assert_eq!(got.col_ptr, want.col_ptr);
        assert_eq!(got.row_idx, want.row_idx);
        assert_eq!(
            got.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(got.ground, want.ground);

        // Error precedence: NaN on edge 0 beats out-of-range node on edge 1;
        // out-of-range node on edge 0 beats NaN on edge 1.
        assert_eq!(
            assemble(3, &[0, 9], &[1, 2], &[0, 1, 2], &[0], &[f64::NAN, 1.0]).err(),
            reference_assemble(3, &[0, 9], &[1, 2], &[0, 1, 2], &[0], &[f64::NAN, 1.0]).err()
        );
        assert_eq!(
            assemble(3, &[9, 0], &[1, 1], &[0, 1, 2], &[0], &[1.0, f64::NAN]).err(),
            reference_assemble(3, &[9, 0], &[1, 1], &[0, 1, 2], &[0], &[1.0, f64::NAN]).err()
        );

        // Randomized graphs with parallel edges, reversed directions, loops, and 0 S edges.
        let mut random = Lcg(42);
        for _ in 0..150 {
            let nodes = 2 + (random.next() % 25) as usize;
            let piece: Vec<usize> = (0..nodes - 1).collect();
            let mut ra = Vec::new();
            let mut rb = Vec::new();
            let mut rg = Vec::new();
            for _ in 0..(10 + random.next() % 80) {
                let x = (random.next() as usize % nodes) as i64;
                let y = (random.next() as usize % nodes) as i64;
                let gv = match random.next() % 6 {
                    0 => 0.0,
                    1 => 1e-15 * (1 + random.next() % 9) as f64,
                    _ => (1 + random.next() % 1000) as f64 / 3.0,
                };
                ra.push(x);
                rb.push(y);
                rg.push(gv);
            }
            let ground_nodes = [random.next() as usize % (nodes - 1)];
            let got = assemble(nodes, &ra, &rb, &piece, &ground_nodes, &rg).expect("assembled");
            let want = reference_assemble(nodes, &ra, &rb, &piece, &ground_nodes, &rg)
                .expect("ref assembled");
            match (got, want) {
                (None, None) => assert_eq!(nodes, 2),
                (Some(got), Some(want)) => {
                    assert_eq!(got.size, want.size);
                    assert_eq!(got.node_of, want.node_of);
                    assert_eq!(got.col_ptr, want.col_ptr);
                    assert_eq!(got.row_idx, want.row_idx);
                    assert_eq!(
                        got.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
                        want.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
                    );
                    assert_eq!(got.ground, want.ground);
                }
                (got, want) => panic!(
                    "mismatch: got_some={} want_some={}",
                    got.is_some(),
                    want.is_some()
                ),
            }
        }
    }

    /// Large-graph smoke test with parallel edges across 100,000 nodes.
    #[test]
    fn large_graph_with_parallel_edges_factors_and_solves() {
        let nodes = 100_000;
        let mut a = Vec::with_capacity(2 * (nodes - 1));
        let mut b = Vec::with_capacity(2 * (nodes - 1));
        let mut g = Vec::with_capacity(2 * (nodes - 1));
        for k in 0..nodes - 1 {
            a.push(k as i64);
            b.push((k + 1) as i64);
            g.push(0.25);
            // Reverse parallel edge -> combined conductance 1.0 S per step.
            a.push((k + 1) as i64);
            b.push(k as i64);
            g.push(0.75);
        }
        let piece: Vec<usize> = (0..nodes).collect();
        let factored = factor(nodes, &a, &b, &piece, &[0], &g)
            .expect("factored")
            .expect("unknowns");
        let mut rhs = vec![0.0; nodes - 1];
        rhs[nodes - 2] = 1.0;
        factored.solve_one(&mut rhs).expect("solved");
        let expected = (nodes - 1) as f64;
        assert!((rhs[nodes - 2] - expected).abs() <= 1e-6 * expected);
    }

    /// A wide single column (64 unique spokes, > 16 so iterative heapsort in
    /// `sort_col_in_place` runs) with thousands of interleaved parallel edges
    /// spanning 16 orders of magnitude exercises `EdgeTable` aggregation and
    /// preserves exact bit-for-bit input-order summation.
    #[test]
    fn wide_column_with_many_parallel_edges_matches_btree_reference_bit_for_bit() {
        let mut random = Lcg(0x1234_5678);
        let neighbors = 64usize;
        // Node 0 = ground, node 1 = hub (column 0), nodes 2..=neighbors+1 = spokes.
        let nodes = neighbors + 2;
        let mut a = vec![0i64];
        let mut b = vec![1i64];
        let mut g = vec![1e4f64];
        // 4,000 edges all incident to column 0 (node 1), mixing scales across
        // 16 orders of magnitude and reversed directions so stability directly
        // affects rounded bits while keeping the star well-conditioned.
        for e in 0..4_000usize {
            let spoke = 2 + (random.next() as usize % neighbors);
            let value = match e % 5 {
                0 => 1e6,
                1 => 1.0 / 3.0,
                2 => 1e-10 * (1 + (e % 7)) as f64,
                3 => 0.1 + (random.next() % 97) as f64 / 13.0,
                _ => 1e3 / (1 + (e % 11)) as f64,
            };
            if e % 2 == 0 {
                a.push(1);
                b.push(spoke as i64);
            } else {
                a.push(spoke as i64);
                b.push(1);
            }
            g.push(value);
        }
        let piece: Vec<usize> = (0..nodes).collect();
        let got = assemble(nodes, &a, &b, &piece, &[0], &g)
            .expect("assembled")
            .expect("unknowns");
        let want = reference_assemble(nodes, &a, &b, &piece, &[0], &g)
            .expect("ref assembled")
            .expect("unknowns");
        assert_eq!(got.size, want.size);
        assert_eq!(got.node_of, want.node_of);
        assert_eq!(got.col_ptr, want.col_ptr);
        assert_eq!(got.row_idx, want.row_idx);
        assert_eq!(
            got.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(got.ground, want.ground);
        // Confirm factoring and solving the assembled hub matches the reference
        // bit for bit and obeys the star's ground conductance (1 A / 1e4 S).
        let factored = factor(nodes, &a, &b, &piece, &[0], &g)
            .expect("factored")
            .expect("unknowns");
        let ref_factored = Factored::new(
            want.size,
            &want.col_ptr,
            &want.row_idx,
            &want.values,
            &want.ground,
        )
        .expect("ref factored");
        let mut rhs = vec![0.0; nodes - 1];
        rhs[0] = 1.0;
        let mut ref_rhs = rhs.clone();
        factored.solve_one(&mut rhs).expect("solved");
        ref_factored.solve_one(&mut ref_rhs).expect("ref solved");
        assert_eq!(
            rhs.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            ref_rhs.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert!((rhs[0] - 1e-4).abs() <= 1e-12);
    }

    /// High-multiplicity parallel edges between two unknowns aggregate in
    /// input order using O(1) table slots rather than O(E) temporary buffers.
    #[test]
    fn high_multiplicity_parallel_edges_stay_constant_memory_and_bit_identical() {
        let mut a = vec![0i64];
        let mut b = vec![1i64];
        let mut g = vec![1.0f64];
        let parallel = 200_000usize;
        for e in 0..parallel {
            if e % 2 == 0 {
                a.push(1);
                b.push(2);
            } else {
                a.push(2);
                b.push(1);
            }
            // Non-associative scales so exact input summation order matters.
            g.push(match e % 4 {
                0 => 1e4,
                1 => 1e-11 * ((e % 13) + 1) as f64,
                2 => 0.1 + ((e % 7) as f64) / 17.0,
                _ => 0.0,
            });
        }
        let (got, table_capacity) = assemble_with_table_capacity(3, &a, &b, &[0, 1, 2], &[0], &g)
            .expect("assembled")
            .expect("unknowns");
        let want = reference_assemble(3, &a, &b, &[0, 1, 2], &[0], &g)
            .expect("ref assembled")
            .expect("unknowns");
        // Only one unique off-diagonal pair (0, 1): table stays at initial 8 slots.
        assert_eq!(table_capacity, 8);
        assert_eq!(got.size, want.size);
        assert_eq!(got.node_of, want.node_of);
        assert_eq!(got.col_ptr, want.col_ptr);
        assert_eq!(got.row_idx, want.row_idx);
        assert_eq!(
            got.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
            want.values.iter().map(|v| v.to_bits()).collect::<Vec<_>>()
        );
        assert_eq!(got.ground, want.ground);
    }
}
