//! The factorization's figures against known resistances and a dense
//! solve, its bits pinned, and what it refuses.

use super::*;
use faer::Mat;
use faer::prelude::Solve;

/// A network's grounded Laplacian in compressed sparse columns, its node 0
/// held at 0 V and left out, each resistor `(a, b, ohms)`; the entries of
/// each column summed in the order of `resistors`; and the unknowns joined
/// to node 0, as the network gives them, once each.
fn grounded(
    nodes: usize,
    resistors: &[(usize, usize, f64)],
) -> (usize, Vec<usize>, Vec<usize>, Vec<f64>, Vec<usize>) {
    let n = nodes - 1;
    let mut columns: Vec<std::collections::BTreeMap<usize, f64>> = vec![Default::default(); n];
    let mut add = |i: usize, j: usize, value: f64| {
        if i > 0 && j > 0 {
            *columns[j - 1].entry(i - 1).or_insert(0.0) += value;
        }
    };
    let mut ground = std::collections::BTreeSet::new();
    for &(a, b, ohms) in resistors {
        if a == 0 && b > 0 {
            ground.insert(b - 1);
        }
        if b == 0 && a > 0 {
            ground.insert(a - 1);
        }
        let g = 1.0 / ohms;
        add(a, a, g);
        add(b, b, g);
        add(a, b, -g);
        add(b, a, -g);
    }
    let mut col_ptr = vec![0];
    let mut row_idx = Vec::new();
    let mut values = Vec::new();
    for column in columns {
        for (row, value) in column {
            row_idx.push(row);
            values.push(value);
        }
        col_ptr.push(row_idx.len());
    }
    (n, col_ptr, row_idx, values, ground.into_iter().collect())
}

fn factored(nodes: usize, resistors: &[(usize, usize, f64)]) -> Factored {
    let (n, col_ptr, row_idx, values, ground) = grounded(nodes, resistors);
    Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap()
}

/// The effective resistance between node `a` and node 0, the potential at
/// `a` for an ampere injected there.
fn to_ground(f: &Factored, a: usize) -> f64 {
    let mut rhs = vec![0.0; f.n()];
    rhs[a - 1] = 1.0;
    f.solve_one(&mut rhs).unwrap();
    rhs[a - 1]
}

/// A small generator of the tests' networks, so that they need no crate.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn unit(&mut self) -> f64 {
        self.next() as f64 / (1u64 << 31) as f64
    }
}

#[test]
fn a_chain_and_a_ladders_resistances_are_known() {
    // A chain of 20,000 unit resistors from ground: k ohms at node k.
    let rungs = 20_000;
    let chain: Vec<(usize, usize, f64)> = (0..rungs).map(|k| (k, k + 1, 1.0)).collect();
    let f = factored(rungs + 1, &chain);
    for k in [1, 2, 1_000, 19_999, 20_000] {
        let found = to_ground(&f, k);
        assert!((found - k as f64).abs() <= 1e-9 * k as f64, "{k}: {found}");
    }
    // A ladder of 20,000 rungs of 1 ohm between two rails of 1 ohm
    // segments, its first rung's bottom end the ground: rung k joins top
    // node 2k + 1 and bottom node 2k (node 0 the ground). Seen at rung k's
    // ends, the ladder from k on is that rung beside the two rails'
    // segments in series with the ladder from k + 1 on, R_k = 1 || (2 +
    // R_(k+1)), the last rung alone 1 ohm; the resistance from the first
    // rung's top to ground is R_0, near the infinite ladder's sqrt(3) - 1.
    let top = |k: usize| 2 * k + 1;
    let bottom = |k: usize| 2 * k;
    let mut ladder = Vec::new();
    for k in 0..rungs {
        ladder.push((top(k), bottom(k), 1.0));
        if k + 1 < rungs {
            ladder.push((top(k), top(k + 1), 1.0));
            ladder.push((bottom(k), bottom(k + 1), 1.0));
        }
    }
    let mut known = 1.0f64;
    for _ in 1..rungs {
        let rest = 2.0 + known;
        known = rest / (1.0 + rest);
    }
    let f = factored(2 * rungs, &ladder);
    let found = to_ground(&f, top(0));
    assert!((found - known).abs() <= 1e-12, "{found} against {known}");
    assert!((known - (3f64.sqrt() - 1.0)).abs() <= 1e-12);
}

#[test]
fn random_networks_as_a_dense_solve_gives_them() {
    let mut random = Lcg(7);
    for case in 0..50 {
        let nodes = 2 + (random.next() % 60) as usize;
        // A spanning chain keeps every node connected to ground, and a
        // third as many again of random resistors close loops.
        let mut resistors: Vec<(usize, usize, f64)> = (1..nodes)
            .map(|k| ((random.next() as usize) % k, k, 0.1 + 100.0 * random.unit()))
            .collect();
        for _ in 0..nodes / 3 {
            let a = (random.next() as usize) % nodes;
            let b = (random.next() as usize) % nodes;
            if a != b {
                resistors.push((a, b, 0.1 + 100.0 * random.unit()));
            }
        }
        let (n, col_ptr, row_idx, values, ground) = grounded(nodes, &resistors);
        let f = Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap();
        let dense = Mat::from_fn(n, n, |i, j| {
            (col_ptr[j]..col_ptr[j + 1])
                .find(|&p| row_idx[p] == i)
                .map(|p| values[p])
                .unwrap_or(0.0)
        });
        let columns = 3;
        let rhs = Mat::from_fn(n, columns, |_, _| random.unit() - 0.5);
        let expected = dense.partial_piv_lu().solve(&rhs);
        let mut found: Vec<f64> = (0..columns)
            .flat_map(|k| (0..n).map(move |i| (i, k)))
            .map(|(i, k)| rhs[(i, k)])
            .collect();
        f.solve(&mut found, columns).unwrap();
        let scale = expected.norm_max();
        for k in 0..columns {
            for i in 0..n {
                let difference = (found[k * n + i] - expected[(i, k)]).abs();
                assert!(difference <= 1e-10 * scale, "case {case}");
            }
        }
    }
}

/// A mesh of `side` by `side` nodes of random resistors, grounded at a
/// corner, the node left out.
fn mesh(side: usize, seed: u64) -> Vec<(usize, usize, f64)> {
    let mut random = Lcg(seed);
    let mut resistors = Vec::new();
    for y in 0..side {
        for x in 0..side {
            let k = y * side + x;
            if x + 1 < side {
                resistors.push((k, k + 1, 0.05 + random.unit()));
            }
            if y + 1 < side {
                resistors.push((k, k + side, 0.05 + random.unit()));
            }
        }
    }
    resistors
}

/// The bits of the solution of `n` unknowns for a current out of the last
/// node and twice that into the middle one.
fn solution(f: &Factored) -> Vec<u64> {
    let mut rhs = vec![0.0; f.n()];
    rhs[f.n() - 1] = 1e-3;
    rhs[f.n() / 2] = -2e-3;
    f.solve_one(&mut rhs).unwrap();
    rhs.iter().map(|v| v.to_bits()).collect()
}

#[test]
fn the_bits_are_pinned() {
    // A mesh of 30 by 30 nodes: its solution's bits are the same in every
    // run and on every machine, as the factorization is faer's simplicial
    // one on one thread, so a change to the crate or to how it is called
    // that moves a last bit fails here, before any report.
    let side = 30;
    let bits = solution(&factored(side * side, &mesh(side, 11)));
    assert_eq!(bits, solution(&factored(side * side, &mesh(side, 11))));
    let mut hash: u64 = 0xcbf29ce484222325;
    for value in &bits {
        for byte in value.to_le_bytes() {
            hash ^= byte as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    assert_eq!(format!("{hash:016x}"), "a1478c63928b78cb");
}

/// `col_ptr`, `row_idx` and `values` with the entries that `keep` keeps
/// of each `(row, column)`, and `extra` stored zeros added, each column's
/// rows sorted.
fn reformed(
    n: usize,
    col_ptr: &[usize],
    row_idx: &[usize],
    values: &[f64],
    keep: impl Fn(usize, usize) -> bool,
    extra: &[(usize, usize)],
) -> (Vec<usize>, Vec<usize>, Vec<f64>) {
    let mut columns: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for j in 0..n {
        for p in col_ptr[j]..col_ptr[j + 1] {
            if keep(row_idx[p], j) {
                columns[j].push((row_idx[p], values[p]));
            }
        }
    }
    for &(i, j) in extra {
        if !columns[j].iter().any(|&(row, _)| row == i) {
            columns[j].push((i, 0.0));
        }
    }
    let mut out = (vec![0], Vec::new(), Vec::new());
    for mut column in columns {
        column.sort_by_key(|&(row, _)| row);
        for (row, value) in column {
            out.1.push(row);
            out.2.push(value);
        }
        out.0.push(out.1.len());
    }
    out
}

#[test]
fn the_form_moves_no_bit() {
    // The same matrix whole, as its lower triangle, as its upper one, and
    // with stored zeros above the diagonal, below it, or both, where the
    // matrix has none: the same bits, as what is factored and its ordering
    // are the matrix's alone.
    let side = 12;
    let (n, col_ptr, row_idx, values, ground) = grounded(side * side, &mesh(side, 5));
    let whole = Factored::new(n, &col_ptr, &row_idx, &values, &ground).unwrap();
    let expected = solution(&whole);
    let zeros: Vec<(usize, usize)> = (0..n)
        .step_by(7)
        .flat_map(|i| [(i, (i * 31 + 5) % n), ((i * 17 + 3) % n, i)])
        .filter(|&(i, j)| i != j)
        .collect();
    let above: Vec<(usize, usize)> = zeros.iter().map(|&(i, j)| (i.min(j), i.max(j))).collect();
    let below: Vec<(usize, usize)> = zeros.iter().map(|&(i, j)| (i.max(j), i.min(j))).collect();
    for (name, keep, extra) in [
        (
            "lower",
            (|i, j| i >= j) as fn(usize, usize) -> bool,
            &[][..],
        ),
        ("upper", |i, j| i <= j, &[][..]),
        ("whole, zeros above", |_, _| true, &above[..]),
        ("whole, zeros below", |_, _| true, &below[..]),
        ("whole, zeros both", |_, _| true, &zeros[..]),
        ("upper, zeros above", |i, j| i <= j, &above[..]),
    ] {
        let (p, r, v) = reformed(n, &col_ptr, &row_idx, &values, keep, extra);
        let f = Factored::new(n, &p, &r, &v, &ground).unwrap();
        assert_eq!(solution(&f), expected, "{name}");
    }
}

#[test]
fn a_mirror_a_rounding_apart_reads_the_lower_triangle() {
    // A matrix whose entry above the diagonal is its mirror's next float, as
    // a caller's sums in another order leave it: factored, by the lower
    // triangle, so the same bits as the lower triangle alone.
    let lower = Factored::new(2, &[0, 2, 3], &[0, 1, 1], &[3.0, -1.0, 2.0], &[0, 1]).unwrap();
    let above = f64::from_bits((-1.0f64).to_bits() + 1);
    let whole = Factored::new(
        2,
        &[0, 2, 4],
        &[0, 1, 0, 1],
        &[3.0, -1.0, above, 2.0],
        &[0, 1],
    )
    .unwrap();
    let mut a = [1.0, 0.5];
    let mut b = a;
    lower.solve_one(&mut a).unwrap();
    whole.solve_one(&mut b).unwrap();
    assert_eq!(a.map(f64::to_bits), b.map(f64::to_bits));
}

#[test]
fn an_ungrounded_piece_is_refused() {
    // Node 0 alone, grounded, beside a piece of two nodes joined by half
    // an ohm that reaches no node held at 0 V: exactly singular, which
    // rounding leaves a pivot of; refused, naming the piece's lowest node.
    let col_ptr = [0, 1, 3, 5];
    let row_idx = [0, 1, 2, 1, 2];
    let values = [1.0, 2.0, -2.0, -2.0, 2.0];
    assert_eq!(
        Factored::new(3, &col_ptr, &row_idx, &values, &[0]).err(),
        Some(Error::Ungrounded(1))
    );
    // The review's case: one conductance of 1 and 64 of 2^-54 in parallel,
    // summed in opposite orders, 1 and 1 + 16 epsilons, the larger on one
    // diagonal and the smaller on the other and the edge, so that a row
    // looks grounded by its values: refused all the same, as nothing joins
    // the pair to ground.
    let small = 2f64.powi(-54);
    let mut up = 0.0;
    for _ in 0..64 {
        up += small;
    }
    up += 1.0;
    let mut down = 1.0;
    for _ in 0..64 {
        down += small;
    }
    let (larger, smaller) = (up.max(down), up.min(down));
    assert!(larger > smaller);
    let col_ptr = [0, 2, 4];
    let row_idx = [0, 1, 0, 1];
    assert_eq!(
        Factored::new(
            2,
            &col_ptr,
            &row_idx,
            &[larger, -smaller, -smaller, smaller],
            &[]
        )
        .err(),
        Some(Error::Ungrounded(0))
    );
    // A unit edge between two nodes, one of them joined to ground by
    // 2^-50 siemens: a real ground, which no margin on the values could
    // tell from rounding, factored as the caller states it.
    let g = 2f64.powi(-50);
    let f = Factored::new(2, &col_ptr, &row_idx, &[1.0 + g, -1.0, -1.0, 1.0], &[0]).unwrap();
    let mut rhs = [1.0, 0.0];
    f.solve_one(&mut rhs).unwrap();
    assert!((rhs[0] / 2f64.powi(50) - 1.0).abs() < 1e-3, "{rhs:?}");
    // A network of two pieces, the second of which reaches no ground.
    let (n, col_ptr, row_idx, values, ground) =
        grounded(5, &[(0, 1, 1.0), (2, 3, 1.0), (3, 4, 1.0)]);
    assert_eq!(
        Factored::new(n, &col_ptr, &row_idx, &values, &ground).err(),
        Some(Error::Ungrounded(1))
    );
    // A chain of 10,000 resistors grounded only at its far end, which a
    // long way reaches: factored; without that resistor, refused.
    let length = 10_000;
    let mut chain: Vec<(usize, usize, f64)> = (1..length)
        .map(|k| (k, k + 1, 1.0 / (0.1 + 0.2 * (k % 7) as f64)))
        .collect();
    chain.push((length, 0, 3.3));
    let f = factored(length + 1, &chain);
    let near = to_ground(&f, 1);
    assert!(near.is_finite() && near > 0.0);
    chain.pop();
    let (n, col_ptr, row_idx, values, ground) = grounded(length + 1, &chain);
    assert!(ground.is_empty());
    assert_eq!(
        Factored::new(n, &col_ptr, &row_idx, &values, &ground).err(),
        Some(Error::Ungrounded(0))
    );
    // What names the ground wrongly: a node twice, or one out of range.
    let (n, col_ptr, row_idx, values, _) = grounded(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    for (ground, words) in [
        (vec![0, 0], "named twice"),
        (vec![5], "grounded node 5, of 2"),
    ] {
        match Factored::new(n, &col_ptr, &row_idx, &values, &ground) {
            Err(Error::Shape(why)) => assert!(why.contains(words), "{why} lacks {words}"),
            other => panic!("{words}: {:?}", other.err()),
        }
    }
}

#[test]
fn what_it_refuses() {
    for (n, col_ptr, row_idx, values, words) in [
        (
            2,
            vec![0, 1],
            vec![0],
            vec![1.0],
            "2 column pointers for 2 columns",
        ),
        (
            3,
            vec![0, 1, 1, 2],
            vec![0, 0],
            vec![1.0],
            "2 rows and 1 values",
        ),
        (3, vec![0, 2, 1, 2], vec![0, 1], vec![1.0, 1.0], "falls"),
        (
            2,
            vec![0, 3, 1],
            vec![0],
            vec![1.0],
            "column 0 ends at 3, past the 1 rows",
        ),
        (
            2,
            vec![1, 1, 1],
            vec![0],
            vec![1.0],
            "the first column pointer is 1",
        ),
        (
            2,
            vec![0, 1, 1],
            vec![0, 1],
            vec![1.0, 1.0],
            "end at 1, for 2 rows",
        ),
        (
            3,
            vec![0, 1, 1, 2],
            vec![0, 3],
            vec![1.0, 1.0],
            "row 3 in column 2",
        ),
        (
            3,
            vec![0, 2, 2, 2],
            vec![1, 0],
            vec![1.0, 1.0],
            "don't rise strictly",
        ),
        (
            3,
            vec![0, 1, 1, 1],
            vec![0],
            vec![f64::NAN],
            "value 0 is NaN",
        ),
        (
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![2.0, -1.0, -1.5, 2.0],
            "not symmetric",
        ),
        (
            2,
            vec![0, 2, 4],
            vec![0, 1, 0, 1],
            vec![2.0, -1.0, -1.0 - 1e-14, 2.0],
            "not symmetric",
        ),
        (usize::MAX, vec![], vec![], vec![], "too many to point to"),
    ] {
        match Factored::new(n, &col_ptr, &row_idx, &values, &[0]) {
            Err(Error::Shape(why)) => assert!(why.contains(words), "{why} lacks {words}"),
            other => panic!("{words}: {:?}", other.err()),
        }
    }
    let f = factored(3, &[(0, 1, 1.0), (1, 2, 1.0)]);
    assert!(matches!(f.solve_one(&mut [0.0; 3]), Err(Error::Shape(_))));
    assert!(matches!(f.solve(&mut [0.0; 3], 2), Err(Error::Shape(_))));
    assert!(matches!(f.solve(&mut [0.0; 4], 2), Ok(())));
    assert!(matches!(
        f.solve_one(&mut [1.0, f64::NAN]),
        Err(Error::NotFinite(_))
    ));
    // A pivot so small that the solution overflows.
    let tiny = Factored::new(1, &[0, 1], &[0], &[1e-310], &[0]).unwrap();
    assert!(matches!(
        tiny.solve_one(&mut [1.0]),
        Err(Error::NotFinite(_))
    ));
    // The empty matrix, which a net with no unknown gives.
    let empty = Factored::new(0, &[0], &[], &[], &[]).unwrap();
    assert!(matches!(empty.solve(&mut [], 3), Ok(())));
}
