//! HTML generation for the layout view using `maud`: one self-contained
//! fragment (with flat `#<id>` scoped CSS and zero globals) and a full-page
//! wrapper around it, matching [`gds_view::html`].

use std::path::Path;

use gds_view::html as gds_html;
use maud::{PreEscaped, html};

/// Inline browser script that draws Logical / Proportional / Mask Canvas 2D
/// scenes, animates morphs, renders margin headers, vias, constraint overlays,
/// and runs the 4-tab + 2-column inspector.
pub const SCRIPT: &str = include_str!("layout_view.js");

/// Fragment options: optional explicit root id and height in CSS pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub id: Option<String>,
    pub height: u32,
}

/// Default root id derived from `path` and a content `digest`.
#[must_use]
pub fn default_id(path: &Path, digest: &str) -> String {
    let gds = gds_html::default_id(path, digest);
    gds.replacen("gds-view-", "layout-view-", 1)
}

/// Validates a CSS id (`gds_view::html::valid_id`).
#[must_use]
pub fn valid_id(id: &str) -> bool {
    gds_html::valid_id(id)
}

/// Renders the self-contained routing view fragment with flat `#<id>` scoped
/// CSS and zero globals.
#[must_use]
pub fn fragment(json: &str, id: &str, options: &Options) -> String {
    let height = options.height;
    let style = format!(
        "#{id}{{display:flex;flex-direction:column;height:{height}px;min-width:0;\
         font:12px/1.4 var(--font-sans,system-ui,sans-serif);color:inherit;direction:ltr;\
         touch-action:pan-x pan-y}}\
         #{id}:focus{{outline:none}}\
         #{id}>.bar{{display:flex;flex-wrap:wrap;gap:8px;align-items:center;\
         padding:0 0 6px;flex:none;touch-action:pan-x pan-y}}\
         #{id}>.bar>.seg{{display:inline-flex;\
         border:1px solid var(--border,rgba(128,128,128,.35));\
         border-radius:var(--radius,6px);overflow:hidden;\
         background:var(--secondary,rgba(128,128,128,.12))}}\
         #{id}>.bar>.seg>button{{appearance:none;border:0;background:transparent;\
         color:inherit;font:11.5px/1 var(--font-sans,system-ui,sans-serif);\
         padding:5px 9px;cursor:pointer;touch-action:manipulation}}\
         #{id}>.bar>.seg>button+button{{border-left:1px solid \
         var(--border,rgba(128,128,128,.35))}}\
         #{id}>.bar>.seg>button:hover:not(:disabled):not(.active){{background:var(--accent-surface,rgba(128,128,128,.2))}}\
         #{id}>.bar>.seg>button.active{{background:var(--primary,#3b82f6);\
         color:var(--primary-foreground,#fff);font-weight:600}}\
         #{id}>.bar>.seg>button:disabled{{opacity:.38;cursor:default}}\
         #{id}.mask-only>.bar>.seg.mode{{display:none}}\
         #{id}>.bar>.meta{{margin-left:auto;display:flex;gap:10px;align-items:center;\
         font-size:11.5px;min-width:0}}\
         #{id}>.bar>.meta>.badge{{padding:2px 6px;border-radius:4px;\
         background:var(--secondary,rgba(128,128,128,.16));font-weight:600;\
         white-space:nowrap}}\
         #{id}>.bar>.meta>.readout{{font-variant-numeric:tabular-nums;\
         font-family:var(--font-mono,ui-monospace,monospace);opacity:.85;\
         white-space:nowrap}}\
         #{id}>.body{{position:relative;flex:1;min-height:0;display:grid;\
         grid-template-columns:minmax(0,1fr) 268px;grid-template-rows:minmax(0,1fr);gap:8px}}\
         #{id}>.body>.swatch-tip{{position:absolute;top:0;left:0;z-index:4;\
         pointer-events:none;display:none;align-items:center;gap:5px;\
         padding:3px 7px;border-radius:4px;font-size:11px;line-height:1.3;\
         font-weight:500;white-space:nowrap;\
         background:var(--popover,Canvas);color:var(--popover-foreground,CanvasText);\
         border:1px solid var(--border,rgba(128,128,128,.4));\
         box-shadow:0 4px 14px rgba(0,0,0,.35)}}\
         #{id}.compact>.body>.swatch-tip.visible{{display:inline-flex}}\
         #{id}>.body>.swatch-tip.hidden>.tip-name{{opacity:.55;text-decoration:line-through}}\
         #{id}>.body>.swatch-tip>.tip-tag{{font-size:9.5px;font-style:italic;opacity:.78;\
         padding:0 4px;border-radius:3px;border:1px solid var(--border,rgba(128,128,128,.35))}}\
         #{id}.compact>.body{{grid-template-columns:minmax(0,1fr);\
         grid-template-rows:32px minmax(0,1fr);gap:6px}}\
         #{id}>.body>.stage-col{{display:flex;flex-direction:column;min-width:0;\
         min-height:0;gap:5px;grid-column:1;grid-row:1}}\
         #{id}.compact>.body>.stage-col{{grid-row:2}}\
         #{id}>.body>.stage-col>.frame{{position:relative;flex:1;min-width:0;\
         min-height:0;border-radius:var(--radius,6px);overflow:hidden;\
         border:1px solid var(--border,rgba(128,128,128,.3))}}\
         #{id}>.body>.stage-col>.frame>canvas{{position:absolute;inset:0;\
         width:100%;height:100%;display:block}}\
         #{id}>.body>.stage-col>.frame>.scroller{{position:absolute;inset:0;\
         overflow:auto;scrollbar-width:none;overscroll-behavior:auto;\
         direction:ltr;cursor:grab;touch-action:pan-x pan-y}}\
         #{id}>.body>.stage-col>.frame>.scroller::-webkit-scrollbar{{display:none}}\
         #{id}>.body>.stage-col>.frame>.scroller>.spacer{{pointer-events:none}}\
         #{id}>.body>.stage-col>.legend{{display:flex;flex-wrap:wrap;gap:9px;\
         align-items:center;font-size:10px;line-height:1.2;opacity:.82;\
         padding:1px 2px;flex:none;touch-action:pan-x pan-y}}\
         #{id}.mask-only>.body>.stage-col>.legend{{display:none}}\
         #{id}>.body>.stage-col>.legend>span{{display:inline-flex;\
         align-items:center;gap:4px;white-space:nowrap}}\
         #{id}>.body>.stage-col>.legend svg{{width:12px;height:12px;flex:none}}\
         #{id}>.body>.stage-col>.legend .sw{{display:inline-block;width:12px;height:7px}}\
         #{id}>.body>.stage-col>.legend .sw-hard{{border-left:2px solid currentColor;\
         border-right:2px solid currentColor;background:rgba(148,163,184,.2)}}\
         #{id}>.body>.stage-col>.legend .sw-nbr{{border-bottom:1.5px dashed #eab308;height:2px}}\
         #{id}>.body>.stage-col>.legend .sw-unord{{border:1.3px dashed currentColor}}\
         #{id}>.body>.stage-col>.legend .sw-sym{{border-top:1.5px dashed #3b82f6;height:2px}}\
         #{id}>.body>.stage-col>.inspector{{flex:none;height:102px;overflow-y:auto;\
         padding:7px 10px;box-sizing:border-box;border-radius:var(--radius,6px);\
         border:1px solid var(--border,rgba(128,128,128,.3));\
         background:var(--card,rgba(128,128,128,.08));font-size:11.5px;line-height:1.38;\
         touch-action:pan-y}}\
         #{id}.mask-only>.body>.stage-col>.inspector{{height:84px}}\
         #{id}.no-inspector>.body>.stage-col>.inspector{{display:none}}\
         #{id}>.body>.stage-col>.inspector>.head{{display:flex;gap:6px;\
         align-items:center;flex-wrap:wrap;margin-bottom:4px}}\
         #{id}>.body>.stage-col>.inspector>.head>.title{{font-weight:600}}\
         #{id}>.body>.stage-col>.inspector>.head>.tag{{padding:1px 5px;\
         border-radius:4px;font-size:10px;font-weight:600;\
         font-family:var(--font-mono,ui-monospace,monospace);\
         background:var(--secondary,rgba(128,128,128,.2))}}\
         #{id}>.body>.stage-col>.inspector>.head>.loc{{margin-left:auto;\
         font-family:var(--font-mono,ui-monospace,monospace);font-size:10.5px;opacity:.7}}\
         #{id}>.body>.stage-col>.inspector>.head>.unpin{{appearance:none;\
         border:1px solid var(--border,rgba(128,128,128,.35));\
         background:transparent;color:inherit;border-radius:4px;\
         padding:1px 6px;font-size:10.5px;cursor:pointer}}\
         #{id}>.body>.stage-col>.inspector>.cols{{display:grid;\
         grid-template-columns:1.15fr 1fr;gap:12px;font-size:11px}}\
         #{id}.compact>.body>.stage-col>.inspector>.cols{{grid-template-columns:1fr;gap:4px}}\
         #{id}>.body>.stage-col>.inspector .col-k{{font-size:9.5px;\
         text-transform:uppercase;letter-spacing:.06em;opacity:.65;margin-bottom:2px}}\
         #{id}>.body>.stage-col>.inspector .cols ul{{margin:0;padding-left:14px}}\
         #{id}>.body>.stage-col>.inspector .cols li{{margin:1px 0;opacity:.92}}\
         #{id}>.body>.stage-col>.inspector code{{font:10.5px var(--font-mono,ui-monospace,monospace);\
         background:var(--code-background,rgba(128,128,128,.2));padding:0 3px;border-radius:3px}}\
         #{id}>.body>.stage-col>.inspector>.desc{{opacity:.9}}\
         #{id}>.body>.stage-col>.inspector>.why{{margin-top:4px;padding:3px 7px;\
         border-left:2px solid var(--border,rgba(148,163,184,.55));opacity:.85;\
         font-style:italic}}\
         #{id}>.body>.stage-col>.inspector>.icon-key{{display:flex;flex-wrap:wrap;\
         gap:8px;align-items:center;margin:0 0 4px;font-size:10.5px;opacity:.92}}\
         #{id}>.body>.stage-col>.inspector>.icon-key>span{{display:inline-flex;\
         align-items:center;gap:4px;white-space:nowrap;\
         font-family:var(--font-mono,ui-monospace,monospace)}}\
         #{id}>.body>.stage-col>.inspector>.icon-key svg{{width:13px;height:13px;flex:none}}\
         #{id}>.body>.stage-col>.inspector .net-chips{{display:inline-flex;gap:4px;\
         flex-wrap:wrap;align-items:center}}\
         #{id}>.body>.stage-col>.inspector .net-jump{{appearance:none;\
         font:10px/1.2 var(--font-mono,ui-monospace,monospace);padding:1.5px 5px;\
         border:1px solid var(--border,rgba(128,128,128,.35));border-radius:3px;\
         background:var(--code-background,rgba(128,128,128,.16));color:inherit;cursor:pointer}}\
         #{id}>.body>.stage-col>.inspector .net-jump:hover{{border-color:currentColor}}\
         #{id}>.body>.sidebar{{display:flex;flex-direction:column;min-width:0;\
         min-height:0;border-radius:var(--radius,6px);\
         border:1px solid var(--border,rgba(128,128,128,.3));\
         background:var(--card,rgba(128,128,128,.06));overflow:hidden;\
         grid-column:2;grid-row:1;touch-action:pan-x pan-y}}\
         #{id}.compact>.body>.sidebar{{flex-direction:row;align-items:center;\
         grid-column:1;grid-row:1;height:32px;padding:0 4px;gap:6px}}\
         #{id}>.body>.sidebar>.tabs{{display:flex;\
         border-bottom:1px solid var(--border,rgba(128,128,128,.3));flex:none}}\
         #{id}.compact:not(.no-tabs)>.body>.sidebar>.tabs{{display:inline-flex;border-bottom:0;\
         border-right:1px solid var(--border,rgba(128,128,128,.3));padding-right:6px;gap:2px}}\
         #{id}.no-tabs>.body>.sidebar>.tabs{{display:none}}\
         #{id}>.body>.sidebar>.tabs>button{{appearance:none;border:0;flex:1;\
         background:transparent;color:inherit;font:11px/1 var(--font-sans,system-ui,sans-serif);\
         padding:7px 4px;cursor:pointer;white-space:nowrap;touch-action:manipulation}}\
         #{id}>.body>.sidebar>.tabs>button.hidden{{display:none}}\
         #{id}.compact>.body>.sidebar>.tabs>button{{flex:0 0 auto;padding:4px 6px;border-radius:4px}}\
         #{id}>.body>.sidebar>.tabs>button:hover:not(.active){{background:var(--accent-surface,rgba(128,128,128,.18))}}\
         #{id}>.body>.sidebar>.tabs>button.active{{font-weight:600;\
         background:var(--primary,#3b82f6);color:var(--primary-foreground,#fff)}}\
         #{id}>.body>.sidebar>.panel{{flex:1;min-height:0;min-width:0;\
         overflow-y:auto;overflow-x:hidden;padding:4px;margin:0;list-style:none;\
         touch-action:pan-y}}\
         #{id}.compact>.body>.sidebar>.panel{{display:flex;flex-direction:row;\
         align-items:center;gap:4px;overflow-x:auto;overflow-y:hidden;\
         padding:0 2px;scrollbar-width:none;touch-action:pan-x}}\
         #{id}.compact>.body>.sidebar>.panel::-webkit-scrollbar{{display:none}}\
         #{id}>.body>.sidebar>.panel>li{{margin:0;flex:none}}\
         #{id}>.body>.sidebar>.panel>li.layer-group{{font-size:10px;font-weight:600;\
         opacity:.68;padding:6px 6px 2px;letter-spacing:.03em;white-space:nowrap;\
         overflow:hidden;text-overflow:ellipsis}}\
         #{id}>.body>.sidebar>.panel>li.layer-group:first-child{{padding-top:2px}}\
         #{id}>.body>.sidebar>.panel>li.layer-member>.layer-row{{padding-left:14px}}\
         #{id}.compact>.body>.sidebar>.panel>li.layer-group{{width:1px;height:14px;\
         padding:0;margin:0 3px;font-size:0;overflow:hidden;\
         background:var(--border,rgba(128,128,128,.35))}}\
         #{id}.compact>.body>.sidebar>.panel>li.layer-group:first-child{{display:none}}\
         #{id}.compact>.body>.sidebar>.panel>li.layer-member>.layer-row{{padding:0 3px}}\
         #{id}>.body>.sidebar>.panel .row-btn{{display:flex;align-items:center;\
         gap:6px;width:100%;height:24px;box-sizing:border-box;padding:0 6px;\
         border:0;border-left:2.5px solid transparent;border-radius:4px;\
         background:transparent;color:inherit;\
         font:11.5px/1 var(--font-sans,system-ui,sans-serif);text-align:left;\
         cursor:pointer;white-space:nowrap;overflow:hidden}}\
         #{id}.compact>.body>.sidebar>.panel .row-btn{{width:auto;height:22px;\
         padding:0 6px;border:1px solid var(--border,rgba(128,128,128,.25));\
         border-left-width:2.5px}}\
         #{id}.compact>.body>.sidebar>.panel .row-btn.stmt-btn{{padding:0 5px;gap:0}}\
         #{id}.compact>.body>.sidebar>.panel .row-btn.stmt-btn .pill{{background:transparent;padding:0}}\
         #{id}.compact>.body>.sidebar>.panel .row-btn.stmt-btn .main-lbl{{display:none}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-pmos{{border-left-color:#f472b6}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-nmos{{border-left-color:#60a5fa}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-cap{{border-left-color:#2dd4bf}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-res{{border-left-color:#fb923c}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-cell{{border-left-color:#818cf8}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-sym{{border-left-color:#93c5fd}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-rule{{border-left-color:#fbbf24}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-cut{{border-left-color:#c4b5fd}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-bnd{{border-left-color:#6ee7b7}}\
         #{id}>.body>.sidebar>.panel .row-btn.acc-warn{{border-left-color:#f97316}}\
         #{id}>.body>.sidebar>.panel .row-btn:hover{{background:var(--accent-surface,rgba(128,128,128,.18))}}\
         #{id}>.body>.sidebar>.panel .row-btn.pinned{{background:var(--accent-surface,rgba(128,128,128,.28));\
         box-shadow:inset 0 0 0 1px var(--ring,#60a5fa)}}\
         #{id}>.body>.sidebar>.panel .row-btn:focus-visible{{outline:2px solid var(--ring,#60a5fa);\
         outline-offset:-2px}}\
         #{id}>.body>.sidebar>.panel .layer-row{{position:relative;display:flex;\
         align-items:center;gap:6px;height:22px;box-sizing:border-box;padding:0 6px;\
         border-radius:4px;cursor:pointer;user-select:none;white-space:nowrap}}\
         #{id}.compact>.body>.sidebar>.panel .layer-row{{padding:0 3px;gap:0}}\
         #{id}>.body>.sidebar>.panel .layer-row:hover{{background:var(--accent-surface,rgba(128,128,128,.18))}}\
         #{id}>.body>.sidebar>.panel .layer-row:has(:focus-visible){{outline:2px solid \
         var(--ring,#60a5fa);outline-offset:-2px}}\
         #{id}>.body>.sidebar>.panel .layer-row input{{position:absolute;opacity:0;\
         width:0;height:0;margin:0;pointer-events:none}}\
         #{id}>.body>.sidebar>.panel .layer-row input:focus-visible+.swatch{{outline:2px solid \
         var(--ring,#60a5fa);outline-offset:1px}}\
         #{id}>.body>.sidebar>.panel .swatch{{position:relative;display:inline-block;\
         width:22px;height:14px;flex:none;border-radius:2px;overflow:hidden;\
         box-shadow:0 0 0 1px var(--border,rgba(128,128,128,.3))}}\
         #{id}>.body>.sidebar>.panel .swatch>svg{{display:block;width:100%;height:100%}}\
         #{id}>.body>.sidebar>.panel .swatch .slash{{display:none}}\
         #{id}>.body>.sidebar>.panel .layer-row.hidden .swatch .pattern{{opacity:.35;\
         filter:grayscale(.35)}}\
         #{id}>.body>.sidebar>.panel .layer-row.hidden .swatch .slash{{display:inline}}\
         #{id}>.body>.sidebar>.panel .layer-row.hidden .name{{opacity:.45;\
         text-decoration:line-through}}\
         #{id}>.body>.sidebar>.panel .layer-row.empty{{cursor:default;opacity:.52}}\
         #{id}>.body>.sidebar>.panel .layer-row.empty:hover{{background:transparent}}\
         #{id}>.body>.sidebar>.panel .layer-row .empty-tag{{margin-left:auto;\
         font-size:9.5px;font-style:italic;opacity:.78;padding:0 4px;\
         border-radius:3px;border:1px solid var(--border,rgba(128,128,128,.35))}}\
         #{id}.compact>.body>.sidebar>.panel .layer-row .empty-tag{{display:none}}\
         #{id}.compact>.body>.sidebar>.panel .layer-row .name{{display:none}}\
         #{id}>.body>.sidebar>.panel .dot{{width:8px;height:8px;border-radius:50%;flex:none}}\
         #{id}>.body>.sidebar>.panel .pill{{font-size:9.5px;font-weight:700;\
         padding:1px 4px;border-radius:3px;flex:none;\
         background:var(--secondary,rgba(128,128,128,.22))}}\
         #{id}>.body>.sidebar>.panel .sub{{margin-left:auto;font-size:10.5px;\
         opacity:.65;overflow:hidden;text-overflow:ellipsis}}\
         #{id}.compact>.body>.sidebar>.panel .sub{{display:none}}\
         #{id}>.body>.sidebar>.panel .main-lbl{{overflow:hidden;text-overflow:ellipsis}}"
    );
    let legend_html = concat!(
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"currentColor\"/></svg>anchored</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/><path d=\"M6 2.6 A3.4 3.4 0 0 0 6 9.4 Z\" fill=\"currentColor\"/></svg>slot</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><circle cx=\"6\" cy=\"6\" r=\"3.4\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.2\"/></svg>free</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>via</span>",
        "<span><svg viewBox=\"0 0 12 12\" aria-hidden=\"true\"><rect x=\"2.2\" y=\"2.2\" width=\"7.6\" height=\"7.6\" rx=\"1\" fill=\"rgba(128,128,128,.12)\" stroke=\"currentColor\" stroke-width=\"1.2\" stroke-dasharray=\"2 1.2\"/><circle cx=\"6\" cy=\"6\" r=\"1.2\" fill=\"currentColor\"/></svg>free via</span>",
        "<span><i class=\"sw sw-hard\"></i>hard wall</span>",
        "<span><i class=\"sw sw-nbr\"></i>coupled free</span>",
        "<span><i class=\"sw sw-unord\"></i>unordered</span>",
        "<span><i class=\"sw sw-sym\"></i>symmetry</span>",
        "<span>· 1-cut / ·· 2×X / : 2×Y</span>"
    );
    let script = gds_html::compose_script(SCRIPT);
    html! {
        div id=(id) class="layout-view" {
            style { (PreEscaped(&style)) }
            div.bar {
                div.seg.mode {
                    button.mode-logical.active type="button" data-mode="logical" { "Logical" }
                    button.mode-prop type="button" data-mode="prop" { "Proportional" }
                    button.mode-mask type="button" data-mode="mask" { "Mask" }
                }
                div.seg.zoom {
                    button.zoom-out type="button" title="Zoom out" aria-label="Zoom out" {
                        "\u{2212}"
                    }
                    button.fit type="button" title="Fit to view" { "Fit" }
                    button.zoom-in type="button" title="Zoom in" aria-label="Zoom in" {
                        "+"
                    }
                }
                div.meta {
                    span.badge.title-badge {}
                    span.readout {}
                }
            }
            div.body {
                div.stage-col {
                    div.frame {
                        canvas {}
                        div.scroller {
                            div.spacer {}
                        }
                    }
                    div.legend { (PreEscaped(legend_html)) }
                    div.inspector {}
                }
                div.sidebar {
                    div.tabs role="tablist" {
                        button.tab.active type="button" role="tab" data-tab="layers" { "Layers" }
                        button.tab type="button" role="tab" data-tab="devices" { "Devices" }
                        button.tab type="button" role="tab" data-tab="nets" { "Nets" }
                        button.tab type="button" role="tab" data-tab="statements" { "Stmts" }
                    }
                    ul.panel {}
                }
                div.swatch-tip role="tooltip" aria-hidden="true" {}
            }
            script type="application/json" { (PreEscaped(json)) }
            script { (PreEscaped(&script)) }
        }
    }
    .into_string()
}

/// Wraps `fragment` in a standalone HTML5 page.
#[must_use]
pub fn page(title: &str, fragment: &str) -> String {
    gds_html::page(title, fragment)
}
