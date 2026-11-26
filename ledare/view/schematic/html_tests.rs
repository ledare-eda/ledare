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
        None,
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
        r#"<div id="view-1" class="ledare-view schematic-view" tabindex="-1" style="display:block;height:480px" data-probe-group="pair@sky130A"><template shadowrootmode="open"><style>"#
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
    // Nothing that a page loads from elsewhere: a `url(` names an element of
    // the fragment's own, an intent's clip path, never a resource.
    for loads in [" src=", " href=", "@import"] {
        assert!(!html.contains(loads), "{loads}");
    }
    assert_eq!(html.matches("url(").count(), html.matches("url(#").count());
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
    // A mark of each present intent with parts, none of an absent one: its
    // boxes and a pair's axis, each element closed, as no SVG element is void
    // in HTML.
    let mark = html.split(r#"<g data-intent="0">"#).nth(1).unwrap();
    let mark = mark.split("</line></g>").next().unwrap();
    assert!(mark.starts_with("<rect "), "{mark}");
    assert_eq!(
        mark.matches("<rect ").count(),
        mark.matches("</rect>").count()
    );
    assert_eq!(mark.matches("<rect ").count(), 2);
    assert_eq!(mark.matches("<line ").count(), 1);
    // One group for the drawing's wires, which the script fills, clipped to
    // the boxes of every such intent: a clip path's rects, with no group
    // among them, each shown with its intent.
    let clip = html
        .split(r#"<clipPath class="inside" id=""#)
        .nth(1)
        .unwrap();
    let (clip_id, clip) = clip.split_once('"').unwrap();
    assert!(clip_id.ends_with("-inside"), "{clip_id}");
    let (clip, after) = clip.split_once("</clipPath>").unwrap();
    assert_eq!(clip.matches(r#"<rect data-intent="0" "#).count(), 2);
    assert!(!clip.contains("<g"), "{clip}");
    assert!(!clip.contains(r#"data-intent="3""#), "{clip}");
    assert!(
        after.starts_with(&format!(
            r#"<g class="frame-wires" clip-path="url(#{clip_id})"></g>"#
        )),
        "{after}"
    );
    assert_eq!(html.matches(r#"class="frame-wires""#).count(), 1);
    // The mask of the drawing's wires: the whole drawing, and a hole of each
    // such intent's boxes, which the script opens with the mark.
    let mask = html.split(r#"<mask class="outside" id=""#).nth(1).unwrap();
    let mask = mask.split("</mask>").next().unwrap();
    assert!(
        mask.contains(
            r#"-outside" maskUnits="userSpaceOnUse" x="0" y="0" width="600" height="300">"#
        ),
        "{mask}"
    );
    assert!(
        mask.contains(r#"<rect class="whole" x="0" y="0" width="600" height="300"></rect>"#),
        "{mask}"
    );
    let hole = mask
        .split(r#"<g class="hole" data-intent="0">"#)
        .nth(1)
        .unwrap();
    let hole = hole.split("</g>").next().unwrap();
    assert_eq!(hole.matches("<rect ").count(), 2);
    assert!(!mask.contains(r#"data-intent="3""#));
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
fn explicit_probe_group_distinguishes_same_title_targets_across_packages() {
    use buffa::Message;
    use declarations_rust_proto::ledare::procedural::Declarations;
    use scene_rust_proto::ledare::schematic::Scene;

    let scene_bytes = Scene::default().encode_to_vec();
    let decl_bytes = Declarations::default().encode_to_vec();
    let render_for = |group: &str| {
        crate::render(
            &crate::Inputs {
                scene: &scene_bytes,
                declarations: &decl_bytes,
                text: "schematic(ports = [], parts = {})",
                file_name: "ota.schi",
                heading: Heading {
                    title: "ota".into(),
                    pdk: "sky130A".into(),
                },
                probe_group: Some(group),
            },
            true,
            &crate::html::Options::default(),
        )
        .expect("fragment renders")
    };
    let frag_a = render_for("//a:ota@sky130A");
    let frag_b = render_for("//b:ota@sky130A");
    assert!(frag_a.contains(r#"data-probe-group="//a:ota@sky130A""#));
    assert!(frag_b.contains(r#"data-probe-group="//b:ota@sky130A""#));
    assert!(frag_a.contains("ota \u{b7} sky130A"));
    assert!(frag_b.contains("ota \u{b7} sky130A"));
    let id_of = |frag: &str| {
        frag.split("id=\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .expect("id attribute")
            .to_owned()
    };
    assert_ne!(id_of(&frag_a), id_of(&frag_b));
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
