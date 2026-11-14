//! The metric's exact algebra, which proves a conflict's rows contradictory
//! (proposals/lowering_in_rust.md, "Starting early"): the factors by which
//! the rows add up to no variable and a positive excess (metric.py's
//! `_certificate`, by `_null_space` and `_whole`, checked by `_proves`), and,
//! where there are none, whether the rows could hold off the grid within the
//! box that the solver's coordinates stand in, by eliminating their
//! variables one at a time (`_in_the_box` and `_eliminated`). Each gives
//! what the Python gives: the same factors, the same rows of the box, and
//! the same answer where it gives up.
//!
//! Exact, as the Python's `Fraction` and ints are: in arbitrary precision,
//! as no fixed width bounds them. A certificate's factors are minors of the
//! rows' coefficients, which grow with the rows' count however small each
//! coefficient is: a chain of 83 rows, x1 >= 1, each next x at least 3
//! times the last, and the last at most 0, needs 3^81, past 2^127. The
//! elimination multiplies coefficients and bounds at each variable that it
//! eliminates, and its cap counts inequalities, not their size. The
//! elimination's numbers are whole throughout, as it starts from whole
//! coefficients and bounds and only multiplies and adds them, so it computes
//! in `BigInt` where the Python's are `Fraction`s with a denominator of 1;
//! the certificate's null space divides, in `BigRational`.

use std::collections::{BTreeMap, BTreeSet};

use num_bigint::BigInt;
use num_integer::Integer;
use num_rational::BigRational;
use num_traits::{One, Signed, Zero};

/// A row as the algebra reads it: `lower <= sum(k * x[name]) <= upper`,
/// with no upper bound where `upper` is None (metric.py's `Row`'s terms and
/// bounds; the rest of it is the caller's). A name may recur among `terms`,
/// its coefficients added up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row<N> {
    pub terms: Vec<(N, i64)>,
    pub lower: i64,
    pub upper: Option<i64>,
}

/// Whether adding up `rows`, each times its factor, leaves no variable and
/// needs 0 >= a positive number (`_proves`): no factor 0, and none negative
/// on a row without an upper bound, which a negative factor takes. Panics
/// where `factors` hasn't one for each row, as the Python's strict `zip`
/// raises: once it has read the rows that have one, unless one of those
/// already disproves them.
pub fn proves<N: Ord>(rows: &[Row<N>], factors: &[BigInt]) -> bool {
    let mut total: BTreeMap<&N, BigInt> = BTreeMap::new();
    let mut excess = BigInt::zero();
    for (row, f) in rows.iter().zip(factors) {
        let bound = match row.upper {
            _ if f.is_zero() => return false,
            None if f.is_negative() => return false,
            Some(upper) if f.is_negative() => upper,
            _ => row.lower,
        };
        excess += f * BigInt::from(bound);
        for (name, k) in &row.terms {
            *total.entry(name).or_default() += f * BigInt::from(*k);
        }
    }
    assert_eq!(rows.len(), factors.len(), "a factor for each row");
    excess.is_positive() && total.values().all(Zero::is_zero)
}

/// `vector` scaled to whole numbers with no common divisor but 1, its signs
/// kept (`_whole`): times the least common multiple of its denominators,
/// then divided by the greatest common divisor of what that gives, where it
/// isn't 0.
pub fn whole(vector: &[BigRational]) -> Vec<BigInt> {
    let scale = vector
        .iter()
        .fold(BigInt::one(), |scale, v| scale.lcm(v.denom()));
    let scale = BigRational::from_integer(scale);
    let scaled: Vec<BigInt> = vector.iter().map(|v| (v * &scale).to_integer()).collect();
    divided(&scaled)
}

/// `whole` divided by the greatest common divisor of its numbers, by 1
/// where they are all 0: `_whole` of whole numbers, whose denominators'
/// least common multiple is 1.
fn divided(whole: &[BigInt]) -> Vec<BigInt> {
    let common = whole.iter().fold(BigInt::zero(), |common, v| common.gcd(v));
    let common = if common.is_zero() {
        BigInt::one()
    } else {
        common
    };
    whole.iter().map(|v| v.div_floor(&common)).collect()
}

/// A basis of the vectors y with `sum(c[i] * y[i]) = 0` for each of
/// `columns`' rows c, which have `width` entries each, exactly
/// (`_null_space`): Gauss-Jordan elimination, a pivot in each column that
/// has one below the pivots so far, the first nonzero entry; then, for each
/// column without a pivot, the vector that is 1 there and, at each pivot's
/// column, minus that pivot's row's entry in it.
pub fn null_space(columns: &[Vec<BigRational>], width: usize) -> Vec<Vec<BigRational>> {
    let mut matrix = columns.to_vec();
    let mut pivots: Vec<usize> = Vec::new();
    let mut r = 0;
    for c in 0..width {
        let Some(pivot) = (r..matrix.len()).find(|&i| !matrix[i][c].is_zero()) else {
            continue;
        };
        matrix.swap(r, pivot);
        let head = matrix[r][c].clone();
        matrix[r] = matrix[r].iter().map(|v| v / &head).collect();
        let reduced = matrix[r].clone();
        for (i, row) in matrix.iter_mut().enumerate() {
            if i != r && !row[c].is_zero() {
                let k = row[c].clone();
                *row = row.iter().zip(&reduced).map(|(a, b)| a - &k * b).collect();
            }
        }
        pivots.push(c);
        r += 1;
    }
    let mut basis = Vec::new();
    for free in (0..width).filter(|c| !pivots.contains(c)) {
        let mut y = vec![BigRational::zero(); width];
        y[free] = BigRational::one();
        for (i, &c) in pivots.iter().enumerate() {
            y[c] = -&matrix[i][free];
        }
        basis.push(y);
    }
    basis
}

/// Factors that prove `rows` contradictory by adding them up, exactly
/// (`_certificate`); None if there are none, as where the rows contradict
/// only on the grid, or none of their one way to add up to nothing, as where
/// some row isn't needed. The rows' factors are the null space of their
/// coefficients, with a variable for each row, where it has one dimension:
/// its whole vector, or that negated, whichever proves them, the first if
/// both do. `N`'s order is the Python's sort of the names, as `String`'s is
/// of a `str`'s.
pub fn certificate<N: Ord>(rows: &[Row<N>]) -> Option<Vec<BigInt>> {
    let names: BTreeSet<&N> = rows
        .iter()
        .flat_map(|row| row.terms.iter().map(|(name, _)| name))
        .collect();
    let index: BTreeMap<&N, usize> = names.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let mut columns = vec![vec![BigRational::zero(); rows.len()]; names.len()];
    for (i, row) in rows.iter().enumerate() {
        for (name, k) in &row.terms {
            columns[index[name]][i] += BigRational::from_integer(BigInt::from(*k));
        }
    }
    let basis = null_space(&columns, rows.len());
    let [y] = basis.as_slice() else {
        return None;
    };
    // The rows of a linear conflict whose every row is needed add up to
    // nothing in one way only, but for its scale and sign.
    let y = whole(y);
    let negated: Vec<BigInt> = y.iter().map(|v| -v).collect();
    [y, negated].into_iter().find(|f| proves(rows, f))
}

/// The most inequalities that [`in_the_box`] builds as it eliminates a
/// variable, beyond which it gives up before building them (`_MOST_KEPT`).
pub const MOST_KEPT: usize = 4096;

/// A row that [`in_the_box`]'s sum takes: one of its rows, by its place, or
/// the bounds of the box of one of their variables, `-half_width <= x <=
/// half_width`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken<N> {
    Row(usize),
    Box(N),
}

/// What [`in_the_box`] finds, where it finds either.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Boxed<N> {
    /// The rows could hold within the box, off the grid (the Python's
    /// True).
    Could,
    /// They can't, over the rationals either: the rows that their sum
    /// takes, every one of the rows and the box's bounds that it needs, in
    /// the order of the rows and then of their variables, and its factors.
    Sum {
        taken: Vec<Taken<N>>,
        factors: Vec<BigInt>,
    },
}

/// An inequality of [`in_the_box`]'s (`_Inequality`): its terms, by the
/// place of their variable among the rows' sorted names, with no
/// coefficient of 0; its bound, terms >= bound; and how many times it takes
/// each of its rows, by their place among the rows and then the box's
/// bounds, the lower bound for a positive count, the upper for a negative.
/// A count may be 0, where two that it adds up cancel, as the Python's may,
/// and reads as no count.
#[derive(Clone, Debug)]
struct Inequality {
    terms: BTreeMap<usize, BigInt>,
    bound: BigInt,
    times: BTreeMap<usize, BigInt>,
}

/// Whether `times` counts row `i`.
fn counts(times: &BTreeMap<usize, BigInt>, i: usize) -> bool {
    times.get(&i).is_some_and(|k| !k.is_zero())
}

/// `inequalities` with the variable `name` eliminated (`_eliminated`):
/// those without it, and each one with it positive added to each one with
/// it negative, in their order, scaled so that it adds up to nothing
/// (Fourier-Motzkin).
fn eliminated(inequalities: &[Inequality], name: usize) -> Vec<Inequality> {
    let mut kept: Vec<Inequality> = inequalities
        .iter()
        .filter(|q| !q.terms.contains_key(&name))
        .cloned()
        .collect();
    let above: Vec<&Inequality> = inequalities
        .iter()
        .filter(|q| q.terms.get(&name).is_some_and(Signed::is_positive))
        .collect();
    let below: Vec<&Inequality> = inequalities
        .iter()
        .filter(|q| q.terms.get(&name).is_some_and(Signed::is_negative))
        .collect();
    for q in &above {
        for other in &below {
            let a = &q.terms[&name];
            let b = -&other.terms[&name];
            let mut summed: BTreeMap<usize, BigInt> =
                q.terms.iter().map(|(&n, k)| (n, &b * k)).collect();
            for (&n, k) in &other.terms {
                *summed.entry(n).or_default() += a * k;
            }
            summed.retain(|_, k| !k.is_zero());
            let mut times: BTreeMap<usize, BigInt> =
                q.times.iter().map(|(&i, k)| (i, &b * k)).collect();
            for (&i, k) in &other.times {
                *times.entry(i).or_default() += a * k;
            }
            kept.push(Inequality {
                terms: summed,
                bound: &b * &q.bound + a * &other.bound,
                times,
            });
        }
    }
    kept
}

/// Whether `rows`, which can't hold on the grid, each of them needed, could
/// hold off it within the box that every coordinate stands in, of
/// `half_width` (cpsat.h's `kBox`) on either side of 0 (`_in_the_box`):
/// [`Boxed::Could`] where they could; else, where they can't over the
/// rationals either, [`Boxed::Sum`], as a row x >= the box's top and the
/// box's bound need each other; None where eliminating a variable would
/// build more than [`MOST_KEPT`] inequalities, which it counts before it
/// builds them, or the sum leaves out one of `rows`, or doesn't prove them
/// ([`proves`]). Exact, by eliminating the variables one at a time
/// (Fourier-Motzkin), each inequality counting the rows that it adds up:
/// each time, the variable that the fewest inequalities' pairs hold, the
/// first of the names in their order where several do.
pub fn in_the_box<N: Ord + Clone>(rows: &[Row<N>], half_width: i64) -> Option<Boxed<N>> {
    in_the_box_building(rows, half_width, &mut |_| {})
}

/// [`in_the_box`], telling `built` how many inequalities each elimination
/// builds, before it drops those that hold without terms.
fn in_the_box_building<N: Ord + Clone>(
    rows: &[Row<N>],
    half_width: i64,
    built: &mut dyn FnMut(usize),
) -> Option<Boxed<N>> {
    let names: Vec<&N> = rows
        .iter()
        .flat_map(|row| row.terms.iter().map(|(name, _)| name))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let index: BTreeMap<&N, usize> = names.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let boxed = |j: usize| Row {
        terms: vec![(names[j].clone(), 1)],
        lower: -half_width,
        upper: Some(half_width),
    };
    let every: Vec<Row<N>> = rows
        .iter()
        .cloned()
        .chain((0..names.len()).map(boxed))
        .collect();
    let mut inequalities: Vec<Inequality> = Vec::new();
    for (i, row) in every.iter().enumerate() {
        let mut terms: BTreeMap<usize, BigInt> = BTreeMap::new();
        for (name, k) in &row.terms {
            *terms.entry(index[name]).or_default() += BigInt::from(*k);
        }
        terms.retain(|_, k| !k.is_zero());
        let negated = terms.iter().map(|(&n, k)| (n, -k)).collect();
        inequalities.push(Inequality {
            terms,
            bound: BigInt::from(row.lower),
            times: BTreeMap::from([(i, BigInt::one())]),
        });
        if let Some(upper) = row.upper {
            inequalities.push(Inequality {
                terms: negated,
                bound: -BigInt::from(upper),
                times: BTreeMap::from([(i, -BigInt::one())]),
            });
        }
    }
    let mut left: BTreeSet<usize> = (0..names.len()).collect();
    loop {
        if let Some(q) = inequalities
            .iter()
            .find(|q| q.terms.is_empty() && q.bound.is_positive())
        {
            if !(0..rows.len()).all(|i| counts(&q.times, i)) {
                return None;
            }
            let used: Vec<usize> = (0..every.len()).filter(|&i| counts(&q.times, i)).collect();
            let shown: Vec<Row<N>> = used.iter().map(|&i| every[i].clone()).collect();
            let factors = divided(&used.iter().map(|i| q.times[i].clone()).collect::<Vec<_>>());
            // The Python checks the sum too; no case of the tests or of the
            // probe that held the crate to the Python fails it.
            if !proves(&shown, &factors) {
                return None;
            }
            let taken = used
                .iter()
                .map(|&i| match i.checked_sub(rows.len()) {
                    Some(j) => Taken::Box(names[j].clone()),
                    None => Taken::Row(i),
                })
                .collect();
            return Some(Boxed::Sum { taken, factors });
        }
        if left.is_empty() {
            return Some(Boxed::Could);
        }
        // Of each variable, how many inequalities have it positive and how
        // many negative: eliminating it keeps the rest and builds one for
        // each pair of those.
        let mut signs: BTreeMap<usize, [usize; 2]> = left.iter().map(|&n| (n, [0, 0])).collect();
        for q in &inequalities {
            for (n, k) in &q.terms {
                signs.get_mut(n).expect("a variable left")[usize::from(k.is_negative())] += 1;
            }
        }
        let (&name, &[above, below]) = signs
            .iter()
            .min_by_key(|(_, [above, below])| above * below)
            .expect("a variable left");
        if inequalities.len() - above - below + above * below > MOST_KEPT {
            return None;
        }
        left.remove(&name);
        let made = eliminated(&inequalities, name);
        built(made.len());
        inequalities = made
            .into_iter()
            .filter(|q| !q.terms.is_empty() || q.bound.is_positive())
            .collect();
    }
}

#[cfg(test)]
#[path = "certificates_tests.rs"]
mod tests;
