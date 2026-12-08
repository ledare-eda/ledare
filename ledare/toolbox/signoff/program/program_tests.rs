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
