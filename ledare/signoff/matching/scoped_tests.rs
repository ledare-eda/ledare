// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The scoped evaluation (scoped.rs) held to the reference evaluator
//! (`reference_measurement`), which reads the whole parent, measures again
//! every rule that a placement's surroundings can change and makes every
//! child's measurement again: the same semantics, every value, verdict,
//! part, crossing, error and owner, under every turn and mirror; and, case
//! by case, each fact of the trigger table, the metal over each group's own
//! array, the work done and the devices recognised.

use match_group::Geometry as G;

use super::*;

/// The rules whose words name the cell's nets or devices beside the
/// members, which a rule taken from a block's own measurement says in the
/// block's names, and the reference, measuring it again, in the parent's.
const NAMING: [&str; 3] = [
    "no_unrelated_conductors",
    "compact_placement",
    "equal_wiring",
];

/// `found`'s semantics: all but each rule's namespace and the words of the
/// rules that name the cell's nets or devices.
fn semantics(found: &Measurement) -> Measurement {
    let mut found = found.clone();
    for group in &mut found.groups {
        for rule in &mut group.rules {
            rule.measured.namespace.clear();
            if NAMING.contains(&rule.measured.rule.as_str()) {
                rule.measured.detail.clear();
            }
        }
    }
    found
}

/// What the report measures of `tree` and `package` in `scope`, its target
/// `top`, given the children's evidence `evidence`, and what it counted;
/// the report without the evidence, each child's measurement made again;
/// and the reference's.
#[allow(clippy::type_complexity)]
fn three_ways(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    scope: &Scope,
    evidence: Vec<Imported>,
) -> (
    Result<Measurement, String>,
    ReportStats,
    Result<Measurement, String>,
    Result<Measurement, String>,
) {
    let given = |evidence: Vec<Imported>| Given {
        package,
        pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        foreign: None,
        coverage: scoped(scope, "top", evidence),
    };
    let poly = || Ok(Some(10.0));
    REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
    let found = measurement(tree, &given(evidence), None, poly);
    let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
    let again = measurement(tree, &given(Vec::new()), None, poly);
    let whole = reference_measurement(tree, &given(Vec::new()), None, poly);
    (found, stats, again, whole)
}

/// That the report and the reference agree: in every field, of a report
/// that failed, else in their semantics.
fn agree(found: &Result<Measurement, String>, whole: &Result<Measurement, String>, case: &str) {
    match (found, whole) {
        (Ok(found), Ok(whole)) => assert_eq!(semantics(found), semantics(whole), "{case}"),
        _ => assert_eq!(found, whole, "{case}"),
    }
}

/// `plates`, a staggered array of three 5 um MIM plates, C1's at (0, 0)
/// and (0, 12 um) and C2's at (6 um, 6 um), whose group asks for the rules
/// that a parent's metal and devices change.
fn plates() -> (CellMessage, Module) {
    let mut shapes = plate("top", "b1", 0, 0, 5_000, 5_000);
    shapes.extend(plate("top", "b1", 0, 12_000, 5_000, 5_000));
    shapes.extend(plate("top", "b2", 6_000, 6_000, 5_000, 5_000));
    let cell = cell_of("plates", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "plates",
        &["top", "b1", "b2"],
        vec![
            mim("C1", "top", "b1", 5_000, 5_000, 2),
            mim("C2", "top", "b2", 5_000, 5_000, 1),
        ],
        Vec::new(),
        vec![group(
            &["C1", "C2"],
            &[
                G::UNIT_DEVICES,
                G::COMPACT_PLACEMENT,
                G::END_DUMMIES,
                G::EQUAL_METAL_COVERAGE,
                G::NO_UNRELATED_CONDUCTORS,
            ],
        )],
    );
    (cell, module)
}

/// `strips`, two resistors' strips side by side, 1 um apart, whose group
/// asks for the rules that a parent's metal and devices change.
fn strips(pdk: &Pdk) -> (CellMessage, Module) {
    let mut shapes = resistor_shapes(pdk, 0, "a1", "b1");
    shapes.extend(resistor_shapes(pdk, 2_000, "a2", "b2"));
    let cell = cell_of("strips", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "strips",
        &["a1", "b1", "a2", "b2", "vss"],
        vec![
            resistor_dev(pdk, "R1", "a1", "b1"),
            resistor_dev(pdk, "R2", "a2", "b2"),
        ],
        Vec::new(),
        vec![group(
            &["R1", "R2"],
            &[
                G::UNIT_DEVICES,
                G::END_DUMMIES,
                G::COMPACT_PLACEMENT,
                G::EQUAL_METAL_COVERAGE,
                G::NO_UNRELATED_CONDUCTORS,
            ],
        )],
    );
    (cell, module)
}

/// `helper`, a pair of the parent's own code, which no test checks, so that
/// the parent reads itself whole for it; where `broken`, M0's gate is of no
/// MOSFET of its module, which the reading refuses.
fn helper(cut: &str, broken: bool) -> (CellMessage, Module) {
    let (mut cell, mut module) = leaf_drawn(cut, "helper", 3_000);
    if broken {
        for shape in &mut geometry_of(&mut cell).shapes {
            if shape.layer == "poly" && shape.net == "g0" {
                shape.net = "g9".to_string();
            }
        }
    }
    netlist_of(&mut module).intents = vec![group(
        &["M0", "M1"],
        &[
            G::UNIT_DEVICES,
            G::PROXIMITY,
            G::EQUAL_METAL_COVERAGE,
            G::NO_UNRELATED_CONDUCTORS,
            G::COMPACT_PLACEMENT,
        ],
    )];
    (cell, module)
}

/// A transistor of the parent's own, `MT`, its channel's lower left at
/// (x, y), and its device.
fn own_transistor(x: i64, y: i64) -> (Vec<cell_rust_proto::ledare::Shape>, Device) {
    let shapes = vec![
        shape_msg("diff", "st", x - 500, y, x, y + 1000),
        shape_msg("diff", "", x, y, x + 280, y + 1000),
        shape_msg("diff", "dt", x + 280, y, x + 780, y + 1000),
        shape_msg("poly", "gt", x, y - 300, x + 280, y + 1300),
        shape_msg("nplus", "", x - 600, y - 100, x + 880, y + 1100),
    ];
    (shapes, mosfet_dev("MT", "gt", "st", "dt", false, 1))
}

/// A seeded generator of numbers.
struct Seeded(u64);

impl Seeded {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// A number in `low..high`.
    fn within(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() % (high - low) as u64) as i64
    }

    fn chance(&mut self, of: u64) -> bool {
        self.next().is_multiple_of(of)
    }
}

/// What the seeded parents covered.
#[derive(Debug, Default)]
struct Covered {
    /// Each rule of a verified placement's group measured again, and
    /// taken from the block's own measurement, by its name.
    reopened: HashMap<String, usize>,
    inherited: HashMap<String, usize>,
    /// The rules measured again that the parent's shapes made fall
    /// further short: the parent's shortfalls.
    worsened: usize,
    turned: usize,
    mirrored: usize,
    untouched: usize,
    unread: usize,
    wholes: usize,
    errors: usize,
    crossings: usize,
}

/// Seeded parents that place a transistor pair, MIM plates and resistor
/// strips, each turned and mirrored every way, near one another or apart,
/// their ports joined or not, under the parent's metal, beside its n-wells,
/// its own transistor and MIM plate, and a pair of its own code, broken or
/// not: the report, given each child's evidence or making it again, has
/// the reference's semantics, every value, verdict, part, crossing, error
/// and owner; it reads the parent whole only for a group of its own code
/// or a placement's transistors' runs and contacts, and nothing where
/// nothing reaches a placement.
#[test]
fn the_scoped_report_has_the_reference_s_semantics_on_seeded_parents() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let kinds: [(CellMessage, Module); 3] = [every_rule(&cut), plates(), strips(&pdk)];
    let names: Vec<String> = kinds.iter().map(|(cell, _)| cell.name.clone()).collect();
    let mut seeded = Seeded(0x9e37_79b9_7f4a_7c15);
    let mut covered = Covered::default();
    for seed in 0..150 {
        let count = seeded.within(1, 4) as usize;
        let mut placements = Vec::new();
        let mut instances = Vec::new();
        let mut cells: Vec<CellMessage> = Vec::new();
        let mut modules: Vec<Module> = Vec::new();
        let mut used: Vec<usize> = Vec::new();
        let mut places: Vec<(i64, i64)> = Vec::new();
        for k in 0..count {
            let kind = seeded.within(0, 3) as usize;
            let (rotation, mirror) = TURNS[seeded.within(0, 8) as usize];
            let (x, y) = (
                k as i64 * 30_000 + seeded.within(-15_000, 15_000),
                seeded.within(-15_000, 15_000),
            );
            covered.turned += usize::from(matches!(rotation, 90 | 270));
            covered.mirrored += usize::from(mirror);
            let name = format!("X{k}");
            placements.push(placed(&name, &names[kind], x, y, rotation, mirror));
            places.push((x, y));
            let joined = seeded.chance(4);
            let connections: Vec<(String, String)> = match kind {
                0 => {
                    let s = format!("s{k}");
                    let x = if joined { s.clone() } else { format!("x{k}") };
                    vec![("s".into(), s), ("x".into(), x), ("b".into(), "vss".into())]
                }
                1 => {
                    let b1 = format!("b{k}");
                    let b2 = if joined { b1.clone() } else { format!("c{k}") };
                    vec![
                        ("top".into(), format!("t{k}")),
                        ("b1".into(), b1),
                        ("b2".into(), b2),
                    ]
                }
                _ => {
                    let a1 = format!("a{k}");
                    let a2 = if joined { a1.clone() } else { format!("e{k}") };
                    vec![
                        ("a1".into(), a1),
                        ("a2".into(), a2),
                        ("vss".into(), "vss".into()),
                    ]
                }
            };
            let connections: Vec<(&str, &str)> = (connections.iter())
                .map(|(port, net)| (port.as_str(), net.as_str()))
                .collect();
            instances.push(instance_of(&name, &names[kind], &connections));
            if !used.contains(&kind) {
                used.push(kind);
                cells.push(kinds[kind].0.clone());
                modules.push(kinds[kind].1.clone());
            }
        }
        // The parent's own shapes and devices, near a placement.
        let mut shapes = Vec::new();
        let mut devices = Vec::new();
        let near = |seeded: &mut Seeded, reach: i64| {
            let (x, y) = places[seeded.within(0, count as i64) as usize];
            (
                x + seeded.within(-reach, reach),
                y + seeded.within(-reach, reach),
            )
        };
        for _ in 0..seeded.within(0, 4) {
            // Over a placement's array, or near it.
            let reach = if seeded.chance(2) { 4_000 } else { 15_000 };
            let (x, y) = near(&mut seeded, reach);
            let (w, h) = (seeded.within(300, 8_000), seeded.within(300, 8_000));
            // Not m4, on which the parent's own MIM plate has its bottom
            // plate, which a wire would make no capacitor's.
            let layer = ["m1", "m2", "m3", "m5"][seeded.within(0, 4) as usize];
            let net = if seeded.chance(3) { "s0" } else { "agg" };
            shapes.push(shape_msg(layer, net, x, y, x + w, y + h));
        }
        if seeded.chance(2) {
            let (x, y) = near(&mut seeded, 35_000);
            let (w, h) = (seeded.within(2_000, 10_000), seeded.within(2_000, 10_000));
            shapes.push(shape_msg("nwell", "", x, y, x + w, y + h));
        }
        if seeded.chance(3) {
            let (x, y) = near(&mut seeded, 20_000);
            let (drawn, device) = own_transistor(x, y);
            shapes.extend(drawn);
            devices.push(device);
        }
        if seeded.chance(2) {
            let reach = if seeded.chance(2) { 3_000 } else { 20_000 };
            let (x, y) = near(&mut seeded, reach);
            shapes.extend(plate("ta", "tb", x, y, 4_000, 4_000));
            devices.push(mim("CT", "ta", "tb", 4_000, 4_000, 1));
        }
        // A pair of the parent's own code, broken on some seeds.
        let with_helper = seeded.chance(4);
        let broken = with_helper && seeded.chance(2);
        if with_helper {
            let (x, y) = near(&mut seeded, 25_000);
            let (cell, module) = helper(&cut, broken);
            cells.push(cell);
            modules.push(module);
            placements.push(placed("XU", "helper", x, y, 0, false));
            instances.push(instance_of("XU", "helper", &[("s", "s0")]));
        }
        cells.push(cell_of("top", shapes, placements, Vec::new()));
        modules.push(module_of("top", &[], devices, instances, Vec::new()));
        let tree = tree_of(cells);
        let package = Package {
            modules,
            top: "top".to_string(),
            ..Default::default()
        };
        let children: Vec<&str> = used.iter().map(|&k| names[k].as_str()).collect();
        let mut targets: Vec<(&str, Option<&str>, &[&str])> =
            vec![("top", Some("top"), children.as_slice())];
        for child in &children {
            targets.push((child, Some(child), &[]));
        }
        let scope = scope_of(&tree, &targets);
        let evidence: Vec<Imported> = (children.iter())
            .map(|child| evidence_of(&tree, &package, &pdk, None, &scope, child, Vec::new()))
            .collect();
        let (found, stats, again, whole) = three_ways(&tree, &package, &pdk, &scope, evidence);
        let case = format!("seed {seed}");
        assert_eq!(
            found, again,
            "{case}: the children's measurements made again"
        );
        agree(&found, &whole, &case);
        if stats.wholes > 0 {
            // The broken pair of the parent's own code beside a placement
            // whose devices a rule reads: read whole, the reference's
            // error.
            assert!(broken, "{case}");
            covered.wholes += 1;
        } else if !with_helper && stats.fallbacks == 0 {
            // Nothing measured in full: no cell read whole.
            assert_eq!(stats.reads, 0, "{case}");
        }
        covered.untouched += stats.untouched;
        let Ok(found) = found else {
            covered.errors += 1;
            continue;
        };
        if !found.error.is_empty() {
            covered.errors += 1;
            continue;
        }
        let whole = whole.expect("the reference's");
        for (group, theirs) in found.groups.iter().zip(&whole.groups) {
            if group.frame.is_empty() {
                continue;
            }
            for (rule, reference) in group.rules.iter().zip(&theirs.rules) {
                let word = rule.measured.rule.clone();
                let devices = measured_devices(kind_of_module(&group.module));
                if reuse::reach_of_rule(&word, devices) == reuse::Reach::Nothing {
                    continue;
                }
                if rule.measured.namespace.is_empty() {
                    *covered.reopened.entry(word).or_default() += 1;
                    covered.worsened += usize::from(!rule.measured.passed && !rule.inner);
                    covered.crossings += usize::from(!rule.measured.crossings.is_empty());
                } else {
                    // Taken as it stands where the reference measured it
                    // again, in the parent's names.
                    assert!(reference.measured.namespace.is_empty(), "{case}: {word}");
                    *covered.inherited.entry(word).or_default() += 1;
                }
            }
        }
        covered.unread += usize::from(stats.canonical.is_empty() && stats.reads == 0);
    }
    let at_least = |found: &HashMap<String, usize>, word: &str, least: usize| {
        let count = found.get(word).copied().unwrap_or(0);
        assert!(count >= least, "{word}: {count} of {least}; {covered:?}");
    };
    for (word, reopened, inherited) in [
        ("equal_metal_coverage", 20, 20),
        ("no_mim_above", 3, 20),
        ("no_unrelated_conductors", 20, 20),
        ("equal_well_edges", 3, 20),
        ("same_well", 3, 20),
        ("compact_placement", 10, 20),
        ("end_dummies", 10, 20),
        ("equal_diffusion_lengths", 2, 10),
        ("same_contact_positions", 2, 10),
    ] {
        at_least(&covered.reopened, word, reopened);
        at_least(&covered.inherited, word, inherited);
    }
    assert!(covered.worsened >= 10, "{covered:?}");
    assert!(covered.crossings >= 10, "{covered:?}");
    assert!(
        covered.turned >= 60 && covered.mirrored >= 60,
        "{covered:?}"
    );
    assert!(covered.untouched >= 40, "{covered:?}");
    assert!(covered.unread >= 10, "{covered:?}");
    assert!(covered.errors >= 5 && covered.wholes >= 1, "{covered:?}");
}

/// The kind of the devices of the seeded children's module `module`.
fn kind_of_module(module: &str) -> &'static str {
    match module {
        "plates" => "capacitor",
        "strips" => "resistor",
        _ => "mosfet",
    }
}

/// A parent `top` that places `cell`, a block of `module`, once, as X1,
/// unturned at the origin, its ports on `connections`, with `shapes` and
/// `devices` of its own and `others`, more cells and modules placed by
/// `placements` and `instances`.
#[allow(clippy::too_many_arguments)]
fn around(
    cell: &CellMessage,
    module: &Module,
    connections: &[(&str, &str)],
    shapes: Vec<cell_rust_proto::ledare::Shape>,
    devices: Vec<Device>,
    others: Vec<(CellMessage, Module)>,
    placements: Vec<Placement>,
    instances: Vec<circuit_rust_proto::ledare::Instance>,
) -> (Tree, Package) {
    let mut cells = vec![cell.clone()];
    let mut modules = vec![module.clone()];
    for (cell, module) in others {
        cells.push(cell);
        modules.push(module);
    }
    let mut placements = placements;
    placements.insert(0, placed("X1", &cell.name, 0, 0, 0, false));
    let mut instances = instances;
    instances.insert(0, instance_of("X1", &module.name, connections));
    cells.push(cell_of("top", shapes, placements, Vec::new()));
    modules.push(module_of("top", &[], devices, instances, Vec::new()));
    let package = Package {
        modules,
        top: "top".to_string(),
        ..Default::default()
    };
    (tree_of(cells), package)
}

/// The three ways of `tree`, its target `top` placing the targets
/// `children` directly, each given its own evidence where `measured`.
#[allow(clippy::type_complexity)]
fn around_three_ways(
    tree: &Tree,
    package: &Package,
    pdk: &Pdk,
    children: &[&str],
    measured: &[&str],
) -> (
    Result<Measurement, String>,
    ReportStats,
    Result<Measurement, String>,
    Result<Measurement, String>,
) {
    let mut targets: Vec<(&str, Option<&str>, &[&str])> = vec![("top", Some("top"), children)];
    for child in children {
        targets.push((child, Some(child), &[]));
    }
    let scope = scope_of(tree, &targets);
    let evidence = (measured.iter())
        .map(|child| evidence_of(tree, package, pdk, None, &scope, child, Vec::new()))
        .collect();
    three_ways(tree, package, pdk, &scope, evidence)
}

/// Whether `found`'s rule `rule` of the group at `path` of `members` is
/// measured again here, not its block's own measurement as it stands.
fn reopened(found: &Measurement, path: &str, members: &[&str], rule: &str) -> bool {
    rule_in(group_of(found, path, members), rule)
        .measured
        .namespace
        .is_empty()
}

/// `two`, two pairs of transistors 30 um apart, M0 and M1 at x = 0 and 3
/// um, M2 and M3 at 30 and 33 um, each pair a group that asks for the rules
/// of the metal over and under it.
fn two_pairs() -> (CellMessage, Module) {
    let mut shapes = Vec::new();
    let mut devices = Vec::new();
    for (k, x) in [0, 3_000, 30_000, 33_000].into_iter().enumerate() {
        let (g, d) = (format!("g{k}"), format!("d{k}"));
        shapes.extend([
            shape_msg("diff", "s", x, 0, x + 500, 1000),
            shape_msg("diff", "", x + 500, 0, x + 780, 1000),
            shape_msg("diff", &d, x + 780, 0, x + 1280, 1000),
            shape_msg("poly", &g, x + 500, -300, x + 780, 1300),
        ]);
        devices.push(mosfet_dev(&format!("M{k}"), &g, "s", &d, false, 1));
    }
    shapes.push(shape_msg("nplus", "", -100, -100, 34_380, 1100));
    let rules = [
        G::UNIT_DEVICES,
        G::EQUAL_METAL_COVERAGE,
        G::NO_UNRELATED_CONDUCTORS,
        G::NO_MIM_ABOVE,
    ];
    let cell = cell_of("two", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "two",
        &["s"],
        devices,
        Vec::new(),
        vec![group(&["M0", "M1"], &rules), group(&["M2", "M3"], &rules)],
    );
    (cell, module)
}

/// The metal rules are decided for each group by the shapes over its own
/// array: a parent's wire over M0's gate makes the first pair's metal
/// rules its shortfalls, measured again, and leaves the second pair's its
/// block's own; a wire between the pairs, inside the block's box and over
/// neither array, leaves both, though the block is read by itself to find
/// their arrays. MIM's top plate is no wire's layer, so no MIM above is the
/// block's own throughout. The reference, measuring every rule again,
/// agrees.
#[test]
fn a_wire_over_one_group_reopens_that_group_s_metal_rules_alone() {
    let pdk = gf180_pdk();
    let (cell, module) = two_pairs();
    for (x, over_first) in [(400, true), (15_000, false)] {
        let wire = shape_msg("m2", "agg", x, -200, x + 500, 1200);
        let (tree, package) = around(
            &cell,
            &module,
            &[("s", "vss")],
            vec![wire],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["two"], &["two"]);
        let case = format!("x={x}");
        assert_eq!(found, again, "{case}");
        agree(&found, &whole, &case);
        let found = found.unwrap();
        for word in ["equal_metal_coverage", "no_unrelated_conductors"] {
            assert_eq!(
                reopened(&found, "X1", &["M0", "M1"], word),
                over_first,
                "{case}: {word}"
            );
            assert!(
                !reopened(&found, "X1", &["M2", "M3"], word),
                "{case}: {word}"
            );
            let first = rule_in(group_of(&found, "X1", &["M0", "M1"]), word);
            // The wire's shortfall is the parent's.
            assert_eq!(first.measured.passed, !over_first, "{case}: {word}");
            assert!(!first.inner, "{case}: {word}");
        }
        for members in [["M0", "M1"], ["M2", "M3"]] {
            assert!(!reopened(&found, "X1", &members, "no_mim_above"), "{case}");
        }
        assert_eq!(
            stats,
            ReportStats {
                frames: usize::from(over_first),
                placements: 1,
                untouched: usize::from(!over_first),
                canonical: vec!["two".to_string()],
                ..Default::default()
            },
            "{case}"
        );
    }
}

/// The parent joins two of the pair's ports, `x`, the net of the pair's
/// own m2 across M1's gate, and `s`, M1's source: the pair's no unrelated
/// conductors, which its own measurement finds short, is measured again,
/// and passes, the m2 now M1's own net; and, as joined nets can join the
/// diffusion that the contact positions read, the transistors' runs and
/// contacts are measured on the parent read whole. Apart, both are the
/// pair's own. The reference agrees.
#[test]
fn joined_ports_reopen_the_unrelated_conductors_and_the_active_rules() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    for joined in [true, false] {
        let x = if joined { "ps" } else { "px" };
        let (tree, package) = around(
            &cell,
            &module,
            &[("s", "ps"), ("x", x)],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["pair"], &["pair"]);
        let case = format!("joined={joined}");
        assert_eq!(found, again, "{case}");
        agree(&found, &whole, &case);
        let found = found.unwrap();
        let members = ["M0", "M1"];
        let unrelated = rule_in(group_of(&found, "X1", &members), "no_unrelated_conductors");
        assert_eq!(unrelated.measured.passed, joined, "{case}");
        for word in [
            "no_unrelated_conductors",
            "same_contact_positions",
            "equal_diffusion_lengths",
            "end_dummies",
        ] {
            assert_eq!(
                reopened(&found, "X1", &members, word),
                joined,
                "{case}: {word}"
            );
        }
        assert!(
            !reopened(&found, "X1", &members, "equal_metal_coverage"),
            "{case}"
        );
        assert_eq!(
            (stats.reads, stats.fallbacks, stats.untouched),
            (
                usize::from(joined),
                usize::from(joined),
                usize::from(!joined)
            ),
            "{case}"
        );
    }
}

/// A parent's n-well reopens the well rules where it meets the pair's box
/// grown by 20 um, at its edge too, and not 1 nm beyond; near M1's channel,
/// it adds edges that the pair's own wells don't have, and the well edges
/// fall further short, the parent's. The pair's box spans x from -4 um, its
/// own n-well's edge, to 4.38 um, M1's implant. The reference agrees.
#[test]
fn a_parent_s_n_well_within_reach_reopens_the_well_rules() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    for (x, reaches, adds) in [
        (24_380, true, false),
        (24_381, false, false),
        (5_000, true, true),
    ] {
        let well = shape_msg("nwell", "", x, 0, x + 3_000, 1_000);
        let (tree, package) = around(
            &cell,
            &module,
            &[],
            vec![well],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let (found, _, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["pair"], &["pair"]);
        let case = format!("x={x}");
        assert_eq!(found, again, "{case}");
        agree(&found, &whole, &case);
        let found = found.unwrap();
        let members = ["M0", "M1"];
        for word in ["equal_well_edges", "same_well"] {
            assert_eq!(
                reopened(&found, "X1", &members, word),
                reaches,
                "{case}: {word}"
            );
        }
        let edges = rule_in(group_of(&found, "X1", &members), "equal_well_edges");
        assert_eq!(edges.inner, !adds && !edges.measured.passed, "{case}");
    }
}

/// The pair placed twice, turned and mirrored, X1 and X2, each with the
/// parent's n-wells over M0's channel and over M1's, apart, and where
/// `bridged` a well drawn first that overlaps both: the two frames' well
/// rules are measured again on the parent's wells built once, and the
/// members lie in one connected well only through the bridge, so the same
/// well passes only where it is drawn. The reference agrees, and the pair
/// is read by itself once.
#[test]
fn repeated_frames_share_the_parent_s_wells_and_their_bridges() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    let places = [("X1", 0, 0, 90, false), ("X2", 60_000, 20_000, 270, true)];
    for bridged in [true, false] {
        let mut shapes = Vec::new();
        let mut placements = Vec::new();
        let mut instances = Vec::new();
        for (name, x, y, rotation, mirror) in places {
            let transform = geometry::Transform::checked(x, y, rotation.into(), mirror).unwrap();
            let mut wells = vec![
                geometry::Rect::new(0, -500, 1_500, 3_000),
                geometry::Rect::new(3_000, -500, 4_500, 3_000),
            ];
            if bridged {
                wells.insert(0, geometry::Rect::new(1_000, 2_500, 3_500, 3_500));
            }
            for well in wells {
                let r = transform.rect(&well);
                shapes.push(shape_msg("nwell", "", r.x0, r.y0, r.x1, r.y1));
            }
            placements.push(placed(name, "pair", x, y, rotation, mirror));
            instances.push(instance_of(name, "pair", &[]));
        }
        let tree = tree_of(vec![
            cell.clone(),
            cell_of("top", shapes, placements, Vec::new()),
        ]);
        let package = Package {
            modules: vec![
                module.clone(),
                module_of("top", &[], Vec::new(), instances, Vec::new()),
            ],
            top: "top".to_string(),
            ..Default::default()
        };
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["pair"], &["pair"]);
        let case = format!("bridged={bridged}");
        assert_eq!(found, again, "{case}");
        agree(&found, &whole, &case);
        let found = found.unwrap();
        for (name, ..) in places {
            let members = ["M0", "M1"];
            for word in ["equal_well_edges", "same_well"] {
                assert!(
                    reopened(&found, name, &members, word),
                    "{case}: {name} {word}"
                );
            }
            let same = rule_in(group_of(&found, name, &members), "same_well");
            assert_eq!(same.measured.passed, bridged, "{case}: {name}");
        }
        assert_eq!(
            (stats.frames, stats.wells, stats.canonical),
            (2, 1, vec!["pair".to_string()]),
            "{case}"
        );
    }
}

/// A parent's MIM plate in the staggered array's empty corner lies in the
/// group's array: the compactness and the end dummies are measured again,
/// and the compactness falls short, the parent's. A plate 1 um beyond the
/// array's box reaches nothing: both are the array's own, its end dummies
/// unhealed. The reference agrees.
#[test]
fn a_parent_s_device_in_the_array_reopens_the_device_rules() {
    let pdk = gf180_pdk();
    let (cell, module) = plates();
    for (x, inside) in [(6_500, true), (12_000, false)] {
        let (tree, package) = around(
            &cell,
            &module,
            &[],
            plate("ta", "tb", x, 500, 4_000, 4_000),
            vec![mim("CT", "ta", "tb", 4_000, 4_000, 1)],
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["plates"], &["plates"]);
        let case = format!("x={x}");
        assert_eq!(found, again, "{case}");
        agree(&found, &whole, &case);
        let found = found.unwrap();
        let members = ["C1", "C2"];
        for word in ["compact_placement", "end_dummies"] {
            assert_eq!(
                reopened(&found, "X1", &members, word),
                inside,
                "{case}: {word}"
            );
        }
        let compact = rule_in(group_of(&found, "X1", &members), "compact_placement");
        assert_eq!(
            (compact.measured.passed, compact.inner),
            (!inside, false),
            "{case}"
        );
        // The parent's own plate, read by itself, where it lies in the box.
        let around: Vec<String> = if inside {
            vec!["top".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(stats.around, around, "{case}");
    }
}

/// A parent's diffusion abutting M0's source joins its run: the pair's
/// diffusion lengths, contact positions and end dummies are measured where
/// the parent places it, on the parent read whole, and the diffusion
/// lengths fall short, the parent's. The reference agrees.
#[test]
fn a_parent_s_diffusion_at_the_pair_reads_the_parent_whole() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    let diffusion = shape_msg("diff", "pd", -2_000, 0, 0, 1_000);
    let (tree, package) = around(
        &cell,
        &module,
        &[],
        vec![diffusion],
        Vec::new(),
        Vec::new(),
        Vec::new(),
        Vec::new(),
    );
    let (found, stats, again, whole) =
        around_three_ways(&tree, &package, &pdk, &["pair"], &["pair"]);
    assert_eq!(found, again);
    agree(&found, &whole, "abutting");
    let found = found.unwrap();
    let members = ["M0", "M1"];
    for word in [
        "equal_diffusion_lengths",
        "same_contact_positions",
        "end_dummies",
        "compact_placement",
    ] {
        assert!(reopened(&found, "X1", &members, word), "{word}");
    }
    let lengths = rule_in(group_of(&found, "X1", &members), "equal_diffusion_lengths");
    assert!(!lengths.measured.passed && !lengths.inner, "{lengths:?}");
    assert_eq!((stats.reads, stats.fallbacks, stats.frames), (1, 1, 1));
}

/// The parent read whole for the pair's diffusion and contacts alone has no
/// passives recognised and no wiring meshed: an array of MIM plates 1 mm
/// from the pair, one of them on a net that no capacitor of its module
/// has, changes nothing of the report, where the reference, which
/// recognises every passive, refuses the array; beside a group of the
/// parent's own, for which the parent's passives are recognised, the
/// report refuses it too. With the array sound, the reference agrees.
#[test]
fn a_parent_read_whole_for_diffusion_recognises_no_passives() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    let report = |broken: bool, own_group: bool| {
        let (mut array, mut array_module) = plates();
        netlist_of(&mut array_module).intents.clear();
        if broken {
            for shape in &mut geometry_of(&mut array).shapes {
                if shape.net == "b2" {
                    shape.net = "b9".to_string();
                }
            }
        }
        let mut others = vec![(array, array_module)];
        let mut placements = vec![placed("X2", "plates", 1_000_000, 0, 0, false)];
        let mut instances = vec![instance_of("X2", "plates", &[])];
        if own_group {
            others.push(helper(&cut, false));
            placements.push(placed("XU", "helper", 0, 50_000, 0, false));
            instances.push(instance_of("XU", "helper", &[]));
        }
        let (tree, package) = around(
            &cell,
            &module,
            &[],
            vec![shape_msg("diff", "pd", -2_000, 0, 0, 1_000)],
            Vec::new(),
            others,
            placements,
            instances,
        );
        let children = ["pair", "plates"];
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &children, &["pair"]);
        assert_eq!(found, again, "broken={broken} own_group={own_group}");
        assert_eq!(
            (stats.reads, stats.wholes, stats.networks, stats.fallbacks),
            (1, 0, 0, 1),
            "broken={broken} own_group={own_group}"
        );
        // The pair's cell alone is read by itself, never the array's.
        assert_eq!(stats.canonical, ["pair"]);
        (found, whole)
    };
    let (sound, whole) = report(false, false);
    agree(&sound, &whole, "sound");
    let lengths = rule_in(
        group_of(sound.as_ref().unwrap(), "X1", &["M0", "M1"]),
        "equal_diffusion_lengths",
    );
    assert!(!lengths.measured.passed && !lengths.inner, "{lengths:?}");

    let (broken, whole) = report(true, false);
    assert_eq!(broken, sound);
    let refused = whole.unwrap().error;
    assert!(refused.contains("X2 (plates)"), "{refused}");

    let (beside, whole) = report(true, true);
    assert_eq!(beside, whole);
    assert_eq!(beside.unwrap().error, refused);
}

/// The parent places the tested `holder` turned a quarter at XH, and
/// `holder` a tested staggered array turned a quarter at XG, either below a
/// helper of its own that no test checks, at XU, or directly, without
/// declaring it a child, with a MIM plate of the parent's own against the
/// array's edge, its centre outside the array: the plate reopens the
/// array's compactness, which is measured again along the holder's axes, as
/// the holder's own test measured it, two plates in a row 7 um apart and the
/// holder's shortfall still, where the parent's axes and the array's own
/// both see rows 1 um apart, which pass. Whether the parent also declares
/// the array a child of its own changes nothing: the holder's children
/// alone say whose axes its own test took. The reference agrees.
#[test]
fn an_array_measured_along_a_block_s_axes_is_measured_again_along_them() {
    let pdk = gf180_pdk();
    let (array, array_module) = plates();
    let members = ["C1", "C2"];
    for helped in [true, false] {
        let turned = placed("XG", "plates", 0, 0, 90, false);
        let mut cells = vec![array.clone()];
        let mut modules = vec![array_module.clone()];
        let (within, inner, declared): (&str, _, &[&str]) = if helped {
            cells.push(cell_of("helper", Vec::new(), vec![turned], Vec::new()));
            modules.push(placing("helper", "XG", "plates"));
            modules.push(placing("holder", "XU", "helper"));
            let inner = placed("XU", "helper", 0, 0, 0, false);
            ("XU/XG", inner, &["plates"])
        } else {
            modules.push(placing("holder", "XG", "plates"));
            ("XG", turned, &[])
        };
        cells.push(cell_of("holder", Vec::new(), vec![inner], Vec::new()));
        // Along the holder's axes the array spans (-17 um, 0) to (0, 11 um),
        // and the parent's plate (0, 6 um) to (4 um, 10 um).
        cells.push(cell_of(
            "top",
            plate("ta", "tb", 90_000, 0, 4_000, 4_000),
            vec![placed("XH", "holder", 100_000, 0, 90, false)],
            Vec::new(),
        ));
        modules.push(module_of(
            "top",
            &[],
            vec![mim("CT", "ta", "tb", 4_000, 4_000, 1)],
            vec![instance_of("XH", "holder", &[])],
            Vec::new(),
        ));
        let tree = tree_of(cells);
        let package = Package {
            modules,
            top: "top".to_string(),
            ..Default::default()
        };
        let path = format!("XH/{within}");
        let mut reports = Vec::new();
        for top_children in [&["holder"][..], &["holder", "plates"][..]] {
            let case = format!("{path} {top_children:?}");
            let scope = scope_of(
                &tree,
                &[
                    ("top", Some("top"), top_children),
                    ("holder", Some("holder"), declared),
                    ("plates", Some("plates"), &[]),
                ],
            );
            let own = evidence_of(&tree, &package, &pdk, None, &scope, "holder", Vec::new());
            let theirs = evidence_rule(&own, within, &members, "compact_placement");
            assert_eq!((theirs.value, theirs.passed), (7.0, false), "{case}");
            let (found, stats, again, whole) = three_ways(&tree, &package, &pdk, &scope, vec![own]);
            assert_eq!(found, again, "{case}");
            agree(&found, &whole, &case);
            let found = found.unwrap();
            assert!(
                reopened(&found, &path, &members, "compact_placement"),
                "{case}"
            );
            let group = group_of(&found, &path, &members);
            let compact = rule_in(group, "compact_placement");
            assert_eq!(
                (
                    group.frame.as_str(),
                    compact.measured.value,
                    compact.measured.passed,
                    compact.inner,
                    compact.axes.as_str()
                ),
                ("XH", 7.0, false, true, "XH"),
                "{case}"
            );
            assert_eq!((stats.frames, stats.wholes), (1, 0), "{case}");
            assert_eq!(stats.canonical, ["holder"], "{case}");
            reports.push(found);
        }
        assert_eq!(reports[0], reports[1], "{path}");
    }
}

/// `bad`, a cell of one transistor whose channel's gate is no MOSFET's of
/// its module, which a reading of it refuses, and no group.
fn bad() -> (CellMessage, Module) {
    let shapes = vec![
        shape_msg("diff", "s", 0, 0, 500, 1000),
        shape_msg("diff", "", 500, 0, 780, 1000),
        shape_msg("diff", "d", 780, 0, 1280, 1000),
        shape_msg("poly", "g9", 500, -300, 780, 1300),
        shape_msg("nplus", "", -100, -100, 1380, 1100),
    ];
    let cell = cell_of("bad", shapes, Vec::new(), Vec::new());
    let module = module_of(
        "bad",
        &[],
        vec![mosfet_dev("MB", "g", "s", "d", false, 1)],
        Vec::new(),
        Vec::new(),
    );
    (cell, module)
}

/// The report recognises the devices of the cells that it reads, the
/// reference those of every cell: a block whose own test checks its cell
/// and whose transistor its module doesn't have, far from the pair,
/// isn't read, and the report measures the pair, where the reference
/// refuses the block (its own sign-off and the parent's recognise every
/// cell's fingers, decisions/signoff.md); placed in the pair's box, where
/// the pair's compactness reads its devices, it can't be read by itself,
/// so the report reads the parent whole and refuses it as the reference
/// does; and far again, beside a group of the parent's own, which the
/// parent reads whole for, both refuse it.
#[test]
fn the_report_recognises_the_devices_of_the_cells_that_it_reads() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = leaf_drawn(&cut, "pair", 3_000);
    let mut module = module;
    netlist_of(&mut module).intents = vec![group(
        &["M0", "M1"],
        &[G::UNIT_DEVICES, G::PROXIMITY, G::COMPACT_PLACEMENT],
    )];
    for (x, own_group) in [(100_000, false), (1_500, false), (100_000, true)] {
        let mut others = vec![bad()];
        // Near, its gate reaches into the pair's box, up to 1.3 um.
        let mut placements = vec![placed("X2", "bad", x, 1_000, 0, false)];
        let mut instances = vec![instance_of("X2", "bad", &[])];
        if own_group {
            let (cell, mut module) = leaf_drawn(&cut, "mine", 3_000);
            netlist_of(&mut module).intents =
                vec![group(&["M0", "M1"], &[G::UNIT_DEVICES, G::PROXIMITY])];
            others.push((cell, module));
            placements.push(placed("XU", "mine", 0, 50_000, 0, false));
            instances.push(instance_of("XU", "mine", &[]));
        }
        let (tree, package) = around(
            &cell,
            &module,
            &[],
            Vec::new(),
            Vec::new(),
            others,
            placements,
            instances,
        );
        let (found, stats, again, whole) =
            around_three_ways(&tree, &package, &pdk, &["bad", "pair"], &["pair"]);
        let case = format!("x={x} own_group={own_group}");
        assert_eq!(found, again, "{case}");
        let whole = whole.unwrap();
        assert!(
            whole.error.contains("X2 (bad)") && whole.groups.is_empty(),
            "{case}: {}",
            whole.error
        );
        let found = found.unwrap();
        let reads_bad = x < 10_000 || own_group;
        if reads_bad {
            assert_eq!(found, whole, "{case}");
        } else {
            assert!(found.error.is_empty(), "{case}: {}", found.error);
            assert_eq!(found.groups.len(), 1, "{case}");
        }
        assert_eq!(stats.wholes, usize::from(x < 10_000), "{case}");
        assert_eq!(stats.reads, usize::from(reads_bad), "{case}");
    }
}

/// A rule taken from a block's own measurement keeps the block's words,
/// labelled by whose names they are where they name the block's nets; one
/// measured again, a wire of the parent's over the pair, is in the
/// parent's names, unlabelled, as the reference's is: the pair's own m2 of
/// `x`, which the parent calls `px`.
#[test]
fn a_rule_taken_as_it_stands_keeps_the_block_s_words() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (cell, module) = every_rule(&cut);
    for wire in [false, true] {
        let shapes = if wire {
            vec![shape_msg("m3", "agg", 400, -200, 900, 1200)]
        } else {
            Vec::new()
        };
        let (tree, package) = around(
            &cell,
            &module,
            &[("x", "px")],
            shapes,
            Vec::new(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        );
        let (found, _, _, whole) = around_three_ways(&tree, &package, &pdk, &["pair"], &["pair"]);
        let (found, whole) = (found.unwrap().report(), whole.unwrap().report());
        let shown = rule_of_group(&found, "X1/M0+M1", "no_unrelated_conductors").detail;
        let measured = rule_of_group(&whole, "X1/M0+M1", "no_unrelated_conductors").detail;
        assert!(measured.contains("m2 of px"), "{measured}");
        if wire {
            assert_eq!(shown, measured);
        } else {
            assert!(
                shown.contains("m2 of x") && shown.ends_with(" (names of X1)"),
                "{shown}"
            );
        }
    }
}

/// The `every_rule` pair placed `copies` times as X0, X1, ..., 50 um apart,
/// unturned, each on nets of its own but `vss`, by a parent `name` of no
/// group of its own; where `crossed` names a copy, with the parent's m3
/// over that copy's M0 gate, clear of the others: the pair's and the
/// parent's cells and modules.
fn amplifiers(
    cut: &str,
    name: &str,
    copies: usize,
    crossed: Option<usize>,
) -> (Vec<CellMessage>, Vec<Module>) {
    let (cell, module) = every_rule(cut);
    let mut placements = Vec::new();
    let mut instances = Vec::new();
    for k in 0..copies {
        let copy = format!("X{k}");
        placements.push(placed(&copy, "pair", k as i64 * 50_000, 0, 0, false));
        let (s, x) = (format!("s{k}"), format!("x{k}"));
        instances.push(instance_of(
            &copy,
            "pair",
            &[("s", &s), ("x", &x), ("b", "vss")],
        ));
    }
    let shapes = (crossed.into_iter())
        .map(|k| {
            let x = k as i64 * 50_000;
            shape_msg("m3", "agg", x + 400, -200, x + 900, 1200)
        })
        .collect();
    (
        vec![cell, cell_of(name, shapes, placements, Vec::new())],
        vec![
            module,
            module_of(name, &[], Vec::new(), instances, Vec::new()),
        ],
    )
}

/// The tree and package of `cells` and `modules`, the last their top.
fn assembled(cells: Vec<CellMessage>, modules: Vec<Module>) -> (Tree, Package) {
    let top = modules.last().expect("a top").name.clone();
    let package = Package {
        modules,
        top,
        ..Default::default()
    };
    (tree_of(cells), package)
}

/// The serialized bytes of `found`, a child's or a parent's evidence.
fn bytes_of(found: &Imported) -> usize {
    found.evidence.encode_to_vec().len()
}

/// The amplifier placed 1, 10 and 100 times, each copy untouched and then
/// one crossed by an unrelated wire, given the amplifier's evidence, its one
/// file: the report builds no wiring network, makes no child's measurement
/// again and reads no cell whole; it visits every placement and reports every
/// copy's group; it reads the amplifier's cell by itself and measures a
/// frame only for the crossed copy, whose metal rules alone are measured
/// again and whose added shortfall is the parent's. The reference, measuring
/// every rule of every copy again, has the same semantics. The work counts
/// are the gates; the wall times and the evidence's bytes are printed, a
/// benchmark's record (proposals/done/hierarchical_matching.md, "Verification").
#[test]
fn a_repeated_amplifier_measures_again_only_the_copy_that_a_wire_crosses() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let metal = ["equal_metal_coverage", "no_unrelated_conductors"];
    let mut untouched_bytes: Vec<(usize, usize)> = Vec::new();
    for copies in [1, 10, 100] {
        for crossed in [None, Some(copies / 2)] {
            let case = format!("{copies} copies, crossed {crossed:?}");
            let (cells, modules) = amplifiers(&cut, "top", copies, crossed);
            let (tree, package) = assembled(cells, modules);
            let scope = scope_of(
                &tree,
                &[("top", Some("top"), &["pair"]), ("pair", Some("pair"), &[])],
            );
            let child = evidence_of(&tree, &package, &pdk, None, &scope, "pair", Vec::new());
            let given = |evidence: Vec<Imported>| Given {
                package: &package,
                pdk: &pdk,
                sizes: None,
                estimated: Vec::new(),
                tested: HashSet::new(),
                foreign: None,
                coverage: scoped(&scope, "top", evidence),
            };
            let poly = || Ok(Some(10.0));
            REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
            let started = std::time::Instant::now();
            let found = measurement(&tree, &given(vec![child.clone()]), None, poly);
            let scoped_time = started.elapsed();
            let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
            let started = std::time::Instant::now();
            let whole = reference_measurement(&tree, &given(Vec::new()), None, poly);
            let whole_time = started.elapsed();
            agree(&found, &whole, &case);
            let found = found.expect("measured");
            assert!(found.error.is_empty(), "{case}: {}", found.error);
            assert_eq!(found.groups.len(), copies, "{case}");
            let touched = usize::from(crossed.is_some());
            assert_eq!(
                stats,
                ReportStats {
                    frames: touched,
                    placements: copies,
                    untouched: copies - touched,
                    canonical: vec!["pair".to_string(); touched],
                    ..Default::default()
                },
                "{case}"
            );
            for k in 0..copies {
                let path = format!("X{k}");
                let here = crossed == Some(k);
                let group = group_of(&found, &path, &["M0", "M1"]);
                let mut reopened: Vec<_> = group
                    .rules
                    .iter()
                    .filter(|rule| rule.measured.namespace.is_empty())
                    .map(|rule| rule.measured.rule.as_str())
                    .collect();
                reopened.sort_unstable();
                let expected = if here { &metal[..] } else { &[] };
                assert_eq!(reopened, expected, "{case}: {path}");
                let unrelated = rule_in(group, "no_unrelated_conductors");
                // Short by itself, the pair's own m2 across M1's gate; the
                // wire over M0's adds to it, the parent's.
                assert!(!unrelated.measured.passed, "{case}: {path}");
                assert_eq!(unrelated.inner, !here, "{case}: {path}");
            }
            let parent = evidence_of(
                &tree,
                &package,
                &pdk,
                None,
                &scope,
                "top",
                vec![child.clone()],
            );
            assert_eq!(parent.evidence.groups.len(), copies, "{case}");
            eprintln!(
                "{case}: report {scoped_time:?}, reference {whole_time:?}; \
                 evidence: the amplifier's {} bytes, the parent's {} bytes",
                bytes_of(&child),
                bytes_of(&parent),
            );
            if crossed.is_none() {
                untouched_bytes.push((copies, bytes_of(&parent)));
            }
        }
    }
    // The parent's evidence grows by one group's record per copy.
    let [(_, one), (_, ten), (_, hundred)] = untouched_bytes[..] else {
        panic!("{untouched_bytes:?}");
    };
    let few = (ten - one) as f64 / 9.0;
    let many = (hundred - ten) as f64 / 90.0;
    assert!(
        few > 0.0 && (many / few - 1.0).abs() < 0.05,
        "{few} bytes a copy to 10, {many} to 100"
    );
}

/// `levels` blocks nested, `w1` placing the amplifier `copies` times and
/// each `wk` above it placing `w(k-1)` once, unturned, as XW, each its own
/// target: each level's evidence, read by the next, has one record per
/// copy's group, and grows by its longer names alone; the top visits one
/// placement, builds no network, makes no measurement again and reads no
/// cell. The bytes of each
/// level's evidence are printed, a benchmark's record
/// (proposals/done/hierarchical_matching.md, "Measure serialized bytes across
/// array sizes and hierarchy depths").
#[test]
fn nested_evidence_holds_one_record_per_group_per_level() {
    let pdk = gf180_pdk();
    let cut = contact_cut_of(&pdk);
    let (levels, copies) = (4, 10);
    let names: Vec<String> = (1..=levels).map(|level| format!("w{level}")).collect();
    let (mut cells, mut modules) = amplifiers(&cut, &names[0], copies, None);
    for k in 1..levels {
        let (name, below) = (&names[k], &names[k - 1]);
        let placements = vec![placed("XW", below, 0, 0, 0, false)];
        cells.push(cell_of(name, Vec::new(), placements, Vec::new()));
        let instances = vec![instance_of("XW", below, &[])];
        modules.push(module_of(name, &[], Vec::new(), instances, Vec::new()));
    }
    let (tree, package) = assembled(cells, modules);
    // Each level's target placing the one below, the top's first.
    let children: Vec<[&str; 1]> = (0..levels)
        .map(|k| {
            [if k == 0 {
                "pair"
            } else {
                names[k - 1].as_str()
            }]
        })
        .collect();
    let mut targets: Vec<(&str, Option<&str>, &[&str])> = (0..levels)
        .rev()
        .map(|k| (names[k].as_str(), Some(names[k].as_str()), &children[k][..]))
        .collect();
    targets.push(("pair", Some("pair"), &[]));
    let scope = scope_of(&tree, &targets);
    let mut below = evidence_of(&tree, &package, &pdk, None, &scope, "pair", Vec::new());
    let mut total = bytes_of(&below);
    eprintln!("the amplifier: {total} bytes");
    let mut sizes = Vec::new();
    for (k, name) in names.iter().enumerate() {
        REPORT_STATS.with(|s| *s.borrow_mut() = Some(ReportStats::default()));
        let found = evidence_of(&tree, &package, &pdk, None, &scope, name, vec![below]);
        let stats = REPORT_STATS.with(|s| s.borrow_mut().take().expect("stats"));
        let placements = if k == 0 { copies } else { 1 };
        assert_eq!(
            stats,
            ReportStats {
                placements,
                untouched: placements,
                ..Default::default()
            },
            "{name}"
        );
        assert_eq!(found.evidence.groups.len(), copies, "{name}");
        let bytes = bytes_of(&found);
        total += bytes;
        eprintln!(
            "{name}, depth {}: {bytes} bytes, {total} bytes in all",
            k + 1
        );
        sizes.push(bytes);
        below = found;
    }
    // Each level's names are `XW/` longer for each copy's group, and
    // nothing else grows.
    for pair in sizes.windows(2) {
        assert!(
            pair[1] > pair[0] && pair[1] - pair[0] < copies * 100,
            "{sizes:?}"
        );
    }
}
