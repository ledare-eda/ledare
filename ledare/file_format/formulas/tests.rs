// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the schema, of the diagnostics, and of formulas read, typed,
//! evaluated and printed through the crate's API alone, on
//! formulas_test.proto's parameters. Stick's front end's tests and fixtures
//! test them in a stick diagram (ledare/layout/stick/frontend).

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use reference_kinds::{Kind, Reach, Wanted};
use ruff_python_ast::{Expr as Py, Stmt};
use ruff_text_size::Ranged;

use super::*;
use crate::read::{Host, node};
use crate::reference::reference;

const PARAMETERS: &str = "ledare.formulas_test.FormulasTestParameters";

fn pool() -> Arc<DescriptorPool> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FORMULAS_TEST_DESCRIPTORS").expect("FORMULAS_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    Arc::new(DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap())
}

fn schema() -> Schema {
    let pdks = [Pdk::new("sky130A"), Pdk::new("gf180mcuD")];
    Schema::new(&pool(), PARAMETERS, &pdks).unwrap()
}

/// The parameters of `bytes`, in protobuf's binary form.
fn parameters(bytes: &[u8]) -> DynamicMessage {
    let mut parameters = DynamicMessage::new_by_name(pool(), PARAMETERS).unwrap();
    parameters.merge(bytes).unwrap();
    parameters
}

fn span(range: ruff_text_size::TextRange) -> Span {
    Span::new(range.start().to_u32(), range.end().to_u32())
}

/// A front end of the crate's tests: every name is bound, a string literal
/// reads as its value, and its refusals name what they refuse.
#[derive(Default)]
struct TestHost {
    diagnostics: Vec<Diagnostic>,
    names: Vec<String>,
    /// Whether its formulas choose among references.
    references: bool,
}

impl Host for TestHost {
    fn diagnostic(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    fn formula_name(&mut self, name: &str, _range: Span) {
        self.names.push(name.to_string());
    }

    fn formula_type(&self, _name: &str) -> Option<Type> {
        None
    }

    fn string_literal(&mut self, expr: &Py, what: &str) -> Option<Spanned<String>> {
        match expr {
            Py::StringLiteral(literal) => Some(Spanned {
                value: literal.value.to_str().to_string(),
                range: span(literal.range),
            }),
            other => {
                self.diagnostics.push(Diagnostic::new(
                    span(other.range()),
                    format!("{what} is a string literal"),
                ));
                None
            }
        }
    }

    fn references(&self) -> bool {
        self.references
    }

    fn call_refusal(&self, word: &str) -> String {
        format!("`{word}(...)` is no formula")
    }

    fn label_refusal(&self) -> String {
        "`:=` is no formula".to_string()
    }
}

/// `text`, lines of `name = formula`, read and typed against `schema`: its
/// bindings, and the messages of every diagnostic of reading and typing.
fn bindings(text: &str, schema: &Schema) -> (Vec<Binding>, Vec<String>) {
    let parsed = ruff_python_parser::parse_module(text).expect("Python");
    let mut host = TestHost::default();
    let mut typer = Typer::new(schema);
    let mut bindings = Vec::new();
    for statement in &parsed.syntax().body {
        let Stmt::Assign(assign) = statement else {
            panic!("a binding");
        };
        let [Py::Name(name)] = assign.targets.as_slice() else {
            panic!("a name");
        };
        if let Some(value) = node(&mut host, &assign.value) {
            typer.bind(name.id.as_str(), &value);
            bindings.push(Binding {
                name: Spanned {
                    value: name.id.to_string(),
                    range: span(name.range),
                },
                value,
                range: span(assign.range),
            });
        }
    }
    let messages = host
        .diagnostics
        .into_iter()
        .chain(typer.take_diagnostics())
        .map(|diagnostic| diagnostic.message)
        .collect();
    (bindings, messages)
}

/// Each bound formula's value in the variant of `parameters` on sky130A, by
/// name, or the messages of the formulas that fail.
fn evaluated(
    bindings: &[Binding],
    schema: &Schema,
    parameters: &DynamicMessage,
) -> Result<Vec<(String, Evaluated)>, Vec<String>> {
    let pdk = Pdk::new("sky130A");
    let mut evaluator = Evaluator::new(bindings, schema, parameters, &pdk).unwrap();
    for binding in bindings {
        evaluator.named(&binding.name.value);
    }
    let values = evaluator.finish().map_err(|diagnostics| {
        diagnostics
            .into_iter()
            .map(|d| d.message)
            .collect::<Vec<_>>()
    })?;
    Ok(values
        .formulas()
        .map(|(name, evaluated)| (name.to_string(), evaluated.clone()))
        .collect())
}

#[test]
fn schema_reads_each_kind_of_field() {
    let schema = schema();
    assert_eq!(schema.parameters(), PARAMETERS);
    assert_eq!(
        schema.pdks(),
        &[Pdk::new("gf180mcuD"), Pdk::new("sky130A")],
        "sorted"
    );
    let root = schema.message(schema.root());
    assert_eq!(root.field("count"), Some(&Reading::Int { default: 2 }));
    assert_eq!(
        root.field("doubled"),
        Some(&Reading::Bool { default: false })
    );
    assert_eq!(
        root.field("crossing"),
        Some(&Reading::Enum {
            values: vec!["three_levels".into(), "four_tracks".into()],
            default: "three_levels".into(),
        })
    );
    assert_eq!(
        root.field("width"),
        Some(&Reading::Length { required: false })
    );
    assert_eq!(root.field("gap"), Some(&Reading::Length { required: true }));
    assert!(matches!(
        root.field("unit"),
        Some(Reading::Message { required: true, .. })
    ));
    assert!(matches!(
        root.field("spare"),
        Some(Reading::Message {
            required: false,
            ..
        })
    ));
    assert!(matches!(
        root.field("ratio"),
        Some(Reading::Unreadable { .. })
    ));
    assert!(matches!(
        root.field("single_cuts"),
        Some(Reading::Unreadable { .. })
    ));
    let Some(Reading::Message { index, .. }) = root.field("unit") else {
        unreachable!()
    };
    let unit = schema.message(*index);
    assert_eq!(unit.full_name, "ledare.MosfetSize");
    assert_eq!(unit.field("fingers"), Some(&Reading::Int { default: 1 }));
    assert_eq!(unit.field("w"), Some(&Reading::Length { required: true }));
}

#[test]
fn schema_refuses_an_unknown_message_and_no_pdks() {
    let pool = pool();
    assert!(
        Schema::new(
            &pool,
            "ledare.formulas_test.Missing",
            &[Pdk::new("sky130A")]
        )
        .is_err()
    );
    assert!(Schema::new(&pool, PARAMETERS, &[]).is_err());
}

#[test]
fn a_format_that_reads_no_pdk_has_a_schema_and_an_evaluator_without_one() {
    let pool = pool();
    assert!(Schema::without_pdks(&pool, "ledare.formulas_test.Missing").is_err());
    let schema = Schema::without_pdks(&pool, PARAMETERS).unwrap();
    assert_eq!(schema.pdks(), &[] as &[Pdk]);
    // The fields read as `Schema::new` reads them.
    assert_eq!(
        schema.message(schema.root()),
        self::schema().message(self::schema().root())
    );
    let (bindings, messages) = bindings("n = p().count + 1\nx = pdk()\n", &schema);
    assert_eq!(messages, Vec::<String>::new());
    let parameters = parameters(&[0x08, 5]);
    let mut evaluator = Evaluator::without_pdk(&bindings, &schema, &parameters).unwrap();
    assert_eq!(
        evaluator.named("n").map(|evaluated| evaluated.value),
        Some(Value::Int(6))
    );
    // Its front end refuses `pdk()`, which has no value here.
    assert_eq!(evaluator.named("x"), None);
    let messages: Vec<String> = evaluator
        .finish()
        .unwrap_err()
        .into_iter()
        .map(|diagnostic| diagnostic.message)
        .collect();
    assert_eq!(messages, ["`pdk()` has no value: the format reads no PDK"]);
    let size = DynamicMessage::new_by_name(pool, "ledare.MosfetSize").unwrap();
    assert_eq!(
        Evaluator::without_pdk(&[], &schema, &size).err(),
        Some(Mismatch::Parameters {
            given: "ledare.MosfetSize".to_string()
        })
    );
}

#[test]
fn formulas_read_type_and_evaluate_as_python_would() {
    let schema = schema();
    let (bindings, messages) = bindings(
        "n = p().count * 3 // 2 - p().unit.fingers\n\
         wide = p().width != None and p().width > 1000\n\
         level = {\"three_levels\": \"low\", \"four_tracks\": \"high\"}[p().crossing]\n\
         floor = -7 // 2 + -7 % 2 * 10 + 7 % -2 * 100\n\
         big = n > 5 and not wide\n",
        &schema,
    );
    assert_eq!(messages, Vec::<String>::new());
    // count = 5, crossing = FOUR_TRACKS; the unit and the width unset.
    let values = evaluated(&bindings, &schema, &parameters(&[0x08, 5, 0x20, 1])).unwrap();
    let value = |name: &str| {
        values
            .iter()
            .find(|(bound, _)| bound == name)
            .map(|(_, evaluated)| evaluated.value.clone())
    };
    // 5 * 3 // 2 - 1, the unset unit's fingers being their default.
    assert_eq!(value("n"), Some(Value::Int(6)));
    // `and` never compares the unset width's `None`.
    assert_eq!(value("wide"), Some(Value::Bool(false)));
    assert_eq!(value("level"), Some(Value::Str("high".to_string())));
    // Python's: -7 // 2 is -4, -7 % 2 is 1, and 7 % -2 is -1.
    assert_eq!(value("floor"), Some(Value::Int(-4 + 10 - 100)));
    assert_eq!(value("big"), Some(Value::Bool(true)));
    let sources: Vec<(&str, &Source)> = values
        .iter()
        .map(|(name, evaluated)| (name.as_str(), &evaluated.source))
        .collect();
    assert!(sources.contains(&("level", &Source::Computation)));
}

#[test]
fn a_scope_names_its_own_formulas_first_and_the_files_formulas_their_own() {
    let schema = schema();
    // `n` at the file's top, and `twice`, which names it.
    let (top, messages) = bindings("n = p().count\ntwice = n * 2\n", &schema);
    assert_eq!(messages, Vec::<String>::new());
    // A scope that binds a `n` of its own, and names `twice`.
    let (locals, messages) = bindings("n = 100\nmore = twice + n\n", &schema);
    assert_eq!(messages, Vec::<String>::new());
    let pdk = Pdk::new("sky130A");
    let parameters = parameters(&[0x08, 5]);
    let mut evaluator = Evaluator::new(&top, &schema, &parameters, &pdk).unwrap();
    let value = |evaluated: Option<Evaluated>| evaluated.map(|e| e.value);
    evaluator.enter(&locals);
    // `twice` is the top's, so its `n` is the top's: 5 * 2, then + 100.
    assert_eq!(value(evaluator.named("more")), Some(Value::Int(110)));
    assert_eq!(value(evaluator.named("n")), Some(Value::Int(100)));
    evaluator.leave();
    assert_eq!(value(evaluator.named("n")), Some(Value::Int(5)));
    assert_eq!(value(evaluator.named("more")), None);
    // The values hold the top's formulas alone.
    let values = evaluator.finish().unwrap();
    let names: Vec<&str> = values.formulas().map(|(name, _)| name).collect();
    assert_eq!(names, ["n", "twice"]);
}

#[test]
fn a_formula_that_fails_is_a_diagnostic_in_its_variant() {
    let schema = schema();
    let (bindings, messages) = bindings("x = p().count // (p().count - 2)\n", &schema);
    assert_eq!(messages, Vec::<String>::new());
    assert_eq!(
        evaluated(&bindings, &schema, &parameters(&[])).unwrap_err(),
        ["`//` by zero: 2 // 0"]
    );
    assert!(evaluated(&bindings, &schema, &parameters(&[0x08, 3])).is_ok());
}

#[test]
fn a_formula_that_does_not_type_is_refused_once_without_a_variant() {
    let schema = schema();
    let (_, messages) = bindings(
        "a = p().width > 0\n\
         b = p().width == None or p().width > 0\n\
         c = {\"three_levels\": 1}[p().crossing]\n\
         d = p().spare.fingers\n\
         e = p().ratio\n",
        &schema,
    );
    assert_eq!(
        messages,
        [
            "`>` takes `Int`s, not of type `Int?`",
            "the table leaves out \"four_tracks\", which its key can be: a table names every \
             value of its key",
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of it \
             where a test says that it is set, as on the right of `p().spare != None and ...`",
            "`p().ratio` is a `double`, which a formula can't read",
        ]
    );
}

/// Each bound formula's value in the variant of `bytes`, by name.
fn values_of(bindings: &[Binding], schema: &Schema, bytes: &[u8]) -> Vec<(String, Value)> {
    evaluated(bindings, schema, &parameters(bytes))
        .unwrap()
        .into_iter()
        .map(|(name, evaluated)| (name, evaluated.value))
        .collect()
}

#[test]
fn an_optional_message_is_tested_against_none_and_read_where_a_test_says_that_it_is_set() {
    let schema = schema();
    let (bindings, messages) = bindings(
        "set = p().spare != None\n\
         unset = None == p().spare\n\
         fingers = p().spare.fingers if p().spare != None else 0\n\
         many = p().spare != None and p().spare.fingers > 1\n\
         few = p().spare == None or p().spare.fingers < 2\n",
        &schema,
    );
    assert_eq!(messages, Vec::<String>::new());
    let named = |values: [Value; 5]| -> Vec<(String, Value)> {
        let mut named: Vec<(String, Value)> = ["set", "unset", "fingers", "many", "few"]
            .into_iter()
            .map(String::from)
            .zip(values)
            .collect();
        named.sort_by(|a, b| a.0.cmp(&b.0));
        named
    };
    // Unset: `and` and `or` read no field of it, nor `if` where it chooses
    // the other side.
    assert_eq!(
        values_of(&bindings, &schema, &[]),
        named([
            Value::Bool(false),
            Value::Bool(true),
            Value::Int(0),
            Value::Bool(false),
            Value::Bool(true),
        ])
    );
    // Set, with three fingers: field 8, a message of two bytes, its field 3.
    assert_eq!(
        values_of(&bindings, &schema, &[0x42, 2, 0x18, 3]),
        named([
            Value::Bool(true),
            Value::Bool(false),
            Value::Int(3),
            Value::Bool(true),
            Value::Bool(false),
        ])
    );
    // Set with no field set, so its fingers are their default.
    assert_eq!(
        values_of(&bindings, &schema, &[0x42, 0]),
        named([
            Value::Bool(true),
            Value::Bool(false),
            Value::Int(1),
            Value::Bool(false),
            Value::Bool(true),
        ])
    );
}

#[test]
fn nothing_but_a_test_says_that_an_optional_message_is_set() {
    let schema = schema();
    let (_, messages) = bindings(
        "set = p().spare != None\n\
         a = p().spare.fingers if set else 0\n\
         b = p().spare\n\
         c = p().unit == None\n\
         d = p().spare != None or p().spare.fingers > 1\n",
        &schema,
    );
    assert_eq!(
        messages,
        [
            // A switch's name narrows nothing in a formula.
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of it \
             where a test says that it is set, as on the right of `p().spare != None and ...`",
            "`p().spare` is a message that may be unset: a formula reads a field of it where a \
             test says that it is set, or tests whether it is, `p().spare != None`",
            "`p().unit` is a message marked LEGACY_REQUIRED, which is always set: `==` tests \
             whether a message that may be unset is set",
            // The right of an `or` is read where its left side fails.
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of it \
             where a test says that it is set, as on the right of `p().spare != None and ...`",
        ]
    );
}

#[test]
fn a_position_is_typed_where_its_caller_says_what_holds() {
    let schema = schema();
    let (bindings, messages) = bindings(
        "set = p().spare != None\nnarrow = not (p().width == None or p().count > 2)\n",
        &schema,
    );
    assert_eq!(messages, Vec::<String>::new());
    let (set, narrow) = (&bindings[0].value, &bindings[1].value);
    let mut typer = Typer::new(&schema);
    for binding in &bindings {
        typer.bind(&binding.name.value, &binding.value);
    }
    let mut host = TestHost::default();
    let parsed =
        ruff_python_parser::parse_expression("p().spare.fingers + p().width").expect("Python");
    let formula = node(&mut host, parsed.expr()).unwrap();
    let mut messages = |holds: &Holds| -> Vec<String> {
        typer.position_where::<types::Int>(&formula, "`n`", holds);
        typer
            .take_diagnostics()
            .into_iter()
            .map(|d| d.message)
            .collect()
    };
    // Where `set` holds and `narrow` does, through `not` and `or`, the
    // message is set and the width an `Int`.
    let both = Holds::of(set, true).and(Holds::of(narrow, true));
    assert!(both.parameter(&["spare".to_string()]));
    assert!(both.parameter(&["width".to_string()]));
    assert!(!both.parameter(&["count".to_string()]));
    assert_eq!(messages(&both), Vec::<String>::new());
    // Where `set` fails, or nothing is said, the message may be unset; and
    // where only `set` holds, the width is an `Int?`.
    let unset = "`p().spare` may be unset, and a `T?` has no fields: a formula reads a field of \
                 it where a test says that it is set, as on the right of `p().spare != None and \
                 ...`";
    assert_eq!(messages(&Holds::of(set, false)), [unset]);
    assert_eq!(messages(&Holds::default()), [unset]);
    assert_eq!(
        messages(&Holds::of(set, true)),
        ["`+` takes `Int`s, not of type `Int?`"]
    );
}

#[test]
fn a_position_takes_the_formulas_of_its_type() {
    let schema = schema();
    let mut typer = Typer::new(&schema);
    let mut host = TestHost::default();
    let parsed =
        ruff_python_parser::parse_expression("p().count if p().doubled else None").expect("Python");
    let formula = node(&mut host, parsed.expr()).unwrap();
    typer.position::<Option<types::Int>>(&formula, "`n`");
    assert!(typer.take_diagnostics().is_empty());
    typer.position::<types::Int>(&formula, "`n`");
    let messages: Vec<String> = typer
        .take_diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect();
    assert_eq!(
        messages,
        ["`n` is of type `Int`, and this formula is of type `Int?`"]
    );
}

#[test]
fn reading_gives_the_front_end_its_names_and_its_refusals() {
    let mut host = TestHost::default();
    for text in ["a + b", "nmos(\"core\")", "(x := 1)", "1.5", "a / 2"] {
        let parsed = ruff_python_parser::parse_expression(text).expect("Python");
        node(&mut host, parsed.expr());
    }
    assert_eq!(host.names, ["a", "b"]);
    let messages: Vec<String> = host.diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(
        messages,
        [
            "`nmos(...)` is no formula",
            "`:=` is no formula",
            "a number that isn't an integer: lengths are integers, in nm",
            "`/`: lengths are integers, and `//` divides them",
        ]
    );
}

/// The `when` that `text` writes, read by `host`.
fn when(host: &mut TestHost, text: &str) -> Option<When> {
    let parsed = ruff_python_parser::parse_expression(text).expect("Python");
    read::when(host, parsed.expr())
}

#[test]
fn a_when_reads_as_switches_joined_by_and_and_prints_as_written() {
    let mut host = TestHost::default();
    let read = when(&mut host, "a and not (b) and (c and not d)").unwrap();
    assert_eq!(host.names, ["a", "b", "c", "d"]);
    let terms: Vec<(bool, &str)> = read
        .terms
        .iter()
        .map(|term| (term.negated, term.switch.value.as_str()))
        .collect();
    assert_eq!(
        terms,
        [(false, "a"), (true, "b"), (false, "c"), (true, "d")]
    );
    assert_eq!(print::text(&read.node()), "a and not b and c and not d");
    assert_eq!(print::text(&when(&mut host, "a").unwrap().node()), "a");
    for text in ["a or b", "not (a and b)", "p().count > 1", "not 1"] {
        assert_eq!(when(&mut host, text), None, "{text}");
    }
    let messages: Vec<String> = host.diagnostics.into_iter().map(|d| d.message).collect();
    assert_eq!(
        messages,
        [
            "a `when` is a conjunction of switches: the names of `Bool` formulas, each maybe \
             under `not`, joined by `and`; bind a condition to a name at the top of the file",
            "a `when` is a conjunction of switches: the names of `Bool` formulas, each maybe \
             under `not`, joined by `and`",
            "a `when` is a conjunction of switches: the names of `Bool` formulas, each maybe \
             under `not`, joined by `and`; bind a condition to a name at the top of the file",
            "a `when` is a conjunction of switches: the names of `Bool` formulas, each maybe \
             under `not`, joined by `and`",
        ]
    );
}

#[test]
fn switches_hold_where_each_switch_does() {
    let schema = schema();
    let (bindings, messages) = bindings(
        "big = p().count > 1\ndoubled = p().doubled\nbroken = p().count // 0 == 1\n",
        &schema,
    );
    assert_eq!(messages, Vec::<String>::new());
    // count = 5, and doubled unset.
    let parameters = parameters(&[0x08, 5]);
    let pdk = Pdk::new("sky130A");
    let mut evaluator = Evaluator::new(&bindings, &schema, &parameters, &pdk).unwrap();
    let names = ["big", "doubled", "broken"].map(String::from);
    let switches = Switches::evaluate(&mut evaluator, names.clone());
    assert_eq!(
        switches.iter().collect::<Vec<_>>(),
        [
            ("big", Some(true)),
            ("broken", None),
            ("doubled", Some(false))
        ]
    );
    let mut host = TestHost::default();
    let mut holds = |text: &str| switches.holds(&when(&mut host, text).unwrap());
    assert_eq!(holds("big and not doubled"), Some(true));
    assert_eq!(holds("big and doubled"), Some(false));
    // False and unknown is false; true and unknown is unknown.
    assert_eq!(holds("doubled and broken"), Some(false));
    assert_eq!(holds("big and broken"), None);
    assert_eq!(switches.exists(None), Some(true));
    assert_eq!(
        Switches::unknown(names).iter().collect::<Vec<_>>(),
        [("big", None), ("broken", None), ("doubled", None)]
    );
}

#[test]
fn a_require_that_fails_names_what_it_read() {
    let schema = schema();
    let (bindings, _) = bindings("", &schema);
    let mut host = TestHost::default();
    let parsed =
        ruff_python_parser::parse_expression("p().count > 2 and p().doubled").expect("Python");
    let test = node(&mut host, parsed.expr()).unwrap();
    let parameters = parameters(&[]);
    let pdk = Pdk::new("gf180mcuD");
    let mut evaluator = Evaluator::new(&bindings, &schema, &parameters, &pdk).unwrap();
    let why = Spanned {
        value: "the count".to_string(),
        range: Span::default(),
    };
    evaluator.require(&test, Some(&why));
    let messages: Vec<String> = evaluator
        .finish()
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect();
    // `and` stops at the count, so it reads nothing else.
    assert_eq!(
        messages,
        ["this `require` fails, where p().count = 2: the count"]
    );
    // A message that it tests reads as `None`, or as set.
    for (text, bytes, read) in [
        ("p().spare != None", &[][..], "p().spare = None"),
        ("p().spare == None", &[0x42, 0][..], "p().spare is set"),
    ] {
        let parsed = ruff_python_parser::parse_expression(text).expect("Python");
        let test = node(&mut host, parsed.expr()).unwrap();
        let parameters = self::parameters(bytes);
        let mut evaluator = Evaluator::new(&bindings, &schema, &parameters, &pdk).unwrap();
        evaluator.require(&test, None);
        let messages: Vec<String> = evaluator
            .finish()
            .unwrap_err()
            .into_iter()
            .map(|d| d.message)
            .collect();
        assert_eq!(messages, [format!("this `require` fails, where {read}")]);
    }
}

#[test]
fn a_variant_of_another_block_is_refused() {
    let schema = schema();
    let parameters = parameters(&[]);
    let other = Pdk::new("ihp-sg13g2");
    assert_eq!(
        Evaluator::new(&[], &schema, &parameters, &other).err(),
        Some(Mismatch::Pdk {
            given: other.clone()
        })
    );
    let size = DynamicMessage::new_by_name(pool(), "ledare.MosfetSize").unwrap();
    assert_eq!(
        Evaluator::new(&[], &schema, &size, &Pdk::new("sky130A")).err(),
        Some(Mismatch::Parameters {
            given: "ledare.MosfetSize".to_string()
        })
    );
}

#[test]
fn print_writes_the_parentheses_that_precedence_needs_and_breaks_what_does_not_fit() {
    let mut host = TestHost::default();
    let parsed =
        ruff_python_parser::parse_expression("((a + 1) * 2) - (-a) if (not (b or c)) else d")
            .expect("Python");
    let formula = node(&mut host, parsed.expr()).unwrap();
    assert_eq!(
        print::text(&formula),
        "(a + 1) * 2 - -a if not (b or c) else d"
    );
    let page = print::Page {
        width: 30,
        step: "  ",
    };
    assert_eq!(
        print::lines(&formula, page, "", "x = ", ""),
        [
            "x = (",
            "  (a + 1) * 2 - -a",
            "  if not (b or c)",
            "  else d",
            ")"
        ]
    );
    assert_eq!(print::lines(&formula, page, "", "", ",").len(), 5);
    let parsed = ruff_python_parser::parse_expression("{\"b\": x, \"a\": y}[k]").expect("Python");
    let table = node(&mut host, parsed.expr()).unwrap();
    assert_eq!(print::text(&table), "{\"a\": y, \"b\": x}[k]");
    let narrow = print::Page {
        width: 20,
        step: "  ",
    };
    assert_eq!(
        print::lines(&table, page, "    ", "t = ", ","),
        ["    t = {\"a\": y, \"b\": x}[k],"]
    );
    assert_eq!(
        print::lines(&table, narrow, "    ", "t = ", ","),
        [
            "    t = {",
            "      \"a\": y,",
            "      \"b\": x,",
            "    }[k],"
        ]
    );
}

#[test]
fn strings_print_as_json_writes_them() {
    assert_eq!(
        print::quote("a\"b\\c\nd\u{1}é"),
        "\"a\\\"b\\\\c\\nd\\u0001é\""
    );
}

#[test]
fn diagnostics_render_at_their_place() {
    let text = "x = 1\ny = zz\n";
    let diagnostic = Diagnostic::new(Span::new(10, 12), "here");
    assert_eq!(
        diagnostic.render("f.stk", text),
        "f.stk:2:5: here\ny = zz\n    ^^\n"
    );
}

#[test]
fn diagnostics_of_variants_merge() {
    let a = Diagnostic::new(Span::new(1, 2), "a");
    let b = Diagnostic::new(Span::new(0, 1), "b");
    let merged = Diagnostic::merge(vec![
        a.clone().in_variant("one"),
        b.clone().in_variant("two"),
        a.clone().in_variant("two"),
    ]);
    assert_eq!(
        merged,
        [
            Diagnostic {
                variants: vec!["two".to_string()],
                ..b
            },
            Diagnostic {
                variants: vec!["one".to_string(), "two".to_string()],
                ..a
            },
        ]
    );
}

/// What `text` reads to as an argument that takes a net or a terminal of the
/// current scope: the reference, or its diagnostics' messages.
fn referenced(text: &str, checking: bool) -> String {
    let parsed = ruff_python_parser::parse_expression(text).unwrap();
    let mut host = TestHost::default();
    let wanted = Wanted {
        what: "`v`",
        kinds: &[Kind::Net, Kind::Terminal],
        reach: Reach::Local,
    };
    match reference(&mut host, parsed.expr(), wanted, checking) {
        Some(written) => {
            assert!(host.diagnostics.is_empty());
            let at = |span: Span| &text[span.start as usize..span.end as usize];
            assert_eq!(at(written.range), text);
            assert_eq!(at(written.name.range), format!("{:?}", written.name.value));
            written.reference().to_string()
        }
        None => {
            let messages: Vec<String> = host.diagnostics.into_iter().map(|d| d.message).collect();
            messages.join("; ")
        }
    }
}

#[test]
fn a_reference_is_its_kinds_word_around_a_name() {
    assert_eq!(referenced("net(\"tail\")", true), "net(\"tail\")");
    assert_eq!(referenced("term(\"M1.d\")", true), "term(\"M1.d\")");
}

#[test]
fn what_is_no_reference_is_refused_with_what_to_write() {
    for (text, why) in [
        (
            "\"M1.d\"",
            "`v` takes a net or a terminal, not a string: write `net(\"M1.d\")` or `term(\"M1.d\")`",
        ),
        (
            "[net(\"a\")]",
            "`v` takes a net or a terminal, not a list: write `net(\"tail\")` or `term(\"M1.d\")`",
        ),
        (
            "site(\"a\")",
            "`v` takes a net or a terminal, not another call: write `net(\"tail\")` or \
             `term(\"M1.d\")`",
        ),
        (
            "part(\"M1\")",
            "`v` takes a net or a terminal, and `part(\"M1\")` is a part",
        ),
        ("net()", "`net` takes one name, by position"),
        ("net(\"a\", \"b\")", "`net` takes one name, by position"),
        ("net(name = \"a\")", "`net` takes one name, by position"),
        (
            "term(\"M1\")",
            "`term(\"M1\")` names no terminal: a terminal is its device, a dot and its name, `M1.d`",
        ),
    ] {
        assert_eq!(referenced(text, true), why, "{text}");
    }
}

#[test]
fn a_formatter_reads_a_references_shape_alone() {
    assert_eq!(referenced("net(\"M 1\")", false), "net(\"M 1\")");
    // Its kind too, which a tree that holds the name alone would lose.
    assert_eq!(
        referenced("part(\"M1\")", false),
        "`v` takes a net or a terminal, and `part(\"M1\")` is a part"
    );
    assert_eq!(
        referenced("net(\"a\", \"b\")", false),
        "`net` takes one name, by position"
    );
}

formula_type!(
    /// A net.
    TestNet, String, |v| match v { Value::Str(s) => Some(s.clone()), _ => None },
    |e| e.reference = Some(Names { kind: Kind::Net, reach: Reach::Local }));

/// `text`, a formula at a position of type `T`, `` `nets` ``, of a front end
/// whose formulas choose among references where `references`: its canonical
/// text, or its diagnostics, each with the text that it is of. `bound` is a
/// formula bound above to `named`.
fn at_position<T: types::FormulaType>(
    text: &str,
    bound: Option<&str>,
    references: bool,
) -> Result<String, Vec<String>> {
    let schema = schema();
    let mut typer = Typer::new(&schema);
    let mut host = TestHost {
        references,
        ..TestHost::default()
    };
    let read = |host: &mut TestHost, text: &str| {
        let parsed = ruff_python_parser::parse_expression(text).expect("Python");
        node(host, &parsed.syntax().body)
    };
    if let Some(bound) = bound {
        let bound = read(&mut host, bound).expect("the formula bound above");
        typer.bind("named", &bound);
    }
    let found = read(&mut host, text);
    if let Some(found) = &found {
        typer.position::<T>(found, "`nets`");
    }
    let diagnostics: Vec<String> = host
        .diagnostics
        .into_iter()
        .chain(typer.take_diagnostics())
        .map(|d| {
            let of = &text[d.range.start as usize..d.range.end as usize];
            format!("{of}: {}", d.message)
        })
        .collect();
    if diagnostics.is_empty() {
        Ok(print::text(&found.expect("a formula")))
    } else {
        Err(diagnostics)
    }
}

#[test]
fn a_formula_chooses_among_references_of_its_positions_kind() {
    type Nets = types::List<TestNet>;
    for text in [
        "[net(\"inp\"), net(\"inn\")]",
        "[net(\"a\")] if p().doubled else [net(\"b\"), net(\"c\")]",
        "[] if p().doubled else [net(\"b\")]",
        "{\"gf180mcuD\": [net(\"vss\")], \"sky130A\": [net(\"vdd\")]}[pdk()]",
        "[net(\"M1.d\")]",
        "[]",
    ] {
        assert_eq!(at_position::<Nets>(text, None, true).as_deref(), Ok(text));
    }
    for text in [
        "net(\"vss\")",
        "net(\"vss\") if p().doubled else net(\"vdd\")",
    ] {
        assert_eq!(
            at_position::<TestNet>(text, None, true).as_deref(),
            Ok(text)
        );
    }
    let bound = Some("[net(\"a\")] if p().doubled else []");
    assert_eq!(
        at_position::<Nets>("named", bound, true).as_deref(),
        Ok("named")
    );
}

#[test]
fn a_reference_that_its_position_doesnt_take_is_refused_at_its_place() {
    type Nets = types::List<TestNet>;
    for (text, said) in [
        (
            "[\"inp\"]",
            "[\"inp\"]: a member of `nets` takes a net, not a string: write `net(\"inp\")`",
        ),
        // In a branch that the variant may not take.
        (
            "[net(\"a\")] if p().doubled else [part(\"M1\")]",
            "part(\"M1\"): a member of `nets` takes a net, and `part(\"M1\")` is a part",
        ),
        (
            "[net(\"a\")] if p().doubled else [\"b\"]",
            "[net(\"a\")] if p().doubled else [\"b\"]: a member of `nets` takes a net, not a \
             string: write `net(\"b\")`",
        ),
        (
            "[net(\"X1/tail\")]",
            "net(\"X1/tail\"): `net(\"X1/tail\")` names no net: `/` reaches inside a part, and \
             what stands here is of the scope that the file describes",
        ),
        (
            "[net(\"a\"), \"b\"]",
            "\"b\": a list holds references alone or strings alone, and this is a string",
        ),
        (
            "[net(\"a\") if p().doubled else net(\"b\")]",
            "net(\"a\") if p().doubled else net(\"b\"): a list in a formula holds string \
             literals or references: a list whose members differ by variant is `[...] if c else \
             [...]`",
        ),
        (
            "[net(p().crossing)]",
            "p().crossing: `net`'s name is a string literal",
        ),
        (
            "net(\"a\")",
            "net(\"a\"): `nets` is of type `List[TestNet]`, and this formula is of type `net`",
        ),
        (
            "[net(\"a\")] == [net(\"a\")]",
            "[net(\"a\")]: `==` compares no references, which a formula only chooses among",
        ),
    ] {
        assert_eq!(
            at_position::<Nets>(text, None, true),
            Err(vec![said.into()])
        );
    }
    // A format whose formulas give none refuses the call.
    assert_eq!(
        at_position::<TestNet>("net(\"a\")", None, false),
        Err(vec!["net(\"a\"): `net(...)` is no formula".into()])
    );
}
