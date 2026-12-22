// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of tiles, subcells that each draw some of a capacitor's units: what
//! each draws, that together they draw the whole, and their axes and cuts.

use crate::tests::fixtures::{resolved_with, schematic};
use crate::*;

/// The facts of a symmetric pair of MIM capacitors, C1 and C2, of two units
/// each, their top plates on top and their bottom plates on bn and bp, as
/// paired_tiles_test's `paired` declares them: square where `square` holds,
/// 5 um by 5 um, else 5 um by 8 um.
fn tiled_facts(square: bool) -> Facts {
    let cap = |b: &str| Device {
        kind: DeviceKind::Capacitor,
        terminals: [("a", "top"), ("b", b)]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let port = |role: Role| Port { role };
    let layers = ["m1", "m2", "m3", "m4", "m5"].map(String::from);
    Facts {
        module: schematic(&["top", "bn", "bp", "vss"]),
        devices: [("C1".to_string(), cap("bn")), ("C2".to_string(), cap("bp"))].into(),
        ports: [
            ("top".to_string(), port(Role::Signal)),
            ("bn".to_string(), port(Role::Signal)),
            ("bp".to_string(), port(Role::Signal)),
            ("vss".to_string(), port(Role::Ground)),
        ]
        .into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: vec![("C1".to_string(), "C2".to_string())],
        images: [("bn", "bp"), ("bp", "bn")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into(),
        pdk: PdkLayers {
            layers: layers.clone().into(),
            metals: layers.to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: [("C1", 2), ("C2", 2)]
            .map(|(c, n)| (c.to_string(), n))
            .into(),
        unit_sizes: Default::default(),
        capacitors: ["C1", "C2"]
            .map(|c| {
                let capacitor = cuts::Capacitor {
                    multiplier: 2,
                    square,
                };
                (c.to_string(), capacitor)
            })
            .into(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    }
}

/// A tile of [`tiled_facts`]' block, the subcell `name`: a row of capacitor
/// units, `row`, of `pattern`, `keywords` after its legs, which leave down
/// into a channel whose track takes the feet of each net of `feet` to a
/// column of the net, the first's left of the row and the second's right,
/// its pads strapped to a column of top on each side, every column a pin
/// from edge to edge; and, where `frames` is 2, a second frame of a tap row
/// of vss.
fn tile(
    name: &str,
    row: &str,
    pattern: &str,
    keywords: &str,
    feet: &[&str],
    frames: usize,
) -> String {
    let column =
        |net: &str| format!("{net}_col := column(net(\"{net}\"), to = [\"bottom\", \"top\"])");
    let (left, right) = match feet {
        [left] => (vec![*left], Vec::new()),
        [left, right] => (vec![*left], vec![*right]),
        _ => panic!("one or two nets of feet"),
    };
    let joins: Vec<String> = (left
        .iter()
        .map(|net| format!("wire(net(\"{net}\"), {net}_col, contacts({row}), layer = \"m5\")")))
    .chain(
        right
            .iter()
            .map(|net| format!("wire(net(\"{net}\"), contacts({row}), {net}_col, layer = \"m5\")")),
    )
    .collect();
    let second = if frames == 2 {
        "            frame(
                columns = [
                    left_end(low),
                    right_end(low),
                ],
                rows = [
                    low := rail(net(\"vss\")),
                ],
            ),
"
    } else {
        ""
    };
    let mut ports = vec![
        "                expose(port(\"top\"), sites = {\"l\": top_left, \"r\": top_right}),\n"
            .to_string(),
    ];
    for net in feet {
        ports.push(format!(
            "                expose(port(\"{net}\"), {net}_col),\n"
        ));
    }
    if frames == 2 {
        ports.push("                expose(port(\"vss\"), low),\n".to_string());
    }
    format!(
        "def {name}():
    return layout(
        frames = [
            frame(
                columns = [
                    top_left := column(net(\"top\"), to = [\"bottom\", \"top\"]),
{left_columns}                    left_end({row}),
                    right_end({row}),
{right_columns}                    top_right := column(net(\"top\"), to = [\"bottom\", \"top\"]),
                ],
                rows = [
                    {row} := capacitor_units(\"{pattern}\", legs = \"down\"{keywords}),
                    feet := track({wires}),
                ],
                straps = [
                    strap(net(\"top\"), top_left, contacts({row}), top_right, layer = \"m5\"),
                ],
            ),
{second}        ],
        interface = interface(
            ports = [
{ports}            ],
        ),
    )


",
        left_columns = left
            .iter()
            .map(|net| format!("                    {},\n", column(net)))
            .collect::<String>(),
        right_columns = right
            .iter()
            .map(|net| format!("                    {},\n", column(net)))
            .collect::<String>(),
        wires = joins.join(", "),
        ports = ports.concat(),
    )
}

/// A block of [`tiled_facts`]' that places each of `subcells`, a subcell's
/// name and its row of cells' keywords after its call, in a row of cells of
/// its own, labelled `p0`, `p1`, ..., over `rows`, each a band's label and
/// its definition, and a tie, after the defs `defs`.
fn tiled_block(defs: &str, subcells: &[(&str, &str)], rows: &[(&str, &str)]) -> String {
    let labels: Vec<String> = (0..subcells.len()).map(|k| format!("p{k}")).collect();
    let cells: String = (subcells.iter().zip(&labels))
        .map(|((name, keywords), label)| {
            format!("                {label} := cell({name}(){keywords}),\n")
        })
        .chain((rows.iter()).map(|(label, row)| format!("                {label} := {row},\n")))
        .collect();
    let bands: Vec<&str> = (labels.iter().map(String::as_str))
        .chain(rows.iter().map(|(label, _)| *label))
        .chain(["tie"])
        .collect();
    let bands = bands.join(", ");
    format!(
        "{defs}layout(
    frames = [
        frame(
            columns = [
                left_end({bands}),
                right_end({bands}),
            ],
            rows = [
{cells}                tie := rail(net(\"vss\")),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"vss\"), tie),
        ],
    ),
)
"
    )
}

#[test]
fn a_tiles_part_counts_its_units_of_a_capacitor_that_it_draws_in_part() {
    // Two tiles, each one unit of C1 and one of C2 about its axis, as
    // paired_tiles_test's `paired` draws them: each owns both, counts one
    // unit of each, pictures the pair, and has both of C1's and C2's nets
    // as ports, as the rest of each stands outside its cut.
    let defs = tile("t0", "r0", "C1 | C2", "", &["bn", "bp"], 1)
        + &tile("t1", "r1", "C1 | C2", "", &["bn", "bp"], 1);
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let variant = resolved_with(&text, &tiled_facts(true)).unwrap();
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let tile_part = |name: &str| Part {
        name: name.into(),
        devices: strings(&["C1", "C2"]),
        instances: Vec::new(),
        subcells: Vec::new(),
        ports: strings(&["bn", "bp", "top"]),
        axis: true,
        units: vec![("C1".to_string(), 1), ("C2".to_string(), 1)],
        pictured: strings(&["C1", "C2"]),
        top_to_bottom: false,
        top_to_bottom_devices: Vec::new(),
        left_to_right_devices: strings(&["C1", "C2"]),
    };
    let found: Vec<&Part> = variant.subcells.iter().map(|s| &s.part).collect();
    assert_eq!(found, [&tile_part("t0"), &tile_part("t1")]);
    // Its message reads back as itself.
    use buffa::Message;
    assert_eq!(
        Part::decode(&found[0].message().encode_to_vec()),
        Ok(found[0].clone())
    );
    // What its subtree holds of each, for the centroid guard: its count of
    // a capacitor drawn in part, every unit of one that it names whole.
    assert_eq!((found[0].holds("C1", 2), found[0].holds("C2", 2)), (1, 1));
    // Placed by `tiles`, at level 1, which draws every unit of each through
    // them, and so counts none and pictures none, but owns both, has their
    // axis, and pins C1's and C2's nets, which are ports of the block.
    let tiles = "def tiles():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(upper, lower),
                    right_end(upper, lower),
                ],
                rows = [
                    upper := cell(t0()),
                    lower := cell(t1()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"top\"), sites = {\"u\": contact_set(upper, net(\"top\")), \"l\": contact_set(lower, net(\"top\"))}),
                expose(port(\"bn\"), sites = {\"u\": contact_set(upper, net(\"bn\")), \"l\": contact_set(lower, net(\"bn\"))}),
                expose(port(\"bp\"), sites = {\"u\": contact_set(upper, net(\"bp\")), \"l\": contact_set(lower, net(\"bp\"))}),
            ],
        ),
    )


";
    let through = tiled_block(&(defs.clone() + tiles), &[("tiles", "")], &[]);
    let variant = resolved_with(&through, &tiled_facts(true)).unwrap();
    let placer = (variant.subcells.iter())
        .find(|s| s.name == "tiles")
        .expect("the placer");
    assert_eq!(
        placer.part,
        Part {
            name: "tiles".into(),
            devices: strings(&["C1", "C2"]),
            instances: Vec::new(),
            subcells: strings(&["t0", "t1"]),
            ports: strings(&["bn", "bp", "top"]),
            axis: true,
            units: Vec::new(),
            pictured: Vec::new(),
            top_to_bottom: false,
            top_to_bottom_devices: Vec::new(),
            left_to_right_devices: strings(&["C1", "C2"]),
        }
    );
    assert_eq!(placer.part.holds("C1", 2), 2);
}

#[test]
fn a_capacitor_that_tiles_draw_in_part_is_held_to_its_multiplier_and_its_turns() {
    let both = |name: &str, row: &str, keywords: &str| {
        tile(name, row, "C1 | C2", keywords, &["bn", "bp"], 1)
    };
    // One tile alone draws one of each two units: refused at the block's
    // layout, naming each diagram's count.
    let alone = tiled_block(&both("t0", "r0", ""), &[("t0", "")], &[]);
    let refused = resolved_with(&alone, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m
            == "\"C1\" has 2 units in the schematic, but the diagrams that draw it in rows of \
                capacitor units draw 1 between them, 1 in the subcell `t0`: a capacitor drawn \
                in part draws as many units in all as its multiplier"),
        "{refused:?}"
    );
    // A row of its own in the block's own layout beside the tiles' units.
    let defs = both("t0", "r0", "") + &both("t1", "r1", "");
    let whole = tiled_block(
        &defs,
        &[("t0", ""), ("t1", "")],
        &[("own", "capacitors(\"C1\", contacts = \"left\")")],
    );
    let refused = resolved_with(&whole, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "\"C1\" is drawn by a row of its own in the block's own layout, and the subcell `t0` \
             draws units of it in rows of capacitor units"
        )),
        "{refused:?}"
    );
    // Units that aren't square, turned a quarter in one tile and not in the
    // other: refused at the later tile's row.
    let defs = both(
        "t0",
        "r0",
        ", turned = {part(\"C1\"): 90, part(\"C2\"): 90}",
    ) + &both("t1", "r1", "");
    let turned = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&turned, &tiled_facts(false)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "\"C1\" isn't square, but its units in the subcell `t0` stand turned a quarter in \
             the block's frame and those in the subcell `t1` don't"
        )),
        "{refused:?}"
    );
    // Square, they may stand turned alike or not.
    assert!(resolved_with(&turned, &tiled_facts(true)).is_ok());
    // Not square, turned a quarter in one tile and three quarters in the
    // other: alike, as LVS compares them.
    let defs = both(
        "t0",
        "r0",
        ", turned = {part(\"C1\"): 90, part(\"C2\"): 90}",
    ) + &both(
        "t1",
        "r1",
        ", turned = {part(\"C1\"): 270, part(\"C2\"): 270}",
    );
    let alike = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    assert!(resolved_with(&alike, &tiled_facts(false)).is_ok());
    // A tile that draws the pair, turned a quarter by its row of cells, is
    // refused for good, as the turn would lay its axis across the block's.
    let defs = both("t0", "r0", "") + &both("t1", "r1", "");
    let quarter = tiled_block(&defs, &[("t0", ""), ("t1", ", turned = 90")], &[]);
    let refused = resolved_with(&quarter, &tiled_facts(true)).unwrap_err();
    assert!(
        refused.iter().any(|m| m.starts_with(
            "the subcell `t1` is turned 90, but draws a pair of the schematic's about its axis"
        )),
        "{refused:?}"
    );
}

#[test]
fn a_pair_in_tiles_stands_as_many_units_of_each_member_in_each() {
    // Each tile draws both units of one member: the pair stands apart in
    // two tiles, refused at each tile's row, naming its counts.
    let defs =
        tile("t0", "r0", "C1 C1", "", &["bn"], 1) + &tile("t1", "r1", "C2 C2", "", &["bp"], 1);
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&text, &tiled_facts(true)).unwrap_err();
    for (tile, (m, n)) in [("t0", (2, 0)), ("t1", (0, 2))] {
        let words = format!(
            "the subcell `{tile}` draws {m} units of \"C1\" and {n} of \"C2\", a pair of the \
             schematic's that several diagrams draw: each diagram that draws units of a pair's \
             member draws as many of the other, its mirrored rows of units and its tiles \
             picturing the pair about its axis"
        );
        assert!(refused.contains(&words), "{tile}: {refused:?}");
    }
}

#[test]
fn a_tile_that_draws_a_pair_in_part_has_one_axis() {
    // A tile whose row of units has no `|`, or whose row with one stands
    // in one frame of two, which have no one axis: each refused, as a tile
    // that draws a pair, some units of each member, pictures it about its
    // axis.
    for (pattern, frames) in [("C1 C2", 1), ("C1 | C2", 2)] {
        let defs = tile("t0", "r0", pattern, "", &["bn", "bp"], frames)
            + &tile("t1", "r1", "C1 | C2", "", &["bn", "bp"], 1);
        let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
        let refused = resolved_with(&text, &tiled_facts(true)).unwrap_err();
        assert!(
            refused.iter().any(|m| m
                .starts_with("the subcell `t0` draws the pair \"C1\" and \"C2\", but has no axis")),
            "{pattern} in {frames} frames: {refused:?}"
        );
    }
}

#[test]
fn a_subcell_pictures_rows_of_units_only_under_whole_frame_mirror_y() {
    // Two rows of units whose legs leave opposite ways under a whole-frame
    // `mirror_y` in a subcell are accepted, carrying `top_to_bottom = true`
    // and `top_to_bottom_devices = ["C1", "C2"]` with `axis = false`.
    let text = "def half():
    return layout(
        frames = [
            frame(
                columns = [
                    top_col := column(net(\"top\"), to = [\"bottom\", \"top\"]),
                    left_end(upper, tie, lower),
                    right_end(upper, tie, lower),
                    bn_col := column(net(\"bn\"), to = [\"bottom\", \"top\"]),
                    bp_col := column(net(\"bp\"), to = [\"bottom\", \"top\"]),
                ],
                rows = [
                    upper_feet := track(wire(net(\"bn\"), contacts(upper), bn_col, layer = \"m5\")),
                    upper := capacitor_units(\"C1 C1\", legs = \"up\"),
                    tie := rail(net(\"vss\")),
                    lower := capacitor_units(\"C2 C2\", legs = \"down\"),
                    lower_feet := track(wire(net(\"bp\"), contacts(lower), bp_col, layer = \"m5\")),
                ],
                straps = [
                    strap(net(\"top\"), top_col, contacts(upper), layer = \"m5\"),
                    strap(net(\"top\"), top_col, contacts(lower), layer = \"m5\"),
                ],
                symmetry = [
                    mirror_y(nets = schematic()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"top\"), top_col),
                expose(port(\"bn\"), bn_col),
                expose(port(\"bp\"), bp_col),
                expose(port(\"vss\"), tie),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(s),
                right_end(s),
            ],
            rows = [
                s := cell(half()),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"top\"), contact_set(s, net(\"top\"))),
            expose(port(\"bn\"), contact_set(s, net(\"bn\"))),
            expose(port(\"bp\"), contact_set(s, net(\"bp\"))),
            expose(port(\"vss\"), contact_set(s, net(\"vss\"))),
        ],
    ),
)
";
    let ok = resolved_with(text, &tiled_facts(true)).unwrap();
    let half = ok.subcells.iter().find(|s| s.name == "half").expect("half");
    assert!(!half.part.axis);
    assert!(half.part.top_to_bottom);
    assert_eq!(half.part.top_to_bottom_devices, ["C1", "C2"]);

    // Without a whole-frame `mirror_y` (`within` or `half_turn` alone), the
    // subcell is still refused.
    for (sym, kind) in [
        (
            "mirror_y(nets = schematic(), within = [upper, lower]),",
            "mirror_y",
        ),
        ("half_turn(nets = schematic()),", "half_turn"),
    ] {
        let scoped = text.replace("mirror_y(nets = schematic()),", sym);
        let refused = resolved_with(&scoped, &tiled_facts(true)).unwrap_err();
        let expected = format!(
            "this `{kind}` makes the rows of capacitor units `upper` and `lower` each other's \
             images in a subcell without a whole-frame `mirror_y`"
        );
        assert!(
            refused.iter().any(|m| m.contains(&expected)),
            "{sym}: {refused:?}"
        );
    }
}

/// The facts of one MIM capacitor, CM, of two units, from top, a port, to
/// mid, a net of the block's that no port and no other device has.
fn split_facts() -> Facts {
    let mut facts = tiled_facts(true);
    facts.module = schematic(&["top", "mid", "vss"]);
    facts.devices = [(
        "CM".to_string(),
        Device {
            kind: DeviceKind::Capacitor,
            terminals: [("a", "top"), ("b", "mid")]
                .map(|(t, n)| (t.to_string(), n.to_string()))
                .into(),
        },
    )]
    .into();
    facts.ports.retain(|net, _| net == "top" || net == "vss");
    facts.pairs = Vec::new();
    facts.images = Default::default();
    facts.units = [("CM".to_string(), 2)].into();
    facts.capacitors = [(
        "CM".to_string(),
        cuts::Capacitor {
            multiplier: 2,
            square: true,
        },
    )]
    .into();
    facts
}

#[test]
fn a_net_inside_a_capacitor_drawn_in_part_crosses_each_tiles_cut_and_not_its_placers() {
    // CM's units, one in each tile: mid, which CM alone joins, crosses each
    // tile's cut, as CM's other unit stands outside it, so each tile pins
    // it; and the placer, which holds both units, has no port of mid. (The
    // sibling tile draws metal on mid too, so mid would cross the cut even
    // without the partial-capacitor condition; the count's message is what
    // that condition adds.)
    let tile_of = |name: &str, row: &str| tile(name, row, "CM", "", &["mid"], 1);
    let defs = tile_of("t0", "r0") + &tile_of("t1", "r1");
    let text = tiled_block(&defs, &[("t0", ""), ("t1", "")], &[]);
    let variant = resolved_with(&text, &split_facts()).unwrap();
    let strings = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    for subcell in &variant.subcells {
        assert_eq!(
            (subcell.part.ports.clone(), subcell.part.units.clone()),
            (strings(&["mid", "top"]), vec![("CM".to_string(), 1)]),
            "{}",
            subcell.name
        );
    }
    // A tile that doesn't pin it is refused, naming the capacitor's count.
    let unpinned = defs.replacen("                expose(port(\"mid\"), mid_col),\n", "", 1);
    let text = tiled_block(&unpinned, &[("t0", ""), ("t1", "")], &[]);
    let refused = resolved_with(&text, &split_facts()).unwrap_err();
    assert!(
        refused.iter().any(|m| m.contains(
            "crossing net \"mid\" of this private subcell has no active `expose(...)` or \
             `forward(...)` declaration in `interface`"
        )),
        "{refused:?}"
    );
    // Placed by `tiles`, whose subtree draws both of CM's units: CM stands
    // whole in its cut, so mid crosses none of its own, and only top does;
    // each tile still pins mid, as the other's unit stands outside it.
    let tiles = "def tiles():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(upper, lower),
                    right_end(upper, lower),
                ],
                rows = [
                    upper := cell(t0()),
                    lower := cell(t1()),
                ],
            ),
        ],
        interface = interface(
            ports = [
                expose(port(\"top\"), sites = {\"u\": contact_set(upper, net(\"top\")), \"l\": contact_set(lower, net(\"top\"))}),
            ],
        ),
    )


";
    let through = tiled_block(&(defs.clone() + tiles), &[("tiles", "")], &[]);
    let variant = resolved_with(&through, &split_facts()).unwrap();
    let part = |name: &str| {
        let found = variant.subcells.iter().find(|s| s.name == name);
        found.expect("the subcell").part.clone()
    };
    assert_eq!(
        (part("tiles").ports, part("tiles").units),
        (strings(&["top"]), Vec::new())
    );
    assert_eq!(part("t0").ports, strings(&["mid", "top"]));
}
