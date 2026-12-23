// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The heights at which frames side by side stand: what `align` and the
//! alignment links name, checked against the frames as declared, and each
//! anchor's height in its frame as placed.

use ledare_literals::quoted;
use physical_interface::format_quarter_nm;
use placed::{Align, AlignLink};

use super::anchors::{AnchorFrame, ResolvedAnchor};
use super::{
    DeclaredAlignAnchor, DeclaredAlignLink, Frame, Given, Native, Placement, Placing, refused,
};
use crate::declarations::{Half, Instances};
use crate::stacking;
use crate::text::Value;

/// The rows that `align` names, one of each frame, left to right, or none
/// where it is "top" or "bottom" (native.py's `_named`).
fn named_rows(frames: &[Frame], align: &Value) -> Placing<Vec<String>> {
    if matches!(align.str(), Some("top" | "bottom")) {
        return Ok(Vec::new());
    }
    let takes = "frames are aligned at their top rows' tops, \"top\", at their bottom rows' \
                 bottoms, \"bottom\", or at the rails of named rows, one in each frame, left \
                 to right (align=(\"ground\", \"rz\"))";
    let shown = align.repr();
    let Value::Tuple(items) = align else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    let Some(names) = items
        .iter()
        .map(|v| v.str().map(str::to_string))
        .collect::<Option<Vec<String>>>()
    else {
        return refused(format!("place_frames align={shown}: {takes}"));
    };
    if names.len() != frames.len() {
        return refused(format!(
            "place_frames align={shown} names {} rows for {} frames: {takes}",
            names.len(),
            frames.len()
        ));
    }
    for (name, f) in names.iter().zip(frames) {
        let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
        if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
            let listed: Vec<String> = rows
                .iter()
                .map(|r| match r {
                    Value::Str(s) => s.clone(),
                    other => other.repr(),
                })
                .collect();
            return refused(format!(
                "place_frames align={shown}: frame {} has no row {} (its rows are {}): {takes}",
                quoted(&f.name),
                quoted(name),
                listed.join(", ")
            ));
        }
    }
    Ok(names)
}

/// Why the anchors of two frames, each a frame's name and its anchor as the
/// frame is placed alone, can't stand level on `grid`: every shape stands on
/// it, and so every frame moves by whole steps, which keep an anchor that
/// stands between two grid points between them. Each that does is named, with
/// what puts it there and what would move it.
fn unlevel(grid: i64, anchors: [(&str, &ResolvedAnchor); 2]) -> String {
    let step = 4 * i128::from(grid);
    let named = anchors.map(|(frame, anchor)| {
        format!(
            "{} of frame {} (y = {} in it)",
            anchor.detail,
            quoted(frame),
            format_quarter_nm(anchor.quarter_y)
        )
    });
    let off: Vec<String> = anchors
        .iter()
        .filter_map(|(_, anchor)| {
            let past = anchor.quarter_y.rem_euclid(step);
            let by = match past.min(step - past) {
                0 => return None,
                by if 2 * by == step => "half a grid step".to_string(),
                by => format_quarter_nm(by),
            };
            let why = if anchor.why.is_empty() {
                "its own layout puts it there"
            } else {
                &anchor.why
            };
            Some(format!("{} stands {by} off it, since {why}", anchor.detail))
        })
        .collect();
    // A subcell's axis on the grid may be as far off it too, by a gap that the
    // subcell pins, where the other is half a step off.
    let both = anchors.iter().enumerate().find_map(|(k, (_, anchor))| {
        let other = anchors[1 - k].1.quarter_y.rem_euclid(step);
        let on = anchor.subcell && anchor.quarter_y.rem_euclid(step) == 0;
        (on && 2 * other == step).then(|| {
            format!(
                "; or, where {} halves a gap, pin that gap in the subcell's layout with \
                 `exact_gap`, a grid step wider than it is drawn, which stands both lines half a \
                 grid step off the grid",
                anchor.detail
            )
        })
    });
    format!(
        "{} and {} can't stand level: every shape stands on the {grid} nm grid, and {}{}",
        named[0],
        named[1],
        off.join("; and "),
        both.unwrap_or_default()
    )
}

fn validate_align_anchor(
    frames: &[Frame],
    f_idx: usize,
    anchor: &DeclaredAlignAnchor,
    nested: bool,
) -> Placing<()> {
    let f = &frames[f_idx];
    let frame_instances = |frame: &Frame| -> Vec<String> {
        frame
            .rows
            .iter()
            .filter_map(|r| match r {
                Native::Instances(i) => Some(i.names()),
                _ => None,
            })
            .flatten()
            .collect()
    };
    match anchor {
        DeclaredAlignAnchor::Top | DeclaredAlignAnchor::Bottom => Ok(()),
        DeclaredAlignAnchor::Row(name) => {
            let rows: Vec<Value> = f.rows.iter().map(Native::name_value).collect();
            if !rows.iter().any(|r| r.str() == Some(name.as_str())) {
                let listed: Vec<String> = rows
                    .iter()
                    .map(|r| match r {
                        Value::Str(s) => s.clone(),
                        other => other.repr(),
                    })
                    .collect();
                return refused(format!(
                    "place_frames align_links: frame {} has no row {} (its rows are {})",
                    quoted(&f.name),
                    quoted(name),
                    listed.join(", ")
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::Landmark { instance, .. }
        | DeclaredAlignAnchor::Site { instance, .. } => {
            let own_instances = frame_instances(f);
            if !own_instances.iter().any(|n| n == instance) {
                if let Some(other) = frames
                    .iter()
                    .find(|other| frame_instances(other).iter().any(|n| n == instance))
                {
                    return refused(format!(
                        "place_frames align_links: instance {} belongs to frame {}, not frame {}",
                        quoted(instance),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} places no instance {}",
                    quoted(&f.name),
                    quoted(instance)
                ));
            }
            Ok(())
        }
        DeclaredAlignAnchor::ContactSet { pins, parts } => {
            fn find_cells<'a>(frame: &'a Frame, row_name: &str) -> Option<&'a Instances> {
                frame.rows.iter().find_map(|r| match r {
                    Native::Instances(cells) if cells.name.str() == Some(row_name) => Some(cells),
                    _ => None,
                })
            }
            let Some(cells) = find_cells(f, pins.row.as_str()) else {
                if let Some(other) = frames
                    .iter()
                    .find(|other| find_cells(other, pins.row.as_str()).is_some())
                {
                    return refused(format!(
                        "place_frames align_links: row {} belongs to frame {}, not frame {}",
                        quoted(&pins.row),
                        quoted(&other.name),
                        quoted(&f.name)
                    ));
                }
                return refused(format!(
                    "place_frames align_links: frame {} has no row of cells {}",
                    quoted(&f.name),
                    quoted(&pins.row)
                ));
            };
            if pins.half != Half::Whole && cells.right.is_none() {
                return refused(format!(
                    "place_frames align_links: row {} in frame {} has no axis, and so no halves",
                    quoted(&pins.row),
                    quoted(&f.name),
                ));
            }
            if !parts.is_empty() {
                if pins.half == Half::Whole {
                    return refused(format!(
                        "place_frames align_links: `inner`/`outer` on row {} requires a half \
                         (`left(...)` or `right(...)`)",
                        quoted(&pins.row),
                    ));
                }
                for part in parts {
                    if part.count == 0 {
                        return refused(format!(
                            "place_frames align_links: `{}` count must be non-zero",
                            part.word()
                        ));
                    }
                }
            }
            Ok(())
        }
        DeclaredAlignAnchor::MidlinePair(first, second) => {
            if nested {
                return refused(
                    "place_frames align_links: nested midlines are not supported; pass two \
                     conductors directly",
                );
            }
            validate_align_anchor(frames, f_idx, first, true)?;
            validate_align_anchor(frames, f_idx, second, true)
        }
    }
}

/// Validate `links` for `frames`: `n - 1` links covering frames `1..n` once
/// each and forming a spanning tree rooted at frame `0`, with every named row
/// or instance present in its frame, returned in topological order (parent
/// before child).
fn validate_align_links(
    frames: &[Frame],
    links: &[DeclaredAlignLink],
) -> Placing<Vec<DeclaredAlignLink>> {
    if links.len() + 1 != frames.len() {
        return refused(format!(
            "place_frames align_links needs {} links for {} frames, not {}",
            frames.len() - 1,
            frames.len(),
            links.len()
        ));
    }
    let mut by_frame: Vec<Option<DeclaredAlignLink>> = vec![None; frames.len()];
    for link in links {
        if link.frame == 0
            || link.frame >= frames.len()
            || link.reference >= frames.len()
            || link.reference == link.frame
        {
            return refused(format!(
                "place_frames align_links links frame {} to frame {}: expected distinct frames in \
                 0..{} with frame >= 1",
                link.frame,
                link.reference,
                frames.len()
            ));
        }
        if by_frame[link.frame].is_some() {
            return refused(format!(
                "place_frames align_links links frame {} ({}) more than once",
                link.frame,
                quoted(&frames[link.frame].name)
            ));
        }
        validate_align_anchor(frames, link.frame, &link.anchor, false)?;
        validate_align_anchor(frames, link.reference, &link.ref_anchor, false)?;
        by_frame[link.frame] = Some(link.clone());
    }
    let mut children: Vec<Vec<usize>> = vec![Vec::new(); frames.len()];
    for (frame, link) in by_frame.iter().enumerate().skip(1) {
        let link = link.as_ref().expect("every frame 1..n linked");
        children[link.reference].push(frame);
    }
    let mut ordered = Vec::with_capacity(links.len());
    let mut queue = std::collections::VecDeque::from([0usize]);
    while let Some(parent) = queue.pop_front() {
        for &child in &children[parent] {
            ordered.push(by_frame[child].clone().expect("child linked"));
            queue.push_back(child);
        }
    }
    if ordered.len() != links.len() {
        return refused(
            "place_frames align_links forms a cycle instead of a tree rooted at frame 0",
        );
    }
    Ok(ordered)
}

/// How frames side by side align, as their call declares it: at links, a
/// tree of them, parents first; at one named row of each frame, left to
/// right; or at their top or their bottom rows.
pub(super) enum Alignment {
    Links(Vec<DeclaredAlignLink>),
    Named(Vec<String>),
    Top,
    Bottom,
}

impl Alignment {
    /// The alignment that `align`, or in its place `links`, gives `frames`,
    /// checked against them.
    pub(super) fn of(
        frames: &[Frame],
        align: &Value,
        links: &[DeclaredAlignLink],
    ) -> Placing<Alignment> {
        if !links.is_empty() {
            if !matches!(align, Value::None) {
                return refused("place_frames: specify either align or align_links, not both");
            }
            return Ok(Alignment::Links(validate_align_links(frames, links)?));
        }
        let named = named_rows(frames, align)?;
        Ok(if !named.is_empty() {
            Alignment::Named(named)
        } else if align.str() == Some("bottom") {
            Alignment::Bottom
        } else {
            Alignment::Top
        })
    }
}

/// How far up each frame moves to stand aligned.
pub(super) enum Heights {
    /// By its links, each frame's.
    Linked(Vec<i64>),
    /// Each frame's named row's line, in quarter-nm, as the frame is placed
    /// alone, which stand level with the first's.
    Named(Vec<i128>),
    Top,
    Bottom,
}

impl Heights {
    /// Of the frames as placed alone, `placed`, how far frame `k` moves up.
    pub(super) fn up(&self, placed: &[Placement], k: usize) -> Placing<i64> {
        let (first, native) = (&placed[0].rows, &placed[k].rows);
        Ok(match self {
            Heights::Linked(dy) => dy[k],
            Heights::Named(quarter) => stacking::reached((quarter[0] - quarter[k]) / 4, "a frame")?,
            Heights::Bottom => {
                first[first.len() - 1].envelope.y0 - native[native.len() - 1].envelope.y0
            }
            Heights::Top => first[0].envelope.y1 - native[0].envelope.y1,
        })
    }
}

/// The heights at which `alignment`, of the call's `align`, stands `frames`,
/// placed alone as `placed`, and the alignment as the placement gives it.
pub(super) fn heights(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    alignment: &Alignment,
    align: &Value,
) -> Placing<(Heights, Align)> {
    Ok(match alignment {
        Alignment::Links(links) => {
            let (up, resolved) = linked_heights(given, frames, placed, links)?;
            (Heights::Linked(up), Align::Links(resolved))
        }
        Alignment::Named(named) => (
            Heights::Named(named_anchors(given, frames, placed, named, align)?),
            Align::Named(named.clone()),
        ),
        Alignment::Top => (Heights::Top, Align::Top),
        Alignment::Bottom => (Heights::Bottom, Align::Bottom),
    })
}

/// The two anchors of `link` in the frames as placed, `placed`: its frame's
/// and its reference's.
fn link_ends(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    link: &DeclaredAlignLink,
) -> Placing<(ResolvedAnchor, ResolvedAnchor)> {
    let frame = |k: usize| AnchorFrame {
        given,
        frame: &frames[k],
        native: &placed[k],
        context: "place_frames",
    };
    Ok((
        frame(link.frame).resolve(&link.anchor)?,
        frame(link.reference).resolve(&link.ref_anchor)?,
    ))
}

/// How far up each of `frames`, placed alone as `placed`, moves for its
/// anchor of `links`, parents first, to stand level with its reference's,
/// refused where the grid holds no such height; and the links' rows.
fn linked_heights(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    links: &[DeclaredAlignLink],
) -> Placing<(Vec<i64>, Vec<AlignLink>)> {
    let tech = given.tech;
    let step_quarter = 4 * i128::from(tech.grid());
    let mut dy_by_frame = vec![0i64; placed.len()];
    let mut resolved_links: Vec<AlignLink> = Vec::with_capacity(links.len());
    for link in links {
        let (own, target) = link_ends(given, frames, placed, link)?;
        let target_quarter = target.quarter_y + 4 * i128::from(dy_by_frame[link.reference]);
        let diff = target_quarter - own.quarter_y;
        if !(own.is_edge && target.is_edge) && diff.rem_euclid(step_quarter) != 0 {
            if let (Some(tall), Some(target_tall)) = (own.rail, target.rail) {
                return refused(format!(
                    "place_frames: frame {}'s rail and frame {}'s rail can't stand level on \
                     the {} nm grid, the rails being {} and {} tall: make a tap row's a grid \
                     step taller or shorter (rail_width)",
                    quoted(&frames[link.reference].name),
                    quoted(&frames[link.frame].name),
                    tech.grid(),
                    format_args!("{}'s {target_tall} nm", target.row),
                    format_args!("{}'s {tall} nm", own.row),
                ));
            }
            return refused(format!(
                "place_frames: {}",
                unlevel(
                    tech.grid(),
                    [
                        (&frames[link.reference].name, &target),
                        (&frames[link.frame].name, &own),
                    ],
                )
            ));
        }
        dy_by_frame[link.frame] = stacking::reached(diff / 4, "a frame")?;
        resolved_links.push(AlignLink {
            frame: link.frame,
            reference: link.reference,
            row: own.row,
            ref_row: target.row,
        });
    }
    Ok((dy_by_frame, resolved_links))
}

/// Refuse the frames as placed side by side, `moved`, where the anchors of a
/// link of `alignment` don't stand level once every frame has moved.
pub(super) fn check_links_level(
    given: &Given<'_>,
    frames: &[Frame],
    moved: &[Placement],
    alignment: &Alignment,
) -> Placing<()> {
    let Alignment::Links(links) = alignment else {
        return Ok(());
    };
    for link in links {
        let (own_after, target_after) = link_ends(given, frames, moved, link)?;
        if own_after.quarter_y != target_after.quarter_y {
            return refused(format!(
                "place_frames: alignment verification failed between frame {}'s {} (at y = {}) \
                 and frame {}'s {} (at y = {})",
                quoted(&frames[link.reference].name),
                target_after.detail,
                format_quarter_nm(target_after.quarter_y),
                quoted(&frames[link.frame].name),
                own_after.detail,
                format_quarter_nm(own_after.quarter_y),
            ));
        }
    }
    Ok(())
}

/// Vertical anchor coordinate in quarter-nm of each frame's named row, as
/// placed alone, left to right.
fn named_anchors(
    given: &Given<'_>,
    frames: &[Frame],
    placed: &[Placement],
    named: &[String],
    align: &Value,
) -> Placing<Vec<i128>> {
    let context = format!("place_frames align={}", align.repr());
    let mut anchors = Vec::with_capacity(named.len());
    for ((name, f), native) in named.iter().zip(frames).zip(placed) {
        let frame = AnchorFrame {
            given,
            frame: f,
            native,
            context: &context,
        };
        anchors.push(frame.resolve(&DeclaredAlignAnchor::Row(name.clone()))?);
    }
    let step = 4 * i128::from(given.tech.grid());
    // Each rail's height, where every anchor is a rail's.
    let rails: Option<Vec<String>> = (anchors.iter())
        .map(|a| Some(format!("{}'s {} nm", a.row, a.rail?)))
        .collect();
    if let Some((k, bad)) = anchors
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, a)| (a.quarter_y - anchors[0].quarter_y).rem_euclid(step) != 0)
    {
        if let Some(heights) = rails {
            return refused(format!(
                "{context}: the rails' middles can't stand level on the {} nm grid, the rails \
                 being {} tall: make a tap row's a grid step taller or shorter (rail_width)",
                given.tech.grid(),
                heights.join(", ")
            ));
        }
        return refused(format!(
            "{context}: {}",
            unlevel(
                given.tech.grid(),
                [(&frames[0].name, &anchors[0]), (&frames[k].name, bad)],
            )
        ));
    }
    Ok(anchors.into_iter().map(|a| a.quarter_y).collect())
}

#[cfg(test)]
#[path = "alignment_tests.rs"]
mod tests;
