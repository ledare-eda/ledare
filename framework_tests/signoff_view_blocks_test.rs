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

fn assert_block_page(rf: &Runfiles, view_env: &str, pdk: &str) -> Value {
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
        Some(format!("inverter \u{b7} {pdk}").as_str())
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
        "{pdk}: inverter has placed items in layout_groups"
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
                if let Some(members) = entry.get("items").and_then(Value::as_array) {
                    assert_eq!(section, "within", "{pdk}: only 'The rest' entries may fold");
                    assert!(
                        members.len() >= 2,
                        "{pdk} {section}: folded entry must hold >= 2 members"
                    );
                    assert!(
                        entry["union_focus"].is_object(),
                        "{pdk} {section}: folded entry must carry union_focus"
                    );
                    assert_eq!(
                        entry["item_index"].as_u64(),
                        members[0]["item_index"].as_u64(),
                        "{pdk} {section}: folded entry representative must be first member"
                    );
                    for m in members {
                        assert!(
                            m.get("focus").is_none() && m.get("item").is_none(),
                            "{pdk} {section}: folded member must be a pointer without copied item fields"
                        );
                        let i_idx =
                            usize::try_from(m["item_index"].as_u64().expect("member item_index"))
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

    let sky = assert_block_page(&rf, "INVERTER_SKY130_VIEW", "sky130A");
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

    let gf = assert_block_page(&rf, "INVERTER_GF180_VIEW", "gf180mcuD");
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
