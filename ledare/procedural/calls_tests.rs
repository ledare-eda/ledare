// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use reference_kinds::{Kind, Reference};
use starlark::environment::{Globals, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect};

use std::collections::BTreeMap;

use super::*;
use crate::testing::{self, called_with};
use crate::{Script, defined};

/// The parameters that `parameters` writes as a `def` would, `a, b = 1,
/// /, *, *rest, **more`: the scripts' dialect has no `/` or bare `*`, which
/// Starlark's binding has, so the tests write them so.
fn signature(parameters: &str) -> Vec<Parameter> {
    (parameters.split(", "))
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "/" => Parameter::Slash,
            "*" => Parameter::NoArgs,
            _ if p.starts_with("**") => Parameter::KwArgs(p[2..].to_string()),
            _ if p.starts_with('*') => Parameter::Args(p[1..].to_string()),
            _ => Parameter::Normal {
                name: p.split(" = ").next().unwrap_or(p).to_string(),
                default: p.contains(" = "),
            },
        })
        .collect()
}

/// How a call of `def f(<parameters>):` with `positional` arguments by
/// position and those of `named` by name binds, each argument written as
/// `p<k>` or `n<k>`, or why it is refused.
fn bound(parameters: &str, positional: usize, named: &[&str]) -> String {
    match bind(&signature(parameters), positional, named, &|_, _| false) {
        Ok(found) => {
            let given = |g: &Given| match g {
                Given::Position(k) => format!("p{k}"),
                Given::Name(k) => format!("n{k}"),
            };
            let items: Vec<String> = (found.positional.iter().map(given))
                .chain(
                    found
                        .named
                        .iter()
                        .map(|(name, g)| format!("{name}={}", given(g))),
                )
                .collect();
            items.join(" ")
        }
        Err(words) => format!("refused: {words}"),
    }
}

#[test]
fn a_defs_parameters_are_as_its_text_states_them() {
    let text = "def f(a, b = 1, *args, c, d = 2, **kwargs):\n    pass\n\ndef g():\n    pass\n";
    let script = Script::new(testing::NAME, text.to_string(), testing::parameters());
    let found: Vec<Vec<Parameter>> = defined(&script).into_iter().map(|d| d.signature).collect();
    assert_eq!(
        found,
        [signature("a, b = 1, *args, c, d = 2, **kwargs"), Vec::new()]
    );
    assert_eq!(
        found[0][..2],
        [
            Parameter::Normal {
                name: "a".into(),
                default: false
            },
            Parameter::Normal {
                name: "b".into(),
                default: true
            },
        ]
    );
}

#[test]
fn a_calls_arguments_bind_in_one_form_whatever_the_calls() {
    // By position or by name, the same binding.
    assert_eq!(bound("i", 1, &[]), "p0");
    assert_eq!(bound("i", 0, &["i"]), "n0");
    // Those from the first on by position, as long as each is given; the
    // rest by name, sorted.
    assert_eq!(bound("a, b = 0, c = 0", 1, &["c"]), "p0 c=n0");
    assert_eq!(bound("a, b = 0, c = 0", 0, &["c", "a"]), "n1 c=n0");
    assert_eq!(bound("a, b = 0, c = 0", 0, &["b", "a"]), "n1 n0");
    // `*args` and `**kwargs`, and those by name alone.
    assert_eq!(bound("a, *rest", 3, &[]), "p0 p1 p2");
    assert_eq!(bound("a, *, k", 1, &["k"]), "p0 k=n0");
    // Those of `**kwargs` in the call's order, which the function sees,
    // after the parameters by name, sorted.
    assert_eq!(bound("a, **more", 1, &["z", "b"]), "p0 z=n0 b=n1");
    assert_eq!(bound("a, k = 0, **more", 1, &["z", "k"]), "p0 n1 z=n0");
    // A parameter left to its default is none of them.
    assert_eq!(bound("a = 1", 0, &[]), "");
}

#[test]
fn an_argument_of_its_defaults_value_binds_as_one_left_out() {
    // `b`, given 0, its default, as `f(1, c = 2)` binds; where an argument
    // of `*args` follows it, kept, as leaving it out would shift them.
    let at_zero = |name: &str, given: Given| name == "b" && given == Given::Position(1);
    let found = |parameters: &str, positional: usize, named: &[&str]| {
        bind(&signature(parameters), positional, named, &at_zero)
    };
    assert_eq!(
        found("a, b = 0, c = 0", 3, &[]),
        Ok(Bound {
            positional: vec![Given::Position(0)],
            named: vec![("c".to_string(), Given::Position(2))],
        })
    );
    assert_eq!(
        found("a, b = 0, *rest", 3, &[]),
        Ok(Bound {
            positional: vec![Given::Position(0), Given::Position(1), Given::Position(2)],
            named: Vec::new(),
        })
    );
}

#[test]
fn a_value_equals_a_default_by_its_text_where_the_text_is_it_and_it_is_shared_with_none() {
    for value in [
        Plain::None,
        Plain::Bool(true),
        Plain::Int(1),
        Plain::Float(1.0),
        Plain::Float(-0.0),
        Plain::Float(0.1),
        Plain::Str("a".into()),
        Plain::Tuple(vec![Plain::Int(1), Plain::Float(0.5)]),
    ] {
        assert!(value.is_its_text(), "{value:?}");
    }
    // 1e30's text stands for 1.0000000000000002e30 too; a list is mutable.
    for value in [
        Plain::Float(1e30),
        Plain::Float(1.0000000000000002e30),
        Plain::List(Vec::new()),
        Plain::Tuple(vec![Plain::Float(1e30)]),
    ] {
        assert!(!value.is_its_text(), "{value:?}");
    }
    assert_eq!(
        Plain::Float(1e30).repr(),
        Plain::Float(1.0000000000000002e30).repr()
    );
}

#[test]
fn a_defs_defaults_are_their_values_as_a_script_writes_them() {
    let text = "def f(a, b = 1 + 1, c = \"x\", *rest, d = [None], **more):\n    pass\n\nf\n";
    let found = Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        let ast =
            AstModule::parse("test.star", text.to_string(), &Dialect::Standard).expect("a script");
        let function = eval
            .eval_module(ast, &Globals::standard())
            .expect("its function");
        defaults(function)
    });
    let expected: BTreeMap<String, String> = [("b", "2"), ("c", "\"x\""), ("d", "[None]")]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_call_that_doesnt_fit_the_parameters_is_refused() {
    assert_eq!(
        bound("i", 2, &[]),
        "refused: gives 2 arguments by position, where the function takes 1 at most"
    );
    assert_eq!(
        bound("", 1, &[]),
        "refused: gives 1 argument by position, where the function takes none at most"
    );
    assert_eq!(
        bound("i", 0, &["j"]),
        "refused: gives `j`, which is no parameter of the function"
    );
    assert_eq!(
        bound("i", 1, &["i"]),
        "refused: gives `i` twice, by position and by name"
    );
    assert_eq!(
        bound("i, j", 1, &[]),
        "refused: gives no `j`, which the function takes without a default"
    );
    assert_eq!(
        bound("*, k", 0, &[]),
        "refused: gives no `k`, which the function takes without a default"
    );
    assert_eq!(
        bound("a, /", 0, &["a"]),
        "refused: gives `a` by name, which the function takes by position alone, before its `/`"
    );
    // Into `**kwargs`, as Python takes it.
    assert_eq!(bound("a = 1, /, **more", 0, &["a"]), "a=n0");
}

/// What `expression` is as a plain value, its repr, or why it is none.
fn plain(expression: &str) -> String {
    Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        let ast = AstModule::parse("test.star", expression.to_string(), &Dialect::Standard)
            .expect("an expression");
        let value = eval
            .eval_module(ast, &Globals::standard())
            .expect("its value");
        match Plain::of(value) {
            Ok(found) => found.repr(),
            Err(words) => format!("refused: {words}"),
        }
    })
}

#[test]
fn a_plain_value_is_none_a_bool_an_int_a_float_a_str_or_a_list_or_a_tuple_of_those() {
    for (expression, repr) in [
        ("None", "None"),
        ("True", "True"),
        ("-3", "-3"),
        ("0.5", "0.5"),
        ("\"a b\"", "\"a b\""),
        ("[1, \"x\", None]", "[1, \"x\", None]"),
        ("(1,)", "(1,)"),
        ("()", "()"),
    ] {
        assert_eq!(plain(expression), repr, "{expression}");
    }
    for (expression, refused) in [
        ("{}", "refused: a dict"),
        ("len", "refused: a function"),
        ("[[1]]", "refused: a list that holds a list"),
        ("(1, {})", "refused: a tuple that holds a dict"),
        (
            "1 << 70",
            "refused: an int beyond 64 bits, 1180591620717411303424",
        ),
        ("float(\"nan\")", "refused: a float that isn't finite, nan"),
        (
            "[float(\"-inf\")]",
            "refused: a list that holds a float that isn't finite, -inf",
        ),
    ] {
        assert_eq!(plain(expression), refused, "{expression}");
    }
}

#[test]
fn a_host_calls_a_function_with_the_arguments_of_a_call() {
    let text = "\
def taking(i, side = \"left\", *rest, **more):
    mark((i, side, rest, more))

def layout():
    pass
";
    let calling = Calling {
        function: "taking".into(),
        positional: vec![
            Plain::Int(1),
            Plain::Str("right".into()),
            Plain::Tuple(vec![
                Plain::Reference(Reference {
                    kind: Kind::Part,
                    name: "M1".into(),
                }),
                Plain::Float(0.5),
                Plain::None,
            ]),
            Plain::Tuple(Vec::new()),
        ],
        named: vec![(
            "k".into(),
            Plain::List(vec![
                Plain::Bool(true),
                Plain::Reference(Reference {
                    kind: Kind::Net,
                    name: "M1.d".into(),
                }),
            ]),
        )],
    };
    assert_eq!(
        called_with(text, &calling),
        "mark (1, \"right\", ((part(\"M1\"), 0.5, None), ()), {\"k\": [True, net(\"M1.d\")]})\n"
    );
    assert_eq!(
        calling.repr(),
        "taking(1, \"right\", (part(\"M1\"), 0.5, None), (), k = [True, net(\"M1.d\")])"
    );
    // Starlark binds them as it would any call.
    let wrong = Calling {
        function: "taking".into(),
        positional: Vec::new(),
        named: Vec::new(),
    };
    assert!(
        called_with(text, &wrong).contains("Missing parameter `i`"),
        "{}",
        called_with(text, &wrong)
    );
    // A function that returns a value is refused, as the program is.
    let returning = "def f(x):\n    return x\n";
    let calling = Calling {
        function: "f".into(),
        positional: vec![Plain::Int(2)],
        named: Vec::new(),
    };
    assert_eq!(
        called_with(returning, &calling),
        "test.star: `f(2)` returns an int: a function that the host calls returns None, as the \
         host reads what its words recorded, not what it returns\n"
    );
}

/// A run looks up again the references that a call's arguments carry, and one
/// that its own circuit lacks is refused by its place in the call.
#[test]
fn a_reference_that_the_other_run_lacks_is_refused_by_its_argument() {
    let circuit = crate::Circuit {
        resolve: |_, reference| Err(format!("no {reference} here")),
        port_group: |_, _, _| unreachable!("the test reads no group"),
    };
    let script = Script::new(
        testing::NAME,
        "def f(x, y = None):\n    pass\n".to_string(),
        testing::parameters(),
    )
    .reading(circuit);
    let lost = Plain::Reference(Reference {
        kind: Kind::Net,
        name: "gone".into(),
    });
    for (positional, named, argument) in [
        (
            vec![Plain::Int(1), Plain::Tuple(vec![Plain::None, lost.clone()])],
            Vec::new(),
            "by its argument 2: its item 2: no net(\"gone\") here",
        ),
        (
            vec![Plain::Int(1)],
            vec![("y".to_string(), lost.clone())],
            "no net(\"gone\") here",
        ),
    ] {
        let calling = Calling {
            function: "f".into(),
            positional,
            named,
        };
        let notes = testing::Notes::default();
        let (outcome, _) = crate::evaluate_call(
            &script,
            testing::test_words,
            &notes,
            &calling,
            crate::MAX_STEPS,
        );
        let refusal = outcome.expect_err("a refusal").message;
        assert!(
            refusal.starts_with(&format!("the call `{}` can't be made", calling.repr()))
                && refusal.ends_with(argument),
            "{refusal}"
        );
    }
}
