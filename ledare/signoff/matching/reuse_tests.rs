// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use matching_measures::Part;

use super::*;

const MOSFETS: Devices = Devices::Mosfets;
const STRIPS: Devices = Devices::Passives(Kind::Resistor);
const PLATES: Devices = Devices::Passives(Kind::Capacitor);

/// The eight rules intrinsic to a child's drawing and the same wiring are
/// inherited; the rules that the parent's shapes near the child change are
/// measured along the group's frame; a transistor group's runs of
/// diffusion, contacts and end dummies are measured where the parent
/// places it, and a passive group's end dummies along its frame. A word
/// that names no rule is measured where the parent places it.
#[test]
fn each_rule_has_one_answer_for_each_kind_of_device() {
    let inherited = [
        Geometry::UNIT_DEVICES,
        Geometry::GATE_DIRECTION,
        Geometry::PROXIMITY,
        Geometry::CURRENT_DIRECTION,
        Geometry::INTERDIGITATION,
        Geometry::NON_MINIMUM_SIZE,
        Geometry::COMMON_CENTROID,
        Geometry::EQUAL_SECOND_MOMENTS,
        Geometry::EQUAL_WIRING,
    ];
    let framed = [
        Geometry::EQUAL_METAL_COVERAGE,
        Geometry::NO_MIM_ABOVE,
        Geometry::NO_UNRELATED_CONDUCTORS,
        Geometry::EQUAL_WELL_EDGES,
        Geometry::SAME_WELL,
        Geometry::COMPACT_PLACEMENT,
    ];
    let active = [
        Geometry::END_DUMMIES,
        Geometry::EQUAL_DIFFUSION_LENGTHS,
        Geometry::SAME_CONTACT_POSITIONS,
    ];
    assert_eq!(
        inherited.len() + framed.len() + active.len(),
        match_properties::GEOMETRY.len()
    );
    for named in match_properties::GEOMETRY {
        let property = named.property;
        let (mosfets, passives) = if inherited.contains(&property) {
            (Reuse::Inherited, Reuse::Inherited)
        } else if framed.contains(&property) {
            (Reuse::Framed, Reuse::Framed)
        } else if property == Geometry::END_DUMMIES {
            (Reuse::Flat, Reuse::Framed)
        } else {
            assert!(active.contains(&property), "{}", named.word);
            // Neither applies to a passive, which nothing changes then.
            (Reuse::Flat, Reuse::Inherited)
        };
        assert_eq!(of(property, MOSFETS), mosfets, "{}", named.word);
        assert_eq!(of_rule(named.word, MOSFETS), mosfets, "{}", named.word);
        for devices in [STRIPS, PLATES] {
            assert_eq!(of(property, devices), passives, "{}", named.word);
            assert_eq!(of_rule(named.word, devices), passives, "{}", named.word);
        }
    }
    assert_eq!(of(Geometry::GEOMETRY_UNSPECIFIED, MOSFETS), Reuse::Flat);
    assert_eq!(of_rule("no_such_rule", PLATES), Reuse::Flat);
}

/// Each rule that a placement's surroundings can change is reopened by the
/// facts of the trigger table that can change it: the metal over the
/// array, MIM's top plate, any conductor or joined ports, wells within
/// reach, devices at the box, a transistor group's active shapes; a rule
/// without a block's measurement by everything. `Reuse` follows: nothing
/// reaches an inherited rule, active shapes or everything a rule measured
/// where the parent places it, and the rest a rule along its frame.
#[test]
fn each_rule_is_reached_by_the_facts_that_can_change_it() {
    use Geometry as G;
    let cases = [
        (G::EQUAL_METAL_COVERAGE, Reach::Metal, Reach::Metal),
        (G::NO_MIM_ABOVE, Reach::Mim, Reach::Mim),
        (
            G::NO_UNRELATED_CONDUCTORS,
            Reach::Conductors,
            Reach::Conductors,
        ),
        (G::EQUAL_WELL_EDGES, Reach::Wells, Reach::Wells),
        (G::SAME_WELL, Reach::Wells, Reach::Wells),
        (G::COMPACT_PLACEMENT, Reach::Devices, Reach::Devices),
        (G::END_DUMMIES, Reach::Active, Reach::Devices),
        (G::EQUAL_DIFFUSION_LENGTHS, Reach::Active, Reach::Nothing),
        (G::SAME_CONTACT_POSITIONS, Reach::Active, Reach::Nothing),
        (
            G::GEOMETRY_UNSPECIFIED,
            Reach::Everything,
            Reach::Everything,
        ),
    ];
    for named in match_properties::GEOMETRY {
        let found = cases.iter().find(|(p, _, _)| *p == named.property);
        let (mosfets, passives) = found.map_or((Reach::Nothing, Reach::Nothing), |c| (c.1, c.2));
        assert_eq!(reach(named.property, MOSFETS), mosfets, "{}", named.word);
        assert_eq!(
            reach_of_rule(named.word, MOSFETS),
            mosfets,
            "{}",
            named.word
        );
        for devices in [STRIPS, PLATES] {
            assert_eq!(reach(named.property, devices), passives, "{}", named.word);
        }
    }
    assert_eq!(reach_of_rule("no_such_rule", MOSFETS), Reach::Everything);
    for (property, _, _) in cases {
        for devices in [MOSFETS, STRIPS, PLATES] {
            let reuse = match reach(property, devices) {
                Reach::Nothing => Reuse::Inherited,
                Reach::Active | Reach::Everything => Reuse::Flat,
                _ => Reuse::Framed,
            };
            assert_eq!(of(property, devices), reuse, "{property:?}");
        }
    }
}

fn rule(word: &str, detail: &str, namespace: &str) -> MeasuredRule {
    MeasuredRule {
        rule: word.to_string(),
        value: 12.5,
        limit: 10.0,
        unit: "%".to_string(),
        passed: false,
        detail: detail.to_string(),
        namespace: namespace.to_string(),
        inapplicable: String::new(),
        crossings: Vec::new(),
        estimate: String::new(),
        parts: vec![("s".to_string(), Part::Float(12.5))],
    }
}

/// A detail measured in a placed cell that names its nets or drawings is
/// labelled by the cell's path; one measured here, or naming the members
/// alone, is shown as it is.
#[test]
fn a_detail_of_a_placed_cell_s_names_is_labelled_by_its_path() {
    let wiring = "each member's wiring on s to its pin: M0 1 ohms, M1 2 ohms";
    assert_eq!(shown(&rule("equal_wiring", wiring, ""), ""), wiring);
    assert_eq!(
        shown(&rule("equal_wiring", wiring, "XH/XG"), ""),
        format!("{wiring} (names of XH/XG)")
    );
    let crossing = "100 % of M0's gate area under m2 of mid_over";
    assert_eq!(
        shown(&rule("no_unrelated_conductors", crossing, "XH"), ""),
        format!("{crossing} (names of XH)")
    );
    let gates = "every gate along y";
    assert_eq!(shown(&rule("gate_direction", gates, "X1"), ""), gates);
    // Of no other net, or no other device in the array, the words name
    // nothing of the cell's.
    let none = "no other nets' conductors over or under the gates";
    let clear = MeasuredRule {
        value: 0.0,
        ..rule("no_unrelated_conductors", none, "XH")
    };
    assert_eq!(shown(&clear, ""), none);
    let array = "nothing else in the group's array; its widest gaps 1 um in a row";
    let mut compact = rule("compact_placement", array, "X1");
    compact.parts = vec![
        ("gap".to_string(), Part::Float(1.0)),
        ("others".to_string(), Part::Int(0)),
    ];
    assert_eq!(shown(&compact, ""), array);
    let others = "X1/M3's fingers in the group's array";
    compact.detail = others.to_string();
    compact.parts[1].1 = Part::Int(1);
    assert_eq!(shown(&compact, ""), format!("{others} (names of X1)"));
}

/// A detail that names its frame's axes is labelled by the frame where the
/// frame is turned a quarter in the cell measured (every axis-naming rule:
/// a gate's direction, a source's side, the centroids' and second moments'
/// axes, and a plate's sizes and rows, not a finger's or a strip's), or
/// mirrored / turned 180 degrees where the detail names a side or signed
/// offset (`current_direction`, and 3+-member `common_centroid` /
/// `interdigitation` above 10 nm). Aligned, inapplicable, or rules that
/// name no affected axis stay unlabelled.
#[test]
fn a_detail_that_names_a_turned_frame_s_axes_is_labelled_by_it() {
    let gates = rule("gate_direction", "every gate along y", "X1");
    assert_eq!(axes_of(&gates, MOSFETS, 2, "X1", Orientation::Turned), "X1");
    assert_eq!(
        shown(
            &gates,
            &axes_of(&gates, MOSFETS, 2, "X1/X2", Orientation::Turned)
        ),
        "every gate along y (axes of X1/X2)"
    );
    assert_eq!(axes_of(&gates, MOSFETS, 2, "X1", Orientation::Aligned), "");
    assert_eq!(axes_of(&gates, MOSFETS, 2, "X1", Orientation::Reversed), "");
    assert_eq!(axes_of(&gates, MOSFETS, 2, "", Orientation::Turned), "");
    for word in [
        "current_direction",
        "interdigitation",
        "common_centroid",
        "equal_second_moments",
    ] {
        assert_eq!(
            axes_of(&rule(word, "", ""), STRIPS, 2, "X1", Orientation::Turned),
            "X1"
        );
    }
    for word in ["unit_devices", "non_minimum_size", "compact_placement"] {
        let found = rule(word, "", "");
        assert_eq!(
            axes_of(&found, PLATES, 2, "X1", Orientation::Turned),
            "X1",
            "{word}"
        );
        assert_eq!(
            axes_of(&found, PLATES, 2, "X1", Orientation::Reversed),
            "",
            "{word}"
        );
        assert_eq!(
            axes_of(&found, MOSFETS, 2, "X1", Orientation::Turned),
            "",
            "{word}"
        );
        assert_eq!(
            axes_of(&found, STRIPS, 2, "X1", Orientation::Turned),
            "",
            "{word}"
        );
    }
    for word in ["end_dummies", "equal_metal_coverage", "equal_wiring"] {
        assert_eq!(
            axes_of(&rule(word, "", ""), PLATES, 2, "X1", Orientation::Turned),
            ""
        );
        assert_eq!(
            axes_of(&rule(word, "", ""), PLATES, 2, "X1", Orientation::Reversed),
            ""
        );
    }
    // Mirrored or 180-degree frames label directed/signed details alone.
    assert_eq!(
        axes_of(
            &rule("current_direction", "", ""),
            MOSFETS,
            2,
            "X1",
            Orientation::Reversed
        ),
        "X1"
    );
    assert_eq!(
        axes_of(
            &rule("equal_second_moments", "", ""),
            PLATES,
            3,
            "X1",
            Orientation::Reversed
        ),
        ""
    );
    let failing_cc = MeasuredRule {
        passed: false,
        value: 24.0,
        ..rule("common_centroid", "", "")
    };
    let passing_cc = MeasuredRule {
        passed: true,
        value: 0.0,
        ..rule("common_centroid", "", "")
    };
    assert_eq!(
        axes_of(&failing_cc, PLATES, 3, "X1", Orientation::Reversed),
        "X1"
    );
    assert_eq!(
        axes_of(&failing_cc, PLATES, 2, "X1", Orientation::Reversed),
        ""
    );
    assert_eq!(
        axes_of(&passing_cc, PLATES, 3, "X1", Orientation::Reversed),
        ""
    );
    let nonzero_inter = MeasuredRule {
        passed: false,
        value: 0.5,
        ..rule("interdigitation", "", "")
    };
    let zero_inter = MeasuredRule {
        passed: true,
        value: 0.0,
        ..rule("interdigitation", "", "")
    };
    assert_eq!(
        axes_of(&nonzero_inter, PLATES, 3, "X1", Orientation::Reversed),
        "X1"
    );
    assert_eq!(
        axes_of(&nonzero_inter, PLATES, 2, "X1", Orientation::Reversed),
        ""
    );
    assert_eq!(
        axes_of(&zero_inter, PLATES, 3, "X1", Orientation::Reversed),
        ""
    );
    // A rule that doesn't apply to plates says why, naming no axis.
    for word in ["gate_direction", "current_direction"] {
        let inapplicable = MeasuredRule {
            inapplicable: "a plate carries no current along it".to_string(),
            ..rule(
                word,
                "doesn't apply: a plate carries no current along it",
                "",
            )
        };
        assert_eq!(
            axes_of(&inapplicable, PLATES, 2, "X1", Orientation::Turned),
            "",
            "{word}"
        );
        assert_eq!(
            axes_of(&inapplicable, PLATES, 2, "X1", Orientation::Reversed),
            "",
            "{word}"
        );
    }
    // Both labels, the names' first.
    let mut compact = rule("compact_placement", "X3/C1's plates in the array", "X1");
    compact.parts = vec![("others".to_string(), Part::Int(1))];
    assert_eq!(
        shown(&compact, "X1"),
        "X3/C1's plates in the array (names of X1) (axes of X1)"
    );
}
