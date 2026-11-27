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
use signoff_table_rust_proto::ledare::signoff::table::{Line, Rating, SignoffTable, sentence};
use signoff_view::model::{format_ratio, is_statement_header, rating_words};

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
            row["share"].is_null(),
            "{pdk} {:?}: unexpected share",
            line.check
        );
        assert!(
            row["worst"].is_null(),
            "{pdk} {:?}: unexpected worst",
            line.check
        );
        assert_eq!(
            row["summary_over_count"].as_u64(),
            Some(over_count as u64),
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
        assert_eq!(
            row["share"]["max_share_text"].as_str(),
            Some(expected_share.as_str()),
            "{pdk} {:?}: share max_share_text",
            line.check
        );
        assert_eq!(
            row["worst"]["ratio_words"].as_str(),
            Some(expected_share.as_str()),
            "{pdk} {:?}: worst ratio_words must match single share direction",
            line.check
        );
        assert_eq!(
            row["worst"]["first_item"].as_str(),
            Some(best_item),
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
            row["worst"]["more_count"].as_u64(),
            Some(expected_more as u64),
            "{pdk} {:?}: worst more_count must match Worst.items minus shown item",
            line.check
        );
        assert_eq!(
            row["worst"]["more_text"].as_str(),
            Some(expected_more_text.as_str()),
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
                row["worst"]["more_tip"].as_str(),
                Some(""),
                "{pdk} {:?}: unexpected more_tip",
                line.check
            );
        }

        assert_eq!(
            row["share"]["over_count"].as_u64(),
            Some(over_count as u64),
            "{pdk} {:?}: over_count",
            line.check
        );
        assert_eq!(
            row["share"]["over_accepted_count"].as_u64(),
            Some(over_accepted as u64),
            "{pdk} {:?}: over_accepted_count",
            line.check
        );
    }

    let row_items = row["items"].as_array().expect("items array");
    assert_eq!(
        row_items.len(),
        findings.len(),
        "{pdk} {:?}: item count",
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
    for it in row_items {
        if it["held"].as_bool() == Some(false) {
            assert_eq!(
                it["value_limit_text"].as_str(),
                Some(""),
                "{pdk} {:?}: unheld item must not populate numeric value_limit_text",
                line.check
            );
        }
    }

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
        let actual_chips: Vec<&str> = row["checked_by"]["chips"]
            .as_array()
            .expect("checked_by.chips array")
            .iter()
            .map(|v| v.as_str().expect("chip string"))
            .collect();
        let expected_refs: Vec<&str> = expected_chips.iter().map(String::as_str).collect();
        assert_eq!(
            actual_chips, expected_refs,
            "{pdk} {:?}: checked_by.chips mismatch",
            line.check
        );
    }
}

fn assert_fixture_view(
    rf: &Runfiles,
    data_env: &str,
    view_env: &str,
    pdk: &str,
    expected_not_ok_checks: &[&str],
) {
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
    assert_eq!(json["pdk"].as_str(), Some(pdk));
    assert_eq!(json["tabs"].as_array().map(Vec::len), Some(1));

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
}

#[test]
fn signoff_views_match_signoff_data_line_by_line_on_unfinished_and_mismatched_fixtures() {
    let rf = Runfiles::create().expect("runfiles");
    assert_fixture_view(
        &rf,
        "UNFINISHED_GF180_DATA",
        "UNFINISHED_GF180_VIEW",
        "gf180mcuD",
        &["DRC", "Antenna", "Tap distance", "Spec"],
    );
    assert_fixture_view(
        &rf,
        "UNFINISHED_SKY130_DATA",
        "UNFINISHED_SKY130_VIEW",
        "sky130A",
        &[],
    );
    assert_fixture_view(
        &rf,
        "MISMATCHED_GF180_DATA",
        "MISMATCHED_GF180_VIEW",
        "gf180mcuD",
        &["Matching", "Symmetry"],
    );
    assert_fixture_view(
        &rf,
        "MISMATCHED_PARENT_GF180_DATA",
        "MISMATCHED_PARENT_GF180_VIEW",
        "gf180mcuD",
        &["Matching"],
    );
}
