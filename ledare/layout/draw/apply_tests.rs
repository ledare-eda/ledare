// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An origin compared as `_Origin.matches` compared it, in its order, each
//! part only where those before it are the same. `apply`'s steps over the
//! drawing program's cells file's `Geometry` message, the program's own
//! `CellWrites`, are tested where the program writes them (applied.rs).

use super::*;

/// A comparison that counts each part that it compares, the rows by
/// identity (equal numbers), the drawing and the statements by value, a
/// statement of -1 failing, as Python's `==` may raise.
#[derive(Default)]
struct Counted {
    rows: usize,
    drawings: usize,
    statements: usize,
}

impl Compare<i64, Vec<i64>> for Counted {
    type Error = &'static str;

    fn same_rows(&mut self, a: &i64, b: &i64) -> bool {
        self.rows += 1;
        a == b
    }

    fn same_drawing(&mut self, a: &Vec<i64>, b: &Vec<i64>) -> Result<bool, &'static str> {
        self.drawings += 1;
        Ok(a == b)
    }

    fn same_statement(&mut self, a: &i64, b: &i64) -> Result<bool, &'static str> {
        self.statements += 1;
        if *a < 0 || *b < 0 {
            return Err("raised");
        }
        Ok(a == b)
    }
}

fn origin() -> Origin<i64, Vec<i64>> {
    Origin {
        layout: 7,
        rows: Some(1),
        drawing: vec![1, 2, 3],
        stated: vec![10, 11],
        abutting: [Edge::Top].into_iter().collect(),
        positions: vec![("a".into(), 100)],
        frozen: false,
        lowerings: 2,
    }
}

/// The same state matches, each part compared once; any part changed
/// refuses.
#[test]
fn an_origin_matches_its_state_alone() {
    let read = origin();
    let mut counted = Counted::default();
    assert_eq!(read.matches(&origin(), &mut counted), Ok(true));
    assert_eq!(
        (counted.rows, counted.drawings, counted.statements),
        (1, 1, 2)
    );
    type Change = fn(&mut Origin<i64, Vec<i64>>);
    let changes: Vec<Change> = vec![
        |o| o.layout = 8,
        |o| o.rows = Some(2),
        |o| o.rows = None,
        |o| o.drawing.push(4),
        |o| o.stated.push(12),
        |o| o.stated[1] = 12,
        |o| o.abutting.clear(),
        |o| o.positions[0].1 = 200,
        |o| o.frozen = true,
        |o| o.lowerings = 3,
    ];
    for (k, change) in changes.into_iter().enumerate() {
        let mut now = origin();
        change(&mut now);
        assert_eq!(
            read.matches(&now, &mut Counted::default()),
            Ok(false),
            "{k}"
        );
    }
}

/// As Python compared the tuple of them: the rows first, none of the rest
/// compared where they differ; the drawing only where the layout is the
/// same; the statements that both hold, in turn, then their counts, as
/// CPython compares tuples, so that a comparison that fails fails the
/// whole even where their counts differ (Sol's review of !1275).
#[test]
fn an_origin_compares_in_pythons_order() {
    let read = origin();
    let mut counted = Counted::default();
    let mut now = origin();
    now.rows = Some(2);
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.drawings, counted.statements), (0, 0));
    let mut counted = Counted::default();
    let mut now = origin();
    now.layout = 8;
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.rows, counted.drawings), (1, 0));
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated.push(12);
    assert_eq!(read.matches(&now, &mut counted), Ok(false));
    assert_eq!((counted.drawings, counted.statements), (1, 2));
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated[1] = -1;
    assert_eq!(read.matches(&now, &mut counted), Err("raised"));
    assert_eq!(counted.statements, 2);
    let mut counted = Counted::default();
    let mut now = origin();
    now.stated[1] = -1;
    now.stated.push(12);
    assert_eq!(read.matches(&now, &mut counted), Err("raised"));
    assert_eq!(counted.statements, 2);
}
