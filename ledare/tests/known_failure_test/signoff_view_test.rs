// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Verifies the `LedareSignoffView` build action (`name_<pdk>_signoff_view`)
//! on Ledare's own fixtures (`unfinished` on two PDKs, including failing
//! `gf180mcuD`, and `mismatched` on `gf180mcuD`), comparing the built page
//! line-by-line against its decoded `SignoffTable` protobuf:
//! - Every rating matches the data.
//! - Every held-item share, over count, accepted count, and Worst column uses
//!   the single share direction (`Item.ratio`, never `Worst.ratio` on `least`
//!   lines).
//! - Every item's acceptance flag matches `!Item.accepted_by.is_empty()` and
//!   unheld items never populate `value_limit_text`.
//! - Every line's check, result words, what checked it, rating, and resting
//!   words appear in the static no-JS fallback.

use std::collections::HashSet;
use std::path::PathBuf;

use buffa::Message;
use runfiles::Runfiles;
use serde_json::Value;
use signoff_table_rust_proto::ledare::signoff::table::{
    Bound, Line, Rating, SignoffTable, sentence,
};
use signoff_view::model::{focus_from_places, format_ratio, is_statement_header, rating_words};

fn locate(rf: &Runfiles, env_var: &str) -> PathBuf {
    let rlocation = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} is set"));
    rf.rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

fn read_table(path: &PathBuf) -> SignoffTable {
    let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));
    SignoffTable::decode_from_slice(&bytes)
        .unwrap_or_else(|e| panic!("decode {}: {e}", path.display()))
}

fn read_html(path: &PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
}

fn extract_json(html: &str) -> Value {
    let marker = "<script type=\"application/json\">";
    let start = html.find(marker).expect("application/json script present") + marker.len();
    let end = html[start..]
        .find("</script>")
        .expect("closing script tag present")
        + start;
    serde_json::from_str(&html[start..end]).expect("valid inline JSON")
}

fn html_escape_minimal(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn strip_tags(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut in_tag = false;
    for ch in html.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&#39;", "'")
        .replace("&quot;", "\"")
}

fn assert_line_matches_row(line: &Line, row: &Value, pdk: &str) {
    let rating = line.rating.as_known().expect("known rating");
    let expected_rating = rating_words(rating).expect("rating words");
    assert_eq!(
        row["rating"].as_str(),
        Some(expected_rating),
        "{pdk} {:?}: rating mismatch",
        line.check
    );

    // Exclude grouping `role == "statement"` headers immediately preceding
    // `role == "gap"` items (not findings), matching the C1 gaps contract.
    let findings: Vec<_> = line
        .items
        .iter()
        .enumerate()
        .filter(|(idx, _)| !is_statement_header(&line.items, *idx))
        .map(|(_, item)| item)
        .collect();
    let over_count = findings.iter().filter(|i| i.over).count();
    let over_accepted = findings
        .iter()
        .filter(|i| i.over && !i.accepted_by.is_empty())
        .count();
    let held_items: Vec<_> = findings
        .iter()
        .copied()
        .filter(|i| i.held && !i.ratio.is_nan())
        .collect();

    if held_items.is_empty() {
        assert!(
            row.get("share").is_none(),
            "{pdk} {:?}: unexpected share",
            line.check
        );
        assert!(
            row.get("worst").is_none(),
            "{pdk} {:?}: unexpected worst",
            line.check
        );
        assert_eq!(
            row["summary_over_count"].as_u64().unwrap_or(0),
            over_count as u64,
            "{pdk} {:?}: summary_over_count",
            line.check
        );
    } else {
        let any_over = held_items.iter().any(|i| i.over);
        let mut best_over = false;
        let mut best_ratio = f64::NEG_INFINITY;
        let mut best_item = "";
        for it in held_items.iter().filter(|i| i.over || !any_over) {
            let r = if it.ratio == 0.0 { 0.0 } else { it.ratio };
            match r.total_cmp(&best_ratio) {
                std::cmp::Ordering::Greater => {
                    best_ratio = r;
                    best_over = it.over;
                    best_item = it.item.as_str();
                }
                std::cmp::Ordering::Equal if it.over && !best_over => {
                    best_over = true;
                    best_item = it.item.as_str();
                }
                _ => {}
            }
        }
        let expected_share = format_ratio(best_ratio, best_over);
        assert!(
            row["share"].get("max_share_text").is_none(),
            "{pdk} {:?}: unread ShareSummary.max_share_text must not serialize",
            line.check
        );
        let worst_dot = row["share"]["strip"]["dots"]
            .as_array()
            .expect("strip dots")
            .iter()
            .find(|d| d["worst"].as_bool() == Some(true))
            .expect("worst dot on row strip");
        assert!(
            worst_dot["tip"]
                .as_str()
                .is_some_and(|t| t.ends_with(expected_share.as_str())),
            "{pdk} {:?}: share strip worst dot {:?} must match {expected_share:?}",
            line.check,
            worst_dot["tip"]
        );
        assert_eq!(
            row["worst"]["ratio_words"].as_str(),
            Some(expected_share.as_str()),
            "{pdk} {:?}: worst ratio_words must match single share direction",
            line.check
        );
        assert_eq!(
            row["worst"]["first_item"].as_str().unwrap_or(""),
            best_item,
            "{pdk} {:?}: worst first_item",
            line.check
        );

        // "+N" comes from the line's `Worst` sentence (`Worst.items` minus the
        // shown item) when that sentence names `best_item`; otherwise 0.
        let matching_worst = (!best_item.is_empty())
            .then(|| {
                line.sentences.iter().find_map(|s| match &s.of {
                    Some(sentence::Of::Worst(w)) if w.items.iter().any(|n| n == best_item) => {
                        Some(w.as_ref())
                    }
                    _ => None,
                })
            })
            .flatten();
        let expected_more = matching_worst.map_or(0usize, |w| {
            let mut seen = HashSet::new();
            seen.insert(best_item);
            w.items
                .iter()
                .filter(|n| !n.is_empty() && seen.insert(n.as_str()))
                .count()
        });
        let expected_more_text = if expected_more > 0 {
            format!("+{expected_more}")
        } else {
            String::new()
        };
        assert_eq!(
            row["worst"]["more_count"].as_u64().unwrap_or(0),
            expected_more as u64,
            "{pdk} {:?}: worst more_count must match Worst.items minus shown item",
            line.check
        );
        assert_eq!(
            row["worst"]["more_text"].as_str().unwrap_or(""),
            expected_more_text.as_str(),
            "{pdk} {:?}: worst more_text",
            line.check
        );
        if let Some(w) = matching_worst
            && expected_more > 0
        {
            let tip = row["worst"]["more_tip"]
                .as_str()
                .expect("more_tip is a string");
            if !w.ratio_words.is_empty() {
                assert!(
                    tip.contains(&w.ratio_words),
                    "{pdk} {:?}: more_tip {tip:?} missing Worst.ratio_words {:?}",
                    line.check,
                    w.ratio_words
                );
            }
            assert!(
                tip.contains(&expected_more.to_string()),
                "{pdk} {:?}: more_tip {tip:?} missing count {expected_more}",
                line.check
            );
        } else {
            assert_eq!(
                row["worst"]["more_tip"].as_str().unwrap_or(""),
                "",
                "{pdk} {:?}: unexpected more_tip",
                line.check
            );
        }

        assert!(
            row["share"].get("over_count").is_none()
                && row["share"].get("over_accepted_count").is_none(),
            "{pdk} {:?}: unread ShareSummary counts must not serialize",
            line.check
        );

        // Row strip marks must match the distinct finite Bound::RATIO `at_most`
        // values on the line, sorted ascending, never COUNT or UNREAD bounds.
        let mut expected_marks: Vec<f64> = findings
            .iter()
            .filter(|i| i.bound.as_known() == Some(Bound::RATIO))
            .filter_map(|i| i.at_most.filter(|v| v.is_finite()))
            .map(|v| if v == 0.0 { 0.0 } else { v })
            .collect();
        expected_marks.sort_by(f64::total_cmp);
        expected_marks.dedup_by(|a, b| a.to_bits() == b.to_bits());
        let actual_marks: Vec<f64> = row["share"]["strip"]
            .get("marks")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|m| m["at"].as_f64().expect("mark.at is number"))
                    .collect()
            })
            .unwrap_or_default();
        assert_eq!(
            actual_marks, expected_marks,
            "{pdk} {:?}: row strip marks mismatch",
            line.check
        );

        // Each mark's tip names the data's items at that bound (all of them
        // up to four, then four and a count of the rest) and ends with the
        // data's words for it.
        for mark in row["share"]["strip"]
            .get("marks")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let at = mark["at"].as_f64().expect("mark.at is number");
            let tip = mark["tip"].as_str().unwrap_or("");
            let mut names: Vec<&str> = Vec::new();
            let mut words: Vec<&str> = Vec::new();
            for i in findings.iter().filter(|i| {
                i.bound.as_known() == Some(Bound::RATIO)
                    && i.at_most.is_some_and(|v| v.to_bits() == at.to_bits())
            }) {
                if !names.contains(&i.item.as_str()) {
                    names.push(&i.item);
                }
                if !i.bound_words.is_empty() && !words.contains(&i.bound_words.as_str()) {
                    words.push(&i.bound_words);
                }
            }
            assert!(
                !names.is_empty(),
                "{pdk} {:?}: a mark at {at} that no item's bound is at",
                line.check
            );
            let listed = match words.as_slice() {
                [] => tip,
                [only] => tip.strip_suffix(&format!(": {only}")).unwrap_or_else(|| {
                    panic!(
                        "{pdk} {:?}: the mark's tip {tip:?} doesn't end with the data's words {only:?}",
                        line.check
                    )
                }),
                _ => {
                    for w in &words {
                        assert!(tip.contains(w), "{pdk} {:?}: {tip:?} lacks {w:?}", line.check);
                    }
                    tip
                }
            };
            if names.len() <= 4 {
                for name in &names {
                    assert!(
                        listed.contains(name),
                        "{pdk} {:?}: the mark's tip {tip:?} doesn't name {name:?}",
                        line.check
                    );
                }
                assert!(
                    !listed.contains(" more"),
                    "{pdk} {:?}: the mark's tip {tip:?} counts more than the data has",
                    line.check
                );
            } else {
                assert!(
                    listed.ends_with(&format!(", and {} more", names.len() - 4)),
                    "{pdk} {:?}: the mark's tip {tip:?} doesn't count the other {} of {}",
                    line.check,
                    names.len() - 4,
                    names.len()
                );
                assert!(
                    names.iter().filter(|name| listed.contains(**name)).count() >= 4,
                    "{pdk} {:?}: the mark's tip {tip:?} names fewer than four of the data's items",
                    line.check
                );
            }
        }
    }

    let row_items = row
        .get("items")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert_eq!(
        row_items.len(),
        findings.len(),
        "{pdk} {:?}: item count",
        line.check
    );
    let row_over = row_items
        .iter()
        .filter(|i| i["over"].as_bool().unwrap_or(false))
        .count();
    let row_over_accepted = row_items
        .iter()
        .filter(|i| {
            i["over"].as_bool().unwrap_or(false) && i["accepted_flag"].as_bool().unwrap_or(false)
        })
        .count();
    assert_eq!(
        row_over, over_count,
        "{pdk} {:?}: item over count",
        line.check
    );
    assert_eq!(
        row_over_accepted, over_accepted,
        "{pdk} {:?}: item over_accepted count",
        line.check
    );
    let data_accepted = findings
        .iter()
        .filter(|i| !i.accepted_by.is_empty())
        .count();
    let row_accepted = row_items
        .iter()
        .filter(|i| i["accepted_flag"].as_bool() == Some(true))
        .count();
    assert_eq!(
        row_accepted, data_accepted,
        "{pdk} {:?}: accepted item count",
        line.check
    );
    // Each item's words for its bound are the data's own (`Item.bound_words`),
    // item by item; compared as sorted pairs of name and words, as the page
    // orders a line's items its own way.
    let mut data_words: Vec<(&str, &str)> = findings
        .iter()
        .map(|i| (i.item.as_str(), i.bound_words.as_str()))
        .collect();
    let mut page_words: Vec<(&str, &str)> = row_items
        .iter()
        .map(|i| {
            (
                i["item"].as_str().expect("item name"),
                i["bound_words"].as_str().unwrap_or(""),
            )
        })
        .collect();
    data_words.sort_unstable();
    page_words.sort_unstable();
    assert_eq!(
        page_words, data_words,
        "{pdk} {:?}: each item's bound words are the data's",
        line.check
    );
    let data_held_ratio_bounds = findings
        .iter()
        .filter(|i| {
            i.held
                && !i.ratio.is_nan()
                && i.bound.as_known() == Some(Bound::RATIO)
                && i.at_most.is_some_and(f64::is_finite)
        })
        .count();
    let mut marked_items = 0usize;
    for it in row_items {
        for unread in [
            "places",
            "quantity",
            "role",
            "least",
            "share",
            "infinite",
            "accepted_by",
            "bound",
            "at_most",
            "counts",
            "estimate",
        ] {
            assert!(
                it.get(unread).is_none(),
                "{pdk} {:?}: unread ItemModel.{unread} must not serialize",
                line.check
            );
        }
        if !it["held"].as_bool().unwrap_or(false) {
            assert_eq!(
                it.get("value_limit_text")
                    .and_then(Value::as_str)
                    .unwrap_or(""),
                "",
                "{pdk} {:?}: unheld item must not populate numeric value_limit_text",
                line.check
            );
        } else if let Some(istrip) = it.get("strip").and_then(Value::as_object) {
            let imarks = istrip
                .get("marks")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0);
            assert!(
                imarks <= 1,
                "{pdk} {:?}: item strip has at most one mark",
                line.check
            );
            marked_items += imarks;
        }
    }
    assert_eq!(
        marked_items, data_held_ratio_bounds,
        "{pdk} {:?}: item strip mark total mismatch",
        line.check
    );

    // Where `Line.by` is empty and `CheckedBy` carries structured metadata
    // (e.g. an opted-out or inactive `Drops` line carrying `groups` with their
    // levels), the view must preserve them in `checked_by.chips`; where
    // `Line.by` is non-empty, chips stay empty so metadata is not repeated.
    if let Some(cb) = line.checked_by.as_option() {
        let mut expected_chips: Vec<String> = Vec::new();
        if line.by.is_empty() {
            for src in &cb.sources {
                if !src.words.is_empty() {
                    if src.guideline {
                        expected_chips.push(format!("{} (guideline)", src.words));
                    } else {
                        expected_chips.push(src.words.clone());
                    }
                }
            }
            for s in &cb.states {
                expected_chips.push(format!("DC state: {s}"));
            }
            for a in &cb.activities {
                expected_chips.push(format!("activity: {a}"));
            }
            if !cb.conditions.is_empty() {
                expected_chips.push(format!("conditions: {}", cb.conditions));
            }
            if !cb.deck_guideline.is_empty() {
                expected_chips.push(format!("deck rule: {}", cb.deck_guideline));
            }
            for g in &cb.groups {
                if g.level.is_empty() {
                    expected_chips.push(g.name.clone());
                } else {
                    expected_chips.push(format!("{} ({})", g.name, g.level));
                }
            }
        }
        let actual_chips: Vec<&str> = row
            .get("checked_by")
            .and_then(|c| c.get("chips"))
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .map(|v| v.as_str().expect("chip string"))
                    .collect()
            })
            .unwrap_or_default();
        let expected_refs: Vec<&str> = expected_chips.iter().map(String::as_str).collect();
        assert_eq!(
            actual_chips, expected_refs,
            "{pdk} {:?}: checked_by.chips mismatch",
            line.check
        );
    }
}

fn json_eq_numeric(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(na), Value::Number(nb)) => na.as_f64() == nb.as_f64(),
        (Value::Array(aa), Value::Array(ab)) => {
            aa.len() == ab.len() && aa.iter().zip(ab.iter()).all(|(x, y)| json_eq_numeric(x, y))
        }
        (Value::Object(oa), Value::Object(ob)) => {
            oa.len() == ob.len()
                && oa
                    .iter()
                    .all(|(k, va)| ob.get(k).is_some_and(|vb| json_eq_numeric(va, vb)))
        }
        _ => a == b,
    }
}

fn assert_fixture_view(
    rf: &Runfiles,
    data_env: &str,
    view_env: &str,
    pdk: &str,
    has_layout: bool,
    expected_not_ok_checks: &[&str],
) -> Value {
    let table = read_table(&locate(rf, data_env));
    let html = read_html(&locate(rf, view_env));

    assert!(html.starts_with("<!DOCTYPE html>"), "standalone HTML5 page");
    assert!(html.contains("class=\"ledare-view signoff-view\""));
    assert!(html.contains("<template shadowrootmode=\"open\">"));
    assert_eq!(
        html.matches("Alpine has already been initialized").count(),
        1,
        "standalone page embeds Alpine once"
    );

    if has_layout {
        assert!(
            html.contains("<div class=\"layout-embed\" hidden>"),
            "{pdk}: expected hidden layout-embed container"
        );
        assert!(
            html.contains("class=\"ledare-view layout-view\""),
            "{pdk}: expected embedded gds_view fragment"
        );
    } else {
        assert!(
            !html.contains("<div class=\"layout-embed\""),
            "{pdk}: block with no layout must not embed layout-embed"
        );
        assert!(
            !html.contains("class=\"ledare-view layout-view\""),
            "{pdk}: block with no layout must not embed layout-view"
        );
    }

    let live_start = html
        .find("<template class=\"live\">")
        .expect("live template present");
    let static_fallback = &html[..live_start];
    let static_text = strip_tags(static_fallback);
    assert!(static_fallback.contains("<div class=\"static\">"));
    assert!(static_fallback.contains("What checked it"));

    let process = table
        .processes
        .iter()
        .find(|p| p.pdk == pdk)
        .unwrap_or_else(|| panic!("process {pdk} in data"));

    let json = extract_json(&html);
    assert!(
        json.get("pdk").is_none(),
        "unread PageModel.pdk must not serialize"
    );
    assert!(
        json["badge"]
            .as_str()
            .is_some_and(|b| b.ends_with(&format!("\u{b7} {pdk}"))),
        "{pdk}: badge names process"
    );
    assert_eq!(json["has_layout"].as_bool().unwrap_or(false), has_layout);
    assert_eq!(
        json["tabs"].as_array().map(Vec::len),
        Some(if has_layout { 2 } else { 1 })
    );
    if has_layout {
        assert_eq!(json["tabs"][0]["id"].as_str(), Some("lines"));
        assert_eq!(json["tabs"][1]["id"].as_str(), Some("layout"));
        assert_eq!(json["tabs"][1]["label"].as_str(), Some("On the layout"));
    } else {
        assert!(
            json.get("layout_groups").is_none(),
            "{pdk}: block with no layout omits layout_groups"
        );
        assert!(
            json.get("layout_unplaced").is_none(),
            "{pdk}: block with no layout omits layout_unplaced"
        );
    }

    let json_parts = json["parts"].as_array().expect("parts array");
    assert_eq!(json_parts.len(), process.parts.len());

    let mut data_not_ok_checks: Vec<&str> = Vec::new();
    let mut model_not_ok: Vec<String> = Vec::new();

    for (part, json_part) in process.parts.iter().zip(json_parts.iter()) {
        let rows = json_part["rows"].as_array().expect("rows array");
        let attn = json_part["attention_order"]
            .as_array()
            .expect("attention_order array");
        assert_eq!(attn.len(), rows.len());

        // Line-by-line check against static fallback AND live model rows.
        for line in &part.lines {
            let escaped_check = html_escape_minimal(&line.check);
            assert!(
                static_fallback.contains(&escaped_check),
                "static fallback for {pdk} missing check {:?}",
                line.check
            );
            if !line.by.is_empty() {
                let plain_by = line.by.replace('`', "");
                assert!(
                    static_text.contains(&plain_by),
                    "static fallback for {pdk} {:?} missing What checked it {:?}",
                    line.check,
                    plain_by
                );
            }
            if !line.resting.is_empty() {
                let plain_rest = line.resting.replace('`', "");
                assert!(
                    static_text.contains(&plain_rest),
                    "static fallback for {pdk} {:?} missing inline resting {:?}",
                    line.check,
                    plain_rest
                );
            }
            if line.rating.as_known() == Some(Rating::NOT_OK) {
                data_not_ok_checks.push(line.check.as_str());
            }

            if let Some(row) = rows.iter().find(|r| {
                r["folded"].as_bool() != Some(true)
                    && r["check"].as_str() == Some(line.check.as_str())
            }) {
                assert_line_matches_row(line, row, pdk);
            } else {
                // Must be a member of the folded quiet guideline-deck row.
                let in_fold = rows.iter().any(|r| {
                    r["folded"].as_bool() == Some(true)
                        && r["deck_lines"].as_array().is_some_and(|dls| {
                            dls.iter()
                                .any(|dl| dl["check"].as_str() == Some(line.check.as_str()))
                        })
                });
                assert!(
                    in_fold,
                    "{pdk}: line {:?} missing from both regular rows and folded deck",
                    line.check
                );
            }
        }

        // Verify attention_order places Not OK before OK.
        let mut saw_ok = false;
        for idx_val in attn {
            let idx = usize::try_from(idx_val.as_u64().expect("row index")).unwrap();
            let row = &rows[idx];
            let rating = row["rating"].as_str().expect("row rating");
            if rating == "Not OK" {
                assert!(!saw_ok, "Not OK row {:?} after OK row", row["check"]);
                model_not_ok.push(row["check"].as_str().unwrap().to_owned());
            } else if rating == "OK" || row["folded"].as_bool() == Some(true) {
                saw_ok = true;
            }
        }
    }

    for check in &data_not_ok_checks {
        assert!(model_not_ok.iter().any(|c| c == check));
    }
    for expected in expected_not_ok_checks {
        assert!(model_not_ok.iter().any(|c| c == expected));
    }

    // Verify `layout_groups` (`shortfalls` and `within`) and `layout_unplaced`
    // against `SignoffTable`: every listed item has a non-null `focus` matching
    // `focus_from_places`, every item with a place across all lines appears
    // ONCE in either `shortfalls` (`over`) or `within` (`!over`) in attention
    // order of lines (Rules before Guidelines), and `layout_unplaced` per-line
    // and total counts equal the data's `Item.over && focus.is_none()`.
    if has_layout {
        type ExpectedGroup<'a> = (&'a str, usize, usize, usize, usize, Vec<(&'a str, Value)>);
        let mut expected_shortfalls: Vec<ExpectedGroup<'_>> = Vec::new();
        let mut expected_within: Vec<ExpectedGroup<'_>> = Vec::new();
        let mut expected_unplaced: Vec<(&str, usize)> = Vec::new();
        let mut expected_unplaced_total = 0usize;
        let mut expected_placed_total = 0usize;
        let mut expected_placed_over = 0usize;
        let mut expected_placed_over_acc = 0usize;
        let mut expected_placed_acc = 0usize;

        let expected_shortfall_words =
            |over: usize, over_acc: usize, acc: usize, of_total: Option<usize>| -> String {
                if over == 0 {
                    return String::new();
                }
                let lead = match (over, of_total) {
                    (1, Some(t)) => format!("1 of {t} falls short"),
                    (1, None) => "1 falls short".to_owned(),
                    (n, Some(t)) => format!("{n} of {t} fall short"),
                    (n, None) => format!("{n} fall short"),
                };
                match over {
                    1 if over_acc >= 1 => format!("{lead} (accepted)"),
                    1 if acc == 0 => lead,
                    1 => format!("{lead} (not accepted)"),
                    n if over_acc >= n => format!("{lead} (all accepted)"),
                    _ if over_acc == 0 && acc == 0 => lead,
                    _ if over_acc == 0 => format!("{lead} (none accepted)"),
                    _ => format!("{lead} ({over_acc} accepted)"),
                }
            };

        let ordered_parts = process
            .parts
            .iter()
            .filter(|p| {
                p.basis.as_known()
                    == Some(signoff_table_rust_proto::ledare::signoff::table::Basis::RULE)
            })
            .chain(process.parts.iter().filter(|p| {
                p.basis.as_known()
                    != Some(signoff_table_rust_proto::ledare::signoff::table::Basis::RULE)
            }));

        let sort_section = |items: &mut Vec<(
            usize,
            &signoff_table_rust_proto::ledare::signoff::table::Item,
            Value,
        )>| {
            items.sort_by(|(ia, a, _), (ib, b, _)| {
                let bucket = |it: &signoff_table_rust_proto::ledare::signoff::table::Item| {
                    if !it.over {
                        2u8
                    } else if it.accepted_by.is_empty() {
                        0u8
                    } else {
                        1u8
                    }
                };
                let ra = (a.held && !a.ratio.is_nan()).then_some(if a.ratio == 0.0 {
                    0.0
                } else {
                    a.ratio
                });
                let rb = (b.held && !b.ratio.is_nan()).then_some(if b.ratio == 0.0 {
                    0.0
                } else {
                    b.ratio
                });
                let ratio_cmp = match (ra, rb) {
                    (Some(x), Some(y)) => y.total_cmp(&x),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                bucket(a)
                    .cmp(&bucket(b))
                    .then(ratio_cmp)
                    .then_with(|| ia.cmp(ib))
            });
        };

        for part in ordered_parts {
            let mut ranked_lines: Vec<(usize, u8, Option<f64>, &Line)> = part
                .lines
                .iter()
                .enumerate()
                .map(|(idx, line)| {
                    let rating = line.rating.as_known().expect("known rating");
                    (
                        idx,
                        signoff_view::model::rating_rank(rating),
                        signoff_view::model::max_held_ratio(line),
                        line,
                    )
                })
                .collect();
            ranked_lines.sort_by(|a, b| {
                let share_cmp = match (a.2, b.2) {
                    (Some(x), Some(y)) => y.total_cmp(&x),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                };
                a.1.cmp(&b.1).then(share_cmp).then_with(|| a.0.cmp(&b.0))
            });

            for (_, _, _, line) in ranked_lines {
                let mut placed_over: Vec<(
                    usize,
                    &signoff_table_rust_proto::ledare::signoff::table::Item,
                    Value,
                )> = Vec::new();
                let mut placed_within: Vec<(
                    usize,
                    &signoff_table_rust_proto::ledare::signoff::table::Item,
                    Value,
                )> = Vec::new();
                let mut unplaced_over = 0usize;
                for (idx, it) in line.items.iter().enumerate() {
                    if is_statement_header(&line.items, idx) {
                        continue;
                    }
                    if let Some(focus) = focus_from_places(&it.places) {
                        let focus_val = serde_json::to_value(focus).expect("serialize FocusSpec");
                        if it.over {
                            placed_over.push((idx, it, focus_val));
                        } else {
                            placed_within.push((idx, it, focus_val));
                        }
                    } else if it.over {
                        unplaced_over += 1;
                    }
                }
                if unplaced_over > 0 {
                    expected_unplaced_total += unplaced_over;
                    expected_unplaced.push((line.check.as_str(), unplaced_over));
                }
                let total_placed = placed_over.len() + placed_within.len();
                let line_placed_acc = placed_over
                    .iter()
                    .chain(placed_within.iter())
                    .filter(|(_, it, _)| !it.accepted_by.is_empty())
                    .count();
                expected_placed_total += total_placed;
                expected_placed_acc += line_placed_acc;
                if !placed_over.is_empty() {
                    sort_section(&mut placed_over);
                    let over_count = placed_over.len();
                    let over_acc = placed_over
                        .iter()
                        .filter(|(_, it, _)| !it.accepted_by.is_empty())
                        .count();
                    expected_placed_over += over_count;
                    expected_placed_over_acc += over_acc;
                    let pairs = placed_over
                        .into_iter()
                        .map(|(_, it, focus)| (it.item.as_str(), focus))
                        .collect();
                    expected_shortfalls.push((
                        line.check.as_str(),
                        over_count,
                        over_acc,
                        line_placed_acc,
                        total_placed,
                        pairs,
                    ));
                }
                if !placed_within.is_empty() {
                    sort_section(&mut placed_within);
                    let pairs = placed_within
                        .into_iter()
                        .map(|(_, it, focus)| (it.item.as_str(), focus))
                        .collect();
                    expected_within.push((
                        line.check.as_str(),
                        0,
                        0,
                        line_placed_acc,
                        total_placed,
                        pairs,
                    ));
                }
            }
        }

        let lg_obj = json
            .get("layout_groups")
            .and_then(Value::as_object)
            .expect("layout_groups object present when has_layout");
        let exp_items_label = if expected_placed_total == 1 {
            "1 item".to_owned()
        } else {
            format!("{expected_placed_total} items")
        };
        let exp_short_label = expected_shortfall_words(
            expected_placed_over,
            expected_placed_over_acc,
            expected_placed_acc,
            None,
        );
        let exp_count_text = if exp_short_label.is_empty() {
            exp_items_label
        } else {
            format!("{exp_items_label} \u{b7} {exp_short_label}")
        };
        assert_eq!(
            lg_obj.get("count_text").and_then(Value::as_str),
            Some(exp_count_text.as_str()),
            "{pdk}: layout_groups.count_text mismatch"
        );
        let mut seen_ids = std::collections::HashSet::new();

        for (section_name, expect_over, expected_groups) in [
            ("shortfalls", true, &expected_shortfalls),
            ("within", false, &expected_within),
        ] {
            let actual_groups = lg_obj
                .get(section_name)
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            assert_eq!(
                actual_groups.len(),
                expected_groups.len(),
                "{pdk} {section_name}: layout_groups count mismatch"
            );
            for (
                actual,
                (exp_check, exp_over, exp_over_acc, exp_line_acc, exp_total_placed, exp_items),
            ) in actual_groups.iter().zip(expected_groups.iter())
            {
                let p_idx =
                    usize::try_from(actual["part_index"].as_u64().expect("part_index")).unwrap();
                let r_idx =
                    usize::try_from(actual["row_index"].as_u64().expect("row_index")).unwrap();
                let row = &json_parts[p_idx]["rows"][r_idx];
                assert_eq!(row["check"].as_str(), Some(*exp_check));
                assert!(
                    actual.get("over_count").is_none()
                        && actual.get("over_accepted_count").is_none()
                        && actual.get("over_unaccepted_count").is_none(),
                    "{pdk} {section_name} {exp_check:?}: unread LayoutGroupModel counts must not serialize"
                );
                let exp_shortfall_text = if expected_placed_over_acc > 0
                    && expected_placed_over_acc < expected_placed_over
                {
                    expected_shortfall_words(
                        *exp_over,
                        *exp_over_acc,
                        expected_placed_acc,
                        Some(*exp_total_placed),
                    )
                } else if *exp_over == 0 {
                    String::new()
                } else if *exp_over == 1 {
                    format!("1 of {} falls short", *exp_total_placed)
                } else {
                    format!("{} of {} fall short", *exp_over, *exp_total_placed)
                };
                let _ = exp_line_acc;
                assert_eq!(
                    actual["shortfall_text"].as_str().unwrap_or(""),
                    exp_shortfall_text.as_str(),
                    "{pdk} {section_name} {exp_check:?}: shortfall_text mismatch"
                );
                let row_id = row["id"].as_str().expect("row id");
                let row_items = row["items"].as_array().expect("row items");
                let actual_entries = actual["items"].as_array().expect("items array");
                assert_eq!(
                    actual["item_count"].as_u64(),
                    Some(exp_items.len() as u64),
                    "{pdk} {section_name} {exp_check:?}: placed item_count mismatch"
                );
                // Flatten folded entries in "within" into leaf refs while
                // verifying pointer-only structure and no folding in shortfalls.
                let mut leaf_refs: Vec<(usize, &str, &str)> = Vec::new();
                for entry in actual_entries {
                    assert!(
                        entry.get("focus").is_none() && entry.get("item").is_none(),
                        "{pdk} {section_name} {exp_check:?}: layout_groups entry must be a pointer without copied item fields"
                    );
                    let layer_tag = entry.get("layer_tag").and_then(Value::as_str).unwrap_or("");
                    if let Some(places) = entry.get("items").and_then(Value::as_array) {
                        assert_eq!(
                            section_name, "within",
                            "{pdk} {exp_check:?}: shortfalls must never fold"
                        );
                        assert!(
                            places.len() >= 2,
                            "{pdk} {exp_check:?}: openable fold must hold >= 2 distinct places"
                        );
                        assert!(
                            entry.get("members").is_none(),
                            "{pdk} {exp_check:?}: openable fold must not carry flat top-level members"
                        );
                        assert!(
                            entry["union_focus"].is_object(),
                            "{pdk} {exp_check:?}: openable fold must carry union_focus"
                        );
                        assert_eq!(
                            entry["item_index"].as_u64(),
                            places[0]["item_index"].as_u64(),
                            "{pdk} {exp_check:?}: folded representative must be first place's representative"
                        );
                        for m in places {
                            assert!(
                                m.get("focus").is_none() && m.get("item").is_none(),
                                "{pdk} {section_name} {exp_check:?}: folded place must be a pointer without copied item fields"
                            );
                            let rep_idx = usize::try_from(
                                m["item_index"].as_u64().expect("place item_index"),
                            )
                            .unwrap();
                            let place_tag =
                                m.get("place_tag").and_then(Value::as_str).unwrap_or("");
                            if let Some(sub_members) = m.get("members").and_then(Value::as_array) {
                                assert!(
                                    sub_members.len() >= 2,
                                    "{pdk} {exp_check:?}: merged place row must hold >= 2 members"
                                );
                                assert_eq!(
                                    sub_members[0].as_u64(),
                                    Some(rep_idx as u64),
                                    "{pdk} {exp_check:?}: merged place representative must be first member"
                                );
                                for idx_val in sub_members {
                                    let i_idx = usize::try_from(
                                        idx_val.as_u64().expect("place member index"),
                                    )
                                    .unwrap();
                                    leaf_refs.push((i_idx, layer_tag, place_tag));
                                }
                            } else {
                                leaf_refs.push((rep_idx, layer_tag, place_tag));
                            }
                        }
                    } else if let Some(members) = entry.get("members").and_then(Value::as_array) {
                        assert_eq!(
                            section_name, "within",
                            "{pdk} {exp_check:?}: shortfalls must never fold"
                        );
                        assert!(
                            members.len() >= 2,
                            "{pdk} {exp_check:?}: one-place fold must hold >= 2 members"
                        );
                        assert!(
                            entry.get("union_focus").is_none()
                                && entry.get("open_label").is_none()
                                && entry.get("close_label").is_none(),
                            "{pdk} {exp_check:?}: one-place fold must omit union_focus and open/close labels"
                        );
                        assert_eq!(
                            entry["item_index"].as_u64(),
                            members[0].as_u64(),
                            "{pdk} {exp_check:?}: one-place fold representative must be first member"
                        );
                        for idx_val in members {
                            let i_idx =
                                usize::try_from(idx_val.as_u64().expect("member index")).unwrap();
                            leaf_refs.push((i_idx, layer_tag, ""));
                        }
                    } else {
                        let i_idx =
                            usize::try_from(entry["item_index"].as_u64().expect("item_index"))
                                .unwrap();
                        let place_tag =
                            entry.get("place_tag").and_then(Value::as_str).unwrap_or("");
                        leaf_refs.push((i_idx, layer_tag, place_tag));
                    }
                }
                assert_eq!(
                    leaf_refs.len(),
                    exp_items.len(),
                    "{pdk} {section_name} {exp_check:?}: flattened leaf count mismatch"
                );
                // Within shortfalls, order matches `exp_items` directly; within
                // "The rest", folding groups equal-reading entries at their first
                // appearance, so compare as multisets of `(item, focus)` and still
                // hold the per-group disambiguation invariant.
                let mut display_to_places: std::collections::HashMap<String, String> =
                    std::collections::HashMap::new();
                let mut actual_pairs: Vec<(&str, Value)> = Vec::with_capacity(leaf_refs.len());
                for (i_idx, layer_tag, place_tag) in leaf_refs {
                    let id = format!("{row_id}:{i_idx}");
                    assert!(
                        seen_ids.insert(id.clone()),
                        "{pdk}: duplicate layout item id {id:?}"
                    );
                    let item_val = &row_items[i_idx];
                    assert_eq!(
                        item_val["over"].as_bool().unwrap_or(false),
                        expect_over,
                        "{pdk} {section_name} {exp_check:?}: section membership mismatch"
                    );
                    let actual_focus = item_val
                        .get("focus")
                        .expect("every listed layout item has non-null focus");
                    assert!(
                        actual_focus.is_object(),
                        "{pdk} {section_name} {exp_check:?}: focus must be an object"
                    );
                    actual_pairs.push((
                        item_val["item"].as_str().expect("item name"),
                        actual_focus.clone(),
                    ));
                    let key = format!(
                        "{}|{}|{}|{}|{}|{}|{}",
                        item_val["item"].as_str().unwrap_or(""),
                        item_val["quantity_label"].as_str().unwrap_or(""),
                        layer_tag,
                        if item_val["held"].as_bool().unwrap_or(false) {
                            item_val["share_text"].as_str().unwrap_or("")
                        } else {
                            ""
                        },
                        if item_val["over"].as_bool().unwrap_or(false)
                            && item_val["accepted_flag"].as_bool().unwrap_or(false)
                        {
                            item_val["accepted_label"].as_str().unwrap_or("")
                        } else {
                            ""
                        },
                        item_val["where_text"].as_str().unwrap_or(""),
                        place_tag,
                    );
                    let pf = item_val["places_first"].as_str().unwrap_or("");
                    let pr = item_val["places_rest"].as_str().unwrap_or("");
                    let places_text = if pr.is_empty() {
                        pf.to_owned()
                    } else {
                        format!("{pf}; {pr}")
                    };
                    if let Some(prev) = display_to_places.get(&key) {
                        assert_eq!(
                            prev, &places_text,
                            "{pdk} {section_name} {exp_check:?}: two entries read identically ({key:?}) despite distinct places"
                        );
                    } else {
                        display_to_places.insert(key, places_text);
                    }
                }
                if section_name == "shortfalls" {
                    for ((act_name, act_focus), (exp_name, exp_focus)) in
                        actual_pairs.iter().zip(exp_items.iter())
                    {
                        assert_eq!(act_name, exp_name);
                        assert!(
                            json_eq_numeric(act_focus, exp_focus),
                            "{pdk} {section_name} {exp_check:?} {exp_name:?}: focus spec mismatch\n  actual: {act_focus}\n  expected: {exp_focus}"
                        );
                    }
                } else {
                    let mut remaining: Vec<(&str, &Value)> =
                        exp_items.iter().map(|(n, f)| (*n, f)).collect();
                    for (act_name, act_focus) in &actual_pairs {
                        let pos = remaining
                            .iter()
                            .position(|(en, ef)| en == act_name && json_eq_numeric(act_focus, ef));
                        assert!(
                            pos.is_some(),
                            "{pdk} {section_name} {exp_check:?}: unexpected leaf ({act_name:?}, {act_focus})"
                        );
                        remaining.remove(pos.unwrap());
                    }
                    assert!(remaining.is_empty());
                }
            }
        }

        if expected_unplaced_total == 0 {
            assert!(
                json.get("layout_unplaced").is_none(),
                "{pdk}: expected no layout_unplaced when every finding has a place"
            );
        } else {
            let unplaced = json
                .get("layout_unplaced")
                .expect("layout_unplaced present when findings lack places");
            assert!(
                unplaced.get("total").is_none(),
                "{pdk}: unread layout_unplaced.total must not serialize"
            );
            let actual_total: usize = unplaced["lines"]
                .as_array()
                .expect("unplaced lines")
                .iter()
                .map(|l| usize::try_from(l["count"].as_u64().unwrap()).unwrap())
                .sum();
            assert_eq!(
                actual_total, expected_unplaced_total,
                "{pdk}: unplaced total mismatch"
            );
            let exp_unplaced_base = if expected_unplaced_total == 1 {
                "1 finding has no place in the data".to_owned()
            } else {
                format!("{expected_unplaced_total} findings have no place in the data")
            };
            let exp_unplaced_heading =
                if expected_shortfalls.is_empty() && !expected_within.is_empty() {
                    format!("No placed item falls short; {exp_unplaced_base}")
                } else {
                    exp_unplaced_base
                };
            assert_eq!(
                unplaced["heading"].as_str(),
                Some(exp_unplaced_heading.as_str()),
                "{pdk}: layout_unplaced.heading mismatch"
            );
            let actual_lines: Vec<(&str, usize)> = unplaced["lines"]
                .as_array()
                .expect("unplaced lines")
                .iter()
                .map(|l| {
                    let p_idx = usize::try_from(l["part_index"].as_u64().unwrap()).unwrap();
                    let r_idx = usize::try_from(l["row_index"].as_u64().unwrap()).unwrap();
                    (
                        json_parts[p_idx]["rows"][r_idx]["check"].as_str().unwrap(),
                        usize::try_from(l["count"].as_u64().unwrap()).unwrap(),
                    )
                })
                .collect();
            assert_eq!(
                actual_lines, expected_unplaced,
                "{pdk}: layout_unplaced per-line counts mismatch"
            );
        }
    }
    json
}

#[test]
fn signoff_views_match_signoff_data_line_by_line_on_unfinished_and_mismatched_fixtures() {
    let rf = Runfiles::create().expect("runfiles");
    let unf_gf = assert_fixture_view(
        &rf,
        "UNFINISHED_GF180_DATA",
        "UNFINISHED_GF180_VIEW",
        "gf180mcuD",
        true,
        &["DRC", "Antenna", "Tap distance", "Spec"],
    );
    // Hand-written expectation (independent of `focus_from_places`) on a real
    // built fixture: `unfinished_gf180mcuD` Tap distance M1 maps its device
    // to `devices: ["M1"]` and `(x_um, y_um)` directly to
    // `points: [[x_um*1000, y_um*1000]]`, with `reveal: true`.
    let unf_table = read_table(&locate(&rf, "UNFINISHED_GF180_DATA"));
    let tap_proto = unf_table.processes[0].parts[0]
        .lines
        .iter()
        .find(|l| l.check == "Tap distance")
        .expect("Tap distance proto line");
    let tap_place = &tap_proto.items[0].places[0];
    assert_eq!(tap_proto.items[0].item, "M1");
    assert_eq!(tap_place.devices, ["M1"]);
    let exp_tap_x = (tap_place.x_um.unwrap() * 1000.0 * 1000.0).round() / 1000.0;
    let exp_tap_y = (tap_place.y_um.unwrap() * 1000.0 * 1000.0).round() / 1000.0;
    let unf_groups = unf_gf["layout_groups"]["shortfalls"]
        .as_array()
        .expect("unfinished gf180mcuD has shortfall layout_groups");
    let tap_grp = unf_groups
        .iter()
        .find(|g| {
            let p = usize::try_from(g["part_index"].as_u64().unwrap()).unwrap();
            let r = usize::try_from(g["row_index"].as_u64().unwrap()).unwrap();
            unf_gf["parts"][p]["rows"][r]["check"].as_str() == Some("Tap distance")
        })
        .expect("Tap distance layout group");
    let tp = usize::try_from(tap_grp["part_index"].as_u64().unwrap()).unwrap();
    let tr = usize::try_from(tap_grp["row_index"].as_u64().unwrap()).unwrap();
    let ti = usize::try_from(tap_grp["items"][0]["item_index"].as_u64().unwrap()).unwrap();
    assert!(json_eq_numeric(
        &unf_gf["parts"][tp]["rows"][tr]["items"][ti]["focus"],
        &serde_json::json!({
            "devices": ["M1"],
            "points": [[exp_tap_x, exp_tap_y]],
            "reveal": true,
        }),
    ));
    // Hand-written expectation on the decks' failing rules: DRC's `M1.1`
    // and the antenna's `ANT.16_i_ANT.2` are placed by their markers' boxes
    // in the top cell (`DrcRule.places`), one for M1.1's violation and one
    // for each of the antenna's two, and listed among the shortfalls.
    for (check, rule, count) in [("DRC", "M1.1", 1), ("Antenna", "ANT.16_i_ANT.2", 2)] {
        let proto = unf_table.processes[0].parts[0]
            .lines
            .iter()
            .find(|l| l.check == check)
            .unwrap_or_else(|| panic!("{check} proto line"));
        let item = proto
            .items
            .iter()
            .find(|i| i.item == rule)
            .unwrap_or_else(|| panic!("{rule} item"));
        let boxes: Vec<serde_json::Value> = item
            .places
            .iter()
            .map(|p| {
                assert!(p.frame.is_empty() && p.cell.is_empty(), "{rule}: top cell");
                let b = p.box_nm.as_option().expect("a box");
                serde_json::json!([b.x0, b.y0, b.x1, b.y1])
            })
            .collect();
        assert_eq!(boxes.len(), count, "{rule}: one box per violation");
        let group = unf_groups
            .iter()
            .find(|g| {
                let p = usize::try_from(g["part_index"].as_u64().unwrap()).unwrap();
                let r = usize::try_from(g["row_index"].as_u64().unwrap()).unwrap();
                unf_gf["parts"][p]["rows"][r]["check"].as_str() == Some(check)
            })
            .unwrap_or_else(|| panic!("{check} layout group"));
        let p = usize::try_from(group["part_index"].as_u64().unwrap()).unwrap();
        let r = usize::try_from(group["row_index"].as_u64().unwrap()).unwrap();
        let found = group["items"].as_array().unwrap().iter().any(|entry| {
            let i = usize::try_from(entry["item_index"].as_u64().unwrap()).unwrap();
            let shown = &unf_gf["parts"][p]["rows"][r]["items"][i];
            shown["item"].as_str() == Some(rule)
                && shown["focus"]["boxes"].as_array() == Some(&boxes)
        });
        assert!(found, "{rule}: its boxes on the layout tab");
    }

    assert_fixture_view(
        &rf,
        "UNFINISHED_SKY130_DATA",
        "UNFINISHED_SKY130_VIEW",
        "sky130A",
        true,
        &[],
    );
    let mis_gf = assert_fixture_view(
        &rf,
        "MISMATCHED_GF180_DATA",
        "MISMATCHED_GF180_VIEW",
        "gf180mcuD",
        true,
        &["Matching", "Symmetry"],
    );
    // Hand-written expectation (independent of `focus_from_places`) on a real
    // G13 top-frame box + net + layer item from `mismatched_gf180mcuD`.
    let mis_table = read_table(&locate(&rf, "MISMATCHED_GF180_DATA"));
    let g13_proto = mis_table.processes[0].parts[1]
        .lines
        .iter()
        .find(|l| l.check == "Relaxed metal line width")
        .expect("Relaxed metal line width proto line");
    let g13_place = &g13_proto.items[0].places[0];
    let g13_box = g13_place.box_nm.as_option().expect("G13 box_nm");
    let g13_row = mis_gf["parts"][1]["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["check"].as_str() == Some("Relaxed metal line width"))
        .expect("G13 row");
    let g13_item = g13_row["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|it| {
            it["item"].as_str() == Some(g13_proto.items[0].item.as_str())
                && it["focus"]["boxes"].as_array().is_some_and(|bs| {
                    bs.contains(&serde_json::json!([
                        g13_box.x0, g13_box.y0, g13_box.x1, g13_box.y1
                    ]))
                })
        })
        .expect("matching G13 item");
    assert!(json_eq_numeric(
        &g13_item["focus"],
        &serde_json::json!({
            "nets": g13_place.nets,
            "layer": g13_place.layer,
            "boxes": [[g13_box.x0, g13_box.y0, g13_box.x1, g13_box.y1]],
            "reveal": true,
        }),
    ));

    assert_fixture_view(
        &rf,
        "MISMATCHED_PARENT_GF180_DATA",
        "MISMATCHED_PARENT_GF180_VIEW",
        "gf180mcuD",
        true,
        &["Matching"],
    );

    // Block with no layout (`unjudged`): single Lines tab, no layout-embed.
    assert_fixture_view(
        &rf,
        "UNJUDGED_GF180_DATA",
        "UNJUDGED_GF180_VIEW",
        "gf180mcuD",
        false,
        &[],
    );
}

/// Hand-written expectations from the `Place` proto's stated meaning (never
/// calling `focus_from_places`) covering every place shape through the full
/// `signoff_view::render` HTML + JSON pipeline.
#[test]
fn rendered_focus_specs_match_hand_written_proto_expectations_for_every_place_shape() {
    use buffa::MessageField;
    use signoff_table_rust_proto::ledare::signoff::table::{
        Basis, Box as ProtoBox, Item, Part, Place, ProcessTable,
    };

    let item = |name: &str, places: Vec<Place>| Item {
        item: name.to_owned(),
        over: true,
        places,
        ..Item::default()
    };
    let line = Line {
        key: "shapes".to_owned(),
        check: "All place shapes".to_owned(),
        basis: Basis::RULE.into(),
        rating: Rating::NOT_OK.into(),
        joined: true,
        items: vec![
            // 1. Device
            item(
                "dev",
                vec![Place {
                    devices: vec!["M1".to_owned()],
                    ..Place::default()
                }],
            ),
            // 2. Net on a layer
            item(
                "net_layer",
                vec![Place {
                    nets: vec!["vdd".to_owned()],
                    layer: "m1".to_owned(),
                    ..Place::default()
                }],
            ),
            // 3. Point in µm
            item(
                "pt_um",
                vec![Place {
                    x_um: Some(-0.34),
                    y_um: Some(3.7),
                    ..Place::default()
                }],
            ),
            // 4. Top-frame box
            item(
                "top_box",
                vec![Place {
                    box_nm: MessageField::some(ProtoBox {
                        x0: 1000,
                        y0: 2000,
                        x1: 1500,
                        y1: 2300,
                        ..ProtoBox::default()
                    }),
                    ..Place::default()
                }],
            ),
            // 5. Framed box
            item(
                "framed_box",
                vec![Place {
                    frame: "subcell".to_owned(),
                    box_nm: MessageField::some(ProtoBox {
                        x0: 100,
                        y0: 200,
                        x1: 400,
                        y1: 500,
                        ..ProtoBox::default()
                    }),
                    ..Place::default()
                }],
            ),
            // 6a. Instance path alone (`cell` sent as device)
            item(
                "cell_alone",
                vec![Place {
                    cell: "X1".to_owned(),
                    ..Place::default()
                }],
            ),
            // 6b. Instance path alongside net+layer+point (`cell` NOT sent as device)
            item(
                "cell_with_point",
                vec![Place {
                    nets: vec!["vdd".to_owned()],
                    layer: "m1".to_owned(),
                    cell: "X2".to_owned(),
                    x_um: Some(1.5),
                    y_um: Some(-2.25),
                    ..Place::default()
                }],
            ),
            // 7a. Several places with agreeing net layers -> `layer` kept
            item(
                "multi_agree",
                vec![
                    Place {
                        nets: vec!["a".to_owned()],
                        layer: "m2".to_owned(),
                        ..Place::default()
                    },
                    Place {
                        nets: vec!["b".to_owned()],
                        layer: "m2".to_owned(),
                        ..Place::default()
                    },
                ],
            ),
            // 7b. Several places where one net place omits layer -> `layer` dropped
            item(
                "multi_unlayered",
                vec![
                    Place {
                        nets: vec!["a".to_owned()],
                        ..Place::default()
                    },
                    Place {
                        devices: vec!["M2".to_owned()],
                        layer: "m1".to_owned(),
                        ..Place::default()
                    },
                ],
            ),
            // 8. None (empty + non-target `drawing`/`child` only) -> omitted from focus, counted unplaced
            item("none_empty", vec![]),
            item(
                "none_drawing",
                vec![Place {
                    drawing: "first".to_owned(),
                    child: "//blocks/c:c".to_owned(),
                    ..Place::default()
                }],
            ),
        ],
        ..Line::default()
    };
    let table = SignoffTable {
        block: "//blocks/shapes:shapes".to_owned(),
        processes: vec![ProcessTable {
            pdk: "sky130A".to_owned(),
            parts: vec![Part {
                basis: Basis::RULE.into(),
                lines: vec![line],
                ..Part::default()
            }],
            ..ProcessTable::default()
        }],
        ..SignoffTable::default()
    };
    let opts = signoff_view::html::Options {
        layout: Some("<div id=\"lv\" class=\"ledare-view layout-view\"></div>".to_owned()),
        ..Default::default()
    };
    let html = signoff_view::render(&table, "sky130A", &opts, true).expect("render");
    let json = extract_json(&html);
    let items = json["parts"][0]["rows"][0]["items"].as_array().unwrap();
    let focus_of = |name: &str| {
        items
            .iter()
            .find(|it| it["item"].as_str() == Some(name))
            .unwrap()
            .get("focus")
            .cloned()
    };

    assert!(json_eq_numeric(
        &focus_of("dev").unwrap(),
        &serde_json::json!({"devices": ["M1"], "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("net_layer").unwrap(),
        &serde_json::json!({"nets": ["vdd"], "layer": "m1", "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("pt_um").unwrap(),
        &serde_json::json!({"points": [[-340.0, 3700.0]], "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("top_box").unwrap(),
        &serde_json::json!({"boxes": [[1000, 2000, 1500, 2300]], "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("framed_box").unwrap(),
        &serde_json::json!({
            "cellBoxes": [{"cell": "subcell", "boxes": [[100, 200, 400, 500]]}],
            "reveal": true,
        }),
    ));
    assert!(json_eq_numeric(
        &focus_of("cell_alone").unwrap(),
        &serde_json::json!({"devices": ["X1"], "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("cell_with_point").unwrap(),
        &serde_json::json!({
            "nets": ["vdd"],
            "layer": "m1",
            "points": [[1500.0, -2250.0]],
            "reveal": true,
        }),
    ));
    assert!(json_eq_numeric(
        &focus_of("multi_agree").unwrap(),
        &serde_json::json!({"nets": ["a", "b"], "layer": "m2", "reveal": true}),
    ));
    assert!(json_eq_numeric(
        &focus_of("multi_unlayered").unwrap(),
        &serde_json::json!({"devices": ["M2"], "nets": ["a"], "reveal": true}),
    ));
    assert!(focus_of("none_empty").is_none());
    assert!(focus_of("none_drawing").is_none());
    assert_eq!(
        json["layout_groups"]["shortfalls"][0]["items"]
            .as_array()
            .unwrap()
            .len(),
        9
    );
    assert!(json["layout_groups"].get("within").is_none());
    assert!(json["layout_unplaced"].get("total").is_none());
    assert_eq!(
        json["layout_unplaced"]["lines"][0]["count"].as_u64(),
        Some(2)
    );
}

#[test]
fn signoff_view_fragment_and_info_view_pages_render_cleanly() {
    let rf = Runfiles::create().expect("runfiles");

    // Composable signoff fragment: no Alpine, carries probe group and embedded layout.
    let frag = read_html(&locate(&rf, "UNFINISHED_SKY130_VIEW_FRAGMENT"));
    assert!(!frag.starts_with("<!DOCTYPE html>"));
    assert!(!frag.contains("Alpine has already been initialized"));
    assert!(frag.contains("class=\"ledare-view signoff-view\""));
    assert!(
        frag.contains("data-probe-group=\"//ledare/tests/known_failure_test:unfinished@sky130A\"")
    );
    assert!(frag.contains("<div class=\"layout-embed\" hidden>"));

    // Built-in combined info view for `.schi.star` block with layout + spec + signoff:
    // 4 tabs (Parameters & Requirements, Layout, Verification, Signoff), no Schematic tab.
    let unfinished_info = read_html(&locate(&rf, "UNFINISHED_SKY130_INFO_VIEW"));
    assert!(unfinished_info.starts_with("<!DOCTYPE html>"));
    assert!(unfinished_info.contains("<title>unfinished (sky130A)</title>"));
    assert_eq!(
        unfinished_info
            .matches("Alpine has already been initialized")
            .count(),
        1
    );
    assert!(unfinished_info.contains("class=\"ledare-view tab-view\""));
    assert!(unfinished_info.contains("Parameters &amp; Requirements"));
    assert!(!unfinished_info.contains("<span class=\"tab-label\">Schematic</span>"));
    assert!(unfinished_info.contains("<span class=\"tab-label\">Layout</span>"));
    assert!(unfinished_info.contains("<span class=\"tab-label\">Verification</span>"));
    assert!(unfinished_info.contains("<span class=\"tab-label\">Signoff</span>"));
    assert!(unfinished_info.contains("class=\"ledare-view parameters-view\""));
    assert!(unfinished_info.contains("class=\"ledare-view layout-view\""));
    assert!(unfinished_info.contains("class=\"ledare-view bench-view\""));
    assert!(unfinished_info.contains("class=\"ledare-view signoff-view\""));
    assert!(
        unfinished_info
            .matches("data-probe-group=\"//ledare/tests/known_failure_test:unfinished@sky130A\"")
            .count()
            >= 4
    );

    // Built-in combined info view for `.schi.star` block without layout or spec:
    // 2 tabs (Parameters & Requirements, Signoff).
    let unjudged_info = read_html(&locate(&rf, "UNJUDGED_GF180_INFO_VIEW"));
    assert!(unjudged_info.starts_with("<!DOCTYPE html>"));
    assert!(unjudged_info.contains("<title>unjudged (gf180mcuD)</title>"));
    assert_eq!(
        unjudged_info
            .matches("Alpine has already been initialized")
            .count(),
        1
    );
    assert!(unjudged_info.contains("Parameters &amp; Requirements"));
    assert!(!unjudged_info.contains("<span class=\"tab-label\">Schematic</span>"));
    assert!(!unjudged_info.contains("<span class=\"tab-label\">Layout</span>"));
    assert!(!unjudged_info.contains("<span class=\"tab-label\">Verification</span>"));
    assert!(unjudged_info.contains("<span class=\"tab-label\">Signoff</span>"));
    assert!(unjudged_info.contains("class=\"ledare-view parameters-view\""));
    assert!(unjudged_info.contains("class=\"ledare-view signoff-view\""));
    assert_eq!(
        unjudged_info
            .matches("data-probe-group=\"//ledare/tests/known_failure_test:unjudged@gf180mcuD\"")
            .count(),
        2
    );
}
