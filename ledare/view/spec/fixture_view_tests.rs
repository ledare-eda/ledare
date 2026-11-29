// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A fixture's view: the schematic view's of its scene alone.

use crate::html;
use crate::testing::*;

#[test]
fn a_fixtures_view_is_the_schematic_views_of_its_scene_alone() {
    let view = made();
    let follower = &view.fixtures[0];
    // The schematic view's, under the id that the page gives it, with no
    // bar, no panel and no script, which the page holds once.
    assert!(follower.picture.starts_with(&format!(
        "<div id=\"{}\" class=\"ledare-view schematic-view\"",
        crate::fixture_view::ID
    )));
    // Its Shadow Root's template alone, in the block's views' probe group.
    assert!(!follower.picture.contains("class=\"bar\""));
    assert!(!follower.picture.contains("class=\"panes\""));
    assert_eq!(follower.picture.matches("<template").count(), 1);
    assert!(
        follower
            .picture
            .contains("data-probe-group=\"//amp:amp@test\"")
    );
    assert!(!follower.picture.contains("<script>"));
    assert!(follower.picture.contains("data-net=\"out\""));
    assert!(
        follower
            .picture
            .contains("<div class=\"float\"><div class=\"seg zoom\">")
    );
    // Where it shows each net and element, at which a role's tag stands.
    for key in ["net:out", "net:inp", "part:VIN", "part:CL"] {
        assert!(follower.picture.contains(&format!("\"{key}\":[")), "{key}");
    }
    let ports: Vec<(&str, &str)> = follower
        .dut_nets
        .iter()
        .map(|p| (p.port.as_str(), p.net.as_str()))
        .collect();
    assert!(ports.contains(&("out", "out")), "{ports:?}");
    // The page's other views know a net of a port by the port's name.
    assert!(follower.picture.contains("\"outside\":{\"net:"));
    assert!(follower.picture.contains("\"net:out\"]"));
    let page = html::render(&view, &html::Options::default(), true, "overview");
    assert_eq!(
        page.matches("<div class=\"schematic-views\" hidden>")
            .count(),
        1
    );
    assert!(!page.contains(crate::fixture_view::ID));
    // The schematic view's script once, before the page's own.
    let views = page.find("class=\"schematic-views\"").expect("the views");
    let own = page.rfind("<script>").expect("the page's script");
    assert!(views < own);
    assert_eq!(page.matches(schematic_view::html::SCRIPT.trim()).count(), 1);
}

#[test]
fn where_the_page_holds_the_blocks_levels_a_fixtures_block_under_test_opens_them() {
    let view = made();
    let follower = &view.fixtures[0];
    // Without them, nothing opens and nothing names the fixture.
    assert!(!follower.picture.contains("\"instances\""));
    assert!(!follower.picture.contains(r#"class="crumbs""#));
    let scene = scene_of_follower();
    let opening = crate::fixture_view::view(
        &scene,
        "follower",
        "DUT",
        &follower.dut_nets,
        "//amp:amp@test",
        Some(("amp", &[[0.0, 0.0, 400.0, 300.0], [0.0, 0.0, 100.0, 200.0]])),
    )
    .unwrap();
    // Its block under test opens the block's level, the first; the
    // breadcrumb names the fixture.
    assert!(
        opening.contains(r#""instances":{"DUT":{"module":1,"title":"amp""#),
        "{opening}"
    );
    assert!(opening.contains(r#""title":"follower""#));
    assert!(opening.contains(r#"<nav class="crumbs" aria-label="Hierarchy" hidden></nav>"#));
    // The block's view is that level itself, drawn by the script from it.
    // Its box the host's whole width, of the tallest level's proportion.
    assert!(
        opening.contains("width:100%;aspect-ratio:100 / 200;"),
        "{opening}"
    );
    let block = crate::fixture_view::block_view(
        &scene,
        "//amp:amp@test",
        Some(("amp", &[[0.0, 0.0, 400.0, 300.0], [0.0, 0.0, 400.0, 100.0]])),
    )
    .unwrap();
    assert!(block.contains(r#"<div class="content" data-level="1"></div>"#));
    assert!(block.contains(r#""level":1"#) && block.contains(r#""title":"amp""#));
    assert!(block.contains("width:100%;aspect-ratio:400 / 300;"));
}
