//! Tests of the schema, of reading and of printing, on stick_test.proto's
//! parameters. Each rule of reading's diagnostic is fixtures_test's, in
//! fixtures_golden.txt.

use super::*;
use crate::schema::Reading;

fn schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    let pdks = [Pdk::new("sky130A"), Pdk::new("gf180mcuD")];
    Schema::new(&pool, "ledare.stick_test.StickTestParameters", &pdks).unwrap()
}

/// A file of `formulas` and a layout of one frame whose statements are
/// `statements`.
fn file(formulas: &str, statements: &str) -> String {
    let blank = if formulas.is_empty() { "" } else { "\n" };
    format!(
        "{formulas}{blank}layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\"),
                right_end(top),
            ],
            rows = [
                top := rail(\"vss\", vss),
            ],
        ),
    ],
    statements = [
{statements}    ],
)
"
    )
}

fn messages(text: &str) -> Vec<String> {
    match read(text, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// The Debug text of `document` without its text ranges.
fn without_ranges(document: &Document) -> String {
    let text = format!("{document:?}");
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '@' && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
            while chars
                .peek()
                .is_some_and(|c| c.is_ascii_digit() || *c == '.')
            {
                chars.next();
            }
        } else {
            out.push(c);
        }
    }
    out
}

#[test]
fn schema_reads_each_kind_of_field() {
    let schema = schema();
    assert_eq!(schema.parameters(), "ledare.stick_test.StickTestParameters");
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
    let runfiles = runfiles::Runfiles::create().unwrap();
    let path = runfiles
        .rlocation(std::env::var("STICK_TEST_DESCRIPTORS").unwrap())
        .unwrap();
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    assert!(Schema::new(&pool, "ledare.stick_test.Missing", &[Pdk::new("sky130A")]).is_err());
    assert!(Schema::new(&pool, "ledare.stick_test.StickTestParameters", &[]).is_err());
}

#[test]
fn formulas_type() {
    let typed = [
        "x = p().count + 1 > 0\n",
        "x = p().unit.fingers * p().unit.multiplier % 2 == 1\n",
        "x = p().crossing == \"four_tracks\"\n",
        "x = {\"four_tracks\": 1, \"three_levels\": 2}[p().crossing] > 0\n",
        "x = pdk() == \"sky130A\" or p().doubled\n",
        "x = not p().doubled and -p().gap < 0\n",
        "x = p().label == \"a\"\n",
        "x = p().width == None\n",
    ];
    for formulas in typed {
        let text = file(formulas, "        require(x, why = \"w\"),\n");
        assert_eq!(messages(&text), Vec::<String>::new(), "{formulas}");
    }
}

#[test]
fn a_test_of_none_narrows() {
    let narrowed = [
        "p().width == None or p().width > 0",
        "p().width != None and p().width > 0",
        "not (p().width == None) and p().width > 0",
        "p().width > 0 if p().width != None else True",
        "True if p().width == None else p().width > 0",
    ];
    for test in narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text), Vec::<String>::new(), "{test}");
    }
    let not_narrowed = [
        "p().width == None and p().width > 0",
        "p().width > 0 or p().width == None",
        "p().width != None or p().width > 0",
    ];
    for test in not_narrowed {
        let text = file("", &format!("        require({test}, why = \"w\"),\n"));
        assert_eq!(messages(&text).len(), 1, "{test}");
    }
}

#[test]
fn print_reads_back_to_the_same_document() {
    let text = file(
        "a = p().count\nb = (a + 1) * 2 - -a\n",
        "        require(b > 0 and (a == 1 or not p().doubled), why = \"w\"),\n",
    );
    let schema = schema();
    let document = read(&text, &schema).unwrap();
    let printed = print(&document);
    assert_eq!(printed, text);
    assert_eq!(
        without_ranges(&read(&printed, &schema).unwrap()),
        without_ranges(&document)
    );
}

#[test]
fn print_writes_the_canonical_text() {
    let text = "layout(frames=[frame(columns=[left_end(top), vss:=column('vss', \
                to=['top','bottom']), right_end(top)], rows=[top:=rail('vss', via(vss))], \
                straps=[], symmetry=[mirror_x(columns={vss: vss})])])";
    let expected = "layout(
    frames = [
        frame(
            columns = [
                left_end(top),
                vss := column(\"vss\", to = [\"top\", \"bottom\"]),
                right_end(top),
            ],
            rows = [
                top := rail(\"vss\", vss),
            ],
            symmetry = [
                mirror_x(columns = {vss: vss}),
            ],
        ),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    assert_eq!(print(&document), expected);
    assert_eq!(format(text).unwrap(), expected);
}

#[test]
fn print_breaks_what_does_not_fit() {
    let long = "x".repeat(60);
    let text = file(
        &format!(
            "{long} = p().count == 1 and p().doubled and p().gap > 2 and p().unit.fingers > 1\n"
        ),
        &format!("        require({long}, why = \"w\"),\n"),
    );
    let printed = print(&read(&text, &schema()).unwrap());
    assert!(printed.starts_with(&format!(
        "{long} = (\n    p().count == 1\n    and p().doubled\n    and p().gap > 2\n    and \
         p().unit.fingers > 1\n)\n"
    )));
}

#[test]
fn strings_print_as_json_writes_them() {
    assert_eq!(
        print::quote("a\"b\\c\nd\u{1}é"),
        "\"a\\\"b\\\\c\\nd\\u0001é\""
    );
}

#[test]
fn escapes_read_as_python_reads_them() {
    let text = file(
        "",
        "        require(True, why = \"\\ufffd \\u00e9 \\\\ud800\"),\n        \
         require(True, why = r\"\\ud800\"),\n",
    );
    let document = read(&text, &schema()).unwrap();
    let why: Vec<&str> = document
        .layout
        .statements
        .iter()
        .map(|statement| statement.entry.why.as_ref().unwrap().value.as_str())
        .collect();
    assert_eq!(why, ["\u{fffd} \u{e9} \\ud800", "\\ud800"]);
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
