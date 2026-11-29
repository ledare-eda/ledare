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

#[test]
fn a_cut_is_named_after_its_function_and_its_arguments() {
    let s = |text: &str| Plain::Str(text.to_string());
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
    assert_eq!(Called::of_part(&part), call);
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
    assert_eq!(Called::of_part(&part), bare);
}
