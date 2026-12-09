// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use super::*;

fn segment(name: &str, layer: &str, start: &str, end: &str, direction: Direction) -> Segment {
    Segment {
        name: name.to_string(),
        layer: layer.to_string(),
        start: start.to_string(),
        end: end.to_string(),
        direction: EnumValue::from(direction),
        ..Default::default()
    }
}

fn identity(names: &[&str]) -> HashMap<String, String> {
    names
        .iter()
        .map(|n| (n.to_string(), n.to_string()))
        .collect()
}

fn names(segments: &[Segment], runs: &[Vec<usize>]) -> Vec<Vec<String>> {
    runs.iter()
        .map(|run| run.iter().map(|&i| segments[i].name.clone()).collect())
        .collect()
}

#[test]
fn runs_chain_one_layers_width_and_direction_end_to_end() {
    use Direction::{DOWN, LEFT, RIGHT, UP};
    let mut segments = vec![
        segment("s1", "m2", "a", "b", RIGHT),
        segment("s2", "m2", "c", "b", LEFT),
        segment("s3", "m2", "c", "d", RIGHT),
        segment("s4", "m2", "d", "e", RIGHT),
        segment("s5", "m3", "b", "f", UP),
        segment("s6", "m3", "g", "f", DOWN),
        segment("s7", "m2", "e", "j", RIGHT),
        segment("s8", "m2", "e", "k", RIGHT),
        segment("t1", "m4", "p", "vq", RIGHT),
        segment("t2", "m4", "q", "r", RIGHT),
    ];
    // Another width ends a run; a fork stops one; a via's alias joins two.
    segments[3].width = 500;
    segments[6].width = 500;
    segments[7].width = 500;
    let mut alias = identity(&["a", "b", "c", "d", "e", "f", "g", "j", "k", "p", "q", "r"]);
    alias.insert("vq".into(), "q".into());
    let runs = runs(&segments, |n| alias.get(n).map(String::as_str)).expect("runs");
    assert_eq!(
        names(&segments, &runs),
        [
            vec!["s1", "s2", "s3"],
            vec!["s4"],
            vec!["s5", "s6"],
            vec!["s7"],
            vec!["s8"],
            vec!["t1", "t2"],
        ]
    );
}

#[test]
fn a_segment_that_runs_left_or_down_is_turned() {
    let left = segment("w", "m2", "b", "a", Direction::LEFT);
    let turned_left = as_run(&left);
    assert_eq!(
        (turned_left.start.as_str(), turned_left.end.as_str()),
        ("a", "b")
    );
    assert_eq!(turned(&left), Some(Direction::RIGHT));
    assert_eq!(
        turned(&segment("d", "m3", "b", "a", Direction::DOWN)),
        Some(Direction::UP)
    );
    let right = segment("r", "m2", "a", "b", Direction::RIGHT);
    assert_eq!(turned(&right), None);
    assert_eq!(as_run(&right), right);
}

#[test]
fn a_turned_segment_s_overhangs_turn_with_its_ends() {
    // The wire may stand past b, its authored start, which is the end of
    // the turned segment that runs right from a to b.
    let left = Segment {
        start_overhang: true,
        ..segment("w", "m2", "b", "a", Direction::LEFT)
    };
    let run = as_run(&left);
    assert_eq!((run.start.as_str(), run.end.as_str()), ("a", "b"));
    assert_eq!((run.start_overhang, run.end_overhang), (false, true));
    let down = Segment {
        end_overhang: true,
        ..segment("d", "m3", "b", "a", Direction::DOWN)
    };
    let run = as_run(&down);
    assert_eq!((run.start_overhang, run.end_overhang), (true, false));
    // Unturned, its overhangs stay at its ends.
    let right = Segment {
        end_overhang: true,
        ..segment("r", "m2", "a", "b", Direction::RIGHT)
    };
    assert_eq!(as_run(&right), right);
}

#[test]
fn a_landing_s_layer_is_its_own_or_its_via_s_bottom() {
    use graph_rust_proto::ledare::routing::Landing;
    let landing = |layer: &str| Via {
        name: "v".into(),
        bottom: "m1".into(),
        top: "m2".into(),
        on: buffa::MessageField::some(Landing {
            first: "a".into(),
            second: "b".into(),
            layer: layer.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    assert_eq!(landing_layer(&landing("")), Some("m1"));
    assert_eq!(landing_layer(&landing("m1")), Some("m1"));
    assert_eq!(landing_layer(&landing("m2")), Some("m2"));
    let unlanded = Via {
        on: buffa::MessageField::none(),
        ..landing("m2")
    };
    assert_eq!(landing_layer(&unlanded), None);
}

#[test]
fn runs_in_a_cycle_are_refused() {
    let segments = [
        segment("c1", "m2", "a", "b", Direction::RIGHT),
        segment("c2", "m2", "b", "a", Direction::RIGHT),
        segment("s0", "m3", "a", "x", Direction::UP),
    ];
    let alias = identity(&["a", "b", "x"]);
    assert_eq!(
        runs(&segments, |n| alias.get(n).map(String::as_str)),
        Err(Error::Cycle)
    );
}

#[test]
fn the_first_end_that_no_alias_names_is_refused() {
    // Every start is read before any end: b, the first's end, is read after
    // c, the second's start.
    let segments = [
        segment("s1", "m2", "a", "b", Direction::RIGHT),
        segment("s2", "m2", "c", "d", Direction::RIGHT),
    ];
    let alias = identity(&["a", "d"]);
    assert_eq!(
        runs(&segments, |n| alias.get(n).map(String::as_str)),
        Err(Error::Unaliased("c".to_string()))
    );
    let alias = identity(&["a", "c", "d"]);
    assert_eq!(
        runs(&segments, |n| alias.get(n).map(String::as_str)),
        Err(Error::Unaliased("b".to_string()))
    );
}

#[test]
fn no_segments_make_no_runs() {
    assert_eq!(runs(&[], |_| None), Ok(vec![]));
}

#[test]
fn a_width_sizes_a_segment_on_a_metal_from_m2_up_among_its_layers() {
    let metals: Vec<String> = ["m1", "m2", "m3"].map(String::from).to_vec();
    let every = Width {
        nets: vec!["vss".into()],
        nm: 400,
        ..Default::default()
    };
    assert_eq!(stated_width(&every, "m1", &metals), None);
    assert_eq!(stated_width(&every, "m2", &metals), Some(400));
    assert_eq!(stated_width(&every, "m3", &metals), Some(400));
    let named = Width {
        layers: vec!["m3".into()],
        ..every
    };
    assert_eq!(stated_width(&named, "m2", &metals), None);
    assert_eq!(stated_width(&named, "m3", &metals), Some(400));
    assert_eq!(stated_width(&named, "poly", &metals), None);
}
