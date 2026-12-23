// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The view as HTML, written with `maud`: one self-contained fragment, which
//! the page wraps, by the rules of Ledare's layout viewer
//! (decisions/layout_library.md, "A GDS file is shown by Ledare's unified
//! layout viewer, ..."): a shadow host, as the layout's and the schematic's
//! views are (`view_common::html`), whose open declarative shadow root holds
//! its style and its markup, so that no rule of the host's reaches in and
//! none of the view's out; it names nothing globally, its script finds its
//! host from where it stands and defines no global name, it sets nothing on
//! the host's `html` or `body`, and it takes the host's width, and its
//! natural height as a document does or, where one is given, a height in
//! pixels of its own, in which its panes scroll.
//!
//! It is one view, with results or without: its results pane, the
//! component's markup (live.rs), which the script fills from the page's
//! data with the table of the spec's lines, a line's detail opening in a
//! row under it, and each line's account of its limit. A measurement's account and a fixture's
//! view are written once, in the template of the accounts and in the
//! schematic view's template of the page's fixtures
//! (`schematic_view::html::shared`), and the script copies them where a
//! line's "How it is measured" shows them.

use std::fmt::Write as _;

use maud::{Markup, PreEscaped, html};

use crate::display;
use crate::proto::{self, BenchView, evaluated};

/// The script, inline in every view: its modules (js/) bundled by esbuild
/// into one IIFE.
pub const SCRIPT: &str = include_str!(env!("BENCH_VIEW_SCRIPT"));

/// What a fragment is written with: its root's id, where one is given, its
/// height in CSS pixels where one is given, else its natural height, and the
/// selector of what it opens with.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Options {
    pub id: Option<String>,
    pub height: Option<u32>,
    pub focus: Option<String>,
    /// Keep saved simulator vectors alongside a type's figure; off by default
    /// so pages stay small. Calls whose type draws no figure always keep theirs.
    pub saved_curves: bool,
    /// The layout viewer's fragment of the block's layout, which a line
    /// that reads the layout shows under its "Layout" tab.
    pub layout: Option<String>,
}

/// The id of a view where none is given: `bench-view-`, the block's and the
/// PDK's names, each character but a letter, a digit, `-` and `_` written
/// `-`, and the first eight hexadecimal digits of `digest`, a hash of what
/// the view shows and how (`view_common::html::default_id`).
pub fn default_id(view: &BenchView, digest: &str) -> String {
    view_common::html::default_id(
        "bench-view",
        &format!("{}-{}", view.block, view.pdk),
        digest,
    )
}

/// A hash of `parts`: the SHA-256 of each one's length and bytes, in
/// hexadecimal (`view_common::html::digest`).
pub fn digest(parts: &[&[u8]]) -> String {
    view_common::html::digest(parts)
}

/// Whether `id` may name a view's root: a letter, then letters, digits, `-`
/// and `_` (`view_common::html::valid_id`).
pub fn valid_id(id: &str) -> bool {
    view_common::html::valid_id(id)
}

/// A whole page, titled `title`, that holds `fragment`, in the reader's
/// light or dark scheme: the views' shared frame, which provides Alpine once
/// after the fragment (`view_common::html::page_with_alpine`), as every
/// view's fragment assumes its host does. The fragment never holds Alpine:
/// its own script runs with Alpine or without it, and the views that it
/// holds, the layout's and the schematic's, mount their panels where it is.
/// The page reserves its scrollbar's room, so that a scrollbar's coming
/// narrows no figure: a figure grows taller with its width.
pub fn page(title: &str, fragment: &str) -> String {
    let reserved = format!("<style>html{{scrollbar-gutter:stable}}</style>{fragment}");
    view_common::html::page_with_alpine(title, &reserved)
}

/// The view's own stylesheet, the same in every view, which its shadow root
/// holds after the views' shared chrome (`view_common::html::CHROME_CSS`):
/// the top row's and the tab row's rules taken from the chrome, and the
/// view's file, `bench_view.css`, its comments and line breaks dropped.
pub(crate) fn style() -> String {
    chrome_bar() + &view_common::html::compact_css(STYLE)
}

/// What the view's shadow root's `<style>` holds: the shared chrome, the
/// disclosures/table-fold, tooltip, figures' and strips' stylesheets
/// (`view_fold`, `view_common::html::TIP_CSS`, `view_figure`, `view_strip`),
/// then the view's own stylesheet (`style`).
pub fn shadow_style() -> String {
    format!(
        "{}{}{}{}{}\n{}",
        view_common::html::CHROME_CSS,
        view_fold::FOLD_CSS,
        view_common::html::TIP_CSS,
        view_figure::FIGURE_CSS,
        view_strip::STRIP_CSS,
        style()
    )
}

/// Shadow stylesheet for a rendered verification view: identical to
/// [`shadow_style`] for targets without `child_forms`, and appends the
/// Children toggle/box rules (`children.css`) only when `has_child_forms`.
pub fn shadow_style_for(has_child_forms: bool) -> String {
    if !has_child_forms {
        return shadow_style();
    }
    format!(
        "{}\n{}",
        shadow_style(),
        view_common::html::compact_css(CHILDREN_STYLE)
    )
}

/// The top row's rules, taken from the layout's and the schematic's views'
/// own stylesheet (`view_common::html::CHROME_CSS`, its toolbar, segmented
/// controls and badge), so that the three views' switches can't drift
/// apart: its `.bar` is the top row, `.rtop`. Its `:host` tokens, which
/// these rules read, are the shadow root's own, as the chrome is before
/// them. A detail's tabs are the chrome's secondary tabs (`.tabs.pills`).
pub(crate) fn chrome_bar() -> String {
    view_common::html::chrome_bar_as(".rtop")
}

/// The fragment of `view`, opening on the key `focus`.
pub fn fragment(
    view: &BenchView,
    id: &str,
    height: Option<u32>,
    focus: &str,
    page: bool,
    saved_curves: bool,
    layout: Option<&str>,
) -> String {
    let data = data_json(view, id, saved_curves);
    let script = SCRIPT.trim();
    // The fixtures' views, each under an id of its own, of which the
    // script places copies where the page shows a fixture.
    let views: Vec<String> = view
        .fixtures
        .iter()
        .enumerate()
        .filter(|(_, fixture)| !fixture.picture.is_empty())
        .map(|(i, fixture)| {
            fixture
                .picture
                .replace(crate::fixture_view::ID, &fixture_id(id, i))
        })
        .collect();
    // The block's own schematic, of which the script places a copy where a
    // line shows its operating point.
    let views: Vec<String> = views
        .into_iter()
        .chain((!view.block_picture.is_empty()).then(|| {
            view.block_picture
                .replace(crate::fixture_view::BLOCK_ID, &block_id(id))
        }))
        .collect();
    // The host's box: its height, where one is given, as the layout's and
    // the schematic's views' (`view_common::html::shadow_fragment`), which
    // the shadow root's `.shell` fills.
    let host_style = height.map_or("display:block".to_string(), |h| {
        format!("display:block;height:{h}px")
    });
    let has_child_forms = [view.schematic.as_option(), view.extracted.as_option()]
        .into_iter()
        .flatten()
        .any(|r| !r.child_forms.is_empty());
    html! {
        div id=(id) class="ledare-view bench-view" style=(host_style) data-focus=(focus) data-page=[page.then_some("1")] data-natural=[height.is_none().then_some("1")] data-probe-group=[(!view.probe_group.is_empty()).then_some(view.probe_group.as_str())] {
            template shadowrootmode="open" {
                style { (PreEscaped(shadow_style_for(has_child_forms))) }
                div.shell {
                    // What a host without Alpine shows, and the component's
                    // markup, which the script mounts where its host
                    // provides Alpine.
                    (crate::live::fallback(view))
                    (crate::live::live_for(has_child_forms))
                    // Each measurement's account, which a line's "How it is
                    // measured" shows.
                    template.cards {
                        @for measurement in &view.measurements { (measurement_card(measurement)) }
                    }
                    // Where each line's limit comes from, which its detail
                    // shows.
                    (crate::live::limits(view))
                }
            }
            // The fixtures' views and the layout's, in the host's light DOM,
            // which shows none of it: the script places their copies, or
            // the layout's view, in the shadow root, where a line shows them.
            @if !views.is_empty() {
                (PreEscaped(schematic_view::html::shared_with_levels(&views, &view.block_levels)))
            }
            @if let Some(layout) = layout {
                div.layout-embed hidden { (PreEscaped(layout)) }
            }
            script type="application/json" { (PreEscaped(data)) }
            // The script bound to its host, as the other views' are
            // (`view_common::html::shadow_fragment_hosted`), for a host that
            // runs it inside a shadow root of its own, where no script is
            // `document.currentScript`.
            script {
                (PreEscaped("(function(__ledareHost,__ledareHostId){"))
                (PreEscaped(script))
                (PreEscaped("\n})(this&&this.nodeType===1?this:null,"))
                (PreEscaped(view_common::json::to_script_json(id)))
                (PreEscaped(");"))
            }
        }
    }
    .into_string()
}

/// The id of the view of the block's own schematic of the view `id`.
fn block_id(id: &str) -> String {
    format!("{id}-block")
}

/// The id of the view of the `index`th fixture of the view `id`.
fn fixture_id(id: &str, index: usize) -> String {
    format!("{id}-fixture-{index}")
}

/// What the script reads: each fixture's view's id, where it has one, the
/// block's ports on its nets, its description and its elements' values;
/// each measurement's fixture, type and roles; the measurements that no
/// line reads and what sign-off assumes; and each test's facts and a spec
/// view's results (`results_html::json`). JSON of the page's own, which no file format of
/// Ledare's is.
fn data_json(view: &BenchView, id: &str, saved_curves: bool) -> String {
    let mut out = String::from("{\"fixtures\":{");
    for (i, fixture) in view.fixtures.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let _ = write!(out, "{}:{{", json_string(&fixture.name));
        if !fixture.picture.is_empty() {
            let _ = write!(out, "\"v\":{},", json_string(&fixture_id(id, i)));
        }
        // The DUT's element, whose instance names the nets inside the block.
        if !fixture.dut.is_empty() {
            let _ = write!(out, "\"d\":{},", json_string(&fixture.dut));
        }
        // Its ground, ngspice's node 0, which no operating point lists.
        if !fixture.ground.is_empty() {
            let _ = write!(out, "\"g\":{},", json_string(&fixture.ground));
        }
        // Its description, and each element's values, as the picture tags
        // them: `[name, kind, shown, written, varies, [connection, net]...]`.
        if !fixture.doc.is_empty() {
            let _ = write!(out, "\"doc\":{},", json_string(&fixture.doc));
        }
        out.push_str("\"el\":[");
        for (j, element) in fixture.elements.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let (shown, written, varies) = element_values(element);
            let connections: Vec<String> = element
                .connections
                .iter()
                .map(|p| format!("[{},{}]", json_string(&p.port), json_string(&p.net)))
                .collect();
            let _ = write!(
                out,
                "[{},{},{},{},{},[{}]]",
                json_string(&element.name),
                json_string(&element.kind),
                json_string(&shown),
                json_string(&written),
                u8::from(varies),
                connections.join(",")
            );
        }
        out.push_str("],");
        // The block's ports on each of the fixture's nets.
        out.push_str("\"p\":{");
        let mut nets: Vec<(&str, Vec<&str>)> = Vec::new();
        for port in &fixture.dut_nets {
            match nets.iter_mut().find(|(net, _)| *net == port.net) {
                Some((_, ports)) => ports.push(&port.port),
                None => nets.push((&port.net, vec![&port.port])),
            }
        }
        for (j, (net, ports)) in nets.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let ports: Vec<String> = ports.iter().map(|p| json_string(p)).collect();
            let _ = write!(out, "{}:[{}]", json_string(net), ports.join(","));
        }
        out.push_str("}}");
    }
    out.push_str("},\"measurements\":{");
    for (i, measurement) in view.measurements.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let fixture = measurement
            .fixture
            .as_option()
            .map(|f| f.fixture.as_str())
            .unwrap_or("");
        let _ = write!(
            out,
            "{}:{{\"fixture\":{},\"type\":{},",
            json_string(&measurement.name),
            json_string(fixture),
            json_string(&measurement.r#type)
        );
        // Its own condition, at which its calls run whatever their test's.
        if !measurement.at_words.is_empty() {
            let _ = write!(out, "\"at\":{},", json_string(&measurement.at_words));
        }
        out.push_str("\"roles\":[");
        for (j, role) in measurement.roles.iter().enumerate() {
            if j > 0 {
                out.push(',');
            }
            let names: Vec<String> = role.names.iter().map(|n| json_string(n)).collect();
            let _ = write!(
                out,
                "[{},{},[{}]",
                json_string(&role.field),
                json_string(&role.binds),
                names.join(",")
            );
            // Of a probe of a terminal or a port, the net that each name is
            // on (`Role.on`).
            if !role.on.is_empty() {
                let on: Vec<String> = role.on.iter().map(|n| json_string(n)).collect();
                let _ = write!(out, ",[{}]", on.join(","));
            }
            out.push(']');
        }
        out.push_str("]}");
    }
    out.push('}');
    // What no line of the spec reads, and what sign-off assumes.
    let unjudged: Vec<String> = view
        .measurements
        .iter()
        .filter(|m| m.readers.iter().all(|r| r.expectations.is_empty()))
        .map(|m| {
            format!(
                "[{},{},{}]",
                json_string(&m.name),
                json_string(&m.r#type),
                json_string(m.fixture.as_option().map_or("", |f| f.fixture.as_str()))
            )
        })
        .collect();
    let assumed: Vec<String> = assumptions(view).iter().map(|a| json_string(a)).collect();
    let _ = write!(
        out,
        ",\"un\":[{}],\"as\":[{}],\"fl\":{},\"bd\":{}",
        unjudged.join(","),
        assumed.join(","),
        json_string(&crate::live::files_line(view)),
        json_string(&crate::live::badge(view))
    );
    // The DC states' and activities' names, which a hash may name as
    // `--focus` does.
    let hooks: Vec<String> = view
        .dc_states
        .iter()
        .chain(&view.activities)
        .map(|h| json_string(&h.name))
        .collect();
    let _ = write!(out, ",\"hk\":[{}]", hooks.join(","));
    if !view.unsimulated.is_empty() {
        let unsimulated: Vec<(&str, &str, &str)> = view
            .unsimulated
            .iter()
            .filter_map(|entry| {
                reading::words::UNSIMULATED
                    .iter()
                    .find(|(kind, _)| *kind == entry.name)
                    .map(|(_, words)| (entry.name.as_str(), *words, entry.why.as_str()))
            })
            .collect();
        if !unsimulated.is_empty() {
            out.push_str(",\"us\":{");
            for (i, (kind, words, why)) in unsimulated.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    "{}:[{},{}]",
                    json_string(kind),
                    json_string(words),
                    json_string(why)
                );
            }
            out.push('}');
        }
    }
    if !view.block_picture.is_empty() {
        // The block's view and its parts: each its kind, size and connections' nets.
        let _ = write!(out, ",\"bv\":{},\"bp\":{{", json_string(&block_id(id)));
        for (i, part) in view.block_parts.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let connections: Vec<String> = part
                .connections
                .iter()
                .map(|p| format!("{}:{}", json_string(&p.port), json_string(&p.net)))
                .collect();
            let _ = write!(
                out,
                "{}:[{},{},{{{}}}]",
                json_string(&part.name),
                json_string(&part.kind),
                json_string(&part.size),
                connections.join(",")
            );
        }
        out.push('}');
    }
    if !view.block_child_fields.is_empty() {
        // Per-level schematic instance -> child field map, written only when a
        // check carries `child_forms` so plain targets emit identical JSON.
        out.push_str(",\"bcf\":{");
        for (i, level) in view.block_child_fields.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            let _ = write!(out, "{}:{{", json_string(&level.level.to_string()));
            for (j, inst) in level.instances.iter().enumerate() {
                if j > 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    "{}:{}",
                    json_string(&inst.instance),
                    json_string(&inst.field)
                );
            }
            out.push('}');
        }
        out.push('}');
    }
    crate::results_html::json(view, &mut out, saved_curves);
    out.push('}');
    out
}

/// `text` as a JSON string, safe inside a `<script>` element.
pub(crate) fn json_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// An element's values as the fixture's picture tags it: shown, each
/// value's text, of a value that varies with the condition its range, a
/// value not the element's main one by its name (`ac 1 V`), of one that the
/// fixture alone can't evaluate its expression; written, each value's
/// expression (`value = r().load`); and whether one varies or can't be
/// evaluated, which an operating point's value then replaces.
fn element_values(element: &proto::Element) -> (String, String, bool) {
    let mut shown = Vec::new();
    let mut written = Vec::new();
    let mut varies = false;
    for v in &element.values {
        let text = match v.evaluated.as_option().and_then(|e| e.value.as_ref()) {
            Some(evaluated::Value::Fixed(fixed)) => display::text(&fixed.text),
            Some(evaluated::Value::Range(range)) => {
                varies = true;
                format!(
                    "{} to {}",
                    range
                        .low
                        .as_option()
                        .map(|f| display::text(&f.text))
                        .unwrap_or_default(),
                    range
                        .high
                        .as_option()
                        .map(|f| display::text(&f.text))
                        .unwrap_or_default()
                )
            }
            // What the fixture alone can't evaluate, of the condition or
            // of a use's parameter: as written, which an operating point's
            // value replaces where the page has one.
            _ => {
                varies = true;
                v.written.clone()
            }
        };
        let main = element.values.len() == 1 || v.name == "value" || v.name == "dc";
        shown.push(if main {
            text
        } else {
            format!("{} {text}", v.name)
        });
        written.push(format!("{} = {}", v.name, v.written));
    }
    (shown.join(", "), written.join("; "), varies)
}

/// What sign-off assumes of the block's use, in the words that the spec
/// gives: each DC state, the typical one marked, each activity, and each
/// reason for declaring none, `no_activity: biased at DC: ...`.
pub(crate) fn assumptions(view: &BenchView) -> Vec<String> {
    let mut found = Vec::new();
    for state in &view.dc_states {
        let fixture = state.fixture.as_option().map_or("", |f| f.fixture.as_str());
        found.push(format!(
            "DC state {}{}, on {fixture}{}",
            state.name,
            if state.typical {
                ", the typical one"
            } else {
                ""
            },
            if state.doc.is_empty() {
                String::new()
            } else {
                format!(": {}", state.doc)
            }
        ));
    }
    for activity in &view.activities {
        found.push(format!(
            "Activity {}{}",
            activity.name,
            if activity.doc.is_empty() {
                String::new()
            } else {
                format!(": {}", activity.doc)
            }
        ));
    }
    for reason in &view.reasons {
        found.push(format!("{}: {}", reason.name, reason.why));
    }
    found
}

/// A link that selects `key`.
fn go(key: &str, text: &str) -> Markup {
    html! { a href={ "#" (key) } data-go=(key) { (text) } }
}

fn doc(text: &str) -> Markup {
    html! {
        @if !text.is_empty() {
            div.doc {
                @for paragraph in text.split("\n\n") { p { (paragraph) } }
            }
        }
    }
}

/// What an evaluation gives beside `written`, its expression, which it
/// leaves out where it is the expression's own text, as of `20`.
pub(crate) fn value_of(evaluated: Option<&proto::Evaluated>, written: &str) -> Markup {
    let every = evaluated
        .filter(|e| e.reads_condition && e.conditions > 1)
        .map(|e| e.conditions);
    match evaluated.and_then(|e| e.value.as_ref()) {
        Some(evaluated::Value::Fixed(fixed)) if fixed.text == written && every.is_none() => {
            html! {}
        }
        Some(evaluated::Value::Fixed(fixed)) => html! {
            span.val { "= " (display::text(&fixed.text)) }
            @if let Some(count) = every { span.note { " at each of the test's " (count) " conditions" } }
        },
        Some(evaluated::Value::Range(range)) => html! {
            span.val {
                (range.low.as_option().map(|f| display::text(&f.text)).unwrap_or_default())
                " to "
                (range.high.as_option().map(|f| display::text(&f.text)).unwrap_or_default())
            }
            span.note { " over the test's " (range.conditions) " conditions" }
        },
        Some(evaluated::Value::Unavailable(why)) => html! { span.note { (display::text(why)) } },
        None => html! {},
    }
}

/// What a measure's population is, in words: "50 Monte Carlo samples of
/// mismatch at each condition"; empty of a single measurement.
pub(crate) fn population_words(measure: &proto::Measure) -> String {
    match measure.population.as_str() {
        "monte_carlo" => format!(
            "{} Monte Carlo samples of mismatch at each condition",
            measure.samples
        ),
        "gradients" => "the 16 cases of gradients across the die at each condition".to_string(),
        _ => String::new(),
    }
}

/// A fixture's use as a measurement's card writes it: its name, and each
/// parameter that the use gives it.
fn fixture_use_markup(used: Option<&proto::FixtureUse>) -> Markup {
    let Some(used) = used else {
        return html! {};
    };
    html! {
        code { (used.fixture) }
        @if !used.parameters.is_empty() {
            ul.names {
                @for p in &used.parameters {
                    li { code { (p.name) " = " (p.written) } " " (value_of(p.evaluated.as_option(), &p.written)) }
                }
            }
        }
    }
}

/// A measurement's account, which "How it is measured" shows beside its
/// fixture's picture: its doc and its roles; behind a disclosure its type,
/// fixture and condition, its parameters and the lines that read it.
fn measurement_card(m: &proto::Measurement) -> Markup {
    let roles_word = |binds: &str| match binds {
        "source" => "source",
        "probe" => "net inside the block",
        "terminal" => "terminal inside the block",
        _ => "net",
    };
    html! {
        div.mcard.card data-card=(m.name) {
            (doc(&m.doc))
            @if !m.roles.is_empty() {
                table.grid.roles {
                    thead { tr { th { "Role" } th { "Binds" } } }
                    tbody {
                        @for role in &m.roles {
                            tr data-role=(role.field) {
                                td { code.chip { (role.field) } }
                                td {
                                    span.k { (roles_word(&role.binds)) " " }
                                    @for name in &role.names { code.chip { (name) } " " }
                                    @if let Some(pg) = role.port_group.as_option() {
                                        @let has_err = pg.members.iter().any(|mem| !mem.error.is_empty());
                                        details.pg-bind {
                                            summary {
                                                span.k { "port group " }
                                                code.chip { (pg.group) }
                                                span.note { " (" (pg.members.len()) ")" }
                                                @if has_err {
                                                    " "
                                                    span.bad { "error" }
                                                }
                                            }
                                            ol.pg-members {
                                                @for mem in &pg.members {
                                                    li {
                                                        code { (mem.port) }
                                                        " \u{2192} "
                                                        code { (mem.dut_port) }
                                                        " \u{2192} "
                                                        code { (mem.source_terminal) }
                                                        @if !mem.net.is_empty() {
                                                            span.note { " on " code { (mem.net) } }
                                                        }
                                                        @if !mem.error.is_empty() {
                                                            " "
                                                            span.bad { (mem.error) }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // Its type, fixture and parameters and the lines that read it,
            // behind a disclosure, so that "How it is measured" stays low.
            details.mabout {
            summary { "type, fixture, parameters and readers" }
            dl.kv {
                dt { "type" } dd { code { (m.r#type) } }
                dt { "fixture" } dd { (fixture_use_markup(m.fixture.as_option())) }
                @if !m.at.is_empty() {
                    dt { "at" } dd {
                        code { (m.at) }
                        span.note {
                            " its own condition, whatever its test's"
                            @if !m.at_cap_note.is_empty() {
                                "; " (m.at_cap_note)
                            }
                        }
                    }
                }
            }
            @if !m.arguments.is_empty() {
                table.grid {
                    thead { tr { th { "Parameter" } th { "As written" } th { "Value" } } }
                    tbody {
                        @for a in &m.arguments {
                            tr {
                                td { code { (a.name) } }
                                td { code { (a.written) } }
                                td { (value_of(a.evaluated.as_option(), &a.written)) }
                            }
                        }
                    }
                }
            }
            div.readers {
                span.k { "Read by " }
                @if m.readers.is_empty() {
                    "no test of this spec."
                }
                @for (i, r) in m.readers.iter().enumerate() {
                    @if i > 0 { "; " }
                    (go(&format!("test:{}", r.test), &r.test))
                    @if !r.population.is_empty() { span.note { " (" (r.population.replace('_', " ")) ")" } }
                    @if !r.expectations.is_empty() {
                        ": "
                        @for (j, label) in r.expectations.iter().enumerate() {
                            @if j > 0 { ", " }
                            // Its row, by its name where a label names
                            // several (`Reader.rows`), else by its label,
                            // escaped (`select::line_key`).
                            @let row = r.rows.get(j).unwrap_or(label);
                            (go(&format!("result:{}", crate::select::line_key(&r.test, row)), label))
                        }
                    }
                }
            }
            }
        }
    }
}

/// The page or fragment of `view`, as `options` and `fragment` choose, its
/// id `options.id` or one of the view's (`default_id`).
pub fn render(view: &BenchView, options: &Options, fragment_only: bool, focus: &str) -> String {
    let id = match &options.id {
        Some(id) => id.clone(),
        None => {
            let bytes = buffa::Message::encode_to_vec(view);
            default_id(
                view,
                &digest(&[
                    &bytes,
                    &options.height.unwrap_or(0).to_le_bytes(),
                    focus.as_bytes(),
                ]),
            )
        }
    };
    let body = self::fragment(
        view,
        &id,
        options.height,
        focus,
        !fragment_only,
        options.saved_curves,
        options.layout.as_deref(),
    );
    if fragment_only {
        body
    } else {
        page(
            &format!("{} on {}: bench and spec", view.block, view.pdk),
            &body,
        )
    }
}

/// The stylesheet (bench_view.css), its rules under `#ROOT`, which `style`
/// names by the view's id.
pub(crate) const STYLE: &str = include_str!("bench_view.css");

/// Extra rules for views that carry `child_forms` (`children.css`).
pub(crate) const CHILDREN_STYLE: &str = include_str!("children.css");

#[cfg(test)]
#[path = "html_tests.rs"]
mod tests;
