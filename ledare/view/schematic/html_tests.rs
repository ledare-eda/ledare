// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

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
    let page = page("pair schematic", &frag, true);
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
fn viewport_sizing_is_scoped_to_the_default_browser_page() {
    use buffa::Message;
    use declarations_rust_proto::ledare::procedural::Declarations;
    use scene_rust_proto::ledare::schematic::Scene;

    let scene = Scene::default().encode_to_vec();
    let declarations = Declarations::default().encode_to_vec();
    let inputs = crate::Inputs {
        scene: &scene,
        declarations: &declarations,
        text: "schematic(ports = [], parts = {})",
        file_name: "pair.schi",
        heading: Heading::default(),
        probe_group: None,
        children: &[],
        modules: &[],
    };
    let default = super::Options::default();
    let fragment = crate::render(&inputs, true, &default).unwrap();
    assert!(fragment.contains(r#"style="display:block;height:560px""#));
    assert!(!fragment.contains("#t3-theme"));

    let page = crate::render(&inputs, false, &default).unwrap();
    let (head, body) = page.split_once("</head>").unwrap();
    assert!(head.contains(":root:not(:has(#t3-theme)) > body > .ledare-view"));
    assert!(body.contains(&fragment));

    let fixed = super::Options {
        height: Some(300),
        ..default
    };
    let page = crate::render(&inputs, false, &fixed).unwrap();
    assert!(page.contains(r#"style="display:block;height:300px" data-fixed-height="1""#));
    assert!(!page.contains("#t3-theme"));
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
        r#"<div class="frame" style="width:100%;aspect-ratio:600 / 300;min-height:160px;max-height:420px">"#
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
        port_groups: vec![],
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
        port_groups: vec![],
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
    let html =
        super::fragment_with_levels(&root_level, &[child_level], &heading, "hv-1", 480, false);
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

#[test]
fn levels_are_held_once_and_views_of_a_scene_open_them() {
    use super::{SceneChild, SceneOptions};
    let mut root_model = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    root_model.intents.clear();
    let mut x1 = root_model.parts[0].clone();
    x1.name = "X1".into();
    x1.kind = "instance".into();
    x1.child = Some(model::ChildLink::Drawn {
        module_index: 1,
        title: "leaf".into(),
    });
    root_model.parts.push(x1);
    let child_model = model::scene_model(&scene());
    let levels = [
        super::Level {
            model: &root_model,
            title: "pair",
            probe_group: "//pkg:pair@sky130A".into(),
            svg: r#"<svg class="schematic" viewBox="0 0 600 300"></svg>"#,
            view_box: [0.0, 0.0, 600.0, 300.0],
        },
        super::Level {
            model: &child_model,
            title: "leaf",
            probe_group: "//pkg:leaf@sky130A".into(),
            svg: r#"<svg class="schematic" viewBox="0 0 400 200"></svg>"#,
            view_box: [0.0, 0.0, 400.0, 200.0],
        },
    ];
    let held = super::shared_levels(&levels);
    // Each level once, numbered from 1, the root's first, each with its own
    // layer for a host's annotations in its drawing's coordinates.
    assert!(held.starts_with(
        r#"<template class="level-tpl" data-module="1"><div class="content" data-module="1"><svg class="schematic" viewBox="0 0 600 300">"#
    ));
    assert!(held.contains(r#"<template class="level-tpl" data-module="2">"#));
    assert!(held.contains(
        r#"<svg class="notes" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 200" aria-hidden="true"></svg>"#
    ));
    // An instance that the model links to the child of index 1 opens the
    // level 2; each module with its anchors and its probe group.
    let json = held
        .split(r#"<script class="levels" type="application/json">"#)
        .nth(1)
        .unwrap();
    assert!(json.starts_with(r#"{"modules":[{"title":"pair","probeGroup":"//pkg:pair@sky130A""#));
    assert!(
        json.contains(r#""X1":{"module":2,"title":"leaf","pins":{"#),
        "{json}"
    );
    assert!(json.contains(r#""probeGroup":"//pkg:leaf@sky130A""#));
    assert_eq!(json.matches(r#""anchors":{"#).count(), 2);

    // A scene's view whose part opens a level: its title, the opening,
    // and a breadcrumb in its frame, hidden.
    let options = SceneOptions {
        script: false,
        title: "fixture".into(),
        children: vec![SceneChild {
            part: "M1".into(),
            level: 1,
            title: "pair".into(),
        }],
        ..SceneOptions::default()
    };
    let opening = scene_view("scene-o", &options);
    assert!(opening.contains(r#"<nav class="crumbs" aria-label="Hierarchy" hidden></nav>"#));
    assert!(opening.contains(r#""title":"fixture""#));
    assert!(opening.contains(r#""instances":{"M1":{"module":1,"title":"pair","pins":{"#));
    // One that opens nothing has neither.
    let plain = scene_view(
        "scene-p",
        &SceneOptions {
            script: false,
            ..SceneOptions::default()
        },
    );
    assert!(!plain.contains(r#"class="crumbs""#) && !plain.contains("\"instances\""));
    assert!(!plain.contains("\"title\""));

    // A view whose drawing is a level: an empty content that names it,
    // the level in its JSON, and nothing of the level's own.
    let level = super::level_fragment(1, [0.0, 0.0, 600.0, 300.0], "scene-l", &options);
    assert!(
        level.contains(r#"<div class="scroller"><div class="content" data-level="1"></div></div>"#)
    );
    assert!(level.contains(r#""level":1"#));
    assert!(!level.contains("<svg class=\"schematic\""));

    // A host that holds levels holds them after its views, before its
    // script; without levels, as it was.
    let views = vec![opening, level];
    let with = super::shared_with_levels(&views, &held);
    assert_eq!(with.matches(r#"<template class="level-tpl""#).count(), 2);
    assert!(with.find(r#"<script class="levels""#).unwrap() < with.rfind("<script>").unwrap());
    assert_eq!(super::shared(&views), super::shared_with_levels(&views, ""));
}

#[test]
fn port_groups_render_in_ports_tab_inspector_part_entry_and_json() {
    let mut m = model::model(&scene(), &declarations(), TEXT, "pair.schi").unwrap();
    m.port_items = vec![model::PortItem::Group(model::PortGroupView {
        name: "inputs".into(),
        line: 3,
        ports: vec![
            model::PortView {
                name: "a".into(),
                role: model::NetRole::Input,
                group: "inputs".into(),
                line: 4,
            },
            model::PortView {
                name: "vss".into(),
                role: model::NetRole::Ground,
                group: "inputs".into(),
                line: 5,
            },
        ],
    })];
    if let Some(net) = m.nets.iter_mut().find(|n| n.name == "a") {
        net.group = "inputs".into();
        net.line = 4;
    }
    m.parts.push(model::Part {
        name: "XP".into(),
        kind: "instance".into(),
        class: String::new(),
        size: String::new(),
        formula: String::new(),
        module: "cdac".into(),
        child_field: "dac".into(),
        child: Some(model::ChildLink::Undrawn {
            title: "cdac".into(),
            reason: "Cannot open: script.".into(),
        }),
        port_groups: vec![model::PartPortGroup {
            name: "bottom_plates".into(),
            members: vec![
                ("b0".into(), "bus".into()),
                ("b1".into(), "bus".into()),
                ("bd".into(), String::new()),
            ],
        }],
        doc: String::new(),
        pins: vec![
            ("b0".into(), "bus".into()),
            ("b1".into(), "bus".into()),
            ("bd".into(), String::new()),
        ],
        line: 15,
        frame: [0.0; 4],
        marked: [0.0; 4],
    });
    let html = fragment(
        &m,
        &Heading {
            title: "pair".into(),
            pdk: "sky130A".into(),
        },
        None,
        r#"<svg class="schematic" viewBox="0 0 600 300"></svg>"#,
        [0.0, 0.0, 600.0, 300.0],
        "pg-1",
        480,
    );
    assert!(html.contains(r#"data-tab="intents""#));
    assert!(html.contains(r#"data-tab="ports""#));
    assert!(html.contains(r#"data-port-group="inputs""#));
    assert!(html.contains(r#"data-kind="port-group" data-name="inputs""#));
    assert!(html.contains("pair.schi:3"));
    assert!(html.contains("pair.schi:4"));
    assert!(html.contains(r#""portGroups":{"inputs":["a","vss"]}"#));
    // Child instance port group preserves tied parent nets as distinct entries
    // and labels an open member as `open` without an empty data-net button.
    assert!(html.contains(r#"data-child-port-group="bottom_plates""#));
    assert!(html.contains("bottom_plates (3)"));
    assert!(html.contains(r#"<span class="pin-name">b0→</span><button class="jump" type="button" data-net="bus">bus</button>"#));
    assert!(html.contains(r#"<span class="pin-name">b1→</span><button class="jump" type="button" data-net="bus">bus</button>"#));
    assert!(
        html.contains(r#"<span class="pin-name">bd→</span><span class="pin-open">open</span>"#)
    );
}

/// A colour of the stylesheet, `value`, resolved under the theme `tokens`
/// (`--name` to a hex colour; `Canvas` and `CanvasText` its background and
/// foreground): a hex colour, a `var(--name, fallback)`, or a
/// `color-mix(in srgb, A P%, B)`; as sRGB in 0 to 255.
fn colour(value: &str, tokens: &[(&str, &str)]) -> [f64; 3] {
    let value = value.trim();
    let token = |name: &str| tokens.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);
    if let Some(inner) = value.strip_prefix("var(").and_then(|v| v.strip_suffix(')')) {
        let (name, fallback) = inner.split_once(',').unwrap_or((inner, ""));
        return match token(name.trim()) {
            Some(found) => colour(found, tokens),
            None => colour(fallback, tokens),
        };
    }
    if let Some(inner) = value
        .strip_prefix("color-mix(")
        .and_then(|v| v.strip_suffix(')'))
    {
        // Its arguments at the top level, past "in srgb".
        let mut args = Vec::new();
        let (mut depth, mut start) = (0, 0);
        for (i, c) in inner.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                ',' if depth == 0 => {
                    args.push(&inner[start..i]);
                    start = i + 1;
                }
                _ => {}
            }
        }
        args.push(&inner[start..]);
        assert_eq!(args[0].trim(), "in srgb", "{value}");
        let first = args[1].trim();
        let (a, share) = first.rsplit_once(' ').expect("a share");
        let p: f64 = share.trim_end_matches('%').parse::<f64>().unwrap() / 100.0;
        let [a, b] = [colour(a, tokens), colour(args[2], tokens)];
        return [0, 1, 2].map(|i| a[i] * p + b[i] * (1.0 - p));
    }
    match value {
        "Canvas" => return colour(token("--background").unwrap(), tokens),
        "CanvasText" => return colour(token("--foreground").unwrap(), tokens),
        _ => {}
    }
    let hex = value
        .strip_prefix('#')
        .unwrap_or_else(|| panic!("a colour: {value}"));
    let hex: String = if hex.len() == 3 {
        hex.chars().flat_map(|c| [c, c]).collect()
    } else {
        hex.to_owned()
    };
    [0, 2, 4].map(|i| f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()))
}

/// The contrast of two sRGB colours, as WCAG 2 states it.
fn contrast(a: [f64; 3], b: [f64; 3]) -> f64 {
    let lum = |c: [f64; 3]| {
        let f = |v: f64| {
            let v = v / 255.0;
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2])
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn every_value_tags_text_reads_at_least_4_5_to_1_in_every_state_and_theme() {
    // The stylesheet's rules of a value tag's chip and text, in their order:
    // each its classes besides `value`, what it styles, and its fill.
    let css = super::CSS;
    let mut rules: Vec<(Vec<&str>, &str, String)> = Vec::new();
    for rule in css.split('}') {
        let Some((selector, body)) = rule.split_once('{') else {
            continue;
        };
        let selector = selector.rsplit("*/").next().unwrap().trim();
        let Some(rest) = selector.strip_prefix("svg.notes .note.value") else {
            continue;
        };
        let Some((classes, part)) = rest.rsplit_once(' ') else {
            continue;
        };
        let fill = body
            .split(';')
            .filter_map(|d| d.split_once(':'))
            .find(|(k, _)| k.trim() == "fill")
            .map(|(_, v)| v.split_whitespace().collect::<Vec<_>>().join(" "));
        if let Some(fill) = fill {
            let classes: Vec<&str> = classes.split('.').filter(|c| !c.is_empty()).collect();
            rules.push((classes, part, fill));
        }
    }
    // A tag's fill of `part` with the classes `of`: of the rules that it
    // matches, the most specific, and of those the last.
    let fill = |of: &[&str], part: &str| -> String {
        rules
            .iter()
            .enumerate()
            .filter(|(_, (classes, p, _))| *p == part && classes.iter().all(|c| of.contains(c)))
            .max_by_key(|(i, (classes, _, _))| (classes.len(), *i))
            .map(|(_, (_, _, f))| f.clone())
            .unwrap_or_else(|| panic!("no {part} rule of {of:?}"))
    };
    // The page's own light and dark tokens, its fallbacks for the rest, and
    // a host's that sets warning and destructive colours of its own, its
    // warning foreground a warning-coloured text tone, as the owner's did.
    let host: &[(&str, &str)] = &[
        ("--warning", "#f6a64b"),
        ("--warning-foreground", "#fde8c8"),
        ("--destructive", "#f87171"),
    ];
    let themes: Vec<Vec<(&str, &str)>> = [("#ffffff", "#0a0a0a"), ("#0a0a0a", "#fafafa")]
        .into_iter()
        .flat_map(|(bg, fg)| {
            let page = vec![("--background", bg), ("--foreground", fg)];
            let hosted = page.iter().chain(host).copied().collect();
            [page, hosted]
        })
        .collect();
    // Every state a tag can be in: each of `strong`, `near`, `past` and
    // `bad`, alone and together (selection, pointing and a role mark the
    // drawing's elements, never a tag).
    let states = ["strong", "near", "past", "bad"];
    for mask in 0..16u32 {
        let of: Vec<&str> = states
            .iter()
            .enumerate()
            .filter(|(i, _)| mask & (1 << i) != 0)
            .map(|(_, s)| *s)
            .collect();
        for tokens in &themes {
            let chip = colour(&fill(&of, "rect"), tokens);
            let text = colour(&fill(&of, "text"), tokens);
            let ratio = contrast(chip, text);
            assert!(
                ratio >= 4.5,
                "{of:?} under {tokens:?}: {ratio:.2}:1 ({chip:?} under {text:?})"
            );
        }
    }
}
