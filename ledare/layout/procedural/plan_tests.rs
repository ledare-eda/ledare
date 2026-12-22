// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use crate::testing::{NAME, inputs};

/// The plan of `text` with the fixtures' inputs, at `depth`, each
/// subcell's level and part a line, or each error rendered at its place.
fn shown(text: &str, depth: usize) -> String {
    match plan(&inputs(text).with_depth(depth)) {
        Ok(plan) => plan
            .subcells
            .iter()
            .map(|(level, part)| {
                format!(
                    "{level} {}: devices {:?}, instances {:?}, subcells {:?}, ports {:?}, axis {}\n",
                    part.name, part.devices, part.instances, part.subcells, part.ports, part.axis
                )
            })
            .collect(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

/// The block's rows but the tail's, which `rows` place in its stead.
fn around(rows: &str) -> String {
    format!(
        "place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \"M3 M4\", sd = \"down\"), \
         row(\"pair\", \"M1 M2\", sd = \"up\"), {rows}, resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
         capacitors(\"cap\", \"C0\", contacts = \"left\")])"
    )
}

/// The tail and its tap drawn apart, `tail()`, and placed by the block.
fn tail_apart() -> String {
    format!(
        "def tail():\n    \"\"\"M0 over its tap.\"\"\"\n    place_rows([row(\"tail\", \"M0\", sd = \
         \"up\"), rail(\"ground\", net(\"vss\"))])\n\ndef layout():\n    {}\n",
        around("cell(\"tails\", subcell(tail))")
    )
}

#[test]
fn a_subcell_owns_its_rows_devices_and_its_ports_are_what_crosses_its_cut() {
    // M0's drain, `tail`, joins M1 and M2, which the block draws; its gate
    // and source are the block's ports.
    assert_eq!(
        shown(&tail_apart(), 1),
        "1 tail: devices [\"M0\"], instances [], subcells [], ports [\"bias\", \"tail\", \
         \"vss\"], axis false\n"
    );
}

#[test]
fn the_plan_writes_each_subcells_part_and_its_calls_at_its_level() {
    let plan = Plan {
        subcells: vec![
            (
                1,
                Part {
                    name: "outer".to_string(),
                    subcells: vec!["inner".to_string()],
                    ..Default::default()
                },
            ),
            (
                2,
                Part {
                    name: "inner".to_string(),
                    ..Default::default()
                },
            ),
        ],
    };
    let files: Vec<(String, usize)> = plan
        .files()
        .into_iter()
        .map(|(path, bytes)| (path.display().to_string(), bytes.len()))
        .collect();
    assert_eq!(
        files,
        [
            ("level_1/outer/part.binpb".to_string(), 14),
            ("level_1/outer/call.inner".to_string(), 0),
            ("level_2/inner/part.binpb".to_string(), 7),
        ]
    );
    // Level 1's parts apart, at the same paths, and nothing else of the
    // plan's, as Stick's declarations step copies a diagram's.
    let parts: Vec<(String, Vec<u8>)> = plan
        .parts()
        .into_iter()
        .map(|(path, bytes)| (path.display().to_string(), bytes))
        .collect();
    assert_eq!(
        parts,
        [(
            "level_1/outer/part.binpb".to_string(),
            plan.subcells[0].1.encode_to_vec()
        )]
    );
}

/// What a run of `inputs` gives, its first error's place and words, or
/// "ran".
fn ran(inputs: &crate::Inputs, text: &str) -> String {
    match crate::run(inputs) {
        Ok(_) => "ran".to_string(),
        Err(diagnostics) => diagnostics[0]
            .render(NAME, text)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string(),
    }
}

/// The subcell `tail` as the block's own layout's run is given it: its
/// part, of `ports`, and no cells, which no test here places.
fn given(ports: &[&str]) -> placement_rust_proto::ledare::rows::Subcell {
    placement_rust_proto::ledare::rows::Subcell {
        part: buffa::MessageField::some(Part {
            name: "tail".to_string(),
            devices: vec!["M0".to_string()],
            ports: ports.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn a_layouts_run_is_given_the_part_and_the_cell_of_each_subcell_that_it_places() {
    let text = tail_apart();
    assert!(
        ran(&inputs(&text), &text).contains(
            "the subcell `tail`'s part and cell aren't given: a layout's subcells are drawn \
             before it"
        ),
        "{}",
        ran(&inputs(&text), &text)
    );
}

#[test]
fn a_set_of_a_subcells_pins_is_of_one_of_its_ports() {
    let text = "def tail():\n    \"\"\"M0.\"\"\"\n    place_rows([row(\"tail\", \"M0\", sd = \
                \"up\")])\n\ndef layout():\n    \"\"\"A set of the tail's pins.\"\"\"\n    \
                tails = cell(\"tails\", subcell(tail))\n    contact_set(tails, net(\"outp\"))\n";
    let inputs = inputs(text).with_subcells(vec![given(&["bias", "tail", "vss"])]);
    assert_eq!(
        ran(&inputs, text),
        "test.stk.star:8:5: `tails` has no pin of \"outp\": the subcell `tail`'s pins are its \
         part's ports, the nets that cross its cut, and \"outp\" is none of them"
    );
}

#[test]
fn a_subcells_run_is_given_its_planned_part() {
    let text = tail_apart();
    let part = Part {
        name: "tail".to_string(),
        devices: vec!["M0".to_string()],
        ..Default::default()
    };
    assert!(
        ran(&inputs(&text).of_subcell(part.clone()), &text).contains(
            "the part of the subcell `tail` that the run is given isn't the one that the \
             script's plan finds in the variant"
        )
    );
    let stray = Part {
        name: "stray".to_string(),
        ..part
    };
    assert!(
        ran(&inputs(&text).of_subcell(stray), &text)
            .contains("the script's plan has no subcell `stray`")
    );
}

/// The script on the DAC whose subcell `arrays` places its pair of arrays,
/// XP and XN, and states `statement` after its rows, where the block's own
/// layout places the comparator, XC, whose latch has matched groups
/// (`testing::matched_dac_inputs`).
fn arrays_apart(statement: &str) -> String {
    format!(
        "def arrays():\n    \"\"\"The arrays.\"\"\"\n    place_rows([cells(\"arrays\", \"XP | XN\", \
         mirrored = [part(\"XP\")])])\n    {statement}\n\ndef layout():\n    \"\"\"The comparator and \
         the arrays.\"\"\"\n    place_rows([cell(\"comparator\", part(\"XC\")), cell(\"halves\", \
         subcell(arrays))])\n"
    )
}

#[test]
fn a_subcells_statement_by_paths_names_a_group_of_a_block_that_it_places() {
    for (word, statement) in [
        (
            "allow_unrelated_conductors",
            "allow_unrelated_conductors([part(\"XC/M1\"), part(\"XC/M2\"), part(\"XC/R1\")], why = \"w\")",
        ),
        (
            "same_metal",
            "same_metal([part(\"XC/M4\"), part(\"XC/M5\")], coverage = \"equal\")",
        ),
    ] {
        let text = arrays_apart(statement);
        let inputs = || crate::testing::matched_dac_inputs(&text);
        let found = plan(&inputs()).expect("the plan");
        let (_, part) = &found.subcells[0];
        assert_eq!(
            ran(&inputs().of_subcell(part.clone()), &text),
            format!(
                "test.stk.star:4:5: `{word}` in the subcell `arrays` names a group of \"XC\", \
                 which it doesn't place: a statement covers its own drawing, and names a group \
                 of a block that its rows of cells place, or those of a subcell that it places"
            )
        );
    }
}

/// A row of cells, taken by `place_rows`, of `instances`, or of the
/// subcell `subcell` alone.
fn taken(name: &str, instances: &[&str], subcell: Option<&str>) -> crate::recorder::Declared {
    crate::recorder::Declared {
        name: name.to_string(),
        row: rows::native::Native::Instances(rows::declarations::Instances {
            left: instances.iter().map(|i| i.to_string()).collect(),
            right: None,
            name: rows::text::Value::Str(name.to_string()),
            mirrored: Vec::new(),
            turned: Vec::new(),
            source: None,
        }),
        ring: None,
        place: Place::end(""),
        taken: true,
        subcells: subcell
            .map(crate::calls::Called::bare)
            .into_iter()
            .collect(),
    }
}

#[test]
fn a_layout_names_a_group_of_a_block_that_it_or_its_subcells_place() {
    use crate::stating::unplaced;
    let text = arrays_apart("pass");
    let comparator = Part {
        name: "comparator".to_string(),
        instances: vec!["XC".to_string()],
        ..Default::default()
    };
    let given = placement_rust_proto::ledare::rows::Subcell {
        part: buffa::MessageField::some(comparator.clone()),
        ..Default::default()
    };
    let blocks = ["XC".to_string()];
    // The block's own layout, its subcell's row standing for what the
    // subcell places, at any depth.
    let mut recorder = crate::recorder::Recorder::new(Vec::new());
    recorder
        .rows
        .push(taken("comparators", &["comparator"], Some("comparator")));
    let block = crate::testing::matched_dac_inputs(&text).with_subcells(vec![given]);
    assert_eq!(unplaced("same_metal", &blocks, &recorder, &block), None);
    // A subcell that places XC itself.
    let mut own = crate::recorder::Recorder::new(Vec::new());
    own.rows.push(taken("comparator", &["XC"], None));
    let subcell = crate::testing::matched_dac_inputs(&text).of_subcell(comparator);
    assert_eq!(unplaced("same_metal", &blocks, &own, &subcell), None);
    // The same subcell, its rows placing the arrays alone.
    let mut other = crate::recorder::Recorder::new(Vec::new());
    other.rows.push(taken("arrays", &["XP", "XN"], None));
    assert!(unplaced("same_metal", &blocks, &other, &subcell).is_some());
}

#[test]
fn a_subcells_path_is_the_names_of_those_that_place_it_and_its_own() {
    let part = |name: &str, subcells: &[&str]| Part {
        name: name.to_string(),
        subcells: subcells.iter().map(|s| s.to_string()).collect(),
        ..Default::default()
    };
    let paths = subcell_paths(&[
        (2, part("pair", &[])),
        (1, part("outer", &["pair"])),
        (1, part("tail", &[])),
    ]);
    assert_eq!(
        paths.into_iter().collect::<Vec<_>>(),
        [
            ("outer".to_string(), "outer".to_string()),
            ("pair".to_string(), "outer/pair".to_string()),
            ("tail".to_string(), "tail".to_string()),
        ]
    );
}

/// A single cuts' statement of `nets` that names the vias `at`.
fn cut_at(nets: &[&str], at: &[&str]) -> (Stated, String) {
    (
        Stated::SingleCuts(statements::SingleCuts {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            why: "why".to_string(),
            at: at.iter().map(|a| a.to_string()).collect(),
        }),
        "single_cuts".to_string(),
    )
}

/// The vias that each single cuts' statement of `stated` names, or "whole"
/// for one of its nets whole.
fn named(stated: &[(Stated, String)]) -> Vec<String> {
    stated
        .iter()
        .map(|(statement, _)| match statement {
            Stated::SingleCuts(cuts) if cuts.at.is_empty() => "whole".to_string(),
            Stated::SingleCuts(cuts) => cuts.at.join(" "),
            _ => "other".to_string(),
        })
        .collect()
}

#[test]
fn each_drawing_states_the_single_cuts_of_its_own_vias_alone() {
    let paths: BTreeSet<&str> = ["outer", "outer/pair", "upper"].into_iter().collect();
    // A via of the block's, unqualified; and one of `upper`'s and of
    // `pair`'s, inside `outer`, each by its path, `pair`'s by the whole of
    // it, as a script's names hold no `/`.
    let stated = vec![
        cut_at(&["vss"], &[]),
        cut_at(
            &["vss", "xn"],
            &["vss_above", "upper/vss_landing", "outer/pair/xn_foot"],
        ),
        cut_at(&["xn"], &["upper/xn_foot"]),
    ];
    let own = |drawing: &str| named(&own_statements(stated.clone(), drawing, &paths).unwrap());
    assert_eq!(own(""), ["whole", "vss_above"]);
    assert_eq!(own("upper"), ["whole", "vss_landing", "xn_foot"]);
    assert_eq!(own("outer/pair"), ["whole", "xn_foot"]);
    // A subcell that owns none of a statement's vias doesn't state it, but
    // a statement of nets whole.
    assert_eq!(own("outer"), ["whole"]);
}

#[test]
fn an_entry_whose_path_names_no_subcell_of_the_variant_is_refused() {
    // `lower`, which a variant whose parameters change its call tree doesn't
    // draw, and `pair`, which stands inside `outer`, not at the top.
    let paths: BTreeSet<&str> = ["outer", "outer/pair", "upper"].into_iter().collect();
    for entry in ["lower/xn_foot", "pair/xn_foot", "outer/pairs/xn_foot"] {
        let stated = vec![cut_at(&["xn"], &["vss_above", entry])];
        let refused = own_statements(stated, "", &paths).unwrap_err();
        assert!(
            refused.contains(&format!("the via `{entry}`"))
                && refused.contains("a stale entry")
                && refused.contains("outer, outer/pair, upper"),
            "{refused}"
        );
    }
    // In a variant that draws no subcell at all.
    let none = BTreeSet::new();
    let refused = own_statements(vec![cut_at(&["xn"], &["upper/xn_foot"])], "", &none);
    assert!(
        refused
            .unwrap_err()
            .contains("its subcells' paths being none")
    );
    // An entry without a path is the block's, by its whole name.
    assert_eq!(
        owner_of("vss_above", &paths),
        Ok((String::new(), "vss_above"))
    );
    assert_eq!(
        owner_of("outer/pair/xn_foot", &paths),
        Ok(("outer/pair".to_string(), "xn_foot"))
    );
}

/// The inputs of `text` with the fixtures' circuit in which M0 and M3 are
/// a matched group that asks for the same metal, of which `tail_apart`'s
/// subcell `tail` draws M0 and the block's own layout M3.
fn split_inputs(text: &str) -> crate::Inputs {
    use buffa::EnumValue;
    use circuit_rust_proto::ledare::{Intent, MatchGroup, module};
    let mut package = crate::testing::package();
    let top = package.top.clone();
    let block = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the block's module");
    let Some(module::Body::Netlist(netlist)) = &mut block.body else {
        panic!("the block's netlist");
    };
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: ["M0", "M3"].map(String::from).to_vec(),
            geometry: vec![EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE)],
            ..Default::default()
        }))),
        ..Default::default()
    });
    crate::Inputs::new(
        NAME,
        text.to_string(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("the inputs")
}

/// `tail_apart` with `tail` exporting what crosses its cut and stating
/// `tail` after its rows, and the block's own layout stating `block` after
/// its own.
fn split_apart(tail: &str, block: &str) -> String {
    let around = around("cell(\"tails\", subcell(tail))");
    format!(
        r#"def tail():
    """M0 over its tap."""
    tail = row("tail", "M0", sd = "up"); place_rows([tail, rail("ground", net("vss"))])
    {tail}
    return interface(ports = [
        expose(port("bias"), gate(tail, net("bias"))[0]),
        expose(port("tail"), contacts(tail, net("tail"))[0]),
        expose(port("vss"), terminal("ground_pin", source = "ground.rail")),
    ])

def layout():
    {around}
    {block}
"#
    )
}

#[test]
fn a_subcells_run_states_the_same_metal_of_its_part_of_a_split_group_at_none_alone() {
    let whole = "same_metal([part(\"M0\"), part(\"M3\")], coverage = \"none\")";
    let part = Part {
        name: "tail".to_string(),
        devices: vec!["M0".to_string()],
        ports: ["bias", "tail", "vss"].map(String::from).to_vec(),
        ..Default::default()
    };
    let subcell = |text: &str| ran(&split_inputs(text).of_subcell(part.clone()), text);
    // M0, the one member that it draws, at "none": its run takes it.
    let text = split_apart("same_metal([part(\"M0\")], coverage = \"none\")", whole);
    assert_eq!(subcell(&text), "ran");
    // At "equal", refused at the statement, by the check that
    // `Layout.state` and the lowering make.
    let text = split_apart("same_metal([part(\"M0\")], coverage = \"equal\")", whole);
    assert_eq!(
        subcell(&text),
        "test.stk.star:4:5: fixture: same_metal(\"M0\", coverage=\"equal\"): names part of the \
         matched group M0+M3, which a subcell states at coverage \"none\" alone: the members' \
         shares compared across separate solves can't be held by either solve, so the block's \
         own layout states the group's equal coverage whole"
    );
    // The group whole, M3 among it, which the block's own layout draws:
    // the cut's check after the run.
    let text = split_apart(whole, whole);
    assert!(
        subcell(&text).contains(
            "`same_metal` in the subcell `tail` names \"M3\", which the block's own layout draws"
        ),
        "{}",
        subcell(&text)
    );
    // Its run doesn't see the block's own layout's statements, which the
    // plan stops at its rows: the block's `Layout.finish` holds that it
    // states the group whole.
    let text = split_apart("same_metal([part(\"M0\")], coverage = \"none\")", "");
    assert_eq!(subcell(&text), "ran");
}

#[test]
fn a_blocks_own_layout_states_the_same_metal_of_a_group_whole() {
    // A layout of no subcells, which draws the whole group, names M3 alone:
    // part of M0+M3, refused at the statement.
    let text = "def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \"M3 M4\", \
                sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), row(\"tail\", \"M0\", sd = \
                \"up\"), rail(\"ground\", net(\"vss\"))])\n    same_metal([part(\"M3\")], coverage = \"none\")\n";
    assert_eq!(
        ran(&split_inputs(text), text),
        "test.stk.star:3:5: fixture: same_metal(\"M3\", coverage=\"none\"): names part of the \
         matched group M0+M3: a block's own layout states the same metal of a group whole, and \
         only a subcell's drawing states it of part of one, the members that it draws"
    );
}

#[test]
fn a_mirrored_row_of_capacitor_units_gives_its_subcell_an_axis() {
    let text = "def cap():\n    \"\"\"C0 as two mirrored units.\"\"\"\n    \
                place_rows([capacitor_units(\"caps\", \"C0 | C0\", legs = \"down\")])\n\n\
                def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \"M3 M4\", \
                sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), row(\"tail\", \"M0\", sd = \
                \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), cell(\"sub\", subcell(cap))])\n";
    assert_eq!(
        shown(text, 1),
        "1 cap: devices [\"C0\"], instances [], subcells [], ports [\"bias\", \"vss\"], axis true\n"
    );
}

/// The fixtures' inputs with two paired capacitors C1 and C2 added beside C0,
/// declared symmetric, to test a subcell that owns a capacitor pair.
fn capacitor_pair_inputs(text: &str) -> crate::Inputs {
    pair_inputs(text, None)
}

/// [`capacitor_pair_inputs`], C1 and C2 of `multiplier` units each where it
/// is given, else of C0's.
fn pair_inputs(text: &str, multiplier: Option<i32>) -> crate::Inputs {
    use circuit_rust_proto::ledare::{Device, Intent, PdkCapacitor, SymmetryPair, device, module};
    let mut package = crate::testing::package();
    let top = package.top.clone();
    let block = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the block's module");
    let Some(module::Body::Netlist(netlist)) = &mut block.body else {
        panic!("the block's netlist");
    };
    let template = netlist
        .devices
        .iter()
        .find_map(|d| match &d.kind {
            Some(device::Kind::PdkCapacitor(c)) if d.name == "C0" => Some(c.as_ref().clone()),
            _ => None,
        })
        .expect("C0");
    for (name, b) in [("C1", "outn"), ("C2", "outp")] {
        netlist.devices.push(Device {
            name: name.to_string(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: "vss".to_string(),
                b: b.to_string(),
                multiplier: multiplier.unwrap_or(template.multiplier),
                ..template.clone()
            }))),
            ..Default::default()
        });
    }
    netlist.intents.push(Intent {
        kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
            a: "C1".to_string(),
            b: "C2".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    crate::Inputs::new(
        NAME,
        text.to_string(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("the inputs")
}

#[test]
fn a_subcell_of_several_frames_has_no_axis_even_with_a_mirrored_row_or_callee() {
    // Unpaired devices in a two-frame subcell whose second frame holds a
    // mirrored row of capacitor units: the plan succeeds and advertises no
    // axis (unlike the single-frame `cap()` above), because frames side by
    // side have no one axis at x = 0.
    let two_frames_unpaired = r#"def sub():
    """Two frames, C0 mirrored in the second."""
    left = frame("left", [resistors("bias", "R0 R1 R2", tap = "down")])
    right = frame("right", [capacitor_units("caps", "C0 | C0", legs = "down")])
    place_rows([left, right], align = "bottom")

def layout():
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), row("pair", "M1 M2", sd = "up"), row("tail", "M0", sd = "up"), cell("sub", subcell(sub))])
"#;
    assert_eq!(
        shown(two_frames_unpaired, 1),
        "1 sub: devices [\"C0\", \"R0\", \"R1\", \"R2\"], instances [], subcells [], ports \
         [\"bias\", \"vdd\", \"vss\"], axis false\n"
    );

    // Same for a mirrored row of transistors (M1 | M2) in a second frame:
    // the subcell owns the declared pair (M1, M2), gets axis = false, and
    // the plan refuses it.
    let two_frames_mos = r#"def core():
    """M0 in frame 1, M1 | M2 in frame 2."""
    left = frame("left", [row("tail", "M0", sd = "up")])
    right = frame("right", [row("pair", "M1 | M2", sd = "up")])
    place_rows([left, right], align = "bottom")

def layout():
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), cell("sub", subcell(core)), resistors("bias", "R0 R1 R2", tap = "down"), capacitors("cap", "C0", contacts = "left")])
"#;
    let refused = shown(two_frames_mos, 1);
    assert!(
        refused.contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis")
            && refused.contains("in its one frame"),
        "{refused}"
    );

    // A multi-frame subcell with C0 in frame 1 and C1 | C2 in frame 2 (the
    // paired capacitors) gets axis = false and is refused by the plan, while
    // the same C1 | C2 in one frame gets axis = true and passes the plan.
    let cap_sub = |body: &str| {
        format!(
            "def caps():\n    \"\"\"Capacitors.\"\"\"\n{body}\n\n\
             def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \"M3 M4\", \
             sd = \"down\"), row(\"pair\", \"M1 | M2\", sd = \"up\"), row(\"tail\", \"M0\", sd = \
             \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), cell(\"sub\", subcell(caps))])\n"
        )
    };
    let one_frame_caps = cap_sub(
        r#"    place_rows([capacitor_units("c0", "C0", legs = "down"), capacitor_units("pair", "C1 | C2", legs = "down")])"#,
    );
    let planned = plan(&capacitor_pair_inputs(&one_frame_caps).with_depth(1)).expect("one frame");
    assert!(planned.subcells[0].1.axis);

    let two_frame_caps = cap_sub(
        r#"    left = frame("left", [capacitor_units("c0", "C0", legs = "down")])
    right = frame("right", [capacitor_units("pair", "C1 | C2", legs = "down")])
    place_rows([left, right], align = "bottom")"#,
    );
    let refused = plan(&capacitor_pair_inputs(&two_frame_caps).with_depth(1))
        .expect_err("two frames refused");
    let rendered: String = refused
        .iter()
        .map(|d| d.render(NAME, &two_frame_caps))
        .collect();
    assert!(
        rendered.contains("the subcell `caps` draws the pair \"C1\" and \"C2\", but has no axis")
            && rendered.contains("in its one frame"),
        "{rendered}"
    );

    // A multi-frame subcell placing a single-frame subcell with an axis in
    // its second frame also inherits no axis of its own, so the plan refuses
    // it for owning the callee's pair.
    let nested_two_frames = r#"def inner():
    """One frame, M1 | M2."""
    place_rows([row("pair", "M1 | M2", sd = "up")])

def outer():
    """Two frames, inner in the second."""
    left = frame("left", [row("tail", "M0", sd = "up")])
    right = frame("right", [cell("inner", subcell(inner))])
    place_rows([left, right], align = "bottom")

def layout():
    place_rows([rail("top", net("vdd")), row("loads", "M3 M4", sd = "down"), cell("sub", subcell(outer)), resistors("bias", "R0 R1 R2", tap = "down"), capacitors("cap", "C0", contacts = "left")])
"#;
    let refused = shown(nested_two_frames, 2);
    assert!(
        refused.contains(
            "the subcell `outer` draws the pair \"M1\" and \"M2\", which the subcell `inner` \
             draws, but has no axis"
        ) && refused.contains("in its one frame"),
        "{refused}"
    );
}

#[test]
fn a_subcell_pictures_two_passive_rows_only_with_top_to_bottom_before_place_rows() {
    let via_place = "def cap():\n    \"\"\"Two rows paired top to bottom.\"\"\"\n    \
                     upper = capacitor_units(\"upper\", \"C0\", legs = \"up\"); \
                     lower = capacitor_units(\"lower\", \"C0\", legs = \"down\"); \
                     place_rows([upper, \
                     lower], \
                     images = [(upper, lower)])\n\n\
                     def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \
                     \"M3 M4\", sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), \
                     row(\"tail\", \"M0\", sd = \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
                     cell(\"sub\", subcell(cap))])\n";
    let planned = shown(via_place, 1);
    assert!(
        planned.contains(
            "`images` makes `upper` and `lower` each other's images in a subcell without \
             `top_to_bottom()`"
        ),
        "{planned}"
    );

    // Calling `top_to_bottom()` before single-frame `place_rows(..., images = ...)`
    // is accepted, sets `Part.top_to_bottom = true` and `Part.top_to_bottom_devices`,
    // and populates `Expanded.top_to_bottom_axes` from `images` when `axis` is omitted.
    let with_t2b = "def cap():\n    \"\"\"Two rows paired top to bottom.\"\"\"\n    \
                    top_to_bottom()\n    \
                    c1 = capacitors(\"c1\", \"C1\", contacts = \"left\"); \
                    c2 = capacitors(\"c2\", \"C2\", contacts = \"left\"); place_rows([c1, \
                    c2], \
                    images = [(c1, c2)])\n    \
                    return interface(ports = [\n    \
                        expose(port(\"outn\"), contacts(c1, net(\"outn\"))[0]),\n    \
                        expose(port(\"outp\"), contacts(c2, net(\"outp\"))[0]),\n    \
                        expose(port(\"vss\"), contacts(c1, net(\"vss\"))[0]),\n    \
                    ])\n\n\
                    def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \
                    \"M3 M4\", sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), \
                    row(\"tail\", \"M0\", sd = \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
                    capacitors(\"cap\", \"C0\", contacts = \"left\"), \
                    cell(\"sub\", subcell(cap))])\n";
    let base = capacitor_pair_inputs(with_t2b).with_depth(1);
    let planned_t2b = plan(&base).unwrap_or_else(|e| panic!("plan failed: {e:?}"));
    let (_, cap_part) = planned_t2b
        .subcells
        .iter()
        .find(|(_, p)| p.name == "cap")
        .expect("cap subcell");
    assert!(!cap_part.axis);
    assert!(cap_part.top_to_bottom);
    assert_eq!(cap_part.top_to_bottom_devices, ["C1", "C2"]);
    let outputs = crate::run(&base.of_subcell(cap_part.clone()))
        .unwrap_or_else(|e| panic!("subcell run failed: {e:?}"));
    assert_eq!(outputs.expanded.top_to_bottom_axes.len(), 1);
    let axis_h = &outputs.expanded.top_to_bottom_axes[0];
    assert_eq!(axis_h.images.len(), 1);
    assert_eq!(
        (&axis_h.images[0].upper, &axis_h.images[0].lower),
        (&"c1".to_string(), &"c2".to_string())
    );

    // Calling `top_to_bottom(...)` with an explicit `axis` alongside `images`
    // records BOTH the explicit axis AND the passive row `images` in
    // `Expanded.top_to_bottom_axes`, so the drawing checks every source
    // against the passive pair's midpoint and refuses disagreement.
    let with_axis_and_images = "def cap():\n    \"\"\"Two rows paired top to bottom with explicit axis.\"\"\"\n    \
                                top_to_bottom(axis = \"off_axis\")\n    \
                                c1 = capacitors(\"c1\", \"C1\", contacts = \"left\"); \
                                c2 = capacitors(\"c2\", \"C2\", contacts = \"left\"); \
                                place_rows([c1, \
                                c2], \
                                images = [(c1, c2)])\n    \
                                [c1_vss] = contacts(c1, net(\"vss\"))\n    \
                                correspondence(\"off_axis\", [(c1_vss, c1_vss)], kind = \"mirror_y\", about = (c1_vss, c1_vss))\n    \
                                return interface(ports = [\n    \
                                    expose(port(\"outn\"), contacts(c1, net(\"outn\"))[0]),\n    \
                                    expose(port(\"outp\"), contacts(c2, net(\"outp\"))[0]),\n    \
                                    expose(port(\"vss\"), c1_vss),\n    \
                                ])\n\n\
                                def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \
                                \"M3 M4\", sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), \
                                row(\"tail\", \"M0\", sd = \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
                                capacitors(\"cap\", \"C0\", contacts = \"left\"), \
                                cell(\"sub\", subcell(cap))])\n";
    let base_both = capacitor_pair_inputs(with_axis_and_images).with_depth(1);
    let planned_both = plan(&base_both).unwrap_or_else(|e| panic!("plan failed: {e:?}"));
    let (_, both_part) = planned_both
        .subcells
        .iter()
        .find(|(_, p)| p.name == "cap")
        .expect("cap subcell");
    let outputs_both = crate::run(&base_both.of_subcell(both_part.clone()))
        .unwrap_or_else(|e| panic!("subcell run failed: {e:?}"));
    let [axis_both] = &outputs_both.expanded.top_to_bottom_axes[..] else {
        panic!("expected one AxisHeight");
    };
    assert_eq!(axis_both.correspondence, "off_axis");
    assert_eq!(axis_both.images.len(), 1);
    assert_eq!(
        (&axis_both.images[0].upper, &axis_both.images[0].lower),
        (&"c1".to_string(), &"c2".to_string())
    );

    // `top_to_bottom(...)` alone carries no credit for unverified transistor
    // pairs, whether called before or after `place_rows(...)` (including
    // `M1 / M2` side by side with a rail named as `axis`), and a wrapper
    // placing a rail-only `top_to_bottom` callee borrows neither the flag nor
    // pair credit.
    let after_place = r#"def core():
    upper = row("upper", "M1", sd = "up"); lower = row("lower", "M2", sd = "down"); place_rows([upper, lower])
    top_to_bottom()

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("sub", subcell(core)),
    ])
"#;
    let refused = shown(after_place, 1);
    assert!(
        refused.contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis"),
        "{refused}"
    );
    let unchecked_mos = r#"def core():
    top = rail("top", net("vss"))
    top_to_bottom(axis = top)
    place_rows([top, row("pair", "M1 / M2", sd = "up")])

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("sub", subcell(core)),
    ])
"#;
    let refused_mos = shown(unchecked_mos, 1);
    assert!(
        refused_mos
            .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis"),
        "{refused_mos}"
    );
    let borrowed_axis = r#"def tie():
    ground = rail("ground", net("vss"))
    top_to_bottom(axis = ground)
    place_rows([ground])

def core():
    place_rows([
        cell("borrowed", subcell(tie)),
        rail("top", net("vss")),
        row("pair", "M1 / M2", sd = "up"),
    ])

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("sub", subcell(core)),
    ])
"#;
    let refused_borrowed = shown(borrowed_axis, 2);
    assert!(
        refused_borrowed
            .contains("the subcell `core` draws the pair \"M1\" and \"M2\", but has no axis"),
        "{refused_borrowed}"
    );

    // A wrapper around a top-to-bottom passive subcell composes verified
    // `top_to_bottom_devices` without inheriting `top_to_bottom` unless it
    // calls `top_to_bottom(axis = inner)` itself; relying on a wrapper
    // without its own `top_to_bottom` as `axis` is refused at the host.
    let nested_wrapper = |wrapper_t2b: &str| {
        format!(
            "def cap():\n    top_to_bottom()\n    \
             c1 = capacitors(\"c1\", \"C1\", contacts = \"left\"); \
             c2 = capacitors(\"c2\", \"C2\", contacts = \"left\"); place_rows([c1, \
             c2], \
             images = [(c1, c2)])\n    \
             return interface(ports = [\n    \
                 expose(port(\"outn\"), contacts(c1, net(\"outn\"))[0]),\n    \
                 expose(port(\"outp\"), contacts(c2, net(\"outp\"))[0]),\n    \
                 expose(port(\"vss\"), contacts(c1, net(\"vss\"))[0]),\n    \
             ])\n\n\
             def wrapper():\n    inner = cell(\"inner\", subcell(cap))\n    {wrapper_t2b}\
             place_rows([inner])\n    \
             return interface(ports = [\n    \
                 expose(port(\"outn\"), contacts(inner, net(\"outn\"))[0]),\n    \
                 expose(port(\"outp\"), contacts(inner, net(\"outp\"))[0]),\n    \
                 expose(port(\"vss\"), contacts(inner, net(\"vss\"))[0]),\n    \
             ])\n\n\
             def layout():\n    \
             sub = cell(\"sub\", subcell(wrapper))\n    \
             left = frame(\"left\", [sub], top_to_bottom = True, axis = sub)\n    \
             side = frame(\"side\", [rail(\"top\", net(\"vdd\")), row(\"loads\", \"M3 M4\", sd = \"down\"), \
             row(\"pair\", \"M1 M2\", sd = \"up\"), row(\"tail\", \"M0\", sd = \"up\"), \
             resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
             capacitors(\"cap\", \"C0\", contacts = \"left\")])\n    \
             place_rows([left, side], align = \"bottom\")\n"
        )
    };
    let implicit_inputs = capacitor_pair_inputs(&nested_wrapper("")).with_depth(2);
    let implicit_plan = plan(&implicit_inputs).unwrap_or_else(|e| panic!("plan failed: {e:?}"));
    let (_, implicit_wrapper) = implicit_plan
        .subcells
        .iter()
        .find(|(_, p)| p.name == "wrapper")
        .expect("wrapper part");
    assert!(!implicit_wrapper.top_to_bottom);
    assert_eq!(implicit_wrapper.top_to_bottom_devices, ["C1", "C2"]);
    let explicit_inputs =
        capacitor_pair_inputs(&nested_wrapper("top_to_bottom(axis = inner)\n    ")).with_depth(2);
    let explicit_plan = plan(&explicit_inputs).unwrap_or_else(|e| panic!("plan failed: {e:?}"));
    let (_, explicit_wrapper) = explicit_plan
        .subcells
        .iter()
        .find(|(_, p)| p.name == "wrapper")
        .expect("wrapper part");
    assert!(explicit_wrapper.top_to_bottom);
    assert_eq!(explicit_wrapper.top_to_bottom_devices, ["C1", "C2"]);

    // In `frame(...)` inside a multi-frame subcell, `images` is still refused.
    let via_frame = "def cap():\n    \"\"\"Two rows in a frame.\"\"\"\n    \
                     upper = capacitor_units(\"upper\", \"C0\", legs = \"up\"); \
                     lower = capacitor_units(\"lower\", \"C0\", legs = \"down\"); \
                     f = frame(\"f\", [upper, \
                     lower], \
                     images = [(upper, lower)])\n    \
                     t = frame(\"t\", [rail(\"tie\", net(\"vss\"))])\n    \
                     place_rows([f, t], align = \"bottom\")\n\n\
                     def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \
                     \"M3 M4\", sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), \
                     row(\"tail\", \"M0\", sd = \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
                     cell(\"sub\", subcell(cap))])\n";
    let planned = shown(via_frame, 1);
    assert!(
        planned.contains(
            "`images` makes `upper` and `lower` each other's images in a subcell of frames side \
             by side"
        ),
        "{planned}"
    );
    // A row paired with itself in a subcell is allowed, as Stick's front end
    // allows a middle band that is its own image.
    let self_imaged = "def cap():\n    \"\"\"One row as its own image.\"\"\"\n    \
                       own = capacitors(\"own\", \"C0\", contacts = \"right\"); place_rows([own], \
                       images = [(own, own)])\n\n\
                       def layout():\n    place_rows([rail(\"top\", net(\"vdd\")), row(\"loads\", \
                       \"M3 M4\", sd = \"down\"), row(\"pair\", \"M1 M2\", sd = \"up\"), \
                       row(\"tail\", \"M0\", sd = \"up\"), resistors(\"bias\", \"R0 R1 R2\", tap = \"down\"), \
                       cell(\"sub\", subcell(cap))])\n";
    assert_eq!(
        shown(self_imaged, 1),
        "1 cap: devices [\"C0\"], instances [], subcells [], ports [\"bias\", \"vss\"], axis false\n"
    );

    // Inside a one-frame subcell whose unrelated mirrored row supplies an axis,
    // an unpaired capacitor pair is refused already at `plan` (requiring
    // explicit `left_to_right_devices` or `top_to_bottom_devices`) naming both
    // `|` and `top_to_bottom(...)` before single-frame `place_rows(..., images = ...)`.
    let subcell_unpaired = r#"def core():
    place_rows([
        row("pair", "M1 | M2", sd = "up"),
        rail("ground", net("vss")),
        capacitor_units("upper", "C1", legs = "up"),
        capacitor_units("lower", "C2", legs = "down"),
    ])

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("sub", subcell(core)),
    ])
"#;
    let base = capacitor_pair_inputs(subcell_unpaired).with_depth(1);
    let errors = plan(&base).expect_err("unpaired C1+C2 beside M1 | M2 must be refused at plan");
    let message = &errors[0].message;
    assert!(
        message
            .contains("`top_to_bottom(...)` before single-frame `place_rows(..., images = ...)`"),
        "{message}"
    );
    assert!(
        !message.contains("`images` on `frame`"),
        "subcell refusal must not offer `images` on `frame`: {message}"
    );
}

// ---- A capacitor drawn in part ----

/// The fixtures' inputs of `text` with capacitors that rows of capacitor
/// units draw in part beside C0, each 5 um square but CL, 5 by 8 um: CA, of
/// 4 units from outp to vss; CB, of 2 from mid to vss; CC, of 1 from mid to
/// bias, so that mid is CB's and CC's alone; and CL, of 2 from outn to vss.
fn units_inputs(text: &str) -> crate::Inputs {
    use circuit_rust_proto::ledare::{Device, PdkCapacitor, device, module};
    let mut package = crate::testing::package();
    let top = package.top.clone();
    let block = (package.modules.iter_mut())
        .find(|m| m.name == top)
        .expect("the block's module");
    let Some(module::Body::Netlist(netlist)) = &mut block.body else {
        panic!("the block's netlist");
    };
    let template = netlist
        .devices
        .iter()
        .find_map(|d| match &d.kind {
            Some(device::Kind::PdkCapacitor(c)) if d.name == "C0" => Some(c.as_ref().clone()),
            _ => None,
        })
        .expect("C0");
    for (name, a, b, length_nm, multiplier) in [
        ("CA", "outp", "vss", 5000, 4),
        ("CB", "mid", "vss", 5000, 2),
        ("CC", "mid", "bias", 5000, 1),
        ("CL", "outn", "vss", 8000, 2),
    ] {
        netlist.devices.push(Device {
            name: name.to_string(),
            kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                a: a.to_string(),
                b: b.to_string(),
                length_nm,
                multiplier,
                ..template.clone()
            }))),
            ..Default::default()
        });
    }
    netlist.nets.push("mid".to_string());
    crate::Inputs::new(
        NAME,
        text.to_string(),
        crate::testing::parameters(),
        package,
        crate::testing::pdk(),
    )
    .expect("the inputs")
}

/// A script whose subcell `s` draws `s`'s units and places `t`, which
/// draws `t`'s, and whose own layout draws the fixtures' devices, `own`'s
/// units, CL's two units turned as `turned` says, and places `s` and `u`,
/// which draws `u`'s units.
fn tiles(t: &str, s: &str, u: &str, own: &str, turned: &str) -> String {
    format!(
        r#"def t():
    """Units of `t`'s."""
    place_rows([capacitor_units("t", "{t}", legs = "down")])

def s():
    """Units of `s`'s, over `t`."""
    place_rows([capacitor_units("s", "{s}", legs = "down"), cell("ts", subcell(t))])

def u():
    """Units of `u`'s."""
    place_rows([capacitor_units("u", "{u}", legs = "down")])

def layout():
    """The fixtures' devices, units of its own, `s` and `u`."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        capacitor_units("own", "{own}", legs = "down"{turned}),
        cell("ss", subcell(s)),
        cell("us", subcell(u)),
    ])
"#
    )
}

/// The plan of `text` with [`units_inputs`], at a depth of 2, each
/// subcell's level, part and units a line, or each error rendered at its
/// place.
fn units_shown(text: &str) -> String {
    match plan(&units_inputs(text).with_depth(2)) {
        Ok(plan) => plan
            .subcells
            .iter()
            .map(|(level, part)| {
                let units: Vec<String> = (part.units.iter())
                    .map(|u| format!("{} {}", u.device, u.count))
                    .collect();
                format!(
                    "{level} {}: devices {:?}, units {units:?}, ports {:?}\n",
                    part.name, part.devices, part.ports
                )
            })
            .collect(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

#[test]
fn a_part_counts_the_units_that_its_subtree_draws_of_a_capacitor_in_part() {
    // CA's four units, one each in the block's own layout, `s`, its callee
    // `t` and `u`; CB's two, one in `s` and one in `t`, whole in `s`'s
    // subtree, so that mid, which CB and CC alone join, crosses `t`'s cut
    // and not `s`'s.
    assert_eq!(
        units_shown(&tiles("CA CB", "CA CB CC", "CA", "CA CL CL", "")),
        "2 t: devices [\"CA\", \"CB\"], units [\"CA 1\", \"CB 1\"], ports [\"mid\", \"outp\", \
         \"vss\"]\n\
         1 s: devices [\"CA\", \"CB\", \"CC\"], units [\"CA 2\"], ports [\"bias\", \"outp\", \
         \"vss\"]\n\
         1 u: devices [\"CA\"], units [\"CA 1\"], ports [\"outp\", \"vss\"]\n"
    );
}

#[test]
fn the_plan_refuses_units_in_part_that_sum_to_other_than_the_multiplier() {
    let text = tiles("CA CB", "CA CA CB CC", "CA", "CA CL CL", "");
    assert_eq!(
        units_shown(&text).lines().next().unwrap_or_default(),
        "test.stk.star:13:5: \"CA\" has 4 units in the schematic, but the layouts that draw it \
         in rows of capacitor units draw 5 between them, 1 in the block's own layout, 1 in the \
         subcell `t`, 2 in the subcell `s`, 1 in the subcell `u`: a capacitor drawn in part \
         draws as many units in all as its multiplier"
    );
}

#[test]
fn the_plan_refuses_a_capacitor_that_isnt_square_turned_a_quarter_in_one_layout_alone() {
    // CL's units in the block's own layout turned a quarter, and in `u`
    // upright.
    let text = tiles(
        "CA CB",
        "CA CB CC",
        "CA CL",
        "CA CL",
        ", turned = {part(\"CL\"): 90}",
    );
    assert_eq!(
        units_shown(&text).lines().next().unwrap_or_default(),
        "test.stk.star:11:17: \"CL\" isn't square, but its units in the block's own layout stand \
         turned a quarter in the block's frame and those in the subcell `u` don't, each layout's \
         rows' turn composed with the turns of the rows of cells that place it: turn them alike, \
         a quarter and three quarters alike, as LVS compares one width and one length for all of \
         a capacitor's units"
    );
    // Turned alike, three quarters in `u`.
    let text = tiles(
        "CA CB",
        "CA CB CC",
        "CA CL",
        "CA CL",
        ", turned = {part(\"CL\"): 90}",
    )
    .replace(
        "capacitor_units(\"u\", \"CA CL\", legs = \"down\")",
        "capacitor_units(\"u\", \"CA CL\", legs = \"down\", turned = {part(\"CL\"): 270})",
    );
    assert!(
        units_shown(&text).starts_with("2 t:"),
        "{}",
        units_shown(&text)
    );
}

/// A script that draws the pair C1 and C2 in part: one unit of each in the
/// block's own mirrored row, and the rest in two tiles, `tile(0)` of
/// `first`'s rows and `tile(1)` of `second`'s, each a pattern, `;` between
/// rows, which `tiles` places in two rows of cells, the second `call`'s.
fn paired_tiles(first: &str, second: &str, call: &str) -> String {
    format!(
        r#"PATTERNS = ["{first}", "{second}"]

def tile(g):
    """Units of C1 and C2, a row of each of its patterns."""
    patterns = PATTERNS[g].split(";")
    place_rows([
        capacitor_units("r%d%d" % (g, k), pattern, legs = "down")
        for k, pattern in enumerate(patterns)
    ])

def tiles():
    """The two tiles in a column."""
    place_rows([cell("a", subcell(tile, 0)), {call}])

def layout():
    """The fixtures' devices, a unit of each of its own, and `tiles`."""
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        capacitor_units("own", "C1 | C2", legs = "down"),
        cell("ts", subcell(tiles)),
    ])
"#
    )
}

/// The plan of `text` with [`pair_inputs`] of `units` units each, at a
/// depth of 2, each subcell's level, the pairs that its part pictures and
/// its axis a line, or each error rendered at its place.
fn pictured_shown(text: &str, units: i32) -> String {
    match plan(&pair_inputs(text, Some(units)).with_depth(2)) {
        Ok(plan) => plan
            .subcells
            .iter()
            .map(|(level, part)| {
                format!(
                    "{level} {}: pictured {:?}, axis {}\n",
                    part.name, part.pictured, part.axis
                )
            })
            .collect(),
        Err(diagnostics) => diagnostics
            .iter()
            .map(|diagnostic| diagnostic.render(NAME, text))
            .collect(),
    }
}

#[test]
fn a_part_states_the_pairs_that_it_pictures_about_its_axis() {
    let second = "cell(\"b\", subcell(tile, 1))";
    // Each tile a mirrored row, and `tiles` of two such tiles, each alone
    // in its row of cells, the second turned a half or mirrored too.
    for call in [
        second.to_string(),
        second.replace("))", "), turned = 180)"),
        second.replace("))", "), mirrored = True)"),
    ] {
        assert_eq!(
            pictured_shown(&paired_tiles("C1 | C2", "C2 | C1", &call), 3),
            "2 tile(0): pictured [\"C1\", \"C2\"], axis true\n\
             2 tile(1): pictured [\"C1\", \"C2\"], axis true\n\
             1 tiles: pictured [\"C1\", \"C2\"], axis true\n",
            "{call}"
        );
    }
    // A tile with a row of units without an axis beside its mirrored row
    // pictures nothing, nor does the subcell that places it, though both
    // have an axis.
    assert_eq!(
        pictured_shown(&paired_tiles("C1 | C2", "C1 | C2;C1 C2", second), 4),
        "2 tile(0): pictured [\"C1\", \"C2\"], axis true\n\
         2 tile(1): pictured [], axis true\n\
         1 tiles: pictured [], axis true\n"
    );
    // A tile without an axis the plan refuses, so no part states it.
    assert!(
        pictured_shown(&paired_tiles("C1 | C2", "C1 C2", second), 3)
            .contains("the subcell `tile(1)` draws the pair \"C1\" and \"C2\""),
    );
}

#[test]
fn the_plan_refuses_a_capacitor_in_a_row_of_its_own_and_in_units_elsewhere() {
    let text = tiles("CA CB", "CA CB CC", "CA", "CL CL", "").replace(
        "capacitors(\"cap\", \"C0\", contacts = \"left\"),",
        "capacitors(\"cap\", \"C0\", contacts = \"left\"),\n        capacitors(\"whole\", \"CA\", \
         contacts = \"left\"),",
    );
    assert_eq!(
        units_shown(&text).lines().next().unwrap_or_default(),
        "test.stk.star:3:17: \"CA\" is drawn by a row of its own in the block's own layout, and \
         the subcell `t` draws units of it in rows of capacitor units: a capacitor that a row of \
         its own draws is whole, in one layout, and only one that rows of capacitor units alone \
         draw stands in part in several, each some of its units"
    );
}

#[test]
fn a_subcells_run_refuses_a_net_of_a_capacitor_in_part_that_it_doesnt_export() {
    let text = tiles("CA CB", "CA CB CC", "CA", "CA CL CL", "");
    let plan = plan(&units_inputs(&text).with_depth(2)).expect("the plan");
    let (_, part) = (plan.subcells.iter())
        .find(|(_, part)| part.name == "t")
        .expect("t's part");
    let inputs = units_inputs(&text).with_depth(2).of_subcell(part.clone());
    assert_eq!(
        ran(&inputs, &text),
        "test.stk.star:1:5: \"mid\" crosses the cut of the subcell `t`, as \"CB\", of whose 2 \
         units it draws 1, the rest standing outside it, joins it: the subcell exports it \
         in `interface(ports = [...])`, and it doesn't"
    );
}

#[test]
fn both_axes_subcell_populates_left_to_right_and_top_to_bottom_devices() {
    let text = r#"def caps():
    """C1 | C2 over C2 | C1: mirrored both left to right and top to bottom."""
    top_to_bottom()
    upper = capacitor_units("upper", "C1 | C2", legs = "up"); lower = capacitor_units("lower", "C2 | C1", legs = "down"); place_rows(
        [
            upper,
            rail("tie", net("vss")),
            lower,
        ],
        images = [(upper, lower)],
    )

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        row("pair", "M1 | M2", sd = "up"),
        row("tail", "M0", sd = "up"),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
        cell("stage", subcell(caps)),
    ])
"#;
    let planned = plan(&pair_inputs(text, Some(2)).with_depth(1)).expect("plan succeeds");
    let (_, part) = planned
        .subcells
        .iter()
        .find(|(_, p)| p.name == "caps")
        .expect("caps part");
    assert!(part.axis);
    assert!(part.top_to_bottom);
    assert_eq!(part.left_to_right_devices, vec!["C1", "C2"]);
    assert_eq!(part.top_to_bottom_devices, vec!["C1", "C2"]);
}

#[test]
fn wrapper_borrowing_vertical_axis_from_unpaired_callee_is_refused() {
    let text = r#"def tie():
    place_rows([
        rail("ground", net("vss")),
        row("tail", "M0 | M0", sd = "up"),
    ])

def core():
    place_rows([
        cell("borrowed", subcell(tie)),
        row("pair", "M1 / M2", sd = "up"),
    ])

def layout():
    place_rows([
        rail("top", net("vdd")),
        row("loads", "M3 M4", sd = "down"),
        cell("stage", subcell(core)),
        resistors("bias", "R0 R1 R2", tap = "down"),
        capacitors("cap", "C0", contacts = "left"),
    ])
"#;
    let errors = plan(&inputs(text).with_depth(2))
        .expect_err("borrowing M0 | M0 axis for unmirrored M1 / M2 must be refused");
    let joined: String = errors
        .iter()
        .map(|d| d.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        joined.contains(
            "the subcell `core` draws the pair \"M1\" and \"M2\", but its vertical axis (`|`) \
             does not mirror them as images"
        ),
        "{joined}"
    );
}
