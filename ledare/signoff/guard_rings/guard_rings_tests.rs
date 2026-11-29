// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guard rings' metal, contacts and refusals on shapes made up for
//! them, and the work that a side of many feeds and a column of many rows
//! cost. guard_rings_fixtures_test holds the rest, on cells that the rows
//! draw.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn shape(layer: &str, rect: Rect, net: &str) -> Shape {
    Shape {
        layer: layer.to_owned(),
        rect,
        net: net.to_owned(),
    }
}

/// A PDK as the tests ask it: its rules by name, those refused absent,
/// and a contact's fit counted as primitives.py's `cuts` counts one of
/// positive sizes, with no array rule.
struct TestPdk {
    rules: std::collections::HashMap<&'static str, Vec<i128>>,
}

impl Pdk for TestPdk {
    fn rule(&mut self, name: &str) -> Result<Vec<i128>, Error> {
        self.rules.get(name).cloned().ok_or(Error::Raised)
    }

    fn fit(&mut self, region: &Rect, space: Option<i128>) -> Result<i128, Error> {
        let c = self.rule("cut contact")?;
        let space = space.unwrap_or(c[1]);
        let (w, h) = region.spans();
        let count = |length: i128| ((length + space) / (c[0] + space)).max(1);
        Ok(count(w) * count(h))
    }
}

/// A contact 200 nm square, 200 apart, enclosed 100 by a tap, a column's
/// gap to its rows' 300.
fn pdk() -> TestPdk {
    TestPdk {
        rules: [
            ("enclosure tap contact", vec![100, 100]),
            ("cut contact", vec![200, 200]),
            ("ring space 1", vec![]),
            ("ring gap 1", vec![300]),
        ]
        .into_iter()
        .collect(),
    }
}

/// A ring whose left column is 1 um wide and `height` high.
fn ring(height: i64) -> Ring {
    Ring {
        net: "vss".to_owned(),
        well: false,
        top: rect(0, height - 1000, 10_000, height),
        bottom: rect(0, 0, 10_000, 1000),
        left: rect(0, 0, 1000, height),
        right: rect(9000, 0, 10_000, height),
        contact_rows: 1,
    }
}

/// A rail along a side, and a feed of its net crossing it: three
/// stretches, the feed's band where it crosses.
#[test]
fn a_feed_across_a_rail_is_a_stretch_of_its_own() {
    let tap = rect(0, 0, 10_000, 1000);
    let own = [rect(0, 0, 10_000, 1000), rect(4000, -3000, 5000, 3000)];
    let bands = metal(&tap, true, &own, &[]).unwrap();
    assert_eq!(
        bands,
        [
            rect(0, 0, 4000, 1000),
            rect(4000, -3000, 5000, 3000),
            rect(5000, 0, 10_000, 1000),
        ]
    );
    assert_eq!(metal(&tap, true, &own[1..], &[]), None);
}

/// A tap row's region that its enclosure empties is refused as the
/// Python's `Rect` refused it: by its edges, for the Python to make again.
#[test]
fn an_emptied_region_is_given_back() {
    let mut thin = ring(10_000);
    thin.top = rect(0, 9900, 10_000, 10_000);
    assert_eq!(
        contacts(&mut pdk(), &thin, &[]),
        Err(Error::Made([100, 10_000, 9900, 9900]))
    );
    let mut unread = pdk();
    unread.rules.remove("enclosure tap contact");
    assert_eq!(
        contacts(&mut unread, &ring(10_000), &[]),
        Err(Error::Raised)
    );
}

/// A side crossed by a thousand feeds of its net: each stretch reads the
/// metal that covers it, the rail and a feed, where the Python held each
/// stretch to every shape over the side, two million.
#[test]
fn a_sides_stops_read_their_own_metal() {
    let n: i64 = 1000;
    let tap = rect(0, 0, n * 1000, 1000);
    let mut own = vec![tap];
    own.extend((0..n).map(|i| rect(i * 1000 + 100, -5000, i * 1000 + 200, 5000)));
    COUNT.with(|c| c.set(0));
    let bands = metal(&tap, true, &own, &[]).unwrap();
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(bands.len(), 2 * n as usize + 1);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 8 * n as usize, "read {read}");
}

/// A column crossed by a thousand tap rows of the ring's net, each with a
/// contact: each span reads its rows' contacts, where the Python held
/// each span to every contact, two million.
#[test]
fn a_columns_rows_read_their_own_contacts() {
    let n: i64 = 1000;
    let height = n * 2000 + 2000;
    let mut shapes = Vec::new();
    for i in 0..n {
        let y = 1000 + i * 2000;
        shapes.push(shape("tap", rect(-1000, y, 5000, y + 500), "vss"));
        shapes.push(shape("contact", rect(2000, y + 150, 2200, y + 350), "vss"));
    }
    COUNT.with(|c| c.set(0));
    let found = contacts(&mut pdk(), &ring(height), &shapes).unwrap();
    let read = COUNT.with(std::cell::Cell::get);
    // The column's 999 spans, each without a contact, room for many.
    assert_eq!(found[2].0, "left");
    assert_eq!(found[2].1, 0);
    assert!(found[2].2 > 0);
    // Each span reads its two rows' contacts, one each, and none between.
    assert_eq!(read, 2 * (n as usize - 1));
}

/// A column crossed by a thousand tap rows' rails, its footprints, and its
/// own metal along it: each stretch finds whether a footprint holds it by
/// a search, where the Python held each to every footprint, a million.
#[test]
fn a_stretch_finds_its_footprint_by_a_search() {
    let n: i64 = 1000;
    let tap = rect(0, 0, 1000, n * 2000);
    let outside: Vec<(i128, i128)> = (0..n)
        .map(|i| (i128::from(i * 2000), i128::from(i * 2000 + 500)))
        .collect();
    COUNT.with(|c| c.set(0));
    let bands = metal(&tap, false, &[tap], &outside).unwrap();
    let read = COUNT.with(std::cell::Cell::get);
    assert_eq!(bands.len(), n as usize);
    assert!(read >= 2 * n as usize, "read {read}");
    assert!(read <= 6 * n as usize, "read {read}");
}

/// Two implants' enclosures of 2^62 each, whose sum passes 64 bits, read in
/// 128 as Python's ints held it: no room beside the ring, and no panic.
#[test]
fn enclosures_past_64_bits_are_summed_wide() {
    let mut wide = pdk();
    for name in ["enclosure nplus diff", "enclosure pplus tap"] {
        wide.rules.insert(name, vec![1 << 62]);
    }
    wide.rules.insert("space tap diff", vec![0]);
    wide.rules.insert("space nwell tap", vec![0]);
    let shapes = [shape("diff", rect(20_000, 0, 21_000, 1000), "d")];
    let found = rooms(
        &mut wide,
        &ring(10_000),
        &shapes,
        &rect(-5000, -5000, 15_000, 15_000),
    );
    assert!(found.is_ok());
}

/// Three hundred bands along a side, each a strip's, under three hundred
/// other nets' m1 that block every strip: each strip reads its first
/// blocker and is done, the sweep's steps a few logarithms of each, where
/// a sweep that read every pair took 177,273.
#[test]
fn a_blocked_strip_reads_no_more_blockers() {
    let n: i64 = 300;
    let mut tall = ring(10_000);
    tall.top = rect(0, 150, 20 * n + 60, 180);
    tall.right = rect(20 * n + 30, 0, 20 * n + 60, 180);
    let mut shapes = vec![shape("m1", tall.top, "vss")];
    for i in 0..n {
        shapes.push(shape("m1", rect(30 + 20 * i, 150, 40 + 20 * i, 182), "vss"));
        shapes.push(shape("m1", rect(0, 192, 20 * n + 60, 200 + i), "other"));
    }
    let mut wide = pdk();
    wide.rules.insert("width m1", vec![10]);
    wide.rules.insert("space m1", vec![20]);
    COUNT.with(|c| c.set(0));
    let found = widths(
        &mut wide,
        &tall,
        &shapes,
        &rect(0, 0, 20 * n + 60, 200),
        &[],
    );
    let read = COUNT.with(std::cell::Cell::get);
    assert!(found.is_ok());
    assert!(read >= n as usize, "read {read}");
    assert!(read <= 120 * n as usize, "read {read}");
}
