// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A place of no text.
fn nowhere() -> Place {
    Place {
        call: 0..0,
        callers: Vec::new(),
    }
}

/// A junction named `name` on m1.
fn junction(routing: &mut Routing, name: &str) -> Arc<Thing> {
    routing.make(
        name.to_string(),
        &nowhere(),
        String::new(),
        Kind::Junction {
            layer: "m1".to_string(),
            reaching: false,
        },
    )
}

/// A segment named `name` on m1 from `start` right to `end`.
fn segment(routing: &mut Routing, name: &str, start: &Arc<Thing>, end: &Arc<Thing>) -> Arc<Thing> {
    routing.make(
        name.to_string(),
        &nowhere(),
        String::new(),
        Kind::Segment(Segment {
            layer: "m1".to_string(),
            start: start.clone(),
            end: end.clone(),
            way: Way::Right,
            width: 0,
            continues: false,
        }),
    )
}

/// The names of `things`.
fn names(things: &[Arc<Thing>]) -> Vec<&str> {
    things.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn a_transform_turns_the_ways_and_the_edges_that_it_reflects() {
    let ways = [Way::Right, Way::Left, Way::Up, Way::Down];
    let under = |kind| ways.map(|way| way.under(kind));
    assert_eq!(
        under(Transform::MirrorX),
        [Way::Left, Way::Right, Way::Up, Way::Down]
    );
    assert_eq!(
        under(Transform::MirrorY),
        [Way::Right, Way::Left, Way::Down, Way::Up]
    );
    assert_eq!(
        under(Transform::HalfTurn),
        [Way::Left, Way::Right, Way::Down, Way::Up]
    );
    let edges = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
    assert_eq!(
        edges.map(|edge| edge.under(Transform::MirrorX)),
        [Edge::Top, Edge::Bottom, Edge::Right, Edge::Left]
    );
    assert_eq!(
        edges.map(|edge| edge.under(Transform::HalfTurn)),
        [Edge::Bottom, Edge::Top, Edge::Right, Edge::Left]
    );
    assert!(Transform::MirrorX.reflects(Axis::X) && !Transform::MirrorX.reflects(Axis::Y));
    assert!(Transform::HalfTurn.reflects(Axis::X) && Transform::HalfTurn.reflects(Axis::Y));
}

#[test]
fn contents_visit_each_thing_before_its_parts_and_a_shared_part_once() {
    let mut routing = Routing::default();
    let a = junction(&mut routing, "a");
    let b = junction(&mut routing, "b");
    let c = junction(&mut routing, "c");
    let first = segment(&mut routing, "first", &a, &b);
    let second = segment(&mut routing, "second", &b, &c);
    // As `Design`'s `contents` of a group of the two segments: each, then
    // its ends, `b` where the first holds it.
    assert_eq!(
        names(&contents(&[first.clone(), second.clone()])),
        ["first", "a", "b", "second", "c"]
    );
    assert_eq!(
        names(&contents(&[second, first])),
        ["second", "b", "c", "first", "a"]
    );
}

#[test]
fn a_traversal_of_things_nested_deep_takes_no_stack_of_rusts() {
    // A via at a via at a via ..., as deep as a script may make them.
    let mut routing = Routing::default();
    let mut at = junction(&mut routing, "foot");
    for i in 0..200_000 {
        at = routing.make(
            format!("v{i}"),
            &nowhere(),
            String::new(),
            Kind::Via(Via {
                bottom: "m1".to_string(),
                top: "m2".to_string(),
                at: Some(at),
                on: None,
                cuts: None,
            }),
        );
    }
    assert_eq!(contents(std::slice::from_ref(&at)).len(), 200_001);
    routing.write(std::slice::from_ref(&at));
    assert_eq!(routing.graph.nodes.len(), 200_001);
    assert_eq!(routing.nodes.len(), 200_001);
    // And dropping them: the last via holds the rest.
    drop(routing);
    drop(at);
}

#[test]
fn the_graph_holds_each_thing_once_where_it_is_first_written() {
    let mut routing = Routing::default();
    let a = junction(&mut routing, "a");
    let b = junction(&mut routing, "b");
    let wire = segment(&mut routing, "wire", &a, &b);
    routing.write(std::slice::from_ref(&b));
    routing.write(std::slice::from_ref(&wire));
    routing.write(std::slice::from_ref(&wire));
    let nodes: Vec<&str> = routing
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(nodes, ["b", "a"]);
    assert_eq!(routing.graph.segments.len(), 1);
    let provenance: Vec<String> = routing.provenance().into_iter().map(|o| o.name).collect();
    assert_eq!(provenance, ["b", "a", "wire"]);
}

/// A reach named "r" of the terminal "lower" or "upper", whichever leaves
/// its row on `side`, onto the via "v" of the other's access "kept", its
/// piece running `way`, written into a routing of its own: the routing.
fn reach_routing(side: Way, way: Way) -> Routing {
    let mut routing = Routing::default();
    let place = nowhere();
    let terminal = |routing: &mut Routing, name: &str| {
        routing.make(
            name.to_string(),
            &place,
            String::new(),
            Kind::Terminal(Terminal {
                source: format!("{name}.sd"),
                area: Area::Off,
                net: "g".to_string(),
                layer: "m1".to_string(),
                rect: Rect::default(),
                cell: false,
            }),
        )
    };
    let (reaching, keeping) = if side == Way::Up {
        ("lower", "upper")
    } else {
        ("upper", "lower")
    };
    let kept_terminal = terminal(&mut routing, keeping);
    let reaching = terminal(&mut routing, reaching);
    let v = routing.make(
        "v".to_string(),
        &place,
        String::new(),
        Kind::Via(Via {
            bottom: "m1".to_string(),
            top: "m2".to_string(),
            at: None,
            on: None,
            cuts: None,
        }),
    );
    let wire = |routing: &mut Routing, name: &str, start: &Arc<Thing>, end: &Arc<Thing>, way| {
        routing.make(
            name.to_string(),
            &place,
            String::new(),
            Kind::Segment(Segment {
                layer: "m1".to_string(),
                start: start.clone(),
                end: end.clone(),
                way,
                width: 0,
                continues: false,
            }),
        )
    };
    let kept_escape = wire(
        &mut routing,
        "kept.escape",
        &kept_terminal,
        &v,
        side.opposite(),
    );
    let kept = routing.make(
        "kept".to_string(),
        &place,
        String::new(),
        Kind::Access(Access {
            terminal: kept_terminal,
            landing: v.clone(),
            escape: kept_escape,
            side: side.opposite(),
            envelope: Vec::new(),
        }),
    );
    routing.write(std::slice::from_ref(&kept));
    let turn = junction(&mut routing, "r.turn");
    let escape = wire(&mut routing, "r.escape", &reaching, &turn, side);
    let piece = wire(&mut routing, "r.piece", &turn, &v, way);
    let reach = routing.make(
        "r".to_string(),
        &place,
        String::new(),
        Kind::Reach(Reach {
            terminal: reaching,
            landing: v,
            turn,
            escape,
            piece,
            side,
            kept,
        }),
    );
    routing.write(std::slice::from_ref(&reach));
    routing
}

/// The catalogue's reach alternative that a reach leaving its terminal on
/// `side` with its piece running `way` stands for
/// (routing/constructions.txtpb): the via at the upper join where the
/// lower terminal reaches up, the piece's way the name's last word.
fn alternative(side: Way, way: Way) -> &'static str {
    match (side, way) {
        (Way::Up, Way::Right) => "reach_upper_right",
        (Way::Up, Way::Left) => "reach_upper_left",
        (Way::Down, Way::Right) => "reach_lower_right",
        _ => "reach_lower_left",
    }
}

/// The cover of the catalogue's alternative `name`, its left, bottom,
/// right and top edges, each a member and its side, the reaching escape
/// "r.escape" where the catalogue names `el` or `eu`, whichever reaches,
/// and the via "v".
fn catalogue_cover(name: &str) -> [(&'static str, &'static str); 4] {
    match name {
        "reach_upper_right" => [
            ("r.escape", "left"),
            ("v", "bottom"),
            ("v", "right"),
            ("r.escape", "top"),
        ],
        "reach_upper_left" => [
            ("v", "left"),
            ("v", "bottom"),
            ("r.escape", "right"),
            ("r.escape", "top"),
        ],
        "reach_lower_right" => [
            ("r.escape", "left"),
            ("r.escape", "bottom"),
            ("v", "right"),
            ("v", "top"),
        ],
        "reach_lower_left" => [
            ("v", "left"),
            ("r.escape", "bottom"),
            ("r.escape", "right"),
            ("v", "top"),
        ],
        _ => panic!("no alternative {name}"),
    }
}

/// The cover of `group`'s, as [`catalogue_cover`] gives one.
fn cover_of(group: &CopperGroup) -> [(String, &'static str); 4] {
    let [cover] = &group.covers[..] else {
        panic!("{} has {} covers", group.name, group.covers.len());
    };
    let edge = |e: Option<&CoverEdge>| {
        let e = e.expect("an edge");
        let side = match e.side.as_known() {
            Some(cover_edge::Side::LEFT) => "left",
            Some(cover_edge::Side::BOTTOM) => "bottom",
            Some(cover_edge::Side::RIGHT) => "right",
            Some(cover_edge::Side::TOP) => "top",
            _ => "unspecified",
        };
        (e.member.clone(), side)
    };
    [
        edge(cover.left.as_option()),
        edge(cover.bottom.as_option()),
        edge(cover.right.as_option()),
        edge(cover.top.as_option()),
    ]
}

const ORIENTATIONS: [(Way, Way); 4] = [
    (Way::Up, Way::Right),
    (Way::Up, Way::Left),
    (Way::Down, Way::Right),
    (Way::Down, Way::Left),
];

#[test]
fn a_reach_writes_the_copper_group_of_the_catalogues_reach_of_its_ways() {
    for (side, way) in ORIENTATIONS {
        let routing = reach_routing(side, way);
        let name = alternative(side, way);
        let [group] = &routing.graph.copper_groups[..] else {
            panic!("{name}: {} groups", routing.graph.copper_groups.len());
        };
        assert_eq!(
            (
                group.name.as_str(),
                group.net.as_str(),
                group.layer.as_str()
            ),
            ("r.group", "g", "m1"),
            "{name}"
        );
        assert_eq!(
            group.members,
            ["kept.escape", "r.escape", "r.piece", "v"],
            "{name}"
        );
        assert_eq!(group.area_waived, ["r.piece"], "{name}");
        assert_eq!(group.covers[0].owner, "r.turn", "{name}");
        assert_eq!(
            cover_of(group).map(|(m, s)| (m, s.to_string())),
            catalogue_cover(name).map(|(m, s)| (m.to_string(), s.to_string())),
            "{name}"
        );
        // Its name has a provenance, as each of the graph's names does.
        assert!(
            routing.provenance().iter().any(|o| o.name == "r.group"),
            "{name}"
        );
        assert!(routing.named("r.group").is_some(), "{name}");
    }
}

#[test]
fn an_image_of_a_reach_writes_the_catalogues_image_of_its_copper_group() {
    // The catalogue's symmetries (routing/constructions.txtpb): a mirror
    // across x turns right and left, one across y swaps the upper and
    // lower joins, and a half turn both.
    let image = |kind: Transform, name: &str| -> &'static str {
        let pairs: &[(&str, &str)] = match kind {
            Transform::MirrorX => &[
                ("reach_upper_right", "reach_upper_left"),
                ("reach_lower_right", "reach_lower_left"),
            ],
            Transform::MirrorY => &[
                ("reach_upper_right", "reach_lower_right"),
                ("reach_upper_left", "reach_lower_left"),
            ],
            Transform::HalfTurn => &[
                ("reach_upper_right", "reach_lower_left"),
                ("reach_upper_left", "reach_lower_right"),
            ],
        };
        pairs
            .iter()
            .find_map(|&(a, b)| {
                if a == name {
                    Some(b)
                } else if b == name {
                    Some(a)
                } else {
                    None
                }
            })
            .expect("an image")
    };
    for kind in [Transform::MirrorX, Transform::MirrorY, Transform::HalfTurn] {
        for (side, way) in ORIENTATIONS {
            // A copy's ways are its original's under the transform
            // (images.rs, `copy_of`), and its group follows from them.
            let (side_image, way_image) = (side.under(kind), way.under(kind));
            let name = alternative(side, way);
            let reflected = alternative(side_image, way_image);
            assert_eq!(reflected, image(kind, name), "{} of {name}", kind.word());
            let routing = reach_routing(side_image, way_image);
            assert_eq!(
                cover_of(&routing.graph.copper_groups[0]).map(|(m, s)| (m, s.to_string())),
                catalogue_cover(reflected).map(|(m, s)| (m.to_string(), s.to_string())),
                "{} of {name}",
                kind.word()
            );
        }
    }
}
