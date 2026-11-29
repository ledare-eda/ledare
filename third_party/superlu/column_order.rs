// SPDX-License-Identifier: BSD-3-Clause AND LicenseRef-SuperLU-Xerox
// SPDX-FileCopyrightText: Copyright (c) 2003, The Regents of the University of California, through Lawrence Berkeley National Laboratory
// SPDX-FileCopyrightText: Copyright (c) 1994 by Xerox Corporation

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

/// No node: a root's parent's absence, or no child.
const NONE: usize = usize::MAX;

type WalkStack = Vec<(usize, usize)>;

/// The column elimination tree of the sparse columns in `order`, the tree of
/// `(A Q)ᵀ (A Q)`, by Liu's algorithm as SuperLU's `sp_coletree` finds it:
/// each position's parent, or `n` for a root.
fn column_tree<E>(
    starts: &[usize],
    rows: &[usize],
    order: &[usize],
    filled: fn(usize, usize) -> Result<Vec<usize>, E>,
) -> Result<Vec<usize>, E> {
    let n = order.len();
    // Each row's first column in the order.
    let mut first = filled(n, n)?;
    for (k, &column) in order.iter().enumerate() {
        for &row in &rows[starts[column]..starts[column + 1]] {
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
        for &row in &rows[starts[column]..starts[column + 1]] {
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
fn postorder<E>(
    parent: &[usize],
    filled: fn(usize, usize) -> Result<Vec<usize>, E>,
    reserve: fn(&mut WalkStack, usize) -> Result<(), E>,
) -> Result<Vec<usize>, E> {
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
    let mut stack = WalkStack::new();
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

/// Postorder numbers of the elimination tree of a permuted sparse matrix.
pub fn column_postorder<E>(
    starts: &[usize],
    rows: &[usize],
    order: &[usize],
    filled: fn(usize, usize) -> Result<Vec<usize>, E>,
    reserve: fn(&mut WalkStack, usize) -> Result<(), E>,
) -> Result<Vec<usize>, E> {
    postorder(&column_tree(starts, rows, order, filled)?, filled, reserve)
}
