// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use circuit_rust_proto::ledare::module;

fn module(name: &str, kind: module::Kind) -> Module {
    Module {
        name: name.to_string(),
        kind: kind.into(),
        ..Default::default()
    }
}

#[test]
fn a_name_stands_where_it_first_comes_with_its_last_module() {
    let package = Package {
        modules: vec![
            module("b", module::Kind::MANUFACTURABLE),
            module("a", module::Kind::MANUFACTURABLE),
            module("b", module::Kind::TESTBENCH),
            module("c", module::Kind::MANUFACTURABLE),
        ],
        ..Default::default()
    };
    let modules = Modules::of(&package);
    let read: Vec<(&str, Option<module::Kind>)> = modules
        .iter()
        .map(|(name, module)| (name, module.kind.as_known()))
        .collect();
    assert_eq!(
        read,
        [
            ("b", Some(module::Kind::TESTBENCH)),
            ("a", Some(module::Kind::MANUFACTURABLE)),
            ("c", Some(module::Kind::MANUFACTURABLE)),
        ]
    );
    assert_eq!(modules.len(), 3);
    assert!(!modules.is_empty());
    assert_eq!(
        modules.get("b").map(|m| m.kind.as_known()),
        Some(Some(module::Kind::TESTBENCH))
    );
    assert!(modules.get("d").is_none());
}

#[test]
fn a_package_of_no_module_has_none() {
    let package = Package::default();
    let modules = Modules::of(&package);
    assert!(modules.is_empty());
    assert_eq!(modules.iter().count(), 0);
}
