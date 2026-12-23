// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fragment and the page: a shadow host, its style, its height, Alpine.

use crate::html;
use crate::testing::*;

#[test]
fn a_fragment_names_nothing_globally() {
    let view = made();
    let options = html::Options::default();
    let one = html::render(&view, &options, true, "overview");
    let other = html::render(
        &view,
        &html::Options {
            height: Some(500),
            ..html::Options::default()
        },
        true,
        "overview",
    );
    let id = |page: &str| {
        let start = page.find("id=\"").expect("an id") + 4;
        page[start..start + page[start..].find('"').expect("its end")].to_string()
    };
    assert_ne!(id(&one), id(&other));
    assert!(id(&one).starts_with("bench-view-amp-test-"));
    // The root's id, and its fixtures' views' under it.
    let root_id = id(&one);
    for at in one.match_indices(" id=\"").map(|(at, _)| at + 5) {
        let given = &one[at..at + one[at..].find('"').expect("its end")];
        assert!(
            given == root_id || given.starts_with(&format!("{root_id}-fixture-")),
            "{given}"
        );
    }
    assert_eq!(one.matches(&format!(" id=\"{root_id}-fixture-")).count(), 2);
    // A shadow host, as the layout's and the schematic's views are: its
    // style, the shared chrome's then its own, and its markup in its open
    // shadow root, the same style in every view, naming no id; its data,
    // its fixtures' views and its script in its light DOM.
    let host = |page: &str, style: &str| {
        format!(
            "<div id=\"{}\" class=\"ledare-view bench-view\" style=\"{style}\"",
            id(page)
        )
    };
    let shadow = "<template shadowrootmode=\"open\"><style>";
    let style_of = |page: &str| {
        let start = page.find(shadow).expect("a shadow root's style") + shadow.len();
        page[start..start + page[start..].find("</style>").expect("its end")].to_string()
    };
    let style = style_of(&one);
    assert_eq!(style, style_of(&other));
    assert!(style.starts_with(view_common::html::CHROME_CSS));
    assert!(!style.contains("#ROOT") && !style.contains(&format!("#{root_id}")));
    assert_eq!(one.matches(shadow).count(), 1);
    let order = [
        shadow,
        "<div class=\"shell\"><div class=\"static\">",
        "</div></template><div class=\"schematic-views\"",
        "<script type=\"application/json\">",
        "<script>(function(__ledareHost,__ledareHostId){",
    ]
    .map(|part| one.find(part).unwrap_or_else(|| panic!("no {part}")));
    assert!(order.is_sorted(), "{order:?}");
    assert!(one.ends_with(&format!(
        "\n}})(this&&this.nodeType===1?this:null,\"{root_id}\");</script></div>"
    )));
    assert!(!one.contains("<html") && !one.contains("<body"));
    // Its natural height, where none is given; else that height, the
    // host's.
    assert!(one.starts_with(&host(&one, "display:block")));
    assert!(other.starts_with(&host(&other, "display:block;height:500px")));
    let page = html::render(&view, &options, false, "overview");
    assert!(page.starts_with("<!DOCTYPE html>"));
    assert!(page.contains("data-page=\"1\""));
}

#[test]
fn a_layouts_view_waits_hidden_in_the_page() {
    let view = made();
    let layout = format!(
        "<div id=\"lv\" class=\"layout-view\">{}</div>",
        "x".repeat(4000)
    );
    let page = |layout: Option<String>| {
        html::render(
            &view,
            &html::Options {
                layout,
                ..html::Options::default()
            },
            true,
            "overview",
        )
    };
    let without = page(None);
    let with = page(Some(layout.clone()));
    assert!(!without.contains("<div class=\"layout-embed\""));
    // The page's own `code` rule reaches no view that it holds.
    assert!(
        without.contains("code:not(.chip):not(.layout-embed code):not(.layout-slot code):not(")
    );
    assert!(with.contains(&format!(
        "<div class=\"layout-embed\" hidden>{layout}</div>"
    )));
    // Before the page's data and script, after the fixtures' views.
    let at = with
        .find("<div class=\"layout-embed\"")
        .expect("the layout");
    assert!(at > with.find("schematic-views").expect("the fixtures' views"));
    assert!(
        at < with
            .rfind("<script type=\"application/json\">{")
            .expect("the data")
    );
    assert_eq!(
        with.len(),
        without.len() + layout.len() + "<div class=\"layout-embed\" hidden></div>".len()
    );
}

#[test]
fn the_view_is_one_view_whose_data_holds_what_its_sections_showed() {
    let view = made();
    let page = html::render(&view, &html::Options::default(), true, "results");
    // No sections, no lists and no bar: the results pane alone.
    assert!(!page.contains("data-key="), "a section");
    assert!(!page.contains("class=\"bar\""));
    assert!(!page.contains("data-panel"));
    assert!(page.contains("class=\"results\""));
    // Each measurement's account, which "How it is measured" shows.
    assert!(
        page.contains("<template class=\"cards\"><div class=\"mcard card\" data-card=\"gain\">")
    );
    // Where each line's limit comes from, which its detail shows.
    assert!(page.contains("<template class=\"limits\"><dl class=\"kv\" data-limit=\""));
    // The files and the nominal supply, under the header, the server's
    // and the component's.
    let files = crate::live::files_line(&view);
    assert!(files.ends_with("nominal supply 1.8 V"), "{files}");
    assert!(page.contains(&format!("<p class=\"files\">{files}</p>")));
    assert!(page.contains(&format!("\"fl\":\"{files}\"")));
    assert!(page.contains("\"hk\":["));
    // A test's facts, a fixture's description and elements, the limits of
    // a view without results, and what sign-off assumes.
    for found in [
        "\"cw\":",
        "\"cs\":",
        "\"ms\":[[",
        "\"el\":[[",
        "\"lim\":\"≥ 30 dB\"",
        "\"as\":[",
        "\"un\":[",
    ] {
        assert!(page.contains(found), "no {found}");
    }
}

#[test]
fn a_page_at_its_natural_height_leaves_vertical_scrolling_to_its_host() {
    let view = crate::proto::BenchView::default();
    let natural = crate::html::fragment(&view, "v", None, "overview", true, false, None);
    // The host's attribute, which the rule reads.
    assert!(natural.contains(" data-natural=\"1\""));
    assert!(natural.contains(":host([data-natural=\"1\"]) .results { overflow: visible; }"));
    // Both vertical scrollers around a figure reserve their gutter so a
    // scrollbar's appearance cannot narrow a growing figure: `.results` for
    // fixed-height views, and the standalone page's document root (`html`).
    let results = rules(html::STYLE)
        .into_iter()
        .find(|(selector, _)| selector == ".results")
        .expect(".results rule")
        .1;
    assert!(
        results.contains("scrollbar-gutter: stable;"),
        ".results must reserve its scrollbar gutter: {results}"
    );
    let page = crate::html::render(&view, &crate::html::Options::default(), false, "overview");
    assert!(page.contains("html{scrollbar-gutter:stable}"));
    let fixed = crate::html::fragment(&view, "v", Some(600), "overview", true, false, None);
    assert!(!fixed.contains(" data-natural="));
}

#[test]
fn the_fallback_writes_degrees_celsius_once_and_keeps_kelvin_in_the_margin() {
    use crate::proto::{BenchView, Cell, Line, Results};
    let view = BenchView {
        schematic: Some(Results {
            lines: vec![Line {
                label: "temperature".into(),
                limit: "≤ 80 °C".into(),
                unit: "degC".into(),
                difference_unit: "K".into(),
                worst: 0,
                cells: vec![Cell {
                    measured: true,
                    text: "60".into(),
                    margin_text: "+20 K".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        })
        .into(),
        ..Default::default()
    };
    let page = crate::live::fallback(&view).into_string();
    assert!(page.contains("<td>≤ 80</td>"), "{page}");
    assert!(
        page.contains("<td class=\"n\">+20 K</td><td class=\"unit\">°C</td>"),
        "{page}"
    );
}

#[test]
fn a_page_holds_alpine_once_after_its_fragment_and_a_fragment_none() {
    let view = crate::proto::BenchView {
        block: "amp".into(),
        pdk: "test".into(),
        ..Default::default()
    };
    let options = crate::html::Options::default();
    let marker = "Alpine has already been initialized";
    let page = crate::html::render(&view, &options, false, "overview");
    assert_eq!(page.matches(marker).count(), 1);
    assert!(page.find("class=\"ledare-view bench-view\"").unwrap() < page.find(marker).unwrap());
    let fragment = crate::html::render(&view, &options, true, "overview");
    assert_eq!(fragment.matches(marker).count(), 0);
}

#[test]
fn a_tests_plus_shows_always_in_one_look_and_a_line_opens_in_its_row() {
    let view = made();
    let page = html::render(&view, &html::Options::default(), true, "results");
    // The view's own rules (bench_view.css) as its shadow root holds them,
    // their whitespace dropped.
    let file: String = html::style().split_whitespace().collect();
    let style = file.as_str();
    // The "+": no rule hides it, none changes it on hover or by state.
    let more: Vec<&str> = style.split('}').filter(|r| r.contains(".more")).collect();
    assert!(!more.is_empty());
    for rule in &more {
        assert!(!rule.contains("opacity"), "{rule}");
        assert!(!rule.contains(":hover"), "{rule}");
    }
    // Headings that look as headings, as the sign-off view's table has them:
    // a test's a bold band on the panel surface in the text's colour; the
    // column headings smaller, semibold and muted, on the same surface.
    let rule = |selector: &str| {
        let at = style.find(&format!("}}{selector}{{")).expect(selector) + 1;
        &style[at..at + style[at..].find('}').expect("its end")]
    };
    let group = rule(".lines>tbody>tr.group>td");
    let head = rule(".lines>thead>tr>th");
    assert!(
        group.contains("font-size:12px") && group.contains("font-weight:600"),
        "{group}"
    );
    assert!(group.contains("color:var(--bv-fg)"), "{group}");
    assert!(group.contains("background:var(--bv-card)"), "{group}");
    assert!(
        head.contains("font-size:11px")
            && head.contains("font-weight:600")
            && head.contains("color:var(--bv-ink-2)")
            && head.contains("background:var(--bv-card)"),
        "{head}"
    );
    // One button the heading's width, its name its label.
    assert!(page.contains("<button class=\"more\" type=\"button\""));
    assert!(!page.contains("aria-label=\"Show the test"));
    // A line's row, its detail's row beneath it, and the detail apart
    // until a line opens.
    for found in [
        "class=\"chev\"",
        "class=\"drow\"",
        "class=\"dwrap\"",
        "class=\"dhold\" hidden",
    ] {
        assert!(page.contains(found), "no {found}");
    }
    // The animating wrappers clip and never scroll (shared via view_common's
    // chrome.css); the table's own rules reach no table of a detail.
    let shadow: String = html::shadow_style().split_whitespace().collect();
    assert!(shadow.contains(".fwrap,.dwrap{overflow:clip;"));
    let spaced = html::STYLE.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(!spaced.contains(".lines td {") && !spaced.contains(".lines th {"));
    assert!(spaced.contains(".lines > tbody > tr > td {"));
}

#[test]
fn the_top_rows_pill_and_switches_are_the_other_views_own() {
    let view = made();
    let page = html::render(&view, &html::Options::default(), true, "results");
    let style =
        &page[page.find("<style>").expect("a style")..page.find("</style>").expect("its end")];
    // Each rule of the layout's and the schematic's views' toolbar, of the
    // view's rows: the pill, the switches and the chosen one's look, of the
    // top row and of the tab row.
    let chrome = view_common::html::CHROME_CSS;
    let declarations = |selector: &str| {
        let at = chrome.find(&format!("{selector} {{")).expect(selector);
        let body = &chrome[at + selector.len() + 2..];
        body[..body.find('}').expect("its end")]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    for (theirs, ours) in [
        (".bar > .meta > .badge", ".rtop > .meta > .badge"),
        (
            ".bar > .seg > button.active",
            ".rtop > .seg > button.active",
        ),
        (".bar > .seg", ".rtop > .seg"),
    ] {
        let rule = format!("{ours} {{ {} }}", declarations(theirs));
        assert!(style.contains(&rule), "no {rule}");
    }
    assert!(declarations(".bar > .seg > button.active").contains("var(--primary, #2563eb)"));
    // The pill as the others write it, and no heading of the block's own.
    assert!(page.contains("<span class=\"badge\">amp · test</span>"));
    assert!(!page.contains("class=\"rhead\""));
}

/// The rules of `css`, each `(selector, declarations)`, its comments and
/// whitespace dropped.
fn rules(css: &str) -> Vec<(String, String)> {
    let mut kept = String::new();
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        kept.push_str(&rest[..start]);
        rest = rest[start..]
            .find("*/")
            .map_or("", |end| &rest[start + end + 2..]);
    }
    kept.push_str(rest);
    kept.split('}')
        .filter_map(|rule| rule.split_once('{'))
        .map(|(selector, body)| {
            let one = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
            (one(selector), one(body))
        })
        .collect()
}

#[test]
fn the_frame_panels_secondary_tabs_and_chips_are_the_other_views_rules() {
    // The view's markup puts the table in the other views' frame, a
    // measurement's account on their panel surface, what the results rest on
    // in their information panel, a detail's tabs in their secondary tabs' strip,
    // identifiers in their chips, and the legend in their legend row.
    let page = html::render(&made(), &html::Options::default(), true, "results");
    for class in [
        "class=\"frame tframe\"",
        "class=\"mcard card\"",
        "class=\"rnotes inspector\"",
        "class=\"head\"",
        "class=\"title\"",
        "class=\"count\"",
        "class=\"tabs pills\"",
        "class=\"chip\"",
        "class=\"legend rlegend\"",
    ] {
        assert!(page.contains(class), "no {class}");
    }
    // An open detail has no box of its own within the table's frame.
    assert!(page.contains("class=\"dbox\""));
    // Each of those looks is a rule of the shared chrome, which the shadow
    // root holds whole before the view's own rules.
    let chrome = rules(view_common::html::CHROME_CSS);
    let has = |selector: &str| {
        chrome
            .iter()
            .any(|(s, _)| s.split(", ").any(|one| one == selector))
    };
    for selector in [
        ".frame",
        ".card",
        ".inspector",
        ".head > .count",
        ".tabs > button",
        ".tabs > button.active",
        ".tabs.pills > button",
        ".tabs.pills",
        ".chip",
        "div.legend",
        "div.legend > span",
    ] {
        assert!(has(selector), "the chrome has no rule of {selector}");
    }
    assert!(html::shadow_style().starts_with(view_common::html::CHROME_CSS));
    assert!(html::shadow_style().contains(view_strip::STRIP_CSS));
    let style = rules(html::STYLE);
    assert!(
        !style.iter().any(|(selector, _)| selector == ".strip"
            || selector.starts_with(".strip ")
            || selector.starts_with(".strip.")),
        "strip rules belong in view_strip::STRIP_CSS"
    );
    assert!(style.iter().any(|(selector, body)| {
        selector.ends_with("td[data-whole]:hover::after") && body.contains("pointer-events: none;")
    }));
    // The table is flush with the shared frame. The frame clips the blue
    // rule to its corners, and scrolls only a table that can't be fitted.
    assert!(
        style
            .iter()
            .any(|(selector, body)| selector == ".tframe" && body == "overflow: clip;")
    );
    assert!(
        style
            .iter()
            .any(|(selector, body)| selector == ".tframe.wide" && body == "overflow-x: auto;")
    );
    // The view's own rules give none of those looks a value of their own:
    // no rule of a shared class's look, and none of the frame's, the
    // panels', the strip's or the legend's border, radius, surface or type.
    for (selector, body) in style {
        for shared in [
            ".chip",
            ".card",
            ".tabs > button",
            ".frame",
            ".legend",
            ".inspector",
        ] {
            let mentions = selector.replace(":not(.chip)", "");
            assert!(!mentions.contains(shared), "{selector} restyles {shared}");
        }
        let own = [
            ".tframe",
            ".dbox",
            ".mcard",
            ".dtabs > .tabs",
            ".rnotes",
            ".rlegend",
        ];
        if own
            .iter()
            .any(|o| selector.split(", ").any(|one| one == *o))
        {
            for property in [
                "border:",
                "border-radius",
                "background",
                "font",
                "color:",
                "opacity",
            ] {
                assert!(
                    !body.contains(property),
                    "{selector} sets its own {property}"
                );
            }
        }
    }
}

#[test]
fn unsimulated_reasons_appear_in_json_and_fallback_only_when_present() {
    // Without `unsimulated`: no `"us"` key in JSON and no unsimulated note in fallback.
    let plain = made_with(
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
    );
    let plain_page = html::render(&plain, &html::Options::default(), true, "results");
    assert!(!plain_page.contains("\"us\":"));
    let plain_fallback = crate::live::fallback(&plain).into_string();
    assert!(
        !plain_fallback.contains(">unsimulated<"),
        "{plain_fallback}"
    );
    assert!(
        !plain_fallback.contains("aren't simulated"),
        "{plain_fallback}"
    );

    // With `unsimulated`: JSON carries `"us"` with kind words and reason; fallback
    // marks the matching unchecked test's line `unsimulated` and notes the reason
    // above `p.files`, while leaving non-matching unchecked lines blank.
    let left_out = made_of_unsimulated(
        SPEC,
        Some(check(Netlist::SCHEMATIC, "amp_0", [34.0, 31.0, 33.0])),
        None,
        vec![
            ("gradients".to_string(), "kept as example".to_string()),
            ("monte_carlo".to_string(), "kept as example".to_string()),
        ],
    )
    .expect("view with unsimulated");
    let page = html::render(&left_out, &html::Options::default(), true, "results");
    assert!(
        page.contains(
            "\"us\":{\"gradients\":[\"under the gradients across the die\",\"kept as example\"],\
             \"monte_carlo\":[\"of Monte Carlo samples\",\"kept as example\"]}"
        ),
        "{page}"
    );
    let fb = crate::live::fallback(&left_out).into_string();
    let mc_why = "Its tests of Monte Carlo samples aren't simulated, as its BUILD.bazel lists: kept as example";
    // `mismatch`'s heading links the test to its own reason, and `mismatch/spread`
    // marks its Worst cell `unsimulated` with that reason as `title`.
    assert!(
        fb.contains(&format!(
            "<span class=\"tname\">mismatch</span> <span class=\"dim\">— {mc_why}</span>"
        )),
        "{fb}"
    );
    assert!(
        fb.contains(&format!(
            "<td class=\"line\">spread</td><td>≤ 0.1</td><td class=\"n judged\" title=\"{mc_why}\">unsimulated</td><td class=\"n\"></td><td class=\"unit\">V/V</td>"
        )),
        "{fb}"
    );
    // `nominal/level` does not match `unsimulated`, so its heading and Worst cell stay plain.
    assert!(
        fb.contains("<span class=\"tname\">nominal</span></td>"),
        "{fb}"
    );
    assert!(
        fb.contains(
            "<td class=\"line\">level</td><td>890 to 910</td><td class=\"n judged\"></td><td \
             class=\"n\"></td><td class=\"unit\">mV</td>"
        ),
        "{fb}"
    );
    let note = "<p class=\"dim\">Its tests of Monte Carlo samples and under the gradients across \
                the die aren't simulated, as its BUILD.bazel lists: kept as example</p>";
    let note_at = fb.find(note).unwrap_or_else(|| panic!("no {note} in {fb}"));
    let files_at = fb.find("<p class=\"files\">").expect("p.files");
    assert!(
        note_at < files_at,
        "unsimulated note should precede p.files"
    );

    // Bench-only fallback marks skipped tests on their heading rows too.
    let bench_left_out = made_of_unsimulated(
        SPEC,
        None,
        None,
        vec![("monte_carlo".to_string(), "kept as example".to_string())],
    )
    .expect("bench view with unsimulated");
    let bench_fb = crate::live::fallback(&bench_left_out).into_string();
    assert!(
        bench_fb.contains(&format!(
            "<span class=\"tname\">mismatch</span> <span class=\"dim\">— {mc_why}</span>"
        )),
        "{bench_fb}"
    );
    assert!(
        bench_fb.contains("<span class=\"tname\">nominal</span></td>"),
        "{bench_fb}"
    );

    // A real error on an unchecked line takes precedence over `unsimulated`.
    let mut errored_view = left_out.clone();
    let results = errored_view
        .schematic
        .as_option_mut()
        .expect("schematic results");
    results.errors.push(crate::proto::Problem {
        test: "test_mismatch".into(),
        condition: "tt, 27 °C".into(),
        message: "the solver didn't converge".into(),
        ..Default::default()
    });
    let errored_fb = crate::live::fallback(&errored_view).into_string();
    // The error is added to the built results, after the line took its
    // spec's limit, which a check that records the error gives it none of.
    // Its unit is in its own column, as a measured line's.
    assert!(
        errored_fb.contains(
            "<td class=\"line\">spread</td><td>≤ 0.1</td><td class=\"n judged\"></td><td \
             class=\"n\"></td><td class=\"unit\">V/V</td>"
        ),
        "{errored_fb}"
    );
    assert!(
        errored_fb.contains("<span class=\"tname\">mismatch</span></td>"),
        "{errored_fb}"
    );
}

#[test]
fn shadow_tooltip_style_wraps_within_viewport_width() {
    let tip = rules(&html::shadow_style())
        .into_iter()
        .find(|(selector, _)| selector == ".tip")
        .expect(".tip rule")
        .1;
    assert!(tip.contains("white-space: normal;"), "{tip}");
    assert!(tip.contains("overflow-wrap: anywhere;"), "{tip}");
    assert!(tip.contains("max-width: min("), "{tip}");
    assert!(!tip.contains("white-space: nowrap"), "{tip}");
}

#[test]
fn hovered_point_marks_have_explicit_style_after_base_point_rule() {
    let all = rules(&html::shadow_style());
    let base_idx = all
        .iter()
        .position(|(sel, _)| sel == ".lv-figure .plot .sp.main")
        .expect(".sp.main rule");
    let hot_idx = all
        .iter()
        .position(|(sel, _)| sel == ".lv-figure .plot .sp.main.hot")
        .expect(".sp.main.hot rule");
    assert!(
        hot_idx > base_idx,
        ".sp.main.hot must follow .sp.main in cascade order"
    );
    let hot = &all[hot_idx].1;
    assert!(hot.contains("stroke: var(--lv-c, var(--lv-hue));"), "{hot}");
    assert!(hot.contains("stroke-width: 2.2;"), "{hot}");
}

#[test]
fn sources_for_role_renders_group_correspondence_and_surfaces_member_errors() {
    let mut view = made();
    let gain = view
        .measurements
        .iter_mut()
        .find(|m| m.name == "gain")
        .expect("gain");
    let source = gain
        .roles
        .iter_mut()
        .find(|r| r.field == "source")
        .expect("source role");
    source.names = vec!["VIN0".to_string(), "VIN1".to_string()];
    source.port_group = buffa::MessageField::some(crate::proto::PortGroupBinding {
        group: "inputs".to_string(),
        terminal: "p".to_string(),
        members: vec![
            crate::proto::PortGroupMember {
                port: "inp0".to_string(),
                dut_port: "DUT.inp0".to_string(),
                source: "VIN0".to_string(),
                source_terminal: "VIN0.p".to_string(),
                net: "drive0".to_string(),
                error: String::new(),
                ..Default::default()
            },
            crate::proto::PortGroupMember {
                port: "inp1".to_string(),
                dut_port: "DUT.inp1".to_string(),
                source: "VIN1".to_string(),
                source_terminal: "VIN1.p".to_string(),
                net: "drive1".to_string(),
                error: String::new(),
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    let clean = html::render(&view, &html::Options::default(), true, "results");
    assert!(clean.contains(r#"<tr data-role="source">"#), "{clean}");
    assert!(clean.contains(r#"<details class="pg-bind">"#), "{clean}");
    assert!(
        clean.contains(
            r#"<span class="k">port group </span><code class="chip">inputs</code><span class="note"> (2)</span>"#
        ),
        "{clean}"
    );
    assert!(
        clean.contains(
            r#"<li><code>inp0</code> → <code>DUT.inp0</code> → <code>VIN0.p</code><span class="note"> on <code>drive0</code></span></li>"#
        ),
        "{clean}"
    );
    assert!(
        clean.contains(
            r#"<li><code>inp1</code> → <code>DUT.inp1</code> → <code>VIN1.p</code><span class="note"> on <code>drive1</code></span></li>"#
        ),
        "{clean}"
    );
    // Clean binding shows no error badge inside `.pg-bind`.
    let pg_slice = &clean[clean.find(r#"<details class="pg-bind">"#).unwrap()..];
    let pg_slice = &pg_slice[..pg_slice.find("</details>").unwrap()];
    assert!(!pg_slice.contains(r#"class="bad""#), "{pg_slice}");

    // When the underlying view supplies a member error, both summary and row show it.
    let pg = view
        .measurements
        .iter_mut()
        .find(|m| m.name == "gain")
        .unwrap()
        .roles
        .iter_mut()
        .find(|r| r.field == "source")
        .unwrap()
        .port_group
        .as_option_mut()
        .unwrap();
    pg.members[1].error = "open terminal".to_string();

    let erred = html::render(&view, &html::Options::default(), true, "results");
    let erred_pg = &erred[erred.find(r#"<details class="pg-bind">"#).unwrap()..];
    let erred_pg = &erred_pg[..erred_pg.find("</details>").unwrap()];
    assert!(
        erred_pg.contains(r#"<span class="bad">error</span>"#),
        "{erred_pg}"
    );
    assert!(
        erred_pg.contains(r#"<span class="bad">open terminal</span>"#),
        "{erred_pg}"
    );
}
