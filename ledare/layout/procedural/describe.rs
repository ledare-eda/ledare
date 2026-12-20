// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A script's outputs as text, a line each, which the fixtures' golden
//! file holds (proposals/done/procedural_layouts.md, "The crate and its
//! program"): each row's declaration as the code that makes it, with its
//! source, each frame's gaps, the gaps between frames and their alignment,
//! the meets and the line-ups between rows of cells, a line-up's moved set
//! first, and the groups of their instances whose fill exclusions merge;
//! each statement that the rows draw by; each placed
//! frame, each placed row with its frame, and each of the rows' pins; and
//! the `Expanded`, as its text's
//! writer writes it (`expanded_text`), with each name's place.

use std::fmt::Write;

use placement_rust_proto::ledare::rows::pin_set::Half;
use placement_rust_proto::ledare::rows::stated_gap::Gap;
use placement_rust_proto::ledare::rows::{PinSet, StatedGap};
use rows::messages::{native_of, value_of};

use crate::host::Outputs;

/// A gap as stated, as `place_rows`' gaps write it: a pinned gap's nm, or
/// `at_least(nm)`.
fn gap_text(gap: &StatedGap) -> String {
    match &gap.gap {
        Some(Gap::Nm(nm)) => nm.to_string(),
        Some(Gap::AtLeast(nm)) => format!("at_least({nm})"),
        Some(Gap::Other(value)) => value_of(Some(value)).repr(),
        None => "unset".to_string(),
    }
}

/// A meet's or a line-up's set of pins, as a script writes it:
/// `contact_set(left("arrays"), "topp")` or
/// `contact_set("cells", "fb", only = ["X3.y"])`.
fn pins_text(pins: Option<&PinSet>) -> String {
    use placement_rust_proto::ledare::rows::pin_set::Filter;
    let pins = pins.cloned().unwrap_or_default();
    let row = match pins.half.as_known() {
        Some(Half::LEFT) => format!("left({:?})", pins.row),
        Some(Half::RIGHT) => format!("right({:?})", pins.row),
        _ => format!("{:?}", pins.row),
    };
    let filter = match &pins.filter {
        None => String::new(),
        Some(Filter::Only(list)) | Some(Filter::Without(list)) => {
            let keyword = if matches!(pins.filter, Some(Filter::Only(_))) {
                "only"
            } else {
                "without"
            };
            let items: Vec<String> = list
                .pins
                .iter()
                .map(|p| {
                    if p.site.is_empty() {
                        format!("{:?}", format!("{}.{}", p.device, p.terminal))
                    } else {
                        format!(
                            "site({:?}, {:?})",
                            format!("{}.{}", p.device, p.terminal),
                            p.site
                        )
                    }
                })
                .collect();
            format!(", {keyword} = [{}]", items.join(", "))
        }
        Some(Filter::OnlySites(list)) => {
            let items: Vec<String> = list.sites.iter().map(|s| format!("{s:?}")).collect();
            format!(", only_sites = [{}]", items.join(", "))
        }
        Some(Filter::WithoutSites(list)) => {
            let items: Vec<String> = list.sites.iter().map(|s| format!("{s:?}")).collect();
            format!(", without_sites = [{}]", items.join(", "))
        }
    };
    format!("contact_set({row}, {:?}{filter})", pins.net)
}

/// An `x0 y0 x1 y1` of a rectangle, in nm.
fn rect_text(rect: Option<&cell_rust_proto::ledare::Rect>) -> String {
    let rect = rect.cloned().unwrap_or_default();
    format!("{} {} {} {}", rect.x0, rect.y0, rect.x1, rect.y1)
}

/// `outputs` of a script of `text` in the file named `file`, as text.
pub fn describe(outputs: &Outputs, file: &str, text: &str) -> String {
    let mut out = String::from("declarations:\n");
    for frame in &outputs.declarations.frames {
        let _ = writeln!(out, "  frame {:?}", frame.name);
        for row in &frame.rows {
            let native = native_of(row);
            let _ = writeln!(
                out,
                "    {} at {}",
                native.code(),
                native.source().unwrap_or("nowhere")
            );
        }
        if !frame.gaps.is_empty() {
            let gaps: Vec<String> = frame.gaps.iter().map(gap_text).collect();
            let _ = writeln!(out, "    gaps {}", gaps.join(", "));
        }
        if !frame.images.is_empty() {
            let row_name = |i: u32| -> String {
                frame
                    .rows
                    .get(i as usize)
                    .and_then(|r| native_of(r).name_value().str().map(str::to_string))
                    .unwrap_or_else(|| format!("#{i}"))
            };
            let pairs: Vec<String> = frame
                .images
                .iter()
                .map(|image| {
                    let kind = if image.across {
                        "half_turn"
                    } else {
                        "mirror_y"
                    };
                    format!("({}, {}, {kind})", row_name(image.a), row_name(image.b))
                })
                .collect();
            let _ = writeln!(out, "    images {}", pairs.join(", "));
        }
    }
    if !outputs.declarations.gaps.is_empty() {
        let gaps: Vec<String> = outputs.declarations.gaps.iter().map(gap_text).collect();
        let _ = writeln!(out, "  gaps between frames {}", gaps.join(", "));
    }
    if let Some(align) = outputs.declarations.align.as_option() {
        let _ = writeln!(out, "  align {}", value_of(Some(align)).repr());
    }
    for meet in &outputs.declarations.meets {
        let _ = writeln!(
            out,
            "  meet {} above {} at {}",
            pins_text(meet.a.as_option()),
            pins_text(meet.b.as_option()),
            meet.source.as_deref().unwrap_or("nowhere")
        );
    }
    for line_up in &outputs.declarations.line_ups {
        let _ = writeln!(
            out,
            "  line_up {} by {} at {}",
            pins_text(line_up.b.as_option()),
            pins_text(line_up.a.as_option()),
            line_up.source.as_deref().unwrap_or("nowhere")
        );
    }
    for group in &outputs.declarations.fill_groups {
        let target = match (group.instances.is_empty(), group.rows.is_empty()) {
            (_, true) => group.instances.join(", "),
            (true, false) => format!("rows {}", group.rows.join(", ")),
            (false, false) => format!(
                "{}; rows {}",
                group.instances.join(", "),
                group.rows.join(", ")
            ),
        };
        let _ = writeln!(out, "  fill group {target}");
    }
    out.push_str("rows' statements:\n");
    for statement in &outputs.statements.statements {
        let _ = writeln!(out, "  {}", expanded_text::statement_text(statement));
    }
    out.push_str("rows:\n");
    for frame in &outputs.rows.frames {
        let _ = writeln!(
            out,
            "  frame {:?} offset {} envelope {}",
            frame.name,
            frame.offset,
            rect_text(frame.envelope.as_option())
        );
    }
    for row in &outputs.rows.rows {
        let framed = if row.frame.is_empty() {
            String::new()
        } else {
            format!(" in {:?}", row.frame)
        };
        let _ = writeln!(
            out,
            "  row {:?}{framed} offset {} envelope {}",
            row.name,
            row.offset,
            rect_text(row.envelope.as_option())
        );
    }
    out.push_str("pins:\n");
    for pin in &outputs.rows.pins {
        let shape = pin.shape.as_option().cloned().unwrap_or_default();
        let _ = writeln!(
            out,
            "  {} {} on {} at {}",
            pin.name,
            shape.net,
            shape.layer,
            rect_text(shape.rect.as_option())
        );
    }
    out.push_str(&expanded_text::describe(&outputs.expanded, file, text));
    out
}
