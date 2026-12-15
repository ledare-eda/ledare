// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The check that Ledare's Rust decodes through `build_decode`: each form that
//! reads with buffa's own limits is refused, in code and in a macro's
//! arguments, each that reads as the build does is let through, and neither a
//! comment, a string, a test's code nor a file of tests is read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{Declared, Refusal, Source, crate_refusals, read, refusals};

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
        "fn f(b: &[u8]) {\n    #[cfg(test)]\n    assert!(X::decode_from_slice(b).is_ok());\n}",
        "fn f(b: &[u8]) -> S {\n    #[cfg(test)]\n    S { p: X::decode_from_slice(b) }\n}",
        "fn f() { g(#[cfg(test)] vec![X::decode_from_slice(b)]); }",
        "fn f() { let a = [#[cfg(test)] X::decode_from_slice(b)]; }",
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
fn code_that_the_parser_refuses_is_still_read() {
    assert_eq!(one("fn f() { let = ; X::decode_from_slice(b); }").line, 1);
}

#[test]
fn code_beside_what_a_test_alone_compiles_is_read() {
    for source in [
        "struct S {\n    #[cfg(test)]\n    t: u8,\n    p: u8,\n}\nfn f() { X::decode_from_slice(b); }",
        "fn f(#[cfg(test)] t: u8, b: &[u8]) { X::decode_from_slice(b); }",
        "fn f() {\n    g(#[cfg(test)] 1, 2);\n    X::decode_from_slice(b);\n}",
        "fn f() -> S {\n    S {\n        #[cfg(test)]\n        t: 1,\n        p: X::decode_from_slice(b),\n    }\n}",
        "fn f() {\n    match a {\n        #[cfg(test)]\n        1 => {}\n        _ => X::decode_from_slice(b),\n    }\n}",
        "enum E {\n    #[cfg(test)]\n    T,\n    P,\n}\nfn f() { X::decode_from_slice(b); }",
    ] {
        assert_eq!(found(source).len(), 1, "{source}");
    }
}

#[test]
fn self_in_a_macros_arguments() {
    let refusal =
        one("impl Foo { fn f(b: &[u8]) { assert!(Self::decode_from_slice(b).is_ok()); } }");
    assert_eq!(refusal.form, "Self::decode_from_slice");
}

#[test]
fn the_modules_that_a_file_declares_outside_tests() {
    let source = concat!(
        "mod a;\n",
        "#[path = \"../other/b.rs\"]\n",
        "pub(crate) mod b;\n",
        "#[cfg(test)]\n",
        "mod tests;\n",
        "#[cfg(test)]\n",
        "#[path = \"c_tests.rs\"]\n",
        "mod c;\n",
        "mod inline {\n",
        "    mod d;\n",
        "    #[cfg(test)]\n",
        "    mod e;\n",
        "}\n",
        "#[cfg(test)]\n",
        "mod testing {\n",
        "    mod f;\n",
        "}\n",
        "mod g;\n",
    );
    let declared = |name: &str, path: Option<&str>, inline: &[&str], line: usize| Declared {
        name: name.to_string(),
        path: path.map(str::to_string),
        inline: inline.iter().map(|it| it.to_string()).collect(),
        line,
    };
    assert_eq!(
        read(Path::new("ledare/x/lib.rs"), source).modules,
        [
            declared("a", None, &[], 1),
            declared("b", Some("../other/b.rs"), &[], 2),
            declared("d", None, &["inline"], 10),
            declared("g", None, &[], 18),
        ]
    );
}

/// The refusals of the crate of `root` whose files are `files`, by file and
/// line.
fn crate_found(root: &str, files: &[(&str, &str)]) -> Result<Vec<(String, usize)>, String> {
    let sources: BTreeMap<PathBuf, Source> = files
        .iter()
        .map(|(path, _)| (PathBuf::from(path), Source::Read))
        .collect();
    let text: BTreeMap<PathBuf, String> = files
        .iter()
        .map(|(path, text)| (PathBuf::from(path), text.to_string()))
        .collect();
    let mut found = crate_refusals(Path::new(root), &sources, |path| {
        text.get(path)
            .cloned()
            .ok_or_else(|| format!("{} is read", path.display()))
    })?
    .into_iter()
    .map(|(path, refusal)| (path.display().to_string(), refusal.line))
    .collect::<Vec<_>>();
    found.sort();
    Ok(found)
}

const DECODES: &str = "fn f() { X::decode_from_slice(b); }";

#[test]
fn a_crates_files_from_its_root() {
    let found = crate_found(
        "ledare/x/lib.rs",
        &[
            (
                "ledare/x/lib.rs",
                "mod a;\nmod b;\n#[cfg(test)]\n#[path = \"lib_tests.rs\"]\nmod tests;\n",
            ),
            (
                "ledare/x/a.rs",
                "mod nested;\nfn f() { X::decode_from_slice(b); }",
            ),
            ("ledare/x/a/nested.rs", DECODES),
            ("ledare/x/b/mod.rs", "mod c;"),
            ("ledare/x/b/c.rs", DECODES),
            (
                "ledare/x/lib_tests.rs",
                "mod helpers;\nfn t() { X::decode_from_slice(b); }",
            ),
            ("ledare/x/helpers.rs", DECODES),
            ("ledare/x/unused.rs", DECODES),
        ],
    );
    let expected = [
        ("ledare/x/a.rs", 2),
        ("ledare/x/a/nested.rs", 1),
        ("ledare/x/b/c.rs", 1),
    ];
    let expected: Vec<(String, usize)> = expected
        .iter()
        .map(|(path, line)| (path.to_string(), *line))
        .collect();
    assert_eq!(found, Ok(expected));
}

#[test]
fn a_file_is_not_judged_by_its_name() {
    let found = crate_found(
        "ledare/spec/dut/block_under_test.rs",
        &[
            (
                "ledare/spec/dut/block_under_test.rs",
                "mod testing;\nfn f() { X::decode_from_slice(b); }",
            ),
            ("ledare/spec/dut/testing.rs", DECODES),
        ],
    );
    let expected = vec![
        ("ledare/spec/dut/block_under_test.rs".to_string(), 2),
        ("ledare/spec/dut/testing.rs".to_string(), 1),
    ];
    assert_eq!(found, Ok(expected));
}

#[test]
fn modules_by_path_and_in_inline_modules() {
    let found = crate_found(
        "ledare/x/main.rs",
        &[
            (
                "ledare/x/main.rs",
                "#[path = \"../shared/p.rs\"]\nmod p;\nmod outer {\n    mod q;\n    #[path = \"r.rs\"]\n    mod r;\n}\n",
            ),
            ("ledare/shared/p.rs", "mod s;"),
            ("ledare/shared/s.rs", DECODES),
            ("ledare/x/outer/q.rs", DECODES),
            ("ledare/x/outer/r.rs", DECODES),
        ],
    );
    let expected = [
        ("ledare/shared/s.rs", 1),
        ("ledare/x/outer/q.rs", 1),
        ("ledare/x/outer/r.rs", 1),
    ];
    let expected: Vec<(String, usize)> = expected
        .iter()
        .map(|(path, line)| (path.to_string(), *line))
        .collect();
    assert_eq!(found, Ok(expected));
}

#[test]
fn a_module_in_a_non_root_file_is_in_its_directory() {
    let found = crate_found(
        "ledare/x/lib.rs",
        &[
            ("ledare/x/lib.rs", "mod a;"),
            ("ledare/x/a.rs", "mod b;"),
            ("ledare/x/a/b.rs", DECODES),
            ("ledare/x/b.rs", ""),
        ],
    );
    assert_eq!(found, Ok(vec![("ledare/x/a/b.rs".to_string(), 1)]));
}

/// A generated source, which rust_decode.bzl passes by its short path, as
/// rustc finds it beside the crate's others, resolves its module and isn't
/// read.
#[test]
fn a_generated_module_is_not_read() {
    let mut sources = BTreeMap::new();
    sources.insert(PathBuf::from("ledare/x/lib.rs"), Source::Read);
    sources.insert(PathBuf::from("ledare/x/generated.rs"), Source::Generated);
    let found = crate_refusals(Path::new("ledare/x/lib.rs"), &sources, |path| {
        assert_eq!(path, Path::new("ledare/x/lib.rs"));
        Ok("mod generated;".to_string())
    });
    assert_eq!(found, Ok(vec![]));
}

#[test]
fn a_module_that_no_source_is_fails() {
    let found = crate_found(
        "ledare/x/lib.rs",
        &[("ledare/x/lib.rs", "fn f() {}\nmod missing;")],
    );
    let error = found.unwrap_err();
    assert!(
        error.starts_with("ledare/x/lib.rs:2: the module `missing`"),
        "{error}"
    );
    assert!(
        error.contains("ledare/x/missing.rs or ledare/x/missing/mod.rs"),
        "{error}"
    );
}
