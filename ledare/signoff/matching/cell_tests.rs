// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matching check's reading of a cell, of its parts that read no tree:
//! the drawings' paths and the metal layers that the groups' rules read.

use super::*;

/// A drawing's path in the cell, as matching_measures.py's `drawing` joins
/// a placed cell's path and its scope.
#[test]
fn a_drawings_path() {
    assert_eq!(drawing("", ""), "");
    assert_eq!(drawing("", "first"), "first");
    assert_eq!(drawing("X1", ""), "X1");
    assert_eq!(drawing("X1", "first"), "X1/first");
}

fn asked(kind: &str, rules: &[&str]) -> Asked {
    Asked {
        path: String::new(),
        kind: kind.to_string(),
        members: vec!["M1".to_string(), "M2".to_string()],
        rules: rules.iter().map(|r| r.to_string()).collect(),
    }
}

/// Every metal for the no unrelated conductors; every metal for the same
/// metal over fingers; MIM's top plates for the no MIM above; and nothing
/// that a rule that doesn't apply to its kind asks for.
#[test]
fn the_metal_that_the_rules_read() {
    let every: HashSet<&str> = matching_measures::METALS.into_iter().collect();
    assert_eq!(
        metal_of(&[asked("mosfet", &[READS_UNDER])], &[]).unwrap(),
        every
    );
    assert_eq!(
        metal_of(&[asked("mosfet", &["equal_metal_coverage"])], &[]).unwrap(),
        every
    );
    assert_eq!(
        metal_of(&[asked("mosfet", &["no_mim_above"])], &[]).unwrap(),
        HashSet::from(["capm"])
    );
    assert_eq!(
        metal_of(&[asked("mosfet", &["proximity"])], &[]).unwrap(),
        HashSet::new()
    );
}

/// A group of a kind of no member is refused, as matching's extension
/// refused it, in its words; one after a group that reads every metal
/// isn't reached, as the Python returned there.
#[test]
fn a_kind_of_no_member_refused() {
    match metal_of(&[asked("diode", &[])], &[]) {
        Err(Failure::Raised(raised)) => {
            assert_eq!(raised.class, signoff_readings::Class::ValueError);
            assert_eq!(raised.words, "no kind \"diode\"");
        }
        _ => panic!("a diode's group read"),
    }
    let every = metal_of(&[asked("mosfet", &[READS_UNDER]), asked("diode", &[])], &[]);
    assert!(every.is_ok());
}
