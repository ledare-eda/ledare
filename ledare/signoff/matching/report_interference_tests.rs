// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A verified placement that its parent's shapes reach in several ways at
//! once, and a parent's dummies inside its array
//! (proposals/done/hierarchical_matching.md, "Verification"): what each rule of
//! its groups is, measured again or inherited, and whose shortfall it is,
//! as the report measures every verified placement now, so that a report
//! that measures again only what the trigger facts reopen keeps these
//! results.

use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::match_group;
use geometry::Rect;
use matching_surroundings::{Interference, Surroundings};

use super::frames::{
    Facts, evidence_facts, evidence_of, facts, geometry_of, group, group_of, measured_of,
    netlist_of, placed, rule_in, scope_of, scoped,
};
use super::*;

/// `shape` of a block's own coordinates where `at` places the block in
/// its parent.
fn placed_by(at: &Transform, shape: Shape) -> Shape {
    let r = shape.rect.as_option().expect("a rectangle");
    let moved = at.rect(&Rect::new(r.x0, r.y0, r.x1, r.y1));
    shape_msg(
        &shape.layer,
        &shape.net,
        moved.x0,
        moved.y0,
        moved.x1,
        moved.y1,
    )
}

/// The top's trigger facts of its instance X1, its only one, and X1's box
/// in the top, `B_H`.
fn reach_of_x1(tree: &Tree, package: &Package, pdk: &Pdk) -> (Interference, Rect) {
    let modules: HashMap<&str, &Module> = (package.modules.iter())
        .map(|m| (m.name.as_str(), m))
        .collect();
    let layout = pdk.layout.as_option().expect("layout rules");
    let surroundings = Surroundings::new(tree, &modules, layout).expect("surroundings");
    let boxed = surroundings.bounds().placed(0).expect("a box");
    (surroundings.of(0), boxed)
}

/// `amp`: `leaf_drawn`'s pair, M1 3 um from M0, M0's drain its port d0,
/// and two resistors' strips beside it, R1 at x = 10 um and R2 at 12 um,
/// 1 um apart, R2's the right edge of its box. The pair's group asks for
/// rules of each kind: intrinsic, of its surroundings and of its
/// diffusion; the strips' for their end dummies, which fall short on each
/// strip's bare outer side.
fn amp(pdk: &Pdk, cut: &str) -> (CellMessage, Module) {
    use match_group::Geometry as G;
    let (mut cell, mut module) = leaf_drawn(cut, "amp", 3_000);
    let geometry = geometry_of(&mut cell);
    geometry
        .shapes
        .extend(resistor_shapes(pdk, 10_000, "a1", "b1"));
    geometry
        .shapes
        .extend(resistor_shapes(pdk, 12_000, "a2", "b2"));
    module.ports = ports_of(&["d0"]);
    let netlist = netlist_of(&mut module);
    netlist
        .nets
        .extend(["a1", "b1", "a2", "b2", "vss"].map(String::from));
    netlist.devices.extend([
        resistor_dev(pdk, "R1", "a1", "b1"),
        resistor_dev(pdk, "R2", "a2", "b2"),
    ]);
    netlist.intents = vec![
        group(
            &["M0", "M1"],
            &[
                G::UNIT_DEVICES,
                G::GATE_DIRECTION,
                G::COMPACT_PLACEMENT,
                G::NO_UNRELATED_CONDUCTORS,
                G::END_DUMMIES,
                G::EQUAL_DIFFUSION_LENGTHS,
                G::SAME_CONTACT_POSITIONS,
            ],
        ),
        group(&["R1", "R2"], &[G::UNIT_DEVICES, G::END_DUMMIES]),
    ];
    (cell, module)
}

/// A parent that places `amp` turned a quarter, as X1, and draws, in X1's
/// own coordinates, its transistor MP between M0 and M1, its source on M0's
/// drain's diffusion, which it joins, its gate's m2 over M1's gate, and its
/// resistor RP's strip 1 um right of R2, beyond X1's box. Every trigger of
/// the array opens at once: MP's diffusion and gate meet the box
/// (`device_overlap`, `active_fallback`), they and the m2 lie over and
/// under it (`under_or_alias`), and RP doesn't meet it. The intrinsic
/// rules are the block's own; MP's finger in the array, which the
/// compactness counts, and its m2 over M1's gate, which no unrelated
/// conductors counts, the parent's shortfalls, measured along X1's axes as
/// a full measurement of the top finds them; the joined diffusion's
/// lengths the parent's shortfall and the end dummies, which MP doesn't
/// heal, the block's, as a full measurement finds them too; and RP, which
/// heals R2's end dummy in a full measurement, doesn't heal it here.
#[test]
fn a_parent_transistor_in_a_turned_block_s_array_reopens_each_kind_of_rule() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = amp(&pdk, &cut);
    let at = Transform::checked(60_000, 20_000, 90, false).unwrap();
    let mut own = vec![
        shape_msg("diff", "n0", 1_280, 0, 1_500, 1_000),
        shape_msg("diff", "", 1_500, 0, 1_780, 1_000),
        shape_msg("diff", "pd", 1_780, 0, 2_280, 1_000),
        shape_msg("poly", "pg", 1_500, -300, 1_780, 1_300),
        shape_msg("nplus", "", 1_180, -100, 2_380, 1_100),
        shape_msg("m2", "pg", 3_400, 300, 3_880, 700),
    ];
    own.extend(resistor_shapes(&pdk, 14_000, "p1", "p2"));
    let top = cell_of(
        "top",
        own.into_iter().map(|s| placed_by(&at, s)).collect(),
        vec![placed("X1", "amp", at.x, at.y, at.rotation, false)],
        Vec::new(),
    );
    let tree = tree_of(vec![cell, top]);
    let package = Package {
        modules: vec![
            module,
            module_of(
                "top",
                &[],
                vec![
                    mosfet_dev("MP", "pg", "n0", "pd", false, 1),
                    resistor_dev(&pdk, "RP", "p1", "p2"),
                ],
                vec![instance_of("X1", "amp", &[("d0", "n0")])],
                Vec::new(),
            ),
        ],
        top: "top".to_string(),
        ..Default::default()
    };

    let (reached, boxed) = reach_of_x1(&tree, &package, &pdk);
    assert!(reached.device_overlap);
    assert!(reached.active_fallback(false));
    assert!(reached.under_or_alias(false));
    assert!(!reached.aliased);
    let strip = placed_by(&at, resistor_shapes(&pdk, 14_000, "p1", "p2").remove(0));
    let strip = strip.rect.as_option().unwrap();
    assert!(!boxed.meets(&Rect::new(strip.x0, strip.y0, strip.x1, strip.y1)));

    let scope = scope_of(
        &tree,
        &[("top", Some("top"), &["amp"]), ("amp", Some("amp"), &[])],
    );
    let theirs = evidence_of(&tree, &package, &pdk, None, &scope, "amp", Vec::new());
    let found = measured_of(
        &tree,
        &package,
        &pdk,
        None,
        scoped(&scope, "top", vec![theirs.clone()]),
    );
    let flat = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
    let block = |members: &[&str], rule: &str| -> Facts {
        evidence_facts(evidence_rule(&theirs, "", members, rule), "X1")
    };
    let pair = group_of(&found, "X1", &["M0", "M1"]);
    assert_eq!(pair.frame, "X1");
    let mut names: Vec<_> = pair
        .rules
        .iter()
        .map(|r| r.measured.rule.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "compact_placement",
            "end_dummies",
            "equal_diffusion_lengths",
            "gate_direction",
            "no_unrelated_conductors",
            "same_contact_positions",
            "unit_devices",
        ]
    );
    for rule in &pair.rules {
        let word = rule.measured.rule.as_str();
        let theirs = block(&["M0", "M1"], word);
        // Inherited, measured along X1's axes or where the top places it,
        // each rule is what a full measurement of the top finds.
        let full = rule_in(group_of(&flat, "X1", &["M0", "M1"]), word);
        assert_eq!(facts(&rule.measured), facts(&full.measured), "{word}");
        // The block's own measurement passes every rule but the end
        // dummies, which the parent's finger doesn't heal: it stays the
        // block's, and every other shortfall is the parent's.
        assert_eq!(theirs.2, word != "end_dummies", "{word}");
        let short = !rule.measured.passed;
        assert_eq!(rule.inner, short && word == "end_dummies", "{word}");
        if matches!(
            word,
            "unit_devices" | "gate_direction" | "end_dummies" | "same_contact_positions"
        ) {
            assert_eq!(facts(&rule.measured), theirs, "{word}");
        }
    }
    assert_eq!(rule_in(pair, "gate_direction").axes, "X1");
    let unrelated = &rule_in(pair, "no_unrelated_conductors").measured;
    assert_eq!(unrelated.crossings, [(String::new(), 40.0)]);
    assert_eq!(unrelated.detail, "40 % of M1's gate area under m2 of pg");
    let compact = &rule_in(pair, "compact_placement").measured;
    assert!(
        compact
            .detail
            .starts_with("MP's fingers in the group's array"),
        "{}",
        compact.detail
    );
    let report = found.report();
    assert_eq!(
        shortfalls(&report, "X1/M0+M1"),
        [
            ("compact_placement".to_string(), false),
            ("no_unrelated_conductors".to_string(), false),
            ("end_dummies".to_string(), true),
            ("equal_diffusion_lengths".to_string(), false),
        ]
    );
    // RP heals R2's end dummy only where a full measurement reads the top
    // as one cell.
    let dummies = rule_in(group_of(&found, "X1", &["R1", "R2"]), "end_dummies");
    assert_eq!(
        facts(&dummies.measured),
        block(&["R1", "R2"], "end_dummies")
    );
    assert_eq!((dummies.measured.value, dummies.inner), (2.0, true));
    let full = rule_in(group_of(&flat, "X1", &["R1", "R2"]), "end_dummies");
    assert_eq!((full.measured.value, full.measured.passed), (1.0, false));
}

/// How a parent's transistor between a placed pair's M0 and M1 is
/// drawn: a dummy that its cell reports (`Geometry.dummies`), a dummy of
/// its schematic, its source on its drain and its gate on its bulk, or a
/// transistor of its circuit.
#[derive(Clone, Copy, Debug)]
enum Between {
    CellDummy,
    SchematicDummy,
    Transistor,
}

/// A parent dummy in a block's array is no other device to its
/// compactness, whether its cell reports it or its schematic ties it off,
/// though its shapes meet the block's box (`device_overlap`,
/// `active_fallback`); a transistor of the parent's circuit drawn there is
/// one, the parent's shortfall. The block, `leaf_drawn`'s pair, M1 3 um
/// from M0, is turned by 270 degrees; the parent's finger stands between
/// them, its diffusion apart from theirs.
#[test]
fn a_parent_s_dummies_in_a_turned_block_s_array_are_no_other_devices() {
    use match_group::Geometry as G;
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, mut module) = leaf_drawn(&cut, "pair", 3_000);
    netlist_of(&mut module).intents = vec![group(
        &["M0", "M1"],
        &[G::UNIT_DEVICES, G::COMPACT_PLACEMENT],
    )];
    let at = Transform::checked(-40_000, 15_000, 270, false).unwrap();
    for between in [
        Between::CellDummy,
        Between::SchematicDummy,
        Between::Transistor,
    ] {
        let case = format!("{between:?}");
        let (device, g, s, d) = match between {
            Between::CellDummy => ("MD", "gd", "sd", "sd"),
            Between::SchematicDummy => ("MD", "b", "dum", "dum"),
            Between::Transistor => ("MN", "gn", "x", "y"),
        };
        let finger = mosfet_dev(device, g, s, d, false, 1);
        let shapes = [
            shape_msg("diff", s, 1_700, 0, 1_900, 1_000),
            shape_msg("diff", "", 1_900, 0, 2_180, 1_000),
            shape_msg("diff", d, 2_180, 0, 2_380, 1_000),
            shape_msg("poly", g, 1_900, -300, 2_180, 1_300),
            shape_msg("nplus", "", 1_600, -100, 2_480, 1_100),
        ];
        let mut top = cell_of(
            "top",
            shapes.into_iter().map(|s| placed_by(&at, s)).collect(),
            vec![placed("X1", "pair", at.x, at.y, at.rotation, false)],
            Vec::new(),
        );
        let devices = match between {
            Between::CellDummy => {
                geometry_of(&mut top).dummies = vec![finger];
                Vec::new()
            }
            Between::SchematicDummy | Between::Transistor => vec![finger],
        };
        let tree = tree_of(vec![cell.clone(), top]);
        let package = Package {
            modules: vec![
                module.clone(),
                module_of(
                    "top",
                    &[],
                    devices,
                    vec![instance_of("X1", "pair", &[])],
                    Vec::new(),
                ),
            ],
            top: "top".to_string(),
            ..Default::default()
        };
        let (reached, _) = reach_of_x1(&tree, &package, &pdk);
        assert!(reached.device_overlap && reached.active, "{case}");
        let scope = scope_of(
            &tree,
            &[("top", Some("top"), &["pair"]), ("pair", Some("pair"), &[])],
        );
        let own = evidence_of(&tree, &package, &pdk, None, &scope, "pair", Vec::new());
        let theirs = evidence_facts(
            evidence_rule(&own, "", &["M0", "M1"], "compact_placement"),
            "X1",
        );
        assert!(theirs.2, "{case}");
        let found = measured_of(
            &tree,
            &package,
            &pdk,
            None,
            scoped(&scope, "top", vec![own]),
        );
        let compact = rule_in(group_of(&found, "X1", &["M0", "M1"]), "compact_placement");
        let flat = measured_of(&tree, &package, &pdk, None, Coverage::Flat);
        let full = rule_in(group_of(&flat, "X1", &["M0", "M1"]), "compact_placement");
        assert_eq!(facts(&compact.measured), facts(&full.measured), "{case}");
        assert!(!compact.inner, "{case}");
        match between {
            Between::CellDummy | Between::SchematicDummy => {
                assert_eq!(facts(&compact.measured), theirs, "{case}");
            }
            Between::Transistor => {
                assert!(!compact.measured.passed, "{case}");
                assert!(
                    compact
                        .measured
                        .detail
                        .starts_with("MN's fingers in the group's array"),
                    "{case}: {}",
                    compact.measured.detail
                );
            }
        }
    }
}
