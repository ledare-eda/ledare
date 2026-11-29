// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Exact certificates, grid and box distinctions, and capped elimination.
//! Explicit sums and allocation bounds complement the routing examples,
//! the chain with factors past 128 bits, and each algebra function's cases.

use super::*;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Observe allocation requests before forwarding them. Only the cap test
/// enables this; the crate's tests run on one thread. This also catches a
/// cap mistakenly checked after construction but before `built` is called.
struct MeasuredAllocator;

static MEASURING: AtomicBool = AtomicBool::new(false);
static LARGEST_ALLOCATION: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: MeasuredAllocator = MeasuredAllocator;

// SAFETY: Every operation forwards the same pointer and layout to System;
// the counters neither allocate nor alter the allocation's ownership.
unsafe impl GlobalAlloc for MeasuredAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if MEASURING.load(Ordering::Relaxed) {
            LARGEST_ALLOCATION.fetch_max(layout.size(), Ordering::Relaxed);
        }
        // SAFETY: The caller supplies GlobalAlloc's valid layout.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: This allocator obtained ptr from System with this layout.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if MEASURING.load(Ordering::Relaxed) {
            LARGEST_ALLOCATION.fetch_max(new_size, Ordering::Relaxed);
        }
        // SAFETY: Forward the caller's live allocation and valid new size.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

struct AllocationMeasurement;

impl AllocationMeasurement {
    fn start() -> Self {
        LARGEST_ALLOCATION.store(0, Ordering::Relaxed);
        MEASURING.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for AllocationMeasurement {
    fn drop(&mut self) {
        MEASURING.store(false, Ordering::Relaxed);
    }
}

/// The half-width of the box that the metric's coordinates stand in
/// (cpsat.h's `kBox`, the crate `cpsat`'s `BOX`), which the metric passes.
const BOX: i64 = 1 << 31;

fn row(terms: &[(&str, i64)], lower: i64, upper: Option<i64>) -> Row<String> {
    Row {
        terms: terms.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
        lower,
        upper,
    }
}

/// A row from its text: its terms, each `name` or `k name`, joined by `+`
/// and `-`, then `>= lower` or `= value`, its lower bound and its upper.
fn parsed(text: &str) -> Row<String> {
    let (left, relation, bound) = if let Some((left, bound)) = text.split_once(" >= ") {
        (left, ">=", bound)
    } else {
        let (left, bound) = text.split_once(" = ").expect("a relation");
        (left, "=", bound)
    };
    let mut terms = Vec::new();
    let mut sign = 1;
    let mut coefficient = 1;
    for token in left.split_whitespace() {
        match token {
            "+" => sign = 1,
            "-" => sign = -1,
            _ => match token.parse::<i64>() {
                Ok(k) => coefficient = k,
                Err(_) => {
                    terms.push((token.to_string(), sign * coefficient));
                    sign = 1;
                    coefficient = 1;
                }
            },
        }
    }
    let bound: i64 = bound.parse().expect("a bound");
    Row {
        terms,
        lower: bound,
        upper: (relation == "=").then_some(bound),
    }
}

fn rows(texts: &[&str]) -> Vec<Row<String>> {
    texts.iter().map(|text| parsed(text)).collect()
}

fn ints(values: &[i128]) -> Vec<BigInt> {
    values.iter().map(|&v| BigInt::from(v)).collect()
}

fn fraction(numerator: i64, denominator: i64) -> BigRational {
    BigRational::new(numerator.into(), denominator.into())
}

fn fractions(values: &[(i64, i64)]) -> Vec<BigRational> {
    values.iter().map(|&(p, q)| fraction(p, q)).collect()
}

fn sum(taken: Vec<Taken<String>>, factors: &[i128]) -> Option<Boxed<String>> {
    Some(Boxed::Sum {
        taken,
        factors: ints(factors),
    })
}

fn boxed(name: &str) -> Taken<String> {
    Taken::Box(name.to_string())
}

#[test]
fn signed_sums_distinguish_linear_grid_and_box_conflicts() {
    // 2a + (b-a) - (a+b) >= 20+10-20 = 10. The equality's
    // upper bound is subtracted; every coefficient cancels.
    let three = rows(&["a >= 10", "b - a >= 10", "a + b = 20"]);
    assert_eq!(certificate(&three), Some(ints(&[2, 1, -1])));
    assert_eq!(
        in_the_box(&three, BOX),
        sum(
            vec![Taken::Row(0), Taken::Row(1), Taken::Row(2)],
            &[2, 1, -1]
        )
    );
    // x >= BOX+1 has no contradiction alone. Subtracting the box's
    // x <= BOX cancels x and leaves an excess of one.
    let past = [row(&[("x", 1)], BOX + 1, None)];
    assert_eq!(certificate(&past), None);
    assert_eq!(
        in_the_box(&past, BOX),
        sum(vec![Taken::Row(0), boxed("x")], &[1, -1])
    );
    // 2x=1 holds at x=1/2, so it has no rational contradiction.
    let half = rows(&["2 x = 1"]);
    assert_eq!(certificate(&half), None);
    assert_eq!(in_the_box(&half, BOX), Some(Boxed::Could));
    // a=0, b=1 and a+b=2m similarly hold at m=1/2.
    let centred = rows(&["a = 0", "b = 1", "a + b - 2 m = 0"]);
    assert_eq!(certificate(&centred), None);
    assert_eq!(in_the_box(&centred, BOX), Some(Boxed::Could));
    // -2a + (a-b) + (a+b) >= 0+0+40 = 40.
    let negative = rows(&["a = 0", "a - b >= 0", "a + b = 40"]);
    assert_eq!(certificate(&negative), Some(ints(&[-2, 1, 1])));
}

#[test]
fn routing_and_picture_conflicts_keep_their_elimination_certificates() {
    // routing/lowered_graphs_test.py's reflection that frees an axis that
    // it reflects, the pictures' room_test.py's room that no gaps give,
    // shared_tracks_test.py's column on the axis over an asymmetric row,
    // and image_gaps_test.py's free gap that needs more than its pinned
    // image, three of its conflicts.
    let cases: [(&[&str], &[i128]); 7] = [
        // Cancel p and q: all three factors must agree; primitive positive factors are
        // (1,1,1). Bounds sum to 2096-2144+1320=1272: 0>=1272.
        (
            &["- p.x >= 2096", "- q.x >= -2144", "p.x + q.x = 1320"],
            &[1, 1, 1],
        ),
        // Cancel a and b: first two factors equal the negative of the equality factor.
        // Primitive (1,1,-1) gives 0>=20+0-10=10.
        (&["a >= 20", "b >= 0", "a + b = 10"], &[1, 1, -1]),
        // Let d=sd.5, v=via1, s=spine. Rows v-d=0, s-v>=1, d>=0 force their factors
        // equal to 2 times the negative factor on 2s=0. Primitive (2,2,2,-1): 0>=2.
        (
            &[
                "pair+tail.t.sd.collect.via1.x - pair.t.sd.5.x = 0",
                "pair+tail.t.sd.collect.spine.x - pair+tail.t.sd.collect.via1.x >= 1",
                "pair.t.sd.5.x >= 0",
                "2 pair+tail.t.sd.collect.spine.x = 0",
            ],
            &[2, 2, 2, -1],
        ),
        // The first three equalities telescope via0 through via1,via2,C48. The next
        // three inequalities complete A-B>=162+296+239=697; -C>=-608 and -(A-B-C)=0
        // cancel A,B,C. All chain factors 1, last -1: 0>=89.
        (
            &[
                "a.o1.sd.collect.via1.y - a.o1.sd.collect.via0.y = 0",
                "a.o1.sd.collect.via2.y - a.o1.sd.collect.via1.y = 0",
                "via.C48.a+1.y - a.o1.sd.collect.via2.y = 0",
                "a.o1.sd.collect.via0.y - a.vss.sd.collect.via0.y >= 162",
                "a.vss.sd.collect.via0.y - $row.b >= 296",
                "$row.a - via.C48.a+1.y >= 239",
                "- $row.c >= -608",
                "$row.a - $row.b - $row.c = 0",
            ],
            &[1, 1, 1, 1, 1, 1, 1, -1],
        ),
        // The identical telescope has bound 92+260+234-572=14. Cancellation forces the
        // same primitive vector; using 162 again would prove a different bound.
        (
            &[
                "a.o1.sd.collect.via1.y - a.o1.sd.collect.via0.y = 0",
                "a.o1.sd.collect.via2.y - a.o1.sd.collect.via1.y = 0",
                "via.C48.a+1.y - a.o1.sd.collect.via2.y = 0",
                "a.o1.sd.collect.via0.y - a.vss.sd.collect.via0.y >= 92",
                "a.vss.sd.collect.via0.y - $row.b >= 260",
                "$row.a - via.C48.a+1.y >= 234",
                "- $row.c >= -572",
                "$row.a - $row.b - $row.c = 0",
            ],
            &[1, 1, 1, 1, 1, 1, 1, -1],
        ),
        // First two pads plus row6 give via0-vss>=50+50+62=162. Rows3,4 carry it to
        // a.via2; row5 reversed identifies C48=d.via2, and rows7,8 add 269+229.
        // Subtract rows10,11 to cancel A and B. With -C>=-608: 0>=162+269+229-608=52.
        // Only factors5,10,11 are negative.
        (
            &[
                "a.o1.sd.collect.via0.y - $pad.a.o1.sd.collect.via0.m2.y0 >= 50",
                "$pad.a.vss.sd.collect.via0.m2.y1 - a.vss.sd.collect.via0.y >= 50",
                "a.o1.sd.collect.via1.y - a.o1.sd.collect.via0.y = 0",
                "a.o1.sd.collect.via2.y - a.o1.sd.collect.via1.y = 0",
                "via.C48.c+2.y - d.o1.sd.collect.via2.y = 0",
                "$pad.a.o1.sd.collect.via0.m2.y0 - $pad.a.vss.sd.collect.via0.m2.y1 >= 62",
                "a.vss.sd.collect.via0.y - $row.b >= 269",
                "via.C48.c+2.y >= 229",
                "- $row.c >= -608",
                "a.o1.sd.collect.via2.y + d.o1.sd.collect.via2.y - $row.a = 0",
                "$row.a - $row.b - $row.c = 0",
            ],
            &[1, 1, 1, 1, -1, 1, 1, 1, 1, -1, -1],
        ),
        // Rows1,3,8 give a.via0-vss>=32+32+28=92; row2 plus row9 give
        // vss-B>=32+228=260; row4 plus row10 give C48>=33+201=234. Telescope rows5,6
        // and reverse row7, then subtract rows12,13: 0>=92+260+234-572=14. All other
        // factors are 1.
        (
            &[
                "a.o1.sd.collect.via0.y - $pad.a.o1.sd.collect.via0.m1.y0 >= 32",
                "a.vss.sd.collect.via0.y - $pad.a.vss.sd.collect.via0.m1.y0 >= 32",
                "$pad.a.vss.sd.collect.via0.m1.y1 - a.vss.sd.collect.via0.y >= 32",
                "via.C48.c+2.y - $pad.via.C48.c+2.m3.y0 >= 33",
                "a.o1.sd.collect.via1.y - a.o1.sd.collect.via0.y = 0",
                "a.o1.sd.collect.via2.y - a.o1.sd.collect.via1.y = 0",
                "via.C48.c+2.y - d.o1.sd.collect.via2.y = 0",
                "$pad.a.o1.sd.collect.via0.m1.y0 - $pad.a.vss.sd.collect.via0.m1.y1 >= 28",
                "$pad.a.vss.sd.collect.via0.m1.y0 - $row.b >= 228",
                "$pad.via.C48.c+2.m3.y0 >= 201",
                "- $row.c >= -572",
                "a.o1.sd.collect.via2.y + d.o1.sd.collect.via2.y - $row.a = 0",
                "$row.a - $row.b - $row.c = 0",
            ],
            &[1, 1, 1, 1, 1, 1, -1, 1, 1, 1, 1, -1, -1],
        ),
    ];
    for (texts, factors) in cases {
        assert_eq!(certificate(&rows(texts)), Some(ints(factors)), "{texts:?}");
    }
}

#[test]
fn a_chain_of_83_rows_needs_factors_past_128_bits() {
    // x1 >= 1, each next x at least 3 times the last, and x82 <= 0: x1's
    // row is taken 3^81 times, past 2^127.
    let mut chain = vec![row(&[("x1", 1)], 1, None)];
    let names: Vec<String> = (1..=82).map(|i| format!("x{i}")).collect();
    for pair in names.windows(2) {
        chain.push(row(
            &[(pair[1].as_str(), 1), (pair[0].as_str(), -3)],
            0,
            None,
        ));
    }
    chain.push(row(&[("x82", 1)], i64::MIN, Some(0)));
    let mut factors: Vec<BigInt> = (0..82u32).map(|i| BigInt::from(3).pow(81 - i)).collect();
    factors.push(BigInt::from(-1));
    assert_eq!(factors[0].bits(), 129);
    assert_eq!(certificate(&chain), Some(factors));
    // The elimination's sum leaves out the rows past the box's top, so it
    // gives up.
    assert_eq!(in_the_box(&chain, BOX), None);
}

#[test]
fn elimination_counts_the_4096_cap_before_constructing_pairs() {
    assert_eq!(MOST_KEPT, 4096);
    // n copies of x>=0 and -x>=0, plus the two box bounds,
    // have n+1 positive and n+1 negative occurrences of x. Eliminating
    // the only variable constructs exactly (n+1)^2 constant inequalities.
    // This probes both sides of the cap without an explosive later step.
    for (copies, allowed) in [(63, true), (64, false)] {
        let input: Vec<_> = (0..copies)
            .flat_map(|_| [row(&[("x", 1)], 0, None), row(&[("x", -1)], 0, None)])
            .collect();
        let mut built = Vec::new();
        let measuring = AllocationMeasurement::start();
        let found = in_the_box_building(&input, BOX, &mut |count| {
            // Even a missing cap can construct at most 65^2 here, never
            // the millions of rows in a multi-variable counterexample.
            assert!(count <= 4096, "constructed past the cap: {count}");
            built.push(count);
        });
        drop(measuring);
        // A construction needs a contiguous Vec<Inequality>. No request
        // may exceed the space for 4096 of them, including when the cap
        // refuses the step without calling the post-construction callback.
        // The input has one variable, so even a broken guard cannot cause
        // a millions-row later elimination.
        assert!(LARGEST_ALLOCATION.load(Ordering::Relaxed) <= 4096 * size_of::<Inequality>());
        if allowed {
            // 64*64=4096, all constants <=0 because x=0 is feasible.
            assert_eq!(built, [64 * 64]);
            assert_eq!(found, Some(Boxed::Could));
        } else {
            // 65*65=4225 >4096: refuse before the construction callback.
            assert!(built.is_empty(), "no over-cap step may be materialized");
            assert_eq!(found, None);
        }
    }
}

#[test]
fn a_sum_proves_rows_only_without_a_variable_and_past_nothing() {
    let x_past_1 = row(&[("x", 1)], 1, None);
    let x_before_0 = row(&[("x", -1)], 0, None);
    assert!(proves(
        &[x_past_1.clone(), x_before_0.clone()],
        &ints(&[1, 1])
    ));
    // A factor of 0.
    assert!(!proves(
        &[x_past_1.clone(), x_before_0.clone()],
        &ints(&[1, 0])
    ));
    // A negative factor of a row without an upper bound.
    let x_past_0 = row(&[("x", 1)], 0, None);
    assert!(!proves(&[x_past_1.clone(), x_past_0], &ints(&[1, -1])));
    // A negative factor takes the upper bound: x >= 1 and x <= 0.
    let x_at_most_0 = row(&[("x", 1)], i64::MIN, Some(0));
    assert!(proves(
        &[x_past_1.clone(), x_at_most_0.clone()],
        &ints(&[1, -1])
    ));
    // Nothing in excess: x >= 0 and x <= 0.
    let x_at_least_0 = row(&[("x", 1)], 0, None);
    assert!(!proves(&[x_at_least_0, x_at_most_0], &ints(&[1, -1])));
    // A variable left over.
    let x_y_at_most_0 = row(&[("x", 1), ("y", 1)], i64::MIN, Some(0));
    assert!(!proves(&[x_past_1, x_y_at_most_0], &ints(&[1, -1])));
    // A name twice in a row, its coefficients added up.
    let twice = row(&[("x", 1), ("x", 1)], 1, None);
    assert!(proves(&[twice, x_before_0.clone()], &ints(&[1, 2])));
    // Factors past 64 bits.
    let three_x = row(&[("x", 3)], 1, None);
    let big = ints(&[1 << 70, 3 << 70]);
    assert!(proves(&[three_x, x_before_0], &big));
    // A row without terms needs its own excess.
    assert!(proves(&[row(&[], 1, None)], &ints(&[1])));
    assert!(!proves(&[row(&[], 0, None)], &ints(&[1])));
}

#[test]
fn a_sum_too_short_disproves_before_it_panics() {
    // A sum too short panics only once it has read the rows that have a
    // factor; a factor of 0 among those disproves first.
    let rows = [
        row(&[("x", 1)], 1, None),
        row(&[("x", -1)], 0, None),
        row(&[], 5, None),
    ];
    assert!(!proves(&rows, &ints(&[0, 1])));
}

#[test]
#[should_panic(expected = "a factor for each row")]
fn a_sum_too_short_panics() {
    let rows = [row(&[("x", 1)], 1, None), row(&[("x", -1)], 0, None)];
    proves(&rows, &ints(&[1]));
}

#[test]
fn a_vector_is_made_whole_with_its_signs() {
    let cases: [(Vec<BigRational>, &[i128]); 6] = [
        (fractions(&[(1, 2), (-1, 3)]), &[3, -2]),
        (fractions(&[(0, 1), (0, 1)]), &[0, 0]),
        (fractions(&[(4, 1), (6, 1)]), &[2, 3]),
        (fractions(&[(-4, 6)]), &[-1]),
        (Vec::new(), &[]),
        (fractions(&[(0, 1), (-3, 7)]), &[0, -1]),
    ];
    for (vector, expected) in cases {
        assert_eq!(whole(&vector), ints(expected), "{vector:?}");
    }
    let big = BigInt::from(1u128 << 80);
    let vector = [
        BigRational::new(big.clone(), 3.into()),
        BigRational::new(&big * BigInt::from(2), 9.into()),
    ];
    assert_eq!(whole(&vector), ints(&[3, 2]));
}

/// Vectors of fractions, as a matrix's rows or a basis.
type Vectors = Vec<Vec<BigRational>>;

#[test]
fn null_space_basis_handles_empty_full_rank_and_dependent_rows() {
    let column = |values: &[(i64, i64)]| fractions(values);
    let cases: [(Vectors, usize, Vectors); 7] = [
        (
            vec![
                column(&[(1, 1), (1, 1), (0, 1)]),
                column(&[(0, 1), (1, 1), (1, 1)]),
            ],
            3,
            vec![column(&[(1, 1), (-1, 1), (1, 1)])],
        ),
        // Of no constraint, every vector: a basis vector for each column.
        (
            vec![column(&[(0, 1), (0, 1)]), column(&[(0, 1), (0, 1)])],
            2,
            vec![column(&[(1, 1), (0, 1)]), column(&[(0, 1), (1, 1)])],
        ),
        (
            Vec::new(),
            2,
            vec![column(&[(1, 1), (0, 1)]), column(&[(0, 1), (1, 1)])],
        ),
        (Vec::new(), 0, Vec::new()),
        // A pivot below the first row, swapped up; of full rank, nothing.
        (
            vec![column(&[(0, 1), (1, 1)]), column(&[(1, 1), (0, 1)])],
            2,
            Vec::new(),
        ),
        (
            vec![
                column(&[(0, 1), (2, 1), (4, 1)]),
                column(&[(3, 1), (0, 1), (1, 2)]),
            ],
            3,
            vec![column(&[(-1, 6), (-2, 1), (1, 1)])],
        ),
        // Rows that others add up to.
        (
            vec![
                column(&[(1, 1), (2, 1)]),
                column(&[(2, 1), (4, 1)]),
                column(&[(3, 1), (6, 1)]),
            ],
            2,
            vec![column(&[(-2, 1), (1, 1)])],
        ),
    ];
    for (columns, width, expected) in cases {
        assert_eq!(null_space(&columns, width), expected, "{columns:?}");
    }
}

#[test]
fn a_certificate_is_one_sum_that_proves() {
    // No rows, and rows of full rank: no sum.
    assert_eq!(certificate::<String>(&[]), None);
    assert_eq!(certificate(&rows(&["x >= 1", "y >= 1"])), None);
    // x >= 0 and -x >= 0 add up to nothing, but need nothing.
    assert_eq!(certificate(&rows(&["x >= 0", "- x >= 0"])), None);
    // x >= 0 and x <= -1: the null space's vector proves where the rows
    // come in this order, and its negation in the other.
    let at_least = row(&[("x", 1)], 0, None);
    let at_most = row(&[("x", 1)], i64::MIN, Some(-1));
    assert_eq!(
        certificate(&[at_least.clone(), at_most.clone()]),
        Some(ints(&[1, -1]))
    );
    assert_eq!(certificate(&[at_most, at_least]), Some(ints(&[-1, 1])));
    // A row without terms, past 0.
    assert_eq!(certificate(&[row(&[], 1, None)]), Some(ints(&[1])));
    // Rows that can't hold, one of which isn't needed: their null space has
    // two dimensions.
    let more = rows(&["x + y >= 3", "- x >= -1", "- y >= -1", "x - y = 0"]);
    assert_eq!(certificate(&more), None);
}

#[test]
fn the_elimination_tells_rows_that_could_hold_from_a_sum() {
    // No rows hold.
    assert_eq!(in_the_box::<String>(&[], BOX), Some(Boxed::Could));
    // A row without terms, past 0, before any elimination.
    assert_eq!(
        in_the_box(&[row(&[], 1, None)], BOX),
        sum(vec![Taken::Row(0)], &[1])
    );
    // Its sum leaves out the other row.
    assert_eq!(
        in_the_box(&[row(&[], 1, None), row(&[("x", 1)], 0, None)], BOX),
        None
    );
    assert_eq!(
        in_the_box(&rows(&["x >= 0", "- x >= 1"]), BOX),
        sum(vec![Taken::Row(0), Taken::Row(1)], &[1, 1])
    );
    assert_eq!(
        in_the_box(&rows(&["x + y >= 1", "- x - y >= 1"]), BOX),
        sum(vec![Taken::Row(0), Taken::Row(1)], &[1, 1])
    );
    // Past the box of two variables: both of their bounds, by their names.
    assert_eq!(
        in_the_box(&rows(&["x + y >= 4294967297"]), BOX),
        sum(vec![Taken::Row(0), boxed("x"), boxed("y")], &[1, -1, -1])
    );
    // A row of a lower bound past its upper: its two bounds add up to a
    // contradiction that counts it 0 times, which leaves it out.
    assert_eq!(in_the_box(&[row(&[("x", 1)], 1, Some(0))], BOX), None);
    // Terms that cancel.
    assert_eq!(
        in_the_box(&rows(&["x - x >= 1"]), BOX),
        sum(vec![Taken::Row(0)], &[1])
    );
    assert_eq!(in_the_box(&rows(&["x - x >= 0"]), BOX), Some(Boxed::Could));
    assert_eq!(
        in_the_box(&[row(&[("x", 3), ("y", -3)], 1, Some(2))], BOX),
        Some(Boxed::Could)
    );
}
