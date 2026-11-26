//! `parse` held to CPython 3.12's `float` of a str; listing_parity in
//! scratch holds it to `float` itself on a fuzzed corpus.

use super::*;

#[test]
fn a_number_is_read_as_float_reads_it() {
    for (text, value) in [
        ("1", 1.0),
        (" 1.5 ", 1.5),
        ("\t-2e3\n", -2000.0),
        ("+.5", 0.5),
        ("5.", 5.0),
        ("1_000", 1000.0),
        ("1e5_0", 1e50),
        ("１２", 12.0),
        ("١٫", f64::NAN),
        ("\u{2003}3\u{3000}", 3.0),
        ("1e400", f64::INFINITY),
        ("-1e400", f64::NEG_INFINITY),
        ("1e-400", 0.0),
        ("InFiNiTy", f64::INFINITY),
        ("-inf", f64::NEG_INFINITY),
        ("0.1", 0.1),
        ("2.2250738585072011e-308", 2.225_073_858_507_201e-308),
    ] {
        let found = parse(text);
        if value.is_nan() {
            assert_eq!(found, None, "{text:?}");
        } else {
            assert_eq!(found.map(f64::to_bits), Some(value.to_bits()), "{text:?}");
        }
    }
    assert!(parse("NaN").is_some_and(f64::is_nan));
    assert!(parse("-nan").is_some_and(f64::is_nan));
}

#[test]
fn what_float_refuses_is_refused() {
    for text in [
        "", " ", ".", "e5", "1e", "1e+", "1.2.3", "_1", "1_", "1__0", "1_.5", "1._5", "0x10",
        "1 2", "- 1", "\u{1c}1", "inf_", "nan1", "infinit", "1d", "١٫٥",
    ] {
        assert_eq!(parse(text), None, "{text:?}");
    }
    assert_eq!(
        refusal("1.2.3"),
        "could not convert string to float: '1.2.3'"
    );
}

#[test]
fn digits_past_the_exponent_s_bound_are_read_whole() {
    // A digit and 655,360 noughts, of an exponent that undoes them: 1.0 in
    // CPython, where Rust's parser bounds the exponent and gave inf.
    let ones = format!("1{}e-655360", "0".repeat(655_360));
    assert_eq!(parse(&ones), Some(1.0));
    // The point inside the digits, of an exponent past the bound.
    let inside = format!("0.{}1e655360", "0".repeat(655_359));
    assert_eq!(parse(&inside), Some(1.0));
    let tiny = format!("0.{}1", "0".repeat(400));
    assert_eq!(parse(&tiny), Some(0.0));
    assert_eq!(
        parse(&format!("-{tiny}")).map(f64::to_bits),
        Some((-0.0f64).to_bits())
    );
    assert_eq!(parse("1e99999999999999999999999999"), Some(f64::INFINITY));
    assert_eq!(parse("1e-99999999999999999999999999"), Some(0.0));
    assert_eq!(parse("-0e5").map(f64::to_bits), Some((-0.0f64).to_bits()));
    // Many significant digits, rounded as their whole says.
    let halfway = format!("9007199254740993{}", "0".repeat(1000));
    assert_eq!(parse(&format!("{halfway}e-1000")), Some(9007199254740992.0));
    let above = format!("90071992547409930{}1e-1002", "0".repeat(1000));
    assert_eq!(parse(&above), Some(9007199254740994.0));
}
