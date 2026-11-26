//! Unit tests for [`crate::html`].

use super::{ALPINE, Heading, default_id, fragment, json, page, valid_id};
use crate::model;
use crate::testing::{TEXT, declarations, scene};

fn sample_fragment(id: &str) -> String {
    let model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    fragment(
        &model,
        &Heading {
            title: "pair".into(),
            pdk: "sky130A".into(),
        },
        "<svg class=\"schematic\" viewBox=\"0 0 600 300\"></svg>",
        [0.0, 0.0, 600.0, 300.0],
        id,
        480,
    )
}

#[test]
fn the_fragment_is_scoped_to_its_root_and_holds_no_alpine() {
    let html = sample_fragment("view-1");
    assert!(html.starts_with(
        r#"<div id="view-1" class="ledare-view schematic-view" tabindex="-1" style="display:block;height:480px"><template shadowrootmode="open"><style>"#
    ));
    assert!(html.contains(r#"</style><div class="shell">"#));
    let tpl_end = html.find("</template>").expect("closing shadow template");
    assert_eq!(html[..tpl_end].matches("<style>").count(), 1);
    assert_eq!(
        html[tpl_end..].matches("<style>").count(),
        0,
        "no light-DOM style outside the shadow root"
    );
    assert!(html.contains("style=\"display:block;height:480px\""));
    // What is marked on the drawing is coloured, and nothing of it is
    // dimmed: no rule of the drawing's sets an opacity.
    let style = html
        .split("<style>")
        .nth(1)
        .unwrap()
        .split("</style>")
        .next()
        .unwrap();
    for rule in style.split('}') {
        if let Some((selectors, declarations)) = rule.split_once('{')
            && selectors.contains("svg.schematic")
        {
            assert!(
                !declarations.contains("opacity"),
                "`{rule}` dims the drawing"
            );
        }
    }
    assert!(!html.contains("Alpine has already been initialized"));
    // Nothing that a page loads from elsewhere.
    for loads in [" src=", " href=", "@import", "url("] {
        assert!(!html.contains(loads), "{loads}");
    }
    // The panel waits in a template, which the script mounts.
    assert_eq!(html.matches("<template class=\"panes\">").count(), 1);
    assert!(html.contains(r#"x-data="$el.ledareSchematicView()""#));
    assert!(html.contains(r#"x-on:click="pin($el)""#));
    // The badge, the idle entry with the doc's first paragraph alone.
    assert!(html.contains("pair \u{b7} sky130A"));
    assert!(html.contains("A pair for the view's tests."));
    assert!(!html.contains("Its second paragraph"));
    // An entry of each part, net and intent, and their places.
    for entry in [
        r#"data-kind="part" data-name="M1""#,
        r#"data-kind="net" data-name="vss""#,
        r#"data-kind="intent" data-name="3""#,
    ] {
        assert!(html.contains(entry), "{entry}");
    }
    assert!(html.contains("pair.schi:13"));
    assert!(html.contains(
        "This variant lacks it: its <code>when</code>, <code>long</code>, is false here."
    ));
    assert!(html.contains(
        "<div class=\"why\">The pair moderate.</div><div class=\"why\">A second paragraph.</div>"
    ));
    // A mark of each present intent with parts, none of an absent one.
    assert!(html.contains(r#"<g data-intent="0"><rect "#));
    // Each of its elements closed, as no SVG element is void in HTML.
    let mark = html.split(r#"<g data-intent="0">"#).nth(1).unwrap();
    let mark = mark.split("</g>").next().unwrap();
    assert_eq!(
        mark.matches("<rect ").count(),
        mark.matches("</rect>").count()
    );
    assert_eq!(mark.matches("<rect ").count(), 2);
    assert_eq!(mark.matches("<line ").count(), 1);
    assert_eq!(mark.matches("</line>").count(), 1);
    assert!(!html.contains(r#"<g data-intent="3">"#));
    assert!(html.contains(r#"<svg class="marks" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 300" aria-hidden="true">"#));
}

#[test]
fn the_page_holds_alpine_once_after_its_fragment() {
    let frag = sample_fragment("view-2");
    let page = page("pair schematic", &frag);
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert_eq!(
        page.matches("Alpine has already been initialized").count(),
        1
    );
    let at_fragment = page.find("id=\"view-2\"").unwrap();
    let at_alpine = page.find("Alpine has already been initialized").unwrap();
    assert!(
        at_fragment < at_alpine,
        "Alpine starts after the fragment's script"
    );
    assert!(page.contains("color-scheme:light dark"));
    assert!(!ALPINE.contains("</script"));
}

#[test]
fn the_json_names_what_the_script_marks() {
    let model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    let json = json(&model);
    assert!(json.starts_with(r#"{"parts":["M1","M2"],"nets":["a","vss","x","y"],"intents":["#));
    assert!(json.contains(r#"{"parts":[],"nets":[],"present":false}"#));
    assert!(!json.contains('<'));
}

#[test]
fn ids_validate_and_hash_title() {
    assert!(valid_id("a-1_b"));
    assert!(!valid_id("1a"));
    assert!(!valid_id("a b"));
    assert_eq!(
        default_id("latch bare", "0123456789abcdef"),
        "schematic-view-latch-bare-01234567"
    );
}
