// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The syntax-highlighted code view, the crate `code_view`: renders a source
//! file as a self-contained HTML page or fragment using Arborium, styled from
//! the host page's CSS theme variables (such as T3 Code's) with `light-dark()`
//! fallbacks for standalone viewing.
//!
//! File-name and suffix mappings to GUI badge labels and Arborium grammar names
//! are read from a compiled `ledare.view.code.Formats` protobuf (`--formats`,
//! or `--default-formats` supplied by `bazel run`). Direct and action callers
//! without `--formats` or `--language` render plain text.

#![deny(missing_docs)]

pub mod highlight;
pub mod html;

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use crate::highlight::Format;

/// Parsed CLI arguments for `code_view`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// Input source file to highlight.
    pub input: PathBuf,
    /// Output HTML file path.
    pub output: PathBuf,
    /// Explicit caller-supplied binary `ledare.view.code.Formats` table
    /// (`--formats=<path>`), resolved relative to the caller's working
    /// directory. Overrides `default_formats`.
    pub formats: Option<PathBuf>,
    /// Fallback binary `ledare.view.code.Formats` table
    /// (`--default-formats=<path>`), resolved relative to the process working
    /// directory (used by `bazel run`'s `args` for its `data` table).
    pub default_formats: Option<PathBuf>,
    /// Title shown in the header bar and HTML `<title>`; defaults to the input
    /// file's name.
    pub title: Option<String>,
    /// Explicit Arborium grammar name override (or `"plain"` for no
    /// highlighting); when set, skips reading `formats` and `default_formats`.
    pub language: Option<String>,
    /// Whether to write the fragment alone, without a surrounding HTML page.
    pub fragment: bool,
    /// Fragment rendering options.
    pub options: html::Options,
}

/// CLI usage message printed on argument errors.
pub const USAGE: &str = "usage: code_view <file> --output=<view.html> \
    [--formats=<formats.binpb>] [--title=<name>] [--language=<grammar|plain>] \
    [--fragment] [--id=<id>] [--height=<px>] [--no-line-numbers] [--no-header]";

/// Parses CLI arguments, excluding `argv[0]`.
///
/// Path arguments (`<file>`, `--output`, `--formats`, `--default-formats`)
/// preserve raw OS bytes so valid non-UTF-8 Unix filenames do not panic; text
/// flags (`--title`, `--language`, `--id`, `--height`) require valid UTF-8.
///
/// # Errors
///
/// Returns an error message on unknown arguments, duplicate inputs, missing
/// input or `--output`, or invalid flag values.
pub fn parse<I, S>(arguments: I) -> Result<Arguments, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut input = None;
    let mut output = None;
    let mut formats = None;
    let mut default_formats = None;
    let mut title = None;
    let mut language = None;
    let mut fragment = false;
    let mut options = html::Options::default();

    for raw in arguments {
        let argument: OsString = raw.into();
        if let Some(value) = strip_ascii_prefix(&argument, "--output=") {
            if value.is_empty() {
                return Err("--output: expected a file path".to_owned());
            }
            output = Some(PathBuf::from(value));
        } else if let Some(value) = strip_ascii_prefix(&argument, "--formats=") {
            if value.is_empty() {
                return Err("--formats: expected a file path".to_owned());
            }
            formats = Some(PathBuf::from(value));
        } else if let Some(value) = strip_ascii_prefix(&argument, "--default-formats=") {
            if value.is_empty() {
                return Err("--default-formats: expected a file path".to_owned());
            }
            default_formats = Some(PathBuf::from(value));
        } else if let Some(value) = strip_ascii_prefix(&argument, "--title=") {
            title = Some(require_utf8("--title", &value)?.to_owned());
        } else if let Some(value) = strip_ascii_prefix(&argument, "--language=") {
            let value = require_utf8("--language", &value)?;
            if value.is_empty() {
                return Err("--language: expected a grammar name or plain".to_owned());
            }
            language = Some(value.to_owned());
        } else if argument == "--fragment" {
            fragment = true;
        } else if let Some(value) = strip_ascii_prefix(&argument, "--id=") {
            let value = require_utf8("--id", &value)?;
            if !html::valid_id(value) {
                return Err(format!(
                    "--id={value}: an id is a letter, then letters, digits, - and _"
                ));
            }
            options.id = Some(value.to_owned());
        } else if let Some(value) = strip_ascii_prefix(&argument, "--height=") {
            let value = require_utf8("--height", &value)?;
            let height = value
                .parse::<u32>()
                .ok()
                .filter(|&px| px >= html::MIN_HEIGHT)
                .ok_or_else(|| {
                    format!(
                        "--height={value}: height must be an integer of at least {} pixels",
                        html::MIN_HEIGHT
                    )
                })?;
            options.height = Some(height);
        } else if argument == "--no-line-numbers" {
            options.line_numbers = false;
        } else if argument == "--no-header" {
            options.header = false;
        } else if starts_with_double_dash(&argument) || input.is_some() {
            return Err(format!("{}: unknown argument", argument.to_string_lossy()));
        } else if argument.is_empty() {
            return Err("input file path must not be empty".to_owned());
        } else {
            input = Some(PathBuf::from(argument));
        }
    }

    Ok(Arguments {
        input: input.ok_or("missing input file")?,
        output: output.ok_or("missing --output")?,
        formats,
        default_formats,
        title,
        language,
        fragment,
        options,
    })
}

fn strip_ascii_prefix(argument: &OsStr, prefix: &str) -> Option<OsString> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        argument
            .as_bytes()
            .strip_prefix(prefix.as_bytes())
            .map(|rest| OsStr::from_bytes(rest).to_os_string())
    }
    #[cfg(not(unix))]
    {
        argument
            .to_str()
            .and_then(|text| text.strip_prefix(prefix))
            .map(OsString::from)
    }
}

fn starts_with_double_dash(argument: &OsStr) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        argument.as_bytes().starts_with(b"--")
    }
    #[cfg(not(unix))]
    {
        argument.to_str().is_some_and(|text| text.starts_with("--"))
    }
}

fn require_utf8<'a>(flag: &str, value: &'a OsStr) -> Result<&'a str, String> {
    value
        .to_str()
        .ok_or_else(|| format!("{flag}: expected valid UTF-8"))
}

/// Inputs required to render a code view.
pub struct Inputs<'a> {
    /// Source file text.
    pub source: &'a str,
    /// Title shown in the header bar and HTML `<title>`.
    pub title: &'a str,
    /// Resolved file format (badge label and optional Arborium grammar name).
    pub format: &'a Format,
}

/// Renders `inputs` as a standalone HTML page or, when `fragment` is `true`, a
/// self-contained HTML fragment.
///
/// # Errors
///
/// Returns an error if `options.id` is not a valid CSS root id, `options.height`
/// is smaller than [`html::MIN_HEIGHT`], or Arborium does not support the
/// format's grammar or fails to highlight the source.
pub fn render(
    inputs: &Inputs<'_>,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    if let Some(px) = options.height
        && px < html::MIN_HEIGHT
    {
        return Err(format!(
            "invalid height {px}: height must be at least {} pixels",
            html::MIN_HEIGHT
        ));
    }
    let id = match options.id.as_deref() {
        Some(id) => {
            if !html::valid_id(id) {
                return Err(format!(
                    "invalid id `{id}`: an id is a letter, then letters, digits, - and _"
                ));
            }
            id.to_owned()
        }
        None => {
            let height_bytes = options.height.unwrap_or(0).to_le_bytes();
            let flags = [u8::from(options.line_numbers), u8::from(options.header)];
            let digest = html::digest(&[
                inputs.title.as_bytes(),
                inputs.format.label.as_bytes(),
                inputs.format.data_language().as_bytes(),
                inputs.source.as_bytes(),
                &height_bytes,
                &flags,
            ]);
            html::default_id(inputs.title, &digest)
        }
    };
    let lines = highlight::highlight_lines(inputs.source, inputs.format.grammar.as_deref())?;
    let trailing_newline = inputs.source.ends_with('\n') || inputs.source.ends_with('\r');
    let view = html::fragment(
        inputs.title,
        inputs.format,
        &lines,
        trailing_newline,
        &id,
        options,
    );
    if fragment {
        return Ok(view);
    }
    Ok(html::page(inputs.title, &view))
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::fs;
    use std::path::Path;

    use crate::highlight::{Format, FormatTable};
    use crate::{Inputs, html, parse, render};

    fn default_table() -> FormatTable {
        let path = env::var("FORMATS_BINPB").expect("FORMATS_BINPB env");
        let bytes = fs::read(&path).expect("read formats.binpb");
        FormatTable::decode(&bytes).expect("decode formats.binpb")
    }

    #[test]
    fn render_rejects_invalid_id_and_zero_height() {
        let format = Format::plain();
        for bad_id in ["", "1bad", "a, body", "a</style><script>alert(1)</script>"] {
            let result = render(
                &Inputs {
                    source: "x\n",
                    title: "t.txt",
                    format: &format,
                },
                true,
                &html::Options {
                    id: Some(bad_id.to_owned()),
                    ..html::Options::default()
                },
            );
            assert!(result.is_err(), "expected rejection for id `{bad_id}`");
        }

        for tiny_height in [0, 25, html::MIN_HEIGHT - 1] {
            let too_small = render(
                &Inputs {
                    source: "x\n",
                    title: "t.txt",
                    format: &format,
                },
                true,
                &html::Options {
                    height: Some(tiny_height),
                    ..html::Options::default()
                },
            );
            assert!(
                too_small.is_err(),
                "expected rejection for height {tiny_height}"
            );
        }

        let min_ok = render(
            &Inputs {
                source: "x\n",
                title: "t.txt",
                format: &format,
            },
            true,
            &html::Options {
                height: Some(html::MIN_HEIGHT),
                ..html::Options::default()
            },
        );
        assert!(min_ok.is_ok(), "MIN_HEIGHT must be accepted");
    }

    #[test]
    fn ledare_formats_display_domain_badges_in_gui() {
        let table = default_table();
        for (title, expected_badge) in [
            ("strongarm.bench", "Test Bench"),
            ("strongarm.spec", "Specification"),
            ("strongarm.schi", "Schematic"),
            ("cdac.schi.star", "Procedural Schematic"),
            ("strongarm.stk", "Stick Diagram"),
            ("cdac.stk.star", "Procedural Stick Diagram"),
        ] {
            let format = table.detect(Path::new(title));
            let html = render(
                &Inputs {
                    source: "x = 1\n",
                    title,
                    format: &format,
                },
                true,
                &html::Options::default(),
            )
            .unwrap();
            assert!(
                html.contains(&format!(r#"<span class="badge">{expected_badge}</span>"#)),
                "{title}: {html}"
            );
            assert!(
                !html.contains(r#"<span class="badge">Python</span>"#),
                "{title} must not show Python badge"
            );
        }
    }

    #[test]
    fn cli_argument_parsing() {
        let parsed = parse([
            "--default-formats=runfile.binpb",
            "--formats=default.binpb",
            "--formats=override.binpb",
            "blocks/strongarm/strongarm.stk",
            "--output=out.html",
            "--title=strongarm",
            "--language=starlark",
            "--fragment",
            "--id=view-1",
            "--height=420",
            "--no-line-numbers",
            "--no-header",
        ])
        .unwrap();
        assert_eq!(parsed.input, Path::new("blocks/strongarm/strongarm.stk"));
        assert_eq!(parsed.output, Path::new("out.html"));
        assert_eq!(
            parsed.default_formats.as_deref(),
            Some(Path::new("runfile.binpb"))
        );
        assert_eq!(parsed.formats.as_deref(), Some(Path::new("override.binpb")));
        assert_eq!(parsed.title.as_deref(), Some("strongarm"));
        assert_eq!(parsed.language.as_deref(), Some("starlark"));
        assert!(parsed.fragment);
        assert_eq!(parsed.options.id.as_deref(), Some("view-1"));
        assert_eq!(parsed.options.height, Some(420));
        assert!(!parsed.options.line_numbers);
        assert!(!parsed.options.header);

        for bad in [
            vec!["--output=out.html"],
            vec!["", "--output=out.html"],
            vec!["a.stk"],
            vec!["a.stk", "--output="],
            vec!["a.stk", "--output=out.html", "--formats="],
            vec!["a.stk", "--output=out.html", "--default-formats="],
            vec!["a.stk", "b.stk", "--output=out.html"],
            vec!["a.stk", "--output=out.html", "--height=0"],
            vec!["a.stk", "--output=out.html", "--height=25"],
            vec!["a.stk", "--output=out.html", "--height=79"],
            vec!["a.stk", "--output=out.html", "--id=9bad"],
            vec!["a.stk", "--output=out.html", "--language="],
            vec!["a.stk", "--output=out.html", "--nope"],
        ] {
            assert!(parse(bad.iter().copied()).is_err(), "{bad:?}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_parse_losslessly_and_non_utf8_text_flags_error() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let non_utf8_input = OsStr::from_bytes(b"bad_\xff.py");
        let non_utf8_output = OsStr::from_bytes(b"--output=out_\xfe.html");
        let parsed = parse([non_utf8_input, non_utf8_output]).unwrap();
        assert_eq!(parsed.input.as_os_str().as_bytes(), b"bad_\xff.py");
        assert_eq!(parsed.output.as_os_str().as_bytes(), b"out_\xfe.html");

        let table = default_table();
        assert_eq!(
            table.detect(&parsed.input).grammar.as_deref(),
            Some("python")
        );

        let bad_id = OsStr::from_bytes(b"--id=\xff");
        assert!(parse([OsStr::new("a.py"), OsStr::new("--output=o.html"), bad_id]).is_err());
    }
}
