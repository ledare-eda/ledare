// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a parent makes of a verified placement's groups (reuse.rs): the
//! rules intrinsic to the block's drawing taken from its own measurement,
//! the rules that its surroundings change measured again along the axes of
//! the cell that the block's own measurement measured them along, and a
//! transistor group's rules of its diffusion and contacts where the parent
//! places it (proposals/done/hierarchical_matching.md, step 4).

use cell_rust_proto::ledare::Placement;
use circuit_rust_proto::ledare::{Intent, MatchGroup, PdkCapacitor, match_group};
use matching_evidence_rust_proto::ledare::{MatchingRuleEvidence, matching_part};

use super::*;

/// A placement `name` of `cell` at (x, y), turned by `rotation` and
/// mirrored where `mirror`.
pub(super) fn placed(
    name: &str,
    cell: &str,
    x: i64,
    y: i64,
    rotation: i32,
    mirror: bool,
) -> Placement {
    Placement {
        name: name.to_string(),
        cell: cell.to_string(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

/// A group of `members` that asks for `rules`.
pub(super) fn group(members: &[&str], rules: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: rules.iter().map(|&r| r.into()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The geometry of `cell`, to draw more into.
pub(super) fn geometry_of(cell: &mut CellMessage) -> &mut cell_rust_proto::ledare::Geometry {
    match &mut cell.body {
        Some(cell_body::Body::Geometry(geometry)) => geometry,
        _ => panic!("a drawn cell"),
    }
}

/// The netlist of `module`, to add to.
pub(super) fn netlist_of(module: &mut Module) -> &mut Netlist {
    match &mut module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => panic!("a module of a netlist"),
    }
}

/// What a report measures of `tree` given `sizes` and `coverage`, as the
/// program measures it.
pub(super) fn measured_of(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    sizes: Option<Sizes>,
    coverage: Coverage<'_>,
) -> Measurement {
    measured_estimated(tree, package, pdk, sizes, Vec::new(), coverage)
}

/// `measured_of`, the report resting on Ledare's estimates `estimated`.
pub(super) fn measured_estimated(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    sizes: Option<Sizes>,
    estimated: Vec<EstimatedFigure>,
    coverage: Coverage<'_>,
) -> Measurement {
    let given = Given {
        package,
        pdk,
        sizes,
        estimated,
        tested: HashSet::new(),
        foreign: None,
        coverage,
    };
    let found = measurement(tree, &given, None, || Ok(Some(10.0))).expect("measured");
    assert!(found.error.is_empty(), "{}", found.error);
    found
}

/// Why a report of `tree` refuses `coverage`, as the program says it.
fn refusal_of(tree: &Tree, package: &Package, pdk: &Pdk, coverage: Coverage<'_>) -> String {
    let given = Given {
        package,
        pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        foreign: None,
        coverage,
    };
    measurement(tree, &given, None, || Ok(Some(10.0))).expect_err("refused")
}

/// The evidence that the own report of the target `name`, whose cell of
/// `tree` is named alike, writes given `sizes` and its children's
/// evidence, in `scope`, as `own_evidence` makes it.
pub(super) fn evidence_of(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    sizes: Option<Sizes>,
    scope: &Scope,
    name: &str,
    children: Vec<Imported>,
) -> Imported {
    evidence_estimated(tree, package, pdk, sizes, Vec::new(), scope, name, children)
}

/// `evidence_of`, the report resting on Ledare's estimates `estimated`.
#[allow(clippy::too_many_arguments)]
pub(super) fn evidence_estimated(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    sizes: Option<Sizes>,
    estimated: Vec<EstimatedFigure>,
    scope: &Scope,
    name: &str,
    children: Vec<Imported>,
) -> Imported {
    let at = cell_at(tree, name);
    let cells = subtree(tree, at).unwrap();
    let package = below(package, tree.name(at), &cells);
    let label = label_of(name);
    let given = Given {
        package: &package,
        pdk,
        sizes,
        estimated,
        tested: HashSet::new(),
        foreign: None,
        coverage: Coverage::Scoped(Scoped {
            scope,
            target: label.clone(),
            evidence: children,
            inputs: Some(digested_inputs()),
        }),
    };
    let found = measurement(&cells, &given, None, || Ok(Some(10.0))).expect("measured");
    assert!(found.error.is_empty(), "{name}: {}", found.error);
    let inputs = digested_inputs();
    let identity = Identity {
        target: label.clone(),
        fingerprint: fingerprints(&cells).unwrap()[0].clone(),
        provenance: Provenance {
            circuit: evidence::circuit(&package, cells.name(0)).expect("a circuit"),
            descriptor: inputs.descriptor,
            configuration: inputs.configuration,
            coverage: scope.coverage(&label).expect("its coverage").to_string(),
        },
    };
    Imported {
        source: format!("{name}_evidence.binpb"),
        evidence: found.evidence(&identity),
    }
}

/// The scope of the targets `targets`, each by its name, the name of its
/// cell in `tree` (None of a target without a layout) and its children,
/// the first the report's.
pub(super) fn scope_of(tree: &Tree, targets: &[(&str, Option<&str>, &[&str])]) -> Scope {
    let prints = fingerprints(tree).unwrap();
    let indices: Vec<matching_scope::Given> = (targets.iter())
        .map(|(name, cell, children)| {
            let drawn = cell.map(|cell| (cell, prints[cell_at(tree, cell)].as_str()));
            index_of(name, drawn, children)
        })
        .collect();
    Scope::of("gf180mcuD", &indices[0], &indices[1..]).unwrap()
}

/// The report's coverage of `scope`, its target `top`, given `evidence`.
pub(super) fn scoped<'s>(scope: &'s Scope, top: &str, evidence: Vec<Imported>) -> Coverage<'s> {
    Coverage::Scoped(Scoped {
        scope,
        target: label_of(top),
        evidence,
        inputs: Some(digested_inputs()),
    })
}

/// `found`'s group `path` of `members`.
pub(super) fn group_of<'m>(
    found: &'m Measurement,
    path: &str,
    members: &[&str],
) -> &'m GroupResult {
    (found.groups.iter())
        .find(|g| g.path == path && g.members == members)
        .unwrap_or_else(|| panic!("no {path}/{members:?}"))
}

/// `group`'s rule `rule`.
pub(super) fn rule_in<'g>(group: &'g GroupResult, rule: &str) -> &'g RuleResult {
    (group.rules.iter())
        .find(|r| r.measured.rule == rule)
        .unwrap_or_else(|| panic!("no {rule}"))
}

/// A part's amount by its bits, so that two are equal to the bit.
fn amount_bits(part: &Part) -> (bool, u64) {
    match part {
        Part::Float(value) => (true, value.to_bits()),
        Part::Int(value) => (false, *value as u64),
    }
}

/// What a rule's verdict says, to the bit: its value, limit, verdict,
/// parts and crossings, its crossings' drawings placed at `head`.
pub(super) type Facts = (
    u64,
    u64,
    bool,
    Vec<(String, (bool, u64))>,
    Vec<(String, u64)>,
);

pub(super) fn facts(found: &MeasuredRule) -> Facts {
    (
        found.value.to_bits(),
        found.limit.to_bits(),
        found.passed,
        (found.parts.iter())
            .map(|(name, part)| (name.clone(), amount_bits(part)))
            .collect(),
        (found.crossings.iter())
            .map(|(drawing, percent)| (drawing.clone(), percent.to_bits()))
            .collect(),
    )
}

pub(super) fn evidence_facts(found: &MatchingRuleEvidence, head: &str) -> Facts {
    (
        found.value.to_bits(),
        found.limit.to_bits(),
        found.passed,
        (found.parts.iter())
            .map(|part| {
                let amount = match &part.amount {
                    Some(matching_part::Amount::FloatValue(v)) => (true, v.to_bits()),
                    Some(matching_part::Amount::IntValue(v)) => (false, *v as u64),
                    None => panic!("a part of no amount"),
                };
                (part.name.clone(), amount)
            })
            .collect(),
        (found.crossings.iter())
            .map(|c| (drawing(head, &c.drawing), c.percent.to_bits()))
            .collect(),
    )
}

/// Every turn and mirror, each moved off the origin.
const TURNS: [(i32, bool); 8] = [
    (0, false),
    (90, false),
    (180, false),
    (270, false),
    (0, true),
    (90, true),
    (180, true),
    (270, true),
];

/// `leaf_drawn`'s pair, M1 3 um from M0, asking for every rule but the
/// non-minimum size, with an n-well 2 um left of M0's channel and 5 um left
/// of M1's, so that their wells' edges differ, and m2 of a net of its own,
/// `x`, over part of M1's gate, which it crosses, so that the same metal,
/// no unrelated conductors, the well edges and the end dummies fall short.
fn every_rule(cut: &str) -> (CellMessage, Module) {
    use match_group::Geometry as G;
    let (mut cell, mut module) = leaf_drawn(cut, "pair", 3_000);
    let geometry = geometry_of(&mut cell);
    geometry
        .shapes
        .push(shape_msg("nwell", "", -4_000, -2_000, -1_500, 3_000));
    geometry
        .shapes
        .push(shape_msg("m2", "x", 3_500, 0, 3_780, 400));
    let netlist = netlist_of(&mut module);
    netlist.nets.push("x".into());
    netlist.intents = vec![group(
        &["M0", "M1"],
        &[
            G::UNIT_DEVICES,
            G::GATE_DIRECTION,
            G::PROXIMITY,
            G::SAME_WELL,
            G::SAME_CONTACT_POSITIONS,
            G::CURRENT_DIRECTION,
            G::INTERDIGITATION,
            G::END_DUMMIES,
            G::EQUAL_DIFFUSION_LENGTHS,
            G::EQUAL_METAL_COVERAGE,
            G::NO_MIM_ABOVE,
            G::COMMON_CENTROID,
            G::EQUAL_SECOND_MOMENTS,
            G::COMPACT_PLACEMENT,
            G::EQUAL_WELL_EDGES,
            G::NO_UNRELATED_CONDUCTORS,
            G::EQUAL_WIRING,
        ],
    )];
    (cell, module)
}

/// A parent `top` that places `cell` once, as X1, at (37 um, -11 um),
/// turned by `rotation` and mirrored where `mirror`, with nothing of its
/// own, of `module`.
fn alone_in_top(
    cell: &CellMessage,
    module: &Module,
    rotation: i32,
    mirror: bool,
) -> (Tree, Package) {
    let top = cell_of(
        "top",
        Vec::new(),
        vec![placed("X1", &cell.name, 37_000, -11_000, rotation, mirror)],
        Vec::new(),
    );
    let tree = tree_of(vec![cell.clone(), top]);
    let package = Package {
        modules: vec![
            module.clone(),
            module_of(
                "top",
                &[],
                Vec::new(),
                vec![instance_of("X1", &module.name, &[])],
                Vec::new(),
            ),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    (tree, package)
}

/// A verified block placed alone, under every turn and mirror, has every
/// rule of its group as its own test measured it, to the bit: the rules
/// that its surroundings change measured again along its axes (frame.rs),
/// the transistors' runs of diffusion, contacts and end dummies where the
/// parent places it, and the rest taken; its shortfalls its own. Its group
/// is measured along X1's axes, and a detail that names them, the gates'
/// direction, is the block's own words, labelled by X1 where it is turned
/// a quarter. A cell that no test checks, turned, is read across.
#[test]
fn a_placed_block_alone_keeps_its_own_measurement_under_every_turn() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    for (rotation, mirror) in TURNS {
        let case = format!("rotation={rotation} mirror={mirror}");
        let (tree, package) = alone_in_top(&cell, &module, rotation, mirror);
        let scope = scope_of(
            &tree,
            &[("top", Some("top"), &["pair"]), ("pair", Some("pair"), &[])],
        );
        let own = evidence_of(&tree, &package, &pdk, None, &scope, "pair", Vec::new());
        let mine = &own.evidence.groups[0];
        assert_eq!(mine.frame, "", "{case}");
        let found = measured_of(
            &tree,
            &package,
            &pdk,
            None,
            scoped(&scope, "top", vec![own.clone()]),
        );
        let placed = group_of(&found, "X1", &["M0", "M1"]);
        assert_eq!(placed.frame, "X1", "{case}");
        assert_eq!(placed.rules.len(), mine.rules.len(), "{case}");
        let mut short = 0;
        for (here, theirs) in placed.rules.iter().zip(&mine.rules) {
            let word = &theirs.rule;
            assert_eq!(
                facts(&here.measured),
                evidence_facts(theirs, "X1"),
                "{case}: {word}"
            );
            assert_eq!(here.inner, !theirs.passed, "{case}: {word}");
            short += usize::from(!theirs.passed);
        }
        // The block's own test finds shortfalls for the parent to inherit.
        assert!(short >= 4, "{case}: {short}");
        let gates = rule_in(placed, "gate_direction");
        let turned = matches!(rotation, 90 | 270);
        let reoriented = rotation != 0 || mirror;
        let report = found.report();
        let shown = rule_of_group(&report, "X1/M0+M1", "gate_direction").detail;
        if turned {
            assert_eq!(shown, "every gate along y (axes of X1)", "{case}");
        } else {
            assert_eq!(shown, "every gate along y", "{case}");
        }
        assert_eq!(gates.axes, if turned { "X1" } else { "" }, "{case}");
        // current_direction names a side ("on the left"), so mirrors and
        // 180-degree turns label its axes too, while a 2-member
        // common_centroid (no signed offsets) stays labelled only when
        // turned a quarter.
        let current = rule_in(placed, "current_direction");
        assert_eq!(current.axes, if reoriented { "X1" } else { "" }, "{case}");
        let centroid = rule_in(placed, "common_centroid");
        assert_eq!(centroid.axes, if turned { "X1" } else { "" }, "{case}");
        // Measured where it is placed, as no test checks it, it is read
        // across where turned.
        let untested = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
        let gates = rule_in(group_of(&untested, "X1", &["M0", "M1"]), "gate_direction");
        let across = if turned { "x" } else { "y" };
        assert_eq!(
            gates.measured.detail,
            format!("every gate along {across}"),
            "{case}"
        );
        assert_eq!(group_of(&untested, "X1", &["M0", "M1"]).frame, "", "{case}");
        assert!(gates.axes.is_empty(), "{case}");
    }
}

/// A MIM capacitor's plate `w` by `h` at (x, y), its top plate on `a` and
/// its bottom plate on `b`.
pub(super) fn plate(
    a: &str,
    b: &str,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
) -> Vec<cell_rust_proto::ledare::Shape> {
    vec![
        shape_msg("capm", a, x, y, x + w, y + h),
        shape_msg("cap_mk", "", x, y, x + w, y + h),
        shape_msg("m4", b, x, y, x + w, y + h),
    ]
}

/// A MIM capacitor `name` from `a` to `b` of `multiplier` plates, each `w`
/// by `h`.
pub(super) fn mim(name: &str, a: &str, b: &str, w: i64, h: i64, multiplier: i32) -> Device {
    Device {
        name: name.to_string(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            a: a.to_string(),
            b: b.to_string(),
            cell: "cap_mim_2f0fF".to_string(),
            device_class: "mim".to_string(),
            width_nm: w,
            length_nm: h,
            multiplier,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `arr`, a staggered array of three 5 um plates, C1's at (0, 0) and (0,
/// 12 um) and C2's at (6 um, 6 um), whose group asks for compactness: its
/// rows 1 um apart along its own axes, and, turned a quarter, two plates in
/// a row 7 um apart, past the 5 um that compactness allows.
fn staggered() -> (CellMessage, Module) {
    use match_group::Geometry as G;
    let mut shapes = plate("top", "b1", 0, 0, 5_000, 5_000);
    shapes.extend(plate("top", "b1", 0, 12_000, 5_000, 5_000));
    shapes.extend(plate("top", "b2", 6_000, 6_000, 5_000, 5_000));
    let cell = cell_of("arr", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "arr",
        &["top", "b1", "b2"],
        vec![
            mim("C1", "top", "b1", 5_000, 5_000, 2),
            mim("C2", "top", "b2", 5_000, 5_000, 1),
        ],
        Vec::new(),
        vec![group(
            &["C1", "C2"],
            &[G::UNIT_DEVICES, G::COMPACT_PLACEMENT],
        )],
    );
    (cell, module)
}

/// A module `name` that places `inner`, an instance `instance`, alone.
pub(super) fn placing(name: &str, instance: &str, inner: &str) -> Module {
    module_of(
        name,
        &[],
        Vec::new(),
        vec![instance_of(instance, inner, &[])],
        Vec::new(),
    )
}

/// Three levels, each tested, `top` placing `holder` unturned at XH and
/// `holder` the staggered array turned a quarter at XG: the array's group is
/// measured along XG's axes at each level, its compactness the array's own,
/// its rows 1 um apart, where the top's own axes would see two plates in a
/// row 7 um apart; and the report labels the details that name the plates'
/// axes by XH/XG, as the holder's own labels them by XG. Measured where the
/// top places it, as no test checks the holder, it falls short.
#[test]
fn a_tested_block_s_tested_child_is_measured_along_the_child_s_axes() {
    let pdk = gf180_pdk();
    let (arr, arr_module) = staggered();
    let holder = cell_of(
        "holder",
        Vec::new(),
        vec![placed("XG", "arr", 0, 0, 90, false)],
        Vec::new(),
    );
    let top = cell_of(
        "top",
        Vec::new(),
        vec![placed("XH", "holder", 100_000, 0, 0, false)],
        Vec::new(),
    );
    let tree = tree_of(vec![arr, holder, top]);
    let package = Package {
        modules: vec![
            arr_module,
            placing("holder", "XG", "arr"),
            placing("top", "XH", "holder"),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let scope = scope_of(
        &tree,
        &[
            ("top", Some("top"), &["holder"]),
            ("holder", Some("holder"), &["arr"]),
            ("arr", Some("arr"), &[]),
        ],
    );
    let evidence = |name: &str, children: Vec<Imported>| {
        evidence_of(&tree, &package, &pdk, None, &scope, name, children)
    };
    let arr_evidence = evidence("arr", Vec::new());
    let holder_evidence = evidence("holder", vec![arr_evidence.clone()]);
    let own = evidence_rule(&arr_evidence, "", &["C1", "C2"], "compact_placement");
    assert_eq!((own.value, own.passed), (1.0, true));
    let held = &holder_evidence.evidence.groups[0];
    assert_eq!(held.frame, "XG");
    // Evidence that leaves out the tested array's frame, which would have
    // the top measure the plates along the holder's axes, two in a row 7 um
    // apart, is refused.
    let mut cleared = holder_evidence.clone();
    cleared.evidence.groups[0].frame.clear();
    assert_eq!(
        refusal_of(&tree, &package, &pdk, scoped(&scope, "top", vec![cleared])),
        "ValueError: holder_evidence.binpb measures XG/C1+C2 of arr along the axes of its \
         cell, where its block's own test measures it along those of XG"
    );
    for coverage in [
        scoped(&scope, "top", vec![holder_evidence.clone()]),
        scoped(&scope, "top", Vec::new()),
    ] {
        let found = measured_of(&tree, &package, &pdk, None, coverage);
        let group = group_of(&found, "XH/XG", &["C1", "C2"]);
        assert_eq!(group.frame, "XH/XG");
        let compact = rule_in(group, "compact_placement");
        assert_eq!(
            (
                compact.measured.value,
                compact.measured.passed,
                compact.inner
            ),
            (1.0, true, false)
        );
        let report = found.report();
        let shown = rule_of_group(&report, "XH/XG/C1+C2", "compact_placement").detail;
        assert!(shown.ends_with(" (axes of XH/XG)"), "{shown}");
        let unit = rule_of_group(&report, "XH/XG/C1+C2", "unit_devices").detail;
        assert_eq!(
            unit,
            format!(
                "{} (axes of XH/XG)",
                rule_in(group, "unit_devices").measured.detail
            )
        );
    }
    let untested = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
    let compact = rule_in(
        group_of(&untested, "XH/XG", &["C1", "C2"]),
        "compact_placement",
    );
    assert_eq!(
        (compact.measured.value, compact.measured.passed),
        (7.0, false)
    );
}

/// Four levels, `top` placing the tested `holder` turned a quarter at XH,
/// `holder` a helper of its own code, which no test checks, at XU, and the
/// helper the tested staggered array turned a quarter at XG: the holder's
/// own test measures the array's group along the holder's axes, as it
/// stops at the helper, and finds its plates two in a row 7 um apart, its
/// own shortfall; the top measures it along XH's axes too, and finds it
/// the holder's, where the top's own axes, turned twice, would see rows
/// 1 um apart and pass. Whether the top also declares the array a child of
/// its own changes nothing.
#[test]
fn a_tested_child_below_an_untested_helper_is_measured_along_the_block_s_axes() {
    let pdk = gf180_pdk();
    let (arr, arr_module) = staggered();
    let helper = cell_of(
        "helper",
        Vec::new(),
        vec![placed("XG", "arr", 0, 0, 90, false)],
        Vec::new(),
    );
    let holder = cell_of(
        "holder",
        Vec::new(),
        vec![placed("XU", "helper", 0, 0, 0, false)],
        Vec::new(),
    );
    let top = cell_of(
        "top",
        Vec::new(),
        vec![placed("XH", "holder", 100_000, 0, 90, false)],
        Vec::new(),
    );
    let tree = tree_of(vec![arr, helper, holder, top]);
    let package = Package {
        modules: vec![
            arr_module,
            placing("helper", "XG", "arr"),
            placing("holder", "XU", "helper"),
            placing("top", "XH", "holder"),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let mut reports = Vec::new();
    for top_children in [&["holder"][..], &["arr", "holder"][..]] {
        let scope = scope_of(
            &tree,
            &[
                ("top", Some("top"), top_children),
                ("holder", Some("holder"), &["arr"]),
                ("arr", Some("arr"), &[]),
            ],
        );
        let holder_evidence =
            evidence_of(&tree, &package, &pdk, None, &scope, "holder", Vec::new());
        let held = &holder_evidence.evidence.groups[0];
        assert_eq!((held.path.as_str(), held.frame.as_str()), ("XU/XG", ""));
        let own = evidence_rule(
            &holder_evidence,
            "XU/XG",
            &["C1", "C2"],
            "compact_placement",
        );
        assert_eq!((own.value, own.passed), (7.0, false));
        // Evidence that carries the frame on through the helper, to the
        // array that its block's own test doesn't take for a child of its
        // own, is refused, whatever the top declares.
        let mut extended = holder_evidence.clone();
        extended.evidence.groups[0].frame = "XU/XG".to_string();
        assert_eq!(
            refusal_of(&tree, &package, &pdk, scoped(&scope, "top", vec![extended])),
            "ValueError: holder_evidence.binpb measures XU/XG/C1+C2 of arr along the axes of \
             XU/XG, where its block's own test measures it along those of its cell"
        );
        let found = measured_of(
            &tree,
            &package,
            &pdk,
            None,
            scoped(&scope, "top", vec![holder_evidence]),
        );
        let group = group_of(&found, "XH/XU/XG", &["C1", "C2"]);
        assert_eq!(group.frame, "XH");
        let compact = rule_in(group, "compact_placement");
        assert_eq!(
            (
                compact.measured.value,
                compact.measured.passed,
                compact.inner
            ),
            (7.0, false, true)
        );
        // Turned a quarter in the top, the holder's axes label the words.
        assert_eq!(compact.axes, "XH");
        reports.push(found.report());
    }
    assert_eq!(reports[0], reports[1]);
    let untested = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
    let compact = rule_in(
        group_of(&untested, "XH/XU/XG", &["C1", "C2"]),
        "compact_placement",
    );
    assert_eq!(
        (compact.measured.value, compact.measured.passed),
        (1.0, true)
    );
}

/// A block of two MIM plates 10 um wide and 16 um long, along its own x
/// and y, whose PDK holds a plate to twice 5 um wide and 8 um long, turned
/// a quarter in its parent: its non-minimum size is its own, met, its
/// detail labelled by X1's axes, where the parent's axes would find it
/// 1.25 times 8 um long and fall short, as they do of a cell that no test
/// checks.
#[test]
fn a_turned_block_keeps_its_plates_non_minimum_size_along_its_own_axes() {
    use match_group::Geometry as G;
    let pdk = gf180_pdk();
    let mut shapes = plate("top", "b1", 0, 0, 10_000, 16_000);
    shapes.extend(plate("top", "b2", 12_000, 0, 10_000, 16_000));
    let cell = cell_of("rect", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "rect",
        &["top", "b1", "b2"],
        vec![
            mim("C1", "top", "b1", 10_000, 16_000, 1),
            mim("C2", "top", "b2", 10_000, 16_000, 1),
        ],
        Vec::new(),
        vec![group(
            &["C1", "C2"],
            &[G::UNIT_DEVICES, G::NON_MINIMUM_SIZE],
        )],
    );
    let sizes = Sizes {
        multiple: 2.0,
        least: HashMap::new(),
        passive: [((Kind::Capacitor, "mim".to_string()), (5_000, 8_000))].into(),
    };
    let (tree, package) = alone_in_top(&cell, &module, 90, false);
    let scope = scope_of(
        &tree,
        &[("top", Some("top"), &["rect"]), ("rect", Some("rect"), &[])],
    );
    let own = evidence_of(
        &tree,
        &package,
        &pdk,
        Some(sizes.clone()),
        &scope,
        "rect",
        Vec::new(),
    );
    let theirs = evidence_rule(&own, "", &["C1", "C2"], "non_minimum_size");
    assert_eq!((theirs.value, theirs.passed), (2.0, true));
    let found = measured_of(
        &tree,
        &package,
        &pdk,
        Some(sizes.clone()),
        scoped(&scope, "top", vec![own.clone()]),
    );
    let size = rule_in(group_of(&found, "X1", &["C1", "C2"]), "non_minimum_size");
    assert_eq!(
        (
            size.measured.value,
            size.measured.passed,
            &size.measured.detail
        ),
        (2.0, true, &theirs.detail)
    );
    let shown = rule_of_group(&found.report(), "X1/C1+C2", "non_minimum_size").detail;
    assert_eq!(shown, format!("{} (axes of X1)", theirs.detail));
    let untested = measured_of(&tree, &package, &pdk, Some(sizes), Coverage::Flat);
    let size = rule_in(group_of(&untested, "X1", &["C1", "C2"]), "non_minimum_size");
    assert_eq!((size.measured.value, size.measured.passed), (1.25, false));
}

/// A block of two resistors' strips side by side, 1 um apart, each with
/// one long side bare, whose end dummies fall short by itself; its parent
/// draws dummy strips of its own 1 um beyond each bare side, outside the
/// block's box: they don't heal the block's end dummies, whose shortfall
/// stays the block's, as a parent's units beyond a placed block's box never
/// do; measured where the parent places it, as no test checks it, they do.
#[test]
fn units_beyond_a_tested_block_s_box_never_heal_its_end_dummies() {
    use match_group::Geometry as G;
    let pdk = gf180_pdk();
    let mut shapes = resistor_shapes(&pdk, 0, "a1", "b1");
    shapes.extend(resistor_shapes(&pdk, 2_000, "a2", "b2"));
    let strips = cell_of("strips", shapes, Vec::new(), Vec::new());
    let strips_module = module_of(
        "strips",
        &["a1", "b1", "a2", "b2", "vss"],
        vec![
            resistor_dev(&pdk, "R1", "a1", "b1"),
            resistor_dev(&pdk, "R2", "a2", "b2"),
        ],
        Vec::new(),
        vec![group(&["R1", "R2"], &[G::UNIT_DEVICES, G::END_DUMMIES])],
    );
    let mut own_shapes = resistor_shapes(&pdk, -2_000, "d1", "d1");
    own_shapes.extend(resistor_shapes(&pdk, 4_000, "d2", "d2"));
    let top = cell_of(
        "top",
        own_shapes,
        vec![placed("X1", "strips", 0, 0, 0, false)],
        Vec::new(),
    );
    let tree = tree_of(vec![strips, top]);
    let package = Package {
        modules: vec![
            strips_module,
            module_of(
                "top",
                &[],
                vec![
                    resistor_dev(&pdk, "RD1", "d1", "d1"),
                    resistor_dev(&pdk, "RD2", "d2", "d2"),
                ],
                vec![instance_of("X1", "strips", &[])],
                Vec::new(),
            ),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let scope = scope_of(
        &tree,
        &[
            ("top", Some("top"), &["strips"]),
            ("strips", Some("strips"), &[]),
        ],
    );
    let own = evidence_of(&tree, &package, &pdk, None, &scope, "strips", Vec::new());
    let theirs = evidence_rule(&own, "", &["R1", "R2"], "end_dummies");
    assert_eq!((theirs.value, theirs.passed), (2.0, false));
    let found = measured_of(
        &tree,
        &package,
        &pdk,
        None,
        scoped(&scope, "top", vec![own.clone()]),
    );
    let dummies = rule_in(group_of(&found, "X1", &["R1", "R2"]), "end_dummies");
    assert_eq!(
        (
            dummies.measured.value,
            dummies.measured.passed,
            dummies.inner
        ),
        (2.0, false, true)
    );
    let untested = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
    let dummies = rule_in(group_of(&untested, "X1", &["R1", "R2"]), "end_dummies");
    assert_eq!(
        (dummies.measured.value, dummies.measured.passed),
        (0.0, true)
    );
}

/// A pair whose members' sources hold one contact and two, so that the same
/// contact positions fall short by themselves, on the count of contacts: a
/// parent's contact drawn over one of M1's, which makes it three and moves
/// no contact's place, adds to the shortfall, which is the parent's, though
/// no distance grows; one elsewhere leaves the shortfall the block's.
#[test]
fn a_parent_s_contact_that_adds_to_a_count_apart_adds_to_the_shortfall() {
    use match_group::Geometry as G;
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (mut cell, mut module) = leaf_drawn(&cut, "pair", 3_000);
    geometry_of(&mut cell)
        .shapes
        .push(shape_msg(&cut, "s", 3_140, 690, 3_360, 910));
    netlist_of(&mut module).intents = vec![group(
        &["M0", "M1"],
        &[G::UNIT_DEVICES, G::SAME_CONTACT_POSITIONS],
    )];
    for (x, adds) in [(3_140, true), (50_000, false)] {
        let top = cell_of(
            "top",
            vec![shape_msg(&cut, "s", x, 390, x + 220, 610)],
            vec![placed("X1", "pair", 0, 0, 0, false)],
            Vec::new(),
        );
        let tree = tree_of(vec![cell.clone(), top]);
        let package = Package {
            modules: vec![
                module.clone(),
                module_of(
                    "top",
                    &[],
                    Vec::new(),
                    vec![instance_of("X1", "pair", &[])],
                    Vec::new(),
                ),
            ],
            top: "top".to_string(),
            ..Default::default()
        };
        let scope = scope_of(
            &tree,
            &[("top", Some("top"), &["pair"]), ("pair", Some("pair"), &[])],
        );
        let own = evidence_of(&tree, &package, &pdk, None, &scope, "pair", Vec::new());
        let theirs = evidence_rule(&own, "", &["M0", "M1"], "same_contact_positions");
        let counted = |parts: &[(String, Part)]| {
            (parts.iter())
                .find(|(name, _)| name == "count")
                .map(|(_, part)| *part)
        };
        let their_count = (theirs.parts.iter())
            .find(|p| p.name == "count")
            .and_then(|p| p.amount.clone());
        assert_eq!(their_count, Some(matching_part::Amount::IntValue(1)));
        assert!(!theirs.passed);
        let found = measured_of(
            &tree,
            &package,
            &pdk,
            None,
            scoped(&scope, "top", vec![own.clone()]),
        );
        let contacts = rule_in(
            group_of(&found, "X1", &["M0", "M1"]),
            "same_contact_positions",
        );
        let case = format!("x={x}");
        assert!(!contacts.measured.passed, "{case}");
        assert_eq!(
            counted(&contacts.measured.parts),
            Some(Part::Int(if adds { 2 } else { 1 })),
            "{case}"
        );
        assert_eq!(contacts.measured.value, theirs.value, "{case}");
        assert_eq!(contacts.inner, !adds, "{case}");
    }
}

/// A verified three-member block whose centroids differ carries signed
/// offsets in `common_centroid` and `interdigitation`; placing it mirrored
/// or turned 180 degrees reverses those signs, so the parent labels them
/// `(axes of X1)` while leaving `equal_second_moments` labelled only on
/// quarter turns.
#[test]
fn mirrored_and_turned_three_member_centroid_details_label_their_frame() {
    use match_group::Geometry as G;
    let pdk = gf180_pdk();
    let mut shapes = plate("top", "b1", 0, 0, 5_000, 5_000);
    shapes.extend(plate("top", "b2", 10_000, 0, 5_000, 5_000));
    shapes.extend(plate("top", "b3", 20_000, 0, 5_000, 5_000));
    let cell = cell_of("trio", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "trio",
        &["top", "b1", "b2", "b3"],
        vec![
            mim("C1", "top", "b1", 5_000, 5_000, 1),
            mim("C2", "top", "b2", 5_000, 5_000, 1),
            mim("C3", "top", "b3", 5_000, 5_000, 1),
        ],
        Vec::new(),
        vec![group(
            &["C1", "C2", "C3"],
            &[
                G::UNIT_DEVICES,
                G::INTERDIGITATION,
                G::COMMON_CENTROID,
                G::EQUAL_SECOND_MOMENTS,
            ],
        )],
    );
    for (rotation, mirror) in TURNS {
        let case = format!("rotation={rotation} mirror={mirror}");
        let (tree, package) = alone_in_top(&cell, &module, rotation, mirror);
        let scope = scope_of(
            &tree,
            &[("top", Some("top"), &["trio"]), ("trio", Some("trio"), &[])],
        );
        let own = evidence_of(&tree, &package, &pdk, None, &scope, "trio", Vec::new());
        let found = measured_of(
            &tree,
            &package,
            &pdk,
            None,
            scoped(&scope, "top", vec![own.clone()]),
        );
        let report = found.report();
        let turned = matches!(rotation, 90 | 270);
        let reoriented = rotation != 0 || mirror;
        let cc = rule_of_group(&report, "X1/C1+C2+C3", "common_centroid").detail;
        let inter = rule_of_group(&report, "X1/C1+C2+C3", "interdigitation").detail;
        let moments = rule_of_group(&report, "X1/C1+C2+C3", "equal_second_moments").detail;
        let base_cc =
            "centroids 20 um apart along x: C1 -10, C2 0 and C3 +10 um from the group's centroid";
        let base_inter = "centroids 20 um apart along x, 1.00 of the group's extent there \
                          (20 um): C1 -10, C2 0 and C3 +10 um from the group's centroid";
        if reoriented {
            assert_eq!(cc, format!("{base_cc} (axes of X1)"), "{case}");
            assert_eq!(inter, format!("{base_inter} (axes of X1)"), "{case}");
        } else {
            assert_eq!(cc, base_cc, "{case}");
            assert_eq!(inter, base_inter, "{case}");
        }
        assert_eq!(
            moments.ends_with(" (axes of X1)"),
            turned,
            "{case}: {moments}"
        );
    }
}

#[path = "scoped_tests.rs"]
mod scoped_evaluation;
