// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn an_error_renders_at_its_place_then_each_caller() {
    let text = "def f():\n    g()\nf()\n";
    let diagnostic = Diagnostic::at(
        &Place {
            call: 13..16,
            callers: std::iter::once(17..20).collect(),
        },
        "it fails",
    );
    assert_eq!(
        diagnostic.render("x.star", text),
        "x.star:2:5: it fails\n    g()\n    ^^^\nx.star:3:1: called here\nf()\n^^^\n"
    );
}

#[test]
fn an_error_of_the_whole_run_renders_with_its_path_alone() {
    assert_eq!(
        Diagnostic::nowhere("too long").render("x.star", "pass\n"),
        "x.star: too long\n"
    );
}
