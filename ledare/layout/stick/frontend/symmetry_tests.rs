// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what `resolve` judges of the symmetry statements: their points'
//! images, their lines and their centres.

use crate::tests::fixtures::{
    cells_facts, cells_resolved, id, pair_facts, schema, schematic, unset,
};
use crate::*;

/// The symmetry statements of `text`'s one frame, resolved on gf180mcuD,
/// and the variant.
fn symmetry_of(text: &str) -> (Variant, Vec<variant::Symmetry>) {
    let document = read(text, &schema()).unwrap();
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &pair_facts()).unwrap();
    let statements = variant.frame(variant.frames[0]).symmetry.clone();
    (variant, statements)
}

/// A frame of the pair, its outputs taken above it and the crossing of two
/// tracks above those, with `symmetry`.
fn pair_frame(symmetry: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, ground),
                outn_col := column(net(\"outn\"), to = \"top\"),
                outp_col := column(net(\"outp\"), to = \"top\"),
                right_end(pair, ground),
            ],
            rows = [
                t_high := track(wire(net(\"outn\"), outn_col, free_end(\"right\")), wire(net(\"outp\"), outp_col, free_end(\"left\"))),
                t_low := track(wire(net(\"outn\"), outn_col, free_end(\"right\")), wire(net(\"outp\"), outp_col, free_end(\"left\"))),
                t_out := track(
                    wire(net(\"outn\"), among(contacts(left(pair)), outn_col)),
                    wire(net(\"outp\"), among(contacts(right(pair)), outp_col)),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
            symmetry = [
{symmetry}            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_statements_images_its_lines_and_its_centre_are_judged() {
    use variant::{Half, Line, Of, Place, Point, Set};
    let (v, found) = symmetry_of(&pair_frame(
        "                mirror_x(nets = {net(\"outn\"): net(\"outp\")}, columns = {outn_col: outp_col}),\n",
    ));
    let [s] = &found[..] else { panic!("{found:?}") };
    assert_eq!(
        s.text,
        "mirror_x(nets = {net(\"outn\"): net(\"outp\")}, columns = {outn_col: outp_col})"
    );
    let set = |half, net: &str| Set {
        of: Of {
            band: id(&v, "pair"),
            half: Some(half),
        },
        net: net.to_string(),
        gate: false,
    };
    let on = |line: &str, set: Set| Point {
        line: Line::Line(id(&v, line)),
        place: Place::Set(set),
    };
    // A wire's join and its image, once.
    let joins = (
        on("t_out", set(Half::Left, "outn")),
        on("t_out", set(Half::Right, "outp")),
    );
    assert_eq!(
        s.judged.images.iter().filter(|&p| *p == joins).count(),
        1,
        "{:?}",
        s.judged.images
    );
    assert!(
        !s.judged
            .images
            .iter()
            .any(|(a, b)| *a == joins.1 && *b == joins.0)
    );
    // Each line is its own image under mirror_x.
    assert!(s.judged.lines.iter().all(|(a, b)| a == b));
    assert!(!s.judged.free);
    // Its centre: its first set and its image.
    let centre = &s.judged.centres[0];
    assert_eq!(
        (&centre.a, &centre.b),
        (&set(Half::Left, "outn"), &set(Half::Right, "outp"))
    );
}

#[test]
fn a_turn_over_tracks_alone_has_its_centre_free_across_them() {
    use variant::{Half, Of, Set};
    let (v, found) = symmetry_of(&pair_frame(
        "                half_turn(
                    nets = {net(\"outn\"): net(\"outp\")},
                    columns = {outn_col: outp_col},
                    within = [t_high, t_low],
                ),\n",
    ));
    let [s] = &found[..] else { panic!("{found:?}") };
    assert!(s.judged.free);
    assert_eq!(s.judged.lines, [(id(&v, "t_high"), id(&v, "t_low"))]);
    // Its points hold no set, so its centre across the columns is a set of
    // a half of its frame's rows and the other half's of the partner net.
    let set = |half, net: &str| Set {
        of: Of {
            band: id(&v, "pair"),
            half: Some(half),
        },
        net: net.to_string(),
        gate: false,
    };
    assert!(
        s.judged
            .centres
            .iter()
            .any(|c| c.a == set(Half::Left, "outn") && c.b == set(Half::Right, "outp"))
    );
}

/// A `mirror_x` whose points hold no set, its columns' joins alone, takes
/// its centre across the columns from a lone cell too, a row of cells
/// without halves: each pin set of the cell and the partner net's, which
/// the expansion takes where two of their pins stand at each other's mirror
/// places (proposals/done/stick_hierarchy.md, "Symmetry over cells"), with the
/// sets that are their own images after them.
#[test]
fn a_mirror_x_takes_its_centre_from_a_lone_cells_pins_where_nothing_else_gives_it() {
    use variant::{Def, Of, Set};
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(comparator),
                ca := column(net(\"clk\"), to = \"top\"),
                cb := column(net(\"clk\"), to = \"top\"),
                right_end(comparator),
            ],
            rows = [
                comparator := cell(part(\"XC\"), above = [t := track(wire(net(\"clk\"), ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {net(\"topp\"): net(\"topn\")}, columns = {ca: cb})],
        ),
    ],
)
";
    let variant = cells_resolved(text).unwrap();
    let Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    let comparator = id(&variant, "comparator");
    let set = |net: &str| Set {
        of: Of {
            band: comparator,
            half: None,
        },
        net: net.to_string(),
        gate: false,
    };
    let centres = &frame.symmetry[0].judged.centres;
    // A pair either way round, as the front end lists it once.
    let at = |a: &str, b: &str| {
        centres
            .iter()
            .position(|c| (c.a == set(a) && c.b == set(b)) || (c.a == set(b) && c.b == set(a)))
    };
    let (Some(paired), Some(own)) = (at("topp", "topn"), at("clk", "clk")) else {
        panic!("the lone cell's pins of topp and topn, and clk's, give centres: {centres:?}");
    };
    assert!(paired < own, "{centres:?}");
}

/// A `mirror_x` over a row of cells' track alone, whose points hold no
/// set, takes its centre from a lone cell, a row of one instance, which the
/// rows' placement stands with its own axis on the frame's, so that two of
/// its pins may stand at mirror places; not from a row of several cells
/// without `|`, which its placement doesn't mirror about the frame's axis.
#[test]
fn a_track_alones_centre_is_a_lone_cells_not_a_row_of_several_without_halves() {
    let centres = |row: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(arrays),
                ca := column(net(\"vss\"), to = \"top\"),
                cb := column(net(\"vss\"), to = \"top\"),
                right_end(arrays),
            ],
            rows = [
                arrays := {row}, above = [t := track(wire(net(\"vss\"), ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {{net(\"topp\"): net(\"topn\")}}, columns = {{ca: cb}}, within = [t, t])],
        ),
    ],
)
"
        );
        let variant = cells_resolved(&text).unwrap();
        let variant::Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
            panic!("a frame");
        };
        frame.symmetry[0].judged.centres.clone()
    };
    let lone = centres("cell(part(\"XP\")");
    assert!(!lone.is_empty(), "{lone:?}");
    let several = centres("cells(\"XP XN\"");
    assert!(several.is_empty(), "{several:?}");
}

/// A `mirror_x` over a track alone takes its centre from a subcell's row as
/// from a lone cell's: two of the subcell's pins, of a net and its partner,
/// which the row's pattern of instances, empty, wouldn't give.
#[test]
fn a_track_alones_centre_is_a_subcells_pins_as_a_lone_cells() {
    let text = "\
def comparator():
    return layout(
        frames = [
            frame(
                columns = [
                    left_end(cmp),
                    tp := column(net(\"topp\"), to = \"top\"),
                    tn := column(net(\"topn\"), to = \"top\"),
                    right_end(cmp),
                ],
                rows = [
                    cmp := cell(
                        part(\"XC\"),
                        above = [
                            t := track(
                                wire(net(\"topp\"), in_order(contacts(cmp), tp)),
                                wire(net(\"topn\"), in_order(contacts(cmp), tn)),
                            ),
                        ],
                    ),
                ],
            ),
        ],
        interface = interface(
            exports = [
                expose(net(\"topp\"), edge_part(tp, \"top\")),
                expose(net(\"topn\"), edge_part(tn, \"top\")),
                forward(port(\"XC.clk\")),
                forward(port(\"XC.outn\")),
                forward(port(\"XC.outp\")),
                forward(port(\"XC.vdd\")),
                forward(port(\"XC.vss\")),
            ],
        ),
    )


layout(
    frames = [
        frame(
            columns = [
                left_end(row_c),
                ca := column(net(\"vss\"), to = \"top\"),
                cb := column(net(\"vss\"), to = \"top\"),
                right_end(row_c),
            ],
            rows = [
                row_c := cell(comparator(), above = [t := track(wire(net(\"vss\"), ca, cb))]),
            ],
            symmetry = [mirror_x(nets = {net(\"topp\"): net(\"topn\")}, columns = {ca: cb}, within = [t, t])],
        ),
    ],
)
";
    // A diagram with subcells draws its block whole: the comparator alone,
    // its inputs, which it pins, the block's ports.
    let mut facts = cells_facts();
    facts.devices.retain(|name, _| name == "XC");
    for port in ["topp", "topn"] {
        facts.ports.insert(
            port.to_string(),
            crate::facts::Port {
                role: crate::facts::Role::Signal,
            },
        );
    }
    let messages = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).unwrap();
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts)
        .map_err(messages)
        .unwrap();
    let variant::Def::Frame(frame) = &variant.thing(variant.frames[0]).def else {
        panic!("a frame");
    };
    let row = id(&variant, "row_c");
    let set = |net: &str| variant::Set {
        of: variant::Of {
            band: row,
            half: None,
        },
        net: net.to_string(),
        gate: false,
    };
    let centres = &frame.symmetry[0].judged.centres;
    assert!(
        centres
            .iter()
            .any(|c| (c.a == set("topp") && c.b == set("topn"))
                || (c.a == set("topn") && c.b == set("topp"))),
        "the subcell's pins of topp and topn give a centre: {centres:?}"
    );
}

/// A symmetry statement's images of its points (`Judged::images`).
type Images = Vec<(variant::Point, variant::Point)>;

/// Two mirrored rows of cells, `upper` and `lower`, each a pin of p and of
/// n in each half, joined by a strap of p on `p_layer` and its image, a
/// strap of n on `n_layer` that names each row's halves in the opposite
/// order: the `mirror_x`'s images, resolved, or what refuses it.
fn strap_rows_images(p_layer: &str, n_layer: &str) -> Result<(Variant, Images), Vec<Diagnostic>> {
    let instance = || Device {
        kind: DeviceKind::Instance,
        terminals: [("a", "p"), ("b", "n")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let metals: Vec<String> = ["m1", "m2", "m3", "m4"].map(String::from).to_vec();
    let mut facts = Facts {
        module: schematic(&["n", "p"]),
        devices: ["X1", "X2", "X3", "X4"]
            .map(|name| (name.to_string(), instance()))
            .into(),
        ports: Default::default(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: [("n", "p"), ("p", "n")]
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .into(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    let text = format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := cells(\"X1 | X2\"),
                lower := cells(\"X3 | X4\"),
            ],
            straps = [
                strap(
                    net(\"p\"),
                    contacts(left(upper)),
                    contacts(right(upper)),
                    contacts(left(lower)),
                    contacts(right(lower)),
                    layer = \"{p_layer}\",
                ),
                strap(
                    net(\"n\"),
                    contacts(right(upper)),
                    contacts(left(upper)),
                    contacts(right(lower)),
                    contacts(left(lower)),
                    layer = \"{n_layer}\",
                ),
            ],
            symmetry = [mirror_x(nets = {{net(\"p\"): net(\"n\")}})],
        ),
    ],
)
"
    );
    let document = read(&text, &schema()).unwrap();
    let pdk = Pdk::new("sky130A");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts)?;
    let images = variant.frame(variant.frames[0]).symmetry[0]
        .judged
        .images
        .clone();
    Ok((variant, images))
}

/// A strap between rows holds its layer at every set that it lands on,
/// each row's halves named in either order: a strap of p on m3 and its
/// image, a strap of n on m4 that names the halves the other way round,
/// pair none of their sets, as their vias differ, so that the `mirror_x`,
/// which would hold nothing, is refused; on one layer, each set with its
/// image.
#[test]
fn a_strap_between_rows_holds_its_layer_at_each_set_that_it_lands_on() {
    use variant::{Half, Line, Of, Place, Point, Set};
    let pair = |v: &Variant, row: &str, half: Half| {
        let on = |half: Half, net: &str| {
            let band = id(v, row);
            Point {
                line: Line::Line(band),
                place: Place::Set(Set {
                    of: Of {
                        band,
                        half: Some(half),
                    },
                    net: net.to_string(),
                    gate: false,
                }),
            }
        };
        let (a, b) = (on(half, "p"), on(half.other(), "n"));
        if a <= b { (a, b) } else { (b, a) }
    };
    let (v, alike) = strap_rows_images("m3", "m3").unwrap();
    for row in ["upper", "lower"] {
        for half in [Half::Left, Half::Right] {
            assert!(
                alike.contains(&pair(&v, row, half)),
                "{row} {half:?}: {alike:?}"
            );
        }
    }
    let Err(refused) = strap_rows_images("m3", "m4") else {
        panic!("a mirror_x that pairs none of its points resolved");
    };
    assert!(
        refused.iter().any(|d| d
            .message
            .starts_with("this mirror_x pairs none of the 8 points")),
        "{refused:?}"
    );
}

/// The directions of the joins of a run held as `items`, each a set by its number
/// or a column by its letter, with the sets that each column stands right of and
/// left of: each join's as `<`, `>` or both.
fn directions(
    items: &[variant::Item<&'static str>],
    sides: &[(&str, &[u32], &[u32])],
) -> Vec<String> {
    use super::{Dir, Unit};
    let range = |n: u32| Span::new(n, n + 1);
    let column = |name: &str| variant::Id(u32::from(name.as_bytes()[0]));
    let sides = (sides.iter())
        .map(|&(name, right_of, left_of)| {
            let of = |sets: &[u32]| sets.iter().map(|&n| range(n)).collect();
            let sides = variant::Sides {
                right_of: of(right_of),
                left_of: of(left_of),
                ..Default::default()
            };
            (column(name), sides)
        })
        .collect();
    let found = super::horizontal(items, &sides, &[], |join| match join.parse() {
        Ok(n) => Unit::Set(range(n)),
        Err(_) => Unit::Column(column(join)),
    });
    let word = |dir: &Dir| if *dir == Dir::Left { '<' } else { '>' };
    found
        .iter()
        .map(|dirs| dirs.iter().map(word).collect())
        .collect()
}

#[test]
fn a_wire_leaves_an_open_column_toward_what_holds_it() {
    use variant::Item::{Group, One, Open};
    // Contacts and a column with no side of them: the rows and the lowering say
    // which way.
    assert_eq!(
        directions(&[One("1"), Open("a")], &[("a", &[], &[])]),
        ["", ""]
    );
    // One right of the first set and left of the second, on the way between them.
    assert_eq!(
        directions(
            &[One("1"), One("2"), One("3"), Open("a")],
            &[("a", &[1], &[2])]
        ),
        [">", "<", "", "<>"]
    );
    // Two one after the other, in the order of `columns`.
    assert_eq!(
        directions(
            &[One("1"), Open("a"), Open("b")],
            &[("a", &[], &[]), ("b", &[], &[])]
        ),
        ["", ">", "<"]
    );
    // One beside a column that parts the run, toward it.
    assert_eq!(
        directions(&[One("1"), Open("a"), One("b")], &[("a", &[], &[])]),
        [">", ">", "<"]
    );
    // An `among` whose column stands beyond another's contacts.
    assert_eq!(
        directions(&[Group(vec!["1", "a"]), One("2")], &[("a", &[2], &[])]),
        ["<", "<", ">"]
    );
}
