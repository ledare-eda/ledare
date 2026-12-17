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
}

/// A detail that names its frame's axes is labelled by the frame where the
/// frame is turned a quarter in the cell measured: a gate's direction, a
/// source's side, the centroids' axes, and a plate's sizes and rows, not a
/// finger's or a strip's, which are along its own gate or current. Of a
/// frame that isn't turned, or of a rule that names no axis, it isn't.
#[test]
fn a_detail_that_names_a_turned_frame_s_axes_is_labelled_by_it() {
    let gates = rule("gate_direction", "every gate along y", "X1");
    assert_eq!(axes_of(&gates, MOSFETS, "X1", true), "X1");
    assert_eq!(
        shown(&gates, &axes_of(&gates, MOSFETS, "X1/X2", true)),
        "every gate along y (axes of X1/X2)"
    );
    assert_eq!(axes_of(&gates, MOSFETS, "X1", false), "");
    assert_eq!(axes_of(&gates, MOSFETS, "", true), "");
    for word in [
        "current_direction",
        "interdigitation",
        "common_centroid",
        "equal_second_moments",
    ] {
        assert_eq!(axes_of(&rule(word, "", ""), STRIPS, "X1", true), "X1");
    }
    for word in ["unit_devices", "non_minimum_size", "compact_placement"] {
        let found = rule(word, "", "");
        assert_eq!(axes_of(&found, PLATES, "X1", true), "X1", "{word}");
        assert_eq!(axes_of(&found, MOSFETS, "X1", true), "", "{word}");
        assert_eq!(axes_of(&found, STRIPS, "X1", true), "", "{word}");
    }
    for word in ["end_dummies", "equal_metal_coverage", "equal_wiring"] {
        assert_eq!(axes_of(&rule(word, "", ""), PLATES, "X1", true), "");
    }
    // Both labels, the names' first.
    let compact = rule("compact_placement", "X3/C1's plates in the array", "X1");
    assert_eq!(
        shown(&compact, "X1"),
        "X3/C1's plates in the array (names of X1) (axes of X1)"
    );
}
