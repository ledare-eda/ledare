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
