// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The Rust held to what extraction.py and floating.py gave of each input
//! that their tests and the parities' fixtures fed them, recorded from the
//! live Python before step 11d-2b deleted it (testdata/python_cases.txtpb,
//! whose header says where and how): every figure to its bits (apart from
//! macOS's two-ULP allowance for the diffusion squares' platform exp), every
//! netlist to its text, every flat copy to its bytes' SHA-256, and what Python
//! raised to its class and its words. Each test lists every case that differs,
//! by the Python test that fed it.

use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

use buffa::Message;
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use magic_netlist::Spice;
use pdk_rust_proto::ledare::Pdk;
use python_cases_rust_proto::ledare::toolbox::extraction::{
    Netlist, PythonCases, Raised as Recorded,
};
use sha2::{Digest, Sha256};

use crate::diffusions::{self, Failure, Shapes};
use crate::flat::{self, FillLayers};
use crate::{floating, named, readers};

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the file's rlocation path");
    let file =
        (runfiles.rlocation(&path)).unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

fn cases() -> PythonCases {
    PythonCases::decode_from_slice(&runfile("PYTHON_CASES")).expect("the recorded cases")
}

/// The strips' calls, in their own file of the recording.
fn strips_cases() -> PythonCases {
    PythonCases::decode_from_slice(&runfile("PYTHON_STRIPS")).expect("the recorded strips")
}

fn descriptor(name: &str) -> Pdk {
    Pdk::decode_from_slice(&runfile(&name.to_uppercase())).expect("the descriptor decodes")
}

/// The cards' facts of the PDK `name`.
fn simulation(name: &str) -> CardFormat {
    let variable = format!("{}_SPICE_CARD_FORMAT", name.to_uppercase());
    CardFormat::decode_from_slice(&runfile(&variable)).expect("the cards' facts decode")
}

/// `netlist` parsed as the extraction parsed it.
fn parsed(netlist: &Netlist) -> Spice {
    let pdk =
        (!netlist.pdk.is_empty()).then(|| (descriptor(&netlist.pdk), simulation(&netlist.pdk)));
    let vocabulary =
        magic_netlist::vocabulary(pdk.as_ref().map(|(d, s)| (d, &s.mosfet_parameters[..])))
            .expect("the vocabulary");
    magic_netlist::parse(
        &netlist.module,
        &netlist.text,
        &vocabulary,
        netlist.generated,
    )
    .expect("the netlist parses")
}

/// A class's name as Python's traceback ends it, its module's left out.
fn class(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Why what the Rust raised, `class` and `words`, isn't `recorded`.
fn raised_problem(recorded: &Recorded, raised: (&str, &str)) -> Option<String> {
    let expected = (recorded.class_name.as_str(), recorded.words.as_str());
    (expected != (class(raised.0), raised.1)).then(|| {
        format!(
            "Python raised {}: {:?}, the Rust {}: {:?}",
            expected.0, expected.1, raised.0, raised.1
        )
    })
}

/// Whether Python raised of the case.
fn did_raise(recorded: &Recorded) -> bool {
    !recorded.class_name.is_empty()
}

/// The problems found, each under the test that fed its case, or none.
#[derive(Default)]
struct Problems(String);

impl Problems {
    fn add(&mut self, test: &str, problem: Option<String>) {
        if let Some(problem) = problem {
            let _ = writeln!(self.0, "{test}: {problem}");
        }
    }

    fn assert_none(&self, kind: &str) {
        assert!(
            self.0.is_empty(),
            "{kind} not as Python gave them:\n{}",
            self.0
        );
    }
}

/// The layer names that `_diffusions` reads its shapes by.
fn layer_name(name: &str) -> &'static str {
    match name {
        "diff" => "diff",
        "tap" => "tap",
        "poly" => "poly",
        "contact" => "contact",
        other => panic!("a layer {other} that the diffusions don't read"),
    }
}

/// A coordinate of `_shapes`, in nm, as the GDS's integer that the Rust
/// reads.
fn whole(v: f64) -> i64 {
    let rounded = v.round();
    assert!((v - rounded).abs() < 1e-6, "{v} is no whole nm");
    rounded as i64
}

/// macOS's exp rounds differently from the recording, changing a weighted feed
/// from 780.0 to 780.0000000000001 in the cuts-past-the-channel fixture, leaving
/// its nrs two ULPs above the recording. Allow only that rounding scale for
/// positive, finite diffusion squares on macOS; all other hosts stay exact.
fn same_squares(actual: f64, expected: f64) -> bool {
    actual.to_bits() == expected.to_bits()
        || (cfg!(target_os = "macos")
            && actual.is_finite()
            && expected.is_finite()
            && actual > 0.0
            && expected > 0.0
            && actual.to_bits().abs_diff(expected.to_bits()) <= 2)
}

#[test]
fn the_squares_allowance_is_bounded_and_platform_specific() {
    let bits = 1.0_f64.to_bits();
    assert!(same_squares(1.0, 1.0));
    assert_eq!(
        same_squares(f64::from_bits(bits + 2), 1.0),
        cfg!(target_os = "macos")
    );
    assert!(!same_squares(f64::from_bits(bits + 3), 1.0));
    assert!(!same_squares(f64::from_bits(1), 0.0));
    assert!(!same_squares(-0.0, 0.0));
    assert!(!same_squares(f64::INFINITY, f64::MAX));
    assert!(!same_squares(f64::NAN, 1.0));
}

#[test]
fn the_diffusions_are_pythons() {
    let mut problems = Problems::default();
    let found = cases();
    assert!(found.diffusions.len() > 100, "{}", found.diffusions.len());
    for case in &found.diffusions {
        let mut shapes: Shapes = HashMap::new();
        for layer in &case.layers {
            let polygons = (layer.polygons.iter())
                .map(|p| {
                    (p.x.iter().zip(&p.y))
                        .map(|(&x, &y)| (whole(x), whole(y)))
                        .collect()
                })
                .collect();
            shapes.insert(layer_name(&layer.name), polygons);
        }
        let points: Vec<(String, i64, i64)> = (case.transistors.iter())
            .map(|t| (t.name.clone(), t.x, t.y))
            .collect();
        let problem = match (
            diffusions::diffusions(&shapes, &points),
            did_raise(&case.raised),
        ) {
            (Ok(figured), false) => {
                let same = figured.len() == case.figures.len()
                    && figured.iter().zip(&case.figures).all(|((name, d), f)| {
                        name == &f.name
                            && same_squares(d.nrd, f.nrd)
                            && same_squares(d.nrs, f.nrs)
                            && d.sa_nm == f.sa_nm
                            && d.sb_nm == f.sb_nm
                            && d.estimated == f.estimated
                            && d.beyond.to_bits() == f.beyond.to_bits()
                    });
                let given: Vec<String> = (figured.iter())
                    .map(|(name, d)| {
                        format!(
                            "{name} {:x} {:x} {} {} {} {:x}",
                            d.nrd.to_bits(),
                            d.nrs.to_bits(),
                            d.sa_nm,
                            d.sb_nm,
                            d.estimated,
                            d.beyond.to_bits()
                        )
                    })
                    .collect();
                let expected: Vec<String> = (case.figures.iter())
                    .map(|f| {
                        format!(
                            "{} {:x} {:x} {} {} {} {:x}",
                            f.name,
                            f.nrd.to_bits(),
                            f.nrs.to_bits(),
                            f.sa_nm,
                            f.sb_nm,
                            f.estimated,
                            f.beyond.to_bits()
                        )
                    })
                    .collect();
                (!same).then(|| format!("figures {given:?}, Python's {expected:?}"))
            }
            (Err(Failure::Tool(words)), true) => {
                raised_problem(&case.raised, ("ToolError", &words))
            }
            (Err(Failure::Raised(c, words)), true) => raised_problem(&case.raised, (&c, &words)),
            (Ok(_), true) => Some(format!(
                "figured where Python raised {:?}",
                case.raised.words
            )),
            (Err(failure), false) => Some(format!("{failure:?} where Python figured")),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("diffusions");
}

#[test]
fn the_strips_are_pythons() {
    let mut problems = Problems::default();
    let recorded = strips_cases();
    assert!(
        recorded.strips.len() > 3192,
        "every call of the strips' tests"
    );
    for case in &recorded.strips {
        let cuts: Vec<(f64, i64, i64)> = (case.cuts.iter())
            .map(|c| (c.distance, c.start, c.end))
            .collect();
        let problem = match (
            diffusions::strips_of(&cuts, case.b0, case.b1, case.depth),
            did_raise(&case.raised),
        ) {
            (Ok(squares), false) => (squares.to_bits() != case.squares.to_bits())
                .then(|| format!("squares {squares:?}, Python's {:?}", case.squares)),
            (Err(Failure::Raised(c, words)), true) => raised_problem(&case.raised, (&c, &words)),
            (given, _) => Some(format!("{given:?} where Python gave {:?}", case.raised)),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("strips");
}

/// The recorded `floating.py` cases where a zero-valued `Cf` card was written
/// alongside nonzero `Cf` cards that already cover both nodes: the Rust now
/// omits such redundant zero cards (decisions/signoff.md, "A block's fill is
/// extracted as floating metal, ...").
const OMITTED_ZERO_ELIMINATIONS: &[(&str, &str, &str, i64)] = &[
    (
        "test_a_long_chain_reduces_and_reads_again",
        ".subckt t a b vss\nCf0 a b 0\nCf1 a vss 0.990195136f\nCf2 b vss 0.990195136f\n.ends\n",
        ".subckt t a b vss\nCf0 a vss 0.990195136f\nCf1 b vss 0.990195136f\n.ends\n",
        2,
    ),
    (
        "test_the_least_is_kept",
        ".subckt t a b vss\nCf0 a b 0\nCf1 a vss 0.000998668442f\nCf2 b vss 0.000998668442f\n.ends\n",
        ".subckt t a b vss\nCf0 a vss 0.000998668442f\nCf1 b vss 0.000998668442f\n.ends\n",
        2,
    ),
];

#[test]
fn the_floating_nodes_are_taken_out_as_python_took_them() {
    let mut problems = Problems::default();
    let mut omitted_zero = 0usize;
    for case in &cases().eliminations {
        let kept: HashSet<String> = case.kept.iter().cloned().collect();
        let problem = match (
            floating::eliminate(&parsed(&case.netlist), &kept),
            did_raise(&case.raised),
        ) {
            (Ok((spice, taken)), false) => {
                let given = (spice.text(), taken.nodes as i64, taken.pairs as i64);
                let expected = if let Some(&(_, _, eliminated, pairs)) =
                    (OMITTED_ZERO_ELIMINATIONS.iter()).find(|&&(test, python, _, _)| {
                        case.origin.test.ends_with(test) && case.eliminated == python
                    }) {
                    omitted_zero += 1;
                    (eliminated.to_string(), case.nodes, pairs)
                } else {
                    (case.eliminated.clone(), case.nodes, case.pairs)
                };
                if given != expected {
                    Some(format!("{given:?}, Python's {expected:?}"))
                } else if case.unchanged && spice != parsed(&case.netlist) {
                    // Python gave the netlist back as it was, each card on
                    // its line: so must the Rust, structure for structure.
                    Some(format!("{spice:?}, not the netlist given"))
                } else {
                    None
                }
            }
            (Err(raised), true) => raised_problem(&case.raised, (&raised.class, &raised.words)),
            (given, _) => Some(format!("{given:?} where Python gave {:?}", case.raised)),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("eliminations");
    assert_eq!(omitted_zero, OMITTED_ZERO_ELIMINATIONS.len());
}

#[test]
fn the_nets_are_named_as_python_named_them() {
    let mut problems = Problems::default();
    let found = cases();
    for case in &found.named_nets {
        let problem = match (
            named::named_nets(&parsed(&case.netlist), &case.ext, &case.named_ext),
            did_raise(&case.raised),
        ) {
            (Ok(spice), false) => (spice.text() != case.named)
                .then(|| format!("{:?}, Python's {:?}", spice.text(), case.named)),
            (Err(raised), true) => raised_problem(&case.raised, (&raised.class, &raised.words)),
            (given, _) => Some(format!("{given:?} where Python gave {:?}", case.raised)),
        };
        problems.add(&case.origin.test, problem);
    }
    for case in &found.points {
        let given = readers::points(
            &parsed(&case.netlist),
            &case.res_ext,
            case.um_per_unit,
            &simulation("GF180MCUD"),
        );
        let expected: Vec<(String, i64, i64)> = (case.points.iter())
            .map(|p| (p.name.clone(), p.x, p.y))
            .collect();
        let problem = match given {
            Ok(points) => {
                (points != expected).then(|| format!("{points:?}, Python's {expected:?}"))
            }
            Err(raised) => Some(format!("{raised:?} where Python gave {expected:?}")),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("named nets and points");
}

#[test]
fn the_plates_are_pythons() {
    let mut problems = Problems::default();
    let found = cases();
    for case in &found.plate_points {
        let pdk = descriptor(&case.pdk);
        let given = readers::plate_points(
            &parsed(&case.netlist),
            &case.ext,
            &case.res_ext,
            case.um_per_unit,
            &pdk,
            &simulation(&case.pdk),
        );
        let expected: HashMap<String, (i64, i64)> = (case.plates.iter())
            .map(|p| (p.name.clone(), (p.x, p.y)))
            .collect();
        let problem = match given {
            Ok(plates) => {
                (plates != expected).then(|| format!("{plates:?}, Python's {expected:?}"))
            }
            Err(raised) => Some(format!("{raised:?} where Python gave {expected:?}")),
        };
        problems.add(&case.origin.test, problem);
    }
    for case in &found.check_plates {
        let pdk = descriptor(&case.pdk);
        let plates: HashMap<String, (i64, i64)> = (case.plates.iter())
            .map(|p| (p.name.clone(), (p.x, p.y)))
            .collect();
        let turned: Vec<(i64, i64, i64, i64)> = (case.turned.iter())
            .map(|b| (b.x0, b.y0, b.x1, b.y1))
            .collect();
        let given = readers::check_plates(&parsed(&case.netlist), &plates, &turned, &pdk);
        let problem = match (given, did_raise(&case.raised)) {
            (Ok(None), false) => None,
            (Ok(Some(words)), true) => raised_problem(&case.raised, ("ToolError", &words)),
            (Err(raised), true) => raised_problem(&case.raised, (&raised.class, &raised.words)),
            (given, _) => Some(format!("{given:?} where Python gave {:?}", case.raised)),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("plates");
}

/// The tests of the flat parity's fixtures where the Rust refuses what
/// gdstk read and no layout that Ledare writes holds (flat.rs's module
/// documentation), by their class, and each refusal's words, by its test.
const REFUSED: &str = ".RefusedTest.";
const REFUSALS: &[(&str, &str)] = &[
    (
        "test_a_magnification_that_isnt_a_normalized_real",
        "top's label n has a MAG of the bytes [00, 00, 00, 00, 00, 00, 00, 01], which isn't a \
         normalized real",
    ),
    (
        "test_a_path",
        "top holds a path, which the extraction doesn't flatten",
    ),
    (
        "test_a_polygon_that_gdstk_cuts",
        "top holds a polygon on 1/0 of 250 vertices, more than the 199 that gdstk writes as \
         one, which the extraction doesn't cut",
    ),
    (
        "test_a_property_padded_with_two_nuls",
        "a property's value at byte 168 is padded with more than one NUL, which gdstk kept and \
         the extraction doesn't",
    ),
    (
        "test_an_absolute_angle",
        "top's placement of a has an absolute magnification or angle, which gdstk didn't read",
    ),
];

/// flat_parity_test's `_drift`, of the records that gdstk wrote of it: a
/// way down of 4,550 placements, the innermost first, 1,075 of 2,000,000
/// µm along x, 2,400 of 0.023 µm and 1,075 of -2,000,000 µm, of the leaf
/// that the parity's other fixtures place, as `fixture` has it.
fn drift(fixture: &[u8]) -> Vec<u8> {
    let given = gds::read(fixture).expect("a recorded fixture");
    let leaf = (given.structures.iter())
        .find(|s| s.name == "leaf")
        .expect("the fixture's leaf")
        .clone();
    let pitches = std::iter::repeat_n(2_000_000_000, 1075)
        .chain(std::iter::repeat_n(23, 2400))
        .chain(std::iter::repeat_n(-2_000_000_000, 1075));
    let mut structures = vec![leaf];
    for (index, pitch) in pitches.enumerate() {
        let placed = structures.last().expect("the cell below").name.clone();
        structures.push(gds::Structure {
            name: format!("c{index}"),
            dates: given.structures[0].dates,
            class: None,
            elements: vec![gds::Element {
                kind: gds::ElementKind::Reference(gds::Reference {
                    structure: placed,
                    transform: None,
                    origin: gds::Point { x: pitch, y: 0 },
                    array: None,
                }),
                flags: None,
                plex: None,
                properties: Vec::new(),
            }],
        });
    }
    let library = gds::Library {
        name: "drift".to_string(),
        structures,
        ..given
    };
    library.write().expect("the drift writes")
}

#[test]
fn the_flat_copies_are_pythons_bytes() {
    let mut problems = Problems::default();
    let found = cases();
    let mut refused = 0;
    // The fixture whose leaf `_drift` places, as gdstk wrote it.
    let leafed = (found.flats.iter())
        .find(|c| {
            c.origin
                .test
                .ends_with("test_placements_that_ledare_doesnt_write_are_gdstks")
        })
        .expect("the fixture of placements that Ledare doesn't write")
        .gds
        .clone();
    let mut generated = 0;
    for case in &found.flats {
        let layer = |l: &python_cases_rust_proto::ledare::toolbox::extraction::GdsLayer| {
            (l.layer as u16, l.datatype as u16)
        };
        let pins: HashSet<(u16, u16)> = case.pin_layers.iter().map(layer).collect();
        let fill = FillLayers {
            conductors: (case.fill_conductors.iter())
                .map(|m| (layer(&m.from), layer(&m.to)))
                .collect(),
            marks: case.fill_marks.iter().map(layer).collect(),
            ..Default::default()
        };
        let gds = match case.generated.as_str() {
            "" => case.gds.clone(),
            "drift" => {
                generated += 1;
                drift(&leafed)
            }
            other => panic!("a fixture {other} that the test doesn't build"),
        };
        let given = flat::flat(&gds, &case.gds_path, case.nets, &pins, &fill, None)
            .map(|library| library.write().expect("the flat copy writes"));
        let problem = match (given, did_raise(&case.raised)) {
            (Err(flat::Failure::Refused(words)), false) if case.origin.test.contains(REFUSED) => {
                refused += 1;
                let expected = (REFUSALS.iter())
                    .find(|(test, _)| case.origin.test.ends_with(test))
                    .map(|&(_, words)| words);
                (expected != Some(words.as_str()))
                    .then(|| format!("refused in the words {words:?}, not {expected:?}"))
            }
            (Ok(written), false) => {
                let sha: String = (Sha256::digest(&written).iter())
                    .map(|b| format!("{b:02x}"))
                    .collect();
                ((sha.as_str(), written.len() as i64)
                    != (case.flat_sha256.as_str(), case.flat_length))
                    .then(|| {
                        format!(
                            "a flat copy of {} bytes, Python's of {}",
                            written.len(),
                            case.flat_length
                        )
                    })
            }
            (Err(flat::Failure::Tool(words)), true) => {
                raised_problem(&case.raised, ("ToolError", &words))
            }
            (Err(flat::Failure::Raised(raised)), true) => {
                raised_problem(&case.raised, (raised.class, &raised.words))
            }
            (given, _) => Some(format!(
                "{:?} where Python gave {:?}",
                given.map(|w| w.len()),
                case.raised
            )),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("flat copies");
    // Every refusal's fixture is refused.
    let refusing = (found.flats.iter())
        .filter(|c| c.origin.test.contains(REFUSED) && !did_raise(&c.raised))
        .count();
    assert_eq!(refused, refusing);
    assert!(refused >= 5, "{refused}");
    assert_eq!(
        generated, 2,
        "`_drift` flattened with the nets' labels and without"
    );
}

#[test]
fn the_shapes_are_read_of_the_gds_as_python_read_them() {
    // Through the GDS's reader and `shapes`, as the extraction reads a flat
    // copy: each layer's polygons in their order, each vertex the GDS's
    // integer of Python's float.
    let mut problems = Problems::default();
    let found = cases();
    assert!(found.shapes.len() >= 16, "{}", found.shapes.len());
    for case in &found.shapes {
        let layers: HashMap<&'static str, (i32, i32)> = (case.layers.iter())
            .map(|l| (layer_name(&l.name), (l.layer, l.datatype)))
            .collect();
        let library = gds::read(&case.gds).expect("a flat copy");
        let problem = match diffusions::shapes(&library, &layers, "flat.gds") {
            Ok(read) => {
                let expected: HashMap<&str, Vec<Vec<(i64, i64)>>> = (case.shapes.iter())
                    .map(|layer| {
                        let polygons = (layer.polygons.iter())
                            .map(|p| {
                                (p.x.iter().zip(&p.y))
                                    .map(|(&x, &y)| (whole(x), whole(y)))
                                    .collect()
                            })
                            .collect();
                        (layer_name(&layer.name), polygons)
                    })
                    .collect();
                (read != expected).then(|| {
                    let counts = |m: &HashMap<&str, Vec<Vec<(i64, i64)>>>| {
                        let mut c: Vec<(String, usize)> =
                            m.iter().map(|(k, v)| ((*k).to_string(), v.len())).collect();
                        c.sort();
                        c
                    };
                    format!("{:?}, Python's {:?}", counts(&read), counts(&expected))
                })
            }
            Err(failure) => Some(format!("{failure:?} where Python read shapes")),
        };
        problems.add(&case.origin.test, problem);
    }
    problems.assert_none("shapes");
}
