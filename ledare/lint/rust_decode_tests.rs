// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that Ledare's Rust decodes through `build_decode`: each form that
//! reads with buffa's own limits is refused, in code and in a macro's
//! arguments, each that reads as the build does is let through, and neither a
//! comment, a string, a test's code nor a file of tests is read.

use std::path::Path;

use super::{Refusal, is_test_file, refusals};

fn found_in(path: &str, source: &str) -> Vec<Refusal> {
    refusals(Path::new(path), source)
}

fn found(source: &str) -> Vec<Refusal> {
    found_in("ledare/x/x.rs", source)
}

/// The one refusal of `source`, which the test fails without.
fn one(source: &str) -> Refusal {
    let mut all = found(source);
    assert_eq!(all.len(), 1, "{source}: {all:?}");
    all.remove(0)
}

#[test]
fn a_message_types_own_decode() {
    let refusal = one("fn f(b: &[u8]) { let p = Placed::decode_from_slice(b); }");
    assert_eq!(refusal.line, 1);
    assert_eq!(refusal.form, "Placed::decode_from_slice");
    assert!(
        refusal
            .fix
            .contains("build_decode::decode::<Placed>(bytes)")
    );
}

#[test]
fn a_decode_by_a_path_a_generic_or_an_anchor() {
    for (source, qualifier) in [
        (
            "fn f() { buffa::Message::decode_from_slice(b); }",
            "Message",
        ),
        ("fn f() { M::decode_from_slice(b); }", "M"),
        ("fn f() { <M as Message>::decode_from_slice(b); }", "M"),
        (
            "fn f() { <ledare::Placed>::decode_from_slice(b); }",
            "Placed",
        ),
        ("fn f() { Placed::<>::decode_from_slice(b); }", "Placed"),
        ("fn f() { Self::decode_from_slice(b); }", "Self"),
        ("fn f() { Placed\n    ::decode_from_slice(b); }", "Placed"),
        ("fn f() { Placed :: decode_from_slice(b); }", "Placed"),
        ("fn f() { let read = Placed::decode_from_slice; }", "Placed"),
    ] {
        let refusal = one(source);
        let expected = format!("build_decode::decode::<{qualifier}>(bytes)");
        assert!(refusal.fix.contains(&expected), "{source}: {refusal:?}");
    }
}

#[test]
fn options_of_buffas_own() {
    for source in [
        "fn f() { let o = DecodeOptions::new().with_unknown_field_limit(0); }",
        "fn f() { let o = buffa::DecodeOptions::default(); }",
        "fn f() { let o = <DecodeOptions as Default>::default(); }",
        "const O: fn() -> DecodeOptions = DecodeOptions::new;",
    ] {
        assert!(
            one(source).fix.contains("build_decode::options()"),
            "{source}"
        );
    }
}

#[test]
fn a_pool_or_a_dynamic_message_without_options() {
    let pool = one("fn f() { let p = DescriptorPool::decode(bytes); }");
    assert!(pool.fix.contains("DescriptorPool::decode_with_options"));
    let message = one("fn f() { let m = DynamicMessage::decode(pool, index, bytes); }");
    assert!(message.fix.contains("DynamicMessage::decode_with_options"));
}

#[test]
fn the_line_is_the_forms() {
    assert_eq!(
        one("fn a() {}\n\nfn b() { X::decode_from_slice(b); }\n").line,
        3
    );
    assert_eq!(
        one("fn a() {\n    let s = \"\n\";\n    X::decode_from_slice(b)\n}").line,
        4
    );
}

#[test]
fn every_form_in_a_file() {
    let source = "fn f() {\n    A::decode_from_slice(a);\n    B::decode_from_slice(b);\n}\n";
    let lines: Vec<usize> = found(source).iter().map(|r| r.line).collect();
    assert_eq!(lines, [2, 3]);
}

#[test]
fn a_form_in_a_macros_arguments() {
    let refusal = one("fn f() { assert!(X::decode_from_slice(b).is_ok()); }");
    assert_eq!(refusal.form, "X::decode_from_slice");
    assert!(refusal.fix.contains("build_decode::decode::<X>(bytes)"));
    let nested = one("fn f() { let v = vec![(1, Y::decode_from_slice(b))]; }");
    assert!(nested.fix.contains("build_decode::decode::<Y>(bytes)"));
    assert_eq!(
        one("fn f() { g!(DecodeOptions::default()); }").form,
        "DecodeOptions::default"
    );
    assert_eq!(
        one("fn f() { g!(DescriptorPool::decode(b)); }").form,
        "DescriptorPool::decode"
    );
    assert_eq!(one("fn f() { g!(Z\n    ::decode_from_slice(b)); }").line, 1);
}

#[test]
fn a_form_in_a_macros_body() {
    let refusal = one("macro_rules! m { ($t:ty) => { <$t>::decode_from_slice(b) }; }");
    assert_eq!(refusal.form, ">::decode_from_slice");
    assert!(refusal.fix.contains("build_decode::decode::<T>(bytes)"));
    assert_eq!(
        one("macro_rules! m { ($t:ident) => { $t::decode_from_slice(b) }; }").form,
        "t::decode_from_slice"
    );
}

#[test]
fn what_the_build_reads_with() {
    for source in [
        "fn f() { let p = build_decode::decode::<Placed>(b); }",
        "fn f() {\n    let e = build_decode::options()\n        .with_unknown_field_limit(0)\n        \
         .decode_from_slice::<PdkEstimate>(&bytes);\n}",
        "fn f() { DescriptorPool::decode_with_options(b, &build_decode::options()); }",
        "fn f() { DynamicMessage::decode_with_options(p, i, b, &build_decode::options()); }",
        "fn f() { assert!(build_decode::decode::<Placed>(b).is_ok()); }",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn names_that_only_look_alike() {
    for source in [
        "fn f() { let o = Options::new(); let d = Vec::default(); }",
        "fn f() { Table::decode(b); Other::decode_with_options(b); }",
        "fn decode_from_slice(b: &[u8]) {} fn g() { decode_from_slice(b); }",
        "fn f() { g!(decode_from_slice(b)); g!(x.decode_from_slice(b)); }",
        "fn f() { g!(DecodeOptions: :new); }",
        "use buffa::DecodeOptions;",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn raw_wire_fields() {
    for source in [
        "fn f() { let f = UnknownFields::decode_from_slice(b); }",
        "fn f() { let f = buffa::UnknownFields::decode_from_slice(b); }",
        "fn f() { g!(buffa::UnknownFields::decode_from_slice(b)); }",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn the_one_file_that_holds_the_options() {
    let source = "fn f() { DecodeOptions::new().with_recursion_limit(1); }";
    assert_eq!(found_in("ledare/build_decode.rs", source), []);
    assert_eq!(found_in("ledare/other.rs", source).len(), 1);
    assert_eq!(found_in("ledare/not_build_decode.rs", source).len(), 1);
    let decode = "fn f() { X::decode_from_slice(b); }";
    assert_eq!(found_in("ledare/build_decode.rs", decode).len(), 1);
}

#[test]
fn a_comment_a_string_and_a_character() {
    let source = concat!(
        "// Placed::decode_from_slice(b)\n",
        "/* nested /* X::decode_from_slice(b) */ still X::decode_from_slice(b) */\n",
        "/// `Y::decode_from_slice(b)` in a doc\n",
        "fn f() {\n",
        "    let a = \"Z::decode_from_slice(b) \\\" Z::decode_from_slice(b)\";\n",
        "    let b = r#\"Z::decode_from_slice(b) \" Z::decode_from_slice(b)\"#;\n",
        "    let c = '\"'; let d = '\\''; let e = b\"DecodeOptions::new()\";\n",
        "    println!(\"{}\", \"X::decode_from_slice(b)\"); // X::decode_from_slice\n",
        "}\n",
        "fn g<'a>(x: &'a str) {}\n",
    );
    assert_eq!(found(source), []);
}

#[test]
fn code_after_a_character_or_a_lifetime_is_read() {
    assert_eq!(
        one("fn f() { let c = '\"'; X::decode_from_slice(b); }").line,
        1
    );
    assert_eq!(
        one("fn f<'a>(x: &'a [u8]) { X::decode_from_slice(x); }").line,
        1
    );
}

#[test]
fn an_item_after_cfg_test() {
    let source = concat!(
        "#[cfg(test)]\n",
        "pub(crate) fn cards() -> CardFormat {\n",
        "    use buffa::Message;\n",
        "    CardFormat::decode_from_slice(b)\n",
        "}\n",
        "fn real() { X::decode_from_slice(b); }\n",
    );
    assert_eq!(one(source).line, 6);
}

#[test]
fn a_module_of_tests_and_a_module_declaration() {
    let source = concat!(
        "#[cfg(test)]\n",
        "mod tests {\n",
        "    fn t() { if true { Y::decode_from_slice(b); } }\n",
        "}\n",
        "#[cfg(test)]\n",
        "#[allow(dead_code)]\n",
        "mod more_tests;\n",
        "fn real() { X::decode_from_slice(b); }\n",
    );
    assert_eq!(one(source).line, 8);
}

#[test]
fn code_that_a_test_alone_compiles() {
    for source in [
        "#[test]\nfn t() { X::decode_from_slice(b); }",
        "#[cfg( test )]\nfn t() { X::decode_from_slice(b); }",
        "#[allow(dead_code)]\n#[cfg(test)]\nfn t() { X::decode_from_slice(b); }",
        "fn f() {\n    #[cfg(test)]\n    let x = X::decode_from_slice(b);\n}",
        "fn f() {\n    #[cfg(test)]\n    { X::decode_from_slice(b); }\n}",
        "mod m {\n    #![cfg(test)]\n    fn t() { X::decode_from_slice(b); }\n}",
        "#![cfg(test)]\nfn t() { X::decode_from_slice(b); }",
        "#[cfg(test)]\nimpl X { fn t() { X::decode_from_slice(b); } }",
        "#[cfg(all(unix, test))]\nfn t() { X::decode_from_slice(b); }",
        "#[cfg(any(test, all(test, unix)))]\nfn t() { X::decode_from_slice(b); }",
    ] {
        assert_eq!(found(source), [], "{source}");
    }
}

#[test]
fn code_that_other_configurations_compile() {
    for source in [
        "#[cfg(not(test))]\nfn f() { X::decode_from_slice(b); }",
        "#[cfg(any(test, unix))]\nfn f() { X::decode_from_slice(b); }",
        "#[cfg(all())]\nfn f() { X::decode_from_slice(b); }",
        "#[cfg(test = \"yes\")]\nfn f() { X::decode_from_slice(b); }",
        "#[cfg(unix)]\nfn f() { X::decode_from_slice(b); }",
        "#[cfg_attr(test, allow(dead_code))]\nfn f() { X::decode_from_slice(b); }",
        "#[test = \"no\"]\nfn f() { X::decode_from_slice(b); }",
        "// #[cfg(test)]\nfn f() { X::decode_from_slice(b); }",
    ] {
        assert_eq!(found(source).len(), 1, "{source}");
    }
}

#[test]
fn a_file_of_tests_or_what_only_tests_use() {
    let source = "fn f() { X::decode_from_slice(b); }";
    for name in [
        "a_test.rs",
        "a_tests.rs",
        "tests.rs",
        "testing.rs",
        "a_testing.rs",
        "testing/a.rs",
        "reading_tests/files.rs",
    ] {
        let path = format!("ledare/x/{name}");
        assert!(is_test_file(Path::new(&path)), "{name}");
        assert_eq!(found_in(&path, source), [], "{name}");
    }
    for name in ["tested.rs", "contest.rs", "attests/a.rs", "testing_a.rs"] {
        let path = format!("ledare/x/{name}");
        assert!(!is_test_file(Path::new(&path)), "{name}");
        assert_eq!(found_in(&path, source).len(), 1, "{name}");
    }
}

#[test]
fn code_that_the_parser_refuses_is_still_read() {
    assert_eq!(one("fn f() { let = ; X::decode_from_slice(b); }").line, 1);
}
