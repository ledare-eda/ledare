// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

fn port(name: &str, group: &str) -> Port {
    Port {
        name: name.to_string(),
        group: group.to_string(),
        ..Default::default()
    }
}

#[test]
fn groups_follow_flat_declaration_order() {
    let ports = vec![
        port("top", ""),
        port("b0", "bottom_plates"),
        port("b1", "bottom_plates"),
        port("bd", "bottom_plates"),
        port("out0", "outputs"),
        port("vss", ""),
    ];
    let found = of_ports(&ports);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].name, "bottom_plates");
    assert_eq!(
        found[0]
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["b0", "b1", "bd"]
    );
    assert_eq!(found[1].name, "outputs");
    assert_eq!(
        found[1]
            .ports
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["out0"]
    );
    assert_eq!(names(&ports), ["bottom_plates", "outputs"]);
    assert_eq!(
        lookup(&ports, "bottom_plates")
            .unwrap()
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["b0", "b1", "bd"]
    );
    assert_eq!(find(&ports, ""), None);
}

#[test]
fn lookup_error_lists_available_groups() {
    let ports = vec![
        port("b0", "bottom_plates"),
        port("o0", "outputs"),
        port("vss", ""),
    ];
    let err = lookup(&ports, "missing").unwrap_err();
    assert_eq!(err.name, "missing");
    assert_eq!(err.available, ["bottom_plates", "outputs"]);
    assert_eq!(
        err.to_string(),
        "no port group 'missing' (available port groups: 'bottom_plates', 'outputs')"
    );

    let ungrouped = vec![port("a", ""), port("vss", "")];
    let err = lookup(&ungrouped, "missing").unwrap_err();
    assert!(err.available.is_empty());
    assert_eq!(
        err.to_string(),
        "no port group 'missing' (no port groups are declared)"
    );
}
