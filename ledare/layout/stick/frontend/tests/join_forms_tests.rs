// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what a wire's and a strap's list says of where its columns stand
//! (stick_format.md, "Where the joins stand"): the order of a plain list and of
//! an `among` says nothing (canonical.rs), and each run is held as `columns`,
//! `frames`, `unordered` and the groups say (held.rs).

use std::collections::BTreeMap;

use crate::document::{Item, Join, RowsEntry};
use crate::tests::fixtures::{pair_facts, schema, unset, without_ranges};
use crate::variant::{self, Def, StrapJoin};
use crate::*;

/// The facts of a pair M1 and M2 beside MA to MD, whose sources are on tail, and
/// the resistors R1 and R2 from tail to vss.
fn facts() -> Facts {
    let mut facts = pair_facts();
    let device = facts.devices["M1"].clone();
    for name in ["MA", "MB", "MC", "MD"] {
        facts.devices.insert(name.to_string(), device.clone());
    }
    let resistor = Device {
        kind: DeviceKind::Resistor,
        terminals: [("a", "tail"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    for name in ["R1", "R2"] {
        facts.devices.insert(name.to_string(), resistor.clone());
    }
    facts
}

/// A diagram of one frame of `upper` over `lower`, whose columns are `columns`,
/// with the wire `wire` of tail between the rows.
fn diagram(columns: &str, wire: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [{columns}],
            rows = [
                upper := row(\"M1 | M2\", sd = \"down\"),
                t := track({wire}),
                lower := row(\"MA | MB\", sd = \"up\"),
                far := row(\"MC MD\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
"
    )
}

/// `text` resolved on gf180mcuD, or its messages.
fn resolved(text: &str) -> Result<Variant, Vec<String>> {
    let said = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(said)?;
    let pdk = Pdk::new("gf180mcuD");
    let evaluated = evaluate(&document, &unset(), pdk.clone()).map_err(said)?;
    let switches = switches(&document, &unset(), pdk);
    resolve(&document, &switches, &evaluated, &facts()).map_err(said)
}

/// `text` built on gf180mcuD, its runs held, without the checks that judge it.
fn built(text: &str) -> Result<Variant, Vec<String>> {
    let said = |d: Vec<Diagnostic>| d.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let document = read(text, &schema()).map_err(said)?;
    let pdk = Pdk::new("gf180mcuD");
    let evaluated = evaluate(&document, &unset(), pdk.clone()).map_err(said)?;
    let switches = switches(&document, &unset(), pdk);
    let pins = BTreeMap::new();
    crate::resolve::build(
        &document.layout,
        switches.block(),
        &evaluated,
        &facts(),
        &pins,
    )
    .map_err(said)
}

/// How the first wire of `variant` with a column holds its joins, left to
/// right: a set by its row, a half's as `left(row)`; a column that parts the
/// run by its label; an `among` in brackets; and a column that stands among
/// its neighbours after `~`, or in brackets, with the sets that it stands
/// right of (`>`) and left of (`<`) beside.
fn held(variant: &Variant) -> String {
    let via = |join: &variant::Join| matches!(join, variant::Join::Via(_));
    let wire = (variant.things.iter())
        .find_map(|thing| match &thing.def {
            Def::Wire(w) if w.joins.iter().flat_map(variant::Item::joins).any(via) => Some(w),
            _ => None,
        })
        .expect("a wire with a column");
    let of = |of: variant::Of| match of.half {
        None => variant.name(of.band).replace('`', ""),
        Some(half) => {
            let word = if half == variant::Half::Left {
                "left"
            } else {
                "right"
            };
            format!("{word}({})", variant.name(of.band).replace('`', ""))
        }
    };
    let mut sets: BTreeMap<Span, String> = BTreeMap::new();
    for join in wire.joins.iter().flat_map(variant::Item::joins) {
        match join {
            variant::Join::Contacts(c) => drop(sets.insert(c.range, of(c.of))),
            variant::Join::Gate(g) => drop(sets.insert(g.range, of(g.of))),
            _ => {}
        }
    }
    let word = |join: &variant::Join| match join {
        variant::Join::Contacts(c) => of(c.of),
        variant::Join::Gate(g) => of(g.of),
        variant::Join::End(half, _) if *half == variant::Half::Left => "|-".to_string(),
        variant::Join::End(..) => "-|".to_string(),
        variant::Join::Via(via) => {
            let mut word = variant.name(variant.via(*via).column).replace('`', "");
            let sides = wire.sides.get(via).cloned().unwrap_or_default();
            for (sign, of) in [('>', &sides.right_of), ('<', &sides.left_of)] {
                for range in of {
                    word += &format!("{sign}{}", sets[range]);
                }
            }
            word
        }
    };
    let items: Vec<String> = (wire.joins.iter())
        .map(|item| {
            let joins: Vec<String> = item.joins().iter().map(word).collect();
            match item {
                variant::Item::One(_) => joins.concat(),
                variant::Item::Open(_) => format!("~{}", joins.concat()),
                variant::Item::Group(_) => format!("[{}]", joins.join(" ")),
            }
        })
        .collect();
    items.join(" ")
}

/// The columns of one frame, of tail, that `joins` lists: `a` left of every row,
/// `b` left of `lower` within `upper`, `c` within both, and `d` right of every
/// row.
fn columns(joins: &str) -> String {
    let column = |name: &str| {
        let listed = joins
            .split(|c: char| !c.is_alphanumeric())
            .any(|word| word == name);
        if listed {
            format!("{name} := column(net(\"tail\")), ")
        } else {
            String::new()
        }
    };
    let lefts = match column("b") {
        b if b.is_empty() => "left_end(upper, lower, far, ground), ".to_string(),
        b => format!("left_end(upper, far, ground), {b}left_end(lower), "),
    };
    format!(
        "{}{lefts}{}right_end(upper, lower, far, ground), {}",
        column("a"),
        column("c"),
        column("d"),
    )
}

#[test]
fn a_run_is_held_as_columns_and_the_groups_say() {
    for (joins, said) in [
        // What `columns` writes outside a row's ends stands there, whether or
        // not it reaches the row; within them, its side is open.
        ("contacts(upper), a, d", "a upper d"),
        ("contacts(upper), c", "upper ~c"),
        (
            "contacts(upper), contacts(lower), b",
            "upper lower ~b<lower",
        ),
        (
            "contacts(upper), contacts(lower), a, b, c, d",
            "a upper lower ~b<lower ~c d",
        ),
        // A set in a group is a plain column's to stand beside too.
        (
            "in_order(contacts(upper), c), contacts(lower), b",
            "lower upper ~b<lower ~c>upper",
        ),
        // A group gives its columns their sides, and `columns` none.
        (
            "among(contacts(upper), c), contacts(lower)",
            "lower [upper c]",
        ),
        (
            "in_order(contacts(upper), c, contacts(lower))",
            "upper c lower",
        ),
        (
            "in_order(among(contacts(left(upper)), b), among(contacts(right(upper)), c))",
            "[left(upper) b<right(upper)] [right(upper) c>left(upper)]",
        ),
        // A column left of one that stands left of a set is left of it too, and
        // so one right of one that stands right of it.
        ("in_order(c, contacts(upper)), b", "b c upper"),
        ("in_order(contacts(upper), b), c", "upper b c"),
    ] {
        let text = diagram(&columns(joins), &format!("wire(net(\"tail\"), {joins})"));
        let variant = resolved(&text).unwrap_or_else(|said| panic!("{joins}: {said:?}"));
        assert_eq!(held(&variant), said, "{joins}");
    }
}

/// The columns of one frame, of tail, whose bands' ends are `ends`: `x` and `y`,
/// in that order, of `x`'s keywords `x` and `y`'s `y`.
fn pair_of(before: &str, x: &str, y: &str, after: &str) -> String {
    format!("{before}, x := column(net(\"tail\"){x}), y := column(net(\"tail\"){y}), {after}")
}

#[test]
fn a_neighbour_gives_a_column_no_side_of_its_own_among() {
    // `y` stands left of `lower`'s contacts, and `x` left of `y`, whose order
    // alone holds `x` left of them where it lands within them and `upper`'s.
    let columns = pair_of(
        "left_end(upper, far, ground)",
        "",
        "",
        "left_end(lower), right_end(upper, lower, far, ground)",
    );
    let wire = "wire(net(\"tail\"), among(contacts(upper), contacts(lower), x), y)";
    let variant = resolved(&diagram(&columns, wire)).unwrap_or_else(|said| panic!("{said:?}"));
    assert_eq!(held(&variant), "[upper lower x] ~y<lower");
    // Outside the `among`, `lower`'s contacts are what `y` gives `x` a side of.
    let wire = "wire(net(\"tail\"), among(contacts(upper), x), contacts(lower), y)";
    let variant = resolved(&diagram(&columns, wire)).unwrap_or_else(|said| panic!("{said:?}"));
    assert_eq!(held(&variant), "lower [upper x<lower] ~y<lower");
}

#[test]
fn two_columns_on_sides_against_their_order_are_refused() {
    let all = "left_end(upper, lower, far, ground), right_end(upper, lower, far, ground)";
    let free = ", unordered = [upper, lower]";
    for (columns, joins, said) in [
        // `y`'s own side against the one that `columns` gives `x`, right of all.
        (
            pair_of(all, "", free, "z := column(net(\"tail\"))"),
            "in_order(y, contacts(upper)), contacts(lower), x",
            [
                "`x` stands right of contacts or gate straps of `upper`",
                "`y` left of them",
            ],
        ),
        // `x`'s own side against `y`'s, which `columns` writes left of all.
        (
            pair_of(
                "z := column(net(\"tail\"))",
                ", unordered = [upper]",
                "",
                all,
            ),
            "in_order(contacts(upper), x), y",
            [
                "`x` stands right of contacts or gate straps of `upper`",
                "`y` left of them",
            ],
        ),
        // `x` among contacts that `y`, right of it, stands left of.
        (
            pair_of(
                "z := column(net(\"tail\"))",
                ", unordered = [upper]",
                "",
                all,
            ),
            "among(contacts(upper), x), y",
            [
                "`x` stands among contacts or gate straps of `upper`",
                "`y` left of them",
            ],
        ),
        (
            pair_of(
                all,
                "",
                ", unordered = [upper]",
                "z := column(net(\"tail\"))",
            ),
            "among(contacts(upper), y), x",
            [
                "`x` stands right of contacts or gate straps of `upper`",
                "`y` among them",
            ],
        ),
    ] {
        let found = built(&diagram(&columns, &format!("wire(net(\"tail\"), {joins})")));
        let messages = found.expect_err(joins);
        assert_eq!(messages.len(), 1, "{joins}: {messages:?}");
        for said in said.into_iter().chain(["`columns` writes `x` before `y`"]) {
            assert!(messages[0].contains(said), "{joins}: {messages:?}");
        }
    }
}

#[test]
fn unordered_opens_a_side_of_a_row_that_its_column_doesnt_reach() {
    // `a` stands left of `far`, whose row its one landing's track is above:
    // listed plainly with its contacts it takes that side, and `unordered` leaves
    // it open.
    let columns = |unordered: &str| {
        format!(
            "a := column(net(\"tail\"){unordered}), left_end(upper, lower, far, ground), \
             right_end(upper, lower, far, ground)"
        )
    };
    let far = |unordered: &str| {
        let text = diagram(
            &columns(unordered),
            "wire(net(\"tail\"), contacts(upper), contacts(lower))",
        );
        resolved(&text.replace(
            "                far := row(",
            "                t_far := track(wire(net(\"tail\"), contacts(far), a)),
                far := row(",
        ))
    };
    let held = |unordered: &str| {
        held(&far(unordered).unwrap_or_else(|said| panic!("{unordered}: {said:?}")))
    };
    assert_eq!(held(""), "a far");
    assert_eq!(held(", unordered = [far]"), "far ~a");
    let said = far(", unordered = [upper]").expect_err("a row that nothing lists it with");
    assert!(
        said[0].contains("whose height it doesn't reach"),
        "{said:?}"
    );
}

#[test]
fn the_frames_order_gives_a_side_unless_something_stands_the_column_there() {
    // `l` is of the left frame, and the wires' other row of the right one.
    // `m` is another of the left frame's, and `r` one of the right one's.
    let text = |tracks: &str, symmetry: &str, straps: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper),
                l := column(net(\"tail\")),
                m := column(net(\"tail\")),
                right_end(upper),
            ],
            rows = [
                {tracks}
                upper := row(\"M1 | M2\", sd = \"up\"),
            ],
            symmetry = [{symmetry}],
        ),
        frame(
            columns = [
                r := column(net(\"tail\")),
                left_end(chain, body),
                right_end(chain, body),
            ],
            rows = [chain := resistors(\"R1\", body := rail(net(\"vss\")), tap = \"down\")],
        ),
    ],
    straps = [{straps}],
    align = \"bottom\",
)
"
        )
    };
    let plain = "t := track(wire(net(\"tail\"), contacts(upper), contacts(chain), l)),";
    let among = |column: &str| {
        format!(
            "{plain} t2 := track(wire(net(\"tail\"), among(contacts(upper), contacts(chain), \
             {column}))),"
        )
    };
    let strap = "strap(net(\"tail\"), among(contacts(upper), contacts(chain), l))";
    for (tracks, symmetry, straps, said) in [
        (plain.to_string(), "", "", "upper chain ~l<chain"),
        // What may stand it on the right frame's contacts: an `among` of another
        // wire or of a strap with them, or of a column that a statement pairs it
        // with.
        (among("l"), "", "", "upper chain ~l"),
        (plain.to_string(), "", strap, "upper chain ~l"),
        (among("m"), "", "", "upper chain ~l<chain"),
        (
            among("m"),
            "mirror_y(columns = {l: m})",
            "",
            "upper chain ~l",
        ),
        // A column of the right frame, left of the contacts there, holds `l` left
        // of them too only where nothing stands `l` there.
        (
            plain.replace(", l)", ", l, r)"),
            "",
            "",
            "upper ~l<chain r chain",
        ),
        (
            among("l").replace("contacts(chain), l)),", "contacts(chain), l, r)),"),
            "",
            "",
            "upper chain ~l ~r>upper<chain",
        ),
    ] {
        let text = text(&tracks, symmetry, straps);
        let variant = built(&text).unwrap_or_else(|said| panic!("{tracks}: {said:?}"));
        assert_eq!(held(&variant), said, "{tracks} {symmetry} {straps}");
    }
}

#[test]
fn a_strap_holds_its_columns_as_a_wire_does() {
    let text = diagram(
        &columns("a b d"),
        "wire(net(\"tail\"), contacts(upper), contacts(lower))",
    )
    .replace(
        "            ],\n        ),",
        "            ],
            straps = [strap(net(\"tail\"), contacts(far), a, b, d)],
        ),",
    );
    let variant = resolved(&text).unwrap_or_else(|said| panic!("{said:?}"));
    let strap = &variant.frame(variant.frames[0]).straps[0];
    let word = |join: &StrapJoin| match join {
        StrapJoin::Via(via) => variant.name(variant.via(*via).column).replace('`', ""),
        _ => "far".to_string(),
    };
    let items: Vec<String> = (strap.joins.iter())
        .map(|item| match item {
            variant::Item::One(join) => word(join),
            variant::Item::Open(join) => format!("~{}", word(join)),
            variant::Item::Group(_) => unreachable!("no group"),
        })
        .collect();
    assert_eq!(items, ["a", "far", "~b", "d"]);
}

#[test]
fn an_open_column_is_no_end_of_its_wire_and_may_be_its_outermost() {
    // `c` has no side of the contacts and `d` stands right of them, so that the
    // wire ends at `d` on its right, and on its left at a contact or at `c`.
    let ends = |joins: &str| {
        let text = diagram(&columns(joins), &format!("wire(net(\"tail\"), {joins})"));
        let variant = built(&text).unwrap_or_else(|said| panic!("{joins}: {said:?}"));
        let wire = (variant.things.iter())
            .find_map(|thing| match &thing.def {
                Def::Wire(wire) => Some(wire),
                _ => None,
            })
            .expect("a wire");
        let name = |join: &variant::Join| match join {
            variant::Join::Via(via) => variant.name(variant.via(*via).column).replace('`', ""),
            _ => "set".to_string(),
        };
        [variant::Half::Left, variant::Half::Right].map(|side| {
            let mut at: Vec<String> = wire.columns_at(side).map(name).collect();
            at.sort();
            (wire.end(side).map(name), at.join(" "))
        })
    };
    let end = |name: &str| Some(name.to_string());
    let [left, right] = ends("contacts(upper), c, d");
    assert_eq!(left, (end("set"), "c set".to_string()));
    assert_eq!(right, (end("d"), "d".to_string()));
    let [left, right] = ends("contacts(upper), a, c");
    assert_eq!(left, (end("a"), "a".to_string()));
    assert_eq!(right, (None, "c set".to_string()));
    let [left, right] = ends("among(contacts(upper), c)");
    assert_eq!(left, (None, "c set".to_string()));
    assert_eq!(right, (None, "c set".to_string()));
}

#[test]
fn a_partly_held_column_bounds_the_contacts_that_it_is_held_against() {
    // `b` has no side of `upper`'s contacts and stands left of `lower`'s, which so
    // stand right of it, wherever the wire runs.
    let joins = "contacts(upper), contacts(lower), b";
    let text = diagram(&columns(joins), &format!("wire(net(\"tail\"), {joins})"));
    let variant = built(&text).unwrap_or_else(|said| panic!("{said:?}"));
    let wire = (variant.things.iter())
        .position(|thing| matches!(thing.def, Def::Wire(_)))
        .map(|i| variant::Id(i as u32))
        .expect("a wire");
    let facts = facts();
    let extent = crate::checks::Index::new(&variant, &facts)
        .extent(wire)
        .expect("a wire's extent");
    // Its place among `left_end(upper, ...), b, left_end(lower), ...`.
    let b = (0, 1);
    let bounded: Vec<[bool; 2]> = (extent.sets.iter())
        .map(|set| [&set.lows, &set.highs].map(|by| by.iter().any(|place| place.at == b)))
        .collect();
    assert_eq!(bounded, [[false, false], [true, false]]);
}

#[test]
fn a_list_writes_its_own_frames_contacts_and_columns_first() {
    // The right frame's wires name the left one's rows and columns too. Where a
    // label stands in both frames, its own frame's place counts: `a` before `b`
    // in the left one and after it in the right one.
    let text = "tall = pdk() == \"sky130A\"

layout(
    frames = [
        frame(
            columns = [left_end(lone), a := column(net(\"tail\"), when = tall), b := column(net(\"tail\"), when = tall), right_end(lone)],
            rows = [
                lone := row(\"M1\", sd = \"down\"),
                t := track(wire(net(\"tail\"), among(contacts(lone), b, a))),
            ],
        ),
        frame(
            columns = [left_end(own), b := column(net(\"tail\"), when = not tall), a := column(net(\"tail\"), when = not tall), right_end(own)],
            rows = [
                own := row(\"M2\", sd = \"down\"),
                u := track(wire(net(\"tail\"), a, contacts(lone), b, contacts(own))),
                v := track(wire(net(\"tail\"), among(a, contacts(lone), b, contacts(own)))),
            ],
        ),
    ],
)
";
    let printed = print(&read(text, &schema()).unwrap_or_else(|said| panic!("{said:?}")));
    for wire in [
        "wire(net(\"tail\"), among(contacts(lone), a, b))",
        "wire(net(\"tail\"), contacts(own), contacts(lone), b, a)",
        "wire(net(\"tail\"), among(contacts(own), contacts(lone), b, a))",
    ] {
        assert!(printed.contains(wire), "{wire}\n{printed}");
    }
}

#[test]
fn an_among_takes_its_columns_in_either_order_of_columns() {
    // One wire whose two columns `columns` writes one way round in one variant and
    // the other way in the other.
    let text = |tall: &str| {
        format!(
            "tall = {tall}

layout(
    frames = [
        frame(
            columns = [
                left_end(upper),
                a := column(net(\"tail\"), when = tall),
                b := column(net(\"tail\")),
                a := column(net(\"tail\"), when = not tall),
                right_end(upper),
            ],
            rows = [
                upper := row(\"M1 | M2\", sd = \"down\"),
                t := track(wire(net(\"tail\"), among(contacts(upper), a, b))),
            ],
        ),
    ],
)
"
        )
    };
    for (tall, said) in [
        ("pdk() == \"gf180mcuD\"", "[upper a b]"),
        ("pdk() == \"sky130A\"", "[upper b a]"),
    ] {
        let variant = resolved(&text(tall)).unwrap_or_else(|said| panic!("{tall}: {said:?}"));
        assert_eq!(held(&variant), said, "{tall}");
    }
}

#[test]
fn a_strap_frees_and_lists_its_columns_as_a_wire_does() {
    // `a` reaches `lower` by the strap that lists it with the row's contacts, on
    // the row's own line.
    let strap = |unordered: &str, straps: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                a := column(net(\"tail\"), to = \"top\"{unordered}),
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := row(\"M1 | M2\", sd = \"down\"),
                t := track(wire(net(\"tail\"), contacts(upper), a)),
                lower := row(\"MA | MB\", sd = \"up\"),
            ],
            straps = [{straps}],
        ),
    ],
)
"
        );
        resolved(&text).err().unwrap_or_default()
    };
    let doesnt = |said: &[String]| {
        said.iter()
            .any(|m| m.contains("whose height it doesn't reach"))
    };
    let free = ", unordered = [lower]";
    assert!(doesnt(&strap(free, "")));
    let plain = strap(free, "strap(net(\"tail\"), contacts(lower), a)");
    assert!(!doesnt(&plain), "{plain:?}");
    let twice = strap("", "strap(net(\"tail\"), contacts(lower), a, a)");
    assert!(
        twice.iter().any(|m| m.contains("list `a` twice")),
        "{twice:?}"
    );
}

#[test]
fn unordered_frees_nothing_of_a_row_that_a_group_holds_its_column_against() {
    // `a` doesn't reach `far`, and the wire there lists it in an `in_order`, whose
    // side `unordered` wouldn't open.
    let columns = "a := column(net(\"tail\"), unordered = [far]), \
                   left_end(upper, lower, far, ground), right_end(upper, lower, far, ground)";
    let text = diagram(
        columns,
        "wire(net(\"tail\"), contacts(upper), contacts(lower))",
    )
    .replace(
        "                far := row(",
        "                t_far := track(wire(net(\"tail\"), in_order(a, contacts(far)))),
                far := row(",
    );
    let said = resolved(&text).expect_err("nothing to free");
    assert!(
        said[0].contains("no wire lists plainly with it"),
        "{said:?}"
    );
}

#[test]
fn the_order_of_a_plain_list_and_of_an_among_says_nothing() {
    // Each plain list and each `among` of a diagram turned about, its free ends
    // first and its contacts and gate straps last, which stay as written between
    // themselves where they are one row's: the document read is the same.
    let fixtures = std::env::var("STICK_CHECK_FIXTURES").expect("STICK_CHECK_FIXTURES");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let anchor = runfiles.rlocation(&fixtures).expect("the fixtures");
    let mut turned = 0;
    for file in std::fs::read_dir(anchor.parent().expect("a directory")).expect("the fixtures") {
        let path = file.expect("a file").path();
        if path.extension().is_none_or(|e| e != "stk") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("the fixture");
        // One that breaks a rule of reading has no order to say anything.
        let Ok(document) = read(&text, &schema()) else {
            continue;
        };
        let mut about = document.clone();
        for frame in &mut about.layout.frames {
            for entry in &mut frame.thing.rows {
                let tracks: Vec<_> = match entry {
                    RowsEntry::Track(track) => vec![track],
                    RowsEntry::Row(r) => {
                        r.thing.above.iter_mut().chain(&mut r.thing.below).collect()
                    }
                    RowsEntry::Cells(c) => {
                        c.thing.above.iter_mut().chain(&mut c.thing.below).collect()
                    }
                    _ => Vec::new(),
                };
                for wire in tracks.into_iter().flat_map(|t| &mut t.thing.wires) {
                    turned += usize::from(wire.thing.joins.len() > 1);
                    let set = |join: &Join| matches!(join, Join::Contacts(_) | Join::Gate(_));
                    for item in &mut wire.thing.joins {
                        if let Item::Among(group) = item {
                            group.joins.reverse();
                            group.joins.sort_by_key(set);
                            let first = group.joins.iter().position(set).unwrap_or_default();
                            group.joins[first..].reverse();
                        }
                    }
                    let joins = &mut wire.thing.joins;
                    let set = |item: &Item<Join>| matches!(item, Item::One(join) if set(join));
                    joins.reverse();
                    joins.sort_by_key(set);
                    let first = joins.iter().position(set).unwrap_or(joins.len());
                    joins[first..].reverse();
                }
            }
        }
        let again = read(&print(&about), &schema()).unwrap_or_else(|d| panic!("{path:?}: {d:?}"));
        assert_eq!(
            without_ranges(&again),
            without_ranges(&document),
            "{path:?}"
        );
        assert_eq!(print(&again), print(&document), "{path:?}");
    }
    assert!(turned > 100, "{turned}");
}

#[test]
fn contacts_of_a_row_that_differs_by_variant_stay_as_written() {
    // `lower` stands above `upper` in one variant and below it in the other, so
    // the text has no one order for the two.
    let text = "tall = pdk() == \"sky130A\"

layout(
    frames = [
        frame(
            columns = [left_end(upper, lower), c := column(net(\"tail\")), right_end(upper, lower)],
            rows = [
                lower := row(\"M1\", sd = \"down\", when = tall),
                upper := row(\"M2\", sd = \"up\"),
                lower := row(\"M1\", sd = \"down\", when = not tall),
            ],
            straps = [strap(net(\"tail\"), c, contacts(upper), contacts(lower), layer = \"m1\")],
        ),
    ],
)
";
    let printed = print(&read(text, &schema()).unwrap_or_else(|said| panic!("{said:?}")));
    assert!(
        printed.contains("strap(net(\"tail\"), contacts(upper), contacts(lower), c, layer"),
        "{printed}"
    );
}

#[test]
fn a_strap_over_two_frames_frees_its_column() {
    // The strap stands on the left frame's line, whose height against the right
    // frame's nothing says, so `c`, of the right one, may reach `right`.
    let text = "layout(
    frames = [
        frame(
            columns = [left_end(left, body), right_end(left, body)],
            rows = [left := resistors(\"R1\", body := rail(net(\"vss\")), tap = \"down\")],
        ),
        frame(
            columns = [
                c := column(net(\"tail\"), unordered = [right], to = \"top\"),
                left_end(right, body2),
                right_end(right, body2),
            ],
            rows = [right := resistors(\"R2\", body2 := rail(net(\"vss\")), tap = \"down\")],
        ),
    ],
    straps = [strap(net(\"tail\"), contacts(left), contacts(right), c, layer = \"m2\")],
    align = \"bottom\",
)
";
    resolved(text).unwrap_or_else(|said| panic!("{said:?}"));
}
