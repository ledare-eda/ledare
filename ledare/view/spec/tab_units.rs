// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the Schematic tab's module, js/tab_schematic.mjs, of its
//! template, js/tab_schematic.template.mjs: each string `"@unit:<word>@"`
//! the unit of the quantity that a capture's listing names `<word>`, as
//! `sim_capture::LISTED` states it, which a look's `devices.arrow` states too
//! (proposals/done/looks.md, step 6). So the tab names no unit of a listed
//! quantity of its own, and its module is the text that it was written as
//! before, a literal where the template has a placeholder, which esbuild
//! bundles to the same bytes.
//!
//! Usage: `tab_units [--bazel-bindir <dir>] <template> <out>`, the first as
//! `js_run_binary` passes it every tool, which the build runs it by, as the
//! lint of PDKs' names reads a JavaScript source of such a target alone.
//! Refused: a placeholder of a word that no listing holds, and one that isn't
//! closed.

use std::process::ExitCode;

/// What opens a placeholder, after its string's quote.
const OPEN: &str = "\"@unit:";

/// `template` with each placeholder, `"@unit:<word>@"`, replaced by the
/// unit of the listed quantity `<word>`, quoted; or why one can't be.
fn filled(template: &str) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(at) = rest.find(OPEN) {
        out.push_str(&rest[..at]);
        let after = &rest[at + OPEN.len()..];
        let end = after
            .find("@\"")
            .filter(|end| !after[..*end].contains(['"', '\n']))
            .ok_or_else(|| {
                format!(
                    "a placeholder that isn't closed: {}",
                    after.lines().next().unwrap_or_default()
                )
            })?;
        let word = &after[..end];
        let unit = sim_capture::unit(word)
            .ok_or_else(|| format!("{word} is no quantity that a capture's listing holds"))?;
        out.push('"');
        out.push_str(unit);
        out.push('"');
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    Ok(out)
}

fn main() -> ExitCode {
    let mut arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments
        .first()
        .is_some_and(|first| first == "--bazel-bindir")
    {
        arguments.drain(..2.min(arguments.len()));
    }
    let [template, out] = arguments.as_slice() else {
        eprintln!("usage: tab_units [--bazel-bindir <dir>] <template> <out>");
        return ExitCode::FAILURE;
    };
    let written = std::fs::read_to_string(template)
        .map_err(|error| format!("{template}: {error}"))
        .and_then(|text| filled(&text).map_err(|why| format!("{template}: {why}")))
        .and_then(|text| std::fs::write(out, text).map_err(|error| format!("{out}: {error}")));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::filled;

    #[test]
    fn each_placeholder_is_its_quantitys_unit() {
        assert_eq!(
            filled(r#"eng(v, "@unit:vds@") + eng(g, "@unit:gm@"), eng(a, "@unit:i@")"#),
            Ok(r#"eng(v, "V") + eng(g, "S"), eng(a, "A")"#.to_string())
        );
        // A comment that names one without its quotes is left as it is.
        assert_eq!(
            filled("// each `@unit:vgs@`\n"),
            Ok("// each `@unit:vgs@`\n".to_string())
        );
    }

    #[test]
    fn a_word_that_no_listing_holds_and_an_open_placeholder_are_refused() {
        assert_eq!(
            filled(r#"eng(v, "@unit:volts@")"#),
            Err("volts is no quantity that a capture's listing holds".to_string())
        );
        assert!(filled("eng(v, \"@unit:vds)\n").is_err());
    }
}
