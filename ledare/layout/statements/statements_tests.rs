// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The statements' checks as statements.py gives them: a statement of
//! every kind, each refusal of `stated_problem` and its words, and the
//! text of each kind, typed and as written of values that no record holds
//! (`as_written`); statements_messages_test.py's refusals of a message
//! that no statement holds; the normalizers; a block's width, spacing,
//! same metal and generated shapes against a module, on sky130A; what a
//! block's statements state; the gates and their shares under metal; and
//! the old techniques_test.py's columns, and shields that hold or break, on
//! sky130A. The tables retain recorded values; arithmetic cases explain
//! their dimensions and rounding beside their assertions.

use buffa::{EnumValue, Message};
use circuit_rust_proto::ledare::{Connection, Device, Instance, Intent, MatchGroup, Netlist};
use pdk_rust_proto::ledare::Pdk;
use statements_rust_proto::ledare::Statements;

use super::*;

fn v(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| s.to_string()).collect()
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn shape<'a>(layer: &'a str, r: Rect, net: &'a str) -> Shape<'a> {
    Shape {
        layer,
        rect: r,
        net,
    }
}

/// What the Python's `statement_of_message` gives of a statement's
/// message: its text, or the refusal.
fn decoded(statement: Stated) -> String {
    match stated_problem(&statement) {
        Some(wrong) => format!("err {wrong}"),
        None => format!("ok {statement}"),
    }
}

fn shielded(net: &str, by: &str) -> Stated {
    Stated::Shielded(Shielded {
        net: net.into(),
        by: by.into(),
    })
}

fn cleared(rows: &[&str]) -> Stated {
    Stated::Cleared(Cleared { rows: v(rows) })
}

fn alike(gaps: &[(&str, &str)], why: &str) -> Stated {
    Stated::Alike(Alike {
        gaps: gaps.iter().map(|&(a, b)| (a.into(), b.into())).collect(),
        why: why.into(),
    })
}

fn spacing(a: &[&str], b: &[&str], times: i64) -> Stated {
    Stated::Spaced(Spaced {
        a: v(a),
        b: v(b),
        times,
    })
}

fn width(nets: &[&str], nm: i64, layers: &[&str]) -> Widened {
    Widened {
        nets: v(nets),
        nm,
        layers: v(layers),
    }
}

fn same(members: &[&str], coverage: Coverage) -> SameMetal {
    SameMetal {
        members: v(members),
        coverage,
    }
}

fn single(nets: &[&str], why: &str, at: &[&str]) -> Stated {
    Stated::SingleCuts(SingleCuts {
        nets: v(nets),
        why: why.into(),
        at: v(at),
    })
}

fn relaxed(kind: Relaxed, nets: &[&str], layers: &[&str], why: &str) -> Stated {
    Stated::Relaxation(Relaxation {
        kind,
        nets: v(nets),
        layers: v(layers),
        why: why.into(),
        at: Vec::new(),
    })
}

fn allowed(members: &[&str], why: &str) -> Stated {
    Stated::AllowUnrelatedConductors(AllowUnrelatedConductors {
        members: v(members),
        why: why.into(),
    })
}

fn order(first: &str, second: &str, relation: Relation, layers: &[&str]) -> Stated {
    Stated::Ordered(Ordered {
        first: first.into(),
        second: second.into(),
        relation,
        layers: v(layers),
    })
}

fn two(at: &[&str], along: Axis) -> Stated {
    Stated::TwoCuts(TwoCuts { at: v(at), along })
}

fn side(via: &str, other: &str, relation: Relation, layer: &str, shape: Option<i64>) -> Stated {
    Stated::Sided(Sided {
        via: via.into(),
        other: other.into(),
        relation,
        layer: layer.into(),
        shape,
    })
}

#[test]
fn the_same_metals_tolerance_is_a_hundredth_in_parts_of_ten_thousand() {
    // As statements.py's EQUAL_METAL_PARTS and EQUAL_METAL: the routing
    // lowering's rows compute in the parts, and the float is 0.01's.
    assert_eq!(EQUAL_METAL_PARTS, 100);
    assert_eq!(EQUAL_METAL.to_bits(), 0.01_f64.to_bits());
}

#[test]
fn each_statement_is_written_typed_or_refused() {
    let cases = [
        // Shield rule: net and shield must differ; both names here are vss.
        (
            shielded("vss", "vss"),
            "err shield(\"vss\", by=\"vss\"): a net can't shield itself; choose a supply or ground",
        ),
        // Shield rule: the shielded name must be nonblank.
        (
            shielded("", "g"),
            "err shield(\"\", by=\"g\"): name the net to shield",
        ),
        // Shield rule: the shielding name must be nonblank after stripping spaces.
        (
            shielded("a", " "),
            "err shield(\"a\", by=\" \"): name the net that shields it",
        ),
        // Two distinct nonblank nets satisfy the shield rule.
        (shielded("a", "vss"), "ok shield(\"a\", by=\"vss\")"),
        // Clear rule: at least one row must be named.
        (
            cleared(&[]),
            "err keep_clear(): name the rows to keep clear",
        ),
        // Clear rule: every row must be nonblank; the second is one space.
        (
            cleared(&["r1", " "]),
            "err keep_clear(\"r1\", through=\" \"): ' ' names no row",
        ),
        // Clear rule: rows must be distinct; r1 occurs twice.
        (
            cleared(&["r1", "r1"]),
            "err keep_clear(\"r1\", through=\"r1\"): names r1 twice",
        ),
        // Two distinct nonblank rows satisfy clear, in their stated order.
        (
            cleared(&["r1", "r2"]),
            "ok keep_clear(\"r1\", through=\"r2\")",
        ),
        // Alike rule: at least two gaps; one pair names only one gap.
        (
            alike(&[("a", "b")], "w"),
            "err alike(('a', 'b'), why='w'): name two gaps or more, each by its two rows",
        ),
        // Alike rule: each gap has two nonblank row names; the second lacks its lower row.
        (
            alike(&[("a", "b"), ("c", "")], "w"),
            "err alike(('a', 'b'), ('c', ''), why='w'): ('c', ''): name a gap by the row above it and the row below it",
        ),
        // Alike rule: gap pairs must be distinct, even when each pair is well formed.
        (
            alike(&[("a", "b"), ("a", "b")], "w"),
            "err alike(('a', 'b'), ('a', 'b'), why='w'): names a to b twice",
        ),
        // Alike rule: a nonblank explanation is required after the gap checks.
        (
            alike(&[("a", "b"), ("c", "d")], " "),
            "err alike(('a', 'b'), ('c', 'd'), why=' '): say why the gaps are held equal (why=...)",
        ),
        // Two distinct, well-formed gaps and a nonblank reason satisfy alike.
        (
            alike(&[("a", "b"), ("c", "d")], "held"),
            "ok alike(('a', 'b'), ('c', 'd'), why='held')",
        ),
        // Spacing rule: the intersection of the two sides is {clk}.
        (
            spacing(&["clk"], &["clk"], 2),
            "err spacing(\"clk\", \"clk\", times=2): clk is on both sides",
        ),
        // Spacing rule: neither side may be empty.
        (
            spacing(&[], &["b"], 2),
            "err spacing((), \"b\", times=2): name a net, or nets, on each side",
        ),
        // Spacing rule: an integer multiplier must be >=2; 1 is below the boundary.
        (
            spacing(&["a"], &["b"], 1),
            "err spacing(\"a\", \"b\", times=1): times=1: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
        ),
        // Disjoint nonempty sides and integer 3>=2 satisfy spacing.
        // Side formatting: a singleton loses its tuple, a pair keeps parentheses.
        (
            spacing(&["a", "b"], &["c"], 3),
            "ok spacing((\"a\", \"b\"), \"c\", times=3)",
        ),
        // Width rule: integer nm must be >0; zero is excluded.
        (
            Stated::Widened(width(&["a"], 0, &[])),
            "err min_width(\"a\", 0): 0: a width is a whole number of nm, more than 0",
        ),
        // Width rule: a negative nm too, the old statements_test.py's
        // `test_cross_checks_ignore_other_kinds_and_records_refused_by_their_own_rule`.
        (
            Stated::Widened(width(&["a"], -1, &[])),
            "err min_width(\"a\", -1): -1: a width is a whole number of nm, more than 0",
        ),
        // Width rule: at least one net must be named, checked before nm.
        (
            Stated::Widened(width(&[], 100, &[])),
            "err min_width((), 100): name a net, or nets",
        ),
        // Width rule: supplied layers must be nonblank names.
        (
            Stated::Widened(width(&["a"], 100, &[" "])),
            "err min_width(\"a\", 100, layers=\" \"): layers=\" \": name a metal, or metals, from m2 up",
        ),
        // Positive integer nm and named nets/layers satisfy width; preserve their order.
        (
            Stated::Widened(width(&["a", "b"], 400, &["m2", "m3"])),
            "ok min_width((\"a\", \"b\"), 400, layers=(\"m2\", \"m3\"))",
        ),
        // Same-metal rule: at least one member, as a subcell's drawing
        // may name the one member of a group that it draws.
        (
            Stated::SameMetal(same(&["M1"], Coverage::Nothing)),
            "ok same_metal(\"M1\", coverage=\"none\")",
        ),
        // Two distinct members exist, then the duplicate rule finds M1 twice.
        (
            Stated::SameMetal(same(&["M1", "M1", "M2"], Coverage::Nothing)),
            "err same_metal(\"M1\", \"M1\", \"M2\", coverage=\"none\"): names M1 twice",
        ),
        // Same-metal rule: every member must have a nonblank name.
        (
            Stated::SameMetal(same(&[" ", "M2"], Coverage::Nothing)),
            "err same_metal(\" \", \"M2\", coverage=\"none\"): name each member, a device of the schematic's",
        ),
        // Two distinct named members and the named coverage equal satisfy same-metal.
        (
            Stated::SameMetal(same(&["M1", "M2"], Coverage::Equal)),
            "ok same_metal(\"M1\", \"M2\", coverage=\"equal\")",
        ),
        // Single-cut rule: at least one net is required.
        (
            single(&[], "w", &[]),
            "err single_cuts((), why='w'): name a net, or nets, that keep single cuts",
        ),
        // Single-cut rule: why must explain the exception; empty text cannot.
        (
            single(&["vdd"], "", &[]),
            "err single_cuts(\"vdd\", why=''): say why the nets keep single cuts (why=...), which the sign-off table names",
        ),
        // Single-cut rule: each supplied via must have a nonblank name.
        (
            single(&["vdd"], "w", &[" "]),
            "err single_cuts(\"vdd\", at=\" \", why='w'): name each via that keeps one cut (at=...) by its routing object's name",
        ),
        // Single-cut rule: a supplied via may occur only once.
        (
            single(&["vdd"], "w", &["v", "v"]),
            "err single_cuts(\"vdd\", at=(\"v\", \"v\"), why='w'): names v twice",
        ),
        // Python's spaces take in the information separators, but not a
        // zero-width space.
        // Python whitespace rule: U+001C is an information separator, hence blank.
        (
            single(&["vdd"], "\u{1c}", &[]),
            "err single_cuts(\"vdd\", why='\\x1c'): say why the nets keep single cuts (why=...), which the sign-off table names",
        ),
        // Python whitespace rule: U+200B is not whitespace; repr escapes this format code point.
        (
            single(&["vdd"], "\u{200b}", &[]),
            "ok single_cuts(\"vdd\", why='\u{200b}')",
        ),
        // Repr rule: a reason with a single quote but no double quote uses double quotes.
        // The singleton via loses its tuple, the two nets retain theirs.
        (
            single(&["vdd", "vss"], "it's", &["v1"]),
            "ok single_cuts((\"vdd\", \"vss\"), at=\"v1\", why='it\\'s')",
        ),
        // Relaxation rule: valid names and reason; two layers keep their tuple.
        (
            relaxed(Relaxed::NoWidening, &["a"], &["m1", "m2"], "w"),
            "ok no_widening(nets=\"a\", layers=(\"m1\", \"m2\"), why='w')",
        ),
        // Least-end-caps concerns poly alone: its spelling omits layers even when given.
        (
            relaxed(Relaxed::LeastEndCaps, &["g"], &["poly"], "caps"),
            "ok least_end_caps(nets=\"g\", why='caps')",
        ),
        // Relaxation rule: why must be nonblank even for an all-net/all-layer exception.
        (
            relaxed(Relaxed::AllowMinSpace, &[], &[], " "),
            "err allow_min_space(why=' '): say why the block keeps this minimum rule",
        ),
        // Relaxation rule: an explicitly named net must be nonblank.
        (
            relaxed(Relaxed::NoWidening, &[" "], &[], "w"),
            "err no_widening(nets=\" \", why='w'): name valid nets",
        ),
        // Relaxation rule: an explicitly named layer must be nonblank.
        (
            relaxed(Relaxed::NoWidening, &[], &[""], "w"),
            "err no_widening(layers=\"\", why='w'): name valid metal layers",
        ),
        // No-matched-enclosures permits no devices, meaning all, with a reason.
        (
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: v(&[]),
                why: "w".into(),
            }),
            "ok no_matched_enclosures(why='w')",
        ),
        // No-matched-enclosures rule: each explicitly supplied device must be named.
        (
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: v(&[" "]),
                why: "w".into(),
            }),
            "err no_matched_enclosures(\" \", why='w'): name valid devices",
        ),
        // No-matched-enclosures rule: its exception needs a nonblank reason.
        (
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: v(&["M1"]),
                why: "".into(),
            }),
            "err no_matched_enclosures(\"M1\", why=''): say why the devices keep their cuts' least enclosures (why=...), which the sign-off table names",
        ),
        // Unrelated-conductors rule: name at least two members of the matched group.
        (
            allowed(&["M1"], "w"),
            "err allow_unrelated_conductors('M1', why='w'): name the matched group by all its members",
        ),
        // Unrelated-conductors rule: each member occurs once; M1 is repeated.
        (
            allowed(&["M1", "M1"], "w"),
            "err allow_unrelated_conductors('M1', 'M1', why='w'): names M1 twice",
        ),
        // Unrelated-conductors rule: each member name must be nonblank.
        (
            allowed(&[" ", "M2"], "w"),
            "err allow_unrelated_conductors(' ', 'M2', why='w'): name valid devices",
        ),
        // Unrelated-conductors rule: the waiver needs a nonblank reason.
        (
            allowed(&["M1", "M2"], " "),
            "err allow_unrelated_conductors('M1', 'M2', why=' '): say why the layout allows other nets' conductors over the group's gates (why=...), which the sign-off table names",
        ),
        // Two distinct named members and a reason satisfy the waiver; members use repr.
        (
            allowed(&["M1", "M2"], "w"),
            "ok allow_unrelated_conductors('M1', 'M2', why='w')",
        ),
        // Order rule: its two objects must differ; a is repeated.
        (
            order("a", "a", Relation::Below, &[]),
            "err order('a', 'a', 'below'): names a twice",
        ),
        // Order rule: both objects must have nonblank names.
        (
            order(" ", "b", Relation::Above, &[]),
            "err order(' ', 'b', 'above'): name two objects of the routing",
        ),
        // Order formatting uses repr of the layer tuple, so one item keeps its comma.
        (
            order("a", "b", Relation::LeftOf, &["m2"]),
            "ok order('a', 'b', 'left of', layers=('m2',))",
        ),
        // Order formatting uses repr of both layers, in the given order.
        (
            order("a", "b", Relation::RightOf, &["m2", "m3"]),
            "ok order('a', 'b', 'right of', layers=('m2', 'm3'))",
        ),
        // Side rule: the via and the item differ; v is repeated.
        (
            side("v", "v", Relation::Above, "m2", None),
            "err side('v', 'v', 'above', layer='m2'): names v twice",
        ),
        // Side rule: the via is named, not blank.
        (
            side(" ", "w", Relation::Above, "m2", None),
            "err side(' ', 'w', 'above', layer='m2'): name the via whose pads stand on a side",
        ),
        // Side rule: the item is named, not blank.
        (
            side("v", "", Relation::Below, "m2", None),
            "err side('v', '', 'below', layer='m2'): name the item of the routing that the via's pads come near",
        ),
        // Side rule: the pads' layer is named, not blank.
        (
            side("v", "w", Relation::LeftOf, " ", None),
            "err side('v', 'w', 'left of', layer=' '): layer=' ': name the pads' layer by its name",
        ),
        // A via, another item, a relation and a layer state a side, each by
        // its repr.
        (
            side("v", "w", Relation::RightOf, "m2", None),
            "ok side('v', 'w', 'right of', layer='m2')",
        ),
        // A shape's place, a whole number from 0, by its repr.
        (
            side("v", "w", Relation::RightOf, "m2", Some(0)),
            "ok side('v', 'w', 'right of', layer='m2', shape=0)",
        ),
        // Side rule: a place is no less than 0.
        (
            side("v", "w", Relation::RightOf, "m2", Some(-1)),
            "err side('v', 'w', 'right of', layer='m2', shape=-1): shape=-1: name the item's shape by its place among them, a whole number from 0",
        ),
        // Two-cut rule: at least one via is required.
        (
            two(&[], Axis::X),
            "err two_cuts(at=(), along='x'): name each via whose cuts stand two (at=...) by its routing object's name",
        ),
        // Two-cut rule: each via occurs once; v is repeated.
        (
            two(&["v", "v"], Axis::Y),
            "err two_cuts(at=(\"v\", \"v\"), along='y'): names v twice",
        ),
        // Two distinct named vias and the named axis x satisfy two-cuts.
        (
            two(&["v", "w"], Axis::X),
            "ok two_cuts(at=(\"v\", \"w\"), along='x')",
        ),
        // No-end-pads may cover all nets/layers: empty selectors are omitted.
        (
            relaxed(Relaxed::NoEndPads, &[], &[], "w"),
            "ok no_end_pads(why='w')",
        ),
        // No-notch-fill names one net: unwrap its singleton, omit the empty layers.
        (
            relaxed(Relaxed::NoNotchFill, &["a"], &[], "w"),
            "ok no_notch_fill(nets=\"a\", why='w')",
        ),
        // Least-enclosures names one layer: unwrap its singleton, omit the empty nets.
        (
            relaxed(Relaxed::LeastEnclosures, &[], &["m2"], "w"),
            "ok least_enclosures(layers=\"m2\", why='w')",
        ),
    ];
    for (statement, expected) in cases {
        // Its written form types back to it, or to its refusal.
        let back = match expected.strip_prefix("err ") {
            Some(wrong) => Err(wrong.to_string()),
            None => Ok(statement.clone()),
        };
        assert_eq!(typed(&written(&statement)), back);
        assert_eq!(decoded(statement), expected);
    }
}

#[test]
fn a_relaxations_vias_are_read_of_a_no_end_pads_alone() {
    // statements_messages.py reads `at` of a no_end_pads, and none of the
    // other relaxations, whose classes hold no vias: a no_widening with
    // vias is the no_widening without them.
    let relaxed = |at: &[&str]| cell_rust_proto::ledare::RelaxationStatement {
        nets: v(&["y"]),
        layers: v(&["m1"]),
        why: "DFM".into(),
        at: v(at),
        ..Default::default()
    };
    let read = |kind: statement::Kind| {
        from_message(&messages::Statement {
            kind: Some(kind),
            ..Default::default()
        })
        .expect("a statement")
    };
    assert_eq!(
        read(statement::Kind::NoWidening(Box::new(relaxed(&["v1"])))),
        read(statement::Kind::NoWidening(Box::new(relaxed(&[]))))
    );
    let Stated::Relaxation(pads) = read(statement::Kind::NoEndPads(Box::new(relaxed(&["v1"]))))
    else {
        panic!("a relaxation");
    };
    assert_eq!(pads.at, v(&["v1"]));
}

#[test]
fn a_message_that_no_statement_holds_is_refused_naming_its_field() {
    // statements_messages_test.py's refusals: a kind unset, and each
    // enum unspecified or of a value that the file doesn't know.
    use statements_rust_proto::ledare::{Ordered as O, SameMetal as S, Sided as D, TwoCuts as T};
    let refused = |kind: Option<statement::Kind>| {
        from_message(&messages::Statement {
            kind,
            ..Default::default()
        })
        .expect_err("refused")
    };
    let coverage = |n| {
        Some(statement::Kind::SameMetal(Box::new(S {
            members: v(&["M1", "M2"]),
            coverage: EnumValue::from(n),
            ..Default::default()
        })))
    };
    let relation = |n| {
        Some(statement::Kind::Ordered(Box::new(O {
            first: "a".into(),
            second: "b".into(),
            relation: EnumValue::from(n),
            ..Default::default()
        })))
    };
    let side_relation = |n| {
        Some(statement::Kind::Sided(Box::new(D {
            via: "v".into(),
            other: "w".into(),
            relation: EnumValue::from(n),
            layer: "m2".into(),
            ..Default::default()
        })))
    };
    let along = |n| {
        Some(statement::Kind::TwoCuts(Box::new(T {
            at: v(&["v"]),
            along: EnumValue::from(n),
            ..Default::default()
        })))
    };
    for (kind, words) in [
        (None, "statement: its kind is unset"),
        (coverage(0), "statement.same_metal.coverage: unspecified"),
        (
            coverage(5),
            "statement.same_metal.coverage: unknown value 5",
        ),
        (relation(0), "statement.ordered.relation: unspecified"),
        (relation(9), "statement.ordered.relation: unknown value 9"),
        (side_relation(0), "statement.sided.relation: unspecified"),
        (
            side_relation(7),
            "statement.sided.relation: unknown value 7",
        ),
        (along(0), "statement.two_cuts.along: unspecified"),
        (along(3), "statement.two_cuts.along: unknown value 3"),
    ] {
        assert_eq!(refused(kind), words);
    }
    // And one that Layout.state refuses, in stated_problem's words.
    let shield = Some(statement::Kind::Shielded(Box::new(
        statements_rust_proto::ledare::Shielded {
            net: "vss".into(),
            by: "vss".into(),
            ..Default::default()
        },
    )));
    assert!(refused(shield).ends_with("a net can't shield itself; choose a supply or ground"));
}

#[test]
fn every_kind_is_written_as_the_message_that_reads_back_as_it() {
    // testdata/statements.txtpb, a statement of every kind: each record
    // written as its message reads back as itself, and its message is the
    // one that Python encoded.
    let stated = Statements::decode_from_slice(&runfile("STATEMENTS")).expect("decodes");
    for message in &stated.statements {
        let record = from_message(message).expect("a statement");
        let written = to_message(&record);
        assert_eq!(from_message(&written), Ok(record));
        assert_eq!(&written, message);
    }
}

#[test]
fn a_no_end_pads_at_vias_is_written_with_its_vias() {
    // The vias of a `no_end_pads` that names them, which a procedural
    // layout's host writes by `to_message`, as Stick's expansion writes
    // them.
    let record = Stated::Relaxation(Relaxation {
        kind: Relaxed::NoEndPads,
        nets: v(&["tail"]),
        layers: v(&["m3"]),
        why: "the tail's column lands among its taps".into(),
        at: v(&["tail.via1", "tail_column"]),
    });
    let written = to_message(&record);
    let Some(statement::Kind::NoEndPads(relaxed)) = &written.kind else {
        panic!("not a no_end_pads: {written:?}");
    };
    assert_eq!(relaxed.at, v(&["tail.via1", "tail_column"]));
    assert_eq!(from_message(&written), Ok(record));
}

#[test]
fn every_kind_of_the_textproto_decodes_to_its_record() {
    // testdata/statements.txtpb, a statement of every kind, which Python
    // encoded: each its whole record, in order.
    let stated = Statements::decode_from_slice(&runfile("STATEMENTS")).expect("decodes");
    let found: Vec<Stated> = stated
        .statements
        .iter()
        .map(|m| from_message(m).expect("a statement"))
        .collect();
    let widened = |nets: &[&str], nm, layers: &[&str]| Stated::Widened(width(nets, nm, layers));
    let same = |members: &[&str], coverage| Stated::SameMetal(same(members, coverage));
    let declined = |devices: &[&str], why: &str| {
        Stated::NoMatchedEnclosures(NoMatchedEnclosures {
            devices: v(devices),
            why: why.into(),
        })
    };
    let expected = vec![
        shielded("clk", "vss"),
        cleared(&["pair", "load"]),
        alike(
            &[("a", "b"), ("c", "d")],
            "the picture's declarations keep the gaps each other's images",
        ),
        spacing(&["clk"], &["outn", "outp"], 2),
        widened(&["vdd"], 600, &[]),
        widened(&["vss", "vdd"], 800, &["m2", "m3"]),
        same(&["M1", "M2"], Coverage::Nothing),
        same(&["M3", "M4"], Coverage::Equal),
        single(&["vdd"], "the landing's pad stands too near", &[]),
        single(&["x"], "a named via", &["via.E.sink1+3"]),
        relaxed(Relaxed::NoWidening, &["clk"], &["m2"], "measured load"),
        relaxed(Relaxed::NoEndPads, &["clk"], &["m2"], "measured load"),
        relaxed(Relaxed::NoNotchFill, &[], &[], "the whole cell"),
        relaxed(Relaxed::LeastEndCaps, &["clk"], &[], "every layer"),
        relaxed(Relaxed::LeastEnclosures, &[], &["m1"], "every net"),
        relaxed(
            Relaxed::AllowMinSpace,
            &["x"],
            &["poly", "diff"],
            "the rows",
        ),
        declined(&[], "every matched device"),
        declined(&["M1", "M2"], "the pair"),
        allowed(&["M1", "M2"], "the bus"),
        order("w", "v", Relation::Below, &["m2"]),
        order("a", "b", Relation::LeftOf, &[]),
        order("a", "b", Relation::RightOf, &[]),
        order("a", "b", Relation::Above, &[]),
        two(&["v", "u"], Axis::X),
        two(&["w"], Axis::Y),
        side("v", "w", Relation::Above, "m2", None),
        side("v", "o", Relation::LeftOf, "m1", Some(2)),
    ];
    assert_eq!(found, expected);
    for record in found {
        assert_eq!(typed(&written(&record)), Ok(record));
    }
}

#[test]
fn every_field_of_every_kind_reaches_its_record() {
    // A message of each kind with each of its fields set, none at its
    // default, and the whole record that it holds.
    use cell_rust_proto::ledare::{
        AllowUnrelatedConductors as AllowedMessage, RelaxationStatement,
    };
    use parameters_rust_proto::ledare::{
        NoMatchedEnclosures as DeclinedMessage, SingleCuts as SingleMessage,
    };
    use statements_rust_proto::ledare::{
        Alike as AlikeMessage, AlikeGap, Cleared as ClearedMessage, Ordered as OrderedMessage,
        SameMetal as SameMessage, Shielded as ShieldedMessage, Spaced as SpacedMessage,
        TwoCuts as TwoMessage, Widened as WidenedMessage,
    };
    let relaxation = || {
        Box::new(RelaxationStatement {
            nets: v(&["n1", "n2"]),
            layers: v(&["m2", "m3"]),
            why: "kept".into(),
            ..Default::default()
        })
    };
    let relaxed_record = |kind| relaxed(kind, &["n1", "n2"], &["m2", "m3"], "kept");
    let cases: Vec<(statement::Kind, Stated)> = vec![
        (
            statement::Kind::Shielded(Box::new(ShieldedMessage {
                net: "clk".into(),
                by: "vss".into(),
                ..Default::default()
            })),
            shielded("clk", "vss"),
        ),
        (
            statement::Kind::Cleared(Box::new(ClearedMessage {
                rows: v(&["r2", "r1"]),
                ..Default::default()
            })),
            cleared(&["r2", "r1"]),
        ),
        (
            statement::Kind::Alike(Box::new(AlikeMessage {
                gaps: vec![
                    AlikeGap {
                        upper: "a".into(),
                        lower: "b".into(),
                        ..Default::default()
                    },
                    AlikeGap {
                        upper: "c".into(),
                        lower: "d".into(),
                        ..Default::default()
                    },
                ],
                why: "images".into(),
                ..Default::default()
            })),
            alike(&[("a", "b"), ("c", "d")], "images"),
        ),
        (
            statement::Kind::Spaced(Box::new(SpacedMessage {
                a: v(&["b", "a"]),
                b: v(&["c"]),
                times: 3,
                ..Default::default()
            })),
            spacing(&["b", "a"], &["c"], 3),
        ),
        (
            statement::Kind::Widened(Box::new(WidenedMessage {
                nets: v(&["b", "a"]),
                nm: 700,
                layers: v(&["m3", "m2"]),
                ..Default::default()
            })),
            Stated::Widened(width(&["b", "a"], 700, &["m3", "m2"])),
        ),
        (
            statement::Kind::SameMetal(Box::new(SameMessage {
                members: v(&["M2", "M1"]),
                coverage: EnumValue::from(same_metal::Coverage::EQUAL),
                ..Default::default()
            })),
            Stated::SameMetal(same(&["M2", "M1"], Coverage::Equal)),
        ),
        (
            statement::Kind::SingleCuts(Box::new(SingleMessage {
                nets: v(&["vss", "vdd"]),
                why: Some("tight".into()),
                at: v(&["v2", "v1"]),
                ..Default::default()
            })),
            single(&["vss", "vdd"], "tight", &["v2", "v1"]),
        ),
        (
            statement::Kind::NoWidening(relaxation()),
            relaxed_record(Relaxed::NoWidening),
        ),
        (
            statement::Kind::NoEndPads(relaxation()),
            relaxed_record(Relaxed::NoEndPads),
        ),
        (
            statement::Kind::NoNotchFill(relaxation()),
            relaxed_record(Relaxed::NoNotchFill),
        ),
        (
            statement::Kind::LeastEndCaps(relaxation()),
            relaxed_record(Relaxed::LeastEndCaps),
        ),
        (
            statement::Kind::LeastEnclosures(relaxation()),
            relaxed_record(Relaxed::LeastEnclosures),
        ),
        (
            statement::Kind::AllowMinSpace(relaxation()),
            relaxed_record(Relaxed::AllowMinSpace),
        ),
        (
            statement::Kind::NoMatchedEnclosures(Box::new(DeclinedMessage {
                devices: v(&["M2", "M1"]),
                why: Some("costly".into()),
                ..Default::default()
            })),
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: v(&["M2", "M1"]),
                why: "costly".into(),
            }),
        ),
        (
            statement::Kind::AllowUnrelatedConductors(Box::new(AllowedMessage {
                members: v(&["M2", "M1"]),
                why: "bus".into(),
                ..Default::default()
            })),
            allowed(&["M2", "M1"], "bus"),
        ),
        (
            statement::Kind::Ordered(Box::new(OrderedMessage {
                first: "w".into(),
                second: "v".into(),
                relation: EnumValue::from(ordered::Relation::RIGHT_OF),
                layers: v(&["m3", "m2"]),
                ..Default::default()
            })),
            order("w", "v", Relation::RightOf, &["m3", "m2"]),
        ),
        (
            statement::Kind::TwoCuts(Box::new(TwoMessage {
                at: v(&["v2", "v1"]),
                along: EnumValue::from(two_cuts::Axis::Y),
                ..Default::default()
            })),
            two(&["v2", "v1"], Axis::Y),
        ),
    ];
    assert_eq!(cases.len(), 17);
    for (kind, record) in cases {
        let message = messages::Statement {
            kind: Some(kind),
            ..Default::default()
        };
        assert_eq!(from_message(&message), Ok(record));
    }
}

#[test]
fn the_normalizers_sort_each_side_once() {
    assert_eq!(
        spaced(&v(&["b", "a", "a"]), &v(&["c"]), 3).to_string(),
        "spacing((\"a\", \"b\"), \"c\", times=3)"
    );
    assert_eq!(
        spaced(&v(&["z"]), &v(&["b", "a"]), 2).to_string(),
        "spacing((\"a\", \"b\"), \"z\", times=2)"
    );
    assert_eq!(
        widened(&v(&["b", "a"]), 400, &v(&["m3", "m2", "m3"])).to_string(),
        "min_width((\"a\", \"b\"), 400, layers=(\"m2\", \"m3\"))"
    );
    assert_eq!(
        widened(&v(&["a"]), 400, &[]).to_string(),
        "min_width(\"a\", 400)"
    );
    // The old stated_techniques_test.py's and statements_test.py's
    // `ConstructorsTest`'s, as `spacing` and `width` wrote their statements:
    // a spacing reads one way whichever set comes first, a net named twice
    // once, and its times kept; a width's nets and layers sorted, a layer
    // named twice once, one bare, none for every metal from m2 up.
    let clk = spaced(&v(&["outp", "outn"]), &v(&["clk"]), 2);
    assert_eq!(
        clk.to_string(),
        "spacing(\"clk\", (\"outn\", \"outp\"), times=2)"
    );
    assert_eq!(clk, spaced(&v(&["clk"]), &v(&["outn", "outp", "outn"]), 2));
    assert_ne!(clk, spaced(&v(&["clk"]), &v(&["outn", "outp"]), 3));
    assert_eq!(
        spaced(&v(&["b", "a"]), &v(&["c"]), 2),
        Spaced {
            a: v(&["a", "b"]),
            b: v(&["c"]),
            times: 2
        }
    );
    let wide = widened(&v(&["vss", "out"]), 2400, &v(&["m3", "m2"]));
    assert_eq!(
        wide.to_string(),
        "min_width((\"out\", \"vss\"), 2400, layers=(\"m2\", \"m3\"))"
    );
    for layers in [&["m2", "m3"][..], &["m3", "m2", "m3"][..]] {
        assert_eq!(widened(&v(&["out", "vss"]), 2400, &v(layers)), wide);
    }
    assert_eq!(
        widened(&v(&["out"]), 2400, &v(&["m3"])).to_string(),
        "min_width(\"out\", 2400, layers=\"m3\")"
    );
    let every = widened(&v(&["out"]), 2400, &[]);
    assert_eq!(every.to_string(), "min_width(\"out\", 2400)");
    assert!(every.layers.is_empty());
    assert_eq!(
        widened(&v(&["a"]), 600, &v(&["m3"])),
        Widened {
            nets: v(&["a"]),
            nm: 600,
            layers: v(&["m3"])
        }
    );
}

/// The bytes of a file of the test's runfiles, by the variable that holds
/// its rlocation path.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    std::fs::read(file).expect("the file's bytes")
}

/// A PDK's descriptor, which the build compiled, by its name.
fn tech(name: &str) -> Tech {
    let bytes = runfile(&name.to_uppercase());
    Tech::new(Pdk::decode_from_slice(&bytes).expect("decodes")).expect("rules")
}

fn device(name: &str, g: &str, s: &str, d: &str) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            g: g.into(),
            s: s.into(),
            d: d.into(),
            finger_width_nm: 1000,
            length_nm: 150,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// A module "blk" of `nets` alone.
fn of_nets(nets: &[&str]) -> Module {
    Module {
        name: "blk".into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: v(nets),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The tests' block: nets, MOSFETs M1, M2 and M4 and a resistor, M1 and M2
/// a matched group that asks for the same metal, and M2 and M4 one that
/// doesn't.
fn block() -> Module {
    let group = |members: &[&str], equal: bool| Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: v(members),
            geometry: if equal {
                vec![EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE)]
            } else {
                vec![]
            },
            ..Default::default()
        }))),
        ..Default::default()
    };
    let resistor = Device {
        name: "R1".into(),
        kind: Some(device::Kind::PdkResistor(Box::default())),
        ..Default::default()
    };
    Module {
        name: "blk".into(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            nets: v(&["a", "b", "g", "s", "d", "vdd", "vss"]),
            devices: vec![
                device("M1", "g", "s", "d"),
                device("M2", "g", "s", "d"),
                device("M4", "g", "s", "s"),
                resistor,
            ],
            intents: vec![
                group(&["M1", "M2"], true),
                group(&["M2", "M4"], false),
                Intent {
                    kind: Some(intent::Kind::Symmetry(Box::default())),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_blocks_widths_are_checked_against_its_nets_and_metals() {
    let tech = tech("sky130A");
    let module = block();
    let w = width(&["a"], 400, &[]);
    let check = |frozen, stated: &[Stated], statement: &Widened| {
        routed_width_problem(&tech, &module, "blk", frozen, stated, statement).unwrap_or_default()
    };
    for (frozen, stated, statement, expected) in [
        (
            true,
            vec![],
            w.clone(),
            "min_width(\"a\", 400): blk is finished",
        ),
        (
            false,
            vec![],
            width(&["a"], 400, &["m1"]),
            "min_width(\"a\", 400, layers=\"m1\"): m1 is no layer that a width sizes: its wires are the contacts' stubs and straps, which keep their least, and a rail's height is place_rows's rail_widths",
        ),
        (
            false,
            vec![],
            width(&["a"], 400, &["via1"]),
            "min_width(\"a\", 400, layers=\"via1\"): via1 is a cut, not a metal; a width sizes m2, m3, m4, m5",
        ),
        (
            false,
            vec![],
            width(&["a"], 400, &["nope"]),
            "min_width(\"a\", 400, layers=\"nope\"): nope is no metal of sky130A; a width sizes m2, m3, m4, m5",
        ),
        (
            false,
            vec![],
            width(&["zz"], 400, &[]),
            "min_width(\"zz\", 400): blk has no net 'zz'",
        ),
        (
            false,
            vec![],
            width(&["zz", "yy", "a"], 400, &[]),
            "min_width((\"zz\", \"yy\", \"a\"), 400): blk has no net 'yy'; blk has no net 'zz'",
        ),
        (
            false,
            vec![Stated::Widened(width(&["a", "b"], 600, &[]))],
            w.clone(),
            "min_width(\"a\", 400): a is already 0.6 um wide (min_width((\"a\", \"b\"), 600)): a net's wires are one width",
        ),
        (
            false,
            vec![Stated::Widened(width(&["a"], 400, &["m3"]))],
            w.clone(),
            "min_width(\"a\", 400): a is already sized on m3 (min_width(\"a\", 400, layers=\"m3\")): one statement sizes a net's wires",
        ),
        (
            false,
            vec![Stated::Widened(width(&["b"], 600, &[]))],
            w.clone(),
            "",
        ),
        (
            false,
            vec![shielded("a", "vss"), Stated::Widened(w.clone())],
            width(&["a"], 400, &["m3"]),
            "min_width(\"a\", 400, layers=\"m3\"): a is already sized on every metal from m2 up (min_width(\"a\", 400)): one statement sizes a net's wires",
        ),
    ] {
        assert_eq!(check(frozen, &stated, &statement), expected);
    }
    assert_eq!(sized_layers(&tech, &w), ["m2", "m3", "m4", "m5"]);
    assert_eq!(sized_layers(&tech, &width(&["a"], 400, &["m3"])), ["m3"]);
    let metals = &tech.pdk().layout.metals;
    let least: Vec<i64> = metals
        .iter()
        .map(|m| least_spacing(&tech, m, 3).expect("a space"))
        .collect();
    assert_eq!(least, [420, 420, 900, 900, 4800]);
}

#[test]
fn a_spacing_from_its_own_shield_is_refused() {
    let shield = shielded("a", "vss");
    let apart = Spaced {
        a: v(&["a"]),
        b: v(&["vss"]),
        times: 3,
    };
    let words = "spacing(\"a\", \"vss\", times=3): vss shields a (shield(\"a\", by=\"vss\")) within \
                 room for another wire of it, which a spacing of the two contradicts once it asks \
                 for that room (from 3 times the least spacing, where a layer's wires are as wide \
                 as its spacing) and short of it narrows: state one or the other";
    assert_eq!(
        routed_spacing_problem("blk", false, std::slice::from_ref(&shield), &apart).as_deref(),
        Some(words)
    );
    assert_eq!(
        routed_spacing_problem("blk", true, &[], &apart).as_deref(),
        Some("spacing(\"a\", \"vss\", times=3): blk is finished")
    );
    assert_eq!(
        routed_spacing_problem("blk", false, &[shielded("b", "vss")], &apart),
        None
    );
    let stated = [shield.clone(), Stated::Spaced(apart)];
    assert_eq!(spaced_from_shield(&shield, &stated).as_deref(), Some(words));
}

#[test]
fn width_conflicts_name_the_shared_nets_and_first_conflicting_statement() {
    let tech = tech("sky130A");
    let own = width(&["z", "a", "z"], 600, &[]);
    let first = Stated::Widened(width(&["z", "b", "a", "z"], 875, &[]));
    let later = Stated::Widened(width(&["a"], 900, &[]));
    let module = of_nets(&["a", "b", "z"]);
    // The intersection is {a,z}, sorted and unique. The first conflicting
    // statement wins (875 / 1000 = 0.875 um), not the later 0.9 um width.
    assert_eq!(
        block_width_problem(&tech, &own, &[first, later], &module, "blk").as_deref(),
        Some(
            "min_width((\"z\", \"a\", \"z\"), 600): a and z are already 0.875 um wide \
              (min_width((\"z\", \"b\", \"a\", \"z\"), 875)): a net's wires are one width"
        )
    );
    // Validation of layers precedes unknown nets, which precede conflicts.
    let invalid = width(&["missing"], 600, &["via1"]);
    assert_eq!(
        block_width_problem(&tech, &invalid, &[], &module, "blk").as_deref(),
        Some(
            "min_width(\"missing\", 600, layers=\"via1\"): via1 is a cut, not a metal; \
              a width sizes m2, m3, m4, m5"
        )
    );
    let unknown = width(&["z", "a", "z"], 600, &[]);
    assert_eq!(
        block_width_problem(
            &tech,
            &unknown,
            &[Stated::Widened(width(&["a"], 900, &[]))],
            &of_nets(&["b"]),
            "blk"
        )
        .as_deref(),
        Some("min_width((\"z\", \"a\", \"z\"), 600): blk has no net 'a'; blk has no net 'z'")
    );
}

#[test]
fn spacing_from_a_shield_is_relevant_to_either_statement_in_either_orientation() {
    let shield = shielded("a", "vss");
    for (a, b) in [(["a"], ["vss"]), (["vss"], ["a"])] {
        let apart = spacing(&a, &b, 2);
        let all = [shield.clone(), apart.clone()];
        // Even twice the least narrows the shield's promised room, before
        // three times contradicts it. Both orientations and either member
        // of the pair must find the same first contradiction.
        let words = format!(
            "{apart}: vss shields a (shield(\"a\", by=\"vss\")) within room for another wire of it, \
             which a spacing of the two contradicts once it asks for that room (from 3 times the \
             least spacing, where a layer's wires are as wide as its spacing) and short of it \
             narrows: state one or the other"
        );
        assert_eq!(spaced_from_shield(&shield, &all), Some(words.clone()));
        assert_eq!(spaced_from_shield(&apart, &all), Some(words));
        // An existing contradiction doesn't refuse an unrelated statement.
        assert_eq!(spaced_from_shield(&shielded("b", "vss"), &all), None);
    }
    for apart in [spacing(&["a"], &["x"], 2), spacing(&["x"], &["vss"], 2)] {
        // Both the shielded net and its shield have to occur, on opposite
        // sides. Matching just one of them must not refuse this pair.
        assert_eq!(spaced_from_shield(&shield, &[shield.clone(), apart]), None);
    }
}

#[test]
fn the_same_metal_is_of_a_matched_group_that_asks_for_it() {
    let module = block();
    let check = |frozen, statement: SameMetal| {
        block_same_metal_problem(&module, "blk", frozen, &statement, false).unwrap_or_default()
    };
    for (frozen, statement, expected) in [
        (
            true,
            same(&["M1", "M2"], Coverage::Nothing),
            "same_metal(\"M1\", \"M2\", coverage=\"none\"): blk is finished",
        ),
        (
            false,
            same(&["M1", "R1", "MX"], Coverage::Nothing),
            "same_metal(\"M1\", \"R1\", \"MX\", coverage=\"none\"): R1 and MX are not MOSFETs of blk",
        ),
        (
            false,
            same(&["M1", "MX"], Coverage::Nothing),
            "same_metal(\"M1\", \"MX\", coverage=\"none\"): MX is not a MOSFET of blk",
        ),
        (
            false,
            same(&["M1", "M4"], Coverage::Nothing),
            "same_metal(\"M1\", \"M4\", coverage=\"none\"): M1 and M4 aren't a matched group of blk's, whose intent it serves",
        ),
        (
            false,
            same(&["M2", "M4"], Coverage::Equal),
            "same_metal(\"M2\", \"M4\", coverage=\"equal\"): the group M2+M4 doesn't ask for the same metal (EqualMetalCoverage, which the moderate and precise presets include), the intent that it serves",
        ),
        (false, same(&["M2", "M1"], Coverage::Equal), ""),
    ] {
        assert_eq!(check(frozen, statement), expected);
    }
    // A block's own layout names a group whole: part of one is refused.
    assert_eq!(
        check(false, same(&["M1"], Coverage::Nothing)),
        "same_metal(\"M1\", coverage=\"none\"): names part of the matched group M1+M2: a block's own layout states the same metal of a group whole, and only a subcell's drawing states it of part of one, the members that it draws",
    );
    let names: Vec<String> = mosfets(&module).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["M1", "M2", "M4"]);
    // A module of cards has no netlist: no MOSFETs.
    let spice = Module {
        name: "x".into(),
        ..Default::default()
    };
    assert!(mosfets(&spice).is_empty());
}

#[test]
fn a_subcell_states_the_same_metal_of_part_of_a_group_at_none_alone() {
    // A subcell's drawing, a cut of the block's circuit, may name the
    // members of a group that it draws, where other drawings draw the rest,
    // at coverage "none"; the block's own layout states the group whole.
    let module = block();
    let check = |cut, statement: SameMetal| {
        block_same_metal_problem(&module, "blk", false, &statement, cut).unwrap_or_default()
    };
    for (cut, statement, expected) in [
        (true, same(&["M1"], Coverage::Nothing), ""),
        // M2 is of M1+M2, which asks for the same metal, and of M2+M4,
        // which doesn't.
        (true, same(&["M2"], Coverage::Nothing), ""),
        (
            true,
            same(&["M1"], Coverage::Equal),
            "same_metal(\"M1\", coverage=\"equal\"): names part of the matched group M1+M2, which a subcell states at coverage \"none\" alone: the members' shares compared across separate solves can't be held by either solve, so the block's own layout states the group's equal coverage whole",
        ),
        (
            true,
            same(&["M4"], Coverage::Nothing),
            "same_metal(\"M4\", coverage=\"none\"): the group M2+M4, of which it names part, doesn't ask for the same metal (EqualMetalCoverage, which the moderate and precise presets include), the intent that it serves",
        ),
        (
            true,
            same(&["M1", "M4"], Coverage::Nothing),
            "same_metal(\"M1\", \"M4\", coverage=\"none\"): M1 and M4 aren't a matched group of blk's, whose intent it serves",
        ),
        // A whole group keeps the rule of a block's, at either coverage.
        (true, same(&["M2", "M1"], Coverage::Equal), ""),
        (true, same(&["M1", "M2"], Coverage::Nothing), ""),
        (
            false,
            same(&["M1"], Coverage::Nothing),
            "same_metal(\"M1\", coverage=\"none\"): names part of the matched group M1+M2: a block's own layout states the same metal of a group whole, and only a subcell's drawing states it of part of one, the members that it draws",
        ),
    ] {
        assert_eq!(check(cut, statement), expected);
    }
    // The one check of a statement's members passes the cut on, and a
    // waiver names a group whole in a cut too.
    let stated = |statement: Stated, cut| {
        matched_statement_problem(&module, "blk", false, &statement, &[], cut).unwrap_or_default()
    };
    assert_eq!(
        stated(Stated::SameMetal(same(&["M1"], Coverage::Nothing)), true),
        ""
    );
    assert_ne!(
        stated(Stated::SameMetal(same(&["M1"], Coverage::Nothing)), false),
        ""
    );
}

#[test]
fn generated_shapes_are_on_the_pdks_layers_and_the_blocks_nets() {
    let tech = tech("sky130A");
    let module = block();
    let r = rect(0, 0, 1, 1);
    for (s, expected) in [
        (shape("nope", r, "a"), "sky130A has no layer 'nope'"),
        (shape("m1", r, "zz"), "blk has no net 'zz'"),
        (shape("m1", r, ""), ""),
        (shape("m1", r, "a"), ""),
    ] {
        assert_eq!(
            generated_problem(&tech, &module, "blk", &s).unwrap_or_default(),
            expected
        );
    }
}

#[test]
fn a_net_is_the_blocks_or_none() {
    // The test of a generated shape's net, which the rows' placement makes
    // of a tap row's: a net of the schematic's passes; any other is named
    // with the block, no net among them, which a generated shape alone may
    // be on (generated_shapes_are_on_the_pdks_layers_and_the_blocks_nets).
    let module = block();
    assert_eq!(net_problem(&module, "blk", "a"), None);
    assert_eq!(
        net_problem(&module, "blk", "").as_deref(),
        Some("blk has no net ''")
    );
    assert_eq!(
        net_problem(&module, "blk", "zz").as_deref(),
        Some("blk has no net 'zz'")
    );
    assert_eq!(
        net_problem(&module, "blk", "d is in other").as_deref(),
        Some("blk has no net 'd is in other'")
    );
    // A module of no netlist has no net.
    assert_eq!(
        net_problem(&Module::default(), "blk", "a").as_deref(),
        Some("blk has no net 'a'")
    );
}

#[test]
fn a_net_asked_for_by_another_pin_on_it_is_told_the_name_to_write() {
    // A net has one name (decisions/schematics.md, "A net's name is an
    // identifier or the connection that names it, ..."): a device's terminal or an
    // instance's port on it, by a connection's form, is refused with its net's
    // name; a pin that the module hasn't is no net of it.
    let mut module = block();
    if let Some(module::Body::Netlist(netlist)) = &mut module.body {
        netlist.instances.push(Instance {
            name: "X1".into(),
            module: "child".into(),
            connections: vec![Connection {
                port: "out".into(),
                net: "b".into(),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    assert_eq!(
        net_problem(&module, "blk", "M1.g").as_deref(),
        Some("'M1.g' is on the net 'g'; write 'g'")
    );
    assert_eq!(
        net_problem(&module, "blk", "X1.out").as_deref(),
        Some("'X1.out' is on the net 'b'; write 'b'")
    );
    for none in ["M1.x", "M9.g", "X1.in", "M1.g.h"] {
        assert_eq!(
            net_problem(&module, "blk", none),
            Some(format!("blk has no net '{none}'")),
            "{none}"
        );
    }
    assert_eq!(
        nets_problem(&module, "blk", ["a", "M2.d", "zz"]).as_deref(),
        Some("'M2.d' is on the net 'd'; write 'd'; blk has no net 'zz'")
    );
}

#[test]
fn net_problem_hints_port_groups_only_after_ordinary_net_lookup_fails() {
    use circuit_rust_proto::ledare::Port;

    let mut module = block();
    module.ports = vec![
        // A port group named "outputs" with no net of that name.
        Port {
            name: "o0".into(),
            group: "outputs".into(),
            ..Default::default()
        },
        // A port group named "a" that collides with real net "a" in `module.netlist.nets`.
        Port {
            name: "b0".into(),
            group: "a".into(),
            ..Default::default()
        },
    ];
    // Real net wins even when a port group has the exact same spelling.
    assert_eq!(net_problem(&module, "blk", "a"), None);
    // Missing net that matches a declared port group gets the group hint.
    assert_eq!(
        net_problem(&module, "blk", "outputs").as_deref(),
        Some("blk has no net 'outputs' ('outputs' is a port group, not a net)")
    );
    // A name that is neither a net nor a port group on `module` (e.g., only a child's group)
    // gets the ordinary missing-net message without a spurious hint.
    assert_eq!(
        net_problem(&module, "blk", "child_only_group").as_deref(),
        Some("blk has no net 'child_only_group'")
    );
}

#[test]
fn a_statements_nets_are_each_refused_in_a_nets_words() {
    // A statement's nets that the block hasn't, each in `net_problem`'s
    // words, in the order given, joined; none where it has every one.
    let module = block();
    assert_eq!(nets_problem(&module, "blk", ["a", "vss"]), None);
    assert_eq!(nets_problem(&module, "blk", []), None);
    assert_eq!(
        nets_problem(&module, "blk", ["a", "zz"]).as_deref(),
        Some("blk has no net 'zz'")
    );
    assert_eq!(
        nets_problem(&module, "blk", ["zz", "a", "yy"]).as_deref(),
        Some("blk has no net 'zz'; blk has no net 'yy'")
    );
}

#[test]
fn finished_and_generated_checks_report_the_first_rule() {
    let tech = tech("sky130A");
    let module = block();
    // Frozen is tested before width layers/nets or matched membership.
    assert_eq!(
        routed_width_problem(
            &tech,
            &module,
            "blk",
            true,
            &[],
            &width(&["missing"], 1, &["nope"])
        )
        .as_deref(),
        Some("min_width(\"missing\", 1, layers=\"nope\"): blk is finished")
    );
    assert_eq!(
        block_same_metal_problem(
            &module,
            "blk",
            true,
            &same(&["missing", "M1"], Coverage::Equal),
            false
        )
        .as_deref(),
        Some("same_metal(\"missing\", \"M1\", coverage=\"equal\"): blk is finished")
    );
    let Stated::Spaced(apart) = spacing(&["a"], &["vss"], 2) else {
        unreachable!()
    };
    // Without frozen, this pair would contradict a's shield.
    assert_eq!(
        routed_spacing_problem("blk", true, &[shielded("a", "vss")], &apart).as_deref(),
        Some("spacing(\"a\", \"vss\", times=2): blk is finished")
    );
    // The layer is checked before the net: both are deliberately absent.
    assert_eq!(
        generated_problem(
            &tech,
            &module,
            "blk",
            &shape("nope", rect(0, 0, 1, 1), "missing")
        )
        .as_deref(),
        Some("sky130A has no layer 'nope'")
    );
}

#[test]
fn a_blocks_statements_state_its_single_and_two_cut_vias() {
    let stated = [
        single(&["vdd"], "w", &[]),
        single(&["vss"], "w", &["v1", "v2"]),
        single(&["a"], "x", &["v1"]),
        two(&["v3", "v4"], Axis::Y),
        two(&["v3"], Axis::X),
    ];
    assert_eq!(
        single_nets(&stated).into_iter().collect::<Vec<_>>(),
        ["vdd"]
    );
    let vias: Vec<(String, String)> = single_vias(&stated)
        .into_iter()
        .map(|(v, s)| (v, s.to_string()))
        .collect();
    assert_eq!(
        vias,
        [
            (
                "v1".to_string(),
                "single_cuts(\"a\", at=\"v1\", why='x')".to_string()
            ),
            (
                "v2".to_string(),
                "single_cuts(\"vss\", at=(\"v1\", \"v2\"), why='w')".to_string()
            ),
        ]
    );
    let twos: Vec<(String, &str, String)> = stated_two_cut_vias(&stated)
        .into_iter()
        .map(|(v, (a, s))| (v, a.word(), s.to_string()))
        .collect();
    assert_eq!(
        twos,
        [
            (
                "v3".to_string(),
                "x",
                "two_cuts(at=\"v3\", along='x')".to_string()
            ),
            (
                "v4".to_string(),
                "y",
                "two_cuts(at=(\"v3\", \"v4\"), along='y')".to_string()
            ),
        ]
    );
    let covers = |nets: &[&str], layers: &[&str], a, b, layer| {
        let Stated::Relaxation(r) = relaxed(Relaxed::AllowMinSpace, nets, layers, "w") else {
            unreachable!()
        };
        r.covers(a, b, layer)
    };
    assert_eq!(
        [
            covers(&["a"], &["m2"], "b", "a", "m2"),
            covers(&["a"], &["m2"], "b", "c", "m2"),
            covers(&[], &["m2"], "b", "c", "m3"),
            covers(&[], &[], "b", "c", "m3"),
        ],
        [true, false, false, true]
    );
}

#[test]
fn a_groups_gates_and_their_shares_under_metal() {
    let module = block();
    let mosfets = mosfets(&module);
    let c = |x: i64| rect(x, 0, x + 150, 1000);
    let shapes = [
        shape("diff", c(0), ""),
        shape("poly", rect(0, -200, 150, 1200), "g"),
        shape("diff", rect(-300, 0, 0, 1000), "s"),
        shape("diff", rect(150, 0, 450, 1000), "d"),
        shape("diff", c(4000), ""),
        shape("poly", rect(4000, -200, 4150, 1200), "g"),
        shape("diff", rect(3700, 0, 4000, 1000), "s"),
        shape("diff", rect(4150, 0, 4450, 1000), "s"),
    ];
    // M1's channel is M1's or M2's, which can't be told apart; M4's is
    // M4's; a member named twice is one.
    let found = gates(
        &shapes,
        &same(&["M4", "M1", "MX", "M4"], Coverage::Nothing),
        &[],
        &mosfets,
    );
    assert_eq!(
        found,
        [
            ("M4".to_string(), vec![c(4000)]),
            ("M1".to_string(), vec![]),
            ("MX".to_string(), vec![]),
        ]
    );
    // The fingers that the rows drew tell whose it is.
    let record = [(0, "M1"), (4000, "M4")].map(|(x, m)| (c(x), m.to_string()));
    assert_eq!(
        gates(
            &shapes,
            &same(&["M4", "M1"], Coverage::Nothing),
            &record,
            &mosfets
        ),
        [
            ("M4".to_string(), vec![c(4000)]),
            ("M1".to_string(), vec![c(0)]),
        ]
    );
    let covering = [
        shape("m1", rect(0, 0, 100, 500), "x"),
        shape("m1", rect(50, 250, 150, 1000), "y"),
        shape("li", rect(4000, 0, 4150, 1000), "z"),
    ];
    let channels = [
        ("M1".to_string(), vec![c(0)]),
        ("M4".to_string(), vec![c(4000)]),
    ];
    let share = |layer| {
        shares(&channels, &covering, layer)
            .into_iter()
            .map(|(_, v)| v)
            .collect::<Vec<_>>()
    };
    assert_eq!(share("m1"), [0.75, 0.0]);
    assert_eq!(share("li"), [0.0, 1.0]);
    assert_eq!(share("m2"), [0.0, 0.0]);
    assert_eq!(
        covered_area(&[c(0), c(4000)], &covering),
        BigInt::from(262_500)
    );
    assert_eq!(clipped(&rect(0, 0, 10, 10), &rect(10, 0, 20, 10)), None);
    assert_eq!(
        clipped(&rect(0, 0, 10, 10), &rect(5, 5, 20, 20)),
        Some(rect(5, 5, 10, 10))
    );
}

#[test]
fn the_conductors_whose_shares_are_further_apart_than_equal_metal() {
    // Each the problems that the old statements.py's `unequal_shares` gave on the
    // same channels and shapes, from a scratch run of it.
    let c = |x: i64| rect(x, 0, x + 150, 1000);
    let members = |found: &[(&str, Vec<Rect>)]| -> Vec<(String, Vec<Rect>)> {
        found
            .iter()
            .map(|(m, r)| (m.to_string(), r.clone()))
            .collect()
    };
    let two = |a: Rect, b: Rect| members(&[("A", vec![a]), ("B", vec![b])]);
    let (square, far) = (rect(0, 0, 100, 100), rect(1000, 0, 1100, 100));
    let (big, beside) = (
        rect(0, 0, 1_000_000, 1_000_000),
        rect(2_000_000, 0, 3_000_000, 1_000_000),
    );
    let strip = shape("m4", rect(0, 0, 1_000_000, 10_000), "");
    // Each case's members and their channels, the covering shapes, and the
    // problems.
    type Case<'a> = (Vec<(String, Vec<Rect>)>, Vec<Shape<'a>>, Vec<&'a str>);
    let cases: Vec<Case<'_>> = vec![
        (
            members(&[("M1", vec![c(0)]), ("M4", vec![c(4000)])]),
            vec![
                shape("m1", rect(0, 0, 100, 500), "x"),
                shape("m1", rect(50, 250, 150, 1000), "y"),
                shape("li", rect(4000, 0, 4150, 1000), "z"),
            ],
            vec![
                "li over 100 % of M4's, 0 % of M1's gate area, 100 % apart, past 1 %",
                "m1 over 75 % of M1's, 0 % of M4's gate area, 75 % apart, past 1 %",
            ],
        ),
        (
            // The most first, then by name.
            members(&[
                ("C", vec![rect(0, 0, 300, 100)]),
                ("B", vec![rect(1000, 0, 1300, 100)]),
                ("A", vec![rect(2000, 0, 2300, 100)]),
            ]),
            vec![
                shape("m2", rect(0, 0, 100, 100), ""),
                shape("m2", rect(1000, 0, 1200, 100), ""),
                shape("m2", rect(2000, 0, 2100, 100), ""),
            ],
            vec![
                "m2 over 66.7 % of B's, 33.3 % of A's, 33.3 % of C's gate area, 33.3 % apart, \
                 past 1 %",
            ],
        ),
        // At equal metal's 1 %, and past it.
        (
            two(square, far),
            vec![shape("m3", rect(0, 0, 1, 100), "")],
            vec![],
        ),
        (
            two(square, far),
            vec![
                shape("m3", rect(0, 0, 1, 100), ""),
                shape("m3", rect(1, 0, 2, 1), ""),
            ],
            vec!["m3 over 1.01 % of A's, 0 % of B's gate area, 1.01 % apart, past 1 %"],
        ),
        // 1e-12 past it, within the tolerance, and 2e-12, past it.
        (
            two(big, beside),
            vec![strip, shape("m4", rect(0, 10_000, 1, 10_001), "")],
            vec![],
        ),
        (
            two(big, beside),
            vec![strip, shape("m4", rect(0, 10_000, 2, 10_001), "")],
            vec!["m4 over 1 % of A's, 0 % of B's gate area, 1 % apart, past 1 %"],
        ),
        (
            // ".3g" of shares near 100 % and below 0.0001 %.
            members(&[
                ("A", vec![rect(0, 0, 100_000, 1)]),
                ("B", vec![rect(0, 10, 10_000_000, 11)]),
                ("C", vec![rect(0, 20, 8000, 21)]),
            ]),
            vec![
                shape("capm", rect(0, 0, 1, 1), ""),
                shape("capm", rect(0, 10, 1, 11), ""),
                shape("capm", rect(0, 20, 7999, 21), ""),
            ],
            vec![
                "capm over 100 % of C's, 0.001 % of A's, 1e-05 % of B's gate area, 100 % apart, \
                 past 1 %",
            ],
        ),
        (
            two(rect(0, 0, 100_000, 1), rect(0, 10, 100_000, 11)),
            vec![
                shape("m5", rect(0, 0, 12345, 1), ""),
                shape("m5", rect(0, 10, 99995, 11), ""),
            ],
            vec!["m5 over 100 % of B's, 12.3 % of A's gate area, 87.7 % apart, past 1 %"],
        ),
        (
            two(square, far),
            vec![
                shape("m1", rect(0, 0, 50, 100), ""),
                shape("m1", rect(1000, 0, 1050, 100), ""),
            ],
            vec![],
        ),
        (
            // Shapes that overlap over a gate count once.
            two(square, far),
            vec![
                shape("m1", rect(0, 0, 60, 100), ""),
                shape("m1", rect(40, 0, 100, 100), ""),
                shape("li", rect(1000, 0, 1100, 100), ""),
            ],
            vec![
                "li over 100 % of B's, 0 % of A's gate area, 100 % apart, past 1 %",
                "m1 over 100 % of A's, 0 % of B's gate area, 100 % apart, past 1 %",
            ],
        ),
    ];
    for (i, (found, covering, expected)) in cases.iter().enumerate() {
        assert_eq!(unequal_shares(found, covering), *expected, "case {i}");
    }
}

#[test]
fn shares_round_once_for_areas_past_64_and_128_bits() {
    // `shares` and `unequal_shares` of areas past 64 and 128 bits, each
    // share a quotient of ints rounded once, as Python's `/` of ints rounds
    // (`integer_quotients_round_once_to_nearest_even`): two gates of 2^63 nm2 each, one half
    // under m1; and a member of three channels of nearly 2^127 nm2 each,
    // 2^128 and more together, half and 12345 nm under m2.
    let members = |found: &[(&str, Vec<Rect>)]| -> Vec<(String, Vec<Rect>)> {
        found
            .iter()
            .map(|(m, r)| (m.to_string(), r.clone()))
            .collect()
    };
    let most = i64::MAX;
    let two = members(&[
        ("A", vec![rect(0, 0, 1 << 32, 1 << 31)]),
        (
            "B",
            vec![rect(0, (1 << 31) + 1000, 1 << 32, (1 << 32) + 1000)],
        ),
    ]);
    let half = vec![shape("m1", rect(0, 0, 1 << 31, 1 << 31), "x")];
    assert_eq!(
        shares(&two, &half, "m1"),
        [("A".to_string(), 0.5), ("B".to_string(), 0.0)]
    );
    // 100*(1/2-0)=50 > 1 percent; .3g removes the trailing zeros.
    assert_eq!(
        unequal_shares(&two, &half),
        ["m1 over 50 % of A's, 0 % of B's gate area, 50 % apart, past 1 %"]
    );
    let huge = rect(-most + 1, -most + 1, most - 1, 1);
    let three = members(&[
        ("A", vec![huge, huge, huge]),
        ("B", vec![rect(0, 1000, 10, 1010)]),
    ]);
    let covering = vec![shape("m2", rect(-most + 1, -most + 1, 12345, 1), "x")];
    let found = shares(&three, &covering, "m2");
    // Put H=2^63-2. Each of A's three gates has width 2H, height H+1;
    // covered width H+12345. The common factor 3(H+1) cancels, leaving
    // (H+12345)/(2H) = 1/2 + 12345/(2^64-4). At U=2^-53 this is
    // 2^52 + 12345*2^53/(2^64-4): the excess lies between 6 and 6.5
    // (12288 < 12345 < 13312, with the denominator's -4 too small to
    // cross either bound). Hence significand 2^52+6, exponent -1.
    // B starts at y=1000, above the covering's y1=1: intersection 0.
    assert_eq!(found[0].1.to_bits(), 0x3fe0000000000006);
    assert_eq!(found[1].1, 0.0);
    // The excess above 50 percent is < 1e-12: all .3g percentages still
    // round to 50, 0 and 50; the spread remains strictly above 1 percent.
    assert_eq!(
        unequal_shares(&three, &covering),
        ["m2 over 50 % of A's, 0 % of B's gate area, 50 % apart, past 1 %"]
    );
}

#[test]
fn integer_quotients_round_once_to_nearest_even() {
    // IEEE 754 binary64: at spacing U=2^(e-52), divide |n/d| by U exactly,
    // round its integer part q to nearest even, then encode sign, e+1023
    // and q-2^52 (a carry increments e). Each row works the remainder;
    // this catches rounding n or d before dividing, and truncation.
    let big = |text: &str| text.parse::<BigInt>().expect("an int");
    for (n, d, bits) in [
        // At U=2^-54, |n/d|/U = 0x15555555555555 + 1/3;
        // 2r < denominator: round down.
        ("1", "3", 0x3fd5555555555555_u64),
        // At U=2^46, |n/d|/U = 0x15555555555555 + 70368744177665/211106232532992;
        // 2r < denominator: round down.
        ("1267650600228229401496703205377", "3", 0x4615555555555555),
        // At U=2^44, |n/d|/U = 0x1cd98a8b00a10b + 30633/114688;
        // 2r < denominator: round down.
        ("1000000000000000000000000000000", "7", 0x45fcd98a8b00a10b),
        // At U=2^-54, |n/d|/U = 0x1fffffffffffff + 2296835809958952961/2305843009213693953;
        // 2r > denominator: round up.
        (
            "1152921504606846976",
            "2305843009213693953",
            0x3fe0000000000000,
        ),
        // At U=2^1, |n/d|/U = 0x10000000008000 + 77881/274877906942;
        // 2r < denominator: round down.
        (
            "-1237940039285380274899136569",
            "137438953471",
            0xc340000000008000,
        ),
        // At U=2^-50, |n/d|/U = 0x18000000000000 + 1/713623846352979940529142984724747568191373312;
        // 2r < denominator: round down.
        (
            "4820814132776970826625886277023487807566608981348378505904129",
            "803469022129495137770981046170581301261101496891396417650688",
            0x4018000000000000,
        ),
        // At U=2^-26, |n/d|/U = 0x1dcd64fb719999 + 66869039606268223/109739369109739369;
        // 2r > denominator: round up.
        (
            "123456789123456789123456789",
            "987654321987654321",
            0x419dcd64fb71999a,
        ),
        // At U=2^-132, |n/d|/U = 0x10000000000000 exactly.
        ("1", "1208925819614629174706176", 0x3af0000000000000),
        // At U=2^1, |n/d|/U = 0x10000000000000 + 1/2;
        // 2r = denominator: round down to even.
        ("9007199254740993", "1", 0x4340000000000000),
        // At U=2^1, |n/d|/U = 0x10000000000000 + 3/4;
        // 2r > denominator: round up.
        ("18014398509481987", "2", 0x4340000000000001),
        // Half a unit in the last place past an even one, and a remainder:
        // up, not to the even.
        // At U=2^2, |n/d|/U = 0x1ffffffffffffe + 2097151/4194300;
        // 2r > denominator: round up.
        ("37778895834160136454151", "1048575", 0x435fffffffffffff),
    ] {
        assert_eq!(quotient(&big(n), &big(d)).to_bits(), bits, "{n} / {d}");
    }
    // At a double's ends, each Python's: the least normal, 2^-1022; a
    // subnormal, down to the least, 2^-1074; half of it, a tie, to the even,
    // 0, and a hair past half, up; 1.5, 1.25 and 1.75 of it; negatives; 0
    // over a negative, -0.0; a quotient far below the least, -0.0; the most
    // that a double holds, below the tie of 2^1024 - 2^970 and from
    // 2^1024 - 2^971; and a large quotient of large ints.
    let power = |e: u32| BigInt::from(1) << e;
    for (n, d, bits) in [
        // Least normal: biased exponent 1, fraction 0 encodes 2^-1022.
        (BigInt::from(1), power(1022), 0x0010000000000000_u64),
        // Half the least normal is subnormal: fraction 2^51, exponent bits 0.
        (BigInt::from(1), power(1023), 0x0008000000000000),
        // One least subnormal U=2^-1074 has fraction 1.
        (BigInt::from(1), power(1074), 0x0000000000000001),
        // 3/2 U is a tie: fraction 1 is odd, so choose fraction 2.
        (BigInt::from(3), power(1075), 0x0000000000000002),
        // 1/2 U is a tie: fraction 0 is even, so choose zero.
        (BigInt::from(1), power(1075), 0x0000000000000000),
        // The denominator is just below 2^1075: quotient > U/2, so choose U.
        (BigInt::from(1), power(1075) - 1, 0x0000000000000001),
        // 1/4 U is closer to zero than to U.
        (BigInt::from(1), power(1076), 0x0000000000000000),
        // The quotient is (1/2+2^-53)U: sticky bits put it above the tie, so U.
        (
            power(52) + 1,
            power(1074) * power(52) * 2,
            0x0000000000000001,
        ),
        // 5/4 U is closer to U than to 2U.
        (BigInt::from(5), power(1076), 0x0000000000000001),
        // 7/4 U is closer to 2U than to U.
        (BigInt::from(7), power(1076), 0x0000000000000002),
        // Negative least normal sets bit 63, keeping exponent 1.
        (BigInt::from(-1), power(1022), 0x8010000000000000),
        // Negative denominator sets bit 63 on fraction 1.
        (BigInt::from(1), -power(1074), 0x8000000000000001),
        // -3/4 U rounds in magnitude to U, keeping the negative sign.
        (BigInt::from(-3), power(1076), 0x8000000000000001),
        // Zero over negative has sign bit 63, with magnitude bits zero.
        (BigInt::from(0), BigInt::from(-5), 0x8000000000000000),
        // 10^400 > 2^1075: magnitude below U/2, with negative zero's sign.
        (
            BigInt::from(-1),
            BigInt::from(10).pow(400),
            0x8000000000000000,
        ),
        // Largest finite = (2^53-1)*2^971: exponent 2046, fraction 2^52-1.
        (
            power(1024) - power(971),
            BigInt::from(1),
            0x7fefffffffffffff,
        ),
        // Just below its upper midpoint 2^1024-2^970: still largest finite.
        (
            power(1024) - power(970) - 1,
            BigInt::from(1),
            0x7fefffffffffffff,
        ),
        // 2^2000/(3*2^976)=2^1024/3. At U=2^970, scaled value
        // is 2^54/3 = 0x15555555555555 + 1/3, so round down, exponent 1022.
        (power(2000), power(976) * 3, 0x7fd5555555555555),
    ] {
        assert_eq!(quotient(&n, &d).to_bits(), bits, "{n} / {d}");
    }
}

#[test]
#[should_panic(
    expected = "gate coverage arithmetic is out of range: integer division result too large for a float"
)]
fn a_quotient_that_rounds_past_the_largest_double_panics() {
    // Python's `(2**1024 - 2**970) / 1`, the tie, rounds to 2^1024.
    let power = |e: u32| BigInt::from(1) << e;
    quotient(&(power(1024) - power(970)), &BigInt::from(1));
}

#[test]
#[should_panic(
    expected = "gate coverage arithmetic is out of range: integer division result too large for a float"
)]
fn a_quotient_past_the_largest_double_panics() {
    // Python's `10**400 / 3`, past 2^1025: refused before dividing.
    quotient(&BigInt::from(10).pow(400), &BigInt::from(3));
}

#[test]
#[should_panic(expected = "gate coverage needs at least one member")]
fn unequal_shares_need_at_least_one_member() {
    // There is no largest share to compare against without a member.
    unequal_shares(&[], &[]);
}

#[test]
#[should_panic(expected = "gate coverage needs a nonzero denominator")]
fn unequal_shares_need_nonzero_gate_area() {
    // A member without channels has total gate area zero, so its share
    // would divide by zero even when the covering is empty.
    unequal_shares(&[("A".to_string(), Vec::new())], &[]);
}

#[test]
fn a_wire_between_two_vias_is_a_column_however_short() {
    // The old techniques_test.py's: on sky130A an m3 wire between two vias' pads, as
    // short as m3's minimum area lets it be with them, is shorter than one
    // via3 pad sized to that area alone.
    let tech = tech("sky130A");
    let tallest = pad_height(&tech, "m3").expect("a pad");
    assert_eq!(tallest, 750);
    let tallest = 750;
    let (cut, width, margin) = (200, 300, 65);
    let top = tallest - tech.grid();
    let cuts = [
        shape("via2", rect(0, margin, cut, margin + cut), "a"),
        shape("via2", rect(0, top - margin - cut, cut, top - margin), "a"),
    ];
    let strip = shape("m3", rect(0, 0, width, top), "a");
    let columns = |shapes: &[Shape<'_>]| columns_of(&tech, shapes, "m3").expect("columns");
    assert_eq!(
        columns(&[strip, cuts[0], cuts[1]]),
        [("a".to_string(), vec![strip.rect])]
    );
    // One via's: a pad, not a column.
    assert_eq!(columns(&[strip, cuts[0]]), []);
    // Two cuts at one height, as of a stack, aren't one above the other.
    let low = cuts[0].rect;
    let stacked = shape("via3", rect(low.x0, low.y0, low.x1 + 20, low.y1 + 20), "a");
    assert_eq!(columns(&[strip, cuts[0], stacked]), []);
    // Another net's cuts don't make it one.
    let other = [
        shape("via2", cuts[0].rect, "b"),
        shape("via2", cuts[1].rect, "b"),
    ];
    assert_eq!(columns(&[strip, other[0], other[1]]), []);
    // A strip as wide as it is tall is no column.
    assert_eq!(columns(&[shape("m3", rect(0, 0, 2000, 2000), "a")]), []);
}

/// a's m3 column on sky130A, 0.3 um wide and 3 um tall, with vss's m3
/// `left` and `right` from it, and `extra`.
fn flanked<'a>(left: i64, right: i64, extra: &[Shape<'a>]) -> Vec<Shape<'a>> {
    let w = 300;
    let mut found = vec![
        shape("m3", rect(0, 0, w, 3000), "a"),
        shape("m3", rect(-left - w, -100, -left, 3100), "vss"),
        shape("m3", rect(w + right, -100, 2 * w + right, 3100), "vss"),
    ];
    found.extend_from_slice(extra);
    found
}

/// `flanked`'s shields landed on vss's tap rail, each through m2 and
/// via1 and via2.
fn on_rail<'a>(extra: &[Shape<'a>]) -> Vec<Shape<'a>> {
    let w = 300;
    let mut found = vec![
        shape("m3", rect(0, 0, w, 3000), "a"),
        shape("tap", rect(-3000, -2000, 3000, -1800), "vss"),
        shape("m1", rect(-3000, -2000, 3000, -1800), "vss"),
    ];
    for x in [-300 - w, w + 300] {
        found.extend([
            shape("m3", rect(x, -100, x + w, 3100), "vss"),
            shape("m2", rect(x, -2000, x + w, 3000), "vss"),
            shape("via1", rect(x + 10, -1990, x + 160, -1840), "vss"),
            shape("via2", rect(x + 10, 2800, x + 210, 3000), "vss"),
        ]);
    }
    found.extend_from_slice(extra);
    found
}

#[test]
fn shields_check_rails_and_conductors_beside_and_above_columns() {
    let tech = tech("sky130A");
    let statement = [Shielded {
        net: "a".into(),
        by: "vss".into(),
    }];
    let pin = |x1| Pin {
        net: "vss",
        layer: "m3",
        rect: rect(-1000, 3000, x1, 3100),
    };
    let column = "shield(\"a\", by=\"vss\"): a's m3 column at x = 0.15 um";
    let b_m3 = [shape("m3", rect(320, 500, 340, 900), "b")];
    let b_m4 = [shape("m4", rect(-50, 1000, 350, 2500), "b")];
    let between = [shape("m4", rect(350, 1000, 550, 2500), "b")];
    let under = [shape("m2", rect(-50, 1000, 350, 2500), "b")];
    let cases: Vec<(Vec<Shape<'_>>, Vec<Pin<'_>>, Vec<String>)> = vec![
        // The signal centre is (0+300)/2/1000=.15 um. Shield centres are
        // (-600-300)/2/1000=-.45 and (600+900)/2/1000=.75; their common
        // y span is [0,3000] nm. Neither has a rail/pin connection.
        (
            flanked(300, 300, &[]),
            vec![],
            ["left, at x = -0.45 um", "right, at x = 0.75 um"]
                .map(|at| format!("{column} has vss's m3 on its {at}, from y = 0 to 3 um, which joins neither vss's tap rail nor its pin through metal"))
                .to_vec(),
        ),
        // The pin spans x=[-1000,1000] and y=[3000,3100]: it touches both shields.
        (flanked(300, 300, &[]), vec![pin(1000)], vec![]),
        // Each shield joins m2, via2, via1 and m1 down to the vss tap rail.
        (on_rail(&[]), vec![], vec![]),
        // Right shield x=[1800,2100]: centre 1950 nm, gap 1800-300=1500 nm.
        // SKY130 met3.1 width 300 + 2*met3.2 space 300 = 900 nm fits a third wire.
        (
            flanked(300, 1500, &[]),
            vec![pin(2000)],
            vec![format!("{column} has vss's m3 on its right, at x = 1.95 um, from y = 0 to 3 um, 1.5 um from it, where another m3 wire fits between (from 0.9 um)")],
        ),
        // Wire b x=[320,340] is nearer than the shield at 600: centre 330 nm,
        // common y=[500,900] nm. Its net is b rather than vss.
        (
            flanked(300, 300, &b_m3),
            vec![pin(2000)],
            vec![format!("{column} has b's m3 nearest on its right, at x = 0.33 um, from y = 0.5 to 0.9 um, not vss's")],
        ),
        // No other m3 exists on either side; the signal spans y=[0,3000] nm.
        (
            vec![shape("m3", rect(0, 0, 300, 3000), "a")],
            vec![],
            ["left", "right"]
                .map(|side| format!("{column} has no m3 on its {side} from y = 0 to 3 um, where vss's should be"))
                .to_vec(),
        ),
        // The m4 rectangle overlaps the signal in x, over common y=[1000,2500] nm.
        (
            flanked(300, 300, &b_m4),
            vec![pin(2000)],
            vec![format!("{column} has b's m4 column over it from y = 1 to 2.5 um")],
        ),
        // The m4 rectangle starts at x=350, between the signal edge 300
        // and shield edge 600, over common y=[1000,2500] nm.
        (
            on_rail(&between),
            vec![],
            vec![format!("{column} has b's m4 column between it and vss's m3 on its right, from y = 1 to 2.5 um")],
        ),
        // The m2 rectangle overlaps the signal in x over y=[1000,2500];
        // m2 is below m3, so the diagnostic says under.
        (
            on_rail(&under),
            vec![],
            vec![format!("{column} has b's m2 column under it from y = 1 to 2.5 um")],
        ),
        // Only m2 is drawn; the shield rule recognizes columns on m3,m4,m5 alone.
        (
            vec![shape("m2", rect(0, 0, 3000, 200), "a")],
            vec![],
            vec!["shield(\"a\", by=\"vss\"): a has no column, a vertical strip of its metal on m3 or m4 or m5, to shield".to_string()],
        ),
    ];
    for (shapes, pins, expected) in cases {
        assert_eq!(
            unshielded_columns(&tech, &shapes, &pins, &statement).expect("checked"),
            expected
        );
    }
    assert_eq!(
        unshielded_columns(&tech, &[], &[], &[]).expect("none"),
        Vec::<String>::new()
    );
}

#[test]
fn shields_measure_centres_gaps_widths_and_heights_past_64_bits() {
    // A column's centre is floor((x0+x1)/2), and all displayed lengths
    // divide integer nm by 1000, then round to six significant digits.
    // Use spans and sums past 64 bits so narrowing before these operations
    // would change the classification or the reported position.
    let tech = tech("sky130A");
    let statement = [Shielded {
        net: "a".into(),
        by: "vss".into(),
    }];
    let most = i64::MAX;
    let right = shape("m3", rect(most - 1300, 0, most - 1000, 3000), "a");
    let far = "shield(\"a\", by=\"vss\"): a's m3 column at x = 9.22337e+15 um";
    let tall = "shield(\"a\", by=\"vss\"): a's m3 column at x = 0.15 um";
    let cases: Vec<(Vec<Shape<'_>>, Vec<Pin<'_>>, Vec<String>)> = vec![
        // With M=2^63-1, centre M-1150 nm /1000 rounds to 9.22337e15 um;
        // there is no other m3 on either side, throughout y=[0,3000] nm.
        (
            vec![right],
            vec![],
            ["left", "right"]
                .map(|side| format!("{far} has no m3 on its {side} from y = 0 to 3 um, where vss's should be"))
                .to_vec(),
        ),
        // Left shield centre -M+150 nm rounds to -9.22337e15 um. The gap
        // is (M-1300)-(-M+300)=2M-1600 nm -> 1.84467e16 um, above
        // 300+2*300=900 nm. The pin lands the shield, so distance is the failure.
        (
            vec![right, shape("m3", rect(-most, -100, -most + 300, 3100), "vss")],
            vec![Pin {
                net: "vss",
                layer: "m3",
                rect: rect(-most, 3000, -most + 1000, 3100),
            }],
            vec![
                format!("{far} has vss's m3 on its left, at x = -9.22337e+15 um, from y = 0 to 3 um, 1.84467e+16 um from it, where another m3 wire fits between (from 0.9 um)"),
                format!("{far} has no m3 on its right from y = 0 to 3 um, where vss's should be"),
            ],
        ),
        // Width = (2^62+1000)-(-2^62-1000)=2^63+2000 > height 5000;
        // it is horizontal, hence no column, even though narrowing the width wraps.
        (
            vec![shape("m3", rect(-(1 << 62) - 1000, 0, (1 << 62) + 1000, 5000), "a")],
            vec![],
            vec!["shield(\"a\", by=\"vss\"): a has no column, a vertical strip of its metal on m3 or m4 or m5, to shield".to_string()],
        ),
        // Height = 2^63+2000 > width 300: a vertical column centred at 150 nm.
        // The y edges +/-(2^62+1000)/1000 round to +/-4.61169e15 um.
        (
            vec![shape("m3", rect(0, -(1 << 62) - 1000, 300, (1 << 62) + 1000), "a")],
            vec![],
            ["left", "right"]
                .map(|side| format!("{tall} has no m3 on its {side} from y = -4.61169e+15 to 4.61169e+15 um, where vss's should be"))
                .to_vec(),
        ),
    ];
    for (shapes, pins, expected) in cases {
        assert_eq!(
            unshielded_columns(&tech, &shapes, &pins, &statement).expect("checked"),
            expected
        );
    }
}

#[test]
fn a_shield_uses_merged_stretches_and_the_nearest_neighbours() {
    let tech = tech("sky130A");
    let statement = [Shielded {
        net: "a".into(),
        by: "vss".into(),
    }];
    let check =
        |shapes: &[Shape<'_>]| unshielded_columns(&tech, shapes, &[], &statement).expect("checked");
    let column = "shield(\"a\", by=\"vss\"): a's m3 column at x = 0.15 um";
    // Two of b's shapes nearest in turn, one stretch above the other: one
    // problem, at the first.
    let merged = on_rail(&[
        shape("m3", rect(320, 500, 340, 900), "b"),
        shape("m3", rect(330, 900, 350, 1300), "b"),
    ]);
    assert_eq!(
        check(&merged),
        [format!(
            "{column} has b's m3 nearest on its right, at x = 0.33 um, from y = 0.5 to 1.3 um, not vss's"
        )]
    );
    // A column of two rectangles that touch, and a shield farther left
    // listed first: the nearer one counts.
    let mut joined = vec![
        shape("m3", rect(0, 0, 300, 1500), "a"),
        shape("m3", rect(0, 1500, 300, 3000), "a"),
    ];
    joined.extend(on_rail(&[]).into_iter().skip(1));
    assert_eq!(check(&joined), Vec::<String>::new());
    let mut farther = vec![shape("m3", rect(-2000, -100, -1700, 3100), "vss")];
    farther.extend(on_rail(&[]));
    assert_eq!(check(&farther), Vec::<String>::new());
    // A column on the top metal, which has no metal above, and the
    // shielded net's own column beside it on the one below.
    let top = [
        shape("m5", rect(0, 0, 1600, 20000), "a"),
        shape("m4", rect(-3000, 0, -2500, 20000), "vss"),
        shape("m4", rect(5000, 0, 5500, 20000), "a"),
    ];
    assert_eq!(
        check(&top),
        [
            "shield(\"a\", by=\"vss\"): a's m4 column at x = 5.25 um has vss's m4 on its left, at x = -2.75 um, from y = 0 to 20 um, which joins neither vss's tap rail nor its pin through metal",
            "shield(\"a\", by=\"vss\"): a's m4 column at x = 5.25 um has no m4 on its right from y = 0 to 20 um, where vss's should be",
            "shield(\"a\", by=\"vss\"): a's m5 column at x = 0.8 um has no m5 on its left from y = 0 to 20 um, where vss's should be",
            "shield(\"a\", by=\"vss\"): a's m5 column at x = 0.8 um has no m5 on its right from y = 0 to 20 um, where vss's should be",
        ]
    );
}

#[test]
fn two_nets_shielded_by_one_read_its_landing_once() {
    // a's shields land on vss's rail; t's column, far right, has vss's
    // nearest on its left, far, and none on its right.
    let tech = tech("sky130A");
    let statements = [
        Shielded {
            net: "a".into(),
            by: "vss".into(),
        },
        Shielded {
            net: "t".into(),
            by: "vss".into(),
        },
    ];
    let shapes = on_rail(&[shape("m3", rect(5000, 0, 5300, 3000), "t")]);
    let column = "shield(\"t\", by=\"vss\"): t's m3 column at x = 5.15 um";
    assert_eq!(
        unshielded_columns(&tech, &shapes, &[], &statements).expect("checked"),
        [
            format!(
                "{column} has vss's m3 on its left, at x = 0.75 um, from y = 0 to 3 um, 4.1 um \
                 from it, where another m3 wire fits between (from 0.9 um)"
            ),
            format!("{column} has no m3 on its right from y = 0 to 3 um, where vss's should be"),
        ]
    );
}

#[test]
fn a_column_between_named_with_a_space_is_refused() {
    // An m4 column of another net between a's column and its landed shield,
    // worded as for any net, but refused where its name holds a space,
    // where the Python split its words and raised a bare ValueError; the
    // Python's answers (techniques_test.py's `ShieldsTest`).
    let tech = tech("sky130A");
    let statement = [Shielded {
        net: "a".into(),
        by: "vss".into(),
    }];
    let column = "shield(\"a\", by=\"vss\"): a's m3 column at x = 0.15 um";
    let between = rect(350, 1000, 550, 2500);
    // A tab isn't the space that the words were split by.
    for (net, said) in [("bc", "bc"), ("", "no net"), ("b\tc", "b\tc")] {
        let shapes = on_rail(&[shape("m4", between, net)]);
        assert_eq!(
            unshielded_columns(&tech, &shapes, &[], &statement).expect("checked"),
            [format!(
                "{column} has {said}'s m4 column between it and vss's m3 on its right, from y \
                 = 1 to 2.5 um"
            )]
        );
    }
    for net in ["b c", " "] {
        let shapes = on_rail(&[shape("m4", between, net)]);
        assert_eq!(
            unshielded_columns(&tech, &shapes, &[], &statement),
            Err(Unshielded::Refused(format!(
                "{column} has {}'s 'm4' column between it and vss's m3 on its right, from y = \
                 1 to 2.5 um: a name with a space, which the shields' check doesn't take",
                quoted(net)
            )))
        );
    }
    // Of a name with a space on each side, the left's, which the check
    // reads first.
    let shapes = on_rail(&[
        shape("m4", rect(-250, 0, -50, 3000), "x y"),
        shape("m4", between, "b c"),
    ]);
    assert_eq!(
        unshielded_columns(&tech, &shapes, &[], &statement),
        Err(Unshielded::Refused(format!(
            "{column} has 'x y''s 'm4' column between it and vss's m3 on its left, from y = 0 to \
             3 um: a name with a space, which the shields' check doesn't take"
        )))
    );
}

#[test]
fn a_neighbouring_layers_space_is_refused_even_when_its_net_has_none() {
    let tech = tech("sky130A");
    let statement = Shielded {
        net: "a".into(),
        by: "vss".into(),
    };
    let shapes = flanked(300, 300, &[]);
    let column = "shield(\"a\", by=\"vss\"): a's m3 column at x = 0.15 um";
    // This check takes already identified neighbour columns and landed
    // shield indices: [0,300] is flanked at [-600,-300] and [600,900].
    // The neighbour [350,550] stands wholly in the right gap, only over
    // y=[1000,2500]. Its name has no space: only the layer triggers refusal.
    let check = |layer| {
        unshielded(
            &tech,
            &statement,
            "m3",
            &[shapes[0].rect],
            &[(layer, "bc", rect(350, 1000, 550, 2500))],
            &shapes,
            &BTreeSet::from([1, 2]),
        )
    };
    assert_eq!(
        check("m 4"),
        Err(Unshielded::Refused(format!(
            "{column} has 'bc''s 'm 4' column between it and vss's m3 on its right, \
         from y = 1 to 2.5 um: a name with a space, which the shields' check doesn't take"
        )))
    );
    // Only ASCII space is forbidden here; ordinary and tabbed layer
    // names use the normal diagnostic, with the same geometric span.
    for layer in ["m4", "m\t4"] {
        assert_eq!(
            check(layer).expect("no space"),
            [format!(
                "{column} has bc's {layer} column between it and vss's m3 on its right, from y = 1 to 2.5 um"
            )]
        );
    }
}

/// The placed blocks' groups that the rows of `block`'s rows of cells place:
/// XC's XC/M1+M2, which asks for no unrelated conductors and the same metal,
/// with a resistor member; and XD's XD/M1+M2, which asks for no unrelated
/// conductors alone.
fn placed_groups() -> Vec<PlacedGroup> {
    vec![
        PlacedGroup {
            group: "XC/M1+M2+R1".into(),
            members: v(&["XC/M1", "XC/M2", "XC/R1"]),
            mosfets: v(&["XC/M1", "XC/M2"]),
            no_unrelated_conductors: true,
            equal_metal_coverage: true,
        },
        PlacedGroup {
            group: "XD/M1+M2".into(),
            members: v(&["XD/M1", "XD/M2"]),
            mosfets: v(&["XD/M1", "XD/M2"]),
            no_unrelated_conductors: true,
            equal_metal_coverage: false,
        },
    ]
}

#[test]
fn a_statement_by_paths_names_one_placed_group_whole() {
    let module = block();
    let groups = placed_groups();
    let check = |frozen: bool, statement: Stated| {
        matched_statement_problem(&module, "blk", frozen, &statement, &groups, false)
            .unwrap_or_default()
    };
    let waiver = |members: &[&str]| {
        Stated::AllowUnrelatedConductors(AllowUnrelatedConductors {
            members: v(members),
            why: "the strap crosses".into(),
        })
    };
    let metal = |members: &[&str]| Stated::SameMetal(same(members, Coverage::Nothing));
    for (frozen, statement, expected) in [
        // A waiver names a group whole, its passive member too, in any order.
        (false, waiver(&["XC/R1", "XC/M2", "XC/M1"]), ""),
        (false, waiver(&["XD/M2", "XD/M1"]), ""),
        (
            false,
            waiver(&["XC/M1", "XC/M2"]),
            "allow_unrelated_conductors('XC/M1', 'XC/M2', why='the strap crosses'): its \
             devices aren't all the members of one matched group of a block that the rows of \
             cells place that asks for no unrelated conductors (those that do: XC/M1+M2+R1, \
             XD/M1+M2)",
        ),
        // The layout's own, by their names: a group of its module's that
        // asks for no unrelated conductors, of which `block` has none.
        (
            false,
            waiver(&["M2", "M1"]),
            "allow_unrelated_conductors('M2', 'M1', why='the strap crosses'): its devices \
             aren't all the members of one matched group of blk's that asks for no unrelated \
             conductors (those that do: none)",
        ),
        (
            false,
            waiver(&["XC/M1", "M2"]),
            "allow_unrelated_conductors('XC/M1', 'M2', why='the strap crosses'): names M2 \
             by their names and XC/M1 by their paths, where a matched group is one block's, the \
             layout's own devices by their names or one placed block's by their paths",
        ),
        // The same metal by paths: MOSFETs of a placed group, all of it, which
        // asks for the same metal, of an unfinished block.
        (
            false,
            metal(&["XC/M1", "XC/M2", "XC/R1"]),
            "same_metal(\"XC/M1\", \"XC/M2\", \"XC/R1\", coverage=\"none\"): XC/R1 is not a \
             MOSFET of a block that the rows of cells place",
        ),
        (
            false,
            metal(&["XC/M1", "XC/M2"]),
            "same_metal(\"XC/M1\", \"XC/M2\", coverage=\"none\"): XC/M1 and XC/M2 aren't a \
             matched group of a block that the rows of cells place, whose intent it serves \
             (those that ask for the same metal: XC/M1+M2+R1)",
        ),
        (
            false,
            metal(&["XD/M1", "XD/M2"]),
            "same_metal(\"XD/M1\", \"XD/M2\", coverage=\"none\"): the group XD/M1+M2 doesn't \
             ask for the same metal (EqualMetalCoverage, which the moderate and precise presets \
             include), the intent that it serves",
        ),
        (
            true,
            metal(&["XD/M1", "XD/M2"]),
            "same_metal(\"XD/M1\", \"XD/M2\", coverage=\"none\"): blk is finished",
        ),
        // By their names, the block's own check.
        (false, metal(&["M1", "M2"]), ""),
        (
            true,
            metal(&["M1", "M2"]),
            "same_metal(\"M1\", \"M2\", coverage=\"none\"): blk is finished",
        ),
        (
            false,
            metal(&["M1", "XD/M2"]),
            "same_metal(\"M1\", \"XD/M2\", coverage=\"none\"): names M1 by their names and \
             XD/M2 by their paths, where a matched group is one block's, the layout's own \
             devices by their names or one placed block's by their paths",
        ),
        // Of no other kind.
        (false, cleared(&["XC/M1"]), ""),
    ] {
        assert_eq!(check(frozen, statement.clone()), expected, "{statement}");
    }
    assert!(by_path("XC/M1") && by_path("X1/X3/M3") && !by_path("M1"));
}

#[test]
fn one_predicate_counts_what_the_matching_tests_rules_read_over_a_gate() {
    let own: BTreeSet<String> = ["a", "g"].map(String::from).into();
    // The same metal: every net's metal, the members' own included.
    for layer in COVERING {
        assert!(counts_over_gate(layer, "a", None) && counts_over_gate(layer, "", None));
    }
    for layer in UNDER_COVERING.iter().chain(&["contact", "nwell"]) {
        assert!(!counts_over_gate(layer, "x", None), "{layer}");
    }
    // No unrelated conductors: metal of another net, or of none, and
    // diffusion, taps and poly of another net, never of none.
    for (layer, net, counted) in [
        ("m1", "x", true),
        ("m1", "", true),
        ("m1", "a", false),
        ("li", "x", true),
        ("capm", "x", true),
        ("diff", "x", true),
        ("diff", "", false),
        ("diff", "g", false),
        ("tap", "vdd", true),
        ("poly", "x", true),
        ("poly", "g", false),
        ("contact", "x", false),
        ("nwell", "x", false),
    ] {
        assert_eq!(
            counts_over_gate(layer, net, Some(&own)),
            counted,
            "{layer} {net}"
        );
    }
}

/// Statements as Python holds them, of any values, each with the words of
/// statements.py's `stated_problem` and `__str__`, or of the TypeError
/// that they raise; but of what the Python passes and no record holds,
/// which the written check refuses after the Python's checks.
mod as_written {
    use super::*;

    fn s(text: &str) -> Value {
        Value::Str(text.into())
    }

    fn t(items: &[Value]) -> Value {
        Value::Tuple(items.to_vec())
    }

    fn l(items: &[Value]) -> Value {
        Value::List(items.to_vec())
    }

    /// A value of Python's as the tests give it, which isn't iterable:
    /// its repr, which is its text too, its truth, its type's name, which
    /// the TypeError of iterating it names, and, of an int past 64 bits,
    /// whether it is less than 0.
    #[derive(Debug)]
    struct Given {
        repr: String,
        truthy: bool,
        kind: &'static str,
        wide: Option<bool>,
    }

    impl Object for Given {
        fn repr(&self) -> Result<String, Failure> {
            Ok(self.repr.clone())
        }

        fn text(&self) -> Result<String, Failure> {
            Ok(self.repr.clone())
        }

        fn truthy(&self) -> Result<bool, Failure> {
            Ok(self.truthy)
        }

        fn items(&self) -> Result<Items<'_>, Failure> {
            Err(Failure::Type(format!(
                "'{}' object is not iterable",
                self.kind
            )))
        }

        fn length(&self) -> Result<usize, Failure> {
            Err(Failure::Type(format!(
                "object of type '{}' has no len()",
                self.kind
            )))
        }

        fn blank(&self, _: Blank) -> Result<bool, Failure> {
            Ok(true)
        }

        fn equals(&self, _: &Value, _: bool) -> Result<bool, Failure> {
            Ok(false)
        }

        fn distinct(&self) -> Result<usize, Failure> {
            self.length()
        }

        fn common(&self, _: &Value, _: &Value) -> Result<Vec<Value>, Failure> {
            Err(self.items().err().expect("a value that isn't iterable"))
        }

        fn twice(&self, _: bool) -> Result<Vec<Value>, Failure> {
            Err(self.items().err().expect("a value that isn't iterable"))
        }

        fn type_name(&self) -> Result<String, Failure> {
            Ok(self.kind.to_string())
        }

        fn is_word(&self, _: &str) -> Result<bool, Failure> {
            Ok(false)
        }

        fn str(&self) -> Option<&str> {
            None
        }

        fn is_tuple(&self) -> bool {
            false
        }

        fn wide(&self) -> Option<bool> {
            self.wide
        }

        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }

    fn other(repr: &str, truthy: bool, kind: &'static str) -> Value {
        Value::Object(std::rc::Rc::new(Given {
            repr: repr.into(),
            truthy,
            kind,
            wide: None,
        }))
    }

    fn float(x: f64) -> Value {
        other(&x.to_string(), x != 0.0, "float")
    }

    fn none() -> Value {
        other("None", false, "NoneType")
    }

    /// An int of int's own past 64 bits, by its digits.
    fn wide(digits: &str) -> Value {
        Value::Object(std::rc::Rc::new(Given {
            repr: digits.into(),
            truthy: true,
            kind: "int",
            wide: Some(digits.starts_with('-')),
        }))
    }

    fn shielded(net: Value, by: Value) -> Written {
        Written::Shielded { net, by }
    }

    fn cleared(rows: Value) -> Written {
        Written::Cleared { rows }
    }

    fn alike(gaps: Value, why: Value) -> Written {
        Written::Alike { gaps, why }
    }

    fn spaced(a: Value, b: Value, times: Value) -> Written {
        Written::Spaced { a, b, times }
    }

    fn widened(nets: Value, nm: Value, layers: Value) -> Written {
        Written::Widened { nets, nm, layers }
    }

    fn same(members: Value, coverage: Value) -> Written {
        Written::SameMetal { members, coverage }
    }

    fn single(nets: Value, why: Value, at: Value) -> Written {
        Written::SingleCuts { nets, why, at }
    }

    fn relaxed(kind: Relaxed, nets: Value, layers: Value, why: Value) -> Written {
        Written::Relaxation {
            kind,
            nets,
            layers,
            why,
            at: Value::Tuple(Vec::new()),
        }
    }

    fn declined(devices: Value, why: Value) -> Written {
        Written::NoMatchedEnclosures { devices, why }
    }

    fn allowed(members: Value, why: Value) -> Written {
        Written::AllowUnrelatedConductors { members, why }
    }

    fn order(first: Value, second: Value, relation: Value, layers: Value) -> Written {
        Written::Ordered {
            first,
            second,
            relation,
            layers,
        }
    }

    fn two(at: Value, along: Value) -> Written {
        Written::TwoCuts { at, along }
    }

    /// A check's answer as the tests write it: "ok", "err" and the
    /// refusal, or the TypeError that the Python raises.
    fn answer(found: Result<Option<String>, Failure>) -> String {
        match found {
            Ok(None) => "ok".to_string(),
            Ok(Some(wrong)) => format!("err {wrong}"),
            Err(failure) => failure.to_string(),
        }
    }

    /// The written check's answer, with the statement's text where it
    /// passes it.
    fn checked(statement: &Written) -> String {
        match answer(written_problem(statement)).as_str() {
            "ok" => format!("ok {}", statement.text().expect("a text")),
            found => found.to_string(),
        }
    }

    #[test]
    fn each_statement_kind_checks_and_formats_untyped_values() {
        let cases = [
            // Spacing requires type int and value >=2: float 2.5 fails the type rule.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), float(2.5)),
                "err spacing(\"clk\", \"out\", times=2.5): times=2.5: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // Spacing requires int itself: True is bool even though Python compares it to 1.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), Value::Bool(true)),
                "err spacing(\"clk\", \"out\", times=True): times=True: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // Spacing requires int itself: False is bool and also below the value bound.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), Value::Bool(false)),
                "err spacing(\"clk\", \"out\", times=False): times=False: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // Spacing requires int itself: None is neither an int nor a multiplier.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), none()),
                "err spacing(\"clk\", \"out\", times=None): times=None: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // The wide integer is negative, so it fails >=2 before narrowing to i64.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), wide("-9223372036854775809")),
                "err spacing(\"clk\", \"out\", times=-9223372036854775809): times=-9223372036854775809: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // 2^63-1 is an int >=2 and still fits i64; no arbitrary upper semantic bound.
            (
                spaced(t(&[s("clk")]), t(&[s("out")]), Value::Int(i64::MAX)),
                "ok spacing(\"clk\", \"out\", times=9223372036854775807)",
            ),
            // Strings iterate by character: {c,l,k} intersect {c,k} in sorted {c,k}.
            (
                spaced(s("clk"), s("ck"), Value::Int(2)),
                "err spacing((\"c\", \"l\", \"k\"), (\"c\", \"k\"), times=2): c and k are on both sides",
            ),
            // Strings iterate by character: {a,b} and {c} are disjoint; unwrap singleton c.
            (
                spaced(s("ab"), s("c"), Value::Int(2)),
                "ok spacing((\"a\", \"b\"), \"c\", times=2)",
            ),
            // 5 is truthy but not iterable: reading the side raises TypeError.
            (
                spaced(Value::Int(5), t(&[s("x")]), Value::Int(2)),
                "TypeError: 'int' object is not iterable",
            ),
            // Although 0 is false, statement formatting iterates its side and raises TypeError.
            (
                spaced(Value::Int(0), t(&[s("x")]), Value::Int(2)),
                "TypeError: 'int' object is not iterable",
            ),
            // An int in a side is not a str name: the mixed tuple fails the names rule.
            (
                spaced(t(&[s("a"), Value::Int(1)]), t(&[s("x")]), Value::Int(2)),
                "err spacing((\"a\", 1), \"x\", times=2): name a net, or nets, on each side",
            ),
            // Lists iterate like tuples: the sides intersect in the single name a.
            (
                spaced(l(&[s("a")]), l(&[s("b"), s("a")]), Value::Int(3)),
                "err spacing(\"a\", (\"b\", \"a\"), times=3): a is on both sides",
            ),
            // Width requires int itself: float 1.5 fails before layer checking.
            (
                widened(t(&[s("out")]), float(1.5), t(&[])),
                "err min_width(\"out\", 1.5): 1.5: a width is a whole number of nm, more than 0",
            ),
            // Width requires int itself: bool True must not be accepted as integer 1.
            (
                widened(t(&[s("out")]), Value::Bool(true), t(&[])),
                "err min_width(\"out\", True): True: a width is a whole number of nm, more than 0",
            ),
            // The negative wide integer fails >0 before narrowing to i64.
            (
                widened(t(&[s("out")]), wide("-9223372036854775809"), t(&[])),
                "err min_width(\"out\", -9223372036854775809): -9223372036854775809: a width is a whole number of nm, more than 0",
            ),
            // 2^63-1 is a positive int that still fits i64.
            (
                widened(t(&[s("out")]), Value::Int(i64::MAX), t(&[])),
                "ok min_width(\"out\", 9223372036854775807)",
            ),
            // Layer names must be strs: integer 3 fails, formatted without tuple parentheses.
            (
                widened(t(&[s("out")]), Value::Int(600), t(&[Value::Int(3)])),
                "err min_width(\"out\", 600, layers=3): layers=3: name a metal, or metals, from m2 up",
            ),
            // String layers iterate as m and 3, both nonblank; this check does not consult a PDK.
            (
                widened(t(&[s("out")]), Value::Int(600), s("m3")),
                "ok min_width(\"out\", 600, layers=(\"m\", \"3\"))",
            ),
            // String layers iterate as m and a space; the blank character fails the names rule.
            (
                widened(t(&[s("out")]), Value::Int(600), s("m ")),
                "err min_width(\"out\", 600, layers=(\"m\", \" \")): layers=(\"m\", \" \"): name a metal, or metals, from m2 up",
            ),
            // Truthy layer selector 5 is not iterable, so formatting raises TypeError.
            (
                widened(t(&[s("out")]), Value::Int(600), Value::Int(5)),
                "TypeError: 'int' object is not iterable",
            ),
            // None layers cannot be iterated by the semantic check, even though false.
            (
                widened(t(&[s("out")]), Value::Int(600), none()),
                "TypeError: 'NoneType' object is not iterable",
            ),
            // False nets 0 fail the names rule, then formatting its side raises TypeError.
            (
                widened(Value::Int(0), Value::Int(600), t(&[])),
                "TypeError: 'int' object is not iterable",
            ),
            // Coverage must belong to {none,equal}: some is outside that set.
            (
                same(t(&[s("M1"), s("M2")]), s("some")),
                "err same_metal(\"M1\", \"M2\", coverage=\"some\"): coverage='some': say \"none\", no metal over any member's gates, or \"equal\", the same share of each member's gates under each metal",
            ),
            // Coverage membership is by string equality: integer 1 names neither mode.
            (
                same(t(&[s("M1"), s("M2")]), Value::Int(1)),
                "err same_metal(\"M1\", \"M2\", coverage=1): coverage=1: say \"none\", no metal over any member's gates, or \"equal\", the same share of each member's gates under each metal",
            ),
            // Every member must be a str name: integer 2 fails before coverage.
            (
                same(t(&[s("M1"), Value::Int(2)]), s("none")),
                "err same_metal(\"M1\", 2, coverage=\"none\"): name each member, a device of the schematic's",
            ),
            // String M1 iterates as M and 1: two distinct nonblank names.
            (
                same(s("M1"), s("none")),
                "ok same_metal(\"M\", \"1\", coverage=\"none\")",
            ),
            // String MM has one distinct character, one member, named twice.
            (
                same(s("MM"), s("equal")),
                "err same_metal(\"M\", \"M\", coverage=\"equal\"): names M twice",
            ),
            // Member selector 5 is not iterable.
            (
                same(Value::Int(5), s("equal")),
                "TypeError: 'int' object is not iterable",
            ),
            // An empty member tuple has zero distinct members; the displayed list is empty.
            (
                same(t(&[]), s("equal")),
                "err same_metal(, coverage=\"equal\"): name the members of a matched group, at least one device",
            ),
            // Relation must belong to {left of,right of,below,above}: beside does not.
            (
                order(s("a"), s("b"), s("beside"), t(&[])),
                "err order('a', 'b', 'beside'): relate the two by 'left of', 'right of', 'below', 'above'",
            ),
            // First and second objects must be str names: integer 1 fails.
            (
                order(Value::Int(1), s("b"), s("below"), t(&[])),
                "err order(1, 'b', 'below'): name two objects of the routing",
            ),
            // Ordered layers require str names; repr preserves a singleton tuple's comma.
            (
                order(s("a"), s("b"), s("below"), t(&[Value::Int(3)])),
                "err order('a', 'b', 'below', layers=(3,)): layers=(3,): name each layer by its name",
            ),
            // Layers that aren't iterable raise as iterating them does, as
            // the Python's message of the statement did.
            // Ordered layers must be iterable: None raises instead of naming a layer.
            (
                order(s("a"), s("b"), s("below"), none()),
                "TypeError: 'NoneType' object is not iterable",
            ),
            // Order keeps the original layers value in its text: repr of string m2.
            (
                order(s("a"), s("b"), s("below"), s("m2")),
                "ok order('a', 'b', 'below', layers='m2')",
            ),
            // Order keeps the original layers value in its text: repr of a one-element list.
            (
                order(s("a"), s("b"), s("below"), l(&[s("m2")])),
                "ok order('a', 'b', 'below', layers=['m2'])",
            ),
            // Each gap must be a tuple of exactly two row names; the first has length one.
            (
                alike(t(&[t(&[s("a")]), t(&[s("c"), s("d")])]), s("w")),
                "err alike(('a',), ('c', 'd'), why='w'): ('a',): name a gap by the row above it and the row below it",
            ),
            // Each gap needs two str names: the integer lower row fails.
            (
                alike(
                    t(&[t(&[s("a"), Value::Int(1)]), t(&[s("c"), s("d")])]),
                    s("w"),
                ),
                "err alike(('a', 1), ('c', 'd'), why='w'): ('a', 1): name a gap by the row above it and the row below it",
            ),
            // Outer string ab iterates as a,b, neither a two-item tuple.
            (
                alike(s("ab"), s("w")),
                "err alike('a', 'b', why='w'): 'a': name a gap by the row above it and the row below it",
            ),
            // Alike checks len(gaps) first: int has no len, even before iteration.
            (
                alike(Value::Int(5), s("w")),
                "TypeError: object of type 'int' has no len()",
            ),
            // An outer list is allowed: each gap inside it is a two-name tuple.
            (
                alike(l(&[t(&[s("a"), s("b")]), t(&[s("c"), s("d")])]), s("w")),
                "ok alike(('a', 'b'), ('c', 'd'), why='w')",
            ),
            // Each gap itself must be a tuple; a list of two names is not a tuple.
            (
                alike(t(&[l(&[s("a"), s("b")]), t(&[s("c"), s("d")])]), s("w")),
                "err alike(['a', 'b'], ('c', 'd'), why='w'): ['a', 'b']: name a gap by the row above it and the row below it",
            ),
            // Why must be a nonblank str; None fails after both gap checks.
            (
                alike(t(&[t(&[s("a"), s("b")]), t(&[s("c"), s("d")])]), none()),
                "err alike(('a', 'b'), ('c', 'd'), why=None): say why the gaps are held equal (why=...)",
            ),
            // Clear iterates a string as distinct named rows a,b.
            (cleared(s("ab")), "ok keep_clear(\"a\", through=\"b\")"),
            // Clear iterates aa as a,a, so the duplicate rule finds a.
            (
                cleared(s("aa")),
                "err keep_clear(\"a\", through=\"a\"): names a twice",
            ),
            // Clear requires str rows; its display nevertheless quotes str(1).
            (
                cleared(t(&[Value::Int(1)])),
                "err keep_clear(\"1\"): 1 names no row",
            ),
            // Clear rejects false rows 0 before iterating; refusal therefore displays keep_clear().
            (
                cleared(Value::Int(0)),
                "err keep_clear(): name the rows to keep clear",
            ),
            // Truthy rows 3 must be iterated and raise TypeError.
            (
                cleared(Value::Int(3)),
                "TypeError: 'int' object is not iterable",
            ),
            // Shield requires a str name; display quotes str(1), not a validated net.
            (
                shielded(Value::Int(1), s("vss")),
                "err shield(\"1\", by=\"vss\"): name the net to shield",
            ),
            // Shield requires a str shielding name; display quotes str(None).
            (
                shielded(s("a"), none()),
                "err shield(\"a\", by=\"None\"): name the net that shields it",
            ),
            // Single-cut why must be a nonblank str; integer 5 fails.
            (
                single(t(&[s("vdd")]), Value::Int(5), t(&[])),
                "err single_cuts(\"vdd\", why=5): say why the nets keep single cuts (why=...), which the sign-off table names",
            ),
            // The exception text iterates truthy at=7 first, before checking why=5.
            (
                single(t(&[s("vdd")]), Value::Int(5), Value::Int(7)),
                "TypeError: 'int' object is not iterable",
            ),
            // At string vv iterates as v,v: duplicate via, with side tuple formatting.
            (
                single(t(&[s("vdd")]), s("w"), s("vv")),
                "err single_cuts(\"vdd\", at=(\"v\", \"v\"), why='w'): names v twice",
            ),
            // Even false at=0 must be iterated by validation; int is not iterable.
            (
                single(t(&[s("vdd")]), s("w"), Value::Int(0)),
                "TypeError: 'int' object is not iterable",
            ),
            // None nets must be iterated; NoneType is not iterable.
            (
                single(none(), s("w"), t(&[])),
                "TypeError: 'NoneType' object is not iterable",
            ),
            // Two-cut along must be the string x or y: z is outside the set.
            (
                two(t(&[s("v")]), s("z")),
                "err two_cuts(at=\"v\", along='z'): along=\"x\" or along=\"y\", the axis of the two cuts",
            ),
            // Integer 1 is neither of the axis strings x,y.
            (
                two(t(&[s("v")]), Value::Int(1)),
                "err two_cuts(at=\"v\", along=1): along=\"x\" or along=\"y\", the axis of the two cuts",
            ),
            // Two-cut at always iterates: false integer 0 still raises TypeError.
            (
                two(Value::Int(0), s("x")),
                "TypeError: 'int' object is not iterable",
            ),
            // Two-cut at string vv iterates as duplicate via names v,v.
            (
                two(s("vv"), s("x")),
                "err two_cuts(at=(\"v\", \"v\"), along='x'): names v twice",
            ),
            // A relaxation requires nonblank str why; integer 1 fails.
            (
                relaxed(Relaxed::NoWidening, t(&[]), t(&[]), Value::Int(1)),
                "err no_widening(why=1): say why the block keeps this minimum rule",
            ),
            // A relaxation requires str net names; integer 1 fails.
            (
                relaxed(Relaxed::AllowMinSpace, t(&[Value::Int(1)]), t(&[]), s("w")),
                "err allow_min_space(nets=1, why='w'): name valid nets",
            ),
            // Truthy layer selector 3 must be iterated, before a waiver can type.
            (
                relaxed(Relaxed::NoEndPads, t(&[]), Value::Int(3), s("w")),
                "TypeError: 'int' object is not iterable",
            ),
            // Least-end-caps text omits layers, but validation still checks supplied layer names.
            (
                relaxed(Relaxed::LeastEndCaps, s("g"), t(&[Value::Int(3)]), s("w")),
                "err least_end_caps(nets=\"g\", why='w'): name valid metal layers",
            ),
            // False selectors are omitted from text; why=0 still fails the reason rule.
            (
                relaxed(
                    Relaxed::NoNotchFill,
                    Value::Int(0),
                    Value::Int(0),
                    Value::Int(0),
                ),
                "err no_notch_fill(why=0): say why the block keeps this minimum rule",
            ),
            // No-matched-enclosures requires str device names; integer 1 fails.
            (
                declined(t(&[Value::Int(1)]), s("w")),
                "err no_matched_enclosures(1, why='w'): name valid devices",
            ),
            // An all-device exception is allowed, but still requires nonblank str why.
            (
                declined(t(&[]), none()),
                "err no_matched_enclosures(why=None): say why the devices keep their cuts' least enclosures (why=...), which the sign-off table names",
            ),
            // Truthy device selector 4 is not iterable.
            (
                declined(Value::Int(4), s("w")),
                "TypeError: 'int' object is not iterable",
            ),
            // String M1 iterates into distinct names M and 1; members use repr.
            (
                allowed(s("M1"), s("w")),
                "ok allow_unrelated_conductors('M', '1', why='w')",
            ),
            // The member selector 5 is not iterable.
            (
                allowed(Value::Int(5), s("w")),
                "TypeError: 'int' object is not iterable",
            ),
            // Waiver why must be a str, even when bool True is truthy.
            (
                allowed(t(&[s("M1"), s("M2")]), Value::Bool(true)),
                "err allow_unrelated_conductors('M1', 'M2', why=True): say why the layout allows other nets' conductors over the group's gates (why=...), which the sign-off table names",
            ),
        ];
        for (statement, expected) in cases {
            assert_eq!(checked(&statement), expected);
            // Only what the check passes types, and its refusal is the
            // check's.
            let refusals = |wrong: &str| [format!("err {wrong}"), wrong.to_string()];
            match typed(&statement) {
                Ok(_) => assert!(expected.starts_with("ok "), "{expected}"),
                Err(wrong) => assert!(refusals(&wrong).contains(&expected.to_string())),
            }
        }
    }

    #[test]
    fn untyped_fields_report_their_type_and_value_refusals() {
        let cases = [
            // String sides iterate as characters: sorted intersection {c,k}, plural are.
            (
                written_spacing_problem(&s("clk"), &s("ck"), &Value::Int(2)),
                "err c and k are on both sides",
            ),
            // A float multiplier is not int itself, even when greater than 2.
            (
                written_spacing_problem(&t(&[s("a")]), &t(&[s("b")]), &float(2.5)),
                "err times=2.5: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)",
            ),
            // Truthy second side 3 cannot be iterated, before multiplier checking.
            (
                written_spacing_problem(&t(&[s("a")]), &Value::Int(3), &Value::Int(2)),
                "TypeError: 'int' object is not iterable",
            ),
            // A float width is not int itself, even when positive.
            (
                written_width_problem(&t(&[s("out")]), &float(1.5), &t(&[])),
                "err 1.5: a width is a whole number of nm, more than 0",
            ),
            // The layer selector is iterable but contains an int rather than a str name.
            (
                written_width_problem(&t(&[s("out")]), &Value::Int(600), &t(&[Value::Int(3)])),
                "err layers=3: name a metal, or metals, from m2 up",
            ),
            // Coverage some is outside the accepted string set {none,equal}.
            (
                written_same_metal_problem(&t(&[s("M1"), s("M2")]), &s("some")),
                "err coverage='some': say \"none\", no metal over any member's gates, or \"equal\", the same share of each member's gates under each metal",
            ),
            // Member selector 1 is not iterable, before coverage checking.
            (
                written_same_metal_problem(&Value::Int(1), &s("none")),
                "TypeError: 'int' object is not iterable",
            ),
        ];
        for (found, expected) in cases {
            assert_eq!(answer(found), expected);
        }
    }

    #[test]
    fn an_int_past_64_bits_is_refused_after_semantic_checks() {
        let (most, past) = (Value::Int(i64::MAX), wide("9223372036854775808"));
        let spacing = |times: &Value| spaced(t(&[s("a")]), t(&[s("b")]), times.clone());
        let width = |nm: &Value| widened(t(&[s("a")]), nm.clone(), t(&[]));
        assert_eq!(
            typed(&spacing(&most)),
            Ok(Stated::Spaced(Spaced {
                a: v(&["a"]),
                b: v(&["b"]),
                times: i64::MAX,
            }))
        );
        assert_eq!(
            typed(&width(&most)),
            Ok(Stated::Widened(Widened {
                nets: v(&["a"]),
                nm: i64::MAX,
                layers: vec![],
            }))
        );
        assert_eq!(
            checked(&spacing(&past)),
            "err spacing(\"a\", \"b\", times=9223372036854775808): times=9223372036854775808 \
             passes the 64 bits that a statement's message holds"
        );
        assert_eq!(
            checked(&width(&past)),
            "err min_width(\"a\", 9223372036854775808): 9223372036854775808 passes the 64 bits \
             that a statement's message holds"
        );
        assert!(typed(&spacing(&past)).is_err() && typed(&width(&past)).is_err());
    }

    #[test]
    fn untyped_values_keep_repr_and_statement_formatting() {
        let cases = [
            // Python bool uses capitalized True, for repr and str alike.
            (Value::Bool(true), "True", "True"),
            // Python bool uses capitalized False, for repr and str alike.
            (Value::Bool(false), "False", "False"),
            // Integer repr and str use the same signed decimal.
            (Value::Int(-1), "-1", "-1"),
            // String repr chooses double quotes around its apostrophe; str returns raw text.
            (s("it's"), "'it\\'s'", "it's"),
            // An empty tuple is (), for repr and str alike.
            (t(&[]), "()", "()"),
            // A singleton tuple needs its trailing comma to distinguish grouping.
            (t(&[s("a")]), "('a',)", "('a',)"),
            // Tuples join each element's repr with comma-space, preserving types and order.
            (t(&[s("a"), Value::Int(1)]), "('a', 1)", "('a', 1)"),
            // An empty list uses square brackets.
            (l(&[]), "[]", "[]"),
            // List repr recursively uses tuple repr (including the singleton comma)
            // and capitalized bool repr; str of a list is also that repr.
            (
                l(&[t(&[s("a")]), Value::Bool(true)]),
                "[('a',), True]",
                "[('a',), True]",
            ),
            // NoneType spells None for repr and str.
            (none(), "None", "None"),
        ];
        for (value, repr, text) in cases {
            assert_eq!(
                (value.repr().ok(), value.text().ok()),
                (Some(repr.to_string()), Some(text.to_string()))
            );
        }
    }

    fn refused_by_rule(statement: Written, words: &str) {
        // `checked` returns the rule's words separately from the statement's
        // text. The text/formatting cases above hold the latter contract.
        let Err(refusal) = checked_record(&statement) else {
            panic!("expected refusal: {statement:?}");
        };
        assert!(refusal.of_text);
        assert_eq!(refusal.words, words, "{statement:?}");
    }

    fn checked_record(statement: &Written) -> Result<Option<Stated>, Refusal> {
        super::checked(statement).expect("these values perform no raising operation")
    }

    #[test]
    fn the_width_and_spacing_minima_include_their_boundary() {
        // A width is positive; a spacing multiplies the least by at least
        // two. Include both neighbours of each threshold: `<` in place of
        // `<=`, or requiring strictly more than the minimum, changes one.
        for nm in [-1, 0, 1, 2] {
            let statement = widened(t(&[s("a")]), Value::Int(nm), t(&[]));
            if nm <= 0 {
                refused_by_rule(
                    statement,
                    &format!("{nm}: a width is a whole number of nm, more than 0"),
                );
            } else {
                assert_eq!(
                    typed(&statement),
                    Ok(Stated::Widened(width(&["a"], nm, &[])))
                );
            }
        }
        for times in [0, 1, 2, 3] {
            let statement = spaced(t(&[s("a")]), t(&[s("b")]), Value::Int(times));
            if times < 2 {
                refused_by_rule(
                    statement,
                    &format!(
                        "times={times}: a whole number of times each layer's least spacing, \
                     at least 2 (once is the rule's own)"
                    ),
                );
            } else {
                assert_eq!(typed(&statement), Ok(spacing(&["a"], &["b"], times)));
            }
        }
    }

    #[test]
    fn each_name_position_rejects_blank_text() {
        // Change only one name at a time, with valid neighbours. Otherwise
        // a check of only the first side/row/member could still pass.
        for (statement, words) in [
            (
                spaced(t(&[s(" ")]), t(&[s("b")]), Value::Int(2)),
                "name a net, or nets, on each side",
            ),
            (
                spaced(t(&[s("a")]), t(&[s(" ")]), Value::Int(2)),
                "name a net, or nets, on each side",
            ),
            (
                widened(t(&[s("a"), s(" ")]), Value::Int(1), t(&[])),
                "name a net, or nets",
            ),
            (
                same(t(&[s("M1"), s(" ")]), s("none")),
                "name each member, a device of the schematic's",
            ),
            (
                single(t(&[s("n"), s(" ")]), s("w"), t(&[])),
                "name a net, or nets, that keep single cuts",
            ),
            (
                two(t(&[s("v"), s(" ")]), s("x")),
                "name each via whose cuts stand two (at=...) by its routing object's name",
            ),
            (
                order(s("a"), s(" "), s("below"), t(&[])),
                "name two objects of the routing",
            ),
        ] {
            refused_by_rule(statement, words);
        }
        for (pair, text) in [
            (t(&[s(" "), s("b")]), "(' ', 'b')"),
            (t(&[s("a"), s(" ")]), "('a', ' ')"),
        ] {
            // A gap has two *named* rows, not merely two elements.
            let words = format!("{text}: name a gap by the row above it and the row below it");
            refused_by_rule(alike(t(&[pair, t(&[s("c"), s("d")])]), s("w")), &words);
        }
        for kind in [
            Relaxed::NoWidening,
            Relaxed::NoEndPads,
            Relaxed::NoNotchFill,
            Relaxed::LeastEndCaps,
            Relaxed::LeastEnclosures,
            Relaxed::AllowMinSpace,
        ] {
            // Each of the six entry kinds must reach every shared scope
            // check, including the layers omitted from end caps' text.
            refused_by_rule(
                relaxed(kind, t(&[]), t(&[]), s(" ")),
                "say why the block keeps this minimum rule",
            );
            refused_by_rule(
                relaxed(kind, t(&[s(" ")]), t(&[]), s("w")),
                "name valid nets",
            );
            refused_by_rule(
                relaxed(kind, t(&[]), t(&[s(" ")]), s("w")),
                "name valid metal layers",
            );
        }
    }

    #[test]
    fn duplicate_diagnostics_sort_and_deduplicate_the_offenders() {
        let names = t(&[s("z"), s("a"), s("z"), s("a"), s("z")]);
        // z occurs three times and a twice, in reverse order. Reporting
        // input order, every occurrence, or just the first fails here.
        for statement in [
            cleared(names.clone()),
            same(names.clone(), s("none")),
            single(t(&[s("n")]), s("w"), names.clone()),
            two(names.clone(), s("y")),
            allowed(names.clone(), s("w")),
        ] {
            refused_by_rule(statement, "names a and z twice");
        }
        let za = t(&[s("z"), s("b")]);
        let ac = t(&[s("a"), s("c")]);
        // Alike sorts whole (upper, lower) pairs before describing them.
        refused_by_rule(
            alike(t(&[za.clone(), ac.clone(), za, ac]), s("w")),
            "names a to c and z to b twice",
        );
        // Intersect sets before sorting; repeated shared nets appear once,
        // and a plural intersection uses "are" rather than "is".
        refused_by_rule(
            spaced(names, t(&[s("z"), s("a"), s("z")]), Value::Int(2)),
            "a and z are on both sides",
        );
    }

    #[test]
    fn a_check_preserves_values_it_has_no_rule_against() {
        // Only the fields with an explicit twice rule forbid repetition.
        // Checking these records also catches silently normalizing them.
        let statements = [
            spacing(&["z", "a", "z"], &["b", "b"], 2),
            Stated::Widened(width(&["z", "a", "z"], 1, &["m3", "m2", "m3"])),
            super::single(&["n", "n"], " reason ", &[]),
            super::relaxed(Relaxed::NoWidening, &["n", "n"], &["m2", "m2"], " reason "),
            Stated::NoMatchedEnclosures(NoMatchedEnclosures {
                devices: v(&["M", "M"]),
                why: " reason ".into(),
            }),
            super::order("a", "b", Relation::Below, &["", " ", "m2", "m2"]),
            super::alike(&[("a", "a"), ("c", "d")], " reason "),
        ];
        for statement in statements {
            assert_eq!(typed(&written(&statement)), Ok(statement));
        }
        // Empty scopes mean all nets/layers/devices; they aren't empty
        // required member lists. Each relaxation kind must retain them.
        for kind in [
            Relaxed::NoWidening,
            Relaxed::NoEndPads,
            Relaxed::NoNotchFill,
            Relaxed::LeastEndCaps,
            Relaxed::LeastEnclosures,
            Relaxed::AllowMinSpace,
        ] {
            let statement = super::relaxed(kind, &[], &[], "w");
            assert_eq!(typed(&written(&statement)), Ok(statement));
        }
    }

    #[test]
    fn the_first_broken_rule_wins_over_later_broken_rules() {
        // Each input breaks two successive rules. Returning the second
        // diagnostic, or evaluating it eagerly, must change the answer.
        for (statement, words) in [
            (
                spaced(t(&[s("a")]), t(&[s("a"), s(" ")]), Value::Int(2)),
                "name a net, or nets, on each side",
            ),
            (
                spaced(t(&[s("a")]), t(&[s("a")]), wide("9223372036854775808")),
                "a is on both sides",
            ),
            (
                widened(t(&[s("a")]), wide("9223372036854775808"), t(&[s(" ")])),
                "layers=\" \": name a metal, or metals, from m2 up",
            ),
            (
                same(t(&[s("")]), s("bad")),
                "name each member, a device of the schematic's",
            ),
            (
                single(t(&[s("n")]), s("w"), t(&[s("v"), s("v"), s("")])),
                "name each via that keeps one cut (at=...) by its routing object's name",
            ),
            (
                two(t(&[s("")]), s("bad")),
                "name each via whose cuts stand two (at=...) by its routing object's name",
            ),
            (
                order(s(" "), s(" "), s("below"), t(&[])),
                "name two objects of the routing",
            ),
            (
                relaxed(Relaxed::AllowMinSpace, t(&[s("")]), t(&[]), s("")),
                "say why the block keeps this minimum rule",
            ),
            (
                relaxed(Relaxed::LeastEndCaps, t(&[s("")]), t(&[s("")]), s("w")),
                "name valid nets",
            ),
            (
                alike(t(&[t(&[s("")])]), s("")),
                "name two gaps or more, each by its two rows",
            ),
            (
                alike(t(&[t(&[s("")]), t(&[s("")])]), s("")),
                "('',): name a gap by the row above it and the row below it",
            ),
            (
                spaced(t(&[]), t(&[s("b")]), Value::Int(1)),
                "name a net, or nets, on each side",
            ),
            (
                spaced(t(&[s("a")]), t(&[s("a")]), Value::Int(1)),
                "a is on both sides",
            ),
            (
                widened(t(&[]), Value::Int(0), t(&[])),
                "name a net, or nets",
            ),
            (
                widened(t(&[s("a")]), Value::Int(0), t(&[s(" ")])),
                "0: a width is a whole number of nm, more than 0",
            ),
            (same(t(&[s("a"), s("a")]), s("bad")), "names a twice"),
            (
                same(t(&[s("a"), s("b"), s("a")]), s("bad")),
                "names a twice",
            ),
            (
                single(t(&[]), s(""), t(&[])),
                "name a net, or nets, that keep single cuts",
            ),
            (
                single(t(&[s("n")]), s(""), t(&[s(" ")])),
                "say why the nets keep single cuts (why=...), which the sign-off table names",
            ),
            (
                two(t(&[s("v"), s("v")]), s("bad")),
                "along=\"x\" or along=\"y\", the axis of the two cuts",
            ),
            (
                order(s(""), s(""), s("bad"), t(&[])),
                "relate the two by 'left of', 'right of', 'below', 'above'",
            ),
            (
                order(s("a"), s("a"), s("below"), t(&[Value::Int(3)])),
                "names a twice",
            ),
            (
                allowed(t(&[s("")]), s("")),
                "say why the layout allows other nets' conductors over the group's gates (why=...), which the sign-off table names",
            ),
            (allowed(t(&[s("")]), s("w")), "name valid devices"),
            (
                declined(t(&[s("")]), s("")),
                "say why the devices keep their cuts' least enclosures (why=...), which the sign-off table names",
            ),
            (
                alike(t(&[t(&[s("a"), s("b")]), t(&[s("a"), s("b")])]), s("")),
                "names a to b twice",
            ),
            (shielded(s(""), s("")), "name the net to shield"),
            (cleared(t(&[s("a"), s("a"), s("")])), "'' names no row"),
        ] {
            refused_by_rule(statement, words);
        }
    }

    #[test]
    fn a_widths_nm_of_another_type_is_refused_by_its_repr() {
        // The old statements_test.py's
        // `BindingRulesTest.test_exact_ints_are_required_and_message_limits_follow_the_rule_checks`,
        // its widths of values that a record doesn't hold: False, which is a
        // bool, 2.5 and None, refused by the width's own rule, by their
        // reprs, as `stated_problem` refuses them.
        for (nm, repr) in [
            (Value::Bool(false), "False"),
            (float(2.5), "2.5"),
            (none(), "None"),
        ] {
            assert_eq!(
                answer(written_width_problem(&t(&[s("a")]), &nm, &t(&[]))),
                format!("err {repr}: a width is a whole number of nm, more than 0"),
                "{repr}"
            );
        }
    }

    #[test]
    fn the_old_constructors_statements_are_checked_and_written() {
        // The old stated_techniques_test.py's, stated_orders_test.py's and
        // statements_test.py's `ConstructorsTest`'s cases of the constructors
        // that statements.py held, each as the constructor wrote its
        // statement, its sides, members and layers sorted: its text where its
        // check passes it, and its refusal in the words that the
        // constructor's LayoutError gave.
        let why = s("the column of x stands where its contact does");
        let subject = s("the test's subject");
        let spacing_words = |times: &str| {
            format!(
                "err spacing(\"clk\", \"out\", times={times}): times={times}: a whole number of \
                 times each layer's least spacing, at least 2 (once is the rule's own)"
            )
        };
        let kept = |name: &str, nets: &str| {
            format!(
                "err {name}(nets=\"{nets}\", why=''): say why the block keeps this minimum rule"
            )
        };
        let cases: Vec<(Written, String)> = vec![
            // stated_techniques_test.py's `ConstructorsTest`.
            (shielded(s("clk"), s("vss")), "ok shield(\"clk\", by=\"vss\")".into()),
            (cleared(t(&[s("pair")])), "ok keep_clear(\"pair\")".into()),
            (cleared(t(&[s("latch"), s("pair")])), "ok keep_clear(\"latch\", through=\"pair\")".into()),
            (
                shielded(s(""), s("vss")),
                "err shield(\"\", by=\"vss\"): name the net to shield".into(),
            ),
            (
                shielded(s("clk"), s(" ")),
                "err shield(\"clk\", by=\" \"): name the net that shields it".into(),
            ),
            (
                cleared(t(&[s("pair"), s("")])),
                "err keep_clear(\"pair\", through=\"\"): '' names no row".into(),
            ),
            (
                cleared(t(&[s("pair"), s("pair")])),
                "err keep_clear(\"pair\", through=\"pair\"): names pair twice".into(),
            ),
            (
                spaced(t(&[s("clk")]), t(&[s("outn"), s("outp")]), Value::Int(2)),
                "ok spacing(\"clk\", (\"outn\", \"outp\"), times=2)".into(),
            ),
            (
                spaced(t(&[]), t(&[s("clk")]), Value::Int(2)),
                "err spacing((), \"clk\", times=2): name a net, or nets, on each side".into(),
            ),
            (
                spaced(t(&[s("")]), t(&[s("out")]), Value::Int(2)),
                "err spacing(\"\", \"out\", times=2): name a net, or nets, on each side".into(),
            ),
            (
                spaced(t(&[s("clk")]), t(&[s("clk"), s("out")]), Value::Int(2)),
                "err spacing(\"clk\", (\"clk\", \"out\"), times=2): clk is on both sides".into(),
            ),
            (spaced(t(&[s("clk")]), t(&[s("out")]), Value::Int(1)), spacing_words("1")),
            (spaced(t(&[s("clk")]), t(&[s("out")]), Value::Int(0)), spacing_words("0")),
            (
                relaxed(Relaxed::NoEndPads, t(&[s("clk")]), t(&[]), s("")),
                kept("no_end_pads", "clk"),
            ),
            (
                same(t(&[s("M1"), s("M2")]), s("none")),
                "ok same_metal(\"M1\", \"M2\", coverage=\"none\")".into(),
            ),
            (
                same(t(&[]), s("none")),
                "err same_metal(, coverage=\"none\"): name the members of a matched group, at \
                 least one device"
                    .into(),
            ),
            (
                same(t(&[s("M1"), s("M1")]), s("none")),
                "err same_metal(\"M1\", \"M1\", coverage=\"none\"): names M1 twice".into(),
            ),
            (
                same(t(&[s("M1"), s("M2"), s("M1")]), s("none")),
                "err same_metal(\"M1\", \"M2\", \"M1\", coverage=\"none\"): names M1 twice".into(),
            ),
            (
                same(t(&[s("M1"), s("")]), s("none")),
                "err same_metal(\"M1\", \"\", coverage=\"none\"): name each member, a device of \
                 the schematic's"
                    .into(),
            ),
            (
                allowed(t(&[s("M1"), s("M2")]), why.clone()),
                "ok allow_unrelated_conductors('M1', 'M2', why='the column of x stands where its contact does')".into(),
            ),
            (
                allowed(t(&[s("M1")]), why.clone()),
                "err allow_unrelated_conductors('M1', why='the column of x stands where its contact does'): name the matched group by all \
                 its members"
                    .into(),
            ),
            (
                allowed(t(&[s("M1"), s("M1"), s("M2")]), why.clone()),
                "err allow_unrelated_conductors('M1', 'M1', 'M2', why='the column of x stands where its contact does'): names M1 twice"
                    .into(),
            ),
            (
                allowed(t(&[s(""), s("M1")]), why.clone()),
                "err allow_unrelated_conductors('', 'M1', why='the column of x stands where its contact does'): name valid devices".into(),
            ),
            // Its `AlikeTest`.
            (
                alike(t(&[t(&[s("top"), s("pair")])]), subject.clone()),
                "err alike(('top', 'pair'), why='the test\\'s subject'): name two gaps or more, \
                 each by its two rows"
                    .into(),
            ),
            (
                alike(
                    t(&[t(&[s("top"), s("pair")]), t(&[s("top"), s("pair")])]),
                    subject.clone(),
                ),
                "err alike(('top', 'pair'), ('top', 'pair'), why='the test\\'s subject'): names \
                 top to pair twice"
                    .into(),
            ),
            (
                alike(t(&[t(&[s("top"), s("pair")]), t(&[s("pair"), s("other")])]), s(" ")),
                "err alike(('top', 'pair'), ('pair', 'other'), why=' '): say why the gaps are \
                 held equal (why=...)"
                    .into(),
            ),
            // Its `WidthsTest`.
            (
                widened(t(&[s("out"), s("vss")]), Value::Int(2400), t(&[s("m2"), s("m3")])),
                "ok min_width((\"out\", \"vss\"), 2400, layers=(\"m2\", \"m3\"))".into(),
            ),
            (
                widened(t(&[s("out")]), Value::Int(2400), t(&[s("m3")])),
                "ok min_width(\"out\", 2400, layers=\"m3\")".into(),
            ),
            (
                widened(t(&[s("out")]), Value::Int(2400), t(&[])),
                "ok min_width(\"out\", 2400)".into(),
            ),
            (
                widened(t(&[]), Value::Int(600), t(&[])),
                "err min_width((), 600): name a net, or nets".into(),
            ),
            (
                widened(t(&[s("out")]), Value::Int(2400), t(&[s("m3"), s("")])),
                "err min_width(\"out\", 2400, layers=(\"m3\", \"\")): layers=(\"m3\", \"\"): name a metal, \
                 or metals, from m2 up"
                    .into(),
            ),
            (
                widened(t(&[s("out")]), Value::Int(600), t(&[s("")])),
                "err min_width(\"out\", 600, layers=\"\"): layers=\"\": name a metal, or metals, from m2 \
                 up"
                    .into(),
            ),
            (
                widened(t(&[s("out")]), Value::Int(0), t(&[])),
                "err min_width(\"out\", 0): 0: a width is a whole number of nm, more than 0".into(),
            ),
            // stated_orders_test.py's.
            (
                order(s("vq"), s("vp"), s("beside"), t(&[])),
                "err order('vq', 'vp', 'beside'): relate the two by 'left of', 'right of', \
                 'below', 'above'"
                    .into(),
            ),
            (
                order(s("vq"), s("vq"), s("below"), t(&[])),
                "err order('vq', 'vq', 'below'): names vq twice".into(),
            ),
            (
                order(s(""), s("vp"), s("below"), t(&[])),
                "err order('', 'vp', 'below'): name two objects of the routing".into(),
            ),
            // statements_test.py's `ConstructorsTest.test_invalid_constructors_raise_layout_error`.
            (
                shielded(s("a"), s("a")),
                "err shield(\"a\", by=\"a\"): a net can't shield itself; choose a supply or ground"
                    .into(),
            ),
            (
                alike(t(&[t(&[s("a"), s("b")])]), s("one")),
                "err alike(('a', 'b'), why='one'): name two gaps or more, each by its two rows"
                    .into(),
            ),
            (
                spaced(t(&[s("a")]), t(&[s("a")]), Value::Int(2)),
                "err spacing(\"a\", \"a\", times=2): a is on both sides".into(),
            ),
            (
                same(t(&[s("M1")]), s("bad")),
                "err same_metal(\"M1\", coverage=\"bad\"): coverage='bad': say \"none\", no metal \
                 over any member's gates, or \"equal\", the same share of each member's gates \
                 under each metal"
                    .into(),
            ),
            (
                order(s("a"), s("a"), s("left of"), t(&[])),
                "err order('a', 'a', 'left of'): names a twice".into(),
            ),
            (
                allowed(t(&[s("M1")]), s("one")),
                "err allow_unrelated_conductors('M1', why='one'): name the matched group by all \
                 its members"
                    .into(),
            ),
            (
                relaxed(Relaxed::NoWidening, t(&[s("a")]), t(&[]), s("")),
                kept("no_widening", "a"),
            ),
            (
                relaxed(Relaxed::NoEndPads, t(&[s("a")]), t(&[]), s("")),
                kept("no_end_pads", "a"),
            ),
            (
                relaxed(Relaxed::NoNotchFill, t(&[s("a")]), t(&[]), s("")),
                kept("no_notch_fill", "a"),
            ),
            (
                relaxed(Relaxed::LeastEndCaps, t(&[s("g")]), t(&[]), s("")),
                kept("least_end_caps", "g"),
            ),
            (
                relaxed(Relaxed::LeastEnclosures, t(&[s("a")]), t(&[]), s("")),
                kept("least_enclosures", "a"),
            ),
            (
                relaxed(Relaxed::AllowMinSpace, t(&[s("a")]), t(&[]), s("")),
                kept("allow_min_space", "a"),
            ),
            // `ParametersStatementsTest`'s refusal of a declining that gives no reason.
            (
                declined(t(&[s("M1")]), s(" ")),
                "err no_matched_enclosures(\"M1\", why=' '): say why the devices keep their cuts' \
                 least enclosures (why=...), which the sign-off table names"
                    .into(),
            ),
        ];
        for (statement, expected) in &cases {
            assert_eq!(&checked(statement), expected);
        }
    }
}

#[test]
fn an_exact_group_that_asks_for_no_same_metal_masks_no_cuts_part_of_a_larger_one() {
    // M1+M2+M4 asks for the same metal, M1+M2 is a group of its own that
    // doesn't: a cut that draws M1 and M2 states its part of M1+M2+M4 at
    // "none"; a leaf's, and a cut's at "equal", stay exact, and are refused
    // for M1+M2, whatever the groups' order.
    let group = |members: &[&str], equal: bool| Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: v(members),
            geometry: if equal {
                vec![EnumValue::from(match_group::Geometry::EQUAL_METAL_COVERAGE)]
            } else {
                vec![EnumValue::from(match_group::Geometry::UNIT_DEVICES)]
            },
            ..Default::default()
        }))),
        ..Default::default()
    };
    for intents in [
        vec![
            group(&["M1", "M2"], false),
            group(&["M1", "M2", "M4"], true),
        ],
        vec![
            group(&["M1", "M2", "M4"], true),
            group(&["M1", "M2"], false),
        ],
    ] {
        let mut module = block();
        let Some(module::Body::Netlist(netlist)) = &mut module.body else {
            unreachable!()
        };
        netlist.intents = intents;
        let check = |cut, coverage| {
            block_same_metal_problem(&module, "blk", false, &same(&["M1", "M2"], coverage), cut)
                .unwrap_or_default()
        };
        assert_eq!(check(true, Coverage::Nothing), "");
        let not_asking = "the group M1+M2 doesn't ask for the same metal";
        assert!(check(false, Coverage::Nothing).contains(not_asking));
        assert!(check(true, Coverage::Equal).contains(not_asking));
    }
}

// --- statements_test.py's cases of the checks, ported ----------------------
//
// The old statements_test.py's cases of the checks that only it called
// through `_core`, on values that a record holds; their Python-only parts
// (sets, subclasses, iterators, ints past 64 bits, the very objects given
// back) were the binding's.

#[test]
fn a_widths_layers_are_checked_in_their_order() {
    // `BindingRulesTest.test_width_layer_checks_report_the_first_invalid_layer`:
    // m2 passes, via1 and nope fail different rules; checking the layers in
    // reverse would report the unknown metal instead of the cut.
    let tech = tech("sky130A");
    let statement = width(&["a"], 400, &["m2", "via1", "nope"]);
    assert_eq!(
        layers_problem(&tech, &statement),
        Some(format!(
            "{statement}: via1 is a cut, not a metal; a width sizes m2, m3, m4, m5"
        ))
    );
}

#[test]
fn a_pdk_of_no_metals_is_refused_where_the_python_read_its_first() {
    // `CrossChecksTest.test_a_pdk_of_no_metals_raises_where_python_read_its_first`:
    // a width that names a layer reads the first metal, which a PDK of no
    // metals lacks, Python's IndexError; one that names none sizes nothing.
    let mut descriptor = Pdk::decode_from_slice(&runfile("SKY130A")).expect("decodes");
    descriptor.layout.get_or_insert_default().metals.clear();
    let tech = Tech::new(descriptor).expect("rules");
    assert_eq!(
        checked_layers_problem(&tech, &width(&["a"], 600, &["m2"])),
        Err(NoMetals)
    );
    assert_eq!(NoMetals::WORDS, "tuple index out of range");
    assert_eq!(
        sized_layers(&tech, &width(&["a"], 600, &[])),
        Vec::<String>::new()
    );
}

#[test]
fn a_blocks_widths_compare_their_widths_and_layers() {
    // `BindingRulesTest.test_cross_checks_ignore_other_kinds_and_records_refused_by_their_own_rule`
    // and `test_cross_widths_use_python_layer_equality_and_typed_diagnostics`,
    // their values that a record holds: a conflicting width, 800 nm, its
    // number in um; and two widths of one net, nm and layers, which agree.
    let tech = tech("sky130A");
    let module = of_nets(&["a"]);
    let a = width(&["a"], 600, &[]);
    let stated = [
        Stated::Widened(a.clone()),
        Stated::Widened(width(&["a"], 800, &[])),
    ];
    assert_eq!(
        block_width_problem(&tech, &a, &stated, &module, "b").as_deref(),
        Some(
            "min_width(\"a\", 600): a is already 0.8 um wide (min_width(\"a\", 800)): a net's wires \
             are one width"
        )
    );
    let on_m2 = width(&["a"], 600, &["m2"]);
    let stated = [
        Stated::Widened(on_m2.clone()),
        Stated::Widened(on_m2.clone()),
    ];
    assert_eq!(
        block_width_problem(&tech, &on_m2, &stated, &module, "block"),
        None
    );
}

#[test]
fn a_shield_whose_net_no_side_names_isnt_spaced_from() {
    // `CrossChecksTest.test_a_shield_finds_its_nets_in_a_spacing_as_python_does`
    // and `BindingRulesTest.test_cross_shields_use_equality_membership_and_the_callers_objects`,
    // their sides of names: "ab" is in neither side of "a" and "b".
    for by in ["x", "vss"] {
        let shield = shielded("ab", by);
        let stated = [shield.clone(), spacing(&["a", "b"], &[by], 2)];
        assert_eq!(spaced_from_shield(&shield, &stated), None, "{by}");
    }
}

#[test]
fn a_vias_statement_is_its_latest_at_its_first_place() {
    // `BindingRulesTest.test_via_maps_keep_input_order_latest_owners_and_original_statement_identity`:
    // a via named twice keeps the place of its first and the statement of
    // its latest, as a Python dict's key does; other kinds, and a statement
    // of no vias, give none.
    let first = SingleCuts {
        nets: v(&["a"]),
        why: "first".into(),
        at: v(&["z", "a"]),
    };
    let second = SingleCuts {
        nets: v(&["b"]),
        why: "second".into(),
        at: v(&["a", "m"]),
    };
    let two_x = TwoCuts {
        at: v(&["z", "a"]),
        along: Axis::X,
    };
    let two_y = TwoCuts {
        at: v(&["a", "m"]),
        along: Axis::Y,
    };
    let stated = [
        single(&[], "w", &[]),
        Stated::SingleCuts(first.clone()),
        Stated::TwoCuts(two_x.clone()),
        Stated::SingleCuts(second.clone()),
        Stated::TwoCuts(two_y.clone()),
    ];
    let one: Vec<(String, SingleCuts)> = (single_vias(&stated).into_iter())
        .map(|(via, s)| (via, s.clone()))
        .collect();
    assert_eq!(
        one,
        [
            ("z".to_string(), first),
            ("a".to_string(), second.clone()),
            ("m".to_string(), second),
        ]
    );
    let two: Vec<(String, Axis, TwoCuts)> = (stated_two_cut_vias(&stated).into_iter())
        .map(|(via, (axis, t))| (via, axis, t.clone()))
        .collect();
    assert_eq!(
        two,
        [
            ("z".to_string(), Axis::X, two_x),
            ("a".to_string(), Axis::Y, two_y.clone()),
            ("m".to_string(), Axis::Y, two_y),
        ]
    );
}

#[test]
fn a_groups_gates_are_by_member_in_the_statements_order() {
    // `SharesTest.test_gates_are_the_shapes_own_rectangles` and
    // `BindingRulesTest.test_gate_member_order_follows_the_statement_instead_of_sorting`:
    // each member once, in the statement's order, not sorted, a member of
    // no device with no gate; a device's channels each its own, two equal
    // channels two gates, each by its own place among the shapes, the first
    // and the second, as the caller gives back its own rectangle of each
    // (`gates_at`, which `drawn_gates` reads).
    let mosfet = Mosfet {
        d: "d".into(),
        g: "g".into(),
        s: "s".into(),
        b: "b".into(),
        ..Default::default()
    };
    let channel = rect(1, 0, 2, 2);
    let around = |channels: &[Rect]| {
        let mut found = vec![
            shape("poly", rect(1, -1, 2, 3), "g"),
            shape("diff", rect(0, 0, 1, 2), "s"),
        ];
        found.extend(channels.iter().map(|c| shape("diff", *c, "")));
        found.push(shape("diff", rect(2, 0, 3, 2), "d"));
        found
    };
    let devices = [("M".to_string(), mosfet.clone())];
    assert_eq!(
        gates(
            &around(&[channel, channel]),
            &same(&["M", "N"], Coverage::Nothing),
            &[],
            &devices
        ),
        [
            ("M".to_string(), vec![channel, channel]),
            ("N".to_string(), vec![])
        ]
    );
    let devices = [("Z".to_string(), mosfet)];
    assert_eq!(
        gates(
            &around(&[channel]),
            &same(&["Z", "A"], Coverage::Nothing),
            &[],
            &devices
        ),
        [("Z".to_string(), vec![channel]), ("A".to_string(), vec![])]
    );
    assert_eq!(
        gates_at(
            &around(&[channel]),
            &same(&["Z", "A"], Coverage::Nothing),
            &[],
            &devices
        ),
        [("Z".to_string(), vec![2]), ("A".to_string(), vec![])]
    );
    let devices = [("M".to_string(), devices[0].1.clone())];
    assert_eq!(
        gates_at(
            &around(&[channel, channel]),
            &same(&["M", "N"], Coverage::Nothing),
            &[],
            &devices
        ),
        [("M".to_string(), vec![2, 3]), ("N".to_string(), vec![])]
    );
}

#[test]
fn the_shares_arithmetic_fails_as_python_raised() {
    // `SharesTest.test_the_shares_arithmetic_raises_as_python_did`: a member
    // of no gate area divides by zero, the shares of no member have no
    // largest, and a union past 128 bits overflows, each in Python's class
    // and words.
    let none = [("M".to_string(), Vec::new())];
    let found = checked_shares(&none, &[], "m2");
    assert_eq!(found, Err(Arithmetic::ZeroDivision));
    let error = found.expect_err("refused");
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        ("ZeroDivisionError", "division by zero")
    );
    let found = checked_unequal_shares(&[], &[]);
    assert_eq!(found, Err(Arithmetic::Empty));
    let error = found.expect_err("refused");
    assert_eq!(
        (error.class(), error.to_string().as_str()),
        ("ValueError", "max() iterable argument is empty")
    );
    assert_eq!(
        checked_unequal_shares(&none, &[]),
        Err(Arithmetic::ZeroDivision)
    );
    let whole = rect(i64::MIN, i64::MIN, i64::MAX, i64::MAX);
    let found = checked_covered_area(&[whole], &[shape("m2", whole, "n")]);
    assert_eq!(found, Err(Arithmetic::Overflow("an area past 128 bits")));
    assert_eq!(found.expect_err("refused").class(), "OverflowError");
}

#[test]
fn a_placed_blocks_devices_are_named_by_their_paths() {
    // `PathTest`: a statement is of a placed block's devices where any of
    // its members is a path, as `finish` reads it.
    let any = |members: &[&str]| members.iter().any(|m| by_path(m));
    assert!(any(&["XC/M1", "XC/M2"]));
    assert!(any(&["XC/M1", "M2"]));
    assert!(!any(&["M1", "M2"]));
}

#[test]
fn a_width_and_a_spacing_of_the_largest_int_pass() {
    // `BindingRulesTest.test_exact_ints_are_required_and_message_limits_follow_the_rule_checks`,
    // its largest message integer: the field checks impose no message limit.
    assert_eq!(width_problem(&v(&["a"]), i64::MAX, &[]), None);
    assert_eq!(spacing_problem(&v(&["a"]), &v(&["b"]), i64::MAX), None);
}
