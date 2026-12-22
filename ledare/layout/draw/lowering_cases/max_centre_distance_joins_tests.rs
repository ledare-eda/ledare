// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests for Stick's `max_centre_distance` of two labelled joins, up and down
//! (max_centre_distance_joins.rs).

use expansion_cases::max_centre_distance_joins;

macro_rules! joins_test {
    ($name:ident, $runner:ident) => {
        #[test]
        fn $name() {
            max_centre_distance_joins::$runner();
        }
    };
}

joins_test!(
    a_max_centre_distance_holds_a_join_on_a_track_near_a_rails_via,
    run_a_max_centre_distance_holds_a_join_on_a_track_near_a_rails_via
);
joins_test!(
    a_max_centre_distance_of_joins_that_the_layout_meets_draws_the_same_cell,
    run_a_max_centre_distance_of_joins_that_the_layout_meets_draws_the_same_cell
);
joins_test!(
    a_max_centre_distance_of_joins_that_cant_hold_is_the_solves_conflict_naming_it,
    run_a_max_centre_distance_of_joins_that_cant_hold_is_the_solves_conflict_naming_it
);
joins_test!(
    a_max_centre_distance_holds_a_join_near_the_next_frames_rail,
    run_a_max_centre_distance_holds_a_join_near_the_next_frames_rail
);
joins_test!(
    a_max_centre_distance_that_only_a_wider_gap_meets_widens_a_free_one_and_names_a_pinned_one,
    run_a_max_centre_distance_that_only_a_wider_gap_meets_widens_a_free_one_and_names_a_pinned_one
);
joins_test!(
    a_max_centre_distance_that_only_a_narrower_gap_meets_fails_whatever_the_gaps,
    run_a_max_centre_distance_that_only_a_narrower_gap_meets_fails_whatever_the_gaps
);
joins_test!(
    one_max_centre_distance_of_joins_holds_their_images_too,
    run_one_max_centre_distance_of_joins_holds_their_images_too
);
