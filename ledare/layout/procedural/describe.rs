//! A script's outputs as text, a line each, which the fixtures' golden
//! file holds (proposals/done/procedural_layouts.md, "The crate and its
//! program"): each row's declaration as the code that makes it, with its
//! source, and the frame's gaps; each statement that the rows draw by; each
//! placed row and each of the rows' pins; and the `Expanded`, as its text's
//! writer writes it (`expanded_text`), with each name's place.

use std::fmt::Write;

use placement_rust_proto::ledare::rows::StatedGap;
use placement_rust_proto::ledare::rows::stated_gap::Gap;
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
    }
    out.push_str("rows' statements:\n");
    for statement in &outputs.statements.statements {
        let _ = writeln!(out, "  {}", expanded_text::statement_text(statement));
    }
    out.push_str("rows:\n");
    for row in &outputs.rows.rows {
        let _ = writeln!(
            out,
            "  row {:?} offset {} envelope {}",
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
