//! What the Python tests, which test the crate through placed.py,
//! facing.py and native_ports.py, don't reach: the gaps' words, and
//! `adjacent`'s and `aligned`'s answers and errors where their rows hold
//! what no placement gives.

use super::*;

#[test]
fn gaps_format_pinned_and_minimum_distances() {
    assert_eq!(Gap::Pinned(0).to_string(), "0");
    assert_eq!(Gap::Pinned(-5).to_string(), "-5");
    assert_eq!(Gap::AtLeast(0).to_string(), "auto");
    assert_eq!(Gap::AtLeast(250).to_string(), "at_least(250)");
}

#[test]
fn adjacent_rows_are_two_neighbours_of_one_frame() {
    let none: [&str; 0] = [];
    assert_eq!(adjacent(&none), vec![]);
    assert_eq!(adjacent(&[""]), vec![]);
    assert_eq!(adjacent(&["", "", ""]), vec![(0, 1), (1, 2)]);
    assert_eq!(
        adjacent(&["a", "a", "b", "b", "b", "a"]),
        vec![(0, 1), (2, 3), (3, 4)]
    );
}

#[test]
fn aligned_rows_by_frame() {
    let frames = ["a", "b"];
    let rows = ["a", "a", "b", "b", "b"];
    let names = ["t", "u", "v", "w", "x"];
    let at = |align: Option<&Align>| aligned(&frames, &rows, &names, align);
    assert_eq!(at(Some(&Align::Top)), Ok(vec![0, 2]));
    assert_eq!(at(Some(&Align::Bottom)), Ok(vec![1, 4]));
    let named = Align::Named(vec!["u".into(), "w".into()]);
    assert_eq!(at(Some(&named)), Ok(vec![1, 3]));
    let none: [&str; 0] = [];
    assert_eq!(aligned(&none, &rows, &names, None), Ok(vec![]));
}

#[test]
fn alignment_refuses_missing_rows_and_wrong_row_counts() {
    let rows = ["a", "a"];
    let names = ["t", "u"];
    assert_eq!(
        aligned(&["a", "b"], &rows, &names, Some(&Align::Top)),
        Err(Unaligned::NoRows("b".into()))
    );
    assert_eq!(aligned(&["a"], &rows, &names, None), Err(Unaligned::Index));
    let named = Align::Named(vec!["v".into()]);
    assert_eq!(
        aligned(&["a"], &rows, &names, Some(&named)),
        Err(Unaligned::Unnamed)
    );
}
