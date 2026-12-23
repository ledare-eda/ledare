// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of reading, typing and printing, on format_test.proto's
//! parameters. Each rule of reading's diagnostic is fixtures_test's, in
//! fixtures_golden.commented.txt; the words' test is words_tests.rs.

use std::sync::Arc;

use schematic_words::{DefaultValue, Keyword};

use super::*;

const PARAMETERS: &str = "ledare.schematic_format_test.FormatTestParameters";

#[test]
fn an_identifier_that_normalizes_to_another_is_refused_in_both_modes() {
    let messages_of = |found: Result<String, Vec<Diagnostic>>| -> Vec<String> {
        found
            .unwrap_err()
            .into_iter()
            .map(|diagnostic| diagnostic.message)
            .collect()
    };
    // A binding and a name that read as one of Python's own words, which
    // the printer would write as no name: `if = ...`.
    let text = file(
        "ｉｆ = p().fingers\n",
        "nmos(\"core\", w = 1000, l = ｉｆ, at = (10, 10))",
        "",
        "",
    );
    let reserved = "`ｉｆ` reads as `if`, one of Python's own words, which no name can be: name it \
                    otherwise";
    assert_eq!(messages(&text), [reserved, reserved]);
    assert_eq!(messages_of(format(&text)), [reserved, reserved]);
    // A word, a keyword and a field that read as another name.
    let text = file(
        "",
        "ｎｍｏｓ(\"core\", ｗ = 1000, l = 500, multiplier = p().ｃｏｐｉｅｓ, at = (10, 10))",
        "",
        "",
    );
    let expected = [
        "`ｎｍｏｓ` reads as `nmos`, another name: write `nmos`",
        "`ｗ` reads as `w`, another name: write `w`",
        "`ｃｏｐｉｅｓ` reads as `copies`, another name: write `copies`",
    ];
    assert_eq!(messages(&text), expected);
    assert_eq!(messages_of(format(&text)), expected);
}

#[test]
fn the_file_comment_round_trips_above_the_formulas() {
    let body = file(
        "width = p().width\n",
        "nmos(\"core\", w = width, l = 500, at = (10, 10))",
        "",
        "",
    );
    let text = format!("#Café design\r\n#\r\n# Reference schematic\r\n{body}");
    let document = read(&text, &schema()).unwrap();
    assert_eq!(
        document.file_comment,
        ["Café design", "", "Reference schematic"]
    );
    let expected = format!(
        "# Café design\n#\n# Reference schematic\n\n{}",
        format(&body).unwrap()
    );
    assert_eq!(print(&document), expected);
    assert_eq!(format(&text), Ok(expected.clone()));
    assert_eq!(format(&expected), Ok(expected));
}

#[test]
fn the_formatter_refuses_a_canonical_text_that_reads_back_otherwise() {
    let text = file(
        "",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        "",
        "",
    );
    let document = read::read_shape(&text).unwrap();
    assert_eq!(verified(&document, text.clone()), Ok(text.clone()));
    let refused = |printed: String| -> String {
        let diagnostics = verified(&document, printed).unwrap_err();
        assert_eq!(diagnostics.len(), 1);
        diagnostics[0].message.clone()
    };
    assert_eq!(
        refused(text.replace("p().input", "p().load")),
        "its canonical text reads back to another document, so it is left as it is: a fault of \
         the format's printer"
    );
    assert!(
        refused(text.replace("schematic(", "schematic(("))
            .starts_with("its canonical text doesn't read at 1:"),
    );
}

/// A file of the one port `port` and the one intent `intent`, which the
/// formatter reads for its shape alone.
fn shape(port: &str, intent: &str) -> String {
    format!("schematic(ports = [{port}], parts = {{}}, intents = [{intent}])\n")
}

/// What the keyword `keyword` of a word's table writes where it isn't its
/// default.
fn other_than_default(keyword: &Keyword) -> String {
    match (keyword.name, keyword.default) {
        (_, Some(DefaultValue::Bool(value))) => (if value { "False" } else { "True" }).into(),
        ("complement", Some(DefaultValue::Unset)) => "port(\"clkb\")".into(),
        ("electrical", Some(DefaultValue::Unset)) => "[]".into(),
        ("exclude_capacitances", Some(DefaultValue::Empty)) => "[(net(\"a\"), net(\"b\"))]".into(),
        ("nets", Some(DefaultValue::Empty)) => "[net(\"a\")]".into(),
        (_, Some(DefaultValue::Empty)) => "[\"a\"]".into(),
        (name, default) => panic!("no value of `{name}` but {default:?} for the test"),
    }
}

/// Holds the literal keywords of the call `word(args` to the table's
/// `keywords`: each left out is read as its default written, which the
/// printer leaves out, and a value other than its default is printed.
fn holds_to_the_table(file: impl Fn(&str) -> String, call: &str, keywords: &[Keyword]) {
    let left_out = file(&format!("{call})"));
    let erased = |text: &str| read::read_shape(text).unwrap().erased();
    for keyword in keywords {
        let Some(default) = keyword.default else {
            continue;
        };
        let written = file(&format!(
            "{call}, {} = {})",
            keyword.name,
            default.written()
        ));
        assert_eq!(erased(&written), erased(&left_out), "{written}");
        assert_eq!(
            format(&written).unwrap(),
            format(&left_out).unwrap(),
            "{written}"
        );
        let other = format!("{} = {}", keyword.name, other_than_default(keyword));
        let given = file(&format!("{call}, {other})"));
        assert_ne!(erased(&given), erased(&left_out), "{given}");
        assert!(format(&given).unwrap().contains(&other), "{given}");
    }
}

#[test]
fn literal_keywords_left_out_are_their_tables_defaults_and_print_so() {
    for port in schematic_words::PORT_WORDS.iter() {
        holds_to_the_table(
            |call| shape(call, "parasitic_symmetry()"),
            &format!("{}(\"clk\"", port.word),
            port.keywords(),
        );
    }
    let symmetry = &schematic_words::PARASITIC_SYMMETRY;
    holds_to_the_table(
        |call| shape("inp(\"a\")", &call.replacen("(, ", "(", 1)),
        "parasitic_symmetry(",
        symmetry.keywords,
    );
    for preset in schematic_words::PresetWord::ALL {
        let word = preset.word();
        holds_to_the_table(
            |call| shape("inp(\"a\")", call),
            &format!("{}([part(\"M1\")]", word.word),
            word.keywords,
        );
    }
    holds_to_the_table(
        |call| shape("inp(\"a\")", call),
        "preset_match([part(\"M1\")], level = \"minimal\"",
        schematic_words::PresetWord::PreciseMatch.word().keywords,
    );
}

fn schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FORMAT_TEST_DESCRIPTORS").expect("FORMAT_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("the descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    Schema::new(Arc::new(pool), PARAMETERS).unwrap()
}

/// A file of `formulas`, and a schematic of two ports and one part, `M1`,
/// whose call is `part`, with `intents` and `requires` where they aren't
/// empty.
fn file(formulas: &str, part: &str, intents: &str, requires: &str) -> String {
    let blank = if formulas.is_empty() { "" } else { "\n" };
    let mut text = format!(
        "{formulas}{blank}schematic(
    ports = [
        inp(\"a\"),
        ground(\"vss\"),
    ],
    parts = {{
        \"M1\": {part},
    }},
    labels = [
        label(net(\"a\"), at = term(\"M1.g\")),
        label(net(\"vss\"), at = term(\"M1.b\")),
    ],
"
    );
    if !intents.is_empty() {
        text.push_str(&format!("    intents = [\n{intents}    ],\n"));
    }
    if !requires.is_empty() {
        text.push_str(&format!("    requires = [\n{requires}    ],\n"));
    }
    text.push_str(")\n");
    text
}

fn messages(text: &str) -> Vec<String> {
    match read(text, &schema()) {
        Ok(_) => Vec::new(),
        Err(diagnostics) => diagnostics.into_iter().map(|d| d.message).collect(),
    }
}

/// `document` without its text ranges.
fn without_ranges(document: &Document) -> Document {
    document.erased()
}

#[test]
fn schema_refuses_an_unknown_message() {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("FORMAT_TEST_DESCRIPTORS").unwrap();
    let pool = DescriptorPool::decode(&std::fs::read(runfiles.rlocation(&path).unwrap()).unwrap())
        .unwrap();
    assert!(Schema::new(Arc::new(pool), "ledare.schematic_format_test.Missing").is_err());
    assert_eq!(schema().parameters(), PARAMETERS);
}

#[test]
fn each_size_takes_a_formula_of_its_type() {
    let typed = [
        "nmos(\"core\", w = p().width, l = p().length, fingers = p().fingers, multiplier = 2, at = (10, 10))",
        "nmos(\"core\", w = p().width * 2 // 3, l = 180, at = (10, 10))",
        "nmos(\"core\", w = wide if p().doubled else 1000, l = p().length, at = (10, 10))",
        "nmos(\"core\", w = {\"four_tracks\": 2000, \"three_levels\": 1000}[p().crossing], l = 500, at = (10, 10))",
        "resistor(\"poly_high\", l = p().length, w = p().resistor_width, at = (10, 10))",
        "resistor(\"poly_high\", l = p().length, w = None, at = (10, 10))",
        "capacitor(\"mim\", w = p().width, l = p().length, multiplier = p().copies, at = (10, 10))",
        "diode(\"ndiode\", w = p().width, l = p().length, at = (10, 10))",
    ];
    for part in typed {
        let formulas = if part.contains("wide") {
            "wide = p().width * 2\n"
        } else {
            ""
        };
        let text = file(formulas, part, "", "");
        assert_eq!(messages(&text), Vec::<String>::new(), "{part}");
    }
    let refused = [
        (
            "nmos(\"core\", w = p().resistor_width, l = 180, at = (10, 10))",
            "`nmos`'s `w` is of type `Int`, and this formula is of type `Int?`",
        ),
        (
            "nmos(\"core\", w = p().label, l = 180, at = (10, 10))",
            "`nmos`'s `w` is of type `Int`, and this formula is of type `Str`",
        ),
        (
            "capacitor(\"mim\", w = 1000, l = 1000, multiplier = p().doubled, at = (10, 10))",
            "`capacitor`'s `multiplier` is of type `Int`, and this formula is of type `Bool`",
        ),
    ];
    for (part, message) in refused {
        let text = file("", part, "", "");
        assert_eq!(messages(&text), [message], "{part}");
    }
}

#[test]
fn a_level_is_a_formula_of_the_levels_names() {
    let typed = [
        "level = p().matching",
        "level = \"precise\"",
        "level = \"moderate\" if p().doubled else \"minimal\"",
        "level = {\"four_tracks\": \"precise\", \"three_levels\": \"minimal\"}[p().crossing]",
    ];
    for level in typed {
        let intents = format!("        preset_match([part(\"M1\")], {level}),\n");
        let text = file(
            "",
            "nmos(\"core\", size = p().input, at = (10, 10))",
            &intents,
            "",
        );
        assert_eq!(messages(&text), Vec::<String>::new(), "{level}");
    }
    let refused = [
        "level = \"precis\"",
        "level = p().label",
        "level = p().crossing",
        "level = 3",
    ];
    for level in refused {
        let intents = format!("        preset_match([part(\"M1\")], {level}),\n");
        let text = file(
            "",
            "nmos(\"core\", size = p().input, at = (10, 10))",
            &intents,
            "",
        );
        let found = messages(&text);
        assert_eq!(found.len(), 1, "{level}: {found:?}");
        assert!(
            found[0].starts_with("`preset_match`'s `level` is of type `Level`"),
            "{level}: {found:?}"
        );
    }
}

#[test]
fn a_path_reads_a_required_message_of_its_type() {
    for part in [
        "nmos(\"core\", size = p().input, at = (10, 10))",
        "pmos(\"core\", size = p().leg.size, at = (10, 10))",
    ] {
        let text = file("", part, "", "");
        assert_eq!(messages(&text), Vec::<String>::new(), "{part}");
    }
    let intents = "        dummy_switch(part(\"M1\"), switch = part(\"M1\"), node = net(\"a\"), ratio = p().leg.ratio),\n";
    let text = file(
        "",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        intents,
        "",
    );
    assert_eq!(messages(&text), Vec::<String>::new());
    let refused = [
        (
            "nmos(\"core\", size = p().spare, at = (10, 10))",
            "`p().spare` may be unset, and `size` reads a `ledare.MosfetSize` that is set: one \
             marked LEGACY_REQUIRED, or one that its entry's `when` says is set, a switch \
             `p().spare != None`",
        ),
        (
            "nmos(\"core\", size = p().optional_leg.size, at = (10, 10))",
            "`p().optional_leg` may be unset, and a path reads a field of it only where its \
             entry's `when` says that it is set: a switch `p().optional_leg != None`",
        ),
        (
            "nmos(\"core\", size = p().width, at = (10, 10))",
            "`size` takes a path to a `ledare.MosfetSize` of `p()`, and `p().width` is a \
             `ledare.Length`",
        ),
        (
            "nmos(\"core\", size = p().fingers.w, at = (10, 10))",
            "`p().fingers` is an `int32`, which has no fields",
        ),
        (
            "nmos(\"core\", size = p().inputs, at = (10, 10))",
            "`p()`, a `ledare.schematic_format_test.FormatTestParameters`, has no field `inputs`",
        ),
    ];
    for (part, message) in refused {
        let text = file("", part, "", "");
        assert_eq!(messages(&text), [message], "{part}");
    }
}

#[test]
fn an_entrys_when_narrows_what_the_entry_reads() {
    const LEG: &str = "leg = p().optional_leg != None\n";
    const NO_LEG: &str = "no_leg = p().optional_leg == None\n";
    const SPARE: &str = "spare = p().spare != None\n";
    const WIDE: &str = "wide = p().width > 1000\n";
    // Where its `when` says that a message is set, by a switch's test of
    // it, under `not` or beside another switch, a part reads through it, a
    // formula, a size's path and a ratio's, or reads it by its path.
    let leg_and_wide = format!("{LEG}{WIDE}");
    let typed = [
        (
            LEG,
            "nmos(\"core\", w = p().optional_leg.length, l = 500, at = (10, 10), when = leg)",
        ),
        (
            leg_and_wide.as_str(),
            "nmos(\"core\", size = p().optional_leg.size, at = (10, 10), when = wide and leg)",
        ),
        (
            NO_LEG,
            "nmos(\"core\", size = p().optional_leg.size, at = (10, 10), when = not no_leg)",
        ),
        (
            LEG,
            "nmos(\"core\", size = dummy_switch_size(p().input, p().optional_leg.ratio), at = (10, 10), when = leg)",
        ),
        (
            SPARE,
            "nmos(\"core\", size = p().spare, at = (10, 10), when = spare)",
        ),
    ];
    for (formulas, part) in typed {
        let text = file(formulas, part, "", "");
        assert_eq!(messages(&text), Vec::<String>::new(), "{part}");
    }
    let intents = "        dummy_switch(part(\"M1\"), switch = part(\"M1\"), node = net(\"a\"), \
                   ratio = p().optional_leg.ratio, when = leg),\n";
    let text = file(
        LEG,
        "nmos(\"core\", size = p().input, at = (10, 10))",
        intents,
        "",
    );
    assert_eq!(messages(&text), Vec::<String>::new());
    // Where it doesn't, or says that it is unset, it doesn't; nor does
    // another entry's `when`.
    let through = "`p().optional_leg` may be unset, and a path reads a field of it only where \
                   its entry's `when` says that it is set: a switch `p().optional_leg != None`";
    let refused = [
        (
            NO_LEG,
            "nmos(\"core\", size = p().optional_leg.size, at = (10, 10), when = no_leg)",
            through,
        ),
        (
            LEG,
            "nmos(\"core\", size = p().optional_leg.size, at = (10, 10), when = not leg)",
            through,
        ),
        (
            WIDE,
            "nmos(\"core\", w = p().optional_leg.length, l = 500, at = (10, 10), when = wide)",
            "`p().optional_leg` may be unset, and a `T?` has no fields: a formula reads a field \
             of it where a test says that it is set, as on the right of \
             `p().optional_leg != None and ...`",
        ),
    ];
    for (formulas, part, message) in refused {
        let text = file(formulas, part, "", "");
        assert_eq!(messages(&text), [message], "{part}");
    }
    let intents = "        dummy_switch(part(\"M1\"), switch = part(\"M1\"), node = net(\"a\"), \
                   ratio = p().optional_leg.ratio),\n";
    let text = file(
        LEG,
        "nmos(\"core\", size = p().optional_leg.size, at = (10, 10), when = leg)",
        intents,
        "",
    );
    assert_eq!(
        messages(&text),
        [
            "`p().optional_leg` may be unset, and a path reads a field of it only where its \
          entry's `when` says that it is set: a switch `p().optional_leg != None`"
        ]
    );
    // A `require` takes no `when`, and a test of its own narrows it.
    let requires = "        require(p().optional_leg == None or p().optional_leg.length > 0, \
                    why = \"a positive length\"),\n";
    let text = file(
        "",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        "",
        requires,
    );
    assert_eq!(messages(&text), Vec::<String>::new());
}

#[test]
fn a_require_is_a_test_of_bool_and_its_why() {
    let requires = "        require(p().width % p().fingers == 0, why = \"whole fingers\"),\n";
    let text = file(
        "",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        "",
        requires,
    );
    assert_eq!(messages(&text), Vec::<String>::new());
    let requires = "        require(p().width, why = \"a width\"),\n";
    let text = file(
        "",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        "",
        requires,
    );
    assert_eq!(
        messages(&text),
        ["`require`'s test is of type `Bool`, and this formula is of type `Int`"]
    );
}

#[test]
fn print_reads_back_to_the_same_document() {
    let intents = "        mirrored(part(\"M1\"), part(\"M1\")),\n        preset_match([part(\"M1\")], level = p().matching),\n";
    let requires = "        require(n > 0 and (n == 1 or not p().doubled), why = \"w\"),\n";
    let text = file(
        "n = p().fingers\nm = (n + 1) * 2 - -n\n",
        "nmos(\"core\", w = p().width, l = p().length, multiplier = m, at = (10, 10))",
        intents,
        requires,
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
    let text = "schematic(parts={'M1': nmos('core', size=p().input, \
                at=(10, 10), flip=False, turn=0, doc=\"One side.\")}, \
                labels=[label(net('a'), at=term('M1.g'), side=None), \
                label(net('vss'), at=term('M1.b'))], \
                wires=[], \
                ports=[inp('a', no_connect=False), ground('vss')], \
                intents=[parasitic_symmetry(capacitance=True, resistance=False), \
                minimal_match([part('M1')], electrical=None, without=[])], requires=[], \
                doc='The pair.')";
    let expected = "schematic(
    ports = [
        inp(\"a\"),
        ground(\"vss\"),
    ],
    parts = {
        \"M1\": nmos(\"core\", size = p().input, at = (10, 10), doc = \"One side.\"),
    },
    labels = [
        label(net(\"a\"), at = term(\"M1.g\")),
        label(net(\"vss\"), at = term(\"M1.b\")),
    ],
    intents = [
        parasitic_symmetry(resistance = False),
        minimal_match([part(\"M1\")]),
    ],
    doc = \"The pair.\",
)
";
    let schema = schema();
    assert_eq!(print(&read(text, &schema).unwrap()), expected);
    assert_eq!(format(text).unwrap(), expected);
}

#[test]
fn a_long_doc_is_a_block_and_a_paragraph_break_breaks_its_call() {
    let long = "The input pair, whose gates are the inputs and whose drains the load's, with its \
                tail below it, which the bias sets.";
    let part = format!(
        "nmos(\"core\", size = p().input, at = (10, 10), doc = {:?})",
        long
    );
    let text = file("", &part, "", "");
    let printed = print(&read(&text, &schema()).unwrap());
    assert!(
        printed.contains(
            "        \"M1\": nmos(
            \"core\",
            size = p().input,
            at = (10, 10),
            doc = \"\"\"
                The input pair, whose gates are the inputs and whose drains the load's, with its
                tail below it, which the bias sets.
            \"\"\",
        ),"
        ),
        "{printed}"
    );
    let part = "nmos(\"core\", size = p().input, at = (10, 10), doc = \"One.\\n\\nTwo.\")";
    let printed = print(&read(&file("", part, "", ""), &schema()).unwrap());
    assert!(
        printed
            .contains("            doc = \"\"\"\n                One.\n\n                Two.\n"),
        "{printed}"
    );
    // Prose whose whitespace is exact stays a string, however long.
    let exact = format!("{long}  {long}");
    let part = format!(
        "nmos(\"core\", size = p().input, at = (10, 10), doc = {:?})",
        exact
    );
    let printed = print(&read(&file("", &part, "", ""), &schema()).unwrap());
    assert!(
        printed.contains(&format!("doc = {:?},", exact)),
        "{printed}"
    );
}

#[test]
fn the_formatter_reads_a_shape_without_binding_or_typing() {
    // Names bound nowhere, a formula of the wrong type, a path to no field
    // and a name of no form: the formatter prints them as they are.
    let text = file(
        "",
        "nmos(\"core\", w = nowhere, l = p().label, multiplier = p().no.such, at = (10, 10))",
        "        symmetric(part(\"M1\"), part(\"3x\")),\n",
        "",
    );
    assert!(read(&text, &schema()).is_err());
    assert_eq!(format(&text).unwrap(), text);
}

#[test]
fn the_formatter_refuses_a_reference_of_another_kind() {
    // Printed, each would have become the kind that its argument takes.
    let text = |wire: &str, label: &str, intent: &str| {
        format!(
            "schematic(ports = [inp(\"a\")], parts = {{}}, wires = [wire({wire})], labels = \
             [label({label})], intents = [{intent}])\n"
        )
    };
    let wire = "net(\"a\"), [port(\"a\"), term(\"M1.g\")]";
    let label = "net(\"vdd\"), at = term(\"M1.s\")";
    let intent = "sensitive(net(\"a\"))";
    assert!(format(&text(wire, label, intent)).is_ok());
    for (text, why) in [
        (
            text("port(\"a\"), [port(\"a\"), term(\"M1.g\")]", label, intent),
            "`wire`'s `net` takes a net, and `port(\"a\")` is a port of the block",
        ),
        (
            text(wire, "net(\"vdd\"), at = net(\"M1.s\")", intent),
            "`label`'s `at` takes a terminal or a port of a part, and `net(\"M1.s\")` is a net",
        ),
        (
            text(wire, label, "sensitive(term(\"M3.d\"))"),
            "`sensitive`'s `net` takes a net, and `term(\"M3.d\")` is a terminal",
        ),
    ] {
        let refused = format(&text).unwrap_err();
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert_eq!(refused[0].message, why);
    }
}

#[test]
fn print_intent_prints_an_intent_as_its_file_does() {
    let intents = "        sensitive(net(\"a\"), doc = \"Its input, which a comparator reads.\"),\n        \
                   precise_match(\n            [part(\"M1\")],\n            when = spare,\n            \
                   doc = \"\"\"\n                The input pair precise, as a comparator's is; a \
                   reason long enough that the printer breaks the call over lines.\n            \
                   \"\"\",\n        ),\n";
    let text = file(
        "spare = p().spare != None\n",
        "nmos(\"core\", size = p().input, at = (10, 10))",
        intents,
        "",
    );
    let document = read(&text, &schema()).unwrap();
    let printed: Vec<String> = document
        .schematic
        .intents
        .iter()
        .map(print_intent)
        .collect();
    assert_eq!(
        printed[0],
        "sensitive(net(\"a\"), doc = \"Its input, which a comparator reads.\")"
    );
    assert!(print(&document).contains(&format!("        {},\n", printed[0])));
    // A long one is broken as `print` breaks it, from the first column, its
    // prose wrapped to the width from there.
    assert!(
        printed[1].starts_with(
            "precise_match(\n    [part(\"M1\")],\n    when = spare,\n    doc = \"\"\"\n"
        )
    );
    assert!(printed[1].ends_with("    \"\"\",\n)"));
    // Without its doc, as an interactive view shows it beside its reason.
    let mut bare = document.schematic.intents[1].clone();
    bare.doc = None;
    assert_eq!(
        print_intent(&bare),
        "precise_match([part(\"M1\")], when = spare)"
    );
}

#[test]
fn port_groups_format_idempotently_with_short_groups_multi_member_groups_and_comments() {
    let schema = schema();
    let text = concat!(
        "# File comment above grouped schematic.\n",
        "\n",
        "schematic(\n",
        "    ports = [\n",
        "        bias(\"ibias\", at = (8, 4)),\n",
        "        port_group(\"solo\", [inp(\"s0\", at = (4, 4))]),\n",
        "        port_group(\n",
        "            \"outputs\",\n",
        "            [\n",
        "                out(\"outa\", at = (16, 4)),\n",
        "                out(\"outb\", at = (24, 4)),\n",
        "                out(\"outc\", at = (32, 4)),\n",
        "                out(\"outd\", at = (40, 4)),\n",
        "            ],\n",
        "            doc = \"Four current mirror outputs.\",\n",
        "        ),\n",
        "        ground(\"vss\"),\n",
        "    ],\n",
        "    parts = {\n",
        "        \"M1\": nmos(\"core\", w = 1000, l = 500, at = (10, 10)),\n",
        "    },\n",
        ")\n",
    );
    let doc = read(text, &schema).expect("grouped schematic reads");
    assert_eq!(print(&doc), text);
    assert_eq!(format(text).unwrap(), text);
    // Formatting an untidy single-line input produces the exact same canonical text.
    let untidy = concat!(
        "#File comment above grouped schematic.\n",
        "schematic(ports=[bias('ibias', at=(8, 4)), ",
        "port_group('solo', [inp('s0', at=(4, 4))]), ",
        "port_group('outputs', [out('outa', at=(16, 4)), out('outb', at=(24, 4)), ",
        "out('outc', at=(32, 4)), out('outd', at=(40, 4))], doc='Four current mirror outputs.'), ",
        "ground('vss')], parts={'M1': nmos('core', w=1000, l=500, at=(10, 10))})\n",
    );
    let formatted = format(untidy).expect("untidy grouped schematic formats");
    assert_eq!(formatted, text);
    assert_eq!(format(&formatted).unwrap(), text);
}

#[test]
fn port_group_refusals_report_clear_diagnostics_and_locations() {
    let schema = schema();
    let errs = |ports: &str| -> Vec<String> {
        let text = format!("schematic(\n    ports = [\n{ports}    ],\n    parts = {{}},\n)\n");
        read(&text, &schema)
            .unwrap_err()
            .into_iter()
            .map(|d| {
                d.render("test.schi", &text)
                    .lines()
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect()
    };

    // Empty group.
    assert_eq!(
        errs("        port_group(\"empty\", []),\n"),
        [
            "test.schi:3:29: port group `empty` has no ports: a port group must contain at least \
             one port"
        ]
    );
    // Nested group.
    assert_eq!(
        errs("        port_group(\"outer\", [port_group(\"inner\", [inp(\"a\")])]),\n"),
        ["test.schi:3:30: `port_group` can't contain another `port_group`"]
    );
    // Unrelated word inside a port group gets the standard position refusal without nesting noise.
    assert_eq!(
        errs("        port_group(\"g\", [nmos(\"core\", w = 1000, l = 500)]),\n"),
        [
            "test.schi:3:26: `nmos(...)` can't stand here: `port_group` takes a port's word \
             (`inp(...)`, `out(...)`, `inout(...)`, `supply(...)`, `ground(...)`, `bias(...)` or \
             `clock(...)`)"
        ]
    );
    // Adjacent duplicate group names report both locations.
    assert_eq!(
        errs(
            "        port_group(\"g\", [inp(\"a\")]),\n        \
             port_group(\"g\", [inp(\"b\")]),\n"
        ),
        ["test.schi:4:9: the port group `g` is stated twice, first at line 3"]
    );
    // Separated duplicate group names report both locations.
    assert_eq!(
        errs(
            "        port_group(\"g\", [inp(\"a\")]),\n        \
             ground(\"vss\"),\n        \
             port_group(\"g\", [inp(\"b\")]),\n"
        ),
        ["test.schi:5:9: the port group `g` is stated twice, first at line 3"]
    );
    // Duplicate port name across a group and an ungrouped port reports both locations.
    assert_eq!(
        errs(
            "        inp(\"a\"),\n        \
             port_group(\"g\", [inp(\"a\")]),\n"
        ),
        ["test.schi:4:26: the port `a` is stated twice, first at line 3"]
    );
    // Duplicate port name across two groups reports both locations.
    assert_eq!(
        errs(
            "        port_group(\"g1\", [inp(\"a\")]),\n        \
             port_group(\"g2\", [inp(\"a\")]),\n"
        ),
        ["test.schi:4:27: the port `a` is stated twice, first at line 3"]
    );
    // Invalid port group name.
    assert_eq!(
        errs("        port_group(\"1bad\", [inp(\"a\")]),\n"),
        [
            "test.schi:3:20: `1bad` is no port group's name: a letter or `_`, then letters, \
             digits and `_`"
        ]
    );
    // `when` is refused on port_group.
    let with_when = "on = p().doubled\n\nschematic(\n    ports = [\n        \
                     port_group(\"g\", [inp(\"a\")], when = on),\n    ],\n    parts = {},\n)\n";
    let when_err = read(with_when, &schema).unwrap_err();
    assert!(
        when_err
            .iter()
            .any(|d| d.message.contains("a port group takes no `when`")),
        "{when_err:?}"
    );
    // Non-list ports argument.
    assert_eq!(
        errs("        port_group(\"g\", inp(\"a\")),\n"),
        ["test.schi:3:25: `port_group`'s `ports` is a list of ports, `[...]`"]
    );
}

#[test]
fn differential_pair_reads_formats_and_round_trips() {
    let intents = "        differential_pair(part(\"M1\"), part(\"M2\")),\n";
    let text = file(
        "",
        "nmos(\"core\", w = p().width, l = p().length, at = (10, 10))",
        intents,
        "",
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
