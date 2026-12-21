// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Both PDKs' layer properties, the `.lyp` files that the build fetches with
//! them, which each block's GDS view shows its layers by: every entry read,
//! and every stipple and line style that an entry names found, the file's
//! own or one that the view holds of KLayout's.

use gds_view::PdkLayers;
use gds_view::lyp::{self, LayerProperties};

/// The `.lyp` among the runfiles that the environment variable `name`
/// lists, which hold the PDK's root's marker beside it.
fn layer_properties(name: &str) -> LayerProperties {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let paths = std::env::var(name).expect("the files' rlocation paths");
    let path = paths
        .split_whitespace()
        .find(|path| path.ends_with(".lyp"))
        .unwrap_or_else(|| panic!("no .lyp among {paths}"));
    let file = runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let text = std::fs::read_to_string(file).expect("the .lyp's text");
    lyp::read(&text).expect("the .lyp reads")
}

/// The layers that the PDK's descriptor, at the environment variable
/// `name`'s rlocation path, shows and hides.
fn pdk_layers(name: &str) -> PdkLayers {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    PdkLayers::read(&std::fs::read(file).expect("the descriptor's bytes")).expect("it reads")
}

/// That every entry names a layer and datatype and every pattern that one
/// names is found; the entries' count, and how many show.
fn every_pattern_found(properties: &LayerProperties) -> (usize, usize) {
    for entry in &properties.entries {
        assert!(
            entry.selection.exact().is_some(),
            "{}: no layer/datatype",
            entry.source
        );
        if let Some(stipple) = entry.stipple {
            properties
                .stipple(stipple)
                .unwrap_or_else(|error| panic!("{}: {error}", entry.source));
        }
        if let Some(line_style) = entry.line_style {
            properties
                .line_style(line_style)
                .unwrap_or_else(|error| panic!("{}: {error}", entry.source));
        }
    }
    let visible = properties
        .entries
        .iter()
        .filter(|entry| entry.visible)
        .count();
    (properties.entries.len(), visible)
}

#[test]
fn sky130a() {
    let properties = layer_properties("SKY130A_LYP");
    assert_eq!(every_pattern_found(&properties), (429, 413));
    assert_eq!(properties.stipples.len(), 55);
    assert_eq!(properties.line_styles.len(), 8);
    // KLayout's own hollow pattern, which the file names.
    assert!(
        properties
            .entries
            .iter()
            .any(|entry| entry.stipple == Some(lyp::Reference::BuiltIn(1)))
    );
    let boundary = &properties.entries[0];
    assert_eq!(
        boundary.name.as_deref(),
        Some("prBoundary.boundary - 235/4")
    );
    assert_eq!(boundary.selection.exact(), Some((235, 4)));
}

#[test]
fn gf180mcud() {
    let properties = layer_properties("GF180MCUD_LYP");
    assert_eq!(every_pattern_found(&properties), (119, 103));
    assert!(properties.stipples.is_empty());
    // KLayout's own patterns, which the file names and doesn't hold.
    for index in [3, 5, 9] {
        assert!(
            properties
                .entries
                .iter()
                .any(|entry| entry.stipple == Some(lyp::Reference::BuiltIn(index))),
            "I{index}"
        );
    }
    let comp = properties
        .entries
        .iter()
        .find(|entry| entry.selection.exact() == Some((22, 0)))
        .unwrap();
    assert_eq!(comp.source, "COMP 22/0@1");
}

#[test]
fn the_descriptors_pin_layers_and_fill_marks() {
    let sky130 = pdk_layers("SKY130A_DESCRIPTOR");
    // met1.pin.
    assert!(sky130.pins.contains(&(68, 16)), "{sky130:?}");
    let gf180 = pdk_layers("GF180MCUD_DESCRIPTOR");
    // Metal1_BLK, the PR boundary, COMP_BLK and Poly2_BLK, which cover a
    // block's whole box.
    for mark in [(34, 5), (0, 0), (22, 5), (30, 5)] {
        assert!(gf180.fill_marks.contains(&mark), "{mark:?} in {gf180:?}");
    }
    assert!(gf180.pins.contains(&(34, 10)), "{gf180:?}");
    // Logical Ledare layer names resolve to GDS numbers on both PDKs and feed
    // cleanly into `data::look` with the PDK's `.lyp`.
    assert_eq!(sky130.named.get("m1"), Some(&(68, 20)));
    assert_eq!(sky130.pin_by_name.get("m1"), Some(&(68, 16)));
    assert_eq!(gf180.named.get("m1"), Some(&(34, 0)));
    assert_eq!(gf180.pin_by_name.get("m1"), Some(&(34, 10)));
    // Each cut's conductors: sky130A's contact lands on `li`, GF180MCU's on
    // `m1`, and no via joins a conductor two levels away.
    let joined = |pdk: &PdkLayers, cut: &str| -> Vec<String> {
        pdk.cut_conductors[cut].iter().cloned().collect()
    };
    assert_eq!(joined(&sky130, "contact"), ["diff", "li", "poly", "tap"]);
    assert_eq!(joined(&gf180, "contact"), ["diff", "m1", "poly", "tap"]);
    assert_eq!(joined(&sky130, "via2"), ["m2", "m3"]);
    assert_eq!(joined(&gf180, "via1"), ["m1", "m2"]);
    let sky_lyp = layer_properties("SKY130A_LYP");
    let look = gds_view::data::look(&[(68, 20), (66, 20)], Some(&sky_lyp)).unwrap();
    assert!(!look.layers.is_empty());
}
