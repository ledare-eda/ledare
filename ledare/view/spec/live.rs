// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The view's markup with its Alpine directives, which its script's
//! component binds (js/component.mjs): the top row of the
//! stage's and the order's switches, a failure's notice and the block's
//! pill, as the other views have it, the legend, the table of the lines under their
//! tests' headings, each heading's facts, each line's row and the row under
//! it into which the script moves the open line's detail, the detail, its
//! tabs, its conditions and the Schematic tab's device table, what the
//! results rest on, and the hover text; the panes that are computation, the
//! plots, the strips, the fixtures' and the block's views and their
//! annotations, are the component's functions, which fill their elements
//! (`x-effect`). It is a template, which the script mounts where its host
//! provides Alpine; a host without it shows `fallback`, the lines and their
//! figures as the server wrote them, and says that the view needs Alpine.

use maud::{Markup, html};

use crate::display;
use crate::proto::{self, BenchView};

/// The component's full markup, in a `template.live` (used by script tests).
pub fn live() -> Markup {
    live_for(true)
}

/// The component's markup, in a `template.live`, omitting the Children toggle
/// and box templates when `!has_child_forms` so targets without forms emit
/// unchanged markup.
pub fn live_for(has_child_forms: bool) -> Markup {
    html! {
        template.live {
            div.results tabindex="0" x-bind:aria-label="label" x-data="$el.ledareSpecView()"
                x-on:click="click($event)" x-on:focusin="focusin($event)"
                x-on:keydown="key($event)"
                x-on:mousemove="hover($event)" x-on:mouseleave="unhover()"
                x-on:change="select($event)" {
                // The top row, as the layout's and the schematic's views
                // have it (view_common's chrome): the switches at the left,
                // and at the right a failure's notice where any line fails
                // and the block's pill.
                div.rtop {
                    template x-if="stages.length > 1" {
                        span.seg {
                            button type="button" data-set="stage" data-v="s"
                                x-bind:class="{ active: stage === 's' }"
                                x-bind:aria-pressed="String(stage === 's')" { "Before layout" }
                            button type="button" data-set="stage" data-v="x"
                                x-bind:class="{ active: stage === 'x' }"
                                x-bind:aria-pressed="String(stage === 'x')" { "After layout" }
                        }
                    }
                    span.seg x-show="stages.length" {
                        button type="button" data-set="sort" data-v="spec"
                            x-bind:class="{ active: sort === 'spec' }"
                            x-bind:aria-pressed="String(sort === 'spec')" { "Spec order" }
                        button type="button" data-set="sort" data-v="tight"
                            x-bind:class="{ active: sort === 'tight' }"
                            x-bind:aria-pressed="String(sort === 'tight')" { "Tightest first" }
                    }
                    @if has_child_forms {
                        template x-if="children().shown" {
                            span.seg.children-seg {
                                button type="button" data-children="toggle"
                                    x-bind:class="{ active: childrenOpen }"
                                    x-bind:aria-expanded="String(childrenOpen)"
                                    x-on:click="toggleChildren()" {
                                    svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                                        path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                                    }
                                    span {
                                        "Children"
                                        span.ctally x-show="children().tally" x-text="' · ' + children().tally" {}
                                    }
                                }
                            }
                        }
                    }
                    div.meta {
                        span.rfail x-show="verdict().fail" x-text="verdict().short" {}
                        span.badge x-text="badge" {}
                    }
                }
                @if has_child_forms {
                    template x-if="children().shown" {
                        div.fwrap.cwrap.shut x-effect="slideChildren($el, childrenOpen)" {
                            div.cpad {
                                template x-if="childrenOpen" {
                                    div.children-box.inspector x-effect="fillChildrenBox($el)" {}
                                }
                            }
                        }
                    }
                }
                div.rerr x-show="problems().errors.length" {
                    b.bad x-text="problems().errorsTitle" {}
                    ul {
                        template x-for="(e, ei) in problems().errors" x-bind:key="ei" { li x-text="e" {} }
                    }
                }
                // The legend, the layout view's legend row (view_common's
                // `.legend`), over the table whose strips it explains.
                div.legend.rlegend x-show="stages.length" {
                    template x-for="item in legend()" x-bind:key="item.cls" {
                        span { i x-bind:class="item.cls" {} span.lgt x-text="item.text" {} }
                    }
                }
                // The table in the frame that the other views put their
                    // drawing in (view_common's `.frame`).
                div.frame.tframe {
                table.lines {
                    thead {
                        tr {
                            th.chev {}
                            th x-show="widths().test" { "Test" }
                            th { "Line" }
                            th x-bind:class="{ wide: !stages.length }" { "Limit" }
                            // No words: the units say that each line has a
                            // scale of its own; named for assistive
                            // technology.
                            th.scale x-show="stages.length" aria-label="values at each condition" {}
                            th.n x-show="stages.length" { "Worst" }
                            th.n x-show="stages.length" { "Margin" }
                            th x-show="stages.length" aria-label="Unit" {}
                        }
                    }
                    // A body of each test's heading and each line, so that a
                    // line's detail row moves with it when the order changes.
                    template x-for="item in items()" x-bind:key="item.key" {
                        tbody {
                            template x-if="item.head" { (heading()) }
                            template x-if="item.head" {
                                tr.facts x-bind:data-test="item.test" x-bind:class="{ open: isOpen(item.test) }" {
                                    td x-bind:colspan="columns()" {
                                        div.fwrap x-effect="slideFacts($el, isOpen(item.test))" {
                                            div.fpad { (facts("item.test")) }
                                        }
                                    }
                                }
                            }
                            template x-if="!item.head" { (line_row()) }
                            template x-if="!item.head" {
                                tr.drow x-bind:data-line="item.key" {
                                    td x-bind:colspan="columns()" {
                                        div.dwrap x-effect="placeDetail($el, item.key)" {
                                            div.dpad { div.dbox {} }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                }
                // The detail, which the script moves into the open line's
                // row, and keeps here while none is open.
                div.dhold hidden { (detail()) }
                (rest())
                div.tip
                    x-bind:style="'display:' + (tip.on ? 'block' : 'none') + ';left:' + tip.x + 'px;top:' + tip.y + 'px'" {
                    i.tip-swatch aria-hidden="true" x-show="tip.swatch" x-bind:style="'background:' + tip.swatch" {}
                    span x-text="tip.text" {}
                }
            }
        }
    }
}

/// A test's heading row: one button the row's width, its "+" and its
/// name, which opens the test's facts beneath; the name is the button's
/// label, its state `aria-expanded`. The name begins where the lines' names
/// do.
fn heading() -> Markup {
    html! {
        tr.group x-bind:data-test="item.test" x-bind:class="{ open: isOpen(item.test) }" {
            td x-bind:colspan="columns()" {
                button.more type="button" x-bind:data-test="item.test"
                    x-bind:aria-expanded="String(isOpen(item.test))"
                    x-bind:title="(isOpen(item.test) ? 'Hide' : 'Show') + ' what the test is'"
                    x-on:click="toggleOpen(item.test)" {
                    span.box {
                        // Drawn on whole pixels, a 7 px cross or bar at the
                        // middle of the box's odd inside, rather than a
                        // font's glyph, whose metrics vary.
                        svg width="7" height="7" viewBox="0 0 7 7" aria-hidden="true" {
                            rect x="0" y="3" width="7" height="1" {}
                            rect x="3" y="0" width="1" height="7" x-show="!isOpen(item.test)" {}
                        }
                    }
                    span.tname x-text="item.test" {}
                }
            }
        }
    }
}

/// A line's row: its chevron, which turns where its detail is open, its
/// test where the Test column shows, its name, its limit, its strip, its
/// worst value and its margin. The chevron is the row's disclosure, a
/// button that holds the keyboard's focus as the arrows move it from row
/// to row, its `aria-expanded` the detail's, so that assistive technology
/// follows; the focus marker shows while the row holds the browser's
/// focus, which the arrows or a click on the row give it.
fn line_row() -> Markup {
    html! {
        tr.row x-bind:class="{ open: item.key === sel, focus: item.key === focus, first: item.first }"
            x-bind:data-line="item.key" x-bind:aria-expanded="String(item.key === sel)" {
            td.chev {
                button.disc type="button" x-bind:aria-expanded="String(item.key === sel)"
                    x-bind:aria-label="rowName(item)" x-bind:tabindex="rowTabIndex(item.key)" {
                // A chevron of two smooth strokes, centred in its 7 px
                // square, so that a quarter turn keeps it in place.
                svg width="7" height="7" viewBox="0 0 7 7" aria-hidden="true" {
                    path d="M2.25 1L4.75 3.5L2.25 6" {}
                }
                }
            }
            td.test x-show="widths().test" x-effect="testCell($el, item.row)" {}
            td.line x-effect="nameCell($el, item.row)" {}
            td x-text="tableText(item.row).limit" x-bind:data-tip="limitTip(item.row)" {}
            td.stripcell x-show="stages.length" x-effect="stripCell($el, item.row)" {}
            td.n.judged x-show="stages.length" x-effect="valueCell($el, item.row)" {}
            td.n x-show="stages.length" x-effect="marginCell($el, item.row)" {}
            td.unit x-show="stages.length" x-text="tableText(item.row).unit" {}
        }
    }
}

/// A test's facts, of the test that `test` names in the component's scope:
/// its description, its conditions in words and its measures.
fn facts(test: &str) -> Markup {
    html! {
        div.tfacts {
            template x-for={ "(p, pi) in facts(" (test) ").paras" } x-bind:key="pi" { p x-text="p" {} }
            p x-show={ "facts(" (test) ").cs" } {
                code.chip x-show={ "facts(" (test) ").cw" } x-text={ "facts(" (test) ").cw" } {}
                span x-text={ "(facts(" (test) ").cw ? ': ' : '') + facts(" (test) ").cs" } {}
            }
            ul x-show={ "facts(" (test) ").ms.length" } {
                template x-for={ "(m, mi) in facts(" (test) ").ms" } x-bind:key="mi" {
                    li {
                        code.chip x-text="m.written" {}
                        span.dim x-show="m.type" x-text="', ' + m.type + (m.fixture ? ' on ' + m.fixture : '')" {}
                        span.dim x-show="m.population" x-text="'; ' + m.population" {}
                    }
                }
            }
        }
    }
}

/// The open line's detail, which the script moves into the open line's
/// detail row (`placeDetail`): its claim on one line, the rest of what it
/// says behind "more" (what measures it, where its limit comes from, its
/// test, and what its value is of); its tabs, with the chosen condition's
/// readout at their row's end; its left column (conditions, the device
/// table, a measurement's account), beside the tab's pane.
fn detail() -> Markup {
    html! {
        div.rdetail x-show="chosen()" x-bind:data-line="sel" {
            div.dclaim {
                code.claim x-bind:title="claimText()" x-effect="fitClaim($el)" {}
                button.moreb type="button" x-bind:aria-expanded="String(more)"
                    x-on:click="more = !more" {
                    // A disclosure's triangle.
                    svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                        path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                    }
                    "more"
                }
            }
            // Animated open and closed, as a test's facts are.
            div.fwrap x-effect="slideMore($el, more, sel)" {
                div.dmore {
                    p.full x-show="cut" { code x-text="claimText()" {} }
                    p x-show="measuredText()" x-text="measuredText()" {}
                    div.whence x-show="hasLimit()" {
                        h5 { "Where the limit comes from" }
                        div x-effect="limitAccount($el)" {}
                    }
                    div.tabout x-show="chosen()" {
                        h5 x-text="'About the test ' + chosenTest()" {}
                        template x-if="chosen()" { (facts("chosenTest()")) }
                    }
                    p x-show="said().remarks" x-text="said().remarks" {}
                }
            }
            p.dim x-show="said().note" x-text="said().note" {}
            // Of the chosen condition, that its test states it more than
            // once, and the several evaluations under the line's label
            // there, each of them.
            p.dim.repeats x-show="said().repeats" x-text="said().repeats" {}
            // Its tabs, the layout view's secondary tabs (view_common's
            // `.tabs`), in a strip.
            div.rtabs.dtabs x-show="tabs().length || said().readout.shown" {
                span.tabs.pills {
                    template x-for="t in tabs()" x-bind:key="t[0]" {
                        button type="button" data-set="tab" x-bind:data-v="t[0]"
                            x-bind:class="{ active: tabOf() === t[0] }"
                            x-bind:aria-pressed="String(tabOf() === t[0])"
                            x-text="t[1]" {}
                    }
                }
                // The chosen condition, its value and margin, and the other
                // check's value there, in the longest form that fits; the
                // whole sentence on hover.
                span.readout x-show="said().readout.shown" x-bind:title="said().full"
                    x-effect="fitReadout($el)" {}
            }
            div.dbody x-show="tabs().length" {
                (conditions())
                div.dright {
                    div.pane x-show="tabOf() === 'curve'" x-effect="pane($el, 'curve')" {}
                    div.pane x-show="tabOf() === 'across'" x-effect="pane($el, 'across')" {}
                    div.pane x-show="tabOf() === 'samples'" x-effect="pane($el, 'samples')" {}
                    (schematic())
                    div.pane x-show="tabOf() === 'how'" x-effect="pane($el, 'how')" {}
                    div.layout-slot x-show="tabOf() === 'layout'" x-effect="layout($el)" {}
                }
            }
        }
    }
}

/// The chosen line's conditions: a grid of two of their axes or a list,
/// the tightest first, under a caption row of each other axis's switch and
/// the unit; and the sample figures beneath, of a statistic's Samples tab.
/// What the ◂ marks mean is their hover text.
fn conditions() -> Markup {
    html! {
        div.dleft x-show="grid().shown" {
            div.ccap x-show="grid().mode" {
                template x-for="s in grid().switches" x-bind:key="s.key" {
                    span.rseg.switch x-bind:title="s.name" x-bind:data-axis="s.key" {
                        template x-for="o in s.options" x-bind:key="o.value" {
                            button type="button" x-bind:data-cond="o.cond" x-bind:aria-pressed="String(o.pressed)"
                                x-bind:class="o.worst ? 'w' : null" x-bind:title="o.title"
                                x-text="o.text" {}
                        }
                    }
                }
                span.unit x-text="grid().caption" x-bind:title="grid().captionTitle" {}
            }
            template x-if="grid().mode === 'grid'" {
                table.cgrid {
                    thead {
                        tr {
                            th {}
                            template x-for="(c, ci) in grid().columns" x-bind:key="ci" { th.n x-text="c" {} }
                        }
                    }
                    tbody {
                        template x-for="(r, ri) in grid().rows" x-bind:key="ri" {
                            tr {
                                th.c x-text="r.label" {}
                                template x-for="cell in r.cells" x-bind:key="cell.i" {
                                    td x-bind:data-cond="cell.i" x-bind:class="cell.cls" x-bind:data-tip="cell.tip"
                                        x-text="cell.text" {}
                                }
                            }
                        }
                    }
                }
            }
            template x-if="grid().mode === 'list'" {
                div.clistbox {
                    table.cgrid.list {
                        tbody {
                            template x-for="cell in grid().list" x-bind:key="cell.i" {
                                tr {
                                    td x-bind:class="'nm' + (cell.pick ? ' pick' : '') + (cell.nk ? ' nk' : '')" x-bind:data-cond="cell.i"
                                        x-bind:title="cell.title" x-text="cell.name" {}
                                    td x-bind:data-cond="cell.i" x-bind:class="cell.cls" x-bind:data-tip="cell.tip"
                                        x-text="cell.text" {}
                                    td.dim x-show="grid().margins" x-bind:data-cond="cell.i" x-text="cell.margin" {}
                                }
                            }
                        }
                    }
                }
            }
            div.sfig x-effect="sampleFigures($el)" {}
        }
    }
}

/// The Schematic tab: of a noise line its switch; the device table at the
/// left; the block's view at the right, which the component places, and
/// under it what is drawn here and now, "About these values" beside it.
fn schematic() -> Markup {
    html! {
        div.pane.optab x-show="tabOf() === 'schem'" {
            div.rtabs x-show="op().noisy" {
                span.rseg {
                    button type="button" data-set="ov" data-v="noise" x-bind:aria-pressed="String(op().mode === 'noise')"
                        { "Noise share" }
                    button type="button" data-set="ov" data-v="v" x-bind:aria-pressed="String(op().mode === 'v')"
                        { "Voltages and currents" }
                }
            }
            // Of a line whose measures kept different operating points,
            // which of them the tab shows; and always whose it is.
            div.rtabs x-show="op().measures.length" {
                span.rseg {
                    template x-for="m in op().measures" x-bind:key="m.name" {
                        button type="button" data-set="opm" x-bind:data-v="m.name"
                            x-bind:aria-pressed="String(m.on)" x-text="m.name" {}
                    }
                }
            }
            p.dim.whose x-show="op().whose" x-text="op().whose" {}
            p.dim x-show="op().why" x-text="op().why" {}
            div.opwrap x-show="op().solved" {
                div.opdevs {
                    table.devs {
                        tr {
                            th {}
                            th.n x-text="op().mode === 'noise' ? 'share' : 'current'" {}
                            th.n x-text="op().mode === 'noise' ? 'rms' : 'in saturation by'"
                                x-bind:data-tip="op().mode === 'noise' ? null : 'vds less vdsat, as the device conducts; past saturation where it is less than none'" {}
                        }
                        template x-for="d in op().devices" x-bind:key="d.key" {
                            tr x-bind:data-dev="d.part" x-bind:class="d.part && d.part === dev ? 'pick' : null"
                                x-on:click="pickDevice(d.part)" {
                                th { span.chip x-text="d.name" {} }
                                td.n x-bind:class="d.firstCls" {
                                    i.share x-bind:style="d.bar === null ? 'display:none' : 'width:' + d.bar + 'px'" {}
                                    span x-text="d.first" {}
                                }
                                td x-bind:class="'n' + (d.secondCls ? ' ' + d.secondCls : '')" x-bind:data-tip="d.secondTip"
                                    x-text="d.second" {}
                            }
                        }
                    }
                    div.cap.opdev x-text="op().detail" {}
                }
                div.opright {
                    div.slot.opslot x-effect="placeBlock($el)" {}
                    div.opnow {
                        div.cap x-text="op().now" {}
                        details.about {
                            summary { "About these values" }
                            p x-text="op().about" {}
                        }
                    }
                }
            }
        }
    }
}

/// What the results rest on, a panel as the other views' information panels
/// are (view_common's `.inspector`), its title and its count in its
/// heading, closed by default: the check's notes, what `unsimulated` left
/// out, the measurements that no line reads, and what sign-off assumes.
fn rest() -> Markup {
    html! {
        details.rnotes.inspector x-show="problems().count || files" x-effect="showRest($el, rest)" {
            summary.head {
                // A disclosure's triangle.
                svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                    path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                }
                span.title x-text="problems().restName" {}
                span.count x-text="problems().count" {}
            }
            p.files x-show="files" x-text="files" {}
            ul x-show="problems().notes.length" {
                template x-for="(n, ni) in problems().notes" x-bind:key="ni" { li x-text="n" {} }
            }
            template x-if="problems().unsimulated.length" {
                h5 { "Left unsimulated" }
            }
            template x-if="problems().unsimulated.length" {
                ul.unsimulated {
                    template x-for="(u, ui) in problems().unsimulated" x-bind:key="ui" { li x-text="u" {} }
                }
            }
            h5 x-show="problems().unjudged.length" { "Measured but not judged" }
            ul.unjudged x-show="problems().unjudged.length" {
                template x-for="u in problems().unjudged" x-bind:key="u[0]" {
                    li { code.chip x-text="u[0]" {} span.dim x-text="', ' + u[1] + ' on ' + u[2]" {} }
                }
            }
            h5 x-show="problems().assumed.length" { "What sign-off assumes" }
            ul.assumed x-show="problems().assumed.length" {
                template x-for="(a, ai) in problems().assumed" x-bind:key="ai" { li x-text="a" {} }
            }
        }
    }
}

/// A line's row of the fallback: its test and label, its limit, its worst
/// value, margin and their unit; why its test is unsimulated or left to
/// layout, which its value's title and its test's heading say; of a line of
/// groups, a group that erred, its name and why, its value's title in its
/// place, and where its worst is, its worst group's name.
struct FallbackRow {
    test: String,
    label: String,
    limit: String,
    worst: String,
    margin: String,
    unit: String,
    why: Option<String>,
    erred: Option<String>,
    group: Option<String>,
}

/// What a host without Alpine shows: the lines and their limits, of the
/// check after layout where the view has it, else before it, with their
/// worst values and margins, under their tests; and that the view needs
/// its host to provide Alpine.
pub fn fallback(view: &BenchView) -> Markup {
    let check = view.extracted.as_option().or(view.schematic.as_option());
    let mut rows: Vec<FallbackRow> = Vec::new();
    match check {
        Some(results) => {
            for line in &results.lines {
                // A condition's worst cell, or of a line of groups its
                // worst group's, with the group's name.
                let found = crate::results::worst_of(line).filter(|(c, _)| c.measured);
                let worst = found.map(|(cell, _)| cell);
                let worst_group = found.and_then(|(_, name)| name).map(str::to_owned);
                // Of a line of groups or conditions, each group or condition
                // whose cell holds a real error, which errs it as its row, the
                // summary and the ranking say.
                let groups_erred = crate::results::erred_groups(line);
                let cells_erred = crate::results::erred_conditions(line);
                let has_cell_error = !groups_erred.is_empty() || !cells_erred.is_empty();
                // The unit in its own column, of a measured line or one whose
                // limit is its expectation's own (results.rs,
                // `stated_limit`), which reads as a measured line's.
                let stated = line.stated_low.is_some() || line.stated_high.is_some();
                let unit = match (worst.is_some() || stated, line.unit.as_str()) {
                    (false, _) | (_, "" | "1" | "deg" | "%") => "",
                    (_, unit) => unit,
                };
                let suffix = format!(" {unit}");
                let shown_unit = display::unit(unit);
                let shown_suffix = format!(" {shown_unit}");
                let bound = |text: &str| {
                    let text = if unit.is_empty() {
                        text
                    } else {
                        text.strip_suffix(&suffix)
                            .or_else(|| text.strip_suffix(&shown_suffix))
                            .unwrap_or(text)
                    };
                    display::text(text)
                };
                let erred = crate::results::line_errors(results, line);
                let (worst_text, worst_tip) = match worst {
                    _ if has_cell_error || !line.refused.is_empty() => {
                        ("✕ error".to_string(), None)
                    }
                    Some(c) => (
                        display::figure(&c.text, if unit.is_empty() { &line.unit } else { "" }),
                        None,
                    ),
                    None if !line.checked && !crate::fill::line_has_error(line, &erred) => {
                        match crate::fill::test_unsimulated(view, &line.test) {
                            Some(why) => ("unsimulated".to_string(), Some(why)),
                            // A test that the check before layout left out,
                            // as it needs the drawn layout.
                            None => match crate::fill::left_to_layout(view, results, &line.test) {
                                Some((value, why)) => (value.to_string(), Some(why.to_string())),
                                None => (String::new(), None),
                            },
                        }
                    }
                    None => (String::new(), None),
                };
                let limit = line
                    .limit
                    .split(" to ")
                    .map(bound)
                    .collect::<Vec<_>>()
                    .join(" to ");
                rows.push(FallbackRow {
                    test: line.test.clone(),
                    label: line.label.clone(),
                    // Of a line of groups whose groups' limits differ, the
                    // worst group's, said to be that, as the summary says.
                    limit: if !line.groups.is_empty() && crate::results::limits_differ(line) {
                        format!("{limit} at the worst group")
                    } else {
                        limit
                    },
                    worst: worst_text,
                    margin: worst
                        .filter(|_| !has_cell_error && line.refused.is_empty())
                        .map_or(String::new(), |c| bound(&c.margin_text)),
                    unit: shown_unit,
                    why: worst_tip,
                    erred: (!line.refused.is_empty())
                        .then(|| line.refused.clone())
                        .or_else(|| {
                            groups_erred
                                .first()
                                .map(|(name, why)| format!("{name}: {why}"))
                        })
                        .or_else(|| {
                            cells_erred.first().map(|&(at, why)| {
                                let where_ = crate::summary::conditions_of(view, &line.test)
                                    .get(at as usize)
                                    .map(crate::summary::short_condition)
                                    .unwrap_or_default();
                                if where_.is_empty() {
                                    why.to_string()
                                } else {
                                    format!("{where_}: {why}")
                                }
                            })
                        }),
                    group: worst_group.filter(|_| !has_cell_error && line.refused.is_empty()),
                });
            }
        }
        None => {
            for test in &view.tests {
                for e in &test.expectations {
                    let labels: Vec<&str> = if e.members.is_empty() {
                        vec![e.label.as_str()]
                    } else {
                        e.members.iter().map(|m| m.label.as_str()).collect()
                    };
                    for label in labels {
                        rows.push(FallbackRow {
                            test: test.name.clone(),
                            label: label.to_string(),
                            limit: crate::results_html::expected_limit(e),
                            worst: String::new(),
                            margin: String::new(),
                            unit: String::new(),
                            why: None,
                            erred: None,
                            group: None,
                        });
                    }
                }
            }
        }
    }
    let simulated = check.is_some();
    let stage = match check {
        Some(r) if r.netlist == "extracted" => "after layout",
        Some(_) => "before layout",
        None => "not simulated",
    };
    html! {
        div.static {
            div.rtop { div.meta { span.badge { (badge(view)) } } }
            p.dim.needs {
                "This view is interactive where its host provides Alpine; without it, its lines and their figures alone, "
                (stage) "."
            }
            @if let Some(results) = check.filter(|r| !r.child_forms.is_empty()) {
                @let tally = crate::child_forms::tally(&results.child_forms);
                @let unwired = crate::child_forms::results_unwired(results, &view.block);
                details.children-panel.inspector {
                    summary.head {
                        svg width="5" height="7" viewBox="0 0 5 7" aria-hidden="true" {
                            path d="M0.5 0.5L4.5 3.5L0.5 6.5z" {}
                        }
                        span.title { "Children" }
                        @if !tally.is_empty() {
                            span.count { (tally) }
                        }
                    }
                    (fallback_child_forms(&results.child_forms, &view.pdk, &unwired, false))
                }
            }
            table.lines {
                thead { tr {
                    th { "Line" } th.wide[!simulated] { "Limit" }
                    @if simulated { th.n { "Worst" } th.n { "Margin" } th aria-label="Unit" {} }
                } }
                tbody {
                    @for (i, row) in rows.iter().enumerate() {
                        @let test = &row.test;
                        @if i == 0 || rows[i - 1].test != *test {
                            @let group_unsimulated = if simulated {
                                rows[i..]
                                    .iter()
                                    .take_while(|r| r.test == *test)
                                    .find_map(|r| r.why.as_deref())
                                    .map(str::to_owned)
                            } else {
                                crate::fill::test_unsimulated(view, test)
                            };
                            tr.group {
                                td colspan=(if simulated { 5 } else { 2 }) {
                                    span.tname { (test) }
                                    @if let Some(why) = group_unsimulated {
                                        " "
                                        span.dim { "— " (why) }
                                    }
                                }
                            }
                        }
                        tr.row {
                            td.line {
                                (row.label)
                                // Of a line of groups, where its worst is.
                                @if let Some(group) = &row.group {
                                    " " span.dim { "worst at " (group) }
                                }
                            }
                            td { (row.limit) }
                            @if simulated {
                                td.n.judged title=[row.erred.as_deref().or(row.why.as_deref())] { (row.worst) }
                                td.n { (row.margin) }
                                td.unit { (row.unit) }
                            }
                        }
                    }
                }
            }
            @for sentence in crate::fill::unsimulated_sentences(view) {
                p.dim { (sentence) }
            }
            p.files { (files_line(view)) }
        }
    }
}

/// Static no-JS child-forms tree for `fallback`, matching the live view's
/// expandable Children box recursively.
fn fallback_child_forms(
    forms: &[proto::ChildForm],
    pdk: &str,
    unwired: &str,
    nested: bool,
) -> Markup {
    html! {
        ul class=(if nested { "clist nested" } else { "clist" }) {
            @for entry in forms {
                li.citem {
                    div.crow {
                        code.chip { (entry.field) }
                        @if entry.unplaced {
                            span.cform.unplaced {
                                @if entry.form.is_empty() { "unplaced" } @else { (entry.form) }
                            }
                        } @else if !entry.form.is_empty() {
                            span.cform data-form=(entry.form) { (entry.form) }
                        }
                        @if !entry.target.is_empty() {
                            span.ctarget { (entry.target) }
                        }
                        @if entry.unplaced {
                            span.cmeta { (crate::child_forms::unplaced_detail(pdk)) }
                        } @else if entry.form == "extracted" {
                            span.cmeta title=[(!entry.lvs_gds_sha256.is_empty()).then_some(entry.lvs_gds_sha256.as_str())] {
                                (crate::child_forms::lvs_detail(entry))
                            }
                        }
                    }
                    @if !entry.unplaced && !entry.children.is_empty() {
                        @let child_unwired = crate::child_forms::unwired_note(
                            &entry.resting,
                            &entry.module,
                            &entry.field,
                        );
                        (fallback_child_forms(&entry.children, pdk, &child_unwired, true))
                    }
                }
            }
            @if nested && !unwired.is_empty() {
                li.cunwired-item { (unwired) }
            }
        }
        @if !nested && !unwired.is_empty() {
            p.cunwired.dim { (unwired) }
        }
    }
}

/// Where each line's limit comes from, which its detail shows behind a
/// disclosure: each bound as written and its value, and the names that it
/// reads, each with its formula and value, down to requirements,
/// parameters and the condition; and the PDK's guideline that it holds.
/// A `template.limits` of one element for each line, by its row's name
/// (`data-limit`), or of an expectation whose label another of its test
/// has by its key alone (`data-limit-of`), apart from the rows' names, as a
/// key that only the run knows may name a row as an expectation's key is.
pub fn limits(view: &BenchView) -> Markup {
    html! {
        template.limits {
            @for test in &view.tests {
                @for (k, e) in test.expectations.iter().enumerate() {
                    @if !e.limits.is_empty() || !e.holds.is_empty() {
                        @for (name, keyed) in limit_names(view, test, k) {
                            @let at = crate::select::line_key(&test.name, &name);
                            @if keyed {
                                dl.kv data-limit-of=(at) { (limit_account(e)) }
                            } @else {
                                dl.kv data-limit=(at) { (limit_account(e)) }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The names under which `test`'s expectation at `index` gives its limit's
/// account, by which the page finds a row's (`js/context.mjs`,
/// `limitOfRow`), each with whether it is an expectation's key that is no
/// label, `#` and its position: of an expectation, its key
/// (`results::expectation_key`), which a row of it, its members' of a
/// collection that only the run knows too, names it by, its label where no
/// other expectation of the test has it; of `each({...})`, each member's
/// row's name, its label, or of a label that several rows have its id, the
/// lines' (`Line.row`) or of a view without results its row's
/// (`results_html::bench_rows`).
fn limit_names(view: &BenchView, test: &proto::Test, index: usize) -> Vec<(String, bool)> {
    let e = &test.expectations[index];
    if e.members.is_empty() {
        let key = crate::results::expectation_key(test, index);
        let keyed = key != e.label;
        return vec![(key, keyed)];
    }
    let key = crate::results::expectation_key(test, index);
    let lines: Vec<&proto::Line> = [view.extracted.as_option(), view.schematic.as_option()]
        .into_iter()
        .flatten()
        .flat_map(|r| r.lines.iter())
        .filter(|l| l.test == test.name && l.expectation == key)
        .collect();
    let bench = crate::results_html::bench_rows(test);
    let mut names: Vec<(String, bool)> = Vec::new();
    for member in &e.members {
        let name = lines
            .iter()
            .find(|l| l.key.as_deref() == Some(member.key.as_str()))
            .map(|l| crate::results_html::row_name(l).to_owned())
            .or_else(|| {
                bench
                    .iter()
                    .find(|row| {
                        row.expectation == index && row.member.as_deref() == Some(&member.key)
                    })
                    .map(|row| row.name.clone())
            })
            .unwrap_or_else(|| member.label.clone());
        if !names.iter().any(|(found, _)| *found == name) {
            names.push((name, false));
        }
    }
    names
}

/// An expectation's bounds and guideline, as `limits` shows them.
fn limit_account(e: &proto::Expectation) -> Markup {
    html! {
        @for limit in &e.limits {
            dt { (limit_role(&e.kind, &limit.role)) }
            dd {
                code { (limit.written) } " "
                (crate::html::value_of(limit.evaluated.as_option(), &limit.written))
                @if let Some(evaluated) = limit.evaluated.as_option() {
                    (names(&evaluated.names, &limit.written))
                }
            }
        }
        @if !e.holds.is_empty() {
            dt { "holds" }
            dd { "the PDK's guideline " code { (e.holds) } }
        }
    }
}

/// A bound's role in its expectation's word.
fn limit_role(kind: &str, role: &str) -> &'static str {
    match (kind, role) {
        (_, "low") => "low",
        (_, "high") => "high",
        (_, "target") => "target",
        (_, "absolute") => "tolerance",
        (_, "relative") => "fraction of the target",
        (_, "factor") => "factor",
        _ => "limit",
    }
}

/// The names that an expression, `written`, reads: each with its formula
/// and value, a formula's own beneath it. A name alone that is the whole
/// expression and no formula says no more than its value beside it.
fn names(names: &[proto::Name], written: &str) -> Markup {
    let shown: &[proto::Name] = match names {
        [one] if one.path == written && one.formula.is_empty() => &[],
        _ => names,
    };
    html! {
        @if !shown.is_empty() {
            ul.names {
                @for name in shown {
                    li {
                        code { (name.path) }
                        @if !name.formula.is_empty() { span.note { " = " } code { (name.formula) } }
                        @if let Some(value) = name.value.as_option() {
                            span.val { " = " (display::text(&value.text)) }
                        } @else if name.varies {
                            span.note { " varies with the condition" }
                        }
                        (self::names(&name.names, &name.path))
                    }
                }
            }
        }
    }
}

/// The view's pill, as the layout's and the schematic's views write theirs:
/// the block and the PDK, "miller_ota · sky130A".
pub fn badge(view: &BenchView) -> String {
    view_common::html::badge(&view.block, &view.pdk)
}

/// The first line of what the results rest on: the spec's and the bench's files, as a
/// reader names them, and the PDK's nominal supply.
pub fn files_line(view: &BenchView) -> String {
    let mut parts: Vec<String> = [&view.spec_file, &view.bench_file]
        .into_iter()
        .filter(|f| !f.is_empty())
        .cloned()
        .collect();
    if let Some(supply) = view.nominal_supply.as_option() {
        parts.push(format!("nominal supply {}", display::text(&supply.text)));
    }
    parts.join(" \u{b7} ")
}

/// The fallback's rows, for the tests.
pub fn fallback_rows(view: &BenchView) -> usize {
    let check = view.extracted.as_option().or(view.schematic.as_option());
    match check {
        Some(results) => results.lines.len(),
        None => view
            .tests
            .iter()
            .flat_map(|t| t.expectations.iter())
            .map(|e: &proto::Expectation| e.members.len().max(1))
            .sum(),
    }
}
