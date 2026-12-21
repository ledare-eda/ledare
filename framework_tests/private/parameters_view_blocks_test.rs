// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! End-to-end verification of `<name>_<pdk>_parameters_view` across diverse
//! real blocks and variants on both PDKs (`sky130A` and `gf180mcuD`), with zero
//! simulation or layout actions:
//! - `strongarm_four_tracks` (`sky130A`): variant diffs, NMOS/PMOS schematic
//!   enrichment, `EdgePin` ruler with `bottom` edge, `NoMatchedEnclosures`
//!   waiver, `Lifetime` with nominal supply voltages, 11 `Quantity` cells,
//!   `.proto` docstrings, and Arborium-highlighted canonical `.txtpb`.
//! - `strongarm` (`gf180mcuD`): base block on the second PDK, no Diff tab.
//! - `cdac` (`sky130A`): non-MOSFET `Length`/`int32` parameters and
//!   `SingleCuts` waiver with 28 `at` vias.
//! - `buffer` (`sky130A`): recursive child blocks (`inverter` and variant child
//!   `inverter_x3` with inline diffs and child schematic polarity enrichment).
//! - `ota` (`sky130A`): `MatchGroup.Level` pills and parameter `Quantity`.
//! - `double_tail` (`sky130A`): nested `DummySwitches` `Ratio` fields and unset
//!   optional fields.
//! - `dac_comparator` (`sky130A`): block without a spec (no requirements
//!   section) and two recursive child blocks (`dac` + `comparator`).
//! - `current_dac` (`sky130A`): `.schi.star` procedural schematic (no static
//!   MOSFET polarity/part guessing) and proto default origin.
//! - `miller_ota` (`sky130A` `fragment` output group): composable fragment
//!   carrying the shared probe group and no Alpine bundle.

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

fn assert_standalone_page(rf: &Runfiles, env_var: &str, expected_badge: &str) -> (String, Value) {
    let html = read_html(rf, env_var);
    assert!(html.starts_with("<!DOCTYPE html>"), "{env_var}: HTML5");
    assert!(
        html.contains("class=\"ledare-view parameters-view\""),
        "{env_var}: host class"
    );
    assert!(
        html.contains("<template shadowrootmode=\"open\">"),
        "{env_var}: Declarative Shadow DOM"
    );
    assert_eq!(
        html.matches("Alpine has already been initialized").count(),
        1,
        "{env_var}: Alpine embedded once"
    );
    assert!(
        html.contains("<template class=\"live\">"),
        "{env_var}: Alpine live template present"
    );
    assert!(
        !html.contains("<div class=\"static\">"),
        "{env_var}: static fallback omitted"
    );

    let json = extract_json(&html);
    assert_eq!(json["badge"].as_str(), Some(expected_badge));
    (html, json)
}

#[test]
fn strongarm_four_tracks_and_gf180_render_all_builtin_sections_and_enrichment() {
    let rf = Runfiles::create().expect("runfiles");

    let (html, sky) = assert_standalone_page(
        &rf,
        "STRONGARM_FOUR_TRACKS_SKY130",
        "strongarm_four_tracks \u{b7} sky130A",
    );
    assert_eq!(
        sky["probe_group"].as_str(),
        Some("//blocks/strongarm:strongarm_four_tracks@sky130A")
    );
    assert_eq!(sky["variant_of_name"].as_str(), Some("strongarm"));
    let tabs = sky["tabs"].as_array().expect("tabs");
    assert_eq!(tabs.len(), 3);
    assert_eq!(tabs[1]["label"].as_str(), Some("Diff vs strongarm (2)"));
    assert_eq!(tabs[1]["has_dot"].as_bool(), Some(true));

    let mosfets = sky["parameters"]["mosfets"].as_array().expect("mosfets");
    assert_eq!(mosfets.len(), 6);
    assert_eq!(mosfets[0]["name"].as_str(), Some("input"));
    assert_eq!(mosfets[0]["pol_letter"].as_str(), Some("N"));
    assert_eq!(mosfets[0]["parts_text"].as_str(), Some("M1, M2"));
    assert!(
        !mosfets[0]["detail"]["doc"]
            .as_str()
            .unwrap_or("")
            .is_empty(),
        "protoc --include_source_info populates .proto field docstrings"
    );
    assert_eq!(mosfets[3]["pol_letter"].as_str(), Some("P"));

    let options = sky["parameters"]["options"].as_array().expect("options");
    let dummy = options
        .iter()
        .find(|o| o["name"].as_str() == Some("output_dummy_switches"))
        .expect("output_dummy_switches");
    assert_eq!(dummy["parts_text"].as_str(), Some("MD7, MD8"));
    let crossing = options
        .iter()
        .find(|o| o["name"].as_str() == Some("output_crossing"))
        .expect("output_crossing");
    assert_eq!(crossing["changed"].as_bool(), Some(true));
    assert_eq!(crossing["value_text"].as_str(), Some("FOUR_TRACKS"));
    assert_eq!(crossing["origin_badge"].as_str(), Some("variant"));

    let input_offset = options
        .iter()
        .find(|o| o["name"].as_str() == Some("input_offset"))
        .expect("input_offset");
    assert_eq!(input_offset["kind"].as_str(), Some("length"));
    assert_eq!(input_offset["value_text"].as_str(), Some("650 nm"));

    let pins = sky["parameters"]["edge_pins"]
        .as_array()
        .expect("edge_pins");
    assert!(pins.is_empty());

    let waivers = sky["parameters"]["waivers"].as_array().expect("waivers");
    assert_eq!(waivers.len(), 1);
    assert_eq!(waivers[0]["name"].as_str(), Some("no_matched_enclosures"));
    assert_eq!(waivers[0]["changed"].as_bool(), Some(true));

    let lt = &sky["requirements"]["lifetime"];
    assert_eq!(lt["temp_text"].as_str(), Some("90 \u{b0}C"));
    let scales = lt["scales"].as_array().expect("lifetime scales");
    assert_eq!(scales.len(), 3);
    assert_eq!(scales[1]["voltage_text"].as_str(), Some("1.8 V"));
    assert_eq!(scales[1]["is_nominal"].as_bool(), Some(true));

    assert_eq!(
        sky["requirements"]["quantities"].as_array().map(Vec::len),
        Some(11)
    );
    // Server-rendered .txtpb tab contains Arborium-highlighted canonical sources.
    let live_start = html.find("<template class=\"live\">").unwrap();
    let live_part = &html[live_start..];
    assert!(live_part.contains("StrongArmParameters"));
    assert!(live_part.contains("StrongArmRequirements"));
    assert!(live_part.contains("<a-at>output_crossing</a-at>"));
    assert!(live_part.contains("<a-n>FOUR_TRACKS</a-n>"));

    // Base strongarm on gf180mcuD has 2 tabs (Overview + .txtpb) and PDK supply voltage.
    let (_gf_html, gf) =
        assert_standalone_page(&rf, "STRONGARM_GF180", "strongarm \u{b7} gf180mcuD");
    assert_eq!(gf["tabs"].as_array().map(Vec::len), Some(2));
    let gf_scales = gf["requirements"]["lifetime"]["scales"]
        .as_array()
        .expect("gf180 lifetime scales");
    assert!(
        gf_scales
            .iter()
            .any(|s| s["voltage_text"].as_str().unwrap_or("").ends_with(" V")),
        "gf180mcuD lifetime scales carry PDK nominal supply voltage"
    );
}

#[test]
fn cdac_buffer_ota_double_tail_dac_comparator_and_current_dac_render_cleanly() {
    let rf = Runfiles::create().expect("runfiles");

    // 1. cdac: non-MOSFET parameters + SingleCuts with 28 `at` vias
    let (_cdac_html, cdac) = assert_standalone_page(&rf, "CDAC_SKY130", "cdac \u{b7} sky130A");
    assert!(cdac["parameters"]["mosfets"].as_array().unwrap().is_empty());
    assert_eq!(
        cdac["parameters"]["layout_state_pill"].as_str(),
        Some("ledare.SingleCuts")
    );
    let sc = &cdac["parameters"]["waivers"][0];
    assert_eq!(sc["summary"].as_str(), Some("28 vias"));
    assert_eq!(
        sc["entries"][0]["at_vias"].as_array().map(Vec::len),
        Some(28)
    );

    // 2. buffer: two recursive children (`first` base + `second` variant with inline diffs & polarity)
    let (_buf_html, buf) = assert_standalone_page(&rf, "BUFFER_SKY130", "buffer \u{b7} sky130A");
    let children = buf["parameters"]["children"].as_array().expect("children");
    assert_eq!(children.len(), 2);
    assert_eq!(children[0]["field_name"].as_str(), Some("first"));
    assert_eq!(children[0]["is_variant"].as_bool(), Some(false));
    assert_eq!(
        children[0]["body"]["options"][0]["pol_letter"].as_str(),
        Some("N")
    );
    assert_eq!(
        children[0]["body"]["options"][0]["parts_text"].as_str(),
        Some("MN")
    );
    assert_eq!(children[1]["field_name"].as_str(), Some("second"));
    assert_eq!(children[1]["is_variant"].as_bool(), Some(true));
    assert_eq!(
        children[1]["variant_badge"].as_str(),
        Some("variant of inverter \u{b7} 3 changed")
    );
    assert_eq!(
        children[1]["body"]["options"][0]["changed"].as_bool(),
        Some(true)
    );
    let second_targets = children[1]["body"]["options"][0]["detail"]["probe_targets"]
        .as_array()
        .expect("second stage probe_targets");
    assert_eq!(second_targets[0]["kind"].as_str(), Some("part"));
    assert_eq!(second_targets[0]["name"].as_str(), Some("MN"));
    assert_eq!(
        second_targets[0]["group"].as_str(),
        Some("//blocks/buffer:inverter_x3@sky130A"),
        "child-stage chips emit the child module's own probe group"
    );

    // 3. ota: MatchGroup.Level pills + parameter Quantity
    let (_ota_html, ota) = assert_standalone_page(&rf, "OTA_SKY130", "ota \u{b7} sky130A");
    let ota_opts = ota["parameters"]["options"]
        .as_array()
        .expect("ota options");
    assert!(
        ota_opts
            .iter()
            .any(|o| o["name"].as_str() == Some("bias_current")
                && o["value_text"].as_str() == Some("10 \u{b5}A"))
    );
    assert!(
        ota_opts
            .iter()
            .any(|o| o["name"].as_str() == Some("input_matching")
                && o["kind"].as_str() == Some("match")
                && o["value_text"].as_str() == Some("MODERATE"))
    );

    // 4. double_tail: nested DummySwitches flattened into Ratio rows with schematic parts
    let (_dt_html, dt) =
        assert_standalone_page(&rf, "DOUBLE_TAIL_SKY130", "double_tail \u{b7} sky130A");
    assert_eq!(
        dt["parameters"]["mosfets"].as_array().map(Vec::len),
        Some(7)
    );
    let dt_opts = dt["parameters"]["options"].as_array().expect("dt options");
    assert!(
        dt_opts
            .iter()
            .any(|o| o["name"].as_str() == Some("dummy_switches.precharge")
                && o["parts_text"].as_str() == Some("MD3, MD4"))
    );
    assert_eq!(
        dt["parameters"]["unset_optional"].as_array().map(Vec::len),
        Some(1)
    );

    // 5. dac_comparator: no spec / no requirements + two recursive children
    //    (`.schi.star` parent carrying `.schi` child `comparator` enriched with
    //    both its `.schi` and its elaborated circuit protobuf via `_BlockViewChildrenInfo`)
    let (_dc_html, dc) = assert_standalone_page(
        &rf,
        "DAC_COMPARATOR_SKY130",
        "dac_comparator \u{b7} sky130A",
    );
    assert!(dc["requirements"].is_null(), "no spec -> no requirements");
    let dc_children = dc["parameters"]["children"]
        .as_array()
        .expect("dc children");
    assert_eq!(dc_children.len(), 2);
    assert_eq!(dc_children[1]["field_name"].as_str(), Some("comparator"));
    let dc_comp_mos = dc_children[1]["body"]["mosfets"]
        .as_array()
        .expect("comparator mosfets");
    assert_eq!(dc_comp_mos.len(), 6);
    assert_eq!(dc_comp_mos[0]["pol_letter"].as_str(), Some("N"));
    assert_eq!(dc_comp_mos[0]["parts_text"].as_str(), Some("M1, M2"));
    let dc_comp_opts = dc_children[1]["body"]["options"]
        .as_array()
        .expect("comparator options");
    assert!(
        dc_comp_opts
            .iter()
            .any(|o| o["name"].as_str() == Some("input_offset")
                && o["value_text"].as_str() == Some("650 nm"))
    );

    // 6. current_dac: `.schi.star` renders cleanly without static AST guessing
    let (_idac_html, idac) =
        assert_standalone_page(&rf, "CURRENT_DAC_SKY130", "current_dac \u{b7} sky130A");
    let idac_mos = idac["parameters"]["mosfets"]
        .as_array()
        .expect("idac mosfets");
    assert_eq!(idac_mos.len(), 2);
    assert_eq!(idac_mos[0]["pol_letter"].as_str(), Some(""));
    assert_eq!(idac_mos[1]["pol_letter"].as_str(), Some(""));
    assert_eq!(idac_mos[0]["parts_text"].as_str(), Some(""));
    assert_eq!(idac_mos[1]["parts_text"].as_str(), Some(""));
    assert!(
        idac["parameters"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .any(|o| o["name"].as_str() == Some("bits")
                && o["origin_badge"].as_str() == Some("default"))
    );

    // 7. buck_stage: large widths and 3-digit finger counts (`550`, `100`) inside `.mos-scroll`
    let (buck_html, buck) =
        assert_standalone_page(&rf, "BUCK_STAGE_SKY130", "buck_stage \u{b7} sky130A");
    assert!(buck_html.contains("class=\"mos-scroll\""));
    let buck_mos = buck["parameters"]["mosfets"]
        .as_array()
        .expect("buck_stage mosfets");
    assert_eq!(buck_mos[0]["nf"].as_i64(), Some(550));
    assert_eq!(buck_mos[1]["nf"].as_i64(), Some(100));

    // 8. miller_ota fragment output group: no DOCTYPE, no Alpine, shared probe group
    let frag = read_html(&rf, "MILLER_OTA_FRAGMENT");
    assert!(!frag.starts_with("<!DOCTYPE html>"));
    assert!(!frag.contains("Alpine has already been initialized"));
    assert!(frag.contains("class=\"ledare-view parameters-view\""));
    assert!(frag.contains("data-probe-group=\"//blocks/miller_ota:miller_ota@sky130A\""));
}
