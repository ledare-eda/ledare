// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched cuts' answers given as data, as the matched cuts' Python tests
//! gave them its own held cuts, which the modules' Python path held alone until
//! the Rust path read them: the statements' counts of the cuts that they waive,
//! the device that holds a cut, a finding's words, and a strip's error.

use super::*;

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect { x0, y0, x1, y1 }
}

fn cut(owners: &[&str], x: i64) -> MatchedCut {
    MatchedCut {
        device: owners[0].to_string(),
        layer: "via1".to_string(),
        rect: rect(x, 0, x + 260, 260),
        net: "rail".to_string(),
        owners: owners.iter().map(|o| o.to_string()).collect(),
        external_fallback: false,
    }
}

fn declined(devices: &[&str]) -> Declined {
    Declined {
        path: String::new(),
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: "a test's".to_string(),
    }
}

/// The rail's via1, served by M1 and M3, declined by two statements, M1
/// and M2's and M3 and M4's: waived only as both stand, it counts for each
/// (as the matched cuts' Python test
/// `test_a_cut_that_two_statements_waive_counts_for_both` held the via alone).
/// A cut that meets its figure counts for none, nor one served by a device
/// that no statement declines, nor a cut twice where two conductors fall
/// short of it.
#[test]
fn a_cut_that_two_statements_waive_counts_for_both() {
    let statements = [declined(&["M1", "M2"]), declined(&["M3", "M4"])];
    let measured: Vec<Measured> = vec![
        (cut(&["M1", "M3"], 0), "m1".to_string(), 60, 20),
        (cut(&["M1", "M3"], 0), "m2".to_string(), 60, 10),
        (cut(&["M1"], 1000), "m1".to_string(), 60, 60),
        (cut(&["M2", "M5"], 2000), "m1".to_string(), 60, 0),
    ];
    assert_eq!(stated_counts(&statements, &measured), [1, 1]);
}

/// The device that holds a cut: the first of its owners that no statement
/// declines, and a cut waived only where every owner is declined.
#[test]
fn a_cut_is_held_by_its_first_undeclined_owner() {
    let excluded: HashSet<String> = ["M1".to_string()].into();
    let shared = cut(&["M1", "M3"], 0);
    assert_eq!(held_by(&shared, &excluded), "M3");
    assert!(!waived(&shared, &excluded));
    assert!(waived(&cut(&["M1"], 0), &excluded));
}

/// A finding's words and place: an enclosure in um as Python's `:g` writes
/// it, or a conductor that doesn't cover the cut; the centre rounded down.
#[test]
fn a_finding_says_its_enclosure() {
    let hazard = MatchedCuts::default();
    let found = finding(
        "M1: via1".to_string(),
        3.0,
        20,
        60,
        "m1",
        &cut(&["M1"], 1),
        &hazard,
    );
    assert_eq!(
        found.context,
        "m1 reaches 0.02 um past a via1 on its narrowest side"
    );
    assert_eq!((found.x_um, found.y_um), (Some(0.131), Some(0.13)));
    assert_eq!((found.value, found.limit), (0.02, 0.06));
    let none = finding(
        "M1: via1".to_string(),
        f64::INFINITY,
        -1,
        60,
        "m2",
        &cut(&["M1"], 0),
        &hazard,
    );
    assert_eq!(none.context, "m2 doesn't cover a via1");
    assert_eq!(none.value, 0.0);
}

#[test]
fn a_strip_error_names_each_missing_strip() {
    let error = StripError {
        cell: "top".to_string(),
        problems: vec![
            "R1: no rpoly strip".to_string(),
            "R2: no rpoly strip".to_string(),
        ],
    };
    assert_eq!(
        error.to_string(),
        "top: its matched resistors' strips aren't found:\n  R1: no rpoly strip\n  R2: no rpoly strip"
    );
    // A ValueError in Python's words, as the deleted StripError was one.
    let words = error.to_string();
    assert_eq!(Failure::Strips(error).python(), ("ValueError", words));
}

fn gf180() -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn shape_msg(layer: &str, r: Rect, net: &str) -> cell_rust_proto::ledare::Shape {
    cell_rust_proto::ledare::Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Draw a vertical resistor strip at `x0` of `(width, length)` on `(a, b)`,
/// with one 220x220 contact per head enclosed by `enclosure` nm of `m1`, plus
/// optional unlabeled body/strip markers and optional head-only `pplus`.
#[allow(clippy::too_many_arguments)]
fn draw_strip(
    x0: i64,
    width: i64,
    length: i64,
    a: &str,
    b: &str,
    enclosure: i64,
    body_markers: &[&str],
    head_pplus: bool,
) -> (Vec<cell_rust_proto::ledare::Shape>, [Rect; 2]) {
    let x1 = x0 + width;
    let head_len = 800;
    let mut shapes = vec![
        shape_msg("resistor", rect(x0, 0, x1, length), ""),
        shape_msg("poly", rect(x0, -head_len, x1, 0), a),
        shape_msg("poly", rect(x0, length, x1, length + head_len), b),
    ];
    let cx = x0 + width / 2;
    let c0 = rect(cx - 110, -540, cx + 110, -320);
    let c1 = rect(cx - 110, length + 320, cx + 110, length + 540);
    for (c, net) in [(c0, a), (c1, b)] {
        shapes.push(shape_msg("contact", c, net));
        shapes.push(shape_msg(
            "m1",
            rect(
                c.x0 - enclosure,
                c.y0 - enclosure,
                c.x1 + enclosure,
                c.y1 + enclosure,
            ),
            net,
        ));
    }
    for &layer in body_markers {
        shapes.push(shape_msg(
            layer,
            rect(x0 - 400, -head_len - 400, x1 + 400, length + head_len + 400),
            "",
        ));
    }
    if head_pplus {
        shapes.push(shape_msg(
            "pplus",
            rect(x0 - 200, -head_len - 200, x1 + 200, 0),
            "",
        ));
        shapes.push(shape_msg(
            "pplus",
            rect(x0 - 200, length, x1 + 200, length + head_len + 200),
            "",
        ));
    }
    (shapes, [c0, c1])
}

fn resistor_device(
    name: &str,
    cell: &str,
    a: &str,
    b: &str,
    width_nm: i64,
    length_nm: i64,
    multiplier: i32,
) -> circuit_rust_proto::ledare::Device {
    circuit_rust_proto::ledare::Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: a.to_string(),
            b: b.to_string(),
            body: "vss".to_string(),
            cell: cell.to_string(),
            device_class: "poly_high".to_string(),
            width_nm,
            length_nm,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn match_intent(members: &[&str]) -> circuit_rust_proto::ledare::Intent {
    circuit_rust_proto::ledare::Intent {
        kind: Some(circuit_rust_proto::ledare::intent::Kind::Match(Box::new(
            circuit_rust_proto::ledare::MatchGroup {
                members: members.iter().map(|m| (*m).to_string()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn co6_hazard() -> MatchedCuts {
    MatchedCuts {
        answer: Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(
            Box::new(pdk_rust_proto::ledare::MatchedCutRules {
                enclosures: vec![pdk_rust_proto::ledare::CutEnclosure {
                    cut: "contact".to_string(),
                    layer: "m1".to_string(),
                    enclosure_nm: 120,
                    ..Default::default()
                }],
                ..Default::default()
            }),
        )),
        source: "CO.6iii".to_string(),
        guideline: true,
        ..Default::default()
    }
}

fn build_cells(
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    devices: Vec<circuit_rust_proto::ledare::Device>,
    intents: Vec<circuit_rust_proto::ledare::Intent>,
    no_matched_enclosures: Vec<parameters_rust_proto::ledare::NoMatchedEnclosures>,
    pdk: &pdk_rust_proto::ledare::Pdk,
) -> Cells {
    build_recorded_cells(
        (shapes, Vec::new()),
        devices,
        intents,
        no_matched_enclosures,
        pdk,
    )
}

/// As `build_cells`, the cell recording the strips and plates `passives`.
fn build_recorded_cells(
    (shapes, passives): (
        Vec<cell_rust_proto::ledare::Shape>,
        Vec<cell_rust_proto::ledare::PassiveUnit>,
    ),
    devices: Vec<circuit_rust_proto::ledare::Device>,
    intents: Vec<circuit_rust_proto::ledare::Intent>,
    no_matched_enclosures: Vec<parameters_rust_proto::ledare::NoMatchedEnclosures>,
    pdk: &pdk_rust_proto::ledare::Pdk,
) -> Cells {
    use buffa::Message;
    let library = cell_rust_proto::ledare::Library {
        top: "top".to_string(),
        cells: vec![cell_rust_proto::ledare::Cell {
            name: "top".to_string(),
            body: Some(cell_rust_proto::ledare::cell::Body::Geometry(Box::new(
                cell_rust_proto::ledare::Geometry {
                    shapes,
                    passives,
                    no_matched_enclosures,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices,
                    intents,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Cells::read(
        library.encode_to_vec(),
        circuit.encode_to_vec(),
        &pdk.encode_to_vec(),
    )
    .expect("the cells read")
}

/// A matched resistor beside an unmatched parallel resistor of a different
/// size takes only its own strips: the unmatched resistor's narrow-enclosure
/// contacts are not held and cause no false matched_cuts violation, and a
/// `no_matched_enclosures` waiver counts only the matched resistor's contacts.
#[test]
fn matched_resistor_ignores_unmatched_parallel_neighbor_of_different_size() {
    let pdk = gf180();
    let (mut shapes, r1_cuts) = draw_strip(0, 1000, 5000, "a", "b", 140, &["hres"], true);
    let (r2_shapes, _) = draw_strip(5000, 1000, 3000, "b", "a", 40, &["hres"], true);
    shapes.extend(r2_shapes);
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        resistor_device("R2", "ppolyf_u_1k", "b", "a", 1000, 3000, 1),
    ];
    let read = build_cells(
        shapes,
        devices.clone(),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let held = read.matched_cuts().expect("R1's strips found");
    let rects: Vec<Rect> = held.iter().map(|c| c.rect).collect();
    assert_eq!(rects, r1_cuts);
    assert!(held.iter().all(|c| c.device == "R1"));
    let findings = read.matched_findings(&co6_hazard()).expect("findings");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].item, "R1: contact");
    assert!(findings[0].ratio < 1.0, "{}", findings[0].ratio);

    // With both R1 and R2 narrow and R1 declined, only R1's 2 contacts are waived.
    let (mut narrow_shapes, _) = draw_strip(0, 1000, 5000, "a", "b", 40, &["hres"], true);
    let (r2_narrow, _) = draw_strip(5000, 1000, 3000, "b", "a", 40, &["hres"], true);
    narrow_shapes.extend(r2_narrow);
    let declined = vec![parameters_rust_proto::ledare::NoMatchedEnclosures {
        devices: vec!["R1".to_string()],
        why: Some("a test's".to_string()),
        ..Default::default()
    }];
    let read_declined = build_cells(
        narrow_shapes,
        devices,
        vec![match_intent(&["R1"])],
        declined,
        &pdk,
    );
    let stated = read_declined.matched_stated(&co6_hazard()).expect("stated");
    assert_eq!(stated.len(), 1);
    assert_eq!(stated[0].cuts, 2);
}

/// A matched `ppolyf_u_1k` beside an unmatched same-size `ppolyf_u` on the
/// same nets is isolated via distinguishing markers (`hres` vs `pplus`), so
/// only `R1`'s contacts are held.
#[test]
fn matched_resistor_isolates_parallel_neighbor_of_different_class_by_markers() {
    let pdk = gf180();
    let (mut shapes, r1_cuts) = draw_strip(0, 1000, 5000, "a", "b", 140, &["hres"], true);
    let (r2_shapes, _) = draw_strip(5000, 1000, 5000, "a", "b", 40, &["pplus"], false);
    shapes.extend(r2_shapes);
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        resistor_device("R2", "ppolyf_u", "a", "b", 1000, 5000, 1),
    ];
    let read = build_cells(shapes, devices, vec![match_intent(&["R1"])], vec![], &pdk);
    let held = read.matched_cuts().expect("R1's strips found");
    let rects: Vec<Rect> = held.iter().map(|c| c.rect).collect();
    assert_eq!(rects, r1_cuts);
    let findings = read.matched_findings(&co6_hazard()).expect("findings");
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].item, "R1: contact");
    assert!(findings[0].ratio < 1.0, "{}", findings[0].ratio);
}

/// When two classes sharing `(body, head)` exist in a module, distinguishing
/// markers are enforced even across different sizes: swapped lengths/markers
/// and contradictory markers both fail cleanly via `StripError`.
#[test]
fn swapped_lengths_and_contradictory_markers_across_classes_are_refused() {
    let pdk = gf180();
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        resistor_device("R2", "ppolyf_u", "a", "b", 1000, 3000, 1),
    ];

    // Swapped: 5000 nm strip has pplus (ppolyf_u), 3000 nm strip has hres (ppolyf_u_1k).
    let (mut swapped, _) = draw_strip(0, 1000, 5000, "a", "b", 140, &["pplus"], false);
    let (short_hres, _) = draw_strip(5000, 1000, 3000, "a", "b", 140, &["hres"], true);
    swapped.extend(short_hres);
    let read_swapped = build_cells(
        swapped,
        devices.clone(),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = read_swapped.matched_cuts() else {
        panic!("expected StripError for swapped markers/lengths");
    };
    assert_eq!(
        err.problems,
        vec!["R1: no resistor strip of ppolyf_u_1k whose heads are on a and b"]
    );

    // Contradictory: 5000 nm strip has BOTH hres and pplus over its body.
    let (mut both, _) = draw_strip(0, 1000, 5000, "a", "b", 140, &["hres", "pplus"], false);
    let (r2_ok, _) = draw_strip(5000, 1000, 3000, "a", "b", 140, &["pplus"], false);
    both.extend(r2_ok);
    let read_both = build_cells(both, devices, vec![match_intent(&["R1"])], vec![], &pdk);
    let Err(Failure::Strips(err)) = read_both.matched_cuts() else {
        panic!("expected StripError for contradictory markers");
    };
    assert_eq!(
        err.problems,
        vec!["R1: no resistor strip of ppolyf_u_1k whose heads are on a and b"]
    );
}

/// Indistinguishable parallel resistors (same cell, size and local nets, or
/// distinct cells sharing `(body, head)`, size, nets and body markers) are
/// refused via `StripError`, whether the parallel neighbor is unmatched or
/// matched.
#[test]
fn indistinguishable_parallel_resistors_are_refused() {
    let pdk = gf180();
    let (mut shapes, _) = draw_strip(0, 1000, 5000, "a", "b", 140, &["hres"], true);
    let (second, _) = draw_strip(5000, 1000, 5000, "a", "b", 140, &["hres"], true);
    shapes.extend(second);

    // Matched R1 beside unmatched R2 (with swapped a/b nets).
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        resistor_device("R2", "ppolyf_u_1k", "b", "a", 1000, 5000, 1),
    ];
    let read_unmatched = build_cells(
        shapes.clone(),
        devices.clone(),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = read_unmatched.matched_cuts() else {
        panic!("expected StripError for matched + unmatched parallel resistors");
    };
    assert_eq!(err.problems.len(), 1);
    assert!(
        err.problems[0].contains("R1:") && err.problems[0].contains("parallel resistor R2"),
        "{:?}",
        err.problems
    );

    // Two matched parallel resistors R1 and R2.
    let read_matched = build_cells(
        shapes.clone(),
        devices,
        vec![match_intent(&["R1", "R2"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = read_matched.matched_cuts() else {
        panic!("expected StripError for two matched parallel resistors");
    };
    assert_eq!(err.problems.len(), 2, "{:?}", err.problems);
    assert!(
        err.problems[0].contains("R1:") && err.problems[0].contains("parallel resistor R2"),
        "{:?}",
        err.problems
    );
    assert!(
        err.problems[1].contains("R2:") && err.problems[1].contains("parallel resistor R1"),
        "{:?}",
        err.problems
    );

    // Two distinct cells sharing (body, head) and identical body_markers.
    let mut custom_pdk = pdk;
    let mut clone_rule = custom_pdk
        .layout
        .resistors
        .iter()
        .find(|r| r.cell == "ppolyf_u_1k")
        .expect("ppolyf_u_1k")
        .clone();
    clone_rule.cell = "ppolyf_u_1k_alias".to_string();
    custom_pdk
        .layout
        .get_or_insert_default()
        .resistors
        .push(clone_rule);
    let alias_devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        resistor_device("R2", "ppolyf_u_1k_alias", "a", "b", 1000, 5000, 1),
    ];
    let read_alias = build_cells(
        shapes,
        alias_devices,
        vec![match_intent(&["R1"])],
        vec![],
        &custom_pdk,
    );
    let Err(Failure::Strips(err)) = read_alias.matched_cuts() else {
        panic!("expected StripError for alias cell with identical body markers");
    };
    assert_eq!(err.problems.len(), 1);
    assert!(
        err.problems[0].contains("R1:") && err.problems[0].contains("parallel resistor R2"),
        "{:?}",
        err.problems
    );
}

/// A multi-unit matched resistor checks that the cell has exactly `multiplier`
/// non-overlapping matching strips, accepting 2 for `multiplier = 2` and
/// refusing 1, 3, identical or shifted overlapping body rectangles, and a
/// `multiplier = 1` device with 2 strips whose second strip overlaps a shifted
/// copy via `StripError`.
#[test]
fn multi_unit_matched_resistor_checks_strip_count_against_multiplier() {
    let pdk = gf180();
    let (s0, c0) = draw_strip(0, 1000, 5000, "a", "b", 140, &["hres"], true);
    let (s1, c1) = draw_strip(3000, 1000, 5000, "a", "b", 140, &["hres"], true);
    let (s2, _) = draw_strip(6000, 1000, 5000, "a", "b", 140, &["hres"], true);
    let device = |multiplier: i32| {
        vec![resistor_device(
            "R1",
            "ppolyf_u_1k",
            "a",
            "b",
            1000,
            5000,
            multiplier,
        )]
    };

    // Exactly 2 strips -> succeeds and holds all 4 contacts.
    let two = [s0.as_slice(), s1.as_slice()].concat();
    let ok = build_cells(
        two.clone(),
        device(2),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let held = ok.matched_cuts().expect("2 strips match multiplier 2");
    let rects: Vec<Rect> = held.iter().map(|c| c.rect).collect();
    assert_eq!(rects, [c0[0], c0[1], c1[0], c1[1]]);

    // Only 1 strip -> refused via StripError.
    let one = build_cells(
        s0.clone(),
        device(2),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = one.matched_cuts() else {
        panic!("expected StripError for 1 strip with multiplier 2");
    };
    assert_eq!(
        err.problems,
        vec![
            "R1: 1 resistor strip of ppolyf_u_1k (1000 x 5000 nm) whose heads are on a and b, \
             where the device has 2"
        ]
    );

    // 1 physical strip with an identical duplicate body rectangle -> refused
    // via StripError naming overlapping bodies.
    let mut dup_body = s0.clone();
    dup_body.push(shape_msg("resistor", rect(0, 0, 1000, 5000), ""));
    let dup = build_cells(
        dup_body,
        device(2),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = dup.matched_cuts() else {
        panic!("expected StripError for 1 strip with duplicate body rect and multiplier 2");
    };
    assert_eq!(
        err.problems,
        vec![
            "R1: overlapping resistor bodies of ppolyf_u_1k (1000 x 5000 nm) whose heads are on a \
             and b can't be counted"
        ]
    );

    // 1 physical strip with a duplicate body rectangle shifted sideways by
    // 5 nm -> refused via StripError naming overlapping bodies.
    let mut shifted_body = s0.clone();
    shifted_body.push(shape_msg("resistor", rect(5, 0, 1005, 5000), ""));
    let shifted = build_cells(
        shifted_body,
        device(2),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = shifted.matched_cuts() else {
        panic!("expected StripError for 1 strip with shifted overlapping body and multiplier 2");
    };
    assert_eq!(
        err.problems,
        vec![
            "R1: overlapping resistor bodies of ppolyf_u_1k (1000 x 5000 nm) whose heads are on a \
             and b can't be counted"
        ]
    );

    // multiplier = 1 with 2 strips where the second strip has a 5 nm shifted
    // overlapping copy -> refused via StripError (no false pass).
    let mut two_with_shifted_second = two;
    two_with_shifted_second.push(shape_msg("resistor", rect(3005, 0, 4005, 5000), ""));
    let overlap_extra = build_cells(
        two_with_shifted_second,
        device(1),
        vec![match_intent(&["R1"])],
        vec![],
        &pdk,
    );
    let Err(Failure::Strips(err)) = overlap_extra.matched_cuts() else {
        panic!(
            "expected StripError for multiplier = 1 with 2 strips and shifted overlapping second"
        );
    };
    assert_eq!(
        err.problems,
        vec![
            "R1: overlapping resistor bodies of ppolyf_u_1k (1000 x 5000 nm) whose heads are on a \
             and b can't be counted"
        ]
    );

    // 3 strips -> refused via StripError.
    let three = [s0.as_slice(), s1.as_slice(), s2.as_slice()].concat();
    let extra = build_cells(three, device(2), vec![match_intent(&["R1"])], vec![], &pdk);
    let Err(Failure::Strips(err)) = extra.matched_cuts() else {
        panic!("expected StripError for 3 strips with multiplier 2");
    };
    assert_eq!(
        err.problems,
        vec![
            "R1: 3 resistor strips of ppolyf_u_1k (1000 x 5000 nm) whose heads are on a and b, \
             where the device has 2"
        ]
    );
}

/// A cell's record entry of `device`'s strip or plate at `r`.
fn unit(device: &str, r: Rect) -> cell_rust_proto::ledare::PassiveUnit {
    cell_rust_proto::ledare::PassiveUnit {
        device: device.to_string(),
        rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// The body of `draw_strip`'s strip at `x0`, 1000 x 5000 nm.
fn body_at(x0: i64) -> Rect {
    rect(x0, 0, x0 + 1000, 5000)
}

/// The cuts that the check holds, each by its device, its place and the
/// devices that it serves.
fn held_cuts(cells: &Cells) -> Vec<(String, Rect, Vec<String>)> {
    (cells.matched_cuts().expect("the matched cuts").iter())
        .map(|c| (c.device.clone(), c.rect, c.owners.clone()))
        .collect()
}

/// A cut held by `device` alone.
fn own_cut(device: &str, cut: Rect) -> (String, Rect, Vec<String>) {
    (device.to_string(), cut, vec![device.to_string()])
}

/// A deck guideline of CO.6's contact and m1, for `matched_judgements`.
fn co6_guidelines() -> Vec<(String, String, String)> {
    vec![("contact".to_string(), "m1".to_string(), "CO.6".to_string())]
}

/// A statement that `devices`' cuts keep their least enclosures, all the
/// module's matched devices where none.
fn declining(devices: &[&str]) -> Vec<parameters_rust_proto::ledare::NoMatchedEnclosures> {
    vec![parameters_rust_proto::ledare::NoMatchedEnclosures {
        devices: devices.iter().map(|d| d.to_string()).collect(),
        why: Some("a test's".to_string()),
        ..Default::default()
    }]
}

/// R1 and R2, matched, in parallel on a and b, R2's ends reversed and its
/// body on a net of its own, beside R3, unmatched, of their nets and size:
/// with each strip recorded, in any order, each matched resistor holds its
/// own strip's contacts alone, R3's narrow contacts leak into none, and only
/// R2's narrow contacts fall short, are judged short, and are waived by a
/// statement of R2. Without the record, R1 and R2 are refused as before.
#[test]
fn recorded_parallel_resistors_hold_their_own_strips() {
    let pdk = gf180();
    let (mut shapes, r1_cuts) = draw_strip(0, 1000, 5000, "a", "b", 140, &["res_mk"], true);
    let (r2, r2_cuts) = draw_strip(3000, 1000, 5000, "b", "a", 40, &["res_mk"], true);
    let (r3, _) = draw_strip(6000, 1000, 5000, "a", "b", 40, &["res_mk"], true);
    shapes.extend(r2);
    shapes.extend(r3);
    let mut r2_device = resistor_device("R2", "ppolyf_u_1k", "b", "a", 1000, 5000, 1);
    if let Some(device::Kind::PdkResistor(r)) = &mut r2_device.kind {
        r.body = "nb".to_string();
    }
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        r2_device,
        resistor_device("R3", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
    ];
    let record = vec![
        unit("R3", body_at(6000)),
        unit("R2", body_at(3000)),
        unit("R1", body_at(0)),
    ];
    let matched = || vec![match_intent(&["R1", "R2"])];
    let read = build_recorded_cells(
        (shapes.clone(), record.clone()),
        devices.clone(),
        matched(),
        vec![],
        &pdk,
    );
    assert_eq!(
        held_cuts(&read),
        [
            own_cut("R1", r1_cuts[0]),
            own_cut("R1", r1_cuts[1]),
            own_cut("R2", r2_cuts[0]),
            own_cut("R2", r2_cuts[1]),
        ]
    );
    let findings = read.matched_findings(&co6_hazard()).expect("findings");
    let short: Vec<(&str, bool)> = (findings.iter())
        .map(|f| (f.item.as_str(), f.ratio > 1.0))
        .collect();
    assert_eq!(short, [("R2: contact", true)]);
    let judgements =
        (read.matched_judgements(&co6_hazard(), &co6_guidelines())).expect("judgements");
    let judged: Vec<(&str, Rect, i64)> = (judgements.iter())
        .map(|j| {
            let cut = cell_tree::rect(j.cut.as_option());
            (j.device.as_str(), cut, j.enclosure_nm)
        })
        .collect();
    assert_eq!(
        judged,
        [
            ("R1", r1_cuts[0], 140),
            ("R1", r1_cuts[1], 140),
            ("R2", r2_cuts[0], 40),
            ("R2", r2_cuts[1], 40),
        ]
    );
    let stated = build_recorded_cells(
        (shapes.clone(), record),
        devices.clone(),
        matched(),
        declining(&["R2"]),
        &pdk,
    )
    .matched_stated(&co6_hazard())
    .expect("stated");
    let counts: Vec<(Vec<String>, i32)> = (stated.iter())
        .map(|s| (s.devices.clone(), s.cuts))
        .collect();
    assert_eq!(counts, [(vec!["R2".to_string()], 2)]);

    let recordless = build_cells(shapes, devices, matched(), vec![], &pdk);
    let Err(Failure::Strips(err)) = recordless.matched_cuts() else {
        panic!("parallel resistors without a record are refused");
    };
    assert_eq!(
        err.problems,
        [
            "R1: cannot tell resistor strips of ppolyf_u_1k (1000 x 5000 nm) on a and b apart \
             from parallel resistors R2 and R3",
            "R2: cannot tell resistor strips of ppolyf_u_1k (1000 x 5000 nm) on b and a apart \
             from parallel resistors R1 and R3",
        ]
    );
}

/// The record tells apart parallel resistors that nothing drawn does: R1
/// of two strips and R2 of one, interleaved, and R1 beside R2 of another
/// class drawn on R1's layers with R1's markers (`ppolyf_u_1k_alias`).
#[test]
fn recorded_strips_tell_apart_unequal_multipliers_and_alias_classes() {
    let pdk = gf180();
    let (strips, cuts): (Vec<_>, Vec<_>) = [0, 3000, 6000]
        .into_iter()
        .map(|x| draw_strip(x, 1000, 5000, "a", "b", 140, &["res_mk"], true))
        .unzip();
    let read = build_recorded_cells(
        (
            strips.concat(),
            vec![
                unit("R1", body_at(6000)),
                unit("R2", body_at(3000)),
                unit("R1", body_at(0)),
            ],
        ),
        vec![
            resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 2),
            resistor_device("R2", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        ],
        vec![match_intent(&["R1", "R2"])],
        vec![],
        &pdk,
    );
    assert_eq!(
        held_cuts(&read),
        [
            own_cut("R1", cuts[0][0]),
            own_cut("R1", cuts[0][1]),
            own_cut("R1", cuts[2][0]),
            own_cut("R1", cuts[2][1]),
            own_cut("R2", cuts[1][0]),
            own_cut("R2", cuts[1][1]),
        ]
    );

    let mut alias_pdk = pdk;
    let mut alias = (alias_pdk.layout.resistors.iter())
        .find(|r| r.cell == "ppolyf_u_1k")
        .expect("ppolyf_u_1k")
        .clone();
    alias.cell = "ppolyf_u_1k_alias".to_string();
    alias_pdk
        .layout
        .get_or_insert_default()
        .resistors
        .push(alias);
    let read = build_recorded_cells(
        (
            strips[..2].concat(),
            vec![unit("R2", body_at(3000)), unit("R1", body_at(0))],
        ),
        vec![
            resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
            resistor_device("R2", "ppolyf_u_1k_alias", "a", "b", 1000, 5000, 1),
        ],
        vec![match_intent(&["R1"])],
        vec![],
        &alias_pdk,
    );
    assert_eq!(
        held_cuts(&read),
        [own_cut("R1", cuts[0][0]), own_cut("R1", cuts[0][1])]
    );
}

/// The problems of the matched cuts of a cell of `shapes` recording
/// `passives`, of `devices`, R1 and R2 matched.
fn refused(
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    passives: Vec<cell_rust_proto::ledare::PassiveUnit>,
    devices: Vec<circuit_rust_proto::ledare::Device>,
    pdk: &pdk_rust_proto::ledare::Pdk,
) -> Vec<String> {
    let read = build_recorded_cells(
        (shapes, passives),
        devices,
        vec![match_intent(&["R1", "R2"])],
        vec![],
        pdk,
    );
    match read.matched_cuts() {
        Err(Failure::Strips(err)) => {
            assert_eq!(err.cell, "top");
            err.problems
        }
        other => panic!("{other:?}"),
    }
}

/// A record that falls short of the drawing is refused, never made up for
/// by the nets: each entry that names no resistor or capacitor of the
/// module, or a rectangle twice; each strip that it doesn't name, names as
/// a capacitor's, or names as the strip of a resistor of other nets, size,
/// layers or markers, or one whose body another overlaps; each strip that
/// it names where none is drawn; and each resistor, an unmatched one too,
/// with other than its multiplier of strips. A cell that records its
/// capacitors' plates alone records its strips' none.
#[test]
fn a_record_that_falls_short_is_refused() {
    let pdk = gf180();
    let (mut pair, _) = draw_strip(0, 1000, 5000, "a", "b", 140, &["res_mk", "hres"], true);
    pair.extend(draw_strip(3000, 1000, 5000, "b", "a", 140, &["res_mk", "hres"], true).0);
    let resistor = |name: &str, (a, b): (&str, &str), cell: &str, length: i64, m: i32| {
        resistor_device(name, cell, a, b, 1000, length, m)
    };
    let r1 = || resistor("R1", ("a", "b"), "ppolyf_u_1k", 5000, 1);
    let r2 = || resistor("R2", ("b", "a"), "ppolyf_u_1k", 5000, 1);
    let c1 = circuit_rust_proto::ledare::Device {
        name: "C1".to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(
            circuit_rust_proto::ledare::PdkCapacitor {
                a: "a".to_string(),
                b: "b".to_string(),
                cell: "cap_mim_2f0_m4m5_noshield".to_string(),
                width_nm: 5000,
                length_nm: 5000,
                multiplier: 1,
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let both = || vec![unit("R1", body_at(0)), unit("R2", body_at(3000))];
    let on_r2 = |said: &str| format!("top: resistor body at (3, 0)-(4, 5) um{said}");
    let r2_short = "top: R2 has 1 unit in the schematic but 0 in the cell";
    let unrecorded = on_r2(" is no strip that the cell records");

    // The record is whole: no problem.
    let read = build_recorded_cells(
        (pair.clone(), both()),
        vec![r1(), r2()],
        vec![match_intent(&["R1", "R2"])],
        vec![],
        &pdk,
    );
    assert_eq!(read.matched_cuts().expect("the strips").len(), 4);

    let cases: Vec<(&str, Vec<_>, Vec<_>, Vec<String>)> = vec![
        (
            "R2's strip unrecorded",
            vec![unit("R1", body_at(0))],
            vec![r1(), r2()],
            vec![unrecorded.clone(), r2_short.to_string()],
        ),
        (
            "an entry of no device of the module",
            vec![unit("R1", body_at(0)), unit("R9", body_at(3000))],
            vec![r1(), r2()],
            vec![
                "top: the cell records a unit at (3, 0)-(4, 5) um of R9, which its module \
                 hasn't"
                    .to_string(),
                unrecorded.clone(),
                r2_short.to_string(),
            ],
        ),
        (
            "an entry of a placed block's device",
            vec![unit("R1", body_at(0)), unit("X1/R2", body_at(3000))],
            vec![r1(), r2()],
            vec![
                "top: the cell records a unit at (3, 0)-(4, 5) um of X1/R2, a placed block's \
                 device, not its module's"
                    .to_string(),
                unrecorded.clone(),
                r2_short.to_string(),
            ],
        ),
        (
            "a capacitor's entry at a strip",
            vec![unit("R1", body_at(0)), unit("C1", body_at(3000))],
            vec![r1(), r2(), c1.clone()],
            vec![
                on_r2(" is no strip that the cell records, which records a plate of C1 there"),
                r2_short.to_string(),
            ],
        ),
        (
            "a strip recorded twice",
            vec![
                unit("R1", body_at(0)),
                unit("R1", body_at(0)),
                unit("R2", body_at(3000)),
            ],
            vec![r1(), r2()],
            vec![
                "top: the cell records the strip at (0, 0)-(1, 5) um twice, of R1 and of R1"
                    .to_string(),
            ],
        ),
        (
            "an entry where no strip is drawn",
            vec![
                unit("R1", body_at(0)),
                unit("R2", body_at(3000)),
                unit("R2", body_at(9000)),
            ],
            vec![r1(), resistor("R2", ("b", "a"), "ppolyf_u_1k", 5000, 2)],
            vec![
                "top: the cell records a strip of R2 at (9, 0)-(10, 5) um, where it draws no \
                 strip"
                    .to_string(),
                "top: R2 has 2 units in the schematic but 1 in the cell".to_string(),
            ],
        ),
        (
            "a strip of other nets",
            both(),
            vec![r1(), resistor("R2", ("a", "c"), "ppolyf_u_1k", 5000, 1)],
            vec![
                on_r2(" (between b and a) is recorded as R2's, which is between a and c"),
                r2_short.to_string(),
            ],
        ),
        (
            "a strip of another size",
            both(),
            vec![r1(), resistor("R2", ("b", "a"), "ppolyf_u_1k", 3000, 1)],
            vec![
                on_r2(" is 1000 x 5000 nm, recorded as R2's, of 1000 x 3000 nm"),
                r2_short.to_string(),
            ],
        ),
        (
            "a strip of another class's markers",
            both(),
            vec![r1(), resistor("R2", ("b", "a"), "ppolyf_u", 5000, 1)],
            vec![
                on_r2(
                    " is recorded as R2's, of ppolyf_u, whose markers of hres and pplus would \
                     be pplus, not hres",
                ),
                r2_short.to_string(),
            ],
        ),
        (
            "R1 with more strips than one",
            both(),
            vec![resistor("R1", ("a", "b"), "ppolyf_u_1k", 5000, 2), r2()],
            vec!["top: R1 has 2 units in the schematic but 1 in the cell".to_string()],
        ),
        (
            "a record of capacitors' plates alone",
            vec![unit("C1", rect(20000, 0, 25000, 5000))],
            vec![r1(), r2(), c1.clone()],
            vec![
                "top: resistor body at (0, 0)-(1, 5) um is no strip that the cell records"
                    .to_string(),
                unrecorded.clone(),
                "top: R1 has 1 unit in the schematic but 0 in the cell".to_string(),
                r2_short.to_string(),
            ],
        ),
    ];
    for (case, passives, devices, expected) in cases {
        assert_eq!(
            refused(pair.clone(), passives, devices, &pdk),
            expected,
            "{case}"
        );
    }

    // An unmatched resistor's strip is held to the record too.
    let mut three = pair.clone();
    three.extend(draw_strip(6000, 1000, 5000, "a", "b", 140, &["res_mk", "hres"], true).0);
    assert_eq!(
        refused(
            three,
            both(),
            vec![
                r1(),
                r2(),
                resistor("R3", ("a", "b"), "ppolyf_u_1k", 5000, 1)
            ],
            &pdk
        ),
        [
            "top: resistor body at (6, 0)-(7, 5) um is no strip that the cell records",
            "top: R3 has 1 unit in the schematic but 0 in the cell",
        ]
    );

    // A body of no heads overlapping R2's strip.
    let mut stub = pair.clone();
    stub.push(shape_msg("resistor", rect(3500, 1000, 4500, 2000), ""));
    assert_eq!(
        refused(stub, both(), vec![r1(), r2()], &pdk),
        [
            on_r2(
                " is recorded as R2's but overlaps another resistor body, so it can't be counted"
            ),
            r2_short.to_string(),
        ]
    );

    // A third head on R2's side: its body is no strip.
    let mut third_head = pair.clone();
    third_head.push(shape_msg("poly", rect(2500, 2000, 3000, 3000), "a"));
    assert_eq!(
        refused(third_head, both(), vec![r1(), r2()], &pdk),
        [
            "top: the cell records a strip of R2 at (3, 0)-(4, 5) um, where it draws no strip"
                .to_string(),
            r2_short.to_string(),
        ]
    );

    // R2 of ppolyf_u, whose body pplus covers in two abutting pieces; with
    // one piece alone, its markers are neither class's.
    let mut classes = draw_strip(0, 1000, 5000, "a", "b", 140, &["res_mk", "hres"], true).0;
    classes.extend(draw_strip(3000, 1000, 5000, "b", "a", 140, &["res_mk"], false).0);
    let low = shape_msg("pplus", rect(2700, -1100, 4300, 2500), "");
    let high = shape_msg("pplus", rect(2700, 2500, 4300, 6100), "");
    let two_classes = || vec![r1(), resistor("R2", ("b", "a"), "ppolyf_u", 5000, 1)];
    let mut whole = classes.clone();
    whole.extend([low.clone(), high]);
    let read = build_recorded_cells(
        (whole, both()),
        two_classes(),
        vec![match_intent(&["R1", "R2"])],
        vec![],
        &pdk,
    );
    assert_eq!(read.matched_cuts().expect("R2's markers whole").len(), 4);
    classes.push(low);
    assert_eq!(
        refused(classes, both(), two_classes(), &pdk),
        [
            on_r2(
                " is recorded as R2's, of ppolyf_u, whose markers of hres and pplus would be \
                 pplus, not none"
            ),
            r2_short.to_string(),
        ]
    );

    // R1 of ppolyf_u_1k, whose body hres covers whole, as its class asks,
    // and pplus too, which tells ppolyf_u apart: a marker that its class
    // forbids is refused as one that it lacks is.
    let mut forbidden = draw_strip(
        0,
        1000,
        5000,
        "a",
        "b",
        140,
        &["res_mk", "hres", "pplus"],
        true,
    )
    .0;
    forbidden.extend(draw_strip(3000, 1000, 5000, "b", "a", 140, &["res_mk", "pplus"], false).0);
    assert_eq!(
        refused(forbidden, both(), two_classes(), &pdk),
        [
            "top: resistor body at (0, 0)-(1, 5) um is recorded as R1's, of ppolyf_u_1k, whose \
             markers of hres and pplus would be hres, not hres and pplus",
            "top: R1 has 1 unit in the schematic but 0 in the cell",
        ]
    );

    // R2 of a class that the PDK draws on other layers.
    let mut other_layers = pdk.clone();
    let mut moved = (other_layers.layout.resistors.iter())
        .find(|r| r.cell == "ppolyf_u_1k")
        .expect("ppolyf_u_1k")
        .clone();
    moved.cell = "ppolyf_u_1k_moved".to_string();
    moved.head = "m2".to_string();
    other_layers
        .layout
        .get_or_insert_default()
        .resistors
        .push(moved);
    assert_eq!(
        refused(
            pair,
            both(),
            vec![
                r1(),
                resistor("R2", ("b", "a"), "ppolyf_u_1k_moved", 5000, 1)
            ],
            &other_layers
        ),
        [
            on_r2(
                " is recorded as R2's, of ppolyf_u_1k_moved, which the PDK draws on resistor and m2"
            ),
            r2_short.to_string(),
        ]
    );
}

/// R1 and R2, matched, in parallel, each strip recorded, share one bottom
/// head, whose contact, short, both hold, R1 first; each has its own top
/// head and contact. Declined by R1 alone, the shared contact is still held,
/// by R2, and R1's statement waives none; declined by a statement of every
/// matched device, it is waived once.
#[test]
fn a_head_that_two_recorded_strips_share_is_held_by_both() {
    let pdk = gf180();
    let enclosed = |c: Rect, by: i64| rect(c.x0 - by, c.y0 - by, c.x1 + by, c.y1 + by);
    let shared = rect(1890, -540, 2110, -320);
    let tops = [rect(390, 5320, 610, 5540), rect(3390, 5320, 3610, 5540)];
    let mut shapes = vec![
        shape_msg("resistor", body_at(0), ""),
        shape_msg("resistor", body_at(3000), ""),
        shape_msg("poly", rect(0, -800, 4000, 0), "a"),
        shape_msg("poly", rect(0, 5000, 1000, 5800), "b"),
        shape_msg("poly", rect(3000, 5000, 4000, 5800), "b"),
        shape_msg("contact", shared, "a"),
        shape_msg("m1", enclosed(shared, 40), "a"),
    ];
    for top in tops {
        shapes.push(shape_msg("contact", top, "b"));
        shapes.push(shape_msg("m1", enclosed(top, 140), "b"));
    }
    let read = |statements| {
        build_recorded_cells(
            (
                shapes.clone(),
                vec![unit("R1", body_at(0)), unit("R2", body_at(3000))],
            ),
            vec![
                resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
                resistor_device("R2", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
            ],
            vec![match_intent(&["R1", "R2"])],
            statements,
            &pdk,
        )
    };
    let short = |cells: &Cells| -> Vec<(String, bool)> {
        (cells
            .matched_findings(&co6_hazard())
            .expect("findings")
            .iter())
        .map(|f| (f.item.clone(), f.ratio > 1.0))
        .collect()
    };
    let stated = |cells: &Cells| -> Vec<(Vec<String>, i32)> {
        (cells
            .matched_stated(&co6_hazard())
            .expect("statements")
            .iter())
        .map(|s| (s.devices.clone(), s.cuts))
        .collect()
    };
    let names = |names: &[&str]| -> Vec<String> { names.iter().map(|n| n.to_string()).collect() };

    let undeclined = read(vec![]);
    assert_eq!(
        held_cuts(&undeclined),
        [
            ("R1".to_string(), shared, names(&["R1", "R2"])),
            own_cut("R1", tops[0]),
            own_cut("R2", tops[1]),
        ]
    );
    assert_eq!(short(&undeclined), [("R1: contact".to_string(), true)]);

    let r1_declined = read(declining(&["R1"]));
    assert_eq!(short(&r1_declined), [("R2: contact".to_string(), true)]);
    assert_eq!(stated(&r1_declined), [(names(&["R1"]), 0)]);

    let all_declined = read(declining(&[]));
    assert_eq!(short(&all_declined), []);
    assert_eq!(stated(&all_declined), [(names(&["R1", "R2"]), 1)]);
}

/// A child whose cell records its parallel strips reads alike wherever it
/// is placed: under every rotation and mirror, beside a second placement of
/// itself and a child of the same drawing that records none, whose
/// resistors their nets tell apart. Each placement's findings are those of
/// its child alone, in the child's frame, held by its instance.
#[test]
fn recorded_children_read_alike_wherever_they_are_placed() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Instance, Netlist};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let (mut shapes, _) = draw_strip(0, 1000, 5000, "a", "b", 40, &["res_mk"], true);
    let (r2_ab, _) = draw_strip(3000, 1000, 5000, "b", "a", 140, &["res_mk"], true);
    let (r2_cd, _) = draw_strip(3000, 1000, 5000, "c", "d", 140, &["res_mk"], true);
    let mut plain_shapes = shapes.clone();
    shapes.extend(r2_ab);
    plain_shapes.extend(r2_cd);
    let child = |name: &str, shapes: Vec<_>, passives: Vec<_>| CellMessage {
        name: name.to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes,
            passives,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let module = |name: &str, r2: (&str, &str)| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
                resistor_device("R2", "ppolyf_u_1k", r2.0, r2.1, 1000, 5000, 1),
            ],
            intents: vec![match_intent(&["R1", "R2"])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let recorded = child(
        "recorded",
        shapes,
        vec![unit("R2", body_at(3000)), unit("R1", body_at(0))],
    );
    let plain = child("plain", plain_shapes, Vec::new());
    let modules = [module("recorded", ("b", "a")), module("plain", ("c", "d"))];
    let parts = |found: &[SignoffFinding]| -> Vec<(String, Vec<FindingPart>)> {
        (found.iter())
            .map(|f| {
                let parts = (f.parts.iter())
                    .map(|p| {
                        let mut copy = p.clone();
                        copy.instance.clear();
                        copy.transform = MessageField::none();
                        copy
                    })
                    .collect();
                (f.item.clone(), parts)
            })
            .collect()
    };
    let alone = |cell: &CellMessage, module: &Module| {
        let library = Library {
            top: cell.name.clone(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![cell.clone()],
            ..Default::default()
        };
        let package = Package {
            top: module.name.clone(),
            modules: vec![module.clone()],
            ..Default::default()
        };
        let read = Cells::read(library.encode_to_vec(), package.encode_to_vec(), &pdk_bytes)
            .expect("the child reads");
        parts(
            &read
                .matched_findings(&matched_hazard())
                .expect("the child's findings"),
        )
    };
    let recorded_alone = alone(&recorded, &modules[0]);
    let plain_alone = alone(&plain, &modules[1]);
    assert_eq!(
        recorded_alone
            .iter()
            .map(|(item, _)| item.as_str())
            .collect::<Vec<_>>(),
        ["R1: contact"]
    );

    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let at = |name: &str, cell: &str, x: i64, turned: bool| Placement {
                name: name.to_string(),
                cell: cell.to_string(),
                x,
                y: -3200,
                rotation: if turned { rotation } else { 0 },
                mirror: turned && mirror,
                ..Default::default()
            };
            let top = CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![
                        at("X1", "recorded", 7500, true),
                        at("X2", "recorded", 30000, false),
                        at("X3", "plain", 50000, true),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let instance = |name: &str, module: &str| Instance {
                name: name.to_string(),
                module: module.to_string(),
                ..Default::default()
            };
            let mut package_modules = vec![Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        instance("X1", "recorded"),
                        instance("X2", "recorded"),
                        instance("X3", "plain"),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            }];
            package_modules.extend(modules.iter().cloned());
            let library = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![top, recorded.clone(), plain.clone()],
                ..Default::default()
            };
            let package = Package {
                top: "top".to_string(),
                modules: package_modules,
                ..Default::default()
            };
            let read = Cells::read(library.encode_to_vec(), package.encode_to_vec(), &pdk_bytes)
                .expect("the top reads");
            let found = read.matched_findings(&matched_hazard()).expect("findings");
            for f in &found {
                assert!(
                    f.parts
                        .iter()
                        .all(|p| f.item.starts_with(&format!("{}/", p.instance))),
                    "rot={rotation} mirror={mirror}: {f:?}"
                );
            }
            let mut expected = Vec::new();
            for (instance, alone) in [
                ("X1", &recorded_alone),
                ("X2", &recorded_alone),
                ("X3", &plain_alone),
            ] {
                expected.extend(
                    alone
                        .iter()
                        .map(|(item, parts)| (format!("{instance}/{item}"), parts.clone())),
                );
            }
            assert_eq!(parts(&found), expected, "rot={rotation} mirror={mirror}");
        }
    }
}

fn matched_hazard() -> MatchedCuts {
    MatchedCuts {
        answer: Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(
            Box::new(pdk_rust_proto::ledare::MatchedCutRules {
                enclosures: vec![pdk_rust_proto::ledare::CutEnclosure {
                    cut: "contact".to_string(),
                    layer: "m1".to_string(),
                    enclosure_nm: 120,
                    ..Default::default()
                }],
                ..Default::default()
            }),
        )),
        source: "matched test".to_string(),
        guideline: true,
        ..Default::default()
    }
}

/// A matched resistor placed inside a child cell under every rotation (0/90/180/270)
/// and mirror produces holder-frame `MatchedCutPart` and `StatedMatchedCuts` identical
/// to the child's standalone report; and when the parent adds metal over one failing
/// cut of the same item while another cut fails worse inside the child alone, BOTH
/// parts are preserved on `SignoffFinding.parts`.
#[test]
fn matched_cuts_provenance_all_orientations_and_mixed_child_parent_failure() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist};
    use parameters_rust_proto::ledare::NoMatchedEnclosures;

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = matched_hazard();

    // Child has matched R1 (head c0 fails at 40 nm, head c1 fails at 100 nm vs 120 nm)
    // and matched R2 declined by `no_matched_enclosures`.
    let (mut s1, [c0, c1]) = draw_strip(0, 1000, 5000, "a", "b", 40, &["res_mk"], true);
    // Widen c1's m1 pad to 100 nm enclosure (still failing < 120 nm, better than c0's 40 nm).
    for s in &mut s1 {
        if s.layer == "m1" && s.net == "b" {
            s.rect = MessageField::some(cell_rust_proto::ledare::Rect {
                x0: c1.x0 - 100,
                y0: c1.y0 - 100,
                x1: c1.x1 + 100,
                y1: c1.y1 + 100,
                ..Default::default()
            });
        }
    }
    let (s2, _) = draw_strip(3000, 1000, 5000, "c", "d", 40, &["res_mk"], true);
    let mut child_shapes = s1;
    child_shapes.extend(s2);

    let child_geom = Geometry {
        shapes: child_shapes,
        no_matched_enclosures: vec![NoMatchedEnclosures {
            devices: vec!["R2".to_string()],
            why: Some("child waives R2".to_string()),
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
                resistor_device("R2", "ppolyf_u_1k", "c", "d", 1000, 5000, 1),
            ],
            intents: vec![match_intent(&["R1"]), match_intent(&["R2"])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone child reads");
    let standalone_findings = standalone.matched_findings(&hazard).unwrap();
    assert_eq!(standalone_findings.len(), 1);
    assert_eq!(standalone_findings[0].parts.len(), 2);
    let standalone_parts: Vec<FindingPart> = standalone_findings[0]
        .parts
        .iter()
        .map(|p| {
            let mut copy = p.clone();
            copy.instance.clear();
            copy.transform = MessageField::none();
            copy
        })
        .collect();
    let standalone_stated = standalone.matched_stated(&hazard).unwrap();
    assert_eq!(standalone_stated.len(), 1);

    // Every rotation x mirror placement produces identical holder-frame parts & stated metadata.
    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let parent_lib = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![
                    CellMessage {
                        name: "top".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "X1".to_string(),
                                cell: "child".to_string(),
                                x: 7500,
                                y: -3200,
                                rotation,
                                mirror,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    CellMessage {
                        name: "child".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let parent_pkg = Package {
                top: "top".to_string(),
                modules: vec![
                    Module {
                        name: "top".to_string(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            instances: vec![Instance {
                                name: "X1".to_string(),
                                module: "child".to_string(),
                                connections: vec![
                                    Connection {
                                        port: "a".to_string(),
                                        net: "in_a".to_string(),
                                        ..Default::default()
                                    },
                                    Connection {
                                        port: "b".to_string(),
                                        net: "in_b".to_string(),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    child_mod.clone(),
                ],
                ..Default::default()
            };
            let parent = Cells::read(
                parent_lib.encode_to_vec(),
                parent_pkg.encode_to_vec(),
                &pdk_bytes,
            )
            .expect("parent reads");
            let found = parent.matched_findings(&hazard).unwrap();
            assert_eq!(found.len(), 1, "rot={rotation} mirror={mirror}");
            assert_eq!(found[0].item, "X1/R1: contact");
            let normalized: Vec<FindingPart> = found[0]
                .parts
                .iter()
                .map(|p| {
                    assert_eq!(p.instance, "X1", "rot={rotation} mirror={mirror}");
                    let mut copy = p.clone();
                    copy.instance.clear();
                    copy.transform = MessageField::none();
                    copy
                })
                .collect();
            assert_eq!(
                normalized, standalone_parts,
                "rot={rotation} mirror={mirror}"
            );

            let stated = parent.matched_stated(&hazard).unwrap();
            assert_eq!(stated.len(), 1);
            assert_eq!(stated[0].instance, "X1");
            assert_eq!(stated[0].local_path, "");
            assert_eq!(stated[0].local_devices, ["R2"]);
            assert_eq!(stated[0].cuts, standalone_stated[0].cuts);
        }
    }

    // Parent adds m1 shape overlapping c1 (placed at +1000, +2000) while c0 stays
    // untouched inside X1 (worse at 40 nm vs c1's 100 nm): BOTH parts stay on the
    // finding — c0 attributed to X1 in child frame, c1 attributed to parent ("") in top frame.
    let c1_top = Rect {
        x0: c1.x0 + 1000,
        y0: c1.y0 + 2000,
        x1: c1.x1 + 1000,
        y1: c1.y1 + 2000,
    };
    let mixed_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape_msg(
                        "m1",
                        Rect {
                            x0: c1_top.x0 - 100,
                            y0: c1_top.y0 - 100,
                            x1: c1_top.x1 + 100,
                            y1: c1_top.y1 + 100,
                        },
                        "in_b",
                    )],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 1000,
                        y: 2000,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mixed_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![
                            Connection {
                                port: "a".to_string(),
                                net: "in_a".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "b".to_string(),
                                net: "in_b".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let mixed = Cells::read(
        mixed_lib.encode_to_vec(),
        mixed_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("mixed reads");
    let mixed_findings = mixed.matched_findings(&hazard).unwrap();
    assert_eq!(mixed_findings.len(), 1);
    assert_eq!(mixed_findings[0].parts.len(), 2);
    let parent_part = mixed_findings[0]
        .parts
        .iter()
        .find(|p| p.instance.is_empty())
        .expect("parent part for c1");
    let child_part = mixed_findings[0]
        .parts
        .iter()
        .find(|p| p.instance == "X1")
        .expect("child part for c0");
    assert_eq!(parent_part.local_item, "X1/R1: contact");
    assert_eq!(child_part.local_item, "R1: contact");
    let Some(finding_part::Detail::MatchedCut(pm)) = &parent_part.detail else {
        panic!("expected MatchedCut detail");
    };
    let Some(finding_part::Detail::MatchedCut(cm)) = &child_part.detail else {
        panic!("expected MatchedCut detail");
    };
    assert_eq!((pm.enclosure_nm, pm.required_nm), (100, 120));
    assert_eq!(pm.cut.as_option(), Some(&proto_rect(&c1_top)));
    assert_eq!((cm.enclosure_nm, cm.required_nm), (40, 120));
    assert_eq!(cm.cut.as_option(), Some(&proto_rect(&c0)));
}

/// A failing `matched_cuts` cut inside child `X1` whose metal is shared with a
/// parent matched device (`R_top`) serves BOTH `X1/R1` (displayed first) and
/// `R_top`: even though the cut and its immediate `m1`/`m2` pads lie inside
/// `X1`, holder attribution must require ALL participating owners to belong to
/// `X1` and therefore assign the shared cut's part to the parent (`instance = ""`).
#[test]
fn matched_cuts_shared_cut_with_parent_owner_clears_child_holder() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = MatchedCuts {
        answer: Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(
            Box::new(pdk_rust_proto::ledare::MatchedCutRules {
                enclosures: vec![
                    pdk_rust_proto::ledare::CutEnclosure {
                        cut: "contact".to_string(),
                        layer: "m1".to_string(),
                        enclosure_nm: 120,
                        ..Default::default()
                    },
                    pdk_rust_proto::ledare::CutEnclosure {
                        cut: "via1".to_string(),
                        layer: "m1".to_string(),
                        enclosure_nm: 120,
                        ..Default::default()
                    },
                    pdk_rust_proto::ledare::CutEnclosure {
                        cut: "via1".to_string(),
                        layer: "m2".to_string(),
                        enclosure_nm: 120,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }),
        )),
        source: "shared cut test".to_string(),
        guideline: true,
        ..Default::default()
    };

    // Child X1 has matched R1 (with passing 140 nm contacts) plus a failing via1
    // (40 nm m2 enclosure) sitting on R1's own `a`-head m1 pad inside X1.
    let (mut child_shapes, [c0, _]) = draw_strip(0, 1000, 5000, "a", "b", 140, &["res_mk"], true);
    let shared_via1 = Rect {
        x0: c0.x0 - 20,
        y0: c0.y0 - 20,
        x1: c0.x1 + 20,
        y1: c0.y1 + 20,
    };
    child_shapes.push(shape_msg("via1", shared_via1, "a"));
    child_shapes.push(shape_msg(
        "m2",
        Rect {
            x0: shared_via1.x0 - 40,
            y0: shared_via1.y0 - 40,
            x1: shared_via1.x1 + 40,
            y1: shared_via1.y1 + 40,
        },
        "a",
    ));

    // Parent has matched R_top on net `net_a` (with passing 140 nm contacts) and
    // an m1 strap joining R_top's `net_a` head to X1's `a`-head m1 pad — WITHOUT
    // touching `shared_via1` or its 40 nm `m2` enclosure directly!
    let (mut parent_shapes, [p0, _]) =
        draw_strip(4000, 1000, 5000, "net_a", "net_c", 140, &["res_mk"], true);
    // Bridge m1 between X1's m1 pad (right edge c0.x1 + 140) and R_top's m1 pad
    // (left edge p0.x0 - 140), keeping clear of `shared_via1` itself.
    parent_shapes.push(shape_msg(
        "m1",
        Rect {
            x0: c0.x1 + 130,
            y0: c0.y0,
            x1: p0.x0 - 130,
            y1: c0.y1,
        },
        "net_a",
    ));

    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![resistor_device(
                "R1",
                "ppolyf_u_1k",
                "a",
                "b",
                1000,
                5000,
                1,
            )],
            intents: vec![match_intent(&["R1"])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: parent_shapes,
                    // Waive `R_top` so `held_by` displays `X1/R1` first while
                    // `cut.owners` still includes both `R_top` and `X1/R1`.
                    no_matched_enclosures: vec![
                        parameters_rust_proto::ledare::NoMatchedEnclosures {
                            devices: vec!["R_top".to_string()],
                            why: Some("waive parent resistor".to_string()),
                            ..Default::default()
                        },
                    ],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: child_shapes,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices: vec![resistor_device(
                        "R_top",
                        "ppolyf_u_1k",
                        "net_a",
                        "net_c",
                        1000,
                        5000,
                        1,
                    )],
                    intents: vec![match_intent(&["R_top"])],
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![
                            Connection {
                                port: "a".to_string(),
                                net: "net_a".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "b".to_string(),
                                net: "net_b".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let cells = Cells::read(lib.encode_to_vec(), pkg.encode_to_vec(), &pdk_bytes)
        .expect("reads shared cut cells");
    let found = cells.matched_findings(&hazard).unwrap();
    let via1_finding = found
        .iter()
        .find(|f| f.item.ends_with(": via1"))
        .expect("failing via1 finding");
    // Child device `X1/R1` is displayed first (the cut lies on X1/R1's metal),
    // yet because `R_top` also shares that cut, holder attribution MUST clear to "".
    assert_eq!(via1_finding.item, "X1/R1: via1");
    assert!(!via1_finding.parts.is_empty());
    for part in &via1_finding.parts {
        assert_eq!(
            part.instance, "",
            "shared cut serving both X1/R1 and R_top must belong to parent"
        );
        assert_eq!(part.transform, MessageField::none());
    }
}

/// A narrow matched MOSFET finger whose channel-adjacent diffusion rectangle
/// overlaps zero direct contacts relies on `matched_cuts::cuts`'s same-net
/// diffusion-piece fallback (step 1 of narrow-finger flared contacts) to reach
/// the contact on its touching wide pad: when the child holds the pad, cut, and
/// enclosing metal, the failing part keeps `instance == "X1"` and matches the
/// standalone child identically in holder coordinates; when the parent encloses
/// that fallback cut (or draws the cut), holder attribution clears to `""`.
#[test]
fn matched_cuts_flared_fallback_preserves_child_and_clears_parent_enclosure() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Device, Instance, Mosfet, Netlist, device};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = MatchedCuts {
        answer: Some(pdk_rust_proto::ledare::matched_cuts::Answer::Limits(
            Box::new(pdk_rust_proto::ledare::MatchedCutRules {
                enclosures: vec![pdk_rust_proto::ledare::CutEnclosure {
                    cut: "contact".to_string(),
                    layer: "m1".to_string(),
                    enclosure_nm: 120,
                    ..Default::default()
                }],
                ..Default::default()
            }),
        )),
        source: "flared fallback holder test".to_string(),
        guideline: true,
        ..Default::default()
    };

    // Matched NFET `M1` with a narrow channel-adjacent drain diff (x = 700..1000)
    // carrying ZERO direct contacts, stepping into a touching wide pad
    // (x = 1000..1500) that holds the failing drain contact (40 nm m1 enclosure).
    let drain_cut = rect(1140, 40, 1360, 260);
    let base_child_shapes = vec![
        // Source diff with ample m1 enclosure (150 nm >= 120 nm).
        shape_msg("diff", rect(0, 0, 500, 300), "s"),
        shape_msg("contact", rect(140, 40, 360, 260), "s"),
        shape_msg("m1", rect(-10, -110, 510, 410), "s"),
        // Channel + gate poly.
        shape_msg("diff", rect(500, 0, 700, 300), ""),
        shape_msg("poly", rect(500, -200, 700, 500), "g"),
        // Narrow channel-adjacent drain diff (zero contacts on x = 700..1000).
        shape_msg("diff", rect(700, 0, 1000, 300), "d"),
        // Touching flared wide drain pad carrying the fallback contact.
        shape_msg("diff", rect(1000, -100, 1500, 400), "d"),
        shape_msg("contact", drain_cut, "d"),
        shape_msg("nplus", rect(-200, -200, 1700, 600), ""),
    ];
    let mut child_with_m1 = base_child_shapes.clone();
    child_with_m1.push(shape_msg("m1", rect(1100, 0, 1400, 300), "d"));

    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![Device {
                name: "M1".to_string(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: "d".to_string(),
                    g: "g".to_string(),
                    s: "s".to_string(),
                    b: "vss".to_string(),
                    device_class: "nfet_03v3".to_string(),
                    finger_width_nm: 300,
                    length_nm: 200,
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            intents: vec![match_intent(&["M1"])],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Standalone child: fallback finds `drain_cut` on the touching wide pad.
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: child_with_m1.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone reads");
    let standalone_found = standalone.matched_findings(&hazard).unwrap();
    assert_eq!(standalone_found.len(), 1);
    assert_eq!(standalone_found[0].parts.len(), 1);
    let standalone_part = standalone_found[0].parts[0].clone();
    let Some(report_rust_proto::ledare::finding_part::Detail::MatchedCut(sm)) =
        &standalone_part.detail
    else {
        panic!("expected MatchedCut detail");
    };
    assert_eq!(sm.cut.as_option(), Some(&proto_rect(&drain_cut)));
    assert_eq!((sm.enclosure_nm, sm.required_nm), (40, 120));

    // Case 1: Placed child under 180-degree rotation + mirror keeps `instance == "X1"`
    // and reproduces the standalone part identically in holder coordinates.
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections: vec![
                            Connection {
                                port: "d".to_string(),
                                net: "net_d".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "g".to_string(),
                                net: "net_g".to_string(),
                                ..Default::default()
                            },
                            Connection {
                                port: "s".to_string(),
                                net: "net_s".to_string(),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let placed_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 4000,
                        y: 1000,
                        rotation: 180,
                        mirror: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: child_with_m1,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let placed = Cells::read(
        placed_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("placed reads");
    let placed_found = placed.matched_findings(&hazard).unwrap();
    assert_eq!(placed_found.len(), 1);
    assert_eq!(placed_found[0].parts.len(), 1);
    assert_eq!(placed_found[0].parts[0].instance, "X1");
    let mut normalized = placed_found[0].parts[0].clone();
    normalized.instance.clear();
    normalized.transform = MessageField::none();
    assert_eq!(normalized, standalone_part);

    // Case 2: Parent encloses the fallback contact on `m1` (60 nm < 120 nm) ->
    // holder attribution MUST clear to `""` (never falsely assigned to `X1`).
    let parent_enclosed_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape_msg("m1", rect(1080, -20, 1420, 320), "net_d")],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: base_child_shapes.clone(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_enclosed = Cells::read(
        parent_enclosed_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent_enclosed reads");
    let parent_found = parent_enclosed.matched_findings(&hazard).unwrap();
    assert_eq!(parent_found.len(), 1);
    assert_eq!(parent_found[0].parts.len(), 1);
    assert_eq!(
        parent_found[0].parts[0].instance, "",
        "parent-enclosed fallback cut must belong to parent, not X1"
    );
    assert_eq!(parent_found[0].parts[0].transform, MessageField::none());
    let Some(report_rust_proto::ledare::finding_part::Detail::MatchedCut(pm)) =
        &parent_found[0].parts[0].detail
    else {
        panic!("expected MatchedCut detail");
    };
    assert_eq!((pm.enclosure_nm, pm.required_nm), (60, 120));

    // Case 3: Move ONLY the wide `diff` rectangle (x = 1000..1500) to the parent on
    // `net_d`, keeping channel, narrow `diff`, `contact`, and `m1` all in child `X1`.
    // The standalone child has NO diffusion path to `drain_cut`, so the full layout
    // still measures it while BOTH finding attribution and stated-cut attribution
    // (`no_matched_enclosures`) MUST clear child ownership (`instance == ""`).
    let wide_diff_rect = rect(1000, -100, 1500, 400);
    let mut child_without_wide_diff: Vec<_> = base_child_shapes
        .into_iter()
        .filter(|s| {
            !(s.layer == "diff"
                && s.rect.as_option().is_some_and(|r| {
                    (r.x0, r.y0, r.x1, r.y1)
                        == (
                            wide_diff_rect.x0,
                            wide_diff_rect.y0,
                            wide_diff_rect.x1,
                            wide_diff_rect.y1,
                        )
                }))
        })
        .collect();
    child_without_wide_diff.push(shape_msg("m1", rect(1100, 0, 1400, 300), "d"));

    let parent_wide_diff_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape_msg("diff", wide_diff_rect, "net_d")],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: child_without_wide_diff.clone(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_wide = Cells::read(
        parent_wide_diff_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent_wide reads");
    let wide_found = parent_wide.matched_findings(&hazard).unwrap();
    assert_eq!(wide_found.len(), 1);
    assert_eq!(wide_found[0].item, "X1/M1: contact");
    assert_eq!(wide_found[0].parts.len(), 1);
    assert_eq!(
        wide_found[0].parts[0].instance, "",
        "fallback cut bridged by parent wide diff must clear child finding attribution"
    );
    assert_eq!(wide_found[0].parts[0].transform, MessageField::none());
    let Some(report_rust_proto::ledare::finding_part::Detail::MatchedCut(wm)) =
        &wide_found[0].parts[0].detail
    else {
        panic!("expected MatchedCut detail");
    };
    assert_eq!(wm.cut.as_option(), Some(&proto_rect(&drain_cut)));
    assert_eq!((wm.enclosure_nm, wm.required_nm), (40, 120));

    // Stated-cut path (`no_matched_enclosures` on `M1` inside child `X1`):
    // - When child holds the wide diff pad too, stated cut retains `instance == "X1"`.
    // - When parent holds the wide diff pad, the waived cut still counts (`cuts == 1`),
    //   while stated-cut attribution clears (`instance == ""`).
    let child_waiver = vec![parameters_rust_proto::ledare::NoMatchedEnclosures {
        devices: vec!["M1".to_string()],
        why: Some("waive flared narrow finger".to_string()),
        ..Default::default()
    }];
    let mut stated_child_lib = placed_lib;
    if let Some(cell::Body::Geometry(g)) = &mut stated_child_lib.cells[1].body {
        g.no_matched_enclosures = child_waiver.clone();
    }
    let stated_child_cells = Cells::read(
        stated_child_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("stated_child_cells reads");
    let stated_child = stated_child_cells.matched_stated(&hazard).unwrap();
    assert_eq!(stated_child.len(), 1);
    assert_eq!(stated_child[0].cuts, 1);
    assert_eq!(stated_child[0].instance, "X1");
    assert_eq!(stated_child[0].local_devices, ["M1"]);

    let mut stated_parent_wide_lib = parent_wide_diff_lib;
    if let Some(cell::Body::Geometry(g)) = &mut stated_parent_wide_lib.cells[1].body {
        g.no_matched_enclosures = child_waiver;
    }
    let stated_parent_wide_cells = Cells::read(
        stated_parent_wide_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("stated_parent_wide_cells reads");
    let stated_parent_wide = stated_parent_wide_cells.matched_stated(&hazard).unwrap();
    assert_eq!(stated_parent_wide.len(), 1);
    assert_eq!(
        stated_parent_wide[0].cuts, 1,
        "waived fallback cut must remain counted in full-layout measurement"
    );
    assert_eq!(
        stated_parent_wide[0].instance, "",
        "fallback cut bridged by parent wide diff must clear child stated-cut attribution"
    );
    assert_eq!(stated_parent_wide[0].local_path, "");
    assert!(stated_parent_wide[0].local_devices.is_empty());

    // Case 4: X1's wide pad is detached from X1's narrow diff (left edge moved
    // from x=1000 to x=1100 so it encloses `drain_cut` without touching X1's
    // narrow diff at x=700..1000), while sibling instance `X2` provides a
    // self-contained same-net diff path touching X1's channel at
    // (700, 250)-(1000, 350) and reaching the cut at (1000, -100)-(1500, 400).
    // Even though X2's own path is wholly within X2, it is NOT within X1 (the
    // matched finger's holder), so removing X2 leaves the cut unreachable from
    // X1: both finding and stated-cut paths MUST clear child attribution to `""`
    // in either placement order.
    let mut x1_detached_shapes = child_without_wide_diff;
    x1_detached_shapes.push(shape_msg("diff", rect(1100, -100, 1500, 400), "d"));
    let x2_bridge_shapes = vec![
        shape_msg("diff", rect(700, 250, 1000, 350), "b"),
        shape_msg("diff", rect(1000, -100, 1500, 400), "b"),
    ];
    let x2_bridge_mod = Module {
        name: "bridge".to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let mut x2_pkg = parent_pkg;
    if let Some(module::Body::Netlist(n)) = &mut x2_pkg.modules[0].body {
        n.instances.push(Instance {
            name: "X2".to_string(),
            module: "bridge".to_string(),
            connections: vec![Connection {
                port: "b".to_string(),
                net: "net_d".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    x2_pkg.modules.push(x2_bridge_mod);

    for x2_first in [false, true] {
        let mut placements = vec![
            Placement {
                name: "X1".to_string(),
                cell: "child".to_string(),
                ..Default::default()
            },
            Placement {
                name: "X2".to_string(),
                cell: "bridge".to_string(),
                ..Default::default()
            },
        ];
        if x2_first {
            placements.reverse();
        }
        let x2_lib = Library {
            top: "top".to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![
                CellMessage {
                    name: "top".to_string(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        placements,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                CellMessage {
                    name: "child".to_string(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes: x1_detached_shapes.clone(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                CellMessage {
                    name: "bridge".to_string(),
                    body: Some(cell::Body::Geometry(Box::new(Geometry {
                        shapes: x2_bridge_shapes.clone(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let x2_cells = Cells::read(x2_lib.encode_to_vec(), x2_pkg.encode_to_vec(), &pdk_bytes)
            .expect("x2_cells reads");
        let x2_found = x2_cells.matched_findings(&hazard).unwrap();
        assert_eq!(x2_found.len(), 1, "x2_first={x2_first}");
        assert_eq!(x2_found[0].item, "X1/M1: contact");
        assert_eq!(x2_found[0].parts.len(), 1);
        assert_eq!(
            x2_found[0].parts[0].instance, "",
            "sibling X2 diff bridging X1's channel to cut must clear finding attribution (x2_first={x2_first})"
        );
        assert_eq!(x2_found[0].parts[0].transform, MessageField::none());
        let Some(report_rust_proto::ledare::finding_part::Detail::MatchedCut(xm)) =
            &x2_found[0].parts[0].detail
        else {
            panic!("expected MatchedCut detail");
        };
        assert_eq!(xm.cut.as_option(), Some(&proto_rect(&drain_cut)));
        assert_eq!((xm.enclosure_nm, xm.required_nm), (40, 120));

        // Same sibling-bridge setup on the stated-cut (`no_matched_enclosures`) path.
        let mut x2_stated_lib = x2_lib;
        if let Some(cell::Body::Geometry(g)) = &mut x2_stated_lib.cells[1].body {
            g.no_matched_enclosures = vec![parameters_rust_proto::ledare::NoMatchedEnclosures {
                devices: vec!["M1".to_string()],
                why: Some("waive flared narrow finger".to_string()),
                ..Default::default()
            }];
        }
        let x2_stated_cells = Cells::read(
            x2_stated_lib.encode_to_vec(),
            x2_pkg.encode_to_vec(),
            &pdk_bytes,
        )
        .expect("x2_stated_cells reads");
        let x2_stated = x2_stated_cells.matched_stated(&hazard).unwrap();
        assert_eq!(x2_stated.len(), 1, "x2_first={x2_first}");
        assert_eq!(x2_stated[0].cuts, 1);
        assert_eq!(
            x2_stated[0].instance, "",
            "sibling X2 diff bridge must clear stated-cut attribution (x2_first={x2_first})"
        );
        assert_eq!(x2_stated[0].local_path, "");
        assert!(x2_stated[0].local_devices.is_empty());
    }
}

/// Routing over resistors across all 8 placement orientations produces holder-frame
/// `ResistorRoutingPart` identical to standalone; and parent metal crossing a child's
/// resistor clears that resistor's child holder while an untouched sibling child keeps its
/// direct holder and holder-frame geometry.
#[test]
fn routing_over_resistors_provenance_orientations_and_parent_metal_clearing() {
    use buffa::{Message, MessageField};
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist};
    use signoff_rust_proto::ledare::{ResistorClasses, routing_over_resistors};

    let pdk = gf180();
    let pdk_bytes = pdk.encode_to_vec();
    let hazard = RoutingOverResistors {
        answer: Some(routing_over_resistors::Answer::Limits(Box::new(
            ResistorClasses {
                classes: vec!["poly_high".to_string()],
                ..Default::default()
            },
        ))),
        source: "resistor routing test".to_string(),
        guideline: true,
        ..Default::default()
    };

    // Child has R1 crossed by child's own unrelated `m1` net `sig`.
    let (mut child_shapes, _) = draw_strip(0, 1000, 5000, "a", "b", 120, &["res_mk"], true);
    child_shapes.push(shape_msg("m1", rect(-200, 1000, 1200, 2000), "sig"));
    let child_geom = Geometry {
        shapes: child_shapes,
        ..Default::default()
    };
    let child_mod = Module {
        name: "child".to_string(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![resistor_device(
                "R1",
                "ppolyf_u_1k",
                "a",
                "b",
                1000,
                5000,
                1,
            )],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let standalone_lib = Library {
        top: "child".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "child".to_string(),
            body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let standalone_pkg = Package {
        top: "child".to_string(),
        modules: vec![child_mod.clone()],
        ..Default::default()
    };
    let standalone = Cells::read(
        standalone_lib.encode_to_vec(),
        standalone_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("standalone child reads");
    let standalone_findings = standalone.resistor_routing(&hazard).unwrap();
    assert_eq!(standalone_findings.len(), 1);
    assert_eq!(standalone_findings[0].parts.len(), 1);
    let mut standalone_part = standalone_findings[0].parts[0].clone();
    standalone_part.instance.clear();
    standalone_part.transform = MessageField::none();

    // All 8 orientations match standalone holder-frame `ResistorRoutingPart` identically.
    for rotation in [0_i32, 90, 180, 270] {
        for mirror in [false, true] {
            let parent_lib = Library {
                top: "top".to_string(),
                pdk: "gf180mcuD".to_string(),
                cells: vec![
                    CellMessage {
                        name: "top".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(Geometry {
                            placements: vec![Placement {
                                name: "X1".to_string(),
                                cell: "child".to_string(),
                                x: -4500,
                                y: 9000,
                                rotation,
                                mirror,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    CellMessage {
                        name: "child".to_string(),
                        body: Some(cell::Body::Geometry(Box::new(child_geom.clone()))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let parent_pkg = Package {
                top: "top".to_string(),
                modules: vec![
                    Module {
                        name: "top".to_string(),
                        body: Some(module::Body::Netlist(Box::new(Netlist {
                            instances: vec![Instance {
                                name: "X1".to_string(),
                                module: "child".to_string(),
                                connections: vec![
                                    Connection {
                                        port: "a".to_string(),
                                        net: "na".to_string(),
                                        ..Default::default()
                                    },
                                    Connection {
                                        port: "b".to_string(),
                                        net: "nb".to_string(),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    child_mod.clone(),
                ],
                ..Default::default()
            };
            let parent = Cells::read(
                parent_lib.encode_to_vec(),
                parent_pkg.encode_to_vec(),
                &pdk_bytes,
            )
            .expect("parent reads");
            let found = parent.resistor_routing(&hazard).unwrap();
            assert_eq!(found.len(), 1, "rot={rotation} mirror={mirror}");
            assert_eq!(found[0].parts.len(), 1);
            assert_eq!(found[0].parts[0].instance, "X1");
            let mut normalized = found[0].parts[0].clone();
            normalized.instance.clear();
            normalized.transform = MessageField::none();
            assert_eq!(
                normalized, standalone_part,
                "rot={rotation} mirror={mirror}"
            );
        }
    }

    // Two sibling placements X1 and X2: parent draws m2 crossing X1/R1 while X2/R1 is
    // crossed only by X2's own m1 -> X1/R1 clears child holder (`instance == ""`), X2/R1 keeps "X2".
    let parent_lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape_msg("m2", rect(-200, 2500, 1200, 3500), "top_sig")],
                    placements: vec![
                        Placement {
                            name: "X1".to_string(),
                            cell: "child".to_string(),
                            x: 0,
                            y: 0,
                            ..Default::default()
                        },
                        Placement {
                            name: "X2".to_string(),
                            cell: "child".to_string(),
                            x: 10000,
                            y: 0,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent_pkg = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![
                        Instance {
                            name: "X1".to_string(),
                            module: "child".to_string(),
                            connections: vec![
                                Connection {
                                    port: "a".to_string(),
                                    net: "na1".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "b".to_string(),
                                    net: "nb1".to_string(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        },
                        Instance {
                            name: "X2".to_string(),
                            module: "child".to_string(),
                            connections: vec![
                                Connection {
                                    port: "a".to_string(),
                                    net: "na2".to_string(),
                                    ..Default::default()
                                },
                                Connection {
                                    port: "b".to_string(),
                                    net: "nb2".to_string(),
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            child_mod,
        ],
        ..Default::default()
    };
    let parent = Cells::read(
        parent_lib.encode_to_vec(),
        parent_pkg.encode_to_vec(),
        &pdk_bytes,
    )
    .expect("parent reads");
    let found = parent.resistor_routing(&hazard).unwrap();
    assert_eq!(found.len(), 2);
    let f1 = found.iter().find(|f| f.item == "X1/R1").expect("X1/R1");
    let f2 = found.iter().find(|f| f.item == "X2/R1").expect("X2/R1");
    assert_eq!(f1.parts.len(), 1);
    assert_eq!(f1.parts[0].instance, "");
    assert_eq!(f1.parts[0].local_item, "X1/R1");
    let Some(finding_part::Detail::ResistorRouting(r1)) = &f1.parts[0].detail else {
        panic!("expected ResistorRouting detail");
    };
    assert_eq!(r1.crossings.len(), 2);

    assert_eq!(f2.parts.len(), 1);
    assert_eq!(f2.parts[0].instance, "X2");
    assert_eq!(f2.parts[0].local_item, "R1");
    let mut normalized_f2 = f2.parts[0].clone();
    normalized_f2.instance.clear();
    normalized_f2.transform = MessageField::none();
    assert_eq!(normalized_f2, standalone_part);
}

/// The routing over resistors' answer of the class `poly_high`.
fn poly_high_routing() -> RoutingOverResistors {
    use signoff_rust_proto::ledare::{ResistorClasses, routing_over_resistors};
    RoutingOverResistors {
        answer: Some(routing_over_resistors::Answer::Limits(Box::new(
            ResistorClasses {
                classes: vec!["poly_high".to_string()],
                ..Default::default()
            },
        ))),
        source: "resistor routing test".to_string(),
        guideline: true,
        ..Default::default()
    }
}

/// Two `ppolyf_u_1k` in parallel between a and b, 1 um by 5 um each, R1
/// at x = 0 on the body net vss and R2 at x = 5 um the other way round, on
/// a body net of its own, nb; and the strips that their cell records, each
/// with its device, by `record` of R1's and of R2's.
fn parallel_pair(
    record: [&str; 2],
) -> (
    Vec<cell_rust_proto::ledare::Shape>,
    Vec<circuit_rust_proto::ledare::Device>,
    Vec<cell_rust_proto::ledare::PassiveUnit>,
) {
    let (mut shapes, _) = draw_strip(0, 1000, 5000, "a", "b", 120, &["res_mk"], true);
    shapes.extend(draw_strip(5000, 1000, 5000, "a", "b", 120, &["res_mk"], true).0);
    let mut r2 = resistor_device("R2", "ppolyf_u_1k", "b", "a", 1000, 5000, 1);
    if let Some(device::Kind::PdkResistor(r)) = &mut r2.kind {
        r.body = "nb".to_string();
    }
    let devices = vec![
        resistor_device("R1", "ppolyf_u_1k", "a", "b", 1000, 5000, 1),
        r2,
    ];
    let passives = [(record[0], 0), (record[1], 5000)]
        .into_iter()
        .map(|(device, x)| cell_rust_proto::ledare::PassiveUnit {
            device: device.to_string(),
            rect: buffa::MessageField::some(cell_rust_proto::ledare::Rect {
                x0: x,
                y0: 0,
                x1: x + 1000,
                y1: 5000,
                ..Default::default()
            }),
            ..Default::default()
        })
        .collect();
    (shapes, devices, passives)
}

/// A library of one cell, "top", of `shapes` and the record `passives`,
/// and the circuit of its module of `devices`, as their bytes.
fn recorded_top(
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    passives: Vec<cell_rust_proto::ledare::PassiveUnit>,
    devices: Vec<circuit_rust_proto::ledare::Device>,
) -> (Vec<u8>, Vec<u8>) {
    use buffa::Message;
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, cell};
    let library = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![CellMessage {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                passives,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_string(),
        modules: vec![Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };
    (library.encode_to_vec(), circuit.encode_to_vec())
}

/// R1 and R2 in parallel, each strip recorded: the routing over resistors
/// holds a conductor of vss, R1's body net, over R2's strip alone to R2,
/// whose own nets are a, b and nb, and none of nb over it; and a conductor
/// of nb over R1's strip to R1. Without the record, the units are refused
/// whole, as before.
#[test]
fn routing_over_recorded_parallel_resistors_reads_each_its_own() {
    use buffa::Message;
    let pdk = gf180();
    let (mut shapes, devices, passives) = parallel_pair(["R1", "R2"]);
    shapes.push(shape_msg("m1", rect(4800, 1000, 6200, 2000), "vss"));
    shapes.push(shape_msg("m1", rect(4800, 3000, 6200, 4000), "nb"));
    shapes.push(shape_msg("m1", rect(-200, 3000, 1200, 4000), "nb"));
    let (library, circuit) = recorded_top(shapes.clone(), passives, devices.clone());
    let cells = Cells::read(library, circuit, &pdk.encode_to_vec()).expect("the cells read");
    let found = cells.resistor_routing(&poly_high_routing()).unwrap();
    let crossed: Vec<(&str, Vec<(String, Rect)>)> = (found.iter())
        .map(|f| {
            let Some(finding_part::Detail::ResistorRouting(part)) = &f.parts[0].detail else {
                panic!("a resistor routing part");
            };
            let crossings = (part.crossings.iter())
                .map(|c| (c.layer.clone(), cell_tree::rect(c.rect.as_option())))
                .collect();
            (f.item.as_str(), crossings)
        })
        .collect();
    assert_eq!(
        crossed,
        [
            ("R1", vec![("m1".to_string(), rect(-200, 3000, 1200, 4000))]),
            ("R2", vec![("m1".to_string(), rect(4800, 1000, 6200, 2000))]),
        ]
    );
    let (library, circuit) = recorded_top(shapes, Vec::new(), devices);
    let cells = Cells::read(library, circuit, &pdk.encode_to_vec()).expect("the cells read");
    match cells.resistor_routing(&poly_high_routing()) {
        Err(Failure::Units(error)) => assert!(
            error.problems[0].ends_with(
                "(between a and b) is R1 or R2, which are on the same nets: the units of \
                 parallel resistors can't be told apart"
            ),
            "{error:?}"
        ),
        other => panic!("{other:?}"),
    }
}

/// R1 and R2 in parallel in a child placed by its parent at X1, each strip
/// recorded in the child's cell: the child's own conductor over R2's strip
/// is X1/R2's finding, held by X1 as R2, and the parent's over R1's strip
/// X1/R1's, the parent's own.
#[test]
fn routing_over_a_placed_childs_recorded_parallel_resistors() {
    use buffa::Message;
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    use circuit_rust_proto::ledare::{Connection, Instance, Netlist};
    let pdk = gf180();
    let (mut shapes, devices, passives) = parallel_pair(["R1", "R2"]);
    shapes.push(shape_msg("m1", rect(4800, 1000, 6200, 2000), "vss"));
    let library = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![shape_msg("m2", rect(19_800, 2500, 21_200, 3500), "sig")],
                    placements: vec![Placement {
                        name: "X1".to_string(),
                        cell: "child".to_string(),
                        x: 20_000,
                        y: 0,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "child".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes,
                    passives,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let connections = ["a", "b"]
        .into_iter()
        .map(|port| Connection {
            port: port.to_string(),
            net: format!("n{port}"),
            ..Default::default()
        })
        .collect();
    let circuit = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: vec![Instance {
                        name: "X1".to_string(),
                        module: "child".to_string(),
                        connections,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Module {
                name: "child".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let cells = Cells::read(
        library.encode_to_vec(),
        circuit.encode_to_vec(),
        &pdk.encode_to_vec(),
    )
    .expect("the cells read");
    let found = cells.resistor_routing(&poly_high_routing()).unwrap();
    let held: Vec<(&str, &str, &str)> = (found.iter())
        .map(|f| {
            let part = &f.parts[0];
            (
                f.item.as_str(),
                part.instance.as_str(),
                part.local_item.as_str(),
            )
        })
        .collect();
    assert_eq!(held, [("X1/R1", "", "X1/R1"), ("X1/R2", "X1", "R2")]);
}

/// A record that names R1's strip twice and leaves R2's out is refused
/// alike by both readers of the units of a cell's tree, the routing over
/// resistors' and the matching test's, whole, naming each problem.
#[test]
fn both_readers_refuse_an_inconsistent_record() {
    use buffa::Message;
    let pdk = gf180();
    let (shapes, devices, mut passives) = parallel_pair(["R1", "R1"]);
    passives[1] = passives[0].clone();
    let (library, circuit) = recorded_top(shapes, passives, devices);
    let expected = [
        "top: the cell records the strip at (0, 0)-(1, 5) um twice, of R1 and of R1",
        "top: resistor body at (5, 0)-(6, 5) um is no strip that the cell records",
        "top: R2 has 1 unit in the schematic but 0 in the cell",
    ];
    let cells = Cells::read(library.clone(), circuit.clone(), &pdk.encode_to_vec())
        .expect("the cells read");
    match cells.resistor_routing(&poly_high_routing()) {
        Err(Failure::Units(error)) => assert_eq!(error.problems, expected),
        other => panic!("{other:?}"),
    }
    let tree = Tree::read(library).expect("the cells read");
    let package = Package::decode_from_slice(&circuit).expect("the circuit decodes");
    match passive_units_of(&tree, &package, &pdk.layout) {
        Err(Failure::Units(error)) => assert_eq!(error.problems, expected),
        other => panic!("{other:?}"),
    }
}

/// A placement whose offset passes 64 bits as it is composed, of a subtree
/// that draws nothing, fails no reading of a cell that records no strips,
/// as its matched cuts move no record; a cell that records them composes
/// every placement to move its record, and refuses it.
#[test]
fn only_a_record_to_move_composes_the_placements() {
    use buffa::Message;
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, Placement, cell};
    let pdk = gf180();
    let (shapes, cuts) = draw_strip(0, 1000, 5000, "a", "b", 140, &["res_mk"], true);
    let at = |name: &str, x: i64| Placement {
        name: name.to_string(),
        cell: name.to_lowercase(),
        x,
        ..Default::default()
    };
    let library = |passives| Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![
            CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: shapes.clone(),
                    passives,
                    placements: vec![at("Mid", i64::MAX - 10)],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "mid".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![at("Leaf", 100)],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            CellMessage {
                name: "leaf".to_string(),
                body: Some(cell::Body::Geometry(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let empty = |name: &str| Module {
        name: name.to_string(),
        body: Some(module::Body::Netlist(Box::default())),
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_string(),
        modules: vec![
            Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(
                    circuit_rust_proto::ledare::Netlist {
                        devices: vec![resistor_device(
                            "R1",
                            "ppolyf_u_1k",
                            "a",
                            "b",
                            1000,
                            5000,
                            1,
                        )],
                        intents: vec![match_intent(&["R1"])],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            empty("mid"),
            empty("leaf"),
        ],
        ..Default::default()
    };
    let read = |passives| {
        Cells::read(
            library(passives).encode_to_vec(),
            circuit.encode_to_vec(),
            &pdk.encode_to_vec(),
        )
        .expect("the cells read")
    };
    assert_eq!(
        held_cuts(&read(Vec::new())),
        [own_cut("R1", cuts[0]), own_cut("R1", cuts[1])]
    );
    assert!(matches!(
        read(vec![unit("R1", body_at(0))]).matched_cuts(),
        Err(Failure::Overflow)
    ));
}

/// A PDK's descriptor, by the rlocation path that the test's environment
/// gives in `variable`.
fn descriptor_of(variable: &str) -> pdk_rust_proto::ledare::Pdk {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

/// Of the descriptor `pdk`, a MIM capacitor `name` from `a` to `b` of its
/// first capacitor layout's class, 5 by 10 um.
fn mim_device(
    pdk: &pdk_rust_proto::ledare::Pdk,
    name: &str,
    a: &str,
    b: &str,
) -> circuit_rust_proto::ledare::Device {
    use circuit_rust_proto::ledare::{Device, PdkCapacitor};
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: pdk.layout.capacitors[0].cell.clone(),
            device_class: "mim".to_string(),
            width_nm: 5000,
            length_nm: 10_000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The top plate of `mim_plate` at `x`.
fn mim_top(x: i64) -> Rect {
    rect(x, 0, x + 5000, 10_000)
}

/// A top plate of `top` at `x` over a bottom plate of `bottom`, on the
/// layers of `pdk`'s first capacitor layout.
fn mim_plate(
    pdk: &pdk_rust_proto::ledare::Pdk,
    x: i64,
    top: &str,
    bottom: &str,
) -> Vec<cell_rust_proto::ledare::Shape> {
    let layout = &pdk.layout.capacitors[0];
    vec![
        shape_msg(&layout.plate, mim_top(x), top),
        shape_msg(
            &layout.bottom,
            rect(x - 1000, -1000, x + 6000, 11_000),
            bottom,
        ),
    ]
}

/// On each PDK, every cell that records its strips and plates is held to
/// its record once, in its own frame, however often and however turned it
/// is placed, and whatever groups its siblings have: a groupless block whose
/// plates are drawn right but recorded as each other's is refused beside a
/// block with a matched group and without one, once, by its cell's name; a
/// turn recorded of another device than the plate's record is refused too.
/// A cell that records nothing isn't held, though its parallel plates on
/// one pair of nets can't be told apart by their nets (as the whole tree's
/// units, which read it by them, refuse it), and a block whose records are
/// its drawing's passes, turned or not.
#[test]
fn every_cell_s_passive_record_is_held_once_beside_any_groups() {
    use cell_rust_proto::ledare::{
        Cell as CellMessage, Geometry, Library, Placement, TurnedDevice, cell,
    };
    use circuit_rust_proto::ledare::{Instance, Netlist};

    for (variable, pdk_name) in [("GF180MCUD", "gf180mcuD"), ("SKY130A", "sky130A")] {
        let pdk = descriptor_of(variable);
        let cell_of = |name: &str,
                       plates: &[(i64, &str, &str)],
                       passives: Vec<cell_rust_proto::ledare::PassiveUnit>,
                       turned: Vec<TurnedDevice>| CellMessage {
            name: name.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: (plates.iter())
                    .flat_map(|&(x, top, bottom)| mim_plate(&pdk, x, top, bottom))
                    .collect(),
                passives,
                turned,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let module_of = |name: &str, devices: &[(&str, &str, &str)], matched: bool| Module {
            name: name.to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: (devices.iter())
                    .map(|&(device, a, b)| mim_device(&pdk, device, a, b))
                    .collect(),
                intents: if matched {
                    vec![match_intent(&["C1", "C2"])]
                } else {
                    Vec::new()
                },
                ..Default::default()
            }))),
            ..Default::default()
        };
        let two = [(0, "a", "b"), (20_000, "c", "d")];
        let caps = [("C1", "a", "b"), ("C2", "c", "d")];
        let right = vec![unit("C1", mim_top(0)), unit("C2", mim_top(20_000))];
        let cells = [
            cell_of("good", &two, right.clone(), Vec::new()),
            cell_of(
                "swapped",
                &two,
                vec![unit("C2", mim_top(0)), unit("C1", mim_top(20_000))],
                Vec::new(),
            ),
            cell_of(
                "turned",
                &two,
                right.clone(),
                vec![TurnedDevice {
                    device: "C2".to_string(),
                    rotation: 90,
                    plates: vec![cell_rust_proto::ledare::Rect {
                        x0: 0,
                        y0: 0,
                        x1: 5000,
                        y1: 10_000,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
            ),
            cell_of(
                "plain",
                &[(0, "a", "b"), (20_000, "a", "b")],
                Vec::new(),
                Vec::new(),
            ),
            cell_of(
                "matched",
                &[(0, "p", "n"), (20_000, "q", "n")],
                right.clone(),
                Vec::new(),
            ),
        ];
        let modules = [
            module_of("good", &caps, false),
            module_of("swapped", &caps, false),
            module_of("turned", &caps, false),
            module_of("plain", &[("E1", "a", "b"), ("E2", "a", "b")], false),
            module_of("matched", &[("C1", "p", "n"), ("C2", "q", "n")], true),
        ];
        // The top placing each of `placed`, an instance's name and its cell,
        // 100 um apart, every other one turned a quarter and mirrored.
        let tree_of = |placed: &[(&str, &str)]| {
            let placements = (placed.iter().enumerate())
                .map(|(k, &(name, cell))| Placement {
                    name: name.to_string(),
                    cell: cell.to_string(),
                    x: 100_000 * k as i64,
                    y: 7000,
                    rotation: if k % 2 == 1 { 90 } else { 0 },
                    mirror: k % 2 == 1,
                    ..Default::default()
                })
                .collect();
            let top = CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements,
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let library = Library {
                top: "top".to_string(),
                pdk: pdk_name.to_string(),
                cells: std::iter::once(top).chain(cells.iter().cloned()).collect(),
                ..Default::default()
            };
            let top_module = Module {
                name: "top".to_string(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances: (placed.iter())
                        .map(|&(name, cell)| Instance {
                            name: name.to_string(),
                            module: cell.to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                }))),
                ..Default::default()
            };
            let package = Package {
                top: "top".to_string(),
                modules: std::iter::once(top_module)
                    .chain(modules.iter().cloned())
                    .collect(),
                ..Default::default()
            };
            (
                Tree::read(buffa::Message::encode_to_vec(&library)).expect("the cells read"),
                package,
            )
        };
        let held = |placed: &[(&str, &str)]| -> Result<(), Vec<String>> {
            let (tree, package) = tree_of(placed);
            let modules: HashMap<&str, &Module> = package
                .modules
                .iter()
                .map(|m| (m.name.as_str(), m))
                .collect();
            match recorded_units_of(&tree, &modules, Some(&pdk.layout)) {
                Ok(()) => Ok(()),
                Err(Failure::Units(error)) => {
                    assert_eq!(error.cell, "top", "{pdk_name}");
                    Err(error.problems)
                }
                Err(other) => panic!("{pdk_name}: {other:?}"),
            }
        };
        let swapped = vec![
            "swapped: top plate at (0, 0)-(5, 10) um (from a to b) is recorded as C2's, which \
             is from c to d"
                .to_string(),
            "swapped: top plate at (20, 0)-(25, 10) um (from c to d) is recorded as C1's, which \
             is from a to b"
                .to_string(),
            "swapped: C1 has 1 unit in the schematic but 0 in the cell".to_string(),
            "swapped: C2 has 1 unit in the schematic but 0 in the cell".to_string(),
        ];
        assert_eq!(
            held(&[
                ("X1", "good"),
                ("X2", "good"),
                ("X3", "plain"),
                ("X4", "matched")
            ]),
            Ok(()),
            "{pdk_name}: the records that are their drawings'"
        );
        assert_eq!(
            held(&[
                ("X1", "good"),
                ("X2", "swapped"),
                ("X3", "swapped"),
                ("X4", "swapped")
            ]),
            Err(swapped.clone()),
            "{pdk_name}: without a matched sibling"
        );
        assert_eq!(
            held(&[("X1", "matched"), ("X2", "swapped")]),
            Err(swapped),
            "{pdk_name}: beside a matched sibling"
        );
        assert_eq!(
            held(&[("X1", "matched"), ("X2", "turned")]),
            Err(vec![
                "turned: top plate at (0, 0)-(5, 10) um is C2's, as the cell records its turn, \
                 but C1's, as it records the plate"
                    .to_string(),
                "turned: C1 has 1 unit in the schematic but 0 in the cell".to_string(),
            ]),
            "{pdk_name}: a turn of another device than the record's"
        );
        // The record-less cell's plates, read by their nets where the whole
        // tree's units are read, are refused there alone.
        let (tree, package) = tree_of(&[("X1", "plain")]);
        match passive_units_of(&tree, &package, &pdk.layout) {
            Err(Failure::Units(error)) => assert!(
                error.problems[0].contains("is E1 or E2, which are on the same nets"),
                "{pdk_name}: {error:?}"
            ),
            other => panic!("{pdk_name}: {other:?}"),
        }
    }
}

/// Where the layout rules aren't read, a cell that records its plates is
/// refused as the routing over resistors refuses it, and a tree whose cells
/// record none reads nothing.
#[test]
fn unread_rules_refuse_only_a_recorded_cell() {
    use cell_rust_proto::ledare::{Cell as CellMessage, Geometry, Library, cell};
    use circuit_rust_proto::ledare::Netlist;
    let pdk = gf180();
    let read = |passives: Vec<cell_rust_proto::ledare::PassiveUnit>| {
        let library = Library {
            top: "top".to_string(),
            pdk: "gf180mcuD".to_string(),
            cells: vec![CellMessage {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: mim_plate(&pdk, 0, "a", "b"),
                    passives,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        };
        let module = Module {
            name: "top".to_string(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                devices: vec![mim_device(&pdk, "C1", "a", "b")],
                ..Default::default()
            }))),
            ..Default::default()
        };
        let tree = Tree::read(buffa::Message::encode_to_vec(&library)).expect("the cells read");
        let modules: HashMap<&str, &Module> = HashMap::from([("top", &module)]);
        recorded_units_of(&tree, &modules, None)
    };
    assert_eq!(read(Vec::new()), Ok(()));
    match read(vec![unit("C1", mim_top(0))]) {
        Err(Failure::Unread(words)) => assert!(words.starts_with("rules's bytes"), "{words}"),
        other => panic!("{other:?}"),
    }
}
