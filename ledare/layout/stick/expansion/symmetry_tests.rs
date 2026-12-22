// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the statements that pair no node (symmetry.rs): which are
//! refused, with what reason, and which are kept.

use crate::expand::fixtures::{expanded, frames, mirrored_frame};

/// Two rows each other's images top to bottom, with no routing: a
/// statement over them compares the rows' own contacts, which pair with
/// nothing.
fn unrouted_frame(symmetry: &str) -> String {
    format!(
        "        frame(
            columns = [
                left_end(top, upper, lower, bottom),
                right_end(top, upper, lower, bottom),
            ],
            rows = [
                top := rail(net(\"vss\")),
                upper := row(\"M0\", sd = \"up\"),
                lower := row(\"M0\", sd = \"down\"),
                bottom := rail(net(\"vss\")),
            ],
            symmetry = [
{symmetry}            ],
        ),
"
    )
}

#[test]
fn a_statement_whose_points_make_no_nodes_is_refused_without_a_placements_reason() {
    // Within the two rows alone, a `mirror_y` compares their own contacts,
    // which the text pairs and which make no nodes, however the rows place
    // them: it pairs no node, holds nothing and is refused, and the refusal
    // claims no contact without its mirror image.
    let refused = expanded(&frames(&mirrored_frame(
        "                mirror_y(within = [upper, lower]),\n",
    )))
    .unwrap_err();
    let [said] = &refused[..] else {
        panic!("{refused:?}");
    };
    assert!(
        said.starts_with("this mirror_y pairs no node as the rows are placed"),
        "{said}"
    );
    assert!(
        said.contains("make nodes that a correspondence holds"),
        "{said}"
    );
    assert!(!said.contains("mirror place"), "{said}");
}

#[test]
fn a_scoped_mirror_y_beside_one_that_marks_the_fill_marks_nothing_itself() {
    // In one unrouted frame, `mirror_y()` marks the fill and is kept; the
    // `mirror_y` within the rows, though the drawing is marked, marks
    // nothing itself, and is refused as holding nothing.
    let refused = expanded(&frames(&unrouted_frame(
        "                mirror_y(),\n                mirror_y(within = [upper, lower]),\n",
    )))
    .unwrap_err();
    let [said] = &refused[..] else {
        panic!("{refused:?}");
    };
    assert!(
        said.starts_with("this mirror_y pairs no node as the rows are placed"),
        "{said}"
    );
}

#[test]
fn a_whole_frames_mirror_y_that_pairs_no_node_is_kept_as_it_marks_its_frames_fill() {
    // Alone, the frame's `mirror_y` asks for fill mirrored across the middle
    // row, though it pairs no node: it is kept.
    let alone = expanded(&frames(&unrouted_frame("                mirror_y(),\n"))).unwrap();
    assert!(alone.top_to_bottom);
    assert!(alone.graph.as_option().unwrap().correspondences.is_empty());
    // Beside another frame it asks for its own frame's fill mirrored, so it
    // is kept there too, with no correspondence and no other source of its
    // axis height, which the drawing refuses (draw/strips.rs).
    let second = "        frame(
            columns = [
                left_end(pair, ground),
                right_end(pair, ground),
            ],
            rows = [
                pair := row(\"M1 M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
";
    let kept = expanded(&frames(&format!(
        "{}{second}",
        unrouted_frame("                mirror_y(),\n")
    )))
    .unwrap();
    assert!(!kept.top_to_bottom);
    assert!(kept.graph.as_option().unwrap().correspondences.is_empty());
    let [axis] = &kept.frame_fills[0].top_to_bottom[..] else {
        panic!("{:?}", kept.frame_fills);
    };
    assert!(axis.correspondence.is_empty() && axis.rails.is_empty() && axis.images.is_empty());
    // One within the rows, beside it, still marks nothing, and is refused.
    let refused = expanded(&frames(&format!(
        "{}{second}",
        unrouted_frame(
            "                mirror_y(),\n                mirror_y(within = [upper, lower]),\n"
        )
    )))
    .unwrap_err();
    assert!(
        refused
            .iter()
            .any(|d| d.starts_with("this mirror_y pairs no node as the rows are placed")),
        "{refused:?}"
    );
}
