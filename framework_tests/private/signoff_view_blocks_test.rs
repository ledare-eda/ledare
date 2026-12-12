// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Verifies `<name>_<pdk>_signoff_view` on `inverter` across both PDKs
//! (`sky130A` and `gf180mcuD`, whose reports `//framework_tests/...` already
//! builds without adding any simulation or check-report actions): standalone
//! HTML5 pages with Declarative Shadow DOM and Alpine embedded once, single-
//! direction share and Worst consistency, accepted items and bounds, counted
//! acceptances, folded quiet guideline-deck outputs on `gf180mcuD`, left-out-
//! of-OK list, and complete static no-JS fallback holding Check, Result,
//! What checked it, Rating, and inline resting words.

use std::path::PathBuf;

use runfiles::Runfiles;
use serde_json::Value;

fn locate(rf: &Runfiles, env_var: &str) -> PathBuf {
    let rlocation = std::env::var(env_var).unwrap_or_else(|_| panic!("{env_var} is set"));
    rf.rlocation(&rlocation)
        .unwrap_or_else(|| panic!("{rlocation} not in runfiles"))
}

fn read_html(rf: &Runfiles, env_var: &str) -> String {
    let path = locate(rf, env_var);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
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

fn assert_block_page(rf: &Runfiles, view_env: &str, block: &str, pdk: &str) -> Value {
    let html = read_html(rf, view_env);
    assert!(html.starts_with("<!DOCTYPE html>"));
    assert!(html.contains("class=\"ledare-view signoff-view\""));
    assert!(html.contains("<div class=\"layout-embed\" hidden>"));
    assert!(html.contains("class=\"ledare-view layout-view\""));
    assert!(html.contains("<template shadowrootmode=\"open\">"));
    assert_eq!(
        html.matches("Alpine has already been initialized").count(),
        1
    );
    let live_start = html
        .find("<template class=\"live\">")
        .expect("live template present");
    let static_fallback = &html[..live_start];
    assert!(static_fallback.contains("<div class=\"static\">"));
    assert!(static_fallback.contains("What checked it"));

    let json = extract_json(&html);
    assert_eq!(
        json["badge"].as_str(),
        Some(format!("{block} \u{b7} {pdk}").as_str())
    );
    assert!(
        json.get("pdk").is_none(),
        "unread PageModel.pdk must not be serialized"
    );
    assert_eq!(json["has_layout"].as_bool(), Some(true));
    assert_eq!(json["tabs"].as_array().map(Vec::len), Some(2));
    assert_eq!(json["tabs"][1]["id"].as_str(), Some("layout"));
    assert_eq!(json["tabs"][1]["label"].as_str(), Some("On the layout"));
    assert!(html.contains("<span class=\"title\">The rest</span>"));
    assert!(!html.contains("Within their figures"));
    let layout_groups = json["layout_groups"]
        .as_object()
        .expect("layout_groups object present");
    assert!(
        layout_groups["count_text"]
            .as_str()
            .is_some_and(|s| !s.is_empty()),
        "{pdk}: layout_groups.count_text present"
    );
    let shortfalls = layout_groups
        .get("shortfalls")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    let within = layout_groups
        .get("within")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    assert!(
        !shortfalls.is_empty() || !within.is_empty(),
        "{pdk}: {block} has placed items in layout_groups"
    );
    let json_parts = json["parts"].as_array().expect("parts array");
    let mut seen_refs = std::collections::HashSet::new();
    for (section, expect_over, groups) in
        [("shortfalls", true, shortfalls), ("within", false, within)]
    {
        for grp in groups {
            let p_idx = usize::try_from(grp["part_index"].as_u64().expect("part_index")).unwrap();
            let r_idx = usize::try_from(grp["row_index"].as_u64().expect("row_index")).unwrap();
            let row = &json_parts[p_idx]["rows"][r_idx];
            let row_items = row["items"].as_array().expect("row items");
            let items = grp["items"].as_array().expect("group items array");
            assert!(!items.is_empty(), "{pdk} {section}: empty layout group");
            let mut group_leaf_count = 0usize;
            for entry in items {
                assert!(
                    entry.get("focus").is_none() && entry.get("item").is_none(),
                    "{pdk} {section}: layout_groups entry must be a pointer without copied item fields"
                );
                if let Some(places) = entry.get("items").and_then(Value::as_array) {
                    assert_eq!(section, "within", "{pdk}: only 'The rest' entries may fold");
                    assert!(
                        places.len() >= 2,
                        "{pdk} {section}: openable fold must hold >= 2 distinct places"
                    );
                    assert!(
                        entry.get("members").is_none(),
                        "{pdk} {section}: openable fold must not carry flat top-level members"
                    );
                    assert!(
                        entry["union_focus"].is_object(),
                        "{pdk} {section}: openable fold must carry union_focus"
                    );
                    assert_eq!(
                        entry["item_index"].as_u64(),
                        places[0]["item_index"].as_u64(),
                        "{pdk} {section}: folded entry representative must be first place's representative"
                    );
                    for m in places {
                        assert!(
                            m.get("focus").is_none() && m.get("item").is_none(),
                            "{pdk} {section}: folded place must be a pointer without copied item fields"
                        );
                        let rep_idx =
                            usize::try_from(m["item_index"].as_u64().expect("place item_index"))
                                .unwrap();
                        if let Some(sub_members) = m.get("members").and_then(Value::as_array) {
                            assert!(
                                sub_members.len() >= 2,
                                "{pdk} {section}: merged place row must hold >= 2 members"
                            );
                            assert_eq!(
                                sub_members[0].as_u64(),
                                Some(rep_idx as u64),
                                "{pdk} {section}: merged place representative must be first member"
                            );
                            for idx_val in sub_members {
                                let i_idx =
                                    usize::try_from(idx_val.as_u64().expect("place member index"))
                                        .unwrap();
                                assert!(
                                    seen_refs.insert((p_idx, r_idx, i_idx)),
                                    "{pdk}: placed item ({p_idx}, {r_idx}, {i_idx}) listed twice"
                                );
                                assert!(
                                    row_items[i_idx]["focus"].is_object(),
                                    "{pdk} {section}: every listed layout item has a non-null focus spec"
                                );
                                assert_eq!(
                                    row_items[i_idx]["over"].as_bool().unwrap_or(false),
                                    expect_over,
                                    "{pdk} {section}: item over flag must match section"
                                );
                                group_leaf_count += 1;
                            }
                        } else {
                            assert!(
                                seen_refs.insert((p_idx, r_idx, rep_idx)),
                                "{pdk}: placed item ({p_idx}, {r_idx}, {rep_idx}) listed twice"
                            );
                            assert!(
                                row_items[rep_idx]["focus"].is_object(),
                                "{pdk} {section}: every listed layout item has a non-null focus spec"
                            );
                            assert_eq!(
                                row_items[rep_idx]["over"].as_bool().unwrap_or(false),
                                expect_over,
                                "{pdk} {section}: item over flag must match section"
                            );
                            group_leaf_count += 1;
                        }
                    }
                } else if let Some(members) = entry.get("members").and_then(Value::as_array) {
                    assert_eq!(section, "within", "{pdk}: only 'The rest' entries may fold");
                    assert!(
                        members.len() >= 2,
                        "{pdk} {section}: one-place fold must hold >= 2 members"
                    );
                    assert!(
                        entry.get("union_focus").is_none()
                            && entry.get("open_label").is_none()
                            && entry.get("close_label").is_none(),
                        "{pdk} {section}: one-place fold must omit union_focus and open/close labels"
                    );
                    assert_eq!(
                        entry["item_index"].as_u64(),
                        members[0].as_u64(),
                        "{pdk} {section}: one-place fold representative must be first member"
                    );
                    for idx_val in members {
                        let i_idx =
                            usize::try_from(idx_val.as_u64().expect("member index")).unwrap();
                        assert!(
                            seen_refs.insert((p_idx, r_idx, i_idx)),
                            "{pdk}: placed item ({p_idx}, {r_idx}, {i_idx}) listed twice"
                        );
                        assert!(
                            row_items[i_idx]["focus"].is_object(),
                            "{pdk} {section}: every listed layout item has a non-null focus spec"
                        );
                        assert_eq!(
                            row_items[i_idx]["over"].as_bool().unwrap_or(false),
                            expect_over,
                            "{pdk} {section}: item over flag must match section"
                        );
                        group_leaf_count += 1;
                    }
                } else {
                    let i_idx =
                        usize::try_from(entry["item_index"].as_u64().expect("item_index")).unwrap();
                    assert!(
                        seen_refs.insert((p_idx, r_idx, i_idx)),
                        "{pdk}: placed item ({p_idx}, {r_idx}, {i_idx}) listed twice"
                    );
                    assert!(
                        row_items[i_idx]["focus"].is_object(),
                        "{pdk} {section}: every listed layout item has a non-null focus spec"
                    );
                    assert_eq!(
                        row_items[i_idx]["over"].as_bool().unwrap_or(false),
                        expect_over,
                        "{pdk} {section}: item over flag must match section"
                    );
                    group_leaf_count += 1;
                }
            }
            assert_eq!(
                grp["item_count"].as_u64(),
                Some(group_leaf_count as u64),
                "{pdk} {section}: group item_count must match total placed items"
            );
        }
    }

    for part in json["parts"].as_array().expect("parts array") {
        let rows = part["rows"].as_array().expect("rows array");
        let attn = part["attention_order"].as_array().expect("attention_order");
        assert_eq!(attn.len(), rows.len());
        for row in rows {
            if row["folded"].as_bool() == Some(true) {
                for member in row["deck_lines"].as_array().expect("deck_lines") {
                    let check = member["check"].as_str().unwrap();
                    assert!(
                        static_fallback.contains(check),
                        "static fallback missing folded check {check:?} on {pdk}"
                    );
                }
            } else {
                let check = row["check"].as_str().unwrap();
                assert!(
                    static_fallback.contains(check),
                    "static fallback missing check {check:?} on {pdk}"
                );
                // Share and Worst must agree on the single share direction.
                if let Some(share) = row.get("share").and_then(Value::as_object) {
                    assert!(
                        !share.contains_key("max_share_text"),
                        "{pdk} {check:?}: unread ShareSummary.max_share_text must not serialize"
                    );
                    let worst_words = row["worst"]["ratio_words"].as_str().unwrap();
                    let worst_dot = share["strip"]["dots"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|d| d["worst"].as_bool() == Some(true))
                        .expect("strip has worst dot");
                    assert!(
                        worst_dot["tip"]
                            .as_str()
                            .is_some_and(|t| t.ends_with(worst_words)),
                        "{pdk} {check:?}: share strip worst dot {:?} and worst {worst_words:?} must use one direction",
                        worst_dot["tip"]
                    );
                }
                // Unheld items never populate numeric value_limit_text, and unread `places` is absent.
                for item in row
                    .get("items")
                    .and_then(Value::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
                {
                    assert!(
                        item.get("places").is_none(),
                        "{pdk} {check:?}: unread ItemModel.places must not serialize"
                    );
                    if !item["held"].as_bool().unwrap_or(false) {
                        assert_eq!(
                            item.get("value_limit_text")
                                .and_then(Value::as_str)
                                .unwrap_or(""),
                            "",
                            "{pdk} {check:?}: unheld prose in numeric column"
                        );
                    }
                }
            }
        }
    }
    json
}

#[test]
fn inverter_sky130a_and_gf180mcud_signoff_views_render_cleanly() {
    let rf = Runfiles::create().expect("runfiles");

    let sky = assert_block_page(&rf, "INVERTER_SKY130_VIEW", "inverter", "sky130A");
    assert_eq!(sky["has_own_transients"].as_bool(), Some(true));
    // Hot carriers on inverter sky130A carries known_violation acceptance sentences
    // with `bound_words` and marks its accepted items.
    let sky_guide = sky["parts"][1]["rows"].as_array().unwrap();
    let hc = sky_guide
        .iter()
        .find(|r| r["check"].as_str() == Some("Hot carriers"))
        .expect("Hot carriers row");
    assert!(
        hc["acceptances"].as_array().unwrap().iter().any(|a| {
            a["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|it| it["note_text"].as_str().unwrap_or("").contains("at most "))
        }),
        "Hot carriers acceptance sentences should expose bound_words in note_text"
    );
    assert!(
        hc["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["accepted_flag"].as_bool() == Some(true)
                && i.get("bound").is_none()
                && i["bound_words"]
                    .as_str()
                    .unwrap_or("")
                    .starts_with("at most ")
                && i["strip"]["marks"].as_array().is_some_and(|m| m.len() == 1)),
        "Hot carriers should mark RATIO-bounded accepted items with bound_words"
    );
    assert!(
        hc["share"]["strip"]["marks"]
            .as_array()
            .is_some_and(|m| !m.is_empty()),
        "Hot carriers row strip should emit marks for RATIO bounds"
    );
    // Voltages: transients & junctions on inverter sky130A are OK rows with
    // dots past 1 and carry explanatory captions under their strips.
    let sky_rules = sky["parts"][0]["rows"].as_array().unwrap();
    let vt = sky_rules
        .iter()
        .find(|r| r["check"].as_str() == Some("Voltages: transients"))
        .expect("Voltages: transients row");
    assert_eq!(vt["rating"].as_str(), Some("OK"));
    assert_eq!(
        vt["share"]["caption_text"].as_str(),
        Some("10 past 1 (block's transient figure)")
    );
    assert_eq!(vt["share"]["caption_class"].as_str(), Some("dim"));
    // Voltages: junctions on inverter has Worst.within preserved in detail notes
    // and a muted caption explaining its within-tolerance dot past 1.
    let vj = sky_rules
        .iter()
        .find(|r| r["check"].as_str() == Some("Voltages: junctions"))
        .expect("Voltages: junctions row");
    assert_eq!(vj["rating"].as_str(), Some("OK"));
    assert_eq!(
        vj["share"]["caption_text"].as_str(),
        Some("1 past 1 (within tolerance)")
    );
    assert_eq!(vj["share"]["caption_class"].as_str(), Some("dim"));
    assert!(
        !vj["notes"].as_array().unwrap().is_empty(),
        "Worst.within explanation should be shown in detail notes"
    );

    let gf = assert_block_page(&rf, "INVERTER_GF180_VIEW", "inverter", "gf180mcuD");
    let gf_guide = gf["parts"][1]["rows"].as_array().unwrap();
    // Folded quiet guideline-deck OK outputs present on gf180mcuD.
    assert!(
        gf_guide.iter().any(|r| r["folded"].as_bool() == Some(true)),
        "expected folded guideline deck row on inverter gf180mcuD"
    );
    // Route end pads uses counted pad_blocker acceptance rendered as its sentence.
    let pads = gf_guide
        .iter()
        .find(|r| r["check"].as_str() == Some("Route end pads"))
        .expect("Route end pads row");
    assert_eq!(pads["acceptances"][0]["counted"].as_bool(), Some(true));
    assert!(!gf["left_out_ok"].as_array().unwrap().is_empty());
}

/// A focus as the layout view takes it: what it names, in no order.
fn focus_key(focus: &Value) -> String {
    let mut fields: Vec<String> = focus
        .as_object()
        .expect("focus object")
        .iter()
        .map(|(name, value)| match value.as_array() {
            Some(list) => {
                let mut parts: Vec<String> = list.iter().map(Value::to_string).collect();
                parts.sort();
                parts.dedup();
                format!("{name}={}", parts.join(","))
            }
            None => format!("{name}={value}"),
        })
        .collect();
    fields.sort();
    fields.join(";")
}

/// The inverter's pages have no fold; a folded cascode's has both kinds:
/// comparisons of the same devices and nets, at one place, and the cuts of one
/// net, each at its own. Its reports are the ones that its table's consistency
/// test builds.
#[test]
fn folded_cascode_cut_folds_open_only_to_distinct_places() {
    let rf = Runfiles::create().expect("runfiles");
    let page = assert_block_page(
        &rf,
        "FOLDED_CASCODE_CUT_GF180_VIEW",
        "folded_cascode_cut",
        "gf180mcuD",
    );
    let parts = page["parts"].as_array().expect("parts array");
    let (mut one_place, mut openable) = (0usize, 0usize);
    for grp in page["layout_groups"]["within"].as_array().expect("within") {
        let p_idx = usize::try_from(grp["part_index"].as_u64().unwrap()).unwrap();
        let r_idx = usize::try_from(grp["row_index"].as_u64().unwrap()).unwrap();
        let items = parts[p_idx]["rows"][r_idx]["items"].as_array().unwrap();
        let focus_of = |index: &Value| -> String {
            focus_key(&items[usize::try_from(index.as_u64().unwrap()).unwrap()]["focus"])
        };
        for entry in grp["items"].as_array().unwrap() {
            if let Some(places) = entry.get("items").and_then(Value::as_array) {
                openable += 1;
                let keys: std::collections::HashSet<String> = places
                    .iter()
                    .map(|place| focus_of(&place["item_index"]))
                    .collect();
                assert_eq!(
                    keys.len(),
                    places.len(),
                    "a fold's rows are of distinct places"
                );
                for place in places {
                    for member in place["members"].as_array().into_iter().flatten() {
                        assert_eq!(focus_of(member), focus_of(&place["item_index"]));
                    }
                }
                assert!(
                    entry["open_label"]
                        .as_str()
                        .is_some_and(|s| s.starts_with("show "))
                );
            } else if let Some(members) = entry.get("members").and_then(Value::as_array) {
                one_place += 1;
                for member in members {
                    assert_eq!(
                        focus_of(member),
                        focus_of(&entry["item_index"]),
                        "a fold with no control has its entries at one place"
                    );
                }
                assert!(
                    entry["count_tip"]
                        .as_str()
                        .is_some_and(|s| s.contains("at one place"))
                );
            }
        }
    }
    assert!(one_place > 0, "a fold at one place, which doesn't open");
    assert!(
        openable > 0,
        "a fold of several places, which opens to them"
    );
}

/// A real composed parent (`dac_comparator` on `gf180mcuD`, which has no
/// simulations) renders its children's inherited single cuts with the
/// Inherited legend, `Not followed` rating, accepted items naming their child
/// targets, and zero unaccepted shortfalls on `redundant_cuts`.
#[test]
fn dac_comparator_view_shows_inherited_children_and_legend() {
    let rf = Runfiles::create().expect("runfiles");
    let html = read_html(&rf, "DAC_COMPARATOR_GF180_VIEW");
    assert!(
        html.contains("<dt>Inherited</dt>"),
        "dac_comparator sign-off view must show the Inherited legend"
    );
    let page = assert_block_page(
        &rf,
        "DAC_COMPARATOR_GF180_VIEW",
        "dac_comparator",
        "gf180mcuD",
    );
    let rc_row = page["parts"]
        .as_array()
        .expect("parts")
        .iter()
        .flat_map(|p| p["rows"].as_array().expect("rows"))
        .find(|r| r["check"].as_str() == Some("Redundant cuts"))
        .expect("Redundant cuts row present");
    assert_eq!(rc_row["rating"].as_str(), Some("Not followed"));
    assert_eq!(
        rc_row["summary_over_text"].as_str(),
        Some("46 fall short (all accepted)"),
        "all inherited single cuts must be accepted: {rc_row}"
    );
    let items = rc_row["items"].as_array().expect("items");
    assert!(!items.is_empty());
    assert!(
        items
            .iter()
            .all(|it| it["accepted_label"].as_str() == Some("inherited")),
        "every dac_comparator redundant_cuts item is inherited: {items:?}"
    );
    assert!(
        items.iter().any(|it| {
            it["places_first"]
                .as_str()
                .is_some_and(|s| s.contains("//blocks/cdac:cdac"))
        }),
        "expected cdac child target in places_first"
    );
    assert!(
        items.iter().any(|it| {
            it["places_first"]
                .as_str()
                .is_some_and(|s| s.contains("//blocks/strongarm:strongarm"))
        }),
        "expected strongarm child target in places_first"
    );
}

/// Real composed parent `//blocks/buffer` across both PDKs (`gf180mcuD` and
/// `sky130A`) shows Step 4 pool-check inheritance on `Hot carriers`:
/// - `gf180mcuD`: all 4 `V_DS` shortfalls inherit from `inverter` (X1) and
///   `inverter_x3` (X2) with zero parent `hot_carriers` entries;
/// - `sky130A`: `X1/MP`, `X2/MN`, and `X2/MP` inherit while `X1/MN: V_DS`
///   stays parent-owned (`known violation`) because the buffer drives it
///   strictly harder than `inverter`'s own sign-off.
#[test]
fn buffer_gf180mcud_and_sky130a_views_show_inherited_hot_carriers_and_legend() {
    let rf = Runfiles::create().expect("runfiles");

    let gf_html = read_html(&rf, "BUFFER_GF180_VIEW");
    assert!(
        gf_html.contains("<dt>Inherited</dt>"),
        "buffer gf180mcuD view must show the Inherited legend"
    );
    let gf = assert_block_page(&rf, "BUFFER_GF180_VIEW", "buffer", "gf180mcuD");
    let gf_hc = gf["parts"][1]["rows"]
        .as_array()
        .expect("gf180 guideline rows")
        .iter()
        .find(|r| r["check"].as_str() == Some("Hot carriers"))
        .expect("Hot carriers row on gf180mcuD");
    assert_eq!(gf_hc["rating"].as_str(), Some("Not followed"));
    assert_eq!(
        gf_hc["share"]["over_unaccepted_count"]
            .as_u64()
            .unwrap_or(0),
        0,
        "all gf180mcuD hot_carriers shortfalls must be accepted via inheritance"
    );
    let gf_over: Vec<&Value> = gf_hc["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|it| it["over"].as_bool() == Some(true))
        .collect();
    assert_eq!(gf_over.len(), 4);
    assert!(
        gf_over
            .iter()
            .all(|it| it["accepted_label"].as_str() == Some("inherited")),
        "all 4 gf180mcuD buffer hot_carriers V_DS items must inherit: {gf_over:?}"
    );

    let sky_html = read_html(&rf, "BUFFER_SKY130_VIEW");
    assert!(
        sky_html.contains("<dt>Inherited</dt>"),
        "buffer sky130A view must show the Inherited legend"
    );
    let sky = assert_block_page(&rf, "BUFFER_SKY130_VIEW", "buffer", "sky130A");
    let sky_hc = sky["parts"][1]["rows"]
        .as_array()
        .expect("sky130 guideline rows")
        .iter()
        .find(|r| r["check"].as_str() == Some("Hot carriers"))
        .expect("Hot carriers row on sky130A");
    assert_eq!(sky_hc["rating"].as_str(), Some("Not followed"));
    assert_eq!(
        sky_hc["share"]["over_unaccepted_count"]
            .as_u64()
            .unwrap_or(0),
        0,
        "all sky130A hot_carriers shortfalls must be accepted"
    );
    let sky_over: Vec<(&str, Option<&str>)> = sky_hc["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter(|it| it["over"].as_bool() == Some(true))
        .map(|it| (it["item"].as_str().unwrap(), it["accepted_label"].as_str()))
        .collect();
    assert_eq!(sky_over.len(), 4);
    assert!(
        sky_over.contains(&("X1/MN: V_DS", Some("known violation"))),
        "X1/MN: V_DS is strictly worse in buffer and must stay parent-owned: {sky_over:?}"
    );
    for inh_name in ["X1/MP: V_DS", "X2/MN: V_DS", "X2/MP: V_DS"] {
        assert!(
            sky_over.contains(&(inh_name, Some("inherited"))),
            "{inh_name} must inherit on sky130A: {sky_over:?}"
        );
    }
}
