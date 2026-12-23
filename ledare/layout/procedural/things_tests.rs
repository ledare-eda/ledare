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

/// A reach named "r" of the route point "lower" or "upper", whichever leaves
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
                site_key: String::new(),
                optional_site: false,
                site_region: None,
                continues: false,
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

/// The catalogue's reach alternative that a reach leaving its route point on
/// `side` with its piece running `way` stands for
/// (routing/constructions.txtpb): the via at the upper join where the
/// lower route point reaches up, the piece's way the name's last word.
fn alternative(side: Way, way: Way) -> &'static str {
    match (side, way) {
        (Way::Up, Way::Right) => "reach_upper_right",
        (Way::Up, Way::Left) => "reach_upper_left",
        (Way::Down, Way::Right) => "reach_lower_right",
        _ => "reach_lower_left",
    }
}

/// The cover edge's side word.
fn edge_side(e: Option<&CoverEdge>) -> (&str, &'static str) {
    let e = e.expect("an edge");
    let side = match e.side.as_known() {
        Some(cover_edge::Side::LEFT) => "left",
        Some(cover_edge::Side::BOTTOM) => "bottom",
        Some(cover_edge::Side::RIGHT) => "right",
        Some(cover_edge::Side::TOP) => "top",
        _ => "unspecified",
    };
    (e.member.as_str(), side)
}

/// The cover of `group`'s, as four `(member, side)` edges: left, bottom,
/// right, top.
fn cover_of(group: &CopperGroup) -> [(String, &'static str); 4] {
    let [cover] = &group.covers[..] else {
        panic!("{} has {} covers", group.name, group.covers.len());
    };
    [
        cover.left.as_option(),
        cover.bottom.as_option(),
        cover.right.as_option(),
        cover.top.as_option(),
    ]
    .map(|e| {
        let (m, s) = edge_side(e);
        (m.to_string(), s)
    })
}

/// The procedural names of a reach's five parts corresponding to a
/// catalogue reach alternative's `kept_escape`, `reach_escape`, `piece`,
/// `v` and `turn`.
struct ReachNames<'a> {
    kept_escape: &'a str,
    reach_escape: &'a str,
    piece: &'a str,
    via: &'a str,
    turn: &'a str,
}

/// The catalogue alternative `alt_name` of `family`, read directly from the
/// compiled construction catalogue (routing/constructions.txtpb).
fn catalogue_alternative<'f>(
    family: &'f constructions_rust_proto::ledare::routing::ConstructionFamily,
    alt_name: &str,
) -> &'f constructions_rust_proto::ledare::routing::Construction {
    family
        .alternatives
        .iter()
        .find(|a| a.name == alt_name)
        .unwrap_or_else(|| panic!("catalogue family {} has no {alt_name}", family.name))
}

/// Maps a catalogue reach alternative's item id (`eu`, `el`, `piece`, `v`,
/// `turn`) to the corresponding procedural name in `names`, inferring which
/// escape reaches `turn` from the catalogue's own segments.
fn map_catalogue_item<'a>(
    alt: &constructions_rust_proto::ledare::routing::Construction,
    names: &ReachNames<'a>,
    id: &str,
) -> &'a str {
    let reach_escape_id = alt
        .segments
        .iter()
        .find(|s| s.end == "turn")
        .expect("catalogue reach escape")
        .id
        .as_str();
    let kept_escape_id = alt
        .segments
        .iter()
        .find(|s| s.end == "v" && s.start != "turn")
        .expect("catalogue kept escape")
        .id
        .as_str();
    if id == reach_escape_id {
        names.reach_escape
    } else if id == kept_escape_id {
        names.kept_escape
    } else if id == "piece" {
        names.piece
    } else if id == "v" {
        names.via
    } else if id == "turn" {
        names.turn
    } else {
        panic!("unexpected catalogue item {id:?} in {}", alt.name)
    }
}

/// Asserts that `group` matches the copper group of `alt_name` in `family`
/// once the catalogue's item ids are mapped to `names`.
fn assert_matches_catalogue_group(
    family: &constructions_rust_proto::ledare::routing::ConstructionFamily,
    alt_name: &str,
    group: &CopperGroup,
    names: &ReachNames<'_>,
    context: &str,
) {
    let alt = catalogue_alternative(family, alt_name);
    let [expected] = &alt.copper_groups[..] else {
        panic!("{alt_name}: {} copper groups", alt.copper_groups.len());
    };
    let mut got_members: Vec<&str> = group.members.iter().map(String::as_str).collect();
    let mut want_members: Vec<&str> = expected
        .members
        .iter()
        .map(|m| map_catalogue_item(alt, names, m))
        .collect();
    got_members.sort_unstable();
    want_members.sort_unstable();
    assert_eq!(got_members, want_members, "{context} ({alt_name}) members");

    let want_waived: Vec<&str> = expected
        .area_waived
        .iter()
        .map(|m| map_catalogue_item(alt, names, m))
        .collect();
    assert_eq!(
        group.area_waived, want_waived,
        "{context} ({alt_name}) waived"
    );

    let [want_cover] = &expected.covers[..] else {
        panic!("{alt_name}: {} covers", expected.covers.len());
    };
    assert_eq!(
        group.covers[0].owner,
        map_catalogue_item(alt, names, &want_cover.owner),
        "{context} ({alt_name}) cover owner"
    );
    let want_edges = [
        want_cover.left.as_option(),
        want_cover.bottom.as_option(),
        want_cover.right.as_option(),
        want_cover.top.as_option(),
    ]
    .map(|e| {
        let (m, s) = edge_side(e);
        (map_catalogue_item(alt, names, m).to_string(), s)
    });
    assert_eq!(
        cover_of(group),
        want_edges,
        "{context} ({alt_name}) cover edges"
    );
}

const ORIENTATIONS: [(Way, Way); 4] = [
    (Way::Up, Way::Right),
    (Way::Up, Way::Left),
    (Way::Down, Way::Right),
    (Way::Down, Way::Left),
];

#[test]
fn a_reach_writes_the_copper_group_of_the_catalogues_reach_of_its_ways() {
    let family = constructions::family(constructions::ON_TRACK).expect("catalogue family");
    let names = ReachNames {
        kept_escape: "kept.escape",
        reach_escape: "r.escape",
        piece: "r.piece",
        via: "v",
        turn: "r.turn",
    };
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
        assert_matches_catalogue_group(family, name, group, &names, name);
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
    use crate::run;
    use crate::testing::{program, two_pair_inputs};

    let family = constructions::family(constructions::ON_TRACK).expect("catalogue family");
    // Four rows with two opposing-join pairs:
    //   top_upper (sd=down): outn left,  outp right
    //   top_lower (sd=up):   outp left,  outn right
    //   bot_upper (sd=down): outp2 left, outn2 right
    //   bot_lower (sd=up):   outn2 left, outp2 right
    // This gives all four reach orientations on top_upper/top_lower, and valid
    // image targets under mirror_x, mirror_y, and half_turn.
    let rows = "top = rail(\"top\", net(\"vdd\")); \
                 top_upper = row(\"top_upper\", \"M3 M4\", sd = \"down\"); \
                 top_lower = row(\"top_lower\", \"M2 M1\", sd = \"up\"); \
                 mid_vss = rail(\"mid_vss\", net(\"vss\")); \
                 mid_vdd = rail(\"mid_vdd\", net(\"vdd\")); \
                 bot_upper = row(\"bot_upper\", \"M6 M5\", sd = \"down\"); \
                 bot_lower = row(\"bot_lower\", \"M7 M8\", sd = \"up\"); \
                 ground = rail(\"ground\", net(\"vss\")); \
                 place_rows([top, top_upper, top_lower, mid_vss, mid_vdd, bot_upper, bot_lower, \
                 ground])";

    // Each original orientation on top_upper/top_lower:
    // (alternative name, kept row, kept side, reach row, reach side, net)
    let cases = [
        (
            "reach_upper_left",
            "top_upper",
            "down",
            "top_lower",
            "up",
            "outn",
        ),
        (
            "reach_upper_right",
            "top_upper",
            "down",
            "top_lower",
            "up",
            "outp",
        ),
        (
            "reach_lower_right",
            "top_lower",
            "up",
            "top_upper",
            "down",
            "outn",
        ),
        (
            "reach_lower_left",
            "top_lower",
            "up",
            "top_upper",
            "down",
            "outp",
        ),
    ];

    let transforms = [
        ("mirror_x", correspondence::Transform::MIRROR_X),
        ("mirror_y", correspondence::Transform::MIRROR_Y),
        ("half_turn", correspondence::Transform::HALF_TURN),
    ];

    let orig_names = ReachNames {
        kept_escape: "kept.escape",
        reach_escape: "r.escape",
        piece: "r.piece",
        via: "kept.via",
        turn: "r.turn",
    };
    let copy_names = ReachNames {
        kept_escape: "img.kept.escape",
        reach_escape: "img.r.escape",
        piece: "img.r.piece",
        via: "img.kept.via",
        turn: "img.r.turn",
    };

    for (kind_word, proto_transform) in transforms {
        for (orig_alt, kept_row, kept_side, reach_row, reach_side, src_net) in cases {
            let (dst_kept_row, dst_reach_row, dst_net) = match proto_transform {
                correspondence::Transform::MIRROR_X => (
                    kept_row,
                    reach_row,
                    if src_net == "outn" { "outp" } else { "outn" },
                ),
                correspondence::Transform::MIRROR_Y => (
                    if kept_row == "top_upper" {
                        "bot_lower"
                    } else {
                        "bot_upper"
                    },
                    if reach_row == "top_upper" {
                        "bot_lower"
                    } else {
                        "bot_upper"
                    },
                    if src_net == "outn" { "outn2" } else { "outp2" },
                ),
                correspondence::Transform::HALF_TURN => (
                    if kept_row == "top_upper" {
                        "bot_lower"
                    } else {
                        "bot_upper"
                    },
                    if reach_row == "top_upper" {
                        "bot_lower"
                    } else {
                        "bot_upper"
                    },
                    if src_net == "outn" { "outp2" } else { "outn2" },
                ),
                _ => unreachable!(),
            };

            let script = program(&format!(
                "{rows}\n\
                 [ks] = contacts({kept_row}, net({src_net:?}))\n\
                 [rs] = contacts({reach_row}, net({src_net:?}))\n\
                 [kd] = contacts({dst_kept_row}, net({dst_net:?}))\n\
                 [rd] = contacts({dst_reach_row}, net({dst_net:?}))\n\
                 kept = access(\"kept\", ks, layer = \"m2\", side = {kept_side:?})\n\
                 r = reach(\"r\", rs, landing = kept.landing, side = {reach_side:?})\n\
                 image(\"img\", [kept, r], kind = {kind_word:?}, attach = {{ks: kd, rs: rd}}, \
                 about = (ks, kd))\n"
            ));
            let context = format!("{kind_word} of {orig_alt}");
            let outputs = run(&two_pair_inputs(&script)).unwrap_or_else(|errs| {
                let rendered: String = errs.iter().map(|e| e.render("test", &script)).collect();
                panic!("{context} failed:\n{rendered}");
            });
            let graph = &outputs.expanded.graph;
            assert_eq!(graph.copper_groups.len(), 2, "{context}");

            let orig_group = graph
                .copper_groups
                .iter()
                .find(|g| g.name == "r.group")
                .expect("original r.group");
            assert_eq!(orig_group.net, src_net, "{context}");
            assert_matches_catalogue_group(family, orig_alt, orig_group, &orig_names, &context);

            // Check the copied reach's copper group and segment directions
            // against the catalogue's actual symmetry target.
            let mapped = constructions::mapped(family, proto_transform, orig_alt)
                .expect("catalogue symmetry map");
            let copy_group = graph
                .copper_groups
                .iter()
                .find(|g| g.name == "img.r.group")
                .expect("imaged img.r.group");
            assert_eq!(copy_group.net, dst_net, "{context}");
            assert_eq!(copy_group.layer, "m1", "{context}");
            assert_matches_catalogue_group(family, &mapped.to, copy_group, &copy_names, &context);

            // Also verify the copied segments' directions and the
            // correspondence's node pairs match the catalogue symmetry target.
            let orig_alt_def = catalogue_alternative(family, orig_alt);
            let target_alt = catalogue_alternative(family, &mapped.to);
            for cat_seg in &target_alt.segments {
                let proc_name = map_catalogue_item(target_alt, &copy_names, &cat_seg.id);
                let seg = graph
                    .segments
                    .iter()
                    .find(|s| s.name == proc_name)
                    .unwrap_or_else(|| panic!("{context}: missing segment {proc_name}"));
                assert_eq!(
                    seg.direction, cat_seg.direction,
                    "{context}: direction of {proc_name} ({})",
                    mapped.to
                );
            }
            let corr = graph
                .correspondences
                .iter()
                .find(|c| c.name == "img")
                .expect("correspondence img");
            assert_eq!(
                corr.transform.as_known(),
                Some(proto_transform),
                "{context}"
            );
            for node_pair in &mapped.nodes {
                let first = map_catalogue_item(orig_alt_def, &orig_names, &node_pair.first);
                let second = map_catalogue_item(target_alt, &copy_names, &node_pair.second);
                assert!(
                    corr.pairs
                        .iter()
                        .any(|p| p.first == first && p.second == second),
                    "{context}: correspondence missing ({first}, {second}) from {:?}",
                    corr.pairs
                );
            }
        }
    }
}
