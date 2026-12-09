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
fn a_name_writes_the_selectors_delimiters_escaped_and_reads_back_whole() {
    assert_eq!(select::escape("a%/@:b"), "a%25%2F%40%3Ab");
    assert_eq!(select::escape("δ, 1x"), "δ, 1x");
    for name in ["a%/@:b", "p%25q", "δ/2", "#0"] {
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
fn a_label_that_holds_a_delimiter_is_named_by_it_escaped() {
    // Labels that hold `@`, `/`, `:` and `%`, beside one that the first
    // two begin with: each is its own line, by its escaped name, and a
    // raw `@` names a condition.
    let spec: &'static str = Box::leak(
        SPEC.replace(
            "                at_least(gain.gain, r().min_gain, label = \"gain\", doc = \"In dB.\"),\n                at_least(gain.high, r().high_per_supply * condition().vdd, label = \"high\"),\n",
            "                at_least(gain.gain, r().min_gain, label = \"offset\"),\n                at_least(gain.gain, r().min_gain, label = \"offset@hot\"),\n                at_least(gain.gain, r().min_gain, label = \"offset@1\"),\n                at_least(gain.gain, r().min_gain, label = \"a/b\"),\n                at_least(gain.gain, r().min_gain, label = \"x:y\"),\n                at_least(gain.gain, r().min_gain, label = \"p%q\"),\n",
        )
        .into_boxed_str(),
    );
    let view = made_of(spec, None, None).expect("a view");
    let resolve = |selector: &str| select::resolve(&view, selector);
    let ok = |key: &str| Ok(key.to_string());
    let keys = select::keys(&view);
    for key in [
        "result:response/offset%40hot",
        "result:response/offset%401@2",
        "result:response/a%2Fb",
        "result:response/x%3Ay",
        "result:response/p%25q",
        "how:response/a%2Fb",
    ] {
        assert!(keys.contains(&key.to_string()), "{key} {keys:?}");
    }
    assert_eq!(
        resolve("response/offset%40hot"),
        ok("result:response/offset%40hot")
    );
    assert!(resolve("response/offset@hot").is_err());
    assert_eq!(resolve("response/offset@1"), ok("result:response/offset@1"));
    assert_eq!(
        resolve("#result:response/offset%401@1"),
        ok("result:response/offset%401@1")
    );
    assert_eq!(resolve("response/a%2fb"), ok("result:response/a%2Fb"));
    assert_eq!(resolve("how:response/x%3Ay"), ok("how:response/x%3Ay"));
    assert_eq!(resolve("response/p%25q"), ok("result:response/p%25q"));
    assert_eq!(resolve("response/p%q"), ok("result:response/p%25q"));
    // Encoded, the delimiters are a name's.
    assert!(resolve("result%3Aresponse%2Fa%2Fb").is_err());
    // A measure's readers link each line by its escaped name.
    let page = crate::html::render(&view, &crate::html::Options::default(), true, "");
    assert!(
        page.contains("data-go=\"result:response/a%2Fb\""),
        "a reader's link"
    );
    assert!(
        page.contains("data-limit=\"response/x%3Ay\""),
        "a limit's account"
    );
}
