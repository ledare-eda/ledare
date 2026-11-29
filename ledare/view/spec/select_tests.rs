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
