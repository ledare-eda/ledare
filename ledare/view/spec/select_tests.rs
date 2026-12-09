// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Selectors: what `--focus` and a link name, of the bench and of the results.

use spec_report_rust_proto::ledare::spec_report::Netlist;

use crate::select;
use crate::testing::*;

#[test]
fn a_selector_names_a_key_or_the_nearest_thing_of_the_one_view() {
    let view = made();
    let resolve = |selector: &str| select::resolve(&view, selector);
    let ok = |key: &str| Ok(key.to_string());
    // A line, without results too, and of a removed section the nearest.
    assert_eq!(resolve("response/gain"), ok("result:response/gain"));
    assert_eq!(resolve("expect:response/high"), ok("result:response/high"));
    assert_eq!(resolve("response"), ok("test:response"));
    assert_eq!(resolve("test:response"), ok("test:response"));
    // A measurement and a fixture: the first line that it measures, under
    // "How it is measured".
    assert_eq!(resolve("#gain"), ok("how:response/gain"));
    assert_eq!(resolve("measurement:gain"), ok("how:response/gain"));
    assert_eq!(resolve("fixture:follower"), ok("how:response/gain"));
    // The hooks and the opening page: what the results rest on.
    assert_eq!(resolve("state:follower"), ok("rest"));
    assert_eq!(resolve("overview"), ok("rest"));
    assert_eq!(resolve("list:bench"), ok("results"));
    assert_eq!(resolve("results"), ok("results"));
    assert!(resolve("nothing").is_err());
    assert!(resolve("response/nothing").is_err());
    assert!(resolve("measurement:nothing").is_err());
}

#[test]
fn a_cell_is_named_by_its_conditions_index_or_its_words() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let resolve = |selector: &str| select::resolve(&view, selector);
    assert_eq!(
        resolve("response/gain@1"),
        Ok("result:response/gain@1".to_string())
    );
    assert_eq!(
        resolve("response/gain@ss,-40"),
        Ok("result:response/gain@2".to_string())
    );
    assert_eq!(
        resolve("response/gain@tt,125C"),
        Ok("result:response/gain@1".to_string())
    );
    assert_eq!(
        resolve("response/gain@worst"),
        Ok("result:response/gain@1".to_string())
    );
    assert!(resolve("response/gain@tt").is_err());
    assert!(resolve("response/gain@9").is_err());
    assert_eq!(resolve("results"), Ok("results".to_string()));
}

#[test]
fn a_line_of_the_results_is_its_selector_where_the_view_has_them() {
    let view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let resolve = |selector: &str| select::resolve(&view, selector);
    assert_eq!(
        resolve("response/gain"),
        Ok("result:response/gain".to_string())
    );
    assert_eq!(
        resolve("expect:response/gain"),
        Ok("result:response/gain".to_string())
    );
    // A line that the report holds no measurement of is one too, not
    // checked.
    assert_eq!(
        resolve("response/high"),
        Ok("result:response/high".to_string())
    );
    let keys = select::keys(&view);
    assert!(keys.contains(&"result:response/gain".to_string()));
    assert!(keys.contains(&"result:response/gain@3".to_string()));
}

#[test]
fn a_rows_name_writes_what_a_selector_reads_otherwise_escaped_and_reads_back_whole() {
    assert_eq!(select::escape("a%/@:b"), "a%25%2F%40%3Ab");
    assert_eq!(
        select::escape(" a\tb\u{a0}c\u{feff}\u{85}"),
        "%20a%09b%C2%A0c%EF%BB%BF%C2%85"
    );
    // A label's characters, an id's and a net's are as written.
    assert_eq!(
        select::escape("dc_gain-at_{}#0.3.x[1]δ"),
        "dc_gain-at_{}#0.3.x[1]δ"
    );
    for name in ["a%/@:b", "p%25q", "δ/2", "#0", " held ", "a\tb"] {
        assert_eq!(select::unescape(&select::escape(name)), name);
    }
    // Small letters too, and of what is no percent-encoding of UTF-8 text,
    // as written, as `decodeURIComponent` leaves it.
    assert_eq!(select::unescape("a%2fb%C3%a9"), "a/bé");
    for written in ["p%q", "a%2", "%E0%A4%A", "%C3", "%FF", "%"] {
        assert_eq!(select::unescape(written), written);
    }
}

#[test]
fn a_conditions_number_is_digits_signed_with_a_point_and_an_exponent() {
    for (written, value) in [
        ("125", 125.0),
        ("-40", -40.0),
        ("+1.", 1.0),
        (".5", 0.5),
        ("1.25e2", 125.0),
        ("1E-1", 0.1),
    ] {
        assert_eq!(select::number(written), Some(value), "{written}");
    }
    for written in [
        "", ".", "+", "1e", "0x7d", "inf", "NaN", "Infinity", " 1", "1 ", "1_0",
    ] {
        assert_eq!(select::number(written), None, "{written}");
    }
}

#[test]
fn a_row_whose_key_holds_a_delimiter_is_named_by_it_escaped() {
    // Rows of a key that only the run knows, which holds `@`, `/`, `:`,
    // `%` or space, beside one that the first two begin with: each is its
    // own line, by its escaped name, and a raw `@` names a condition.
    let mut view = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let results = view.schematic.as_option_mut().expect("results");
    let gain = results
        .lines
        .iter()
        .find(|l| l.test == "response" && l.label == "gain")
        .expect("gain")
        .clone();
    for label in [
        "gain@hot",
        "gain@1",
        "gain_a/b",
        "gain_x:y",
        "gain_p%q",
        "gain_ held ",
    ] {
        results.lines.push(crate::proto::Line {
            label: label.into(),
            ..gain.clone()
        });
    }
    let resolve = |selector: &str| select::resolve(&view, selector);
    let ok = |key: &str| Ok(key.to_string());
    let keys = select::keys(&view);
    for key in [
        "result:response/gain%40hot",
        "result:response/gain%401@2",
        "result:response/gain_a%2Fb",
        "result:response/gain_x%3Ay",
        "result:response/gain_p%25q",
        "result:response/gain_%20held%20",
        "how:response/gain_a%2Fb",
        "test:response",
    ] {
        assert!(keys.contains(&key.to_string()), "{key} {keys:?}");
    }
    assert_eq!(
        resolve("response/gain%40hot"),
        ok("result:response/gain%40hot")
    );
    assert!(resolve("response/gain@hot").is_err());
    assert_eq!(resolve("response/gain@1"), ok("result:response/gain@1"));
    assert_eq!(
        resolve("#result:response/gain%401@1"),
        ok("result:response/gain%401@1")
    );
    assert_eq!(
        resolve("response/gain_a%2fb"),
        ok("result:response/gain_a%2Fb")
    );
    assert_eq!(
        resolve("how:response/gain_x%3Ay"),
        ok("how:response/gain_x%3Ay")
    );
    assert_eq!(
        resolve("response/gain_p%25q"),
        ok("result:response/gain_p%25q")
    );
    assert_eq!(
        resolve("response/gain_p%q"),
        ok("result:response/gain_p%25q")
    );
    assert_eq!(
        resolve(" result:response/gain_%20held%20 "),
        ok("result:response/gain_%20held%20")
    );
    // Encoded, the delimiters are a name's.
    assert!(resolve("result%3Aresponse%2Fgain_a%2Fb").is_err());
    // A condition's words decoded, as a URL's hash encodes them.
    assert_eq!(
        resolve("response/gain@ss,%20-40%20%C2%B0C"),
        ok("result:response/gain@2")
    );
}
