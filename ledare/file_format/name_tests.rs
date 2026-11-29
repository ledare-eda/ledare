// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn a_name_is_a_canonical_identifier_and_no_keyword() {
    for name in [
        "pair",
        "_spare",
        "row2",
        "R",
        "rés",
        "Ω1",
        "über_tail",
        "match",
        "_",
    ] {
        assert!(is_name(name), "{name}");
    }
    for text in [
        "",
        "2rows",
        "pair.a",
        "load-side",
        "a b",
        "if",
        "None",
        "lambda",
        // Not in NFKC: Python reads them as `fix` and `R2`.
        "ﬁx",
        "R²",
    ] {
        assert!(!is_name(text), "{text}");
    }
}

#[test]
fn an_identifier_is_underscore_or_xid_start_then_xid_continue() {
    for text in [
        "_", "_spare", "pair", "row2", "ström", "if", "None", "Ⅻx", "\u{1c89}", "ﬁx",
    ] {
        assert!(is_identifier(text), "{text}");
    }
    for text in ["", "2rows", "pair.a", "load-side", "a b", "²x", "R²"] {
        assert!(!is_identifier(text), "{text}");
    }
}
