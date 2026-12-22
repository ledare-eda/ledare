// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The catalogue's structural proofs (proposals/done/lowering_construction_
//! choices.md, §5, layer 1): the shipped catalogue checked whole, each kind
//! of malformed family refused, every symmetry its own inverse and moving
//! each alternative's concrete points as its transform moves the plane, and
//! the sites, images and fallbacks that instantiation makes.

use std::collections::HashMap;

use super::*;

fn on_track() -> &'static ConstructionFamily {
    family(ON_TRACK).expect("the on-track family")
}

fn direct() -> &'static ConstructionFamily {
    family(DIRECT).expect("the direct family")
}

fn feet() -> &'static ConstructionFamily {
    family(FEET_ON_TRACK).expect("the feet family")
}

fn stack() -> &'static ConstructionFamily {
    family(STEPPED_VIA_STACK).expect("the stepped via stack's family")
}

fn rail_end() -> &'static ConstructionFamily {
    family(RAIL_END).expect("the rail end's family")
}

fn names(family: &ConstructionFamily) -> Vec<&str> {
    family
        .alternatives
        .iter()
        .map(|a| a.name.as_str())
        .collect()
}

#[test]
fn the_shipped_catalogue_reads_and_holds() {
    let catalogue = catalogue().expect("the shipped catalogue");
    validate_catalogue(catalogue).expect("valid");
    assert_eq!(
        names(on_track()),
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    assert_eq!(
        names(direct()),
        [
            "aligned_m1",
            "jog_right",
            "jog_left",
            "bridged_right",
            "bridged_left",
            "bridged_straight"
        ]
    );
    // The tiers: the shared construction first, then the on-track family's
    // two vias before its reaches, the direct family's jogs before its
    // bridges.
    let tier = |f: &ConstructionFamily, n: &str| alternative(f, n).expect(n).preference_tier;
    assert_eq!(
        (tier(on_track(), "aligned"), tier(on_track(), "two_vias")),
        (0, 1)
    );
    assert_eq!(tier(on_track(), "reach_lower_left"), 2);
    assert_eq!(
        (tier(direct(), "aligned_m1"), tier(direct(), "jog_left")),
        (0, 1)
    );
    assert_eq!(tier(direct(), "bridged_straight"), 2);
    // The feet's family: the on-track family's alternatives and tiers, on
    // the plates' metal, by stubs from the feet and no access.
    assert_eq!(names(feet()), names(on_track()));
    for a in &feet().alternatives {
        assert_eq!(
            tier(feet(), &a.name),
            tier(on_track(), &a.name),
            "{}",
            a.name
        );
        assert!(a.accesses.is_empty(), "{}", a.name);
        for s in &a.segments {
            assert_eq!(s.layer, "$plate", "{}", a.name);
        }
        for v in &a.vias {
            assert_eq!((v.bottom.as_str(), v.top.as_str()), ("$plate", "$wire"));
            assert!(
                v.on.is_set(),
                "{}: a via of the feet lands on the run",
                a.name
            );
        }
    }
    let envelope = feet().envelope.as_option().expect("an envelope");
    assert_eq!(
        (
            envelope.pitch_multiple,
            envelope.fallback_alternative.as_str()
        ),
        (6, "two_vias")
    );
    // The rail's end: the text's own joins first, then the column on the
    // strap, by its layers.
    assert_eq!(
        names(rail_end()),
        [
            "separate_left",
            "separate_right",
            "on_strap",
            "on_strap_from_below",
            "on_strap_from_above"
        ]
    );
    for (n, t) in [
        ("separate_left", 0),
        ("separate_right", 0),
        ("on_strap", 1),
        ("on_strap_from_below", 1),
        ("on_strap_from_above", 1),
    ] {
        assert_eq!(tier(rail_end(), n), t, "{n}");
    }
    assert!(!rail_end().envelope.is_set());
}

#[test]
fn a_family_along_a_line_is_refused_where_it_is_malformed() {
    refused_with(
        RAIL_END,
        |f| {
            f.envelope.get_or_insert_default().pitch_multiple = 1;
        },
        "states an envelope, where a family of no pins",
    );
    refused_with(
        RAIL_END,
        |f| f.slots.get_or_insert_default().nodes.clear(),
        "neither pin nor node slots",
    );
    // A pin makes it a family of one join, whose via slots are its stack's
    // two levels, not the line's one.
    refused_with(
        RAIL_END,
        |f| f.slots.get_or_insert_default().pins.push("lone".into()),
        "1 via slots",
    );
    refused_with(
        RAIL_END,
        |f| alt(f, "separate_left").vias[0].at = "$strap_left".into(),
        "which is neither a pin slot nor a node slot",
    );
    refused_with(
        RAIL_END,
        |f| {
            let v = &mut alt(f, "separate_left").vias[0];
            v.on = MessageField::some(
                constructions_rust_proto::ledare::routing::ConstructionLanding {
                    first: "$strap_left".into(),
                    second: "$strap_right".into(),
                    layer: "$column".into(),
                    ..Default::default()
                },
            );
        },
        "both lands on a track and stands at",
    );
    // The strap's run left in two.
    refused_with(
        RAIL_END,
        |f| alt(f, "on_strap").segments.retain(|s| s.id != "right"),
        "leave '$strap_right' apart from '$strap_left'",
    );
    // The column left on a loop of its own, joined to no other slot.
    refused_with(
        RAIL_END,
        |f| {
            let a = alt(f, "on_strap");
            a.segments.clear();
            let segment = |id: &str, start: &str, end: &str, d: Direction| ConstructionSegment {
                id: id.into(),
                layer: "$strap".into(),
                start: start.into(),
                end: end.into(),
                direction: EnumValue::from(d),
                ..Default::default()
            };
            a.segments.extend([
                segment("strap", "$strap_left", "$strap_right", Direction::RIGHT),
                segment("a", "$station", "j", Direction::UP),
                segment("b", "j", "k", Direction::RIGHT),
                segment("c", "k", "$station", Direction::DOWN),
            ]);
            for id in ["j", "k"] {
                a.junctions.push(
                    constructions_rust_proto::ledare::routing::ConstructionJunction {
                        id: id.into(),
                        layer: "$strap".into(),
                        ..Default::default()
                    },
                );
            }
        },
        "join '$station' to no other slot",
    );
    // A via of its own that joins nothing.
    refused_with(
        RAIL_END,
        |f| {
            let a = alt(f, "on_strap_from_below");
            a.vias[0].at = String::new();
            a.segments.clear();
            a.segments.push(ConstructionSegment {
                id: "strap".into(),
                layer: "$strap".into(),
                start: "$strap_left".into(),
                end: "$strap_right".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            });
            a.segments.push(ConstructionSegment {
                id: "stub".into(),
                layer: "$column".into(),
                start: "$station".into(),
                end: "$rail_end".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            });
        },
        "ends no segment",
    );
    // An image that continues no rail where its alternative does.
    refused_with(
        RAIL_END,
        |f| {
            for s in &mut alt(f, "separate_right").segments {
                s.continues = false;
            }
        },
        "has no image from",
    );
}

/// `edit` applied to a copy of the family `name`, and its refusal, which
/// holds `words`.
fn refused_with(name: &str, edit: impl FnOnce(&mut ConstructionFamily), words: &str) {
    let mut f = family(name).expect("a family").clone();
    edit(&mut f);
    let refusal = validate_family(&f).expect_err(words);
    assert!(refusal.contains(words), "{words:?} not in {refusal:?}");
}

fn alt<'f>(f: &'f mut ConstructionFamily, name: &str) -> &'f mut Construction {
    f.alternatives
        .iter_mut()
        .find(|a| a.name == name)
        .expect(name)
}

fn symmetry(f: &mut ConstructionFamily, t: Transform) -> &mut ConstructionSymmetry {
    f.symmetries
        .iter_mut()
        .find(|s| s.transform.as_known() == Some(t))
        .expect("a symmetry")
}

#[test]
fn malformed_alternatives_are_refused() {
    refused_with(
        ON_TRACK,
        |f| f.alternatives.push(f.alternatives[0].clone()),
        "its alternative 'aligned' comes twice",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").preference_tier = -1,
        "a preference tier of -1",
    );
    refused_with(
        ON_TRACK,
        |f| {
            alt(f, "aligned").requires_intent = vec![EnumValue::from(Intent::INTENT_UNSPECIFIED)];
        },
        "requires an unspecified or unknown intent",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "aligned").segments[0].end = "$escape".into(),
        "which is neither a pin, track or node slot nor a node of its own",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "aligned").segments[0].layer = "m1".into(),
        "which is no layer slot of the family's",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "aligned").vias[0].on.get_or_insert_default().second = "$upper_pin".into(),
        "where it lands between the family's two track slots",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").accesses[0].landing = "eu".into(),
        "which is no via of its own",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").accesses[0].landing = "vl".into(),
        "has no escape from '$upper_pin' to 'vl'",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "aligned").accesses[0].side = EnumValue::from(AccessSide::UP),
        "leaves its pin UP",
    );
    refused_with(
        ON_TRACK,
        |f| {
            alt(f, "reach_upper_right").copper_groups[0].covers[0].left =
                MessageField::some(CoverEdge {
                    member: "turn".into(),
                    side: EnumValue::from(Edge::LEFT),
                    ..Default::default()
                })
        },
        "which is none of its members",
    );
    refused_with(
        ON_TRACK,
        |f| {
            alt(f, "reach_upper_right").copper_groups[0].covers[0]
                .left
                .get_or_insert_default()
                .side = EnumValue::from(Edge::TOP);
        },
        "takes a side across its own",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "reach_upper_right").copper_groups[0].area_waived = vec!["v".into()],
        "which is no segment among its members",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").bindings[1].node = "el".into(),
        "which is no via of its own",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").bindings[1].slot = "upper_via".into(),
        "binds 'upper_via' twice",
    );
    refused_with(
        ON_TRACK,
        |f| {
            let a = alt(f, "reach_upper_right");
            a.segments.retain(|s| s.id != "piece");
            a.copper_groups.clear();
        },
        "ends fewer than two segments",
    );
    refused_with(
        DIRECT,
        |f| {
            let a = alt(f, "bridged_right");
            a.segments.retain(|s| s.id != "bridge");
        },
        "its segments and landings leave",
    );
    refused_with(
        ON_TRACK,
        |f| alt(f, "two_vias").vias[1].on = MessageField::none(),
        "its segments and landings leave",
    );
    refused_with(
        DIRECT,
        |f| alt(f, "aligned_m1").segments[0].end_overhang = true,
        "which is no node of its own",
    );
    refused_with(
        ON_TRACK,
        |f| f.envelope.get_or_insert_default().fallback_alternative = "aligned".into(),
        "requires an intent",
    );
    refused_with(
        ON_TRACK,
        |f| f.envelope.get_or_insert_default().pitch_multiple = 0,
        "which is at least 1",
    );
    refused_with(
        DIRECT,
        |f| {
            for name in ["jog_right", "jog_left"] {
                for j in &mut alt(f, name).junctions {
                    j.layer = "$wire".into();
                }
            }
        },
        "ends at the junction",
    );
    refused_with(
        ON_TRACK,
        |f| {
            f.slots
                .get_or_insert_default()
                .vias
                .push("upper_pin".into())
        },
        "the slot 'upper_pin' comes twice",
    );
}

#[test]
fn malformed_symmetries_are_refused() {
    refused_with(
        ON_TRACK,
        |f| {
            f.symmetries
                .retain(|s| s.transform.as_known() != Some(Transform::HALF_TURN))
        },
        "states no symmetry under HALF_TURN",
    );
    // Two alternatives onto one.
    refused_with(
        ON_TRACK,
        |f| symmetry(f, Transform::MIRROR_X).maps[2].to = "reach_upper_right".into(),
        "maps once onto a distinct one",
    );
    // A bijection that isn't its own inverse: the four reaches cycled.
    refused_with(
        ON_TRACK,
        |f| {
            let s = symmetry(f, Transform::MIRROR_X);
            s.maps[2].to = "reach_lower_left".into();
            s.maps[3].to = "reach_upper_right".into();
            s.maps[4].to = "reach_upper_left".into();
            s.maps[5].to = "reach_lower_right".into();
        },
        "where the transform is its own inverse",
    );
    // A node left unpaired.
    refused_with(
        ON_TRACK,
        |f| {
            symmetry(f, Transform::MIRROR_Y).maps[2]
                .nodes
                .retain(|p| p.first != "turn");
        },
        "where it pairs every node",
    );
    // Pairs that the map back doesn't reverse.
    refused_with(
        DIRECT,
        |f| {
            let m = &mut symmetry(f, Transform::MIRROR_X).maps[1];
            m.nodes[0].second = "jl".into();
            m.nodes[1].second = "ju".into();
        },
        "which the map back doesn't pair back",
    );
    // A reach mapped onto the reach that turns the other way, as a half
    // turn maps it: its piece's image runs the wrong way.
    refused_with(
        ON_TRACK,
        |f| {
            let s = symmetry(f, Transform::MIRROR_Y);
            s.maps[2].to = "reach_lower_left".into();
            s.maps[3].to = "reach_lower_right".into();
            s.maps[4].to = "reach_upper_left".into();
            s.maps[5].to = "reach_upper_right".into();
        },
        "has no image",
    );
    // An image whose intents aren't the mapped ones.
    refused_with(
        ON_TRACK,
        |f| {
            alt(f, "reach_lower_left").requires_intent = vec![
                EnumValue::from(Intent::SHARED_VIA_ALLOWED),
                EnumValue::from(Intent::REACH_FROM_LOWER_ALLOWED),
            ];
        },
        "requires intents that the transform doesn't map",
    );
    // A cover's edge on the wrong member under the transform.
    refused_with(
        ON_TRACK,
        |f| {
            alt(f, "reach_lower_right").copper_groups[0].covers[0].right =
                MessageField::some(CoverEdge {
                    member: "piece".into(),
                    side: EnumValue::from(Edge::RIGHT),
                    ..Default::default()
                });
        },
        "its copper groups aren't the image's",
    );
    // A tier that the image doesn't share.
    refused_with(
        DIRECT,
        |f| alt(f, "jog_left").preference_tier = 3,
        "their tiers 1 and 3 differ",
    );
    let mut twice = catalogue().expect("the catalogue").clone();
    twice.families.push(twice.families[0].clone());
    assert!(
        validate_catalogue(&twice)
            .expect_err("a family twice")
            .contains("comes twice in the catalogue")
    );
}

#[test]
fn every_symmetry_is_its_own_inverse_node_for_node() {
    for f in [on_track(), direct(), feet(), stack(), rail_end()] {
        for t in TRANSFORMS {
            for a in &f.alternatives {
                let there = mapped(f, t, &a.name).expect("a map");
                let back = mapped(f, t, &there.to).expect("a map back");
                assert_eq!(back.to, a.name, "{} {t:?}", f.name);
                for p in &there.nodes {
                    let returned = back
                        .nodes
                        .iter()
                        .find(|q| q.first == p.second)
                        .expect("a pair back");
                    assert_eq!(returned.second, p.first, "{} {t:?} {}", f.name, a.name);
                }
                assert_eq!(there.nodes.len(), a.vias.len() + a.junctions.len());
            }
        }
    }
    // The tables that the proposal names.
    let to = |f: &ConstructionFamily, t: Transform, n: &str| mapped(f, t, n).expect(n).to.clone();
    assert_eq!(
        to(on_track(), Transform::MIRROR_X, "reach_upper_right"),
        "reach_upper_left"
    );
    assert_eq!(
        to(on_track(), Transform::MIRROR_Y, "reach_upper_right"),
        "reach_lower_right"
    );
    assert_eq!(
        to(on_track(), Transform::HALF_TURN, "reach_upper_right"),
        "reach_lower_left"
    );
    for (t, reach) in [
        (Transform::MIRROR_X, "reach_lower_right"),
        (Transform::MIRROR_Y, "reach_upper_left"),
        (Transform::HALF_TURN, "reach_upper_right"),
    ] {
        assert_eq!(to(feet(), t, "reach_lower_left"), reach);
        assert_eq!(to(feet(), t, "aligned"), "aligned");
        assert_eq!(to(feet(), t, "two_vias"), "two_vias");
    }
    for t in TRANSFORMS {
        assert_eq!(to(on_track(), t, "aligned"), "aligned");
        assert_eq!(to(on_track(), t, "two_vias"), "two_vias");
        assert_eq!(to(direct(), t, "aligned_m1"), "aligned_m1");
        assert_eq!(to(direct(), t, "bridged_straight"), "bridged_straight");
    }
    assert_eq!(to(direct(), Transform::MIRROR_X, "jog_right"), "jog_left");
    assert_eq!(to(direct(), Transform::MIRROR_Y, "jog_right"), "jog_left");
    assert_eq!(to(direct(), Transform::HALF_TURN, "jog_right"), "jog_right");
    assert_eq!(
        to(direct(), Transform::HALF_TURN, "bridged_left"),
        "bridged_left"
    );
    // A rail's end's site keeps its side under a mirror across y and takes
    // it to the other under a mirror across x or a half turn.
    for t in [Transform::MIRROR_X, Transform::HALF_TURN] {
        assert_eq!(to(rail_end(), t, "separate_left"), "separate_right");
    }
    assert_eq!(
        to(rail_end(), Transform::MIRROR_Y, "separate_left"),
        "separate_left"
    );
    for t in TRANSFORMS {
        for n in ["on_strap", "on_strap_from_below", "on_strap_from_above"] {
            assert_eq!(to(rail_end(), t, n), n);
        }
    }
}

/// The points of a rail's end's site's slots, along the line y = 0: the
/// strap's run from x = 0 to 100, the column's station at 40 and the
/// rail's end right of it at 60, or, `left`, at 20, left of it.
fn line_points(left: bool) -> HashMap<String, P> {
    let end = if left { 20 } else { 60 };
    [
        ("$strap_left", 0),
        ("$strap_right", 100),
        ("$station", 40),
        ("$rail_end", end),
    ]
    .into_iter()
    .map(|(n, x)| (n.to_string(), (x, 0)))
    .collect()
}

#[test]
fn a_rail_ends_alternatives_and_their_images_hold_the_lines_points() {
    let f = rail_end();
    for a in &f.alternatives {
        // Each via at its station, the rail's end as its run goes.
        let left = a.name == "separate_right";
        let mut points = line_points(left);
        for v in &a.vias {
            points.insert(v.id.clone(), points[&v.at]);
        }
        assert!(holds(a, &points), "{}", a.name);
        for t in TRANSFORMS {
            let map = mapped(f, t, &a.name).expect("a map");
            let b = alternative(f, &map.to).expect("the image");
            let mut image: HashMap<String, P> = HashMap::new();
            for (slot, p) in &points {
                let Some(name) = slot.strip_prefix('$') else {
                    continue;
                };
                image.insert(format!("${}", slot_under(f, t, name)), moved(t, *p));
            }
            for pair in &map.nodes {
                image.insert(pair.second.clone(), moved(t, points[&pair.first]));
            }
            // A line along y = 0 stays on it.
            assert!(
                holds(b, &image),
                "{} {t:?} onto {}: {image:?}",
                a.name,
                b.name
            );
        }
    }
}

/// A point.
type P = (i64, i64);

/// The y of the track that the on-track family's vias land on, and of the
/// two pins, above and below it.
const TRACK_Y: i64 = 0;
const PIN_Y: i64 = 100;

/// Each node of `a` at a point where every segment runs as its direction
/// says, the upper pin at (`ux`, `PIN_Y`) and the lower one at (`lx`,
/// `-PIN_Y`) and each landed via on the track: equal coordinates joined
/// along each segment and the free ones at the first of a few places that
/// hold every segment strictly, if any do.
fn realized(a: &Construction, ux: i64, lx: i64) -> Option<HashMap<String, P>> {
    // Union-find of each coordinate.
    let mut parent: HashMap<String, String> = HashMap::new();
    fn root(parent: &HashMap<String, String>, x: &str) -> String {
        let mut at = x.to_string();
        while let Some(p) = parent.get(&at).filter(|p| **p != at) {
            at = p.clone();
        }
        at
    }
    let join = |parent: &mut HashMap<String, String>, a: String, b: String| {
        let (ra, rb) = (root(parent, &a), root(parent, &b));
        if ra != rb {
            parent.insert(ra, rb);
        }
    };
    // A family of one join's pin, `$pin`, above the track where its escape
    // leaves down, else below.
    let one = a.segments.iter().find(|s| s.start == "$pin");
    let pins: Vec<String> = match one {
        Some(_) => vec!["$pin".into()],
        None => vec!["$upper_pin".into(), "$lower_pin".into()],
    };
    let names: Vec<String> = a
        .vias
        .iter()
        .map(|v| v.id.clone())
        .chain(a.junctions.iter().map(|j| j.id.clone()))
        .chain(pins)
        .collect();
    for s in &a.segments {
        let axis = match s.direction.as_known() {
            Some(Direction::RIGHT | Direction::LEFT) => "y",
            _ => "x",
        };
        join(
            &mut parent,
            format!("{}.{axis}", s.start),
            format!("{}.{axis}", s.end),
        );
    }
    let mut fixed: HashMap<String, i64> = HashMap::new();
    let mut fix = |parent: &HashMap<String, String>, var: String, value: i64| -> bool {
        let r = root(parent, &var);
        *fixed.entry(r).or_insert(value) == value
    };
    let mut ok = match one {
        Some(e) => {
            let y = if e.direction.as_known() == Some(Direction::DOWN) {
                PIN_Y
            } else {
                -PIN_Y
            };
            fix(&parent, "$pin.x".into(), ux) && fix(&parent, "$pin.y".into(), y)
        }
        None => {
            fix(&parent, "$upper_pin.x".into(), ux)
                && fix(&parent, "$upper_pin.y".into(), PIN_Y)
                && fix(&parent, "$lower_pin.x".into(), lx)
                && fix(&parent, "$lower_pin.y".into(), -PIN_Y)
        }
    };
    for v in &a.vias {
        if v.on.is_set() {
            ok &= fix(&parent, format!("{}.y", v.id), TRACK_Y);
        }
    }
    if !ok {
        return None;
    }
    // The free coordinates, each tried at a few places between the pins.
    let mut free: Vec<String> = names
        .iter()
        .flat_map(|n| [format!("{n}.x"), format!("{n}.y")])
        .map(|v| root(&parent, &v))
        .filter(|r| !fixed.contains_key(r))
        .collect();
    free.sort();
    free.dedup();
    let places = [-PIN_Y / 2, 0, PIN_Y / 2];
    let combinations = places.len().pow(u32::try_from(free.len()).expect("few"));
    (0..combinations).find_map(|mut k| {
        let mut values = fixed.clone();
        for r in &free {
            values.insert(r.clone(), places[k % places.len()]);
            k /= places.len();
        }
        let at = |n: &str| -> P {
            let value = |axis: &str| values[&root(&parent, &format!("{n}.{axis}"))];
            (value("x"), value("y"))
        };
        let points: HashMap<String, P> = names.iter().map(|n| (n.clone(), at(n))).collect();
        holds(a, &points).then_some(points)
    })
}

/// Whether `points` place `a`'s segments as their directions say, strictly,
/// and its landed vias on the track.
fn holds(a: &Construction, points: &HashMap<String, P>) -> bool {
    let segments = a.segments.iter().all(|s| {
        let (p, q) = (points[&s.start], points[&s.end]);
        match s.direction.as_known() {
            Some(Direction::RIGHT) => p.1 == q.1 && q.0 > p.0,
            Some(Direction::LEFT) => p.1 == q.1 && q.0 < p.0,
            Some(Direction::UP) => p.0 == q.0 && q.1 > p.1,
            Some(Direction::DOWN) => p.0 == q.0 && q.1 < p.1,
            _ => false,
        }
    });
    let landed = a
        .vias
        .iter()
        .all(|v| !v.on.is_set() || points[&v.id].1 == TRACK_Y);
    segments && landed
}

/// A witness placement of `a`: the pins' x's of one of a few placements
/// that hold it.
fn witness(a: &Construction) -> HashMap<String, P> {
    [(-30, 30), (30, -30), (0, 0)]
        .into_iter()
        .find_map(|(ux, lx)| realized(a, ux, lx))
        .unwrap_or_else(|| panic!("{}: no placement holds it", a.name))
}

/// A point under `t`, about the origin.
fn moved(t: Transform, (x, y): P) -> P {
    match t {
        Transform::MIRROR_X => (-x, y),
        Transform::MIRROR_Y => (x, -y),
        _ => (-x, -y),
    }
}

/// The rectangle of each cover of `a`'s copper groups at `points`, each
/// edge its member's: a segment's extent, a via's point.
fn covers(a: &Construction, points: &HashMap<String, P>) -> Vec<(String, [i64; 4])> {
    let extent = |member: &str| -> [i64; 4] {
        match a.segments.iter().find(|s| s.id == member) {
            Some(s) => {
                let (p, q) = (points[&s.start], points[&s.end]);
                [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)]
            }
            None => {
                let p = points[member];
                [p.0, p.1, p.0, p.1]
            }
        }
    };
    let side = |e: Option<&CoverEdge>| -> i64 {
        let e = e.expect("an edge");
        let r = extent(&e.member);
        match e.side.as_known() {
            Some(Edge::LEFT) => r[0],
            Some(Edge::BOTTOM) => r[1],
            Some(Edge::RIGHT) => r[2],
            _ => r[3],
        }
    };
    a.copper_groups
        .iter()
        .flat_map(|g| &g.covers)
        .map(|c| {
            (
                c.owner.clone(),
                [
                    side(c.left.as_option()),
                    side(c.bottom.as_option()),
                    side(c.right.as_option()),
                    side(c.top.as_option()),
                ],
            )
        })
        .collect()
}

#[test]
fn every_image_holds_the_transformed_points_of_its_alternative() {
    for f in [on_track(), direct(), feet(), stack()] {
        for t in TRANSFORMS {
            for a in &f.alternatives {
                let map = mapped(f, t, &a.name).expect("a map");
                let b = alternative(f, &map.to).expect("the image");
                let points = witness(a);
                // The image's points: each pin slot's the transformed point
                // of the slot that maps onto it, each node's its pair's.
                let mut image: HashMap<String, P> = HashMap::new();
                let pins = &f.slots.as_option().expect("slots").pins;
                for pin in pins.iter().map(String::as_str) {
                    let from = slot_under(f, t, pin);
                    image.insert(format!("${pin}"), moved(t, points[&format!("${from}")]));
                }
                for p in &map.nodes {
                    image.insert(p.second.clone(), moved(t, points[&p.first]));
                }
                let label = format!("{} {t:?}: {} onto {}", f.name, a.name, b.name);
                assert!(holds(b, &image), "{label}: {image:?}");
                // Each cover's rectangle moves with its points.
                let owner_of: HashMap<&str, &str> = map
                    .nodes
                    .iter()
                    .map(|p| (p.first.as_str(), p.second.as_str()))
                    .collect();
                let expected: Vec<(String, [i64; 4])> = covers(a, &points)
                    .into_iter()
                    .map(|(owner, [x0, y0, x1, y1])| {
                        let (p, q) = (moved(t, (x0, y0)), moved(t, (x1, y1)));
                        (
                            owner_of[owner.as_str()].to_string(),
                            [p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1)],
                        )
                    })
                    .collect();
                assert_eq!(covers(b, &image), expected, "{label}");
                for (_, [x0, y0, x1, y1]) in covers(a, &points) {
                    assert!(x0 <= x1 && y0 <= y1, "{label}: an inverted cover");
                }
            }
        }
    }
}

/// The on-track family's bindings for the site `s` of `g`, the pins `u` and
/// `l` across the track from `c` to `e`, on m1 and m2.
fn track_bindings() -> Bindings {
    Bindings::new(
        "s",
        "g",
        &[
            ("upper_pin", "u"),
            ("lower_pin", "l"),
            ("track_left", "c"),
            ("track_right", "e"),
            ("escape", "m1"),
            ("wire", "m2"),
        ],
    )
}

fn direct_bindings(site: &str) -> Bindings {
    Bindings::new(
        site,
        "g",
        &[
            ("upper_pin", "u"),
            ("lower_pin", "l"),
            ("escape", "m1"),
            ("wire", "m2"),
        ],
    )
}

/// A rail's end's bindings of the instance `station`, its strap's run from
/// `left` to `right` on m3 of 600 nm, its column on m2 from `end`.
fn rail_bindings(station: &str, left: &str, right: &str, end: &str) -> Bindings {
    let mut b = Bindings::new(
        station,
        "vss",
        &[
            ("strap_left", left),
            ("strap_right", right),
            ("rail_end", end),
            ("station", station),
            ("rail", "m1"),
            ("column", "m2"),
            ("strap", "m3"),
        ],
    );
    b.widths.insert("strap".into(), 600);
    b.left_out = ["separate_right", "on_strap", "on_strap_from_above"]
        .map(String::from)
        .into();
    b
}

#[test]
fn a_chained_site_takes_each_column_one_after_another() {
    // Two columns, `u@g` left of `v@g`, beyond `g`'s left end, under the
    // strap's run from `s/a` to `s/g`, split at `s.between.0`.
    let instances = [
        (
            "u".to_string(),
            rail_bindings(
                "u@g",
                "s/a",
                "s.between.0",
                &chained_item_name("s", "separate_left", "v", "v"),
            ),
        ),
        (
            "v".to_string(),
            rail_bindings("v@g", "s.between.0", "s/g", "g.left_end"),
        ),
    ];
    let site = chained(rail_end(), "s", &instances).expect("a site");
    assert_eq!(site.family, RAIL_END);
    assert_eq!(
        alternatives(&site),
        ["separate_left", "on_strap_from_below"]
    );
    assert_eq!(site.slots, ["u@g.station_via", "v@g.station_via"]);
    let separate = &site.alternatives[0];
    let ends: Vec<(&str, &str, &str, i64, bool)> = separate
        .segments
        .iter()
        .map(|x| {
            (
                x.name.as_str(),
                x.start.as_str(),
                x.end.as_str(),
                x.width,
                x.continues,
            )
        })
        .collect();
    assert_eq!(
        ends,
        [
            ("s.separate_left.u.strap", "s/a", "s.between.0", 600, false),
            (
                "s.separate_left.u.run",
                "s.separate_left.v.v",
                "s.separate_left.u.v",
                0,
                true
            ),
            ("s.separate_left.v.strap", "s.between.0", "s/g", 600, false),
            (
                "s.separate_left.v.run",
                "g.left_end",
                "s.separate_left.v.v",
                0,
                true
            ),
        ]
    );
    let places: Vec<(&str, Option<&str>)> = separate
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(Kind::Via(v)) => (v.name.as_str(), v.at.as_deref()),
            _ => panic!("a via"),
        })
        .collect();
    assert_eq!(
        places,
        [
            ("s.separate_left.u.v", Some("u@g")),
            ("s.separate_left.v.v", Some("v@g"))
        ]
    );
    let bound: Vec<(&str, &str)> = separate
        .bindings
        .iter()
        .map(|b| (b.slot.as_str(), b.node.as_str()))
        .collect();
    assert_eq!(
        bound,
        [
            ("u@g.station_via", "s.separate_left.u.v"),
            ("v@g.station_via", "s.separate_left.v.v")
        ]
    );
    // On the strap, the run passes through each column's via up from it.
    let on = &site.alternatives[1];
    let run: Vec<(&str, &str)> = on
        .segments
        .iter()
        .map(|x| (x.start.as_str(), x.end.as_str()))
        .collect();
    assert_eq!(
        run,
        [
            ("s/a", "s.on_strap_from_below.u.u"),
            ("s.on_strap_from_below.u.u", "s.between.0"),
            ("s.between.0", "s.on_strap_from_below.v.u"),
            ("s.on_strap_from_below.v.u", "s/g"),
        ]
    );
    // An alternative that one instance leaves out is no site's.
    let mut fewer = instances.clone();
    fewer[1].1.left_out.insert("on_strap_from_below".into());
    let site = chained(rail_end(), "s", &fewer).expect("a site");
    assert_eq!(alternatives(&site), ["separate_left"]);
    fewer[1].1.left_out.insert("separate_left".into());
    assert!(
        chained(rail_end(), "s", &fewer)
            .expect_err("none")
            .contains("that every instance offers")
    );
    // A statement that needs the station's via leaves out the column on the
    // strap's own layer, which has none.
    let mut flush = rail_bindings("v@g", "s/a", "s/g", "g.left_end");
    flush.left_out = [
        "separate_right",
        "on_strap_from_below",
        "on_strap_from_above",
    ]
    .map(String::from)
    .into();
    let site = chained(rail_end(), "s", &[("v".into(), flush.clone())]).expect("a site");
    assert_eq!(alternatives(&site), ["separate_left", "on_strap"]);
    flush.vias_named = true;
    let site = chained(rail_end(), "s", &[("v".into(), flush)]).expect("a site");
    assert_eq!(alternatives(&site), ["separate_left"]);
    // The rail's end's pin the own of the alternatives that take the rail's
    // metal on from it alone.
    let mut owning = instances.clone();
    owning[1].1.own_nodes.insert(
        "rail_end".into(),
        graph::Node {
            kind: Some(Kind::Pin(Box::new(graph::Pin {
                name: "g.left_end".into(),
                source: "g.rail".into(),
                ..Default::default()
            }))),
            ..Default::default()
        },
    );
    let site = chained(rail_end(), "s", &owning).expect("a site");
    let pins = |a: &graph::Alternative| -> Vec<String> {
        a.nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(Kind::Pin(p)) => Some(p.name.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(pins(&site.alternatives[0]), ["g.left_end"]);
    assert!(pins(&site.alternatives[1]).is_empty());
}

#[test]
fn chained_sites_state_each_others_images_instance_by_instance() {
    let left = |site: &str| {
        let mut b = rail_bindings(&format!("v@{site}"), "x", "y", "e");
        b.site = format!("v@{site}");
        b
    };
    let mut a = chained(rail_end(), "a", &[("v".into(), left("a"))]).expect("a");
    let mut right = left("b");
    right.left_out = ["separate_left", "on_strap", "on_strap_from_above"]
        .map(String::from)
        .into();
    let mut b = chained(rail_end(), "b", &[("w".into(), right)]).expect("b");
    let keys = [("v".to_string(), "w".to_string())];
    chained_images(
        rail_end(),
        Transform::MIRROR_X,
        "c",
        &mut a,
        Some(&mut b),
        &keys,
    )
    .expect("images");
    let (there, back) = (&a.images[0], &b.images[0]);
    assert!(inverse(there, back));
    assert!(inverse(back, there));
    let separate = &there.alternatives[0];
    assert_eq!(
        (separate.alternative.as_str(), separate.image.as_str()),
        ("separate_left", "separate_right")
    );
    assert_eq!(
        (
            separate.nodes[0].first.as_str(),
            separate.nodes[0].second.as_str()
        ),
        ("a.separate_left.v.v", "b.separate_right.w.v")
    );
    // A mirror across y maps a site onto itself, each column onto its own.
    let mut own = chained(rail_end(), "a", &[("v".into(), left("a"))]).expect("a");
    chained_images(
        rail_end(),
        Transform::MIRROR_Y,
        "m",
        &mut own,
        None,
        &[("v".into(), "v".into())],
    )
    .expect("its own image");
    assert!(inverse(&own.images[0], &own.images[0]));
    // A mirror across x can't map a site onto one of the same side.
    let mut c = chained(rail_end(), "c", &[("v".into(), left("c"))]).expect("c");
    let mut d = chained(rail_end(), "d", &[("v".into(), left("d"))]).expect("d");
    assert!(
        chained_images(
            rail_end(),
            Transform::MIRROR_X,
            "c",
            &mut c,
            Some(&mut d),
            &[("v".into(), "v".into())],
        )
        .expect_err("unoffered")
        .contains("doesn't offer")
    );
}

#[test]
fn a_chained_site_of_a_spans_two_ends_takes_each_columns_own_side() {
    // `u@g` beyond `g`'s right end and `v@h` beyond `h`'s left end, under
    // the strap's span from `s/g` to `s/h`, split at `s.between.0`: in
    // `separate` each takes its own rail's metal, in the strap's run both.
    let mut u = rail_bindings("u@g", "s/g", "s.between.0", "g.right_end");
    u.left_out = ["separate_left", "on_strap", "on_strap_from_above"]
        .map(String::from)
        .into();
    let v = rail_bindings("v@h", "s.between.0", "s/h", "h.left_end");
    let instances = [("u".to_string(), u), ("v".to_string(), v)];
    let taking = |name: &str, u: &str, v: &str| Taking {
        name: name.into(),
        taken: [
            ("u".to_string(), u.to_string()),
            ("v".to_string(), v.to_string()),
        ]
        .into(),
    };
    let takings = [
        taking("separate", "separate_right", "separate_left"),
        taking(
            "on_strap_from_below",
            "on_strap_from_below",
            "on_strap_from_below",
        ),
        // Either column on the strap alone, which `u` doesn't offer.
        taking("on_strap", "on_strap", "on_strap"),
    ];
    let mut site = chained_taking(rail_end(), "s", &instances, &takings).expect("a site");
    assert_eq!(alternatives(&site), ["separate", "on_strap_from_below"]);
    let runs: Vec<(&str, &str, i32)> = site.alternatives[0]
        .segments
        .iter()
        .filter(|x| x.continues)
        .map(|x| (x.start.as_str(), x.end.as_str(), x.direction.to_i32()))
        .collect();
    assert_eq!(
        runs,
        [
            ("g.right_end", "s.separate.u.v", Direction::RIGHT as i32),
            ("h.left_end", "s.separate.v.v", Direction::LEFT as i32),
        ]
    );
    assert_eq!(site.alternatives[0].preference_tier, 0);
    assert_eq!(site.alternatives[1].preference_tier, 1);
    // A mirror across x maps the site onto itself, each column onto the
    // other, its rail's metal onto the other's.
    let keys = [
        ("u".to_string(), "v".to_string()),
        ("v".to_string(), "u".to_string()),
    ];
    let offered: Vec<Taking> = takings[..2].to_vec();
    chained_images_taking(
        rail_end(),
        Transform::MIRROR_X,
        "c",
        (&mut site, &offered),
        None,
        &keys,
    )
    .expect("its own image");
    let own = &site.images[0];
    assert!(inverse(own, own));
    let separate = &own.alternatives[0];
    assert_eq!(
        (separate.alternative.as_str(), separate.image.as_str()),
        ("separate", "separate")
    );
    assert!(
        separate
            .nodes
            .iter()
            .any(|p| p.first == "s.separate.u.v" && p.second == "s.separate.v.v")
    );
    // Takings that don't mirror each other's sides are refused.
    let lopsided = [taking("separate", "separate_right", "separate_right")];
    let mut u_only = instances[0].1.clone();
    u_only.left_out.clear();
    let mut v_only = instances[1].1.clone();
    v_only.left_out.clear();
    let mut other = chained_taking(
        rail_end(),
        "t",
        &[("u".into(), u_only), ("v".into(), v_only)],
        &lopsided,
    )
    .expect("a site");
    assert!(
        chained_images_taking(
            rail_end(),
            Transform::MIRROR_X,
            "c",
            (&mut other, &lopsided),
            None,
            &keys,
        )
        .expect_err("unoffered")
        .contains("doesn't offer")
    );
}

fn alternatives(s: &graph::Site) -> Vec<&str> {
    s.alternatives.iter().map(|a| a.name.as_str()).collect()
}

#[test]
fn a_site_binds_its_slots_and_names_its_items_by_site_and_alternative() {
    let s = site(on_track(), &track_bindings()).expect("a site");
    assert_eq!(s.family, ON_TRACK);
    assert_eq!(s.slots, ["s.upper_via", "s.lower_via"]);
    assert_eq!(alternatives(&s).len(), 6);
    let aligned = &s.alternatives[0];
    let bound: Vec<(&str, &str)> = aligned
        .bindings
        .iter()
        .map(|b| (b.slot.as_str(), b.node.as_str()))
        .collect();
    assert_eq!(
        bound,
        [
            ("s.upper_via", "s.aligned.v"),
            ("s.lower_via", "s.aligned.v")
        ]
    );
    let Some(Kind::Via(v)) = &aligned.nodes[0].kind else {
        panic!("a via");
    };
    assert_eq!((v.bottom.as_str(), v.top.as_str()), ("m1", "m2"));
    let on = v.on.as_option().expect("landed");
    assert_eq!(
        (on.first.as_str(), on.second.as_str(), on.layer.as_str()),
        ("c", "e", "m2")
    );
    let ends: Vec<(&str, &str)> = aligned
        .segments
        .iter()
        .map(|x| (x.start.as_str(), x.end.as_str()))
        .collect();
    assert_eq!(ends, [("u", "s.aligned.v"), ("l", "s.aligned.v")]);
    // No access where the writer gives none.
    assert!(s.alternatives.iter().all(|a| a.accesses.is_empty()));
    let reach = &s.alternatives[2];
    assert_eq!(reach.name, "reach_upper_right");
    let group = &reach.copper_groups[0];
    assert_eq!(group.name, "s.reach_upper_right.group");
    assert_eq!(group.net, "g");
    assert_eq!(group.layer, "m1");
    assert_eq!(group.covers[0].owner, "s.reach_upper_right.turn");
    assert_eq!(group.area_waived, ["s.reach_upper_right.piece".to_string()]);
    // A two-vias site binds each slot to its own join's via.
    let two = &s.alternatives[1];
    assert_eq!(two.bindings[0].node, "s.two_vias.vu");
    assert_eq!(two.bindings[1].node, "s.two_vias.vl");
}

/// The feet's family's bindings for the site `f` of `vss`, the feet `u`
/// and `l` across the m5 track from `c` to `e`, their stubs on m4.
fn feet_bindings() -> Bindings {
    Bindings::new(
        "f",
        "vss",
        &[
            ("upper_pin", "u"),
            ("lower_pin", "l"),
            ("track_left", "c"),
            ("track_right", "e"),
            ("plate", "m4"),
            ("wire", "m5"),
        ],
    )
}

#[test]
fn a_feet_site_binds_the_plates_metal_and_its_stubs_reach_on_it() {
    let s = site(feet(), &feet_bindings()).expect("a site");
    assert_eq!(s.family, FEET_ON_TRACK);
    assert_eq!(s.slots, ["f.upper_via", "f.lower_via"]);
    assert_eq!(alternatives(&s), names(feet()));
    assert!(s.alternatives.iter().all(|a| a.accesses.is_empty()));
    let reach = s
        .alternatives
        .iter()
        .find(|a| a.name == "reach_lower_left")
        .expect("a reach");
    let stubs: Vec<(&str, &str, &str, &str)> = reach
        .segments
        .iter()
        .map(|x| {
            (
                x.name.as_str(),
                x.layer.as_str(),
                x.start.as_str(),
                x.end.as_str(),
            )
        })
        .collect();
    assert_eq!(
        stubs,
        [
            (
                "f.reach_lower_left.su",
                "m4",
                "u",
                "f.reach_lower_left.turn"
            ),
            ("f.reach_lower_left.sl", "m4", "l", "f.reach_lower_left.v"),
            (
                "f.reach_lower_left.piece",
                "m4",
                "f.reach_lower_left.turn",
                "f.reach_lower_left.v"
            ),
        ]
    );
    let group = &reach.copper_groups[0];
    assert_eq!((group.net.as_str(), group.layer.as_str()), ("vss", "m4"));
    let Some(Kind::Via(v)) = &reach.nodes[0].kind else {
        panic!("a via");
    };
    assert_eq!((v.bottom.as_str(), v.top.as_str()), ("m4", "m5"));
    assert_eq!(v.on.as_option().expect("landed").layer, "m5");
    // A reach from a foot that intent keeps to its own stub is left out, and
    // statements that ask two vias leave `two_vias` alone.
    let mut b = feet_bindings();
    b.allowed = vec![Intent::SHARED_VIA_ALLOWED, Intent::REACH_FROM_UPPER_ALLOWED];
    assert_eq!(
        alternatives(&site(feet(), &b).expect("a site")),
        [
            "aligned",
            "two_vias",
            "reach_lower_right",
            "reach_lower_left"
        ]
    );
    b.vias_distinct = true;
    assert_eq!(
        alternatives(&site(feet(), &b).expect("a site")),
        ["two_vias"]
    );
    // Beyond the envelope, the fallback's vias are the slots themselves.
    let items = fallback(feet(), &feet_bindings(), false).expect("a fallback");
    let vias: Vec<&str> = items
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(v)) => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(vias, ["f.upper_via", "f.lower_via"]);
}

#[test]
fn accesses_accompany_the_escapes_to_vias_of_the_pins_given_one() {
    let mut b = track_bindings();
    b.accesses.insert(
        "lower_pin".into(),
        Access {
            envelope: vec!["x".into()],
            own_vias: true,
        },
    );
    let s = site(on_track(), &b).expect("a site");
    for a in &s.alternatives {
        // The lower pin's access where its escape lands on a via, none
        // where it turns: a reach of the upper join's via.
        let expected = usize::from(!a.name.starts_with("reach_upper"));
        assert_eq!(a.accesses.len(), expected, "{}", a.name);
        for access in &a.accesses {
            assert_eq!(access.pin, "l");
            assert_eq!(access.side.as_known(), Some(AccessSide::UP));
            let own: Vec<String> = a
                .nodes
                .iter()
                .filter_map(|n| match &n.kind {
                    Some(Kind::Via(v)) => Some(v.name.clone()),
                    _ => None,
                })
                .collect();
            let mut envelope = vec!["x".to_string()];
            envelope.extend(own);
            assert_eq!(access.envelope, envelope, "{}", a.name);
        }
    }
}

#[test]
fn intents_and_via_statements_leave_out_alternatives() {
    let mut b = track_bindings();
    b.allowed = vec![Intent::SHARED_VIA_ALLOWED];
    let s = site(on_track(), &b).expect("a site");
    assert_eq!(alternatives(&s), ["aligned", "two_vias"]);
    b.allowed = vec![Intent::SHARED_VIA_ALLOWED, Intent::REACH_FROM_LOWER_ALLOWED];
    let s = site(on_track(), &b).expect("a site");
    assert_eq!(
        alternatives(&s),
        [
            "aligned",
            "two_vias",
            "reach_upper_right",
            "reach_upper_left"
        ]
    );
    b.allowed.clear();
    let s = site(on_track(), &b).expect("a site");
    assert_eq!(alternatives(&s), ["two_vias"]);
    // Conflicting statements of the two joins' vias: a via each.
    let mut b = track_bindings();
    b.vias_distinct = true;
    let s = site(on_track(), &b).expect("a site");
    assert_eq!(alternatives(&s), ["two_vias"]);
    // A statement that names a via slot of the direct family, which has
    // none: nothing is offered.
    let mut b = direct_bindings("s");
    b.vias_named = true;
    assert!(
        site(direct(), &b)
            .expect_err("no alternative")
            .contains("leave no alternative")
    );
    // The direct family without reach intents: aligned and bridged.
    let mut b = direct_bindings("s");
    b.allowed = vec![Intent::SHARED_VIA_ALLOWED, Intent::REACH_FROM_UPPER_ALLOWED];
    let s = site(direct(), &b).expect("a site");
    assert_eq!(
        alternatives(&s),
        [
            "aligned_m1",
            "bridged_right",
            "bridged_left",
            "bridged_straight"
        ]
    );
    assert!(s.slots.is_empty());
    // An unbound slot that an item names.
    let mut b = track_bindings();
    b.slots.remove("track_right");
    assert!(
        site(on_track(), &b)
            .expect_err("unbound")
            .contains("binds no 'track_right'")
    );
}

/// Whether `image`'s alternatives map onto `onto`'s and `back` reverses
/// each, its pairs reversed, as the lowering's check of images asks.
fn inverse(image: &graph::SiteImage, back: &graph::SiteImage) -> bool {
    image.alternatives.iter().all(|m| {
        back.alternatives.iter().any(|b| {
            b.alternative == m.image
                && b.image == m.alternative
                && b.nodes.len() == m.nodes.len()
                && m.nodes.iter().all(|p| {
                    b.nodes
                        .iter()
                        .any(|q| q.first == p.second && q.second == p.first)
                })
        })
    })
}

#[test]
fn paired_sites_state_each_others_images_and_their_inverses() {
    for (f, bind) in [
        (on_track(), track_bindings as fn() -> Bindings),
        (direct(), || direct_bindings("s")),
    ] {
        for t in TRANSFORMS {
            let mut a = site(
                f,
                &Bindings {
                    site: "a".into(),
                    ..bind()
                },
            )
            .expect("a");
            let mut b = site(
                f,
                &Bindings {
                    site: "b".into(),
                    ..bind()
                },
            )
            .expect("b");
            images(f, t, "c", &mut a, &mut b).expect("images");
            let (there, back) = (&a.images[0], &b.images[0]);
            assert_eq!((there.site.as_str(), back.site.as_str()), ("b", "a"));
            assert_eq!(there.correspondence, "c");
            assert!(inverse(there, back), "{} {t:?}", f.name);
            assert!(inverse(back, there), "{} {t:?}", f.name);
            for m in &there.alternatives {
                assert_eq!(m.image, mapped(f, t, &m.alternative).expect("a map").to);
                for p in &m.nodes {
                    assert!(p.first.starts_with(&format!("a.{}.", m.alternative)));
                    assert!(p.second.starts_with(&format!("b.{}.", m.image)));
                }
            }
        }
    }
    // A self-mirrored site's image is its own inverse.
    let mut s = site(direct(), &direct_bindings("s")).expect("s");
    self_image(direct(), Transform::HALF_TURN, "c", &mut s).expect("an image");
    assert!(inverse(&s.images[0], &s.images[0]));
    let jog = s.images[0]
        .alternatives
        .iter()
        .find(|m| m.alternative == "jog_right")
        .expect("a jog");
    assert_eq!(jog.image, "jog_right");
    assert_eq!(jog.nodes[0].first, "s.jog_right.ju");
    assert_eq!(jog.nodes[0].second, "s.jog_right.jl");
    // An image that the other site doesn't offer: the intents left the
    // reaches from the lower join out of one.
    let mut a = site(on_track(), &track_bindings()).expect("a");
    let mut b = site(
        on_track(),
        &Bindings {
            site: "b".into(),
            allowed: vec![Intent::SHARED_VIA_ALLOWED, Intent::REACH_FROM_LOWER_ALLOWED],
            ..track_bindings()
        },
    )
    .expect("b");
    assert!(
        images(on_track(), Transform::MIRROR_Y, "c", &mut a, &mut b)
            .expect_err("unoffered")
            .contains("doesn't offer")
    );
}

#[test]
fn a_placement_outside_the_envelope_takes_its_fallback_plainly() {
    let items = fallback(on_track(), &track_bindings(), false).expect("two vias");
    let names: Vec<&str> = items
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(Kind::Via(v)) => v.name.as_str(),
            _ => panic!("a via"),
        })
        .collect();
    assert_eq!(names, ["s.upper_via", "s.lower_via"]);
    assert_eq!(items.segments[0].end, "s.upper_via");
    assert!(items.copper_groups.is_empty());
    // The direct family bridges right where the lower pin stands right, left
    // where the upper one does.
    let right = fallback(direct(), &direct_bindings("s"), false).expect("a bridge");
    let left = fallback(direct(), &direct_bindings("s"), true).expect("a bridge");
    let bridge = |i: &Items| {
        let b = i
            .segments
            .iter()
            .find(|s| s.name == "s.bridge")
            .expect("the bridge");
        (b.direction.as_known(), b.start_overhang && b.end_overhang)
    };
    assert_eq!(bridge(&right), (Some(Direction::RIGHT), true));
    assert_eq!(bridge(&left), (Some(Direction::LEFT), true));
    assert_eq!(right.nodes.len(), 2);
}

#[test]
fn the_envelope_is_a_multiple_of_the_pitch_that_the_writer_gives() {
    assert_eq!(envelope_nm(on_track(), 460), 2760);
    assert_eq!(envelope_nm(direct(), 280), 1680);
    assert!(opens(on_track(), 280, 1680));
    assert!(opens(on_track(), 280, -1680));
    assert!(!opens(on_track(), 280, 1685));
}

/// The stepped via stack's bindings for the site `s` of `g`, the pin `p`
/// below its track from `c` to `e` where `below`, from m1 past m2 to m3.
fn stack_bindings(below: bool) -> Bindings {
    let mut b = Bindings::new(
        "s",
        "g",
        &[
            ("pin", "p"),
            ("track_left", "c"),
            ("track_right", "e"),
            ("bottom", "m1"),
            ("mid", "m2"),
            ("top", "m3"),
        ],
    );
    b.pin_below = below;
    b
}

#[test]
fn a_stepped_via_stack_offers_the_alternatives_of_its_pins_side() {
    assert_eq!(
        names(stack()),
        [
            "stacked_down",
            "lifted_down",
            "step_right_down",
            "step_left_down",
            "stacked_up",
            "lifted_up",
            "step_right_up",
            "step_left_up"
        ]
    );
    let slots = stack().slots.as_option().expect("slots");
    assert_eq!(slots.pins, ["pin"]);
    assert_eq!(slots.vias, ["low_via", "high_via"]);
    // The stacked via first, then the steps, which design intent allows.
    for a in &stack().alternatives {
        let stacked = a.name.starts_with("stacked");
        assert_eq!(a.preference_tier, i32::from(!stacked), "{}", a.name);
        assert_eq!(a.requires_intent.is_empty(), stacked, "{}", a.name);
        let bound: Vec<(&str, &str)> = a
            .bindings
            .iter()
            .map(|b| (b.slot.as_str(), b.node.as_str()))
            .collect();
        if stacked {
            assert_eq!(bound, [("low_via", "v"), ("high_via", "v")], "{}", a.name);
            assert!(a.copper_groups.is_empty());
            continue;
        }
        assert_eq!(
            bound,
            [("low_via", "v_low"), ("high_via", "v_high")],
            "{}",
            a.name
        );
        // The lower via on the middle metal, the upper one onto the track,
        // one copper group on the middle metal whose step takes its area
        // from the group.
        let via = |id: &str| a.vias.iter().find(|v| v.id == id).expect(id);
        assert_eq!(
            (via("v_low").bottom.as_str(), via("v_low").top.as_str()),
            ("$bottom", "$mid")
        );
        assert!(!via("v_low").on.is_set());
        let on = via("v_high").on.as_option().expect("a landing");
        assert_eq!(on.layer, "$top");
        let [g] = a.copper_groups.as_slice() else {
            panic!("{}: one group", a.name)
        };
        assert_eq!(g.layer, "$mid");
        assert_eq!(g.members, ["v_low", "step", "v_high"]);
        assert_eq!(g.area_waived, ["step"]);
        assert!(g.covers.is_empty());
    }
    let envelope = stack().envelope.as_option().expect("an envelope");
    assert_eq!(envelope.fallback_alternative, "stacked_down");
    // A pin above its track: the alternatives that escape down; below it,
    // up.
    let above = site(stack(), &stack_bindings(false)).expect("a site");
    assert_eq!(
        alternatives(&above),
        [
            "stacked_down",
            "lifted_down",
            "step_right_down",
            "step_left_down"
        ]
    );
    assert_eq!(above.slots, ["s.low_via", "s.high_via"]);
    let below = site(stack(), &stack_bindings(true)).expect("a site");
    assert_eq!(
        alternatives(&below),
        ["stacked_up", "lifted_up", "step_right_up", "step_left_up"]
    );
    for a in &below.alternatives {
        assert_eq!(a.accesses.len(), 0, "{}: no access given", a.name);
        let e = a.segments.iter().find(|s| s.start == "p").expect("escape");
        assert_eq!(e.direction.as_known(), Some(Direction::UP));
    }
    // Without the intent, the stacked via alone; the pin's access where the
    // writer gives one.
    let mut b = stack_bindings(false);
    b.allowed.retain(|i| *i != Intent::STEP_ALLOWED);
    b.accesses.insert("pin".into(), Access::default());
    let s = site(stack(), &b).expect("a site");
    assert_eq!(alternatives(&s), ["stacked_down"]);
    assert_eq!(s.alternatives[0].accesses[0].landing, "s.stacked_down.v");
    // Statements that ask the two levels apart leave out the stacked via.
    let mut b = stack_bindings(true);
    b.vias_distinct = true;
    let s = site(stack(), &b).expect("a site");
    assert_eq!(
        alternatives(&s),
        ["lifted_up", "step_right_up", "step_left_up"]
    );
    // No transform exchanges the stack's levels, as it does two joins'.
    for t in TRANSFORMS {
        assert_eq!(slot_under(stack(), t, "low_via"), "low_via");
        assert_eq!(slot_under(stack(), t, "high_via"), "high_via");
        assert_eq!(slot_under(stack(), t, "pin"), "pin");
    }
    assert_eq!(
        slot_under(on_track(), Transform::MIRROR_Y, "upper_via"),
        "lower_via"
    );
}

#[test]
fn a_stepped_via_stacks_images_take_its_pin_across_the_track() {
    let to = |t: Transform, n: &str| mapped(stack(), t, n).expect(n).to.clone();
    assert_eq!(to(Transform::MIRROR_X, "stacked_down"), "stacked_down");
    assert_eq!(to(Transform::MIRROR_X, "lifted_up"), "lifted_up");
    assert_eq!(to(Transform::MIRROR_X, "step_right_down"), "step_left_down");
    assert_eq!(to(Transform::MIRROR_Y, "stacked_down"), "stacked_up");
    assert_eq!(to(Transform::MIRROR_Y, "lifted_down"), "lifted_up");
    assert_eq!(to(Transform::MIRROR_Y, "step_right_down"), "step_right_up");
    assert_eq!(to(Transform::HALF_TURN, "step_right_down"), "step_left_up");
    assert_eq!(to(Transform::HALF_TURN, "stacked_up"), "stacked_down");
    // Two sites whose pins stand on either side of their tracks are images
    // under a mirror across y; under a mirror across x, two on one side.
    for (t, below) in [
        (Transform::MIRROR_X, false),
        (Transform::MIRROR_Y, true),
        (Transform::HALF_TURN, true),
    ] {
        let mut a = site(stack(), &stack_bindings(false)).expect("a site");
        let mut b = stack_bindings(below);
        b.site = "t".into();
        let mut b = site(stack(), &b).expect("a site");
        images(stack(), t, "c", &mut a, &mut b).expect("images");
        assert!(inverse(&a.images[0], &b.images[0]), "{t:?}");
        // A site on the wrong side has no image of its alternatives.
        let mut c = stack_bindings(!below);
        c.site = "u".into();
        let mut c = site(stack(), &c).expect("a site");
        assert!(image(stack(), t, "c", &a, &c).is_err(), "{t:?}");
        let _ = &mut c;
    }
    // A site can't be its own image under a transform that takes its pin
    // across the track.
    let mut s = site(stack(), &stack_bindings(false)).expect("a site");
    assert!(self_image(stack(), Transform::MIRROR_Y, "c", &mut s).is_err());
    self_image(stack(), Transform::MIRROR_X, "c", &mut s).expect("its own image");
}

#[test]
fn a_one_join_family_is_refused_where_its_pins_side_is_unclear() {
    refused_with(
        STEPPED_VIA_STACK,
        |f| f.slots.get_or_insert_default().pins.push("other".into()),
        "its segments and landings leave",
    );
    refused_with(
        STEPPED_VIA_STACK,
        |f| {
            let a = alt(f, "lifted_down");
            for s in &mut a.segments {
                if s.id == "e" {
                    s.direction = EnumValue::from(Direction::RIGHT);
                }
            }
            a.accesses.clear();
        },
        "leaves its one pin by other than one segment up or down",
    );
    refused_with(
        STEPPED_VIA_STACK,
        |f| f.envelope.get_or_insert_default().fallback_alternative = "stacked_up".into(),
        "a one-join family's fallback is its pin's above the track",
    );
    refused_with(
        STEPPED_VIA_STACK,
        |f| {
            let m = symmetry(f, Transform::MIRROR_Y)
                .maps
                .iter_mut()
                .find(|m| m.from == "lifted_down")
                .expect("a map");
            m.to = "step_right_up".into();
        },
        "maps",
    );
    refused_with(
        STEPPED_VIA_STACK,
        |f| {
            f.slots.get_or_insert_default().pins = vec!["a".into(), "b".into(), "c".into()];
        },
        "3 pin slots",
    );
}

#[test]
fn a_stepped_via_stacks_fallback_is_its_stacked_via_which_its_writer_keeps_plain() {
    // The stacked via binds both levels to one via, which no plain via can
    // be named for both: its writer keeps its own plain via instead.
    let refusal = fallback(stack(), &stack_bindings(false), false).expect_err("two slots");
    assert!(
        refusal.contains("'stacked_down' binds two slots"),
        "{refusal}"
    );
    let refusal = fallback(stack(), &stack_bindings(true), false).expect_err("two slots");
    assert!(
        refusal.contains("'stacked_up' binds two slots"),
        "{refusal}"
    );
}

#[test]
fn a_lifted_stepped_via_stack_keeps_off_track_vias_out_of_its_access_envelope() {
    for below in [false, true] {
        let mut bindings = stack_bindings(below);
        bindings.accesses.insert(
            "pin".into(),
            Access {
                envelope: vec!["other_sd".into()],
                own_vias: true,
            },
        );
        let made = site(stack(), &bindings).expect("a site");
        let suffix = if below { "up" } else { "down" };
        let env = |alt: &str| -> &[String] {
            &made
                .alternatives
                .iter()
                .find(|a| a.name == alt)
                .expect("alternative")
                .accesses[0]
                .envelope
        };
        let stacked = format!("stacked_{suffix}");
        assert_eq!(
            env(&stacked),
            &[
                "other_sd".to_string(),
                item_name(&bindings.site, &stacked, "v")
            ]
        );
        let right = format!("step_right_{suffix}");
        assert_eq!(
            env(&right),
            &[
                "other_sd".to_string(),
                item_name(&bindings.site, &right, "v_low"),
                item_name(&bindings.site, &right, "v_high"),
            ]
        );
        let lifted = format!("lifted_{suffix}");
        assert_eq!(env(&lifted), &[item_name(&bindings.site, &lifted, "v_low")]);
    }
}
