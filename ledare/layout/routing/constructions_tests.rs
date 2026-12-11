// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The catalogue's structural proofs (proposals/lowering_construction_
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
        |f| alt(f, "aligned").segments[0].end = "$track_left".into(),
        "which is neither a pin slot nor a node of its own",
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
    for f in [on_track(), direct(), feet()] {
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
    let names: Vec<String> = a
        .vias
        .iter()
        .map(|v| v.id.clone())
        .chain(a.junctions.iter().map(|j| j.id.clone()))
        .chain(["$upper_pin".to_string(), "$lower_pin".to_string()])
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
    let mut ok = fix(&parent, "$upper_pin.x".into(), ux)
        && fix(&parent, "$upper_pin.y".into(), PIN_Y)
        && fix(&parent, "$lower_pin.x".into(), lx)
        && fix(&parent, "$lower_pin.y".into(), -PIN_Y);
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
    for f in [on_track(), direct(), feet()] {
        for t in TRANSFORMS {
            for a in &f.alternatives {
                let map = mapped(f, t, &a.name).expect("a map");
                let b = alternative(f, &map.to).expect("the image");
                let points = witness(a);
                // The image's points: each pin slot's the transformed point
                // of the slot that maps onto it, each node's its pair's.
                let mut image: HashMap<String, P> = HashMap::new();
                for pin in ["upper_pin", "lower_pin"] {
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
