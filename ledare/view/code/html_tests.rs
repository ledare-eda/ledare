// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for [`crate::html`]: Declarative Shadow DOM encapsulation,
//! stylesheet safety, theme variable inheritance, rendering options, newline
//! and gutter separation, NUL sanitization, and standalone pages.

use super::{CSS, Options, SYNTAX_CSS, default_id, digest, page, valid_id};
use crate::highlight::Format;
use crate::{Inputs, render};

#[test]
fn css_holds_no_closing_style_tag_or_external_assets() {
    for sheet in [SYNTAX_CSS, CSS] {
        assert!(!sheet.to_ascii_lowercase().contains("</style"));
        for forbidden in [" src=", " href=", "@import", "url(", "<script", "vh"] {
            assert!(
                !sheet.contains(forbidden),
                "unexpected `{forbidden}` in CSS"
            );
        }
    }
}

#[test]
fn fragment_uses_declarative_shadow_dom_inherits_host_theme_and_loads_nothing() {
    let format = Format::from_grammar("python");
    let html = render(
        &Inputs {
            source: "def f(x):\n    return x + 1\n",
            title: "example.py",
            format: &format,
        },
        true,
        &Options {
            id: Some("cv-1".to_owned()),
            height: Some(360),
            line_numbers: true,
            header: true,
        },
    )
    .unwrap();

    assert!(html.starts_with(
        r#"<div id="cv-1" class="ledare-view code-view" data-language="python" style="display:block;height:360px"><template shadowrootmode="open"><style>"#
    ));
    assert!(html.contains(r#"</style><div class="shell">"#));
    let tpl_end = html.find("</template>").expect("closing shadow template");
    assert_eq!(html[..tpl_end].matches("<style>").count(), 1);
    assert_eq!(
        html[tpl_end..].matches("<style>").count(),
        0,
        "no light-DOM style outside the shadow root"
    );
    let style = html
        .split("<style>")
        .nth(1)
        .unwrap()
        .split("</style>")
        .next()
        .unwrap();
    let compact_style: String = style.split_whitespace().collect();
    assert!(html.contains(r#"style="--cv-digits:2""#));
    assert!(compact_style.contains("var(--code-background,"));
    assert!(compact_style.contains("var(--code-foreground,"));
    assert!(compact_style.contains("var(--chart-4,"));
    assert!(compact_style.contains("var(--info-foreground,"));
    assert!(compact_style.contains("var(--success-foreground,"));
    assert!(compact_style.contains("var(--warning-foreground,"));
    assert!(compact_style.contains("var(--muted-foreground,"));
    assert!(compact_style.contains("var(--font-mono,"));
    assert!(compact_style.contains("light-dark("));
    assert!(html.contains("2 lines"));
    assert!(html.contains(">Python<"));
    assert!(html.contains(r#"data-line="1""#));
    assert!(html.contains(r#"data-line="2""#));

    // Self-contained: no external assets, no JavaScript, and no viewport-height units.
    for forbidden in [" src=", " href=", "@import", "url(", "<script", "vh"] {
        assert!(!html.contains(forbidden), "unexpected `{forbidden}`");
    }
}

#[test]
fn gutter_digit_width_scales_with_line_count() {
    let source = "x = 1\n".repeat(100);
    let format = Format::from_grammar("python");
    let html = render(
        &Inputs {
            source: &source,
            title: "hundred.py",
            format: &format,
        },
        true,
        &Options::default(),
    )
    .unwrap();
    assert!(html.contains(r#"style="--cv-digits:3""#));
    assert!(html.contains("100 lines"));
}

#[test]
fn options_omit_height_header_and_line_numbers_when_requested() {
    let format = Format::new("Stick Diagram", Some("python"));
    let html = render(
        &Inputs {
            source: "x = 1\n",
            title: "one.stk",
            format: &format,
        },
        true,
        &Options {
            id: Some("bare".to_owned()),
            height: None,
            line_numbers: false,
            header: false,
        },
    )
    .unwrap();

    assert!(html.starts_with(
        r#"<div id="bare" class="ledare-view code-view" data-language="python" style="display:block"><template shadowrootmode="open">"#
    ));
    assert!(!html.contains(r#"class="bar""#));
    assert!(!html.contains(r#"class="gutter""#));
    assert!(!html.contains(r#"class="ln""#));
    assert!(html.contains(r#"class="code no-ln""#));
    assert!(html.contains(r#"class="line""#));
}

#[test]
fn code_element_preserves_exact_newlines_and_keeps_gutter_separate() {
    fn strip_tags(fragment: &str) -> String {
        let mut out = String::new();
        let mut in_tag = false;
        for ch in fragment.chars() {
            match ch {
                '<' => in_tag = true,
                '>' => in_tag = false,
                _ if !in_tag => out.push(ch),
                _ => {}
            }
        }
        out
    }

    for (source, expected) in [
        ("first\n\nlast\n", "first\n\nlast\n"),
        ("first\n\nlast", "first\n\nlast"),
        ("first\r\n\r\nlast\r\n", "first\n\nlast\n"),
        ("first\r\n\r\nlast", "first\n\nlast"),
        ("first\n\n", "first\n\n"),
        ("\n", "\n"),
        ("single", "single"),
        ("    spaces\n\ttabs\n", "    spaces\n\ttabs\n"),
        ("one\0two\n", "one\u{FFFD}two\n"),
        ("\0", "\u{FFFD}"),
    ] {
        for grammar in [None, Some("python")] {
            let format = match grammar {
                Some(name) => Format::from_grammar(name),
                None => Format::plain(),
            };
            for line_numbers in [true, false] {
                let html = render(
                    &Inputs {
                        source,
                        title: "lines.txt",
                        format: &format,
                    },
                    true,
                    &Options {
                        line_numbers,
                        ..Options::default()
                    },
                )
                .unwrap();
                assert!(
                    !html.contains('\0'),
                    "rendered HTML must not contain raw NUL bytes: source={source:?} grammar={grammar:?}"
                );
                let code_inner = html
                    .split("<code>")
                    .nth(1)
                    .unwrap()
                    .split("</code>")
                    .next()
                    .unwrap();
                // Line-number gutter lives in its own sibling column so it neither
                // pollutes `<code>` text nor shifts `tab-size` tab stops.
                assert!(
                    !code_inner.contains(r#"class="ln""#),
                    "gutter leaked into <code>: {code_inner}"
                );
                assert_eq!(
                    strip_tags(code_inner),
                    expected,
                    "source={source:?} grammar={grammar:?} line_numbers={line_numbers}"
                );
                assert_eq!(
                    html.contains(r#"class="gutter""#),
                    line_numbers,
                    "gutter presence mismatch for line_numbers={line_numbers}"
                );
            }
        }
    }

    // Metadata fields (badge label and title) must also never emit raw NUL bytes.
    let nul_format = Format::new("One\0Two", None::<&str>);
    let rendered = render(
        &Inputs {
            source: "x\n",
            title: "file\0name.txt",
            format: &nul_format,
        },
        false,
        &Options::default(),
    )
    .unwrap();
    assert!(!rendered.contains('\0'));
    assert!(
        rendered.contains(r#"<span class="badge">One&#xfffd;Two</span>"#)
            || rendered.contains("<span class=\"badge\">One\u{FFFD}Two</span>")
    );
    assert!(rendered.contains("<title>file\u{FFFD}name.txt</title>"));
}

#[test]
fn standalone_page_sets_color_scheme_and_wraps_fragment() {
    let format = Format::from_grammar("starlark");
    let rendered = render(
        &Inputs {
            source: "load(\"//foo:bar.bzl\", \"baz\")\n",
            title: "BUILD.bazel",
            format: &format,
        },
        false,
        &Options::default(),
    )
    .unwrap();

    assert!(rendered.starts_with("<!DOCTYPE html>"));
    assert!(rendered.contains(r#"<meta name="color-scheme" content="light dark">"#));
    assert!(rendered.contains(":root{color-scheme:light dark}"));
    assert!(rendered.contains("<title>BUILD.bazel</title>"));
    assert!(rendered.contains(r#"class="ledare-view code-view" data-language="starlark""#));
    assert!(rendered.contains("1 line"));
    assert!(!rendered.contains("<script"));

    let wrapped = page("file\0title", "<div>body</div>");
    assert!(!wrapped.contains('\0'));
    assert!(wrapped.contains("<title>file\u{FFFD}title</title>"));
}

#[test]
fn ids_validate_and_hash_title() {
    assert!(valid_id("a-1_b"));
    assert!(!valid_id("1a"));
    assert!(!valid_id("a b"));
    assert_eq!(
        default_id("strongarm.stk", "0123456789abcdef"),
        "code-view-strongarm-stk-01234567"
    );
    assert_ne!(digest(&[b"ab", b"c"]), digest(&[b"a", b"bc"]));
}

#[test]
fn local_image_like_source_and_title_never_emit_raw_asset_patterns() {
    let format = Format::new(
        "`/assets/badge.svg` URL( /assets/badge2.svg )",
        Some("javascript"),
    );
    for header in [true, false] {
        let page = render(
            &Inputs {
                source: "const icon = `/assets/placeholder.svg`;\n// url(/assets/bg.png)\n",
                title: "`/assets/example.svg` URL( /assets/other.svg )",
                format: &format,
            },
            false,
            &Options {
                header,
                ..Options::default()
            },
        )
        .unwrap();

        assert!(!page.contains("`/assets/placeholder.svg`"));
        assert!(!page.contains("`/assets/example.svg`"));
        assert!(!page.contains("`/assets/badge.svg`"));
        assert!(!page.to_ascii_lowercase().contains("url("));
    }

    let path_title = render(
        &Inputs {
            source: "const x = 1;\n",
            title: "/assets/placeholder.svg",
            format: &Format::from_grammar("javascript"),
        },
        true,
        &Options::default(),
    )
    .unwrap();
    assert!(!path_title.contains(r#"title="/assets/placeholder.svg""#));
    assert!(path_title.contains(r#"title="&#47;assets&#47;placeholder.svg""#));
}
