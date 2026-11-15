//! The keep-off's matched groups that ask for no unrelated conductors, its
//! path where nothing asks for it, and the crossings that it takes, each
//! the Python's (scratch/step7a/probe.py's `keep_off_cases`): of MOSFETs
//! and a group that names a device that is none, of geometry that asks for
//! the keep-off or not, and one that the layout allows unrelated
//! conductors over.

#[path = "request_testing.rs"]
mod request_testing;

use cell_rust_proto::ledare::AllowUnrelatedConductors;
use circuit_rust_proto::ledare::{Device, Intent, MatchGroup, device};
use python_format::repr;
use request_testing::{first, request};
use statements_rust_proto::ledare::{Statement, statement};

use super::*;

fn mosfet(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn group(members: &[&str], geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry
                .iter()
                .map(|g| buffa::EnumValue::from(*g))
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The hand-written request with three MOSFETs and five matched groups,
/// one of which the layout allows unrelated conductors over.
fn grouped() -> lowering_rust_proto::ledare::lowering::Request {
    use match_group::Geometry::{EQUAL_METAL_COVERAGE as EQ, NO_UNRELATED_CONDUCTORS as NC};
    let mut m = first("sky130A");
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    // As the Python's message makes its netlist where it sets a field of it.
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!("a netlist, made above");
    };
    netlist.devices.extend([
        mosfet("M1", "d1", "g", "s", "b"),
        mosfet("M2", "d2", "g", "s", "b"),
        mosfet("M3", "d3", "g3", "s", "b"),
    ]);
    netlist.intents.extend([
        group(&["M1", "M2"], &[NC]),
        group(&["M2", "M3", "R9"], &[EQ, NC]),
        group(&["M1", "R9"], &[NC]),
        group(&["M3", "M1"], &[EQ]),
        group(&["M3", "M2", "M1"], &[NC]),
    ]);
    m.stated.push(Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: vec!["M3".into(), "M2".into(), "M1".into()],
                why: "allowed".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    m
}

#[test]
fn the_groups_that_ask_for_no_unrelated_conductors_are_the_pythons() {
    let req = request(&grouped());
    let (groups, own) = intent_groups(&req);
    let groups: Vec<String> = groups
        .iter()
        .map(|(name, members)| {
            let each: Vec<String> = members.iter().map(|m| repr(m)).collect();
            format!("({}, ({}))", repr(name), each.join(", "))
        })
        .collect();
    let own: Vec<String> = own
        .iter()
        .map(|(member, nets)| {
            let each: Vec<String> = nets.iter().map(|n| repr(n)).collect();
            format!("({}, [{}])", repr(member), each.join(", "))
        })
        .collect();
    assert_eq!(
        format!("groups [{}]\nown [{}]", groups.join(", "), own.join(", ")),
        EXPECTED_GROUPS
    );
    // Where a group asks for no unrelated conductors, the keep-off isn't
    // ported yet; where none does and the graph states no same metal, it
    // keeps nothing off.
    assert!(kept_off(&req, &req.graph).is_none());
    let plain = request(&first("sky130A"));
    let found = kept_off(&plain, &plain.graph).expect("the keep-off's empty path");
    assert!(found.gates.is_empty() && found.ruled_out.is_none() && found.crossed.is_empty());
}

#[test]
fn a_lowering_on_pinned_rows_takes_the_crossings_that_the_discovery_found() {
    use graph_rust_proto::ledare::routing::SameMetal;
    let plain = request(&first("sky130A"));
    let names = vec!["$row.a".to_string(), "$row.b".to_string()];
    let free = vec!["$row.a".to_string()];
    let none: BTreeSet<Crossing> = BTreeSet::new();
    // The crossings given, whatever the rows; none, where the rows are free
    // or there are none, or nothing states equal coverage.
    assert_eq!(
        classifying(&plain.graph, Some(&none), &names, &[]),
        Some(&none)
    );
    assert_eq!(classifying(&plain.graph, None, &names, &free), None);
    assert_eq!(classifying(&plain.graph, None, &[], &[]), None);
    assert_eq!(classifying(&plain.graph, None, &names, &[]), None);
    let mut equal = plain.graph.clone();
    equal.same_metals.push(SameMetal {
        name: "m".into(),
        members: vec!["M1".into(), "M2".into()],
        coverage: buffa::EnumValue::from(Coverage::EQUAL),
        ..Default::default()
    });
    assert_eq!(classifying(&equal, None, &names, &free), None);
    assert_eq!(classifying(&equal, Some(&none), &names, &[]), Some(&none));
    let pinned = std::panic::catch_unwind(|| classifying(&equal, None, &names, &[]).is_none());
    assert!(
        pinned.is_err(),
        "a lowering on pinned rows finds no crossings"
    );
}

// The Python's answers (scratch/step7a/probe.py's `keep_off_cases`).
const EXPECTED_GROUPS: &str = r#"groups [('no unrelated conductors over M1/M2', ('M1', 'M2')), ('no unrelated conductors over M2/M3', ('M2', 'M3'))]
own [('M1', ['b', 'd1', 'g', 's']), ('M2', ['b', 'd2', 'g', 's']), ('M3', ['b', 'd3', 'g3', 's'])]"#;
