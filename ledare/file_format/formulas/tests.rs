//! Tests of the schema, of the diagnostics, and of formulas read, typed,
//! evaluated and printed through the crate's API alone, on
//! formulas_test.proto's parameters. Stick's front end's tests and fixtures
//! test them in a stick diagram (ledare/layout/stick/frontend).

use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use ruff_python_ast::{Expr as Py, Stmt};
use ruff_text_size::Ranged;

use super::*;
use crate::read::{Host, node};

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
}

impl Host for TestHost {
    fn diagnostic(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    fn formula_name(&mut self, name: &str, _range: Span) {
        self.names.push(name.to_string());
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
    assert_eq!(root.field("pins"), Some(&Reading::Pins));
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
            "`p().spare` may be unset, and a `T?` has no fields: a formula reads the fields of a \
             message marked LEGACY_REQUIRED only",
            "`p().ratio` is a `double`, which a formula can't read",
        ]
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
