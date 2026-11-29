// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The top-level tab view, the crate `tab_view`: composes multiple Ledare
//! viewer HTML fragments under a page-level document tab bar that sits visually
//! one level above the segmented controls and pill tabs inside individual
//! views.
//!
//! Standalone pages supply Alpine once via
//! [`view_common::html::page_with_alpine`]; with `--fragment`, only the
//! self-contained Declarative Shadow DOM fragment is emitted so tab views can
//! themselves be embedded in another host.

#![deny(missing_docs)]

pub mod html;

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

/// One titled HTML fragment placed in its own tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab<'a> {
    /// Tab title displayed in the tab bar.
    pub title: &'a str,
    /// Self-contained HTML fragment rendered inside the tab panel.
    pub fragment: &'a str,
}

/// One parsed `--tab=<title>=<fragment.html>` CLI argument.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabArg {
    /// Tab title displayed in the tab bar.
    pub title: String,
    /// Path to the HTML fragment file.
    pub path: PathBuf,
}

/// Parsed CLI arguments for `tab_view`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arguments {
    /// Ordered list of titled fragment inputs (non-empty).
    pub tabs: Vec<TabArg>,
    /// Output HTML file path.
    pub output: PathBuf,
    /// Optional HTML `<title>` for standalone pages; defaults to the tab titles
    /// joined with ` · `.
    pub title: Option<String>,
    /// Whether to write the fragment alone, without a surrounding HTML page or
    /// Alpine.
    pub fragment: bool,
    /// Fragment rendering options.
    pub options: html::Options,
}

/// CLI usage message printed on argument errors.
pub const USAGE: &str = "usage: tab_view --tab=<title>=<fragment.html>... \
    --output=<view.html> [--title=<name>] [--active=<index>] [--fragment] [--id=<id>]";

/// Parses CLI arguments, excluding `argv[0]`.
///
/// Path values (`--output` and the path portion of `--tab`) preserve raw OS
/// bytes so valid non-UTF-8 Unix filenames do not panic; text values (`--title`,
/// `--id`, `--active`, and the title portion of `--tab`) require valid UTF-8.
///
/// # Errors
///
/// Returns an error message on unknown arguments, duplicate scalar flags,
/// missing `--tab` or `--output`, out-of-range `--active`, or invalid flag
/// values.
pub fn parse<I, S>(arguments: I) -> Result<Arguments, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut tabs = Vec::new();
    let mut output = None;
    let mut title = None;
    let mut active = None;
    let mut fragment = false;
    let mut id = None;

    for raw in arguments {
        let argument: OsString = raw.into();
        if let Some(value) = strip_ascii_prefix(&argument, "--tab=") {
            tabs.push(parse_tab(&value)?);
        } else if let Some(value) = strip_ascii_prefix(&argument, "--output=") {
            if output.is_some() {
                return Err("--output is given twice".to_owned());
            }
            if value.is_empty() {
                return Err("--output: expected a file path".to_owned());
            }
            output = Some(PathBuf::from(value));
        } else if let Some(value) = strip_ascii_prefix(&argument, "--title=") {
            if title.is_some() {
                return Err("--title is given twice".to_owned());
            }
            title = Some(require_utf8("--title", &value)?.to_owned());
        } else if let Some(value) = strip_ascii_prefix(&argument, "--active=") {
            if active.is_some() {
                return Err("--active is given twice".to_owned());
            }
            let text = require_utf8("--active", &value)?;
            let index = text
                .parse::<usize>()
                .map_err(|_| format!("--active={text}: expected a non-negative integer index"))?;
            active = Some(index);
        } else if argument == "--fragment" {
            fragment = true;
        } else if let Some(value) = strip_ascii_prefix(&argument, "--id=") {
            if id.is_some() {
                return Err("--id is given twice".to_owned());
            }
            let text = require_utf8("--id", &value)?;
            if !html::valid_id(text) {
                return Err(format!(
                    "--id={text}: an id is a letter, then letters, digits, - and _"
                ));
            }
            id = Some(text.to_owned());
        } else {
            return Err(format!("{}: unknown argument", argument.to_string_lossy()));
        }
    }

    if tabs.is_empty() {
        return Err("missing --tab (at least one tab is required)".to_owned());
    }
    let active_index = active.unwrap_or(0);
    if active_index >= tabs.len() {
        return Err(format!(
            "--active={active_index}: tab index out of range for {} tab{}",
            tabs.len(),
            if tabs.len() == 1 { "" } else { "s" }
        ));
    }

    Ok(Arguments {
        tabs,
        output: output.ok_or("missing --output")?,
        title,
        fragment,
        options: html::Options {
            id,
            active: active_index,
        },
    })
}

fn parse_tab(value: &OsStr) -> Result<TabArg, String> {
    let Some((raw_title, raw_path)) = split_once_equals(value) else {
        return Err(format!(
            "--tab={}: expected --tab=<title>=<fragment.html>",
            value.to_string_lossy()
        ));
    };
    let title = require_utf8("--tab", &raw_title)?;
    if title.is_empty() {
        return Err("--tab: title must not be empty".to_owned());
    }
    if raw_path.is_empty() {
        return Err(format!(
            "--tab={title}=: fragment file path must not be empty"
        ));
    }
    Ok(TabArg {
        title: title.to_owned(),
        path: PathBuf::from(raw_path),
    })
}

fn split_once_equals(value: &OsStr) -> Option<(OsString, OsString)> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let bytes = value.as_bytes();
        let pos = bytes.iter().position(|&b| b == b'=')?;
        Some((
            OsStr::from_bytes(&bytes[..pos]).to_os_string(),
            OsStr::from_bytes(&bytes[pos + 1..]).to_os_string(),
        ))
    }
    #[cfg(not(unix))]
    {
        let text = value.to_str()?;
        let (left, right) = text.split_once('=')?;
        Some((OsString::from(left), OsString::from(right)))
    }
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

fn require_utf8<'a>(flag: &str, value: &'a OsStr) -> Result<&'a str, String> {
    value
        .to_str()
        .ok_or_else(|| format!("{flag}: expected valid UTF-8"))
}

/// Renders `tabs` as a standalone HTML page (embedding Alpine once) or, when
/// `fragment` is `true`, a self-contained Declarative Shadow DOM fragment.
///
/// # Errors
///
/// Returns an error if `tabs` is empty, `options.active` is out of range, or
/// `options.id` is not a valid HTML/CSS identifier.
pub fn render(
    tabs: &[Tab<'_>],
    title: Option<&str>,
    fragment: bool,
    options: &html::Options,
) -> Result<String, String> {
    if tabs.is_empty() {
        return Err("at least one tab is required".to_owned());
    }
    if options.active >= tabs.len() {
        return Err(format!(
            "active tab index {} is out of range for {} tab{}",
            options.active,
            tabs.len(),
            if tabs.len() == 1 { "" } else { "s" }
        ));
    }
    let default_title = || {
        tabs.iter()
            .map(|tab| tab.title)
            .collect::<Vec<_>>()
            .join(" \u{b7} ")
    };
    let page_title = match title {
        Some(t) if !t.is_empty() => t.to_owned(),
        _ => default_title(),
    };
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
            let active_bytes = u64::try_from(options.active)
                .unwrap_or(u64::MAX)
                .to_le_bytes();
            let mut parts: Vec<&[u8]> = Vec::with_capacity(tabs.len() * 2 + 1);
            for tab in tabs {
                parts.push(tab.title.as_bytes());
                parts.push(tab.fragment.as_bytes());
            }
            parts.push(&active_bytes);
            let digest = html::digest(&parts);
            html::default_id(&page_title, &digest)
        }
    };
    let view = html::fragment(tabs, &id, options.active);
    if fragment {
        return Ok(view);
    }
    Ok(html::page(&page_title, &view))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::{Tab, html, parse, render};

    #[test]
    fn parses_tabs_and_flags() {
        let parsed = parse([
            "--tab=Schematic=a/schem.html",
            "--tab=Layout (sky130A)=b/lay=out.html",
            "--tab=Spec=c/spec.html",
            "--output=out/tabs.html",
            "--title=Miller OTA",
            "--active=2",
            "--fragment",
            "--id=tabs-1",
        ])
        .unwrap();
        assert_eq!(parsed.tabs.len(), 3);
        assert_eq!(parsed.tabs[0].title, "Schematic");
        assert_eq!(parsed.tabs[0].path, Path::new("a/schem.html"));
        assert_eq!(parsed.tabs[1].title, "Layout (sky130A)");
        assert_eq!(parsed.tabs[1].path, Path::new("b/lay=out.html"));
        assert_eq!(parsed.tabs[2].title, "Spec");
        assert_eq!(parsed.tabs[2].path, Path::new("c/spec.html"));
        assert_eq!(parsed.output, Path::new("out/tabs.html"));
        assert_eq!(parsed.title.as_deref(), Some("Miller OTA"));
        assert!(parsed.fragment);
        assert_eq!(parsed.options.active, 2);
        assert_eq!(parsed.options.id.as_deref(), Some("tabs-1"));
    }

    #[test]
    fn rejects_invalid_arguments() {
        for bad in [
            vec!["--output=out.html"],
            vec!["--tab=A=a.html"],
            vec!["--tab=A", "--output=out.html"],
            vec!["--tab==a.html", "--output=out.html"],
            vec!["--tab=A=", "--output=out.html"],
            vec!["--tab=A=a.html", "--output="],
            vec!["--tab=A=a.html", "--output=1.html", "--output=2.html"],
            vec![
                "--tab=A=a.html",
                "--output=o.html",
                "--title=x",
                "--title=y",
            ],
            vec!["--tab=A=a.html", "--output=o.html", "--id=a", "--id=b"],
            vec![
                "--tab=A=a.html",
                "--output=o.html",
                "--active=0",
                "--active=0",
            ],
            vec!["--tab=A=a.html", "--output=o.html", "--active=1"],
            vec!["--tab=A=a.html", "--output=o.html", "--active=-1"],
            vec!["--tab=A=a.html", "--output=o.html", "--id=9bad"],
            vec!["--tab=A=a.html", "--output=o.html", "--unknown"],
            vec!["--tab=A=a.html", "--output=o.html", "stray.html"],
        ] {
            assert!(parse(bad.iter().copied()).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn render_rejects_empty_tabs_bad_active_and_bad_id() {
        assert!(render(&[], None, true, &html::Options::default()).is_err());
        let tabs = [Tab {
            title: "A",
            fragment: "<div>a</div>",
        }];
        assert!(
            render(
                &tabs,
                None,
                true,
                &html::Options {
                    id: None,
                    active: 1,
                },
            )
            .is_err()
        );
        for bad_id in ["", "1bad", "a b", "a</script>"] {
            assert!(
                render(
                    &tabs,
                    None,
                    true,
                    &html::Options {
                        id: Some(bad_id.to_owned()),
                        active: 0,
                    },
                )
                .is_err(),
                "expected rejection for id `{bad_id}`"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_paths_parse_losslessly_and_non_utf8_titles_error() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;

        let tab_arg = OsStr::from_bytes(b"--tab=Schematic=frag_\xff.html");
        let out_arg = OsStr::from_bytes(b"--output=out_\xfe.html");
        let parsed = parse([tab_arg, out_arg]).unwrap();
        assert_eq!(parsed.tabs[0].title, "Schematic");
        assert_eq!(
            parsed.tabs[0].path.as_os_str().as_bytes(),
            b"frag_\xff.html"
        );
        assert_eq!(parsed.output.as_os_str().as_bytes(), b"out_\xfe.html");

        let bad_title = OsStr::from_bytes(b"--tab=bad_\xff=frag.html");
        assert!(parse([bad_title, OsStr::new("--output=out.html")]).is_err());
    }
}
