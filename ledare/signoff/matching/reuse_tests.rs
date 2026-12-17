// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use matching_measures::Part;

use super::*;

/// The same wiring alone is inherited; every other rule, and a word that
/// names no rule, is measured again.
#[test]
fn the_same_wiring_alone_is_inherited() {
    for named in match_properties::GEOMETRY {
        let expected = if named.property == Geometry::EQUAL_WIRING {
            Reuse::Inherited
        } else {
            Reuse::Remeasured
        };
        assert_eq!(of(named.property), expected, "{}", named.word);
        assert_eq!(of_rule(named.word), expected, "{}", named.word);
    }
    assert_eq!(of(Geometry::GEOMETRY_UNSPECIFIED), Reuse::Remeasured);
    assert_eq!(of_rule("no_such_rule"), Reuse::Remeasured);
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
    assert_eq!(shown(&rule("equal_wiring", wiring, "")), wiring);
    assert_eq!(
        shown(&rule("equal_wiring", wiring, "XH/XG")),
        format!("{wiring} (names of XH/XG)")
    );
    let crossing = "100 % of M0's gate area under m2 of mid_over";
    assert_eq!(
        shown(&rule("no_unrelated_conductors", crossing, "XH")),
        format!("{crossing} (names of XH)")
    );
    let gates = "every gate along y";
    assert_eq!(shown(&rule("gate_direction", gates, "X1")), gates);
}
