// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two rows' contacts of one wire that the expansion joins on one
//! via by a reach (reaching.rs; proposals/shared_via_any_offset.md, step
//! 4), each diagram placed on real rows of NMOS whose drains of "d" face
//! each other, expanded, and where the rule takes the pair, lowered and its
//! joint held to joints.rs' checks: the wire's outer join keeping the via;
//! the pairs that the block's intents except, a matched group's device's or
//! a resistance-critical net's, which keep today's refusal, a
//! `no_matched_enclosures` statement notwithstanding; the grid points at
//! the aligned boundary and on each side of what two vias need; the cuts
//! that either join states, which the kept via draws, and two that differ,
//! which keep today's refusal; and a `mirror_x` whose images reach the same
//! way. The expansion's own tests hold the rest of the rule on moved
//! contacts (stick/expansion's reach_tests.rs).

use cell_rust_proto::ledare::Shape;
use expansion_cases::joints::{self, Joint};
use expansion_cases::reaching::{self, assert_joint, contacts, drains_diagram, joint_of, turns};
use expansion_cases::{LoweredFixture, PDKS, PlacedFixture};
use statements::{NoMatchedEnclosures, Stated};

/// The column of "d" to the top edge, its pin.
const COLUMN: &str = "                c := column(\"d\", to = \"top\", pin = True),\n";

/// The track `t` of the wire `wire`.
fn track(wire: &str) -> String {
    format!("                t := track({wire}),\n")
}

/// The latch's form of a wire of two rows' drains: a column before both.
const LATCH: &str = "wire(\"d\", c, contacts(upper, \"d\"), contacts(lower, \"d\"))";

/// A device of a block: its name, its drain's net and its length in nm.
type Device = (&'static str, &'static str, i64);

/// Two rows' devices, each its spacer before its drain's device: the upper
/// row's `MSA MD1`, the lower one's `MSB MD0`, the drain of the row whose
/// spacer is the longer standing `offset` nm right of the other's, the
/// upper one's where `upper_right`; and MD2, which no row places, so that a
/// matched group may take MD0 alone of the two rows' devices.
fn two_rows(offset: i64, upper_right: bool) -> Vec<Device> {
    let (a, b) = if upper_right {
        (500 + 2 * offset, 500)
    } else {
        (500, 500 + 2 * offset)
    };
    vec![
        ("MSA", "x", a),
        ("MSB", "x", b),
        ("MD1", "d", 500),
        ("MD0", "d", 500),
        ("MD2", "x", 500),
    ]
}

/// The intents and statements of a case: its matched groups, its nets
/// stated resistance-critical, and the devices that a
/// `no_matched_enclosures` statement names.
#[derive(Clone, Copy, Default)]
struct Intents {
    groups: &'static [&'static [&'static str]],
    critical: &'static [&'static str],
    unenclosed: &'static [&'static str],
}

/// `text` placed on `pdk` of `devices` with `intents`, symmetric `pairs`.
fn place(
    tag: &str,
    pdk: &str,
    text: &str,
    devices: &[Device],
    intents: Intents,
    pairs: &[(&str, &str)],
) -> PlacedFixture {
    let block = reaching::drains_block(pdk, devices, intents.groups, intents.critical, pairs);
    let stated: Vec<Stated> = if intents.unenclosed.is_empty() {
        Vec::new()
    } else {
        vec![Stated::NoMatchedEnclosures(NoMatchedEnclosures {
            devices: intents.unenclosed.iter().map(|d| d.to_string()).collect(),
            why: "a test's".into(),
        })]
    };
    let path = std::env::var_os("TEST_TMPDIR")
        .map_or_else(std::env::temp_dir, std::path::PathBuf::from)
        .join(format!("{tag}.stk"));
    std::fs::write(&path, text).expect("the diagram");
    PlacedFixture::place_stated(
        tag,
        pdk,
        &rows_cases::descriptor(pdk),
        &block,
        Vec::new(),
        path,
        &stated,
    )
}

/// The left edge of `shape`'s window.
fn left(shape: &Shape) -> i64 {
    joints::rect_of(shape).0
}

/// The one drain of "d" of each row, the upper one's and the lower one's.
fn drains(placed: &PlacedFixture) -> ((String, Shape), (String, Shape)) {
    let [upper] = &contacts(&placed.rows, "upper", "d")[..] else {
        panic!("one upper drain of d");
    };
    let [lower] = &contacts(&placed.rows, "lower", "d")[..] else {
        panic!("one lower drain of d");
    };
    (upper.clone(), lower.clone())
}

/// A tag of `label`, of letters, digits and underscores.
fn tag(label: &str) -> String {
    label.replace(|c: char| !c.is_ascii_alphanumeric(), "_")
}

/// The two rows' drains `offset` apart on `pdk`, the upper one right of the
/// lower where `upper_right`, under `intents`, of the wire `wire` with the
/// columns `columns`, placed and the drains' places held.
fn placed_at(
    label: &str,
    pdk: &str,
    offset: i64,
    upper_right: bool,
    intents: Intents,
    columns: &str,
    wire: &str,
) -> PlacedFixture {
    let text = drains_diagram("MSA MD1", "MSB MD0", columns, &track(wire), "", "");
    let placed = place(
        &tag(label),
        pdk,
        &text,
        &two_rows(offset, upper_right),
        intents,
        &[],
    );
    let ((_, u), (_, l)) = drains(&placed);
    let apart = if upper_right {
        left(&u) - left(&l)
    } else {
        left(&l) - left(&u)
    };
    assert_eq!(apart, offset, "{label}: the drains as placed");
    placed
}

/// A pair of the latch's form, placed and held, as reaching_tests.rs'
/// `reaches` holds two gate straps: the expansion's joint, the keeping
/// drain the one that `keeps` names, "upper" or "lower", and the joint
/// drawn and checked, one stack of vias of "d". The drawing and the joint.
fn reaches(
    label: &str,
    pdk: &str,
    offset: i64,
    upper_right: bool,
    columns: &str,
    wire: &str,
    keeps: &str,
) -> (LoweredFixture, Joint) {
    let placed = placed_at(
        label,
        pdk,
        offset,
        upper_right,
        Intents::default(),
        columns,
        wire,
    );
    let ((upper, u), (lower, l)) = drains(&placed);
    let (keeping, reaching) = if keeps == "upper" {
        ((upper, u), (lower, l))
    } else {
        ((lower, l), (upper, u))
    };
    let joint = joint_of("t.d", "d", &keeping.0, &reaching.0);
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    assert_eq!(
        turns(&expanded),
        std::slice::from_ref(&joint.turn),
        "{label}"
    );
    assert!(expanded.apart.is_empty(), "{label}: {:?}", expanded.apart);
    let lowered = reaching::lowered(placed, expanded)
        .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
    let stacks = assert_joint(
        label,
        &lowered,
        &joint,
        &keeping.1,
        &reaching.1,
        !columns.is_empty(),
        false,
    );
    assert_eq!(
        stacks.keys().collect::<Vec<_>>(),
        [&joint.via],
        "{label}: the vias of d"
    );
    (lowered, joint)
}

#[test]
fn two_rows_drains_reach_the_via_of_the_wires_outer_drain() {
    // The column before both drains: the one farther from it, the wire's
    // last stop, keeps the via, the upper one or the lower one; with a
    // column on each side, neither is the wire's end and the upper one
    // keeps it, the second column right of the rows' ends, as the drains
    // stand at the rows' right ends.
    let columns = format!(
        "{COLUMN}                right_end(upper, lower, ground),\n                e := \
         column(\"d\", to = \"top\"),\n"
    );
    let both = "wire(\"d\", c, contacts(upper, \"d\"), contacts(lower, \"d\"), e)";
    for pdk in PDKS {
        for (upper_right, keeps) in [(true, "upper"), (false, "lower")] {
            let label = format!("{pdk} drains, {keeps} outer");
            reaches(&label, pdk, 250, upper_right, COLUMN, LATCH, keeps);
        }
        let label = format!("{pdk} drains, two columns");
        reaches(&label, pdk, 250, false, &columns, both, "upper");
    }
}

/// The count of today's refusal of two rows' drains of "d", too near across
/// for a via each, in what `placed`'s expansion said.
fn refusals(placed: &PlacedFixture) -> usize {
    let said = reaching::expanded(placed).err().unwrap_or_default();
    assert!(
        said.is_empty() || said.contains("put each row's contacts on a track of its own"),
        "{said}"
    );
    said.matches("stand too near across for a via each").count()
}

/// Whether the drain of "d" of `placed`'s row `row` is marked a matched
/// device's (`Contact.matched`).
fn marked(placed: &PlacedFixture, row: &str) -> bool {
    let name = drains(placed);
    let name = if row == "upper" { name.0.0 } else { name.1.0 };
    placed
        .rows
        .rows
        .as_option()
        .into_iter()
        .flat_map(|r| &r.rows)
        .flat_map(|r| &r.contacts)
        .find(|c| c.name == name)
        .is_some_and(|c| c.matched)
}

#[test]
fn drains_that_the_blocks_intents_except_keep_todays_refusal() {
    // MD0, the lower drain's device, of a matched group with MD2, which no
    // row places, and MD1 of none: refused at both joins, as today; so too
    // where a `no_matched_enclosures` statement names MD0, which clears its
    // drain's mark and not the exception, naming the group whole, as a
    // statement must; and where "d" is stated
    // resistance-critical, which marks both drains.
    let cases: [(&str, Intents, (bool, bool)); 3] = [
        (
            "MD0 of a matched group",
            Intents {
                groups: &[&["MD0", "MD2"]],
                ..Intents::default()
            },
            (false, true),
        ),
        (
            "MD0 of a matched group, its enclosures waived",
            Intents {
                groups: &[&["MD0", "MD2"]],
                unenclosed: &["MD0", "MD2"],
                ..Intents::default()
            },
            (false, false),
        ),
        (
            "d resistance-critical",
            Intents {
                critical: &["d"],
                ..Intents::default()
            },
            (true, true),
        ),
    ];
    for pdk in PDKS {
        for (what, intents, marks) in cases {
            let label = format!("{pdk} {what}");
            let placed = placed_at(&label, pdk, 250, true, intents, COLUMN, LATCH);
            assert_eq!(
                (marked(&placed, "upper"), marked(&placed, "lower")),
                marks,
                "{label}: the drains' marks"
            );
            assert_eq!(refusals(&placed), 2, "{label}");
        }
    }
}

/// Of `placed`, expanded, lowered and held: no turn, the two drains a via
/// each, recorded, and the vias of "d" that it draws, by owner.
fn a_via_each(label: &str, placed: PlacedFixture) -> Result<Vec<String>, String> {
    let ((upper, u), (lower, l)) = drains(&placed);
    let expanded =
        reaching::expanded(&placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    assert!(turns(&expanded).is_empty(), "{label}");
    assert_eq!(expanded.apart.len(), 1, "{label}");
    let lowered =
        reaching::lowered(placed, expanded).map_err(|e| e.refusal.failure.said().to_string())?;
    let found = joints::drawn(&lowered, &u, &l);
    let vias: Vec<String> = found.stacks.keys().cloned().collect();
    let mut wanted = vec![format!("t.d/{lower}.via"), format!("t.d/{upper}.via")];
    wanted.sort();
    assert_eq!(vias, wanted, "{label}");
    Ok(vias)
}

#[test]
fn drains_reach_under_what_two_vias_need_and_take_a_via_each_from_it_on() {
    // Aligned, one via that both share, as today; from the first grid point
    // where their points part to the last under what two vias need by the
    // descriptor, a reach; from it on a via each, as today, recorded, which
    // draws at the figure itself on both PDKs, 520 nm on gf180mcuD and 400
    // nm on sky130A, where two rows' gate straps first draw at 530 nm on
    // gf180mcuD (reaching_tests.rs).
    for pdk in PDKS {
        let label = format!("{pdk} drains aligned");
        let placed = placed_at(&label, pdk, 0, true, Intents::default(), COLUMN, LATCH);
        let ((upper, u), (_, l)) = drains(&placed);
        let expanded = reaching::expanded(&placed).unwrap();
        assert!(turns(&expanded).is_empty(), "{label}");
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        let found = joints::drawn(&lowered, &u, &l);
        assert_eq!(
            found.stacks.keys().cloned().collect::<Vec<_>>(),
            [format!("t.d/{upper}.via")],
            "{label}"
        );
        assert_eq!(found.joined, (true, true), "{label}");
    }
    for (pdk, under) in [("gf180mcuD", [5, 515]), ("sky130A", [5, 395])] {
        for offset in under {
            let label = format!("{pdk} drains {offset} nm");
            reaches(&label, pdk, offset, true, COLUMN, LATCH, "upper");
        }
    }
    for (pdk, from) in [("gf180mcuD", 520), ("sky130A", 400)] {
        let label = format!("{pdk} drains {from} nm");
        let placed = placed_at(&label, pdk, from, true, Intents::default(), COLUMN, LATCH);
        a_via_each(&label, placed).unwrap_or_else(|said| panic!("{label}: refused: {said}"));
    }
}

/// The axis of two cuts: "x" where they stand side by side, "y" where one
/// stands above the other.
fn axis(cuts: &[joints::R]) -> &'static str {
    match cuts {
        [a, b] if a.1 == b.1 && a.0 != b.0 => "x",
        [a, b] if a.0 == b.0 && a.1 != b.1 => "y",
        _ => "neither",
    }
}

/// Today's refusal of the upper and the lower drain of "d" `most` nm
/// apart across on `pdk`, each unmarked, on the wire of "d" on `t`.
fn too_near(pdk: &str, most: i64) -> String {
    let (two, why, escape) = match pdk {
        "gf180mcuD" => (
            520,
            "their via1 cuts are 260 nm with 260 nm between them",
            230,
        ),
        _ => (
            400,
            "their pads on m1 are at least 260 nm across with 140 nm between them",
            140,
        ),
    };
    format!(
        "one of `upper`'s contacts of \"d\" and one of `lower`'s contacts of \"d\", which the \
         wire of \"d\" on `t` takes, stand too near across for a via each and not aligned for \
         one via that both share: their vias can stand at most {most} nm apart across, and two \
         vias need {two} nm, as {why}; and one via that both share needs their windows to \
         overlap across by {escape} nm, the width of its escapes on m1, and they don't overlap: \
         put each row's contacts on a track of its own, and join the two tracks' wires of \"d\" \
         by the net's column"
    )
}

#[test]
fn the_kept_via_draws_the_cuts_that_the_drains_joins_state() {
    // The upper drain, the wire's last stop, keeps its via, which the lower
    // one reaches: the via takes the cuts that the reaching join states, or
    // the keeping one, or both alike, and draws them, two along the stated
    // axis; two that differ keep today's refusal at both joins, as a pair
    // whose one via would be asked for two ways.
    for pdk in PDKS {
        for (upper, lower, along) in [
            ("", ", cuts = \"two_y\"", "y"),
            (", cuts = \"two_x\"", "", "x"),
            (", cuts = \"two_x\"", ", cuts = \"two_x\"", "x"),
        ] {
            let label = format!("{pdk} drains, cuts{upper}{lower}");
            let wire = format!(
                "wire(\"d\", c, contacts(upper, \"d\"{upper}), contacts(lower, \"d\"{lower}))"
            );
            let (lowered, joint) = reaches(&label, pdk, 250, true, COLUMN, &wire, "upper");
            let [(_, keeping)] = &contacts(&lowered.rows, "upper", "d")[..] else {
                panic!("{label}: one upper drain");
            };
            let [(_, reaching)] = &contacts(&lowered.rows, "lower", "d")[..] else {
                panic!("{label}: one lower drain");
            };
            let found = joints::drawn_at(&lowered, keeping, reaching, &joint.via);
            let cuts = &found.stacks[&joint.via];
            assert_eq!(axis(cuts), along, "{label}: {cuts:?}");
        }
        let label = format!("{pdk} drains, cuts that differ");
        let wire = "wire(\"d\", c, contacts(upper, \"d\", cuts = \"two_x\"), contacts(lower, \
                    \"d\", cuts = \"two_y\"))";
        let placed = placed_at(&label, pdk, 250, true, Intents::default(), COLUMN, wire);
        let said = reaching::expanded(&placed).err().unwrap_or_default();
        assert_eq!(
            said.matches(&too_near(pdk, 250)).count(),
            2,
            "{label}: {said}"
        );
    }
}

/// Of four drains of "d", two rows with halves, mirrored about their axis:
/// the upper row's `MD1 MSA | MSB MD2` over the lower one's `MD0 MSC | MSD
/// MD3`, each half placed from the axis out, MSC and MSD 250 nm the longer,
/// so that each lower drain stands outside the upper one of its half, 250
/// nm from it; and the pairs that the rows' mirror declares symmetric.
fn halves() -> (Vec<Device>, Vec<(&'static str, &'static str)>) {
    (
        vec![
            ("MSA", "x", 500),
            ("MSB", "x", 500),
            ("MSC", "x", 750),
            ("MSD", "x", 750),
            ("MD1", "d", 500),
            ("MD2", "d", 500),
            ("MD0", "d", 500),
            ("MD3", "d", 500),
        ],
        vec![
            ("MD1", "MD2"),
            ("MD0", "MD3"),
            ("MSA", "MSB"),
            ("MSC", "MSD"),
        ],
    )
}

#[test]
fn a_mirror_x_pairs_two_reaching_drains_whose_images_reach_the_same_way() {
    // One wire over both halves, its column on the axis between them: each
    // half's lower drain, the wire's first or last stop, keeps its via, and
    // the statement maps each to the other, each reaching drain to the
    // other, its turn to the other's.
    let symmetry = "                mirror_x(columns = {c: c}),\n";
    let wire = "wire(\"d\", contacts(left(upper), \"d\"), contacts(left(lower), \"d\"), c, \
                contacts(right(upper), \"d\"), contacts(right(lower), \"d\"))";
    let (devices, pairs) = halves();
    for pdk in PDKS {
        let label = format!("{pdk} drains mirror_x");
        let text = drains_diagram(
            "MD1 MSA | MSB MD2",
            "MD0 MSC | MSD MD3",
            COLUMN,
            &track(wire),
            symmetry,
            "",
        );
        let placed = place(
            &tag(&label),
            pdk,
            &text,
            &devices,
            Intents::default(),
            &pairs,
        );
        let upper = contacts(&placed.rows, "upper", "d");
        let lower = contacts(&placed.rows, "lower", "d");
        assert_eq!((upper.len(), lower.len()), (2, 2), "{label}");
        assert_eq!(left(&upper[0].1) - left(&lower[0].1), 250, "{label}");
        let left_joint = joint_of("t.d", "d", &lower[0].0, &upper[0].0);
        let right_joint = joint_of("t.d", "d", &lower[1].0, &upper[1].0);
        let expanded = reaching::expanded(&placed).unwrap_or_else(|s| panic!("{label}: {s}"));
        assert_eq!(
            turns(&expanded),
            [left_joint.turn.clone(), right_joint.turn.clone()],
            "{label}"
        );
        let pairs_of: Vec<(String, String)> = expanded
            .graph
            .as_option()
            .unwrap()
            .correspondences
            .iter()
            .flat_map(|c| &c.pairs)
            .map(|p| (p.first.clone(), p.second.clone()))
            .collect();
        let (a, b) = (&left_joint.turn, &right_joint.turn);
        assert!(
            pairs_of.contains(&(a.clone(), b.clone()))
                || pairs_of.contains(&(b.clone(), a.clone())),
            "{label}: {pairs_of:?}"
        );
        let lowered = reaching::lowered(placed, expanded)
            .unwrap_or_else(|e| panic!("{label}: refused: {}", e.refusal.failure.said()));
        for (joint, k) in [(&left_joint, 0), (&right_joint, 1)] {
            assert_joint(
                &label,
                &lowered,
                joint,
                &lower[k].1,
                &upper[k].1,
                true,
                false,
            );
        }
    }
}
