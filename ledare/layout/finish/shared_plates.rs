// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check of a PDK's cap on the top plate over one merged bottom plate of
//! MIM capacitors (`CapacitorLayout.shared_plate`, gf180mcuD's MIMTM.11),
//! which the drawing program's `finish` runs on every cell where the
//! descriptor states one, over the cell's own shapes and its placed cells'
//! at any depth (draw/finishing_checks.rs; decisions/layout_library.md, "A
//! layout's merged bottom plates hold no more top plate than its PDK's rule
//! allows, ...").
//!
//! It measures as the PDK's deck does (GF180MCU's mim_b.rb, MIMTM.11): the
//! bottom plate's metal merged, its shapes joined where they overlap, abut
//! or meet at a corner alone, as KLayout merges a layer; and of each piece,
//! the area of the top plate's layer, merged, that stands over the piece,
//! refused only past the limit, the limit itself allowed.

use geometry::{Rect, union_area};

/// A shape of a finished cell, flat, as `Cell.flat` gives it: the path of
/// the instance that it is in, "" for the cell's own, the name of the cell
/// that draws it, "" for the cell's own, its layer and its rectangle where
/// it stands.
#[derive(Clone, Copy, Debug)]
pub struct Flat<'a> {
    pub path: &'a str,
    pub cell: &'a str,
    pub layer: &'a str,
    pub rect: Rect,
}

/// A MIM capacitor's plates and the cap on its merged bottom plate
/// (`CapacitorLayout.plate`, `.bottom` and `.shared_plate`): the top
/// plate's layer, the bottom plate's, the rule's name, as the deck reports
/// it, and the most top plate on one piece of the bottom plate's metal, in
/// nm^2.
#[derive(Clone, Copy, Debug)]
pub struct Limit<'a> {
    pub plate: &'a str,
    pub bottom: &'a str,
    pub rule: &'a str,
    pub area_nm2: i64,
}

/// `rects`' indices grouped by meeting, transitively, as KLayout merges a
/// layer: rectangles that share area, a stretch of edge or a corner alone
/// (`Rect::meets`) are one piece. Each group in the order of its indices,
/// the groups in the order of their first. Its work is a sort and the pairs
/// whose spans in x meet.
pub fn pieces(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut order: Vec<usize> = (0..rects.len()).collect();
    order.sort_by_key(|&i| rects[i].x0);
    for (k, &i) in order.iter().enumerate() {
        let a = &rects[i];
        for &j in &order[k + 1..] {
            if rects[j].x0 > a.x1 {
                break;
            }
            if a.meets(&rects[j]) {
                let (root, other) = (find(&mut parent, i), find(&mut parent, j));
                parent[root] = other;
            }
        }
    }
    let mut group_of = vec![usize::MAX; rects.len()];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..rects.len() {
        let root = find(&mut parent, i);
        if group_of[root] == usize::MAX {
            group_of[root] = groups.len();
            groups.push(Vec::new());
        }
        groups[group_of[root]].push(i);
    }
    groups
}

/// An area in nm^2 in um^2, exactly: its whole um^2 and, where there are
/// any, its decimals without the zeros that end them; one past 128 bits,
/// None, in words.
pub fn um2(nm2: Option<i128>) -> String {
    let Some(nm2) = nm2 else {
        return "an area past 128 bits of nm^2".to_string();
    };
    let (whole, part) = (nm2 / 1_000_000, (nm2 % 1_000_000).abs());
    if part == 0 {
        return format!("{whole} um^2");
    }
    let decimals = format!("{part:06}");
    format!("{whole}.{} um^2", decimals.trim_end_matches('0'))
}

/// Where `a` and `b` overlap, which they do.
fn intersection(a: &Rect, b: &Rect) -> Rect {
    Rect::new(
        a.x0.max(b.x0),
        a.y0.max(b.y0),
        a.x1.min(b.x1),
        a.y1.min(b.y1),
    )
}

/// Each piece of a capacitor's bottom plate's metal in `shapes` whose top
/// plate, the merged area of the top plate's layer over the piece, passes
/// its limit, of `limits`: in words of the piece's layer and box, the area
/// of top plate over it, the limit and its rule, and each instance's
/// coverage of the piece, the cell's own too, which may overlap another's,
/// so that a reader finds the capacitors and blocks that the piece joins.
/// Where one instance's coverage alone passes the limit, keeping plates
/// apart can't help, and the words ask for that top plate smaller or its
/// bottom plate split; else for the plates kept apart. A piece holds only
/// the part of a top plate that stands over it, as the deck measures the
/// top plate's layer within the piece, and an area past 128 bits passes any
/// limit. Nothing where `shapes` hold no top plate.
pub fn overloaded(shapes: &[Flat<'_>], limits: &[Limit<'_>]) -> Vec<String> {
    let mut problems = Vec::new();
    for limit in limits {
        let tops: Vec<&Flat<'_>> = shapes.iter().filter(|s| s.layer == limit.plate).collect();
        if tops.is_empty() {
            continue;
        }
        let rects: Vec<Rect> = shapes
            .iter()
            .filter(|s| s.layer == limit.bottom)
            .map(|s| s.rect)
            .collect();
        let groups = pieces(&rects);
        let mut piece_of = vec![0; rects.len()];
        for (g, group) in groups.iter().enumerate() {
            for &i in group {
                piece_of[i] = g;
            }
        }
        // Each piece's parts of the top plates over it, each with its top
        // plate's place in `tops`, found among the bottom plate's shapes
        // that start left of the top plate's right edge.
        let mut over: Vec<Vec<(usize, Rect)>> = vec![Vec::new(); groups.len()];
        let mut order: Vec<usize> = (0..rects.len()).collect();
        order.sort_by_key(|&i| rects[i].x0);
        for (t, top) in tops.iter().enumerate() {
            let before = order.partition_point(|&i| rects[i].x0 < top.rect.x1);
            for &i in &order[..before] {
                if rects[i].overlaps(&top.rect) {
                    over[piece_of[i]].push((t, intersection(&rects[i], &top.rect)));
                }
            }
        }
        for (g, parts) in over.iter().enumerate() {
            if parts.is_empty() {
                continue;
            }
            let all: Vec<Rect> = parts.iter().map(|(_, r)| *r).collect();
            let total = union_area(&all);
            if total.is_some_and(|a| a <= i128::from(limit.area_nm2)) {
                continue;
            }
            // Whose top plates stand over the piece, in the order of the
            // shapes, each with its part of the area.
            let mut owners: Vec<(&str, &str)> = Vec::new();
            for (t, _) in parts {
                let owner = (tops[*t].path, tops[*t].cell);
                if !owners.contains(&owner) {
                    owners.push(owner);
                }
            }
            let most = i128::from(limit.area_nm2);
            // Each owner's words, its coverage, and whether that alone passes
            // the limit.
            let covered: Vec<(String, Option<i128>)> = owners
                .iter()
                .map(|&owner| {
                    let theirs: Vec<Rect> = parts
                        .iter()
                        .filter(|(t, _)| (tops[*t].path, tops[*t].cell) == owner)
                        .map(|(_, r)| *r)
                        .collect();
                    let whose = match owner {
                        ("", _) => "the cell's own".to_string(),
                        (path, cell) => format!("{path} ({cell})"),
                    };
                    (whose, union_area(&theirs))
                })
                .collect();
            let said: Vec<String> = covered
                .iter()
                .map(|(whose, area)| format!("{} of {whose}", um2(*area)))
                .collect();
            let alone = covered
                .iter()
                .find(|(_, area)| area.is_none_or(|a| a > most));
            let fix = match alone {
                Some((whose, _)) => format!(
                    "the top plate of {whose} over it alone passes the limit: make that top \
                     plate smaller, or split its bottom plate into pieces that hold no more"
                ),
                None => format!(
                    "keep their bottom plates apart on {}, joined on another metal",
                    limit.bottom
                ),
            };
            let bbox =
                Rect::bounding(groups[g].iter().map(|&i| rects[i])).expect("a piece has a shape");
            problems.push(format!(
                "{bottom} at {bbox}, one piece of MIM capacitors' bottom plates' metal, holds \
                 {total} of top plate ({plate}), past the {limit} that {rule} allows on one \
                 merged bottom plate; each instance's coverage of it, which may overlap \
                 another's: {owners}; {fix}",
                bottom = limit.bottom,
                total = um2(total),
                plate = limit.plate,
                limit = um2(Some(most)),
                rule = limit.rule,
                owners = joined(&said),
            ));
        }
    }
    problems
}

/// `items` joined as a list in words: "a", "a and b", "a, b and c".
pub fn joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "shared_plates_tests.rs"]
mod tests;
