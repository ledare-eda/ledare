// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A unified diff of two texts, by a longest common subsequence of their
//! lines, with three lines of context: the proposal's against the
//! diagram's, which the designer reads before accepting it.

use std::fmt::Write as _;

/// An operation of a line diff.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Same,
    Removed,
    Added,
}

/// The unified diff of `before`, named `from`, and `after`, named `to`;
/// empty where they are the same.
pub fn unified(from: &str, to: &str, before: &str, after: &str) -> String {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let mut common = vec![vec![0u32; b.len() + 1]; a.len() + 1];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            common[i][j] = if a[i] == b[j] {
                common[i + 1][j + 1] + 1
            } else {
                common[i + 1][j].max(common[i][j + 1])
            };
        }
    }
    // Each line's operation, with its line in `a` and in `b`.
    let mut ops: Vec<(Op, usize, usize)> = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            ops.push((Op::Same, i, j));
            i += 1;
            j += 1;
        } else if i < a.len() && (j == b.len() || common[i + 1][j] >= common[i][j + 1]) {
            ops.push((Op::Removed, i, j));
            i += 1;
        } else {
            ops.push((Op::Added, i, j));
            j += 1;
        }
    }
    let changed: Vec<usize> = (0..ops.len()).filter(|&k| ops[k].0 != Op::Same).collect();
    if changed.is_empty() {
        return String::new();
    }
    let mut out = format!("--- {from}\n+++ {to}\n");
    let context = 3;
    let mut k = 0;
    while k < changed.len() {
        let start = changed[k].saturating_sub(context);
        let mut end = changed[k];
        while k < changed.len() && changed[k] <= end + 2 * context + 1 {
            end = changed[k];
            k += 1;
        }
        let end = (end + context).min(ops.len() - 1);
        let hunk = &ops[start..=end];
        let a_start = hunk[0].1;
        let b_start = hunk[0].2;
        let a_count = hunk.iter().filter(|o| o.0 != Op::Added).count();
        let b_count = hunk.iter().filter(|o| o.0 != Op::Removed).count();
        let _ = writeln!(
            out,
            "@@ -{},{a_count} +{},{b_count} @@",
            a_start + usize::from(a_count > 0),
            b_start + usize::from(b_count > 0)
        );
        for &(op, i, j) in hunk {
            let _ = match op {
                Op::Same => writeln!(out, " {}", a[i]),
                Op::Removed => writeln!(out, "-{}", a[i]),
                Op::Added => writeln!(out, "+{}", b[j]),
            };
        }
    }
    out
}
