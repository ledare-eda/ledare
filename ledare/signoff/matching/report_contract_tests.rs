// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The contracts of a verified placement's rules that the proposal's
//! Verification section names (proposals/done/hierarchical_matching.md): an
//! inherited non-minimum size taken with the parent's own estimates, and a
//! transistor group's rules of its diffusion and contacts measured where the
//! parent places it, whether the parent continues its diffusion beyond its
//! box, joins two of its ports or moves it 2^60 nm. Each is held to what the
//! report measures of the same tree where no test checks the block.

use circuit_rust_proto::ledare::match_group::Geometry as G;
use listing::{Dict, Taken};
use matching_evidence_rust_proto::ledare::matching_part;
use matching_reading::{apply_taking, as_taken, problems};

use super::frames::{
    Facts, evidence_estimated, evidence_of, facts, geometry_of, group, group_of,
    measured_estimated, measured_of, mim, netlist_of, placed, plate, scope_of, scoped,
};
use super::*;

/// The estimate that fills the non-minimum size's sizes.
const SIZES: &str = "estimated_matched_sizes";

/// Ledare's estimate of the sizes, as a PDK's descriptor gives it.
fn sizes_estimate() -> EstimatedFigure {
    EstimatedFigure {
        hazard: "matching".to_string(),
        field: "sizes".to_string(),
        estimate: SIZES.to_string(),
        firmness: "Ledare's rough estimate".to_string(),
        ..Default::default()
    }
}

/// A block `name` of two MIM plates, each `w` by `h`, 2 um apart, whose
/// group asks for the unit devices and the non-minimum size.
fn plates(name: &str, w: i64, h: i64) -> (CellMessage, Module) {
    let mut shapes = plate("top", "b1", 0, 0, w, h);
    shapes.extend(plate("top", "b2", w + 2_000, 0, w, h));
    let cell = cell_of(name, shapes, Vec::new(), Vec::new());
    let module = module_of(
        name,
        &["top", "b1", "b2"],
        vec![
            mim("C1", "top", "b1", w, h, 1),
            mim("C2", "top", "b2", w, h, 1),
        ],
        Vec::new(),
        vec![group(
            &["C1", "C2"],
            &[G::UNIT_DEVICES, G::NON_MINIMUM_SIZE],
        )],
    );
    (cell, module)
}

/// Return the adjusted limit, verdict and whether the child owns a failure.
/// A declined estimate removes the rule. Passing rules have no failure to own.
fn taken_rule(found: &MatchingReport, taken: &Taken, name: &str) -> Option<(f64, bool, bool)> {
    let mut found = found.clone();
    let (_, takings) = as_taken(&found, taken);
    apply_taking(&mut found, &takings).expect("taken");
    let group = (found.groups.iter())
        .find(|g| g.name == name)
        .unwrap_or_else(|| panic!("no group {name}"));
    (group.rules.iter())
        .find(|r| r.rule == "non_minimum_size")
        .map(|r| (r.limit, r.passed, !r.passed && r.inner))
}

/// The wide pair meets the original size estimate and the narrow pair fails.
/// Tightening the estimate makes the parent responsible for the new failure.
/// The narrow pair's existing failure still belongs to the child.
#[test]
fn parent_estimates_apply_to_inherited_and_measured_sizes_alike() {
    let pdk = gf180_pdk();
    let (wide, wide_module) = plates("wide", 10_000, 16_000);
    let (narrow, narrow_module) = plates("narrow", 7_500, 12_000);
    let top = cell_of(
        "top",
        Vec::new(),
        vec![
            placed("X1", "wide", 0, 0, 0, false),
            placed("X2", "narrow", 50_000, 0, 0, false),
        ],
        Vec::new(),
    );
    let tree = tree_of(vec![wide, narrow, top]);
    let package = Package {
        modules: vec![
            wide_module,
            narrow_module,
            module_of(
                "top",
                &[],
                Vec::new(),
                vec![
                    instance_of("X1", "wide", &[]),
                    instance_of("X2", "narrow", &[]),
                ],
                Vec::new(),
            ),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    let scope = scope_of(
        &tree,
        &[
            ("top", Some("top"), &["wide", "narrow"]),
            ("wide", Some("wide"), &[]),
            ("narrow", Some("narrow"), &[]),
        ],
    );
    let sizes = Sizes {
        multiple: 2.0,
        least: HashMap::new(),
        passive: [((Kind::Capacitor, "mim".to_string()), (5_000, 8_000))].into(),
    };
    let estimated = vec![sizes_estimate()];
    let measure = |coverage| {
        let found = measured_estimated(
            &tree,
            &package,
            &pdk,
            Some(sizes.clone()),
            estimated.clone(),
            coverage,
        );
        found.report()
    };
    let children: Vec<Imported> = (["wide", "narrow"].iter())
        .map(|name| {
            let own = evidence_estimated(
                &tree,
                &package,
                &pdk,
                Some(sizes.clone()),
                estimated.clone(),
                &scope,
                name,
                Vec::new(),
            );
            let theirs = evidence_rule(&own, "", &["C1", "C2"], "non_minimum_size");
            assert_eq!(theirs.estimate, SIZES, "{name}");
            own
        })
        .collect();
    let inherited = measure(scoped(&scope, "top", children));
    let measured = measure(Coverage::Flat);
    for found in [&inherited, &measured] {
        assert_eq!(found.estimated.len(), 1);
        assert_eq!(found.estimated[0].held, 2);
    }
    for (name, value, passed) in [("X1/C1+C2", 2.0, true), ("X2/C1+C2", 1.5, false)] {
        let here = rule_of_group(&inherited, name, "non_minimum_size");
        assert_eq!(
            (here.value, here.limit, here.passed, here.estimate.as_str()),
            (value, 2.0, passed, SIZES),
            "{name}"
        );
        assert_eq!(here.inner, !passed, "{name}");
        let flat = rule_of_group(&measured, name, "non_minimum_size");
        assert_eq!(
            (flat.value, flat.limit, flat.passed, flat.estimate.as_str()),
            (value, 2.0, passed, SIZES),
            "{name}"
        );
    }
    let figure = |figure: f64| {
        let mut taken = Taken::default();
        taken.overridden.set(SIZES, "the block's own".to_string());
        let mut given = Dict::new();
        given.set("", figure);
        taken.figures.set(SIZES, given);
        taken
    };
    let mut declined = Taken::default();
    declined.declined.set(SIZES, "a test's".to_string());
    for (case, taken, wide_kept, narrow_kept) in [
        (
            "stricter",
            figure(2.5),
            Some((2.5, false, false)),
            Some((2.5, false, true)),
        ),
        (
            "looser",
            figure(1.25),
            Some((1.25, true, false)),
            Some((1.25, true, false)),
        ),
        ("declined", declined, None, None),
    ] {
        let (inherited_problems, inherited_takings) = as_taken(&inherited, &taken);
        let (measured_problems, measured_takings) = as_taken(&measured, &taken);
        assert!(
            inherited_problems.is_empty(),
            "{case}: {inherited_problems:?}"
        );
        assert!(
            measured_problems.is_empty(),
            "{case}: {measured_problems:?}"
        );
        assert_eq!(inherited_takings, measured_takings, "{case}");
        assert_eq!(
            taken_rule(&inherited, &taken, "X1/C1+C2"),
            wide_kept,
            "{case}"
        );
        assert_eq!(
            taken_rule(&inherited, &taken, "X2/C1+C2"),
            narrow_kept,
            "{case}"
        );
        // The parent's problems: the met block's stricter shortfall alone.
        let mut taken_report = inherited.clone();
        apply_taking(&mut taken_report, &inherited_takings).expect("taken");
        let listed: Vec<String> = problems(&taken_report);
        let wide_short = listed.iter().any(|p| p.starts_with("X1/C1+C2: "));
        let narrow_short = listed.iter().any(|p| p.starts_with("X2/C1+C2: "));
        assert_eq!(
            (wide_short, narrow_short),
            (case == "stricter", false),
            "{case}: {listed:?}"
        );
    }
}

/// `leaf_drawn`'s pair, M1 3 um from M0, of which a group asks for `rules`.
fn pair_asking(cut: &str, rules: &[G]) -> (CellMessage, Module) {
    let (cell, mut module) = leaf_drawn(cut, "pair", 3_000);
    netlist_of(&mut module).intents = vec![group(&["M0", "M1"], rules)];
    (cell, module)
}

/// A parent `top` that places `cell` once, as X1, at (x, y), with `shapes`
/// of its own and X1's ports on the nets of `connections`, of `module`.
fn placed_once(
    cell: &CellMessage,
    module: &Module,
    x: i64,
    y: i64,
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    connections: &[(&str, &str)],
) -> (Tree, Package) {
    let top = cell_of(
        "top",
        shapes,
        vec![placed("X1", &cell.name, x, y, 0, false)],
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
                vec![instance_of("X1", &module.name, connections)],
                Vec::new(),
            ),
        ],
        top: "top".to_string(),
        ..Default::default()
    };
    (tree, package)
}

/// What the report measures of the pair placed at X1 in `tree`, given its
/// own test's evidence, and of the same tree where no test checks it: each
/// rule's facts and whether its shortfall is the pair's, then each rule's
/// facts alone.
fn inherited_and_measured(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
) -> (Vec<(Facts, bool)>, Vec<Facts>, Imported) {
    let scope = scope_of(
        tree,
        &[("top", Some("top"), &["pair"]), ("pair", Some("pair"), &[])],
    );
    let own = evidence_of(tree, package, pdk, None, &scope, "pair", Vec::new());
    let found = measured_of(
        tree,
        package,
        pdk,
        None,
        scoped(&scope, "top", vec![own.clone()]),
    );
    let inherited = (group_of(&found, "X1", &["M0", "M1"]).rules.iter())
        .map(|r| (facts(&r.measured), r.inner))
        .collect();
    let untested = measured_of(tree, package, pdk, None, Coverage::Flat);
    let measured = (group_of(&untested, "X1", &["M0", "M1"]).rules.iter())
        .map(|r| facts(&r.measured))
        .collect();
    (inherited, measured, own)
}

/// The facts of `rule` among `found`'s, `rules` the rules asked in order.
fn fact_of<'f, T>(found: &'f [T], rules: &[&str], rule: &str) -> &'f T {
    let at = (rules.iter().position(|r| *r == rule)).unwrap_or_else(|| panic!("no {rule}"));
    &found[at]
}

/// A pair whose diffusion lengths are equal by themselves: a parent's
/// diffusion that continues M0's source run from X1's box makes M0's run
/// longer, and a second piece that continues the first, clear of the box,
/// longer still, the parent's shortfall each time, as where no test checks
/// the pair; the second piece alone, which touches nothing of the pair's,
/// leaves the pair's own measurement.
#[test]
fn a_parent_s_diffusion_continues_a_placed_run_beyond_its_box() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let asked = [G::UNIT_DEVICES, G::EQUAL_DIFFUSION_LENGTHS, G::END_DUMMIES];
    let words = ["unit_devices", "equal_diffusion_lengths", "end_dummies"];
    let (cell, module) = pair_asking(&cut, &asked);
    // X1's box starts at x = -100, its implant's edge; M0's source run at 0.
    let near = shape_msg("diff", "p", -500, 0, 0, 1000);
    let beyond = shape_msg("diff", "p", -1000, 0, -500, 1000);
    let mut lengths = Vec::new();
    for (case, shapes) in [
        ("none", vec![]),
        ("near", vec![near.clone()]),
        ("both", vec![near.clone(), beyond.clone()]),
        ("beyond", vec![beyond.clone()]),
    ] {
        let (tree, package) = placed_once(&cell, &module, 0, 0, shapes, &[]);
        let (inherited, measured, _) = inherited_and_measured(&tree, &package, &pdk);
        let facts_only: Vec<Facts> = inherited.iter().map(|(f, _)| f.clone()).collect();
        assert_eq!(facts_only, measured, "{case}");
        let (lengths_found, inner) = fact_of(&inherited, &words, "equal_diffusion_lengths");
        lengths.push((f64::from_bits(lengths_found.0), lengths_found.2, *inner));
    }
    let [none, near, both, beyond] = lengths[..] else {
        panic!("four cases")
    };
    assert_eq!(none, (0.0, true, false));
    assert_eq!(beyond, none);
    assert!(0.0 < near.0 && near.0 < both.0, "{near:?} {both:?}");
    assert_eq!((near.1, near.2), (false, false));
    assert_eq!((both.1, both.2), (false, false));
}

/// A pair whose drains have no contact, M1's beside diffusion of a port
/// `e` that does: by itself, or with `d1` and `e` on two nets of the
/// parent's, M1's drain is contactless as M0's is, and the contacts stand
/// alike; with `d1` and `e` joined to one net of the parent's, the two
/// diffusions are one same-net run, M1's drain counts e's contact, and the
/// count apart is the parent's shortfall, as where no test checks the pair.
#[test]
fn a_parent_joining_two_ports_joins_their_diffusion_for_the_contacts() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let words = ["unit_devices", "same_contact_positions"];
    let (mut cell, mut module) = pair_asking(&cut, &[G::UNIT_DEVICES, G::SAME_CONTACT_POSITIONS]);
    let x = 3_000;
    geometry_of(&mut cell).shapes.extend([
        shape_msg("diff", "e", x + 1280, 0, x + 1780, 1000),
        shape_msg(&cut, "e", x + 1420, 390, x + 1640, 610),
        shape_msg("nplus", "", x + 1280, -100, x + 1880, 1100),
    ]);
    module.ports = ports_of(&["d1", "e"]);
    netlist_of(&mut module).nets.push("e".to_string());
    for (case, d1, e, count, passed) in
        [("apart", "n1", "n2", 0, true), ("tied", "n", "n", 1, false)]
    {
        let (tree, package) =
            placed_once(&cell, &module, 0, 0, Vec::new(), &[("d1", d1), ("e", e)]);
        let (inherited, measured, own) = inherited_and_measured(&tree, &package, &pdk);
        let theirs = evidence_rule(&own, "", &["M0", "M1"], "same_contact_positions");
        assert!(theirs.passed, "{case}");
        let their_count = (theirs.parts.iter()).find(|p| p.name == "count");
        assert_eq!(
            their_count.and_then(|p| p.amount.clone()),
            Some(matching_part::Amount::IntValue(0)),
            "{case}"
        );
        let facts_only: Vec<Facts> = inherited.iter().map(|(f, _)| f.clone()).collect();
        assert_eq!(facts_only, measured, "{case}");
        let (contacts, inner) = fact_of(&inherited, &words, "same_contact_positions");
        let counted = (contacts.3.iter()).find(|(name, _)| name == "count");
        assert_eq!(
            counted.map(|(_, amount)| *amount),
            Some((false, count as u64)),
            "{case}"
        );
        assert_eq!((contacts.2, *inner), (passed, false), "{case}");
    }
}

/// A pair whose sources hold one contact and two, M1's second off its
/// gate's middle, so that the contacts' offset is a fraction of a float's
/// step at 2^60 nm, with a parent's contact over one of M1's, which adds to
/// the count apart: placed 2^60 nm from the origin, on either side, the
/// pair's rules are as the same pair's at the origin to the bit, the
/// shortfall the parent's, whether its own test's evidence is given or no
/// test checks it.
#[test]
fn a_placed_pair_s_contacts_are_the_same_2_60_nm_away() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let words = ["unit_devices", "same_contact_positions"];
    let (mut cell, module) = pair_asking(&cut, &[G::UNIT_DEVICES, G::SAME_CONTACT_POSITIONS]);
    geometry_of(&mut cell)
        .shapes
        .push(shape_msg(&cut, "s", 3_140, 690, 3_360, 910));
    let far = 1i64 << 60;
    let mut found = Vec::new();
    for (x, y) in [(0, 0), (far, far), (-far, far)] {
        let over = shape_msg(&cut, "s", x + 3_140, y + 390, x + 3_360, y + 610);
        let (tree, package) = placed_once(&cell, &module, x, y, vec![over], &[]);
        let (inherited, measured, _) = inherited_and_measured(&tree, &package, &pdk);
        let (contacts, inner) = fact_of(&inherited, &words, "same_contact_positions");
        let counted = (contacts.3.iter()).find(|(name, _)| name == "count");
        assert_eq!(
            counted.map(|(_, amount)| *amount),
            Some((false, 2)),
            "({x}, {y})"
        );
        assert_eq!((contacts.2, *inner), (false, false), "({x}, {y})");
        let facts_only: Vec<Facts> = inherited.iter().map(|(f, _)| f.clone()).collect();
        assert_eq!(facts_only, measured, "({x}, {y})");
        assert_eq!(f64::from_bits(contacts.0), 0.15, "({x}, {y})");
        found.push(inherited);
    }
    for moved in &found[1..] {
        assert_eq!(moved, &found[0]);
    }
}
