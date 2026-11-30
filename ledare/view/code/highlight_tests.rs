// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::highlight`]: format-table decoding and detection
//! from `formats.txtpb`, Arborium highlighting across Python/Starlark/Rust/CSS/JavaScript,
//! tag-balanced line splitting, and HTML escaping.

use std::env;
use std::fs;
use std::path::Path;

use buffa::Message;
use formats_rust_proto::ledare::view::code::{FileFormat, Formats};

use super::{Format, FormatTable, highlight_lines};

fn default_table() -> FormatTable {
    let path = env::var("FORMATS_BINPB").expect("FORMATS_BINPB env");
    let bytes = fs::read(&path).expect("read formats.binpb");
    FormatTable::decode(&bytes).expect("decode formats.binpb")
}

#[test]
fn formats_txtpb_covers_ledare_python_rust_and_starlark() {
    let table = default_table();
    for (path, expected_label, expected_grammar) in [
        (
            "blocks/strongarm/strongarm.bench",
            "Test Bench",
            Some("python"),
        ),
        (
            "blocks/strongarm/strongarm.spec",
            "Specification",
            Some("python"),
        ),
        (
            "blocks/strongarm/strongarm.schi",
            "Schematic",
            Some("python"),
        ),
        (
            "blocks/cdac/cdac.schi.star",
            "Procedural Schematic",
            Some("python"),
        ),
        (
            "blocks/strongarm/strongarm.stk",
            "Stick Diagram",
            Some("python"),
        ),
        (
            "blocks/cdac/cdac.stk.star",
            "Procedural Stick Diagram",
            Some("python"),
        ),
        ("custom.star", "Starlark", Some("python")),
        ("ledare/circuit/circuit.py", "Python", Some("python")),
        ("stubs/example.pyi", "Python", Some("python")),
        ("BUILD", "Starlark", Some("starlark")),
        ("BUILD.bazel", "Starlark", Some("starlark")),
        ("ledare/view/code/BUILD.bazel", "Starlark", Some("starlark")),
        (
            "third_party/ngspice/ngspice.BUILD.bazel",
            "Starlark",
            Some("starlark"),
        ),
        ("WORKSPACE", "Starlark", Some("starlark")),
        ("WORKSPACE.bazel", "Starlark", Some("starlark")),
        ("MODULE.bazel", "Starlark", Some("starlark")),
        ("ledare/ledare.bzl", "Starlark", Some("starlark")),
        ("blocks/voltages.bzl", "Starlark", Some("starlark")),
        ("ledare/view/code/lib.rs", "Rust", Some("rust")),
        ("ledare/view/code/code_view.css", "CSS", Some("css")),
        (
            "ledare/view/common/js/shadow.mjs",
            "JavaScript",
            Some("javascript"),
        ),
        (
            "ledare/view/layout/bundle.js",
            "JavaScript",
            Some("javascript"),
        ),
        (
            "blocks/strongarm/parameters/sky130A.txtpb",
            "Textproto",
            Some("textproto"),
        ),
        ("README.md", "Plain", None),
        ("notes.txt", "Plain", None),
        ("Makefile", "Plain", None),
    ] {
        let format = table.detect(Path::new(path));
        assert_eq!(format.label, expected_label, "{path}");
        assert_eq!(format.grammar.as_deref(), expected_grammar, "{path}");
    }
}

#[test]
fn format_table_validates_entries_and_longest_suffix_order() {
    // Suffix order in the proto does not matter: longest matching suffix wins.
    let proto = Formats {
        formats: vec![
            FileFormat {
                label: "Generic".into(),
                grammar: "starlark".into(),
                suffixes: vec![".star".into()],
                ..Default::default()
            },
            FileFormat {
                label: "Specific".into(),
                grammar: "python".into(),
                suffixes: vec![".schi.star".into()],
                ..Default::default()
            },
            FileFormat {
                label: "Notes".into(),
                grammar: String::new(),
                suffixes: vec![".notes".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let table = FormatTable::decode(&proto.encode_to_vec()).unwrap();
    assert_eq!(
        table.detect(Path::new("a.schi.star")),
        Format::new("Specific", Some("python"))
    );
    assert_eq!(
        table.detect(Path::new("a.star")),
        Format::new("Generic", Some("starlark"))
    );
    assert_eq!(
        table.detect(Path::new("readme.notes")),
        Format::new("Notes", Option::<&str>::None)
    );

    // Invalid tables are refused.
    let bad_tables = [
        // Missing label.
        Formats {
            formats: vec![FileFormat {
                grammar: "python".into(),
                suffixes: vec![".py".into()],
                ..Default::default()
            }],
            ..Default::default()
        },
        // Unsupported Arborium grammar.
        Formats {
            formats: vec![FileFormat {
                label: "COBOL".into(),
                grammar: "cobol".into(),
                suffixes: vec![".cbl".into()],
                ..Default::default()
            }],
            ..Default::default()
        },
        // No patterns.
        Formats {
            formats: vec![FileFormat {
                label: "Python".into(),
                grammar: "python".into(),
                ..Default::default()
            }],
            ..Default::default()
        },
        // Duplicate suffix (case-insensitive).
        Formats {
            formats: vec![
                FileFormat {
                    label: "A".into(),
                    grammar: "python".into(),
                    suffixes: vec![".stk".into()],
                    ..Default::default()
                },
                FileFormat {
                    label: "B".into(),
                    grammar: "python".into(),
                    suffixes: vec![".STK".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        },
    ];
    for bad in bad_tables {
        assert!(FormatTable::decode(&bad.encode_to_vec()).is_err());
    }
}

#[test]
fn from_grammar_maps_plain_and_capitalizes_grammars() {
    assert_eq!(Format::from_grammar("plain"), Format::plain());
    assert_eq!(
        Format::from_grammar("rust"),
        Format::new("Rust", Some("rust"))
    );
}

#[test]
fn highlights_ledare_python_syntax_including_walrus_and_multiline_strings() {
    let source = r#"# Stick diagram excerpt
period = r().clock_period
clocked = fixture(
    parameters = [
        difference := parameter("V"),
    ],
    doc = """
        First line of doc.

        Second paragraph.
    """,
)
"#;
    let lines = highlight_lines(source, Some("python")).unwrap();
    assert_eq!(lines.len(), 12);
    assert!(lines[0].contains("<a-c># Stick diagram excerpt</a-c>"));
    assert!(lines[1].contains("<a-f>r</a-f>"));
    assert!(lines[1].contains("<a-pr>clock_period</a-pr>"));
    assert!(lines[4].contains("<a-o>:=</a-o>"));
    assert!(lines[4].contains("<a-s>&quot;V&quot;</a-s>"));
    // Multi-line string lines stay balanced and blank lines inside it stay clean.
    assert!(lines[6].contains("<a-s>&quot;&quot;&quot;</a-s>"));
    assert_eq!(lines[7], "<a-s>        First line of doc.</a-s>");
    assert_eq!(lines[8], "");
    assert_eq!(lines[9], "<a-s>        Second paragraph.</a-s>");
    assert_eq!(lines[10], "<a-s>    &quot;&quot;&quot;</a-s>,");
    // Every line has balanced <a-...> and </a-...> tags.
    for (idx, line) in lines.iter().enumerate() {
        let opens = line.matches("<a-").count();
        let closes = line.matches("</a-").count();
        assert_eq!(opens, closes, "unbalanced tags on line {}: {line}", idx + 1);
    }
}

#[test]
fn highlights_starlark_build_and_bzl_files() {
    let source = r#"load("@rules_rust//rust:defs.bzl", "rust_binary")

def helper(ctx, name, enabled = True):
    # A Starlark rule wrapper
    if enabled and name:
        ctx.actions.run(executable = name)
        rust_binary(name = name)
    else:
        pass
"#;
    let lines = highlight_lines(source, Some("starlark")).unwrap();
    assert_eq!(lines.len(), 9);
    assert!(lines[0].contains("<a-k>load</a-k>"));
    assert!(lines[0].contains("<a-s>&quot;@rules_rust//rust:defs.bzl&quot;</a-s>"));
    assert!(!lines[0].contains("<a-k> </a-k>"));
    assert!(lines[2].contains("<a-k>def</a-k>"));
    assert!(lines[2].contains("<a-f>helper</a-f>"));
    assert!(lines[2].contains("<a-co>True</a-co>"));
    assert!(lines[3].contains("<a-c># A Starlark rule wrapper</a-c>"));
    assert!(lines[4].contains("<a-k>if</a-k>"));
    assert!(lines[4].contains("<a-k>and</a-k>"));
    assert!(lines[5].contains("<a-pr>actions</a-pr>"));
    assert!(lines[5].contains("<a-f>run</a-f>"));
    assert!(lines[6].contains("<a-f>rust_binary</a-f>"));
    assert!(lines[8].contains("<a-k>pass</a-k>"));
}

#[test]
fn highlights_rust_source_files() {
    let source = r#"/// Formats a greeting.
#[must_use]
pub fn greet(name: &str) -> String {
    let count: usize = 1;
    format!("hello {name} ({count})")
}
"#;
    let lines = highlight_lines(source, Some("rust")).unwrap();
    assert_eq!(lines.len(), 6);
    assert!(lines[0].contains("<a-c>/// Formats a greeting.</a-c>"));
    assert!(lines[1].contains("<a-at>must_use</a-at>"));
    assert!(lines[2].contains("<a-k>pub</a-k>"));
    assert!(lines[2].contains("<a-k>fn</a-k>"));
    assert!(lines[2].contains("<a-f>greet</a-f>"));
    assert!(lines[2].contains("<a-t>str</a-t>"));
    assert!(lines[2].contains("<a-t>String</a-t>"));
    assert!(lines[3].contains("<a-k>let</a-k>"));
    assert!(lines[3].contains("<a-t>usize</a-t>"));
    assert!(lines[4].contains("<a-s>&quot;hello {name} ({count})&quot;</a-s>"));
}

#[test]
fn highlights_css_stylesheets() {
    let source = r#"/* Theme tokens */
:host {
  --cv-bg: var(--code-background, #111111);
  padding: 8px 14px;
}
.bar > .badge {
  color: inherit;
}
"#;
    let lines = highlight_lines(source, Some("css")).unwrap();
    assert_eq!(lines.len(), 8);
    assert!(lines[0].contains("<a-c>/* Theme tokens */</a-c>"));
    assert!(lines[1].contains("<a-at>host</a-at>"));
    assert!(lines[2].contains("<a-pr>--cv-bg</a-pr>"));
    assert!(lines[2].contains("<a-f>var</a-f>"));
    assert!(lines[2].contains("<a-s>111111</a-s>"));
    assert!(lines[3].contains("<a-pr>padding</a-pr>"));
    assert!(lines[3].contains("<a-n>8</a-n><a-t>px</a-t>"));
    for (idx, line) in lines.iter().enumerate() {
        let opens = line.matches("<a-").count();
        let closes = line.matches("</a-").count();
        assert_eq!(opens, closes, "unbalanced tags on line {}: {line}", idx + 1);
    }
}

#[test]
fn highlights_javascript_and_esm_modules() {
    let source = r#"// Shadow root helper
export function mount(host, opts = { count: 1 }) {
  const label = `view-${opts.count}`;
  return host.querySelector(".shell") ?? label;
}
"#;
    let lines = highlight_lines(source, Some("javascript")).unwrap();
    assert_eq!(lines.len(), 5);
    assert!(lines[0].contains("<a-c>// Shadow root helper</a-c>"));
    assert!(lines[1].contains("<a-k>export</a-k>"));
    assert!(lines[1].contains("<a-k>function</a-k>"));
    assert!(lines[1].contains("<a-f>mount</a-f>"));
    assert!(lines[1].contains("<a-n>1</a-n>"));
    assert!(lines[2].contains("<a-k>const</a-k>"));
    assert!(lines[2].contains("<a-pr>count</a-pr>"));
    assert!(lines[3].contains("<a-k>return</a-k>"));
    assert!(lines[3].contains("<a-f>querySelector</a-f>"));
    assert!(lines[3].contains("<a-s>&quot;.shell&quot;</a-s>"));
    for (idx, line) in lines.iter().enumerate() {
        let opens = line.matches("<a-").count();
        let closes = line.matches("</a-").count();
        assert_eq!(opens, closes, "unbalanced tags on line {}: {line}", idx + 1);
    }

    // JSDoc comments inside JavaScript are highlighted via the enabled
    // `lang-jsdoc` injection grammar rather than emitted as one flat comment.
    let jsdoc_src = "/**\n * @param {number} value\n * @returns {string}\n */\nexport const f = (value) => String(value);\n";
    let jsdoc_lines = highlight_lines(jsdoc_src, Some("javascript")).unwrap();
    assert_eq!(jsdoc_lines.len(), 5);
    assert!(
        jsdoc_lines[1].contains("@param") && jsdoc_lines[1].matches("<a-").count() >= 2,
        "expected structured JSDoc highlighting on line 2: {}",
        jsdoc_lines[1]
    );
    assert!(jsdoc_lines[1].contains("<a-t>number</a-t>"));
    for (idx, line) in jsdoc_lines.iter().enumerate() {
        let opens = line.matches("<a-").count();
        let closes = line.matches("</a-").count();
        assert_eq!(opens, closes, "unbalanced tags on line {}: {line}", idx + 1);
    }

    // Direct `--language=jsdoc` also succeeds.
    let direct_jsdoc = highlight_lines("/** @param {number} count */\n", Some("jsdoc")).unwrap();
    assert_eq!(direct_jsdoc.len(), 1);
    assert!(direct_jsdoc[0].contains("<a-t>number</a-t>"));
}

#[test]
fn highlights_textproto_files() {
    let source = r#"# proto-file: demo/demo.proto
# proto-message: demo.DemoParameters

input {
  w { um: 2.5 }
  fingers: 4
}
output_crossing: FOUR_TRACKS
note: "hello <world>"
"#;
    let lines = highlight_lines(source, Some("textproto")).unwrap();
    assert_eq!(lines.len(), 9);
    assert!(lines[0].contains("<a-c># proto-file: demo/demo.proto</a-c>"));
    assert!(lines[3].contains("<a-at>input</a-at>"));
    assert!(lines[4].contains("<a-at>w</a-at>"));
    assert!(lines[4].contains("<a-at>um</a-at>"));
    assert!(lines[4].contains("<a-n>2.5</a-n>"));
    assert!(lines[7].contains("<a-at>output_crossing</a-at>"));
    assert!(lines[7].contains("<a-n>FOUR_TRACKS</a-n>"));
    assert!(lines[8].contains("<a-s>&quot;hello &lt;world&gt;&quot;</a-s>"));
    for (idx, line) in lines.iter().enumerate() {
        let opens = line.matches("<a-").count();
        let closes = line.matches("</a-").count();
        assert_eq!(opens, closes, "unbalanced tags on line {}: {line}", idx + 1);
    }
}

#[test]
fn escapes_backticks_and_url_openings_against_host_asset_scanners() {
    let js_lines = highlight_lines(
        "const icon = `/assets/placeholder.svg`;\n",
        Some("javascript"),
    )
    .unwrap();
    assert_eq!(js_lines.len(), 1);
    assert!(
        !js_lines[0].contains('`'),
        "raw backtick in {}",
        js_lines[0]
    );
    assert!(js_lines[0].contains("&#96;"));

    let css_comment = highlight_lines("/* URL( /assets/bg.svg ) */\n", Some("css")).unwrap();
    assert!(
        !css_comment[0].to_ascii_lowercase().contains("url("),
        "raw url( in {}",
        css_comment[0]
    );
    assert!(css_comment[0].contains("URL&#40;"));

    let plain = highlight_lines("`/assets/a.png` url(/assets/b.svg)\n", None).unwrap();
    assert!(!plain[0].contains('`'));
    assert!(!plain[0].contains("url("));
    assert!(plain[0].contains("&#96;/assets/a.png&#96;"));
    assert!(plain[0].contains("url&#40;/assets/b.svg)"));
}

#[test]
fn escapes_html_and_preserves_edge_case_line_counts() {
    // Raw SVG inside a `.schi` art string must be escaped cleanly.
    let schi = "art = r\"\"\"\n    <polyline points=\"0,0 1,1\" class=\"mark\"/>\n\"\"\"\n";
    let lines = highlight_lines(schi, Some("python")).unwrap();
    assert_eq!(lines.len(), 3);
    assert!(lines[1].contains("&lt;polyline"));
    assert!(!lines[1].contains("<polyline"));

    // Plain text escaping.
    let plain = highlight_lines("<script>&</script>\n", None).unwrap();
    assert_eq!(plain, vec!["&lt;script&gt;&amp;&lt;/script&gt;"]);

    // Unsupported grammar errors even on empty input.
    assert!(highlight_lines("", Some("cobol")).is_err());

    // Empty file, single newline, trailing blank lines, CRLF.
    assert!(highlight_lines("", Some("python")).unwrap().is_empty());
    assert_eq!(highlight_lines("\n", Some("python")).unwrap(), vec![""]);
    assert_eq!(
        highlight_lines("x = 1\n\n\n", Some("python"))
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        highlight_lines("a = 1\r\nb = 2\r\n", Some("python"))
            .unwrap()
            .len(),
        2
    );
}
