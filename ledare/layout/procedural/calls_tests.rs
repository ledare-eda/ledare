// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A call of `function` with `positional` and `named` arguments.
fn calling(function: &str, positional: Vec<Plain>, named: Vec<(&str, Plain)>) -> Calling {
    Calling {
        function: function.to_string(),
        positional,
        named: named
            .into_iter()
            .map(|(name, value)| (name.to_string(), value))
            .collect(),
    }
}

/// A reference of `kind` to `name`.
fn named(kind: Kind, name: &str) -> Plain {
    Plain::Reference(Reference {
        kind,
        name: name.to_string(),
    })
}

#[test]
fn a_cut_is_named_after_its_function_and_its_arguments() {
    let s = |text: &str| Plain::Str(text.to_string());
    let r = |kind: Kind, name: &str| named(kind, name);
    for (call, name) in [
        (calling("pair", vec![], vec![]), "pair"),
        (calling("slice", vec![Plain::Int(1)], vec![]), "slice(1)"),
        (
            calling("slice", vec![Plain::Int(-2)], vec![("side", s("left"))]),
            "slice(-2,side=left)",
        ),
        (
            calling(
                "bank",
                vec![
                    Plain::List(vec![Plain::Int(1), Plain::Int(2)]),
                    Plain::Bool(true),
                    Plain::None,
                ],
                vec![],
            ),
            "bank([1,2],True,None)",
        ),
        (
            calling(
                "t",
                vec![Plain::Tuple(vec![s("a")]), Plain::Tuple(vec![])],
                vec![],
            ),
            "t((a,),())",
        ),
        // A str that isn't a name, or that another value writes, escaped.
        (
            calling(
                "f",
                vec![s("M1 | M2"), s("True"), s(""), s("1"), s("a.b/c")],
                vec![],
            ),
            "f(~M1~20~7c~20M2,~True,~,~1,~a~2eb~2fc)",
        ),
        (calling("f", vec![s("é")], vec![]), "f(~~c3~a9)"),
        // A float, its point a `p`, or in exponent form where shorter.
        (
            calling(
                "f",
                vec![
                    Plain::Float(0.5),
                    Plain::Float(2.0),
                    Plain::Float(1e20),
                    Plain::Float(-2.5e-7),
                    Plain::Float(f64::INFINITY),
                    Plain::Float(f64::NAN),
                ],
                vec![],
            ),
            "f(0p5,2p0,1e20,-2p5e-7,inf,nan)",
        ),
        // A reference, its word around its name as a str is written, which no
        // str that reads the same gives.
        (
            calling("unit", vec![r(Kind::Part, "CL"), Plain::Int(90)], vec![]),
            "unit(part(CL),90)",
        ),
        (
            calling("unit", vec![s("part(CL)"), Plain::Int(90)], vec![]),
            "unit(~part~28CL~29,90)",
        ),
        (
            calling(
                "feed",
                vec![Plain::List(vec![
                    r(Kind::Net, "M1.d"),
                    r(Kind::Terminal, "M1.d"),
                    r(Kind::Part, "X1/M1"),
                ])],
                vec![
                    ("bus", r(Kind::PortGroup, "bits")),
                    ("to", r(Kind::OwnPort, "a")),
                ],
            ),
            "feed([net(~M1~2ed),term(~M1~2ed),part(~X1~2fM1)],bus=port_group(bits),to=port(a))",
        ),
    ] {
        assert_eq!(cut_name(&call), name);
        // No `/`, `.`, `|`, `%`, space or quote.
        assert!(
            !name.contains(['/', '.', '|', '%', ' ', '"', '\'']),
            "{name}"
        );
    }
}

#[test]
fn a_part_records_its_call_and_gives_it_back() {
    let call = Called::new(calling(
        "slice",
        vec![
            Plain::Int(1),
            Plain::List(vec![Plain::Float(0.5), Plain::Str("x".into())]),
        ],
        vec![("mirrored", Plain::Bool(true)), ("tag", Plain::None)],
    ));
    assert_eq!(call.name, "slice(1,[0p5,x],mirrored=True,tag=None)");
    let part = call.recorded(Part {
        name: call.name.clone(),
        ..Default::default()
    });
    assert_eq!(part.function, "slice");
    assert_eq!(part.arguments.len(), 4);
    assert_eq!(Called::of_part(&part), Ok(call));
    // A call of no arguments records none: its part is a diagram's, named
    // after its function.
    let bare = Called::bare("pair");
    let part = bare.recorded(Part {
        name: "pair".into(),
        ..Default::default()
    });
    assert_eq!(
        part,
        Part {
            name: "pair".into(),
            ..Default::default()
        }
    );
    assert_eq!(Called::of_part(&part), Ok(bare));
}

#[test]
fn a_part_records_the_references_of_its_call_by_their_kinds() {
    let kinds = [
        Kind::Net,
        Kind::Terminal,
        Kind::Part,
        Kind::PartPort,
        Kind::OwnPort,
        Kind::PortGroup,
    ];
    let call = Called::new(calling(
        "feed",
        kinds.iter().map(|kind| named(*kind, "a")).collect(),
        vec![(
            "supplies",
            Plain::Tuple(vec![named(Kind::Net, "vdd"), Plain::None]),
        )],
    ));
    let part = call.recorded(Part {
        name: call.name.clone(),
        ..Default::default()
    });
    assert_eq!(Called::of_part(&part), Ok(call));
}

#[test]
fn a_part_whose_record_holds_no_value_is_refused_by_its_argument() {
    let call = Called::new(calling(
        "feed",
        vec![Plain::Int(1), Plain::List(vec![named(Kind::Net, "a")])],
        vec![],
    ));
    let recorded = || {
        call.recorded(Part {
            name: call.name.clone(),
            ..Default::default()
        })
    };
    let mut absent = recorded();
    absent.arguments[0].value = MessageField::none();
    let mut unknown = recorded();
    let Some(plain_value::Kind::List(items)) = &mut unknown.arguments[1]
        .value
        .as_option_mut()
        .expect("a value")
        .kind
    else {
        panic!("a list");
    };
    let Some(plain_value::Kind::Reference(reference)) = &mut items.items[0].kind else {
        panic!("a reference");
    };
    reference.kind = plain_reference::Kind::KIND_UNSPECIFIED.into();
    let refusal = |part: &Part| Called::of_part(part).expect_err("a refusal");
    assert!(
        refusal(&absent).contains("argument 1"),
        "{}",
        refusal(&absent)
    );
    assert!(
        refusal(&unknown).contains("argument 2")
            && refusal(&unknown).contains("its item 1: the record's reference \"a\" is of no kind"),
        "{}",
        refusal(&unknown)
    );
}
