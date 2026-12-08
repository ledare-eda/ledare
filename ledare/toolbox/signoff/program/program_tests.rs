// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The program's reading of what main.py read in Python, of the sign-off
//! tool's configuration: each hazard's answer as the report reads it
//! (`runs`), the unchecked hazards that it begins with, the fills that a
//! hazard has, and an estimate's record as `record_estimated` wrote it.

use estimated_figure_rust_proto::ledare::EstimatedFigure;
use pdk_rust_proto::ledare::Unchecked;
use signoff_rust_proto::ledare::{GuardRings, guard_rings};

use report_rust_proto::ledare::SignoffFinding;

use super::*;

fn filled(mut config: SignoffToolConfig, fills: Vec<EstimatedFigure>) -> Configured {
    config.fills = fills;
    Configured::read(&config.encode_to_vec()).expect("the configuration reads")
}

/// The report's unchecked hazards, each with its reason.
fn unchecked_of(report: &SignoffReport) -> Vec<(&str, &str)> {
    report
        .unchecked
        .iter()
        .map(|u| (u.hazard.as_str(), u.reason.as_str()))
        .collect()
}

/// A field of a message's bytes: `number`'s, of `payload`.
fn field(number: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    for mut value in [u64::from(number) << 3 | 2, payload.len() as u64] {
        while value >= 0x80 {
            out.push((value as u8) | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend_from_slice(payload);
    out
}

/// A configuration whose catalogue answers aging as unchecked, by its
/// bytes: a reason of UTF-8 bytes past ASCII read, the report's as given; one
/// of other bytes refused at the program's entry, as protobuf refused to set
/// it, before any cell is read.
#[test]
fn a_configuration_of_a_reason_past_utf8_is_refused() {
    // `SignoffToolConfig.unchecked` 16, its hazard 1 and its reason 2.
    let file = |reason: &[u8]| field(16, &[field(1, b"aging"), field(2, reason)].concat());
    let read = Configured::read(&file("caf\u{e9}".as_bytes())).expect("a UTF-8 reason reads");
    let w = begun("top", "gf180mcuD", &read);
    assert_eq!(unchecked_of(&w.found), [("aging", "caf\u{e9}")]);
    assert_eq!(
        (w.found.cell.as_str(), w.found.pdk.as_str()),
        ("top", "gf180mcuD")
    );
    assert_eq!(
        Configured::read(&file(b"\xff")).err(),
        Some(decode_error("ledare.SignoffToolConfig"))
    );
}

/// A hazard answered as unchecked and one by its rules: the first not run,
/// the second run; a hazard left out, and a name that is none of the
/// fourteen, neither. The report begins with the configuration's unchecked
/// hazards, in its order, whatever the fourteen answer: the catalogue's,
/// whose order and those outside the fourteen the configuration keeps.
#[test]
fn the_configuration_s_answers_are_read_of_its_bytes() {
    let mut config = SignoffToolConfig {
        guard_rings: buffa::MessageField::some(GuardRings {
            answer: Some(guard_rings::Answer::Unchecked(Box::new(Unchecked {
                reason: "a test's".to_string(),
                ..Default::default()
            }))),
            ..Default::default()
        }),
        ..Default::default()
    };
    config.u_shaped_diffusion.get_or_insert_default().answer =
        Some(signoff_rust_proto::ledare::u_shaped_diffusion::Answer::Limits(Box::default()));
    for (hazard, reason) in [("aging", "a PDK's"), ("guard_rings", "a test's")] {
        config.unchecked.push(
            signoff_tool_rust_proto::ledare::signoff_tool_config::Unchecked {
                hazard: hazard.to_string(),
                reason: reason.to_string(),
                ..Default::default()
            },
        );
    }
    let read = filled(config, Vec::new());
    assert!(!read.runs("guard_rings"));
    assert!(read.runs("u_shaped_diffusion"));
    assert!(!read.runs("tap_contacts"));
    assert!(!read.runs("aging"));
    let w = begun("top", "gf180mcuD", &read);
    assert_eq!(
        unchecked_of(&w.found),
        [("aging", "a PDK's"), ("guard_rings", "a test's")]
    );
}

/// What sets one hazard's answer of a configuration.
type Setting = Box<dyn Fn(&mut SignoffToolConfig)>;

/// Each of the fourteen hazards answered by its figures alone, run, and in
/// `HAZARDS`' order the configuration's fields' numbers, so that the
/// estimates are recorded in the order that it declares them, the
/// catalogue's (the tool's agreement test holds it to the catalogue's).
#[test]
fn each_hazard_runs_by_its_figures_in_the_configuration_s_order() {
    use pdk_rust_proto::ledare as descriptor;
    use signoff_rust_proto::ledare as catalogue;
    let mut config = SignoffToolConfig::default();
    let mut each: Vec<Setting> = Vec::new();
    each.push(Box::new(|c| {
        c.tap_distance.get_or_insert_default().answer =
            Some(descriptor::tap_distance::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.well_bias.get_or_insert_default().answer =
            Some(catalogue::well_bias::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.tap_contacts.get_or_insert_default().answer =
            Some(catalogue::tap_contacts::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.contact_coverage.get_or_insert_default().answer =
            Some(catalogue::contact_coverage::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.redundant_cuts.get_or_insert_default().answer =
            Some(catalogue::redundant_cuts::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.matched_cuts.get_or_insert_default().answer =
            Some(descriptor::matched_cuts::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.device_sizes.get_or_insert_default().answer =
            Some(catalogue::device_sizes::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.mos_capacitor_area.get_or_insert_default().answer =
            Some(catalogue::mos_capacitor_area::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.speed_critical_fanout.get_or_insert_default().answer = Some(
            catalogue::speed_critical_fanout::Answer::Limits(Box::default()),
        );
    }));
    each.push(Box::new(|c| {
        c.butted_taps.get_or_insert_default().answer =
            Some(catalogue::butted_taps::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.guard_rings.get_or_insert_default().answer =
            Some(catalogue::guard_rings::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.routing_over_resistors.get_or_insert_default().answer = Some(
            catalogue::routing_over_resistors::Answer::Limits(Box::default()),
        );
    }));
    each.push(Box::new(|c| {
        c.u_shaped_diffusion.get_or_insert_default().answer =
            Some(catalogue::u_shaped_diffusion::Answer::Limits(Box::default()));
    }));
    each.push(Box::new(|c| {
        c.source_tap_distance.get_or_insert_default().answer = Some(
            catalogue::source_tap_distance::Answer::Limits(Box::default()),
        );
    }));
    assert_eq!(each.len(), HAZARDS.len());
    for (at, set) in each.iter().enumerate() {
        let mut alone = SignoffToolConfig::default();
        set(&mut alone);
        // The field's tag, its number of a length's wire type.
        let bytes = alone.encode_to_vec();
        assert_eq!(u32::from(bytes[0]) >> 3, at as u32 + 1, "{}", HAZARDS[at]);
        let read = Configured { config: alone };
        let running: Vec<&str> = HAZARDS.into_iter().filter(|h| read.runs(h)).collect();
        assert_eq!(running, [HAZARDS[at]]);
        set(&mut config);
    }
    let read = Configured { config };
    assert!(HAZARDS.iter().all(|h| read.runs(h)));
}

/// Two fills of one hazard, of which it ran and held three items, and a
/// fill of a hazard that didn't run: the first two recorded with what it
/// held, in the catalogue's order, and its findings named by the last's
/// estimate.
#[test]
fn the_estimates_held_are_recorded() {
    let mut answers = SignoffToolConfig::default();
    answers.tap_contacts.get_or_insert_default().answer = Some(
        signoff_rust_proto::ledare::tap_contacts::Answer::Limits(Box::default()),
    );
    let fill = |hazard: &str, estimate: &str| EstimatedFigure {
        hazard: hazard.to_string(),
        estimate: estimate.to_string(),
        ..Default::default()
    };
    let read = filled(
        answers,
        vec![
            fill("tap_contacts", "first"),
            fill("tap_contacts", "second"),
            fill("guard_rings", "other"),
        ],
    );
    let mut w = begun("top", "gf180mcuD", &read);
    w.found.findings.push(SignoffFinding {
        hazard: "tap_contacts".to_string(),
        ..Default::default()
    });
    w.checked("tap_contacts");
    w.checked("guard_rings");
    w.held.insert("tap_contacts", 3);
    record_estimated(&mut w);
    let recorded: Vec<(&str, i64)> = w
        .found
        .estimated
        .iter()
        .map(|e| (e.estimate.as_str(), i64::from(e.held)))
        .collect();
    assert_eq!(recorded, [("first", 3), ("second", 3)]);
    assert_eq!(w.found.findings[0].estimate, "second");
}

/// A configuration whose bytes set a hazard's answer twice, as protobuf
/// merges a message that its bytes give twice: the last member set; an
/// unknown group among its fields read past.
#[test]
fn a_hazard_answered_twice_is_its_last_answer() {
    let unchecked = || {
        SignoffToolConfig {
            guard_rings: buffa::MessageField::some(GuardRings {
                answer: Some(guard_rings::Answer::Unchecked(Box::default())),
                ..Default::default()
            }),
            ..Default::default()
        }
        .encode_to_vec()
    };
    let mut limits = SignoffToolConfig::default();
    limits.guard_rings.get_or_insert_default().answer =
        Some(guard_rings::Answer::Limits(Box::default()));
    let runs = |bytes: Vec<u8>| -> bool {
        Configured::read(&bytes)
            .expect("the configuration reads")
            .runs("guard_rings")
    };
    // An unknown field's group, of the number 100, holding a varint.
    let group = [0xa3, 0x06, 0x08, 0x01, 0xa4, 0x06];
    assert!(runs([unchecked(), limits.encode_to_vec()].concat()));
    assert!(!runs(
        [limits.encode_to_vec(), group.to_vec(), unchecked()].concat()
    ));
    assert!(!runs(Vec::new()));
}

/// Each cell's dummies by its name, its module's, as main.py's `dummies`
/// read them of every cell of the library (the MOS capacitors' Python test's
/// `DummiesTest`, moved): a cell without any, or drawn elsewhere, has none.
#[test]
fn a_library_s_dummies_by_their_module() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{Mosfet, device};
    let dummy = Device {
        name: "dummy1".to_string(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: "a".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let geometry = |dummies: Vec<Device>| {
        Some(cell::Body::Geometry(Box::new(Geometry {
            dummies,
            ..Default::default()
        })))
    };
    let library = Library {
        top: "a".to_string(),
        cells: vec![
            Cell {
                name: "a".to_string(),
                body: geometry(vec![dummy.clone()]),
                ..Default::default()
            },
            Cell {
                name: "b".to_string(),
                body: geometry(Vec::new()),
                ..Default::default()
            },
            Cell {
                name: "c".to_string(),
                body: Some(cell::Body::ExternalGds(Box::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("the tree reads");
    let found = dummies(&tree);
    assert_eq!(found.len(), 1);
    assert_eq!(found["a"], [dummy]);
}

#[test]
fn a_placements_removed_fill_is_reported_by_its_path_and_none_that_gave_nothing_up() {
    // Three placements of the fill's record: X1, whose fill gave up 7
    // squares of m3 and 2 of m4; X2, whose fill is whole; and a member of an
    // array inside X3, which gave up 1 of m5. The report lists X1 and the
    // member, by their paths, each with its cell and counts.
    use fill_removed_rust_proto::ledare::fill::{ArrayMember, LayerCount, PlacedFill};
    let step = |name: &str, member: Option<(u32, u32)>| PathStep {
        name: name.into(),
        member: match member {
            Some((column, row)) => buffa::MessageField::some(ArrayMember {
                column,
                row,
                ..Default::default()
            }),
            None => buffa::MessageField::none(),
        },
        ..Default::default()
    };
    let count = |layer: &str, polygons: u64| LayerCount {
        layer: layer.into(),
        polygons,
        ..Default::default()
    };
    let removed = FillRemoved {
        placements: vec![
            PlacedFill {
                path: vec![step("X1", None)],
                cell: "unit".into(),
                fill_cell: "unit_pruned_0123456789ab_fill".into(),
                removed: vec![count("m3", 7), count("m4", 2)],
                ..Default::default()
            },
            PlacedFill {
                path: vec![step("X2", None)],
                cell: "unit".into(),
                fill_cell: "unit_fill".into(),
                ..Default::default()
            },
            PlacedFill {
                path: vec![step("X3", None), step("XA", Some((0, 2)))],
                cell: "leaf".into(),
                fill_cell: "leaf_pruned_ba9876543210_fill".into(),
                removed: vec![count("m5", 1)],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut report = SignoffReport::default();
    with_removed_fill(&mut report, &removed.encode_to_vec()).expect("it reads");
    // Each placement's path, cell and counts by layer.
    type Listed<'a> = (&'a str, &'a str, Vec<(&'a str, u64)>);
    let found: Vec<Listed<'_>> = report
        .removed_fill
        .iter()
        .map(|r| {
            (
                r.path.as_str(),
                r.cell.as_str(),
                r.layers
                    .iter()
                    .map(|l| (l.layer.as_str(), l.polygons))
                    .collect(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            ("X1", "unit", vec![("m3", 7), ("m4", 2)]),
            ("X3/XA[0,2]", "leaf", vec![("m5", 1)]),
        ]
    );
    let refused = with_removed_fill(&mut report, b"\xff").expect_err("refused");
    assert_eq!(refused.class, "google.protobuf.message.DecodeError");
}

#[test]
fn mirrored_fill_is_reported_only_when_across_middle_is_true() {
    use fill_mirrored_rust_proto::ledare::fill::{FillMirrored, MirroredLayer};
    let mut report = SignoffReport::default();
    let off = FillMirrored::default();
    with_mirrored_fill(&mut report, &off.encode_to_vec()).expect("reads empty");
    assert!(report.mirrored_fill.is_empty());

    // across_middle=true with 0 squares in both runs still records one entry.
    let zero = FillMirrored {
        across_middle: true,
        layers: Vec::new(),
        ..Default::default()
    };
    with_mirrored_fill(&mut report, &zero.encode_to_vec()).expect("reads zero");
    assert_eq!(report.mirrored_fill.len(), 1);
    assert!(report.mirrored_fill[0].layers.is_empty());

    // across_middle=true with layer counts keeps each layer in order.
    let mut counted = SignoffReport::default();
    let on = FillMirrored {
        across_middle: true,
        layers: vec![
            MirroredLayer {
                layer: "m4".into(),
                across_middle: 44,
                across_axis: 46,
                ..Default::default()
            },
            MirroredLayer {
                layer: "m5".into(),
                across_middle: 28,
                across_axis: 32,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    with_mirrored_fill(&mut counted, &on.encode_to_vec()).expect("reads counts");
    assert_eq!(counted.mirrored_fill.len(), 1);
    let layers: Vec<(&str, u64, u64)> = counted.mirrored_fill[0]
        .layers
        .iter()
        .map(|l| (l.layer.as_str(), l.across_middle, l.across_axis))
        .collect();
    assert_eq!(layers, [("m4", 44, 46), ("m5", 28, 32)]);
    assert!(counted.mirrored_fill[0].comparison_error.is_empty());

    // Comparison failure still carries actual top-cell counts beside the error.
    let mut degraded = SignoffReport::default();
    let failed_count = FillMirrored {
        across_middle: true,
        layers: vec![MirroredLayer {
            layer: "m4".into(),
            across_middle: 44,
            across_axis: 0,
            ..Default::default()
        }],
        comparison_error: "generator exited 1".into(),
        ..Default::default()
    };
    with_mirrored_fill(&mut degraded, &failed_count.encode_to_vec()).expect("reads degraded");
    assert_eq!(degraded.mirrored_fill.len(), 1);
    assert_eq!(degraded.mirrored_fill[0].layers.len(), 1);
    assert_eq!(degraded.mirrored_fill[0].layers[0].across_middle, 44);
    assert_eq!(
        degraded.mirrored_fill[0].comparison_error,
        "generator exited 1"
    );

    let refused = with_mirrored_fill(&mut counted, b"\xff").expect_err("refused");
    assert_eq!(refused.class, "google.protobuf.message.DecodeError");
}

#[test]
fn mirrored_fill_of_strips_carries_the_frames_that_it_names() {
    use fill_mirrored_rust_proto::ledare::fill::{FillMirrored, MirroredLayer};
    let mut report = SignoffReport::default();
    let strips = FillMirrored {
        across_middle: true,
        layers: vec![MirroredLayer {
            layer: "m4".into(),
            across_middle: 40,
            across_axis: 46,
            ..Default::default()
        }],
        frames: vec!["input".into(), "output".into()],
        ..Default::default()
    };
    with_mirrored_fill(&mut report, &strips.encode_to_vec()).expect("reads strips");
    let [mirrored] = &report.mirrored_fill[..] else {
        panic!("one entry");
    };
    assert_eq!(mirrored.frames, ["input", "output"]);
    assert_eq!(
        (
            mirrored.layers[0].across_middle,
            mirrored.layers[0].across_axis
        ),
        (40, 46)
    );
    // A layout of one frame names none, as before.
    let mut one = SignoffReport::default();
    let flagged = FillMirrored {
        across_middle: true,
        ..Default::default()
    };
    with_mirrored_fill(&mut one, &flagged.encode_to_vec()).expect("reads one frame's");
    assert!(one.mirrored_fill[0].frames.is_empty());
}

/// Direct tested-child resolution maps each level-1 instance to its exact
/// declared field and target (never substituting another field with identical
/// generator, parameters, and cell bytes), ignores children placed inside a
/// parent-owned subcell (`UNIT/X3`), verifies cell fingerprints, and attaches
/// `(field, child)` onto findings, stated single cuts, and stated matched cuts.
#[test]
fn tested_children_resolves_exact_field_without_borrowing_and_ignores_nested_subcell() {
    use cell_rust_proto::ledare::{
        Cell as CellMessage, Geometry, Library, Placement, Rect as RectMessage, Shape, cell,
    };
    use declarations_rust_proto::ledare::procedural::{
        Declarations, Instance as DeclInstance, Part as DeclPart, part as decl_part,
    };
    use report_rust_proto::ledare::{
        FindingPart, StatedCutPart, StatedMatchedCuts, StatedSingleCuts,
    };

    let make_shape = |layer: &str, x1: i64| Shape {
        layer: layer.to_owned(),
        net: "a".to_owned(),
        rect: buffa::MessageField::some(RectMessage {
            x0: 0,
            y0: 0,
            x1,
            y1: 500,
            ..Default::default()
        }),
        ..Default::default()
    };
    let child_cell = CellMessage {
        name: "leaf_cell".to_owned(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![make_shape("m1", 500)],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let unit_cell = CellMessage {
        name: "unit_subcell".to_owned(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![Placement {
                name: "X3".to_owned(),
                cell: "leaf_cell".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = CellMessage {
        name: "top".to_owned(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            placements: vec![
                Placement {
                    name: "X2".to_owned(),
                    cell: "leaf_cell".to_owned(),
                    x: 2000,
                    ..Default::default()
                },
                Placement {
                    name: "X1".to_owned(),
                    cell: "leaf_cell".to_owned(),
                    ..Default::default()
                },
                Placement {
                    name: "UNIT".to_owned(),
                    cell: "unit_subcell".to_owned(),
                    x: 4000,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let parent_bytes = Library {
        top: "top".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![top_cell, child_cell.clone(), unit_cell],
        ..Default::default()
    }
    .encode_to_vec();
    let parent_tree = Tree::read(parent_bytes).expect("parent tree reads");

    let tested_child_bytes = Library {
        top: "leaf_cell".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![child_cell],
        ..Default::default()
    }
    .encode_to_vec();
    let altered_child_bytes = Library {
        top: "leaf_cell".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![CellMessage {
            name: "leaf_cell".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape("m1", 600)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let wrong_pdk_bytes = Library {
        top: "leaf_cell".to_owned(),
        pdk: "sky130A".to_owned(),
        cells: vec![CellMessage {
            name: "leaf_cell".to_owned(),
            body: Some(cell::Body::Geometry(Box::default())),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();

    // Two declared fields with identical child cell bytes: `X1 -> first`, `X2 -> second`.
    // `UNIT` is a parent-owned subcell, NOT declared as a child field.
    let decl_bytes = Declarations {
        parts: vec![
            DeclPart {
                name: "X1".to_owned(),
                part: Some(decl_part::Part::Instance(Box::new(DeclInstance {
                    child: "first".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            DeclPart {
                name: "X2".to_owned(),
                part: Some(decl_part::Part::Instance(Box::new(DeclInstance {
                    child: "second".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
    .encode_to_vec();

    let make_package = |x1_mod: &str, x2_mod: Option<&str>| -> Package {
        use circuit_rust_proto::ledare::{Instance, Module, Netlist, module};
        let mut instances = vec![Instance {
            name: "X1".to_owned(),
            module: x1_mod.to_owned(),
            ..Default::default()
        }];
        if let Some(m2) = x2_mod {
            instances.push(Instance {
                name: "X2".to_owned(),
                module: m2.to_owned(),
                ..Default::default()
            });
        }
        Package {
            top: "top".to_owned(),
            modules: vec![Module {
                name: "top".to_owned(),
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    instances,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
    };
    let matching_pkg = make_package("leaf_cell", Some("leaf_cell"));

    // Case 1: Both fields verified -> exact per-field targets sorted by instance, UNIT ignored.
    let both = ChildInputs {
        declarations: Some(decl_bytes.clone()),
        tested: vec![
            TestedChildInput {
                field: "first".to_owned(),
                target: "//pkg:block".to_owned(),
                cells: tested_child_bytes.clone(),
            },
            TestedChildInput {
                field: "second".to_owned(),
                target: "//pkg:variant".to_owned(),
                cells: tested_child_bytes.clone(),
            },
        ],
    };
    let resolved =
        resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &both).expect("resolves");
    let summary: Vec<(&str, &str, &str)> = resolved
        .iter()
        .map(|t| (t.instance.as_str(), t.field.as_str(), t.target.as_str()))
        .collect();
    assert_eq!(
        summary,
        [
            ("X1", "first", "//pkg:block"),
            ("X2", "second", "//pkg:variant"),
        ]
    );

    // Attach onto findings, stated single cuts, and stated matched cuts.
    let mut report = SignoffReport {
        findings: vec![SignoffFinding {
            parts: vec![
                FindingPart {
                    instance: "X1".to_owned(),
                    ..Default::default()
                },
                FindingPart {
                    instance: "X2".to_owned(),
                    ..Default::default()
                },
                FindingPart {
                    instance: "UNIT".to_owned(),
                    ..Default::default()
                },
                FindingPart::default(),
            ],
            ..Default::default()
        }],
        stated: vec![StatedSingleCuts {
            parts: vec![
                StatedCutPart {
                    instance: "X1".to_owned(),
                    ..Default::default()
                },
                StatedCutPart {
                    instance: "X2".to_owned(),
                    ..Default::default()
                },
                StatedCutPart {
                    instance: "UNIT".to_owned(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        stated_matched_cuts: vec![
            StatedMatchedCuts {
                instance: "X2".to_owned(),
                ..Default::default()
            },
            StatedMatchedCuts {
                instance: "UNIT".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    attach_tested_children(&mut report, resolved);
    assert_eq!(report.tested_children.len(), 2);
    let f_fields: Vec<(&str, &str, &str)> = report.findings[0]
        .parts
        .iter()
        .map(|p| (p.instance.as_str(), p.field.as_str(), p.child.as_str()))
        .collect();
    assert_eq!(
        f_fields,
        [
            ("X1", "first", "//pkg:block"),
            ("X2", "second", "//pkg:variant"),
            ("UNIT", "", ""),
            ("", "", ""),
        ]
    );
    let s_fields: Vec<(&str, &str, &str)> = report.stated[0]
        .parts
        .iter()
        .map(|p| (p.instance.as_str(), p.field.as_str(), p.child.as_str()))
        .collect();
    assert_eq!(
        s_fields,
        [
            ("X1", "first", "//pkg:block"),
            ("X2", "second", "//pkg:variant"),
            ("UNIT", "", ""),
        ]
    );
    assert_eq!(
        (
            report.stated_matched_cuts[0].field.as_str(),
            report.stated_matched_cuts[0].child.as_str(),
            report.stated_matched_cuts[1].field.as_str(),
            report.stated_matched_cuts[1].child.as_str(),
        ),
        ("second", "//pkg:variant", "", "")
    );

    // Case 2: `second` omits `--tested` -> X2 NEVER borrows `first`'s identical cell!
    let missing_second = ChildInputs {
        declarations: Some(decl_bytes.clone()),
        tested: vec![TestedChildInput {
            field: "first".to_owned(),
            target: "//pkg:block".to_owned(),
            cells: tested_child_bytes.clone(),
        }],
    };
    let resolved_missing =
        resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &missing_second)
            .expect("resolves");
    assert_eq!(resolved_missing.len(), 1);
    assert_eq!(
        (
            resolved_missing[0].instance.as_str(),
            resolved_missing[0].field.as_str(),
            resolved_missing[0].target.as_str()
        ),
        ("X1", "first", "//pkg:block")
    );

    // Case 3: `second`'s `--tested` cell differs (fingerprint mismatch) -> X2 unverified!
    let mismatched_second = ChildInputs {
        declarations: Some(decl_bytes.clone()),
        tested: vec![
            TestedChildInput {
                field: "first".to_owned(),
                target: "//pkg:block".to_owned(),
                cells: tested_child_bytes.clone(),
            },
            TestedChildInput {
                field: "second".to_owned(),
                target: "//pkg:variant".to_owned(),
                cells: altered_child_bytes,
            },
        ],
    };
    let resolved_mismatch =
        resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &mismatched_second)
            .expect("resolves");
    assert_eq!(resolved_mismatch.len(), 1);
    assert_eq!(resolved_mismatch[0].instance, "X1");

    // Case 4: Equal layout geometry and fingerprint, but circuit instance X2
    // instantiates a different module (or is missing from circuit) -> X2 is NOT certified!
    let wrong_module_pkg = make_package("leaf_cell", Some("other_module"));
    let resolved_wrong_mod =
        resolve_tested_children(&parent_tree, &wrong_module_pkg, "gf180mcuD", &both)
            .expect("resolves");
    assert_eq!(resolved_wrong_mod.len(), 1);
    assert_eq!(resolved_wrong_mod[0].instance, "X1");

    let missing_circuit_inst_pkg = make_package("leaf_cell", None);
    let resolved_missing_inst =
        resolve_tested_children(&parent_tree, &missing_circuit_inst_pkg, "gf180mcuD", &both)
            .expect("resolves");
    assert_eq!(resolved_missing_inst.len(), 1);
    assert_eq!(resolved_missing_inst[0].instance, "X1");

    // Case 5: Identical cell geometry/fingerprint under a DIFFERENT top cell name -> NOT certified!
    let renamed_tested_bytes = Library {
        top: "renamed_leaf".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![CellMessage {
            name: "renamed_leaf".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![make_shape("m1", 500)],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
    .encode_to_vec();
    let renamed_inputs = ChildInputs {
        declarations: Some(decl_bytes.clone()),
        tested: vec![TestedChildInput {
            field: "first".to_owned(),
            target: "//pkg:block".to_owned(),
            cells: renamed_tested_bytes,
        }],
    };
    assert!(
        resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &renamed_inputs)
            .expect("resolves")
            .is_empty()
    );

    // Case 6: Wrong PDK on `--tested` is refused.
    let bad_pdk = ChildInputs {
        declarations: Some(decl_bytes.clone()),
        tested: vec![TestedChildInput {
            field: "first".to_owned(),
            target: "//pkg:block".to_owned(),
            cells: wrong_pdk_bytes,
        }],
    };
    let err = resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &bad_pdk)
        .expect_err("wrong PDK refused");
    assert_eq!(err.class, "ValueError");
    assert!(err.words.contains("sky130A"), "{}", err.words);

    // Case 7: Duplicate `--tested` entries for the same field are refused (both with
    // and without `--declarations`) rather than silently overwriting the earlier entry.
    for decl in [Some(decl_bytes), None] {
        let dup_tested = ChildInputs {
            declarations: decl,
            tested: vec![
                TestedChildInput {
                    field: "first".to_owned(),
                    target: "//pkg:block".to_owned(),
                    cells: tested_child_bytes.clone(),
                },
                TestedChildInput {
                    field: "first".to_owned(),
                    target: "//pkg:other".to_owned(),
                    cells: tested_child_bytes.clone(),
                },
            ],
        };
        let err = resolve_tested_children(&parent_tree, &matching_pkg, "gf180mcuD", &dup_tested)
            .expect_err("duplicate --tested field refused");
        assert_eq!(err.class, "ValueError");
        assert!(
            err.words.contains("first") && err.words.contains("twice"),
            "{}",
            err.words
        );
    }
}

/// Circuit-only mode (`measure_circuit`, no layout and no `--tested`) records
/// direct `instance` on circuit finding parts and leaves `tested_children`,
/// `field`, and `child` empty.
#[test]
fn circuit_mode_keeps_instance_and_leaves_tested_child_fields_empty() {
    use circuit_rust_proto::ledare::{
        Connection, Device, Instance, Intent, Module, Mosfet, Netlist, Package, Polarity, Port,
        SpeedCritical, device, intent, module, port,
    };
    use signoff_rust_proto::ledare::{
        FanoutLimit, MosCapacitorArea, MosCapacitorAreaLimit, SpeedCriticalFanout, WellBias,
        mos_capacitor_area, speed_critical_fanout, well_bias,
    };

    let child_mod = Module {
        name: "child".to_owned(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![
                // PMOS with body tied to internal `mid` (well_bias) AND MOS cap (d == s != g)
                // AND gate on speed-critical net `c` (fanout 2 > limit 1).
                Device {
                    name: "M1".to_owned(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "a".to_owned(),
                        g: "c".to_owned(),
                        s: "a".to_owned(),
                        b: "mid".to_owned(),
                        polarity: Polarity::PMOS.into(),
                        finger_width_nm: 20_000,
                        length_nm: 10_000,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Device {
                    name: "M2".to_owned(),
                    kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                        d: "a".to_owned(),
                        g: "c".to_owned(),
                        s: "b".to_owned(),
                        b: "vdd".to_owned(),
                        polarity: Polarity::PMOS.into(),
                        finger_width_nm: 1000,
                        length_nm: 200,
                        fingers: 1,
                        multiplier: 1,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            intents: vec![Intent {
                kind: Some(intent::Kind::SpeedCritical(Box::new(SpeedCritical {
                    net: "c".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_mod = Module {
        name: "top".to_owned(),
        ports: vec![Port {
            name: "vdd".to_owned(),
            role: port::Role::SUPPLY.into(),
            ..Default::default()
        }],
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: vec![Instance {
                name: "X1".to_owned(),
                module: "child".to_owned(),
                connections: vec![Connection {
                    port: "vdd".to_owned(),
                    net: "vdd".to_owned(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let pkg_bytes = Package {
        top: "top".to_owned(),
        modules: vec![top_mod, child_mod],
        ..Default::default()
    }
    .encode_to_vec();
    let pdk_bytes = Pdk {
        name: "gf180mcuD".to_owned(),
        ..Default::default()
    }
    .encode_to_vec();
    let config_bytes = SignoffToolConfig {
        well_bias: buffa::MessageField::some(WellBias {
            answer: Some(well_bias::Answer::Limits(Box::default())),
            source: "wb".to_owned(),
            ..Default::default()
        }),
        mos_capacitor_area: buffa::MessageField::some(MosCapacitorArea {
            answer: Some(mos_capacitor_area::Answer::Limits(Box::new({
                let mut lim = MosCapacitorAreaLimit::default();
                let q = lim.at_most.get_or_insert_default();
                q.value = Some(100.0);
                q.unit = Some("um^2".to_owned());
                lim
            }))),
            source: "mc".to_owned(),
            ..Default::default()
        }),
        speed_critical_fanout: buffa::MessageField::some(SpeedCriticalFanout {
            answer: Some(speed_critical_fanout::Answer::Limits(Box::new(
                FanoutLimit {
                    at_most: 1,
                    ..Default::default()
                },
            ))),
            source: "scf".to_owned(),
            ..Default::default()
        }),
        ..Default::default()
    }
    .encode_to_vec();

    let report = measure_circuit(&Files {
        cells: &|| unreachable!("circuit mode reads no cells"),
        circuit: &|| Ok(pkg_bytes.clone()),
        descriptor: &|| Ok(pdk_bytes.clone()),
        config: &|| Ok(config_bytes.clone()),
        bins: &|_| unreachable!("device_sizes doesn't run"),
    })
    .expect("circuit report measures");

    assert!(report.tested_children.is_empty());
    let hazards: Vec<&str> = report.findings.iter().map(|f| f.hazard.as_str()).collect();
    assert_eq!(
        hazards,
        ["well_bias", "mos_capacitor_area", "speed_critical_fanout"]
    );
    for f in &report.findings {
        assert_eq!(f.parts.len(), 1, "hazard={}", f.hazard);
        assert_eq!(f.parts[0].instance, "X1", "hazard={}", f.hazard);
        assert_eq!(f.parts[0].field, "", "hazard={}", f.hazard);
        assert_eq!(f.parts[0].child, "", "hazard={}", f.hazard);
    }
}
