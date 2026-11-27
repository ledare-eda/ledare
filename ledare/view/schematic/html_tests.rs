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
                children: &[],
                modules: &[],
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
    // Where it shows each net, part and pin, which a block's view has too,
    // and no outside names nor notes, which a scene's view's host gives.
    assert!(json.contains(r#","anchors":{"#));
    assert!(json.contains(r#""pin:M1.d":[0,0]"#), "{json}");
    assert!(!json.contains("\"outside\":") && !json.contains("\"notes\":"));
}

fn scene_view(id: &str, options: &super::SceneOptions) -> String {
    super::scene_fragment(
        &model::scene_model(&scene()),
        "<svg class=\"schematic\" viewBox=\"0 0 600 300\"></svg>",
        [0.0, 0.0, 600.0, 300.0],
        id,
        options,
    )
}

#[test]
fn a_scene_view_has_no_bar_nor_panel_and_holds_its_hosts_annotations() {
    use super::{Anchor, Annotation, Height, SceneOptions};
    let note = |at: Anchor, text: &str, class: &str, mark: bool| Annotation {
        at,
        text: text.into(),
        class: class.into(),
        mark,
    };
    let html = scene_view(
        "scene-1",
        &SceneOptions {
            height: Height::Drawing {
                least: 160,
                most: 420,
            },
            annotations: vec![
                note(Anchor::Net("x".into()), "in", "role", true),
                note(
                    Anchor::Pin {
                        part: "M1".into(),
                        pin: "d".into(),
                    },
                    "drain",
                    "",
                    false,
                ),
                note(Anchor::Point([1.5, 2.0]), "<here>", "", false),
                note(Anchor::Part("M2".into()), "source", "role", true),
            ],
            outside: vec![("net:a".into(), vec!["net:in".into(), "net:x".into()])],
            probe_group: "pair@sky130A".into(),
            ..SceneOptions::default()
        },
    );
    // A host of no fixed height, in its probe group, its drawing's
    // proportion within its heights on its frame.
    assert!(html.starts_with(
        r#"<div id="scene-1" class="ledare-view schematic-view" tabindex="-1" style="display:block" data-probe-group="pair@sky130A"><template shadowrootmode="open">"#
    ));
    assert!(html.contains(
        r#"<div class="frame" style="aspect-ratio:600 / 300;min-height:160px;max-height:420px">"#
    ));
    // No bar and no panel; the zoom's buttons over the drawing's corner.
    let markup = html.split("<script").next().unwrap();
    assert!(!markup.contains("class=\"bar\"") && !markup.contains("template class=\"panes\""));
    assert!(markup.contains(r#"<div class="body alone">"#));
    assert!(
        markup.contains(r#"<div class="float"><div class="seg zoom"><button class="zoom-out""#)
    );
    assert!(markup.contains(
        r#"<svg class="notes" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 300" aria-hidden="true"></svg>"#
    ));
    assert!(
        html.contains(r#""outside":{"net:a":["net:in","net:x"]}"#),
        "{html}"
    );
    assert!(
        html.contains(concat!(
            r#""notes":[{"net":"x","text":"in","class":"role","mark":true},"#,
            r#"{"part":"M1","pin":"d","text":"drain","class":"","mark":false},"#,
            r#"{"point":[1.5,2],"text":"\u003chere>","class":"","mark":false},"#,
            r#"{"part":"M2","text":"source","class":"role","mark":true}]"#
        )),
        "{html}"
    );
    assert_eq!(html.matches("<script>").count(), 1);
    // A height of its own, no buttons, and no script, which its host holds.
    let bare = scene_view(
        "scene-2",
        &SceneOptions {
            height: Height::Pixels(300),
            zoom_buttons: false,
            script: false,
            ..SceneOptions::default()
        },
    );
    assert!(bare.contains(r#"style="display:block;height:300px""#));
    assert!(bare.contains(r#"<div class="frame" style="height:100%">"#));
    assert!(!bare.contains("aspect-ratio") && !bare.contains("seg zoom"));
    assert_eq!(bare.matches("<script").count(), 1, "its JSON alone");
    assert!(!bare.contains("data-probe-group"));
}

#[test]
fn a_host_holds_the_script_once_after_its_views() {
    let options = super::SceneOptions {
        script: false,
        ..super::SceneOptions::default()
    };
    let views = super::shared(&[
        scene_view("scene-a", &options),
        scene_view("scene-b", &options),
    ]);
    assert!(
        views.starts_with(r#"<div class="schematic-views" hidden><template><div id="scene-a""#)
    );
    assert_eq!(views.matches("<script>").count(), 1);
    let template_end = views.rfind("</template>").unwrap();
    assert!(views.rfind("<script>").unwrap() > template_end);
    // Each view's Shadow Root held inert, which `place` attaches to a copy.
    assert_eq!(
        views
            .matches(r#"<template data-shadowrootmode="open">"#)
            .count(),
        2
    );
    assert!(!views.contains(r#"<template shadowrootmode"#));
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

#[test]
fn hierarchical_fragment_embeds_levels_with_unique_marks_and_parent_net_rows() {
    let mut root_model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    root_model.parts.push(model::Part {
        name: "X1".into(),
        kind: "instance".into(),
        class: String::new(),
        size: String::new(),
        formula: String::new(),
        module: "leaf".into(),
        child_field: "leaf".into(),
        child: Some(model::ChildLink::Drawn {
            module_index: 1,
            title: "leaf_v2".into(),
        }),
        doc: String::new(),
        pins: vec![("a".into(), "x".into()), ("vss".into(), "vss".into())],
        line: 11,
        frame: [0.0; 4],
        marked: [0.0; 4],
    });
    root_model.parts.push(model::Part {
        name: "XS".into(),
        kind: "instance".into(),
        class: String::new(),
        size: String::new(),
        formula: String::new(),
        module: "scr".into(),
        child_field: "scr".into(),
        child: Some(model::ChildLink::Undrawn {
            title: "scr".into(),
            reason: "Cannot open: its schematic is a script (scr.schi.star).".into(),
        }),
        doc: String::new(),
        pins: vec![],
        line: 12,
        frame: [0.0; 4],
        marked: [0.0; 4],
    });
    let child_model = model::model(&scene(), &declarations(), TEXT, "leaf.schi").unwrap();
    let heading = Heading {
        title: "top".into(),
        pdk: "sky130A".into(),
    };
    let root_level = super::Level {
        model: &root_model,
        title: "top",
        probe_group: "//pkg:top@sky130A".into(),
        svg: r#"<svg class="schematic" viewBox="0 0 600 300"></svg>"#,
        view_box: [0.0, 0.0, 600.0, 300.0],
    };
    let child_level = super::Level {
        model: &child_model,
        title: "leaf_v2",
        probe_group: "//pkg:leaf_v2@sky130A".into(),
        svg: r#"<svg class="schematic" viewBox="0 0 400 200"></svg>"#,
        view_box: [0.0, 0.0, 400.0, 200.0],
    };
    let html = super::fragment_with_levels(&root_level, &[child_level], &heading, "hv-1", 480);
    assert!(html.contains(r#"<nav class="crumbs" aria-label="Hierarchy" hidden>"#));
    assert!(html.contains(r#"button class="open-btn" type="button" data-open="X1""#));
    assert!(!html.contains(r#"data-open="XS""#));
    assert!(html.contains("Cannot open: its schematic is a script (scr.schi.star)."));
    // Root and child marks use distinct clipPath/mask IDs within the Shadow Root.
    assert!(html.contains(r#"id="hv-1-inside""#));
    assert!(html.contains(r#"id="hv-1-outside""#));
    assert!(html.contains(r#"id="hv-1-m1-inside""#));
    assert!(html.contains(r#"id="hv-1-m1-outside""#));
    assert_eq!(html.matches("url(").count(), html.matches("url(#").count());
    // Child port nets (`a`, `vss`) carry parent-net binding rows; internal nets
    // (`x`, `y`) and root nets do not.
    assert!(html.contains(r#"class="row parent-net" data-port="a""#));
    assert!(html.contains(r#"class="row parent-net" data-port="vss""#));
    assert!(!html.contains(r#"class="row parent-net" data-port="x""#));
    assert!(!html.contains(r#"class="row parent-net" data-port="y""#));
}
