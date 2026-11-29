// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use crate::enrich::Enrichment;
use crate::html::Options;
use crate::render;
use parameters_view_rust_proto::ledare::view::parameters::{
    FieldView, MessageView, MosfetSizeValue, ParametersViewData, Polarity, QuantityValue,
    RawTextproto, field_view,
};

#[test]
fn renders_standalone_page_and_fragment_with_shadow_dom_and_arborium_raw_tab() {
    let mut params = MessageView {
        short_name: "DemoParameters".into(),
        proto_file: "demo/demo.proto".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "input".into(),
        number: 1,
        type_name: "ledare.MosfetSize".into(),
        required: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
            w_nm: 2000,
            l_nm: 300,
            fingers: 2,
            multiplier: 4,
            polarity: Polarity::POLARITY_NMOS.into(),
            parts: vec!["M1".into(), "M2".into()],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let mut reqs = MessageView {
        short_name: "DemoRequirements".into(),
        ..Default::default()
    };
    reqs.fields.push(FieldView {
        name: "load".into(),
        number: 1,
        type_name: "ledare.Quantity".into(),
        required: true,
        dimension: "F".into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Quantity(Box::new(QuantityValue {
            value: 5e-15,
            unit: "F".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let data = ParametersViewData {
        block: "//demo:demo".into(),
        name: "demo".into(),
        pdk: "pdkA".into(),
        parameters: Some(params).into(),
        requirements: Some(reqs).into(),
        parameters_raw: Some(RawTextproto {
            title: "demo_pdkA_parameters.txtpb".into(),
            subtitle: "canonical merged textproto".into(),
            content: "# header\ninput { w { um: 2 } l { um: 0.3 } }\n".into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };

    let page = render(&data, &Enrichment::default(), &Options::default(), false).unwrap();
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.contains("class=\"ledare-view parameters-view\""));
    assert!(page.contains("data-probe-group=\"//demo:demo@pdkA\""));
    assert!(page.contains("<template shadowrootmode=\"open\">"));
    assert!(!page.contains("<div class=\"static\">"));
    assert_eq!(
        page.matches("Alpine has already been initialized").count(),
        1
    );
    let live_idx = page.find("<template class=\"live\">").unwrap();
    let live_part = &page[live_idx..];
    assert!(live_part.contains("<a-c># header</a-c>"));
    assert!(live_part.contains("<a-at>input</a-at>"));
    assert!(live_part.contains("<a-n>0.3</a-n>"));
    assert!(page.contains("DemoParameters"));
    assert!(page.contains("for the block's schematics and layout"));
    assert!(page.contains("used by the specification"));
    assert!(page.contains("5 fF"));
    assert!(page.contains("--cv-prop"));

    let frag = render(&data, &Enrichment::default(), &Options::default(), true).unwrap();
    assert!(!frag.starts_with("<!DOCTYPE html>"));
    assert!(!frag.contains("Alpine has already been initialized"));
    assert!(!frag.contains("<div class=\"static\">"));
    assert!(frag.contains("class=\"ledare-view parameters-view\""));
    assert!(frag.contains("<template class=\"live\">"));
}

#[test]
fn rejects_invalid_id() {
    let data = ParametersViewData {
        name: "demo".into(),
        pdk: "pdkA".into(),
        ..Default::default()
    };
    let res = render(
        &data,
        &Enrichment::default(),
        &Options {
            id: Some("9bad".into()),
            ..Options::default()
        },
        true,
    );
    assert!(res.is_err());
}

#[test]
fn renders_mixed_edge_pins_with_separate_labeled_rulers_in_live_data() {
    use parameters_view_rust_proto::ledare::view::parameters::{EdgePinEntry, EdgePinsValue};

    let mut params = MessageView {
        short_name: "MixedPins".into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "pins".into(),
        number: 1,
        type_name: "repeated ledare.EdgePin".into(),
        repeated: true,
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
            pins: vec![
                EdgePinEntry {
                    port: "inp".into(),
                    at_nm: -650,
                    given_in_nm: true,
                    edge: "bottom".into(),
                    ..Default::default()
                },
                EdgePinEntry {
                    port: "inn".into(),
                    at_nm: 650,
                    given_in_nm: true,
                    edge: "left".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    });
    let data = ParametersViewData {
        block: "//demo:mixed".into(),
        name: "mixed".into(),
        pdk: "pdkA".into(),
        parameters: Some(params).into(),
        ..Default::default()
    };

    let page = render(&data, &Enrichment::default(), &Options::default(), false).unwrap();
    let live_idx = page.find("<template class=\"live\">").unwrap();
    let live_part = &page[live_idx..];
    assert!(live_part.contains("\"edge_label\":\"bottom edge (x)\""));
    assert!(live_part.contains("\"edge_label\":\"left edge (y)\""));
}

#[test]
fn escapes_asset_scanner_sequences_across_complete_fragment_and_inline_json() {
    use parameters_view_rust_proto::ledare::view::parameters::{ScalarValue, scalar_value};

    let doc = "See `/assets/example.svg` and url(/assets/doc.svg) or URL(/assets/upper.svg).";
    let raw_snippet = "note: \"`/assets/snippet.svg` url(/assets/snippet.svg)\"";
    let raw_title = "demo `/assets/title.svg` url(/assets/title.svg)";
    let raw_subtitle = "sub `/assets/sub.svg` URL(/assets/sub.svg)";
    let raw_content = "# See `/assets/raw.svg` and url(/assets/raw.svg)\nnote: \"`/assets/v.svg` URL(/assets/v.svg)\"\n";

    let mut params = MessageView {
        short_name: "ScannerSafe".into(),
        doc: doc.into(),
        ..Default::default()
    };
    params.fields.push(FieldView {
        name: "note".into(),
        number: 1,
        type_name: "string".into(),
        doc: doc.into(),
        raw_text: raw_snippet.into(),
        is_set: true,
        is_active: true,
        value: Some(field_view::Value::Scalar(Box::new(ScalarValue {
            kind: scalar_value::Kind::SCALAR_STRING.into(),
            display: "\"`/assets/val.svg` url(/assets/val.svg)\"".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let data = ParametersViewData {
        block: "//demo:scanner".into(),
        name: "scanner".into(),
        pdk: "pdkA".into(),
        parameters: Some(params).into(),
        parameters_raw: Some(RawTextproto {
            title: raw_title.into(),
            subtitle: raw_subtitle.into(),
            content: raw_content.into(),
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };

    let frag = render(&data, &Enrichment::default(), &Options::default(), true).unwrap();
    // Across the entire fragment, none of the input paths may appear in
    // asset-scanner-sensitive forms (backtick-wrapped or `url(...)`).
    assert!(
        !frag.contains("`/assets/"),
        "fragment emitted backtick-wrapped asset path"
    );
    assert!(
        !frag.to_ascii_lowercase().contains("url(/assets/"),
        "fragment emitted url(/assets/...) reference"
    );

    // Beyond the static `<style>` block comments and bundled JS, the rendered
    // shadow markup (titles, subtitles, Arborium code) and inline JSON must
    // contain no literal backticks or `url(` openings at all.
    let style_end = frag.find("</style>").unwrap() + "</style>".len();
    let json_marker = "<script type=\"application/json\">";
    let json_start = frag.find(json_marker).unwrap() + json_marker.len();
    let json_end = frag[json_start..].find("</script>").unwrap() + json_start;
    let markup_and_json = &frag[style_end..json_end];
    assert!(
        !markup_and_json.contains('`'),
        "fragment markup/JSON emitted literal backtick: {markup_and_json}"
    );
    assert!(
        !markup_and_json.to_ascii_lowercase().contains("url("),
        "fragment markup/JSON emitted literal url(: {markup_and_json}"
    );

    let parsed: serde_json::Value = serde_json::from_str(&frag[json_start..json_end]).unwrap();
    let opt = &parsed["parameters"]["options"][0];
    assert_eq!(opt["detail"]["doc"], doc);
    assert_eq!(opt["detail"]["raw_text"], raw_snippet);
}
