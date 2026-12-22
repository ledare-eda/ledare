// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Stick's `max_centre_distance` of two labelled joins, held up and down by the
//! graph's distance across y (decisions/routing.md, "`max_centre_distance(a, b,
//! length)` of two labelled joins holds their points at most a length apart
//! up and down, ..."), each fixture lowered on both PDKs through production
//! `draw_lowering::lowered`: a join on a track that its net's other joins
//! pull away from a rail's via, drawn free and held near it; a bound that
//! the free drawing meets, which draws the same cell; one nearer than the
//! rows allow, the solve's conflict naming the statement; two joins of two
//! frames; a bound that only a wider gap between the rows meets, which a
//! free gap widens to and a pinned one's room names; one that only a
//! narrower gap meets, a conflict whatever the gaps; and a correspondence
//! that carries the bound to the joins' images.

use std::collections::BTreeMap;

use lowering_rust_proto::ledare::lowering;

use crate::{LoweredFixture, PDKS};

fn ok_lower(fixture: &str, pdk: &str) -> LoweredFixture {
    LoweredFixture::lower(fixture, pdk, false).unwrap_or_else(|err| {
        panic!(
            "{fixture} ({pdk}) unexpectedly refused:\n{}",
            err.refusal.failure.said()
        )
    })
}

/// The refusal's words of `fixture` on `pdk`, which must be refused.
fn refused(fixture: &str, pdk: &str) -> (String, Box<crate::LoweringFailed>) {
    let err = LoweredFixture::lower(fixture, pdk, false)
        .err()
        .unwrap_or_else(|| panic!("{fixture} ({pdk}) must be refused"));
    (err.refusal.failure.said(), err)
}

/// How far apart up and down `f` draws the points of `a` and `b`.
fn apart(f: &LoweredFixture, a: &str, b: &str) -> i64 {
    let at = f.points();
    (at[a].1 - at[b].1).abs()
}

/// The shapes that `f` draws, each by its layer, its rectangle and its
/// net, sorted.
fn shapes(f: &LoweredFixture) -> Vec<(String, i64, i64, i64, i64, String)> {
    let mut found: Vec<_> = f
        .drawn
        .shapes
        .iter()
        .map(|o| {
            let s = o.shape.as_option().expect("shape");
            let r = cell_tree::rect(s.rect.as_option());
            (s.layer.clone(), r.x0, r.y0, r.x1, r.y1, s.net.clone())
        })
        .collect();
    found.sort();
    found
}

/// The gap between the rows `upper` and `lower` as `f` places them, from
/// the lower one's envelope's top to the upper one's bottom.
fn gap(f: &LoweredFixture, upper: &str, lower: &str) -> i64 {
    let rows = &f.rows.rows.as_option().expect("the rows").rows;
    let at = |name: &str| {
        rows.iter()
            .find(|r| r.name == name)
            .and_then(|r| r.envelope.as_option())
            .unwrap_or_else(|| panic!("{name}'s envelope"))
            .clone()
    };
    at(upper).y0 - at(lower).y1
}

/// The rows of the conflict that `err`'s lowering refused with.
fn conflict_rows(err: &crate::LoweringFailed) -> Vec<lowering::ConflictRow> {
    let refusal = err
        .refusal
        .lowering
        .as_deref()
        .expect("a structured lowering refusal");
    let failure = refusal.failure.as_ref().expect("a structured failure");
    let Some(lowering::failure::Failure::Conflict(cf)) = &failure.failure else {
        panic!("a conflict: {failure:?}");
    };
    cf.conflict.as_option().expect("its rows").rows.clone()
}

pub fn run_a_max_centre_distance_holds_a_join_on_a_track_near_a_rails_via() {
    // The tail wire's join stands where the pair's contacts above pull it,
    // near the pair, 5115 nm above the ground rail's via on gf180mcuD and
    // 4865 on sky130A, the row between them; held at most `most` from it,
    // nearer than that and further than the least that the row lets it
    // stand, 2490 and 1660 nm, the join stands within the bound, the pair's
    // gap pinned wide enough for the track to stand anywhere in it.
    for (pdk, most) in [("gf180mcuD", 3500), ("sky130A", 2500)] {
        let free = ok_lower("max_centre_distance_joins_none", pdk);
        assert!(free.graph.distances.is_empty(), "{pdk}");
        let held = ok_lower("max_centre_distance_joins", pdk);
        let [d] = held.graph.distances.as_slice() else {
            panic!("{pdk}: one distance, {:?}", held.graph.distances);
        };
        assert!(d.across_y, "{pdk}");
        assert_eq!(
            (d.first.as_str(), d.second.as_str(), d.most),
            ("tail_join", "ground_join", most),
            "{pdk}"
        );
        let unheld = apart(&free, "tail_join", "ground_join");
        assert!(unheld > most, "{pdk}: free {unheld}");
        let within = apart(&held, "tail_join", "ground_join");
        assert!(within <= most, "{pdk}: held {within}");
        // It moves the join up and down alone: its x where it stood.
        assert_eq!(
            free.points()["tail_join"].0,
            held.points()["tail_join"].0,
            "{pdk}"
        );
    }
}

pub fn run_a_max_centre_distance_of_joins_that_the_layout_meets_draws_the_same_cell() {
    // The best of a set is the best of any part of it that holds it.
    for pdk in PDKS {
        let free = ok_lower("max_centre_distance_joins_none", pdk);
        let loose = ok_lower("max_centre_distance_joins_loose", pdk);
        assert_eq!(loose.graph.distances.len(), 1, "{pdk}");
        let free_points: BTreeMap<&str, (i64, i64)> = free.points().into_iter().collect();
        let loose_points: BTreeMap<&str, (i64, i64)> = loose.points().into_iter().collect();
        assert_eq!(free_points, loose_points, "{pdk}");
        assert_eq!(shapes(&free), shapes(&loose), "{pdk}");
    }
}

pub fn run_a_max_centre_distance_of_joins_that_cant_hold_is_the_solves_conflict_naming_it() {
    // 200 nm up and down from the ground rail's via, the join would stand
    // inside the row between them, below the track's written order against
    // it: the solve's conflict, whose rows name the statement, its reason
    // saying "below".
    for pdk in PDKS {
        let (said, err) = refused("max_centre_distance_joins_conflict", pdk);
        let label = "max_centre_distance(tail_join, ground_join, 200, why = \"nearer than the row between \
                     them allows\")";
        let rows = conflict_rows(&err);
        assert!(
            rows.iter()
                .any(|r| r.reason.starts_with(label) && r.reason.contains(" nm below ")),
            "{pdk}: {rows:?}"
        );
        assert!(said.contains(label), "{pdk}: {said}");
    }
}

pub fn run_a_max_centre_distance_holds_a_join_near_the_next_frames_rail() {
    // The join on frame left's track, which the pair's contacts pull up,
    // and the via on frame right's axis rail, held at most 500 nm apart up
    // and down: the bound relates the two frames' heights, which the one
    // solve places, aligned at their tops, every gap pinned.
    for pdk in PDKS {
        let free = ok_lower("max_centre_distance_joins_frames_none", pdk);
        let unheld = apart(&free, "tail_join", "axis_join");
        assert!(unheld > 500, "{pdk}: free {unheld}");
        let held = ok_lower("max_centre_distance_joins_frames", pdk);
        assert!(held.graph.distances[0].across_y, "{pdk}");
        let within = apart(&held, "tail_join", "axis_join");
        assert!(within <= 500, "{pdk}: held {within}");
    }
}

pub fn run_a_max_centre_distance_that_only_a_wider_gap_meets_widens_a_free_one_and_names_a_pinned_one()
 {
    // The next frame's axis rail stands 5 um below its top row; the join,
    // on a track above the lower row, can't stand near it unless the gap
    // between its frame's two rows widens, the gap above them pinned. Free,
    // the lowering widens it, and draws the join within the bound; pinned
    // at 1.5 um, the lowering fails, its room naming the pinned gap at the
    // least that it needs, 5040 nm on gf180mcuD and 4885 on sky130A, no
    // wider than the free one draws, which its objective
    // widens further: the room's solve holds the distance as the lowering's
    // does.
    for pdk in PDKS {
        let wider = ok_lower("max_centre_distance_joins_wider_free", pdk);
        let within = apart(&wider, "tail_join", "axis_join");
        assert!(within <= 500, "{pdk}: held {within}");
        let widened = gap(&wider, "pair", "low");
        assert!(widened > 1500, "{pdk}: {widened}");
        let (said, _) = refused("max_centre_distance_joins_wider_pinned", pdk);
        let marker = " nm at the least (placed 1500)";
        let end = said
            .find(marker)
            .unwrap_or_else(|| panic!("{pdk}: a room: {said}"));
        let start = said[..end].rfind(' ').expect("the least") + 1;
        let least: i64 = said[start..end].parse().expect("a number");
        assert!(
            said[..start].ends_with(
                "exact_gap(pair, low, 1500, why = \"a gap pinned narrower than the bound \
                 needs\"): "
            ),
            "{pdk}: {said}"
        );
        assert!(least <= widened, "{pdk}: {least} {widened}");
        // The room is the least: pinned at it, the gap draws, the join within
        // the bound; a grid step short, it fails again, naming the same room.
        let room = ok_lower("max_centre_distance_joins_wider_room", pdk);
        assert_eq!(gap(&room, "pair", "low"), least, "{pdk}");
        let within = apart(&room, "tail_join", "axis_join");
        assert!(within <= 500, "{pdk}: at the room {within}");
        let (short, _) = refused("max_centre_distance_joins_wider_short", pdk);
        assert!(
            short.contains(&format!(" {least} nm at the least (placed {})", least - 5)),
            "{pdk}: {short}"
        );
    }
}

pub fn run_a_max_centre_distance_that_only_a_narrower_gap_meets_fails_whatever_the_gaps() {
    // The join on a track below the lower row, which a gap pinned 5 um
    // under the pair holds far down, and the next frame's axis rail, its
    // top row, which the alignment holds level with the first frame's top:
    // only a narrower gap would bring them within the bound, which no room
    // gives, its gaps at least as placed, so the lowering fails whatever
    // the gaps, its rows naming the statement and the pinned gap's floor.
    for pdk in PDKS {
        let (said, err) = refused("max_centre_distance_joins_narrower", pdk);
        assert!(
            said.starts_with("contradictory geometry constraints, whatever the gaps"),
            "{pdk}: {said}"
        );
        let rows = conflict_rows(&err);
        let reasons: Vec<&str> = rows.iter().map(|r| r.reason.as_str()).collect();
        assert!(
            reasons
                .iter()
                .any(|r| r.starts_with("max_centre_distance(out_join, axis_join, 500,")),
            "{pdk}: {reasons:?}"
        );
        assert!(
            reasons.contains(&"pair above low at least as far as placed"),
            "{pdk}: {reasons:?}"
        );
    }
}

pub fn run_one_max_centre_distance_of_joins_holds_their_images_too() {
    // Under mirror_y, the upper track's join held near the top rail's via:
    // the correspondence holds the lower track's join, its image, as near
    // the bottom rail's via, with no statement of its own.
    for pdk in PDKS {
        let free = ok_lower("max_centre_distance_joins_mirrored_none", pdk);
        let held = ok_lower("max_centre_distance_joins_mirrored", pdk);
        assert_eq!(held.graph.distances.len(), 1, "{pdk}");
        for (a, b) in [
            ("upper_join", "top_join"),
            ("tail_col@t_lower", "vss_col@bottom"),
        ] {
            let unheld = apart(&free, a, b);
            assert!(unheld > 800, "{pdk}: free {a}+{b} {unheld}");
            let within = apart(&held, a, b);
            assert!(within <= 800, "{pdk}: held {a}+{b} {within}");
        }
    }
}
