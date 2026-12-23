// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The track edits: a track moved within its list, two neighbouring tracks
//! merged into one, and a track split into two (stick_format.md, "Editing
//! tracks"). They are what a designer's search for a better order of a
//! frame's tracks proposes (proposals/done/stick_blocks.md, step 6b), and what an
//! editor offers where its user drags a track.
//!
//! An edit is one operation on the text. [`apply`] makes it on a
//! [`Document`] and checks what the text alone shows: the tracks that it
//! names, their list, its order of a merged track's wires, and the
//! references to a track that it changes, each rewritten where its meaning is
//! kept and refused where it isn't. What needs a variant, [`edit`] checks in
//! each: a merge's two tracks' wires as the written order stands them there,
//! and the edited document, which passes `resolve` in every variant that the
//! document passed, and leaves no point without an image that it paired. An
//! edit of a track that has another track as its image under a symmetry
//! statement is refused so, and the caller makes it with its image's edit as
//! one sequence, which [`edit`] checks whole (decisions/routing.md,
//! "A track edit is one operation on the text, ...", and "A merge's wires
//! stand in the order that its caller gives, ...").

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use formulas::Diagnostic;

use crate::checks::Index;
use crate::document::kinds::Kind;
use crate::document::*;
use crate::evaluate::{evaluate, switches};
use crate::lists;
use crate::order;
use crate::print::print;
use crate::read::{self, read, read_shape};
use crate::report::VariantFacts;
use crate::resolve::{self, build, resolve};
use crate::variant::{Id, Listed, Unpaired, Variant};

#[cfg(test)]
#[path = "edit_tests.rs"]
mod tests;

/// One of two neighbouring tracks: the upper or the lower.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    /// The upper track.
    Upper,
    /// The lower track.
    Lower,
}

impl Which {
    /// Its word, as [`Edit::parse`] reads it.
    pub fn word(self) -> &'static str {
        match self {
            Which::Upper => "upper",
            Which::Lower => "lower",
        }
    }
}

/// Where a moved track stands: just above or just below another track of
/// its list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Just above the track of this label.
    Above(String),
    /// Just below the track of this label.
    Below(String),
}

/// A track edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// The track `track` moved to `to`, in its own list.
    Move {
        /// The track's label.
        track: String,
        /// Where it stands after the move.
        to: Place,
    },
    /// The tracks `upper` and `lower`, neighbours in one list, merged into
    /// one at the upper's place, with its label. Its wires are the two
    /// tracks' wires, each track's in their written order, in the order
    /// that `order` gives: of each wire, left to right, which track it is
    /// of.
    Merge {
        /// The upper track's label.
        upper: String,
        /// The lower track's label.
        lower: String,
        /// Of each wire of the merged track, left to right, which track it
        /// is of.
        order: Vec<Which>,
    },
    /// The track `track` split into two neighbouring tracks, the inverse of
    /// a merge: the new track, labelled `label`, stands above it or below as
    /// `new` says, with the wires at the places `wires` in it, the others
    /// staying, each track's in their written order. The track keeps its
    /// label, its `why` and its place in the text, and the new track takes
    /// its `when`.
    Split {
        /// The track's label.
        track: String,
        /// The places of the new track's wires among the track's, left to
        /// right, from 0.
        wires: Vec<usize>,
        /// Whether the new track is the upper of the two or the lower.
        new: Which,
        /// The new track's label, which is free.
        label: String,
    },
}

impl Edit {
    /// The edit that `words` write, as `stick_edit` takes it:
    ///
    /// - `move TRACK --above=OTHER`, or `--below=OTHER`;
    /// - `merge UPPER LOWER --order=upper,lower,...`;
    /// - `split TRACK NEW --above --wires=2,3`, or `--below`: the new track
    ///   `NEW` above or below `TRACK`, with its wires at those places in
    ///   `TRACK`, counted from 1, left to right.
    pub fn parse(words: &[&str]) -> Result<Edit, String> {
        let (positional, flags): (Vec<&str>, Vec<&str>) =
            words.iter().partition(|word| !word.starts_with("--"));
        let flag = |name: &str| -> Option<&str> {
            flags
                .iter()
                .find_map(|f| f.strip_prefix(name).and_then(|rest| rest.strip_prefix('=')))
        };
        let known = |names: &[&str]| -> Result<(), String> {
            match flags
                .iter()
                .find(|f| !names.iter().any(|n| f.split('=').next() == Some(*n)))
            {
                Some(unknown) => Err(format!("{unknown}: not a flag of this edit")),
                None => Ok(()),
            }
        };
        match positional[..] {
            ["move", track] => {
                known(&["--above", "--below"])?;
                let to = match (flag("--above"), flag("--below")) {
                    (Some(other), None) => Place::Above(other.to_string()),
                    (None, Some(other)) => Place::Below(other.to_string()),
                    _ => return Err("move takes one of --above=TRACK and --below=TRACK".into()),
                };
                Ok(Edit::Move {
                    track: track.to_string(),
                    to,
                })
            }
            ["merge", upper, lower] => {
                known(&["--order"])?;
                let order = flag("--order")
                    .ok_or("merge takes --order=upper,lower,..., of each wire of the merged track")?
                    .split(',')
                    .map(|word| match word {
                        "upper" => Ok(Which::Upper),
                        "lower" => Ok(Which::Lower),
                        other => Err(format!("{other}: not upper or lower")),
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Edit::Merge {
                    upper: upper.to_string(),
                    lower: lower.to_string(),
                    order,
                })
            }
            ["split", track, label] => {
                known(&["--above", "--below", "--wires"])?;
                let new = match (flags.contains(&"--above"), flags.contains(&"--below")) {
                    (true, false) => Which::Upper,
                    (false, true) => Which::Lower,
                    _ => return Err("split takes one of --above and --below".into()),
                };
                let wires = flag("--wires")
                    .ok_or("split takes --wires=N,..., the new track's wires' places in the track")?
                    .split(',')
                    .map(|n| match n.parse::<usize>() {
                        Ok(n) if n > 0 => Ok(n - 1),
                        _ => Err(format!("{n}: not a wire's place, counted from 1")),
                    })
                    .collect::<Result<_, _>>()?;
                Ok(Edit::Split {
                    track: track.to_string(),
                    wires,
                    new,
                    label: label.to_string(),
                })
            }
            _ => Err(
                "an edit is `move TRACK --above=OTHER`, `move TRACK --below=OTHER`, \
                 `merge UPPER LOWER --order=upper,lower,...` or \
                 `split TRACK NEW --above|--below --wires=N,...`"
                    .into(),
            ),
        }
    }
}

impl fmt::Display for Edit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let words = |order: &[Which]| order.iter().map(|w| w.word()).collect::<Vec<_>>().join(",");
        match self {
            Edit::Move { track, to } => match to {
                Place::Above(other) => write!(f, "move {track} --above={other}"),
                Place::Below(other) => write!(f, "move {track} --below={other}"),
            },
            Edit::Merge {
                upper,
                lower,
                order,
            } => write!(f, "merge {upper} {lower} --order={}", words(order)),
            Edit::Split {
                track,
                wires,
                new,
                label,
            } => {
                let side = match new {
                    Which::Upper => "--above",
                    Which::Lower => "--below",
                };
                let wires: Vec<String> = wires.iter().map(|i| (i + 1).to_string()).collect();
                write!(
                    f,
                    "split {track} {label} {side} --wires={}",
                    wires.join(",")
                )
            }
        }
    }
}

/// The edit made on `document`, of a track of the block's own layout, with
/// every check that the text alone shows; or each that it fails, at its
/// place in the text that the document was read from. A move or a split
/// never needs a variant's checks of its own; [`edit`] adds a merge's, and
/// `resolve`'s of the result.
pub fn apply(document: &Document, edit: &Edit) -> Result<Document, Vec<Diagnostic>> {
    apply_in(document, None, edit)
}

/// The edit made on `document` as [`apply`] makes it, of a track of the
/// subcell `subcell`, or of the block's own layout where it is `None`: the
/// edit names the scope's tracks, and rewrites the references within it, as
/// a name means one thing in one scope (stick_format.md, "Subcells").
pub fn apply_in(
    document: &Document,
    subcell: Option<&str>,
    edit: &Edit,
) -> Result<Document, Vec<Diagnostic>> {
    let view = scope(document, subcell)?;
    let edited = apply_one(&view, edit)?;
    Ok(with_scope(document, subcell, edited))
}

/// A document of one scope of `document`, which an edit reads and makes: the
/// block's own, `document` itself, where `subcell` is `None`; else the
/// subcell's layout, with its formulas and then the file's that it doesn't
/// shadow, which its names may name.
fn scope(document: &Document, subcell: Option<&str>) -> Result<Document, Vec<Diagnostic>> {
    let Some(name) = subcell else {
        return Ok(document.clone());
    };
    // The name as the reader reads a `def`'s, as an edit reads a track's.
    let name = &read::name(name).unwrap_or_else(|| name.to_string());
    let Some(found) = document.subcell(name) else {
        let names: Vec<String> = document
            .subcells
            .iter()
            .map(|s| format!("`{}`", s.name.value))
            .collect();
        return Err(vec![Diagnostic::new(
            Span::default(),
            if names.is_empty() {
                format!("no subcell is named `{name}`: the diagram has none")
            } else {
                format!(
                    "no subcell is named `{name}`: the diagram's are {}",
                    names.join(", ")
                )
            },
        )]);
    };
    let own: BTreeSet<&str> = found
        .formulas
        .iter()
        .map(|b| b.name.value.as_str())
        .collect();
    let formulas = found
        .formulas
        .iter()
        .chain(
            document
                .formulas
                .iter()
                .filter(|b| !own.contains(b.name.value.as_str())),
        )
        .cloned()
        .collect();
    Ok(Document {
        schema: document.schema.clone(),
        file_comment: Vec::new(),
        note: None,
        formulas,
        subcells: Vec::new(),
        layout: found.layout.clone(),
        globals: found.globals.clone(),
    })
}

/// `document` with the layout of its scope `subcell` that `edited`, a
/// [`scope`] of it, holds.
fn with_scope(document: &Document, subcell: Option<&str>, edited: Document) -> Document {
    let Some(name) = subcell else {
        return edited;
    };
    let name = &read::name(name).unwrap_or_else(|| name.to_string());
    let mut document = document.clone();
    if let Some(found) = document.subcells.iter_mut().find(|s| s.name.value == *name) {
        found.layout = edited.layout;
    }
    document
}

/// The edit made on `document`, one scope's document.
fn apply_one(document: &Document, edit: &Edit) -> Result<Document, Vec<Diagnostic>> {
    // Each label that the edit names as the reader reads it, as a label
    // that the text writes is read so.
    let read = |name: &String| read::name(name).unwrap_or_else(|| name.clone());
    match edit {
        Edit::Move { track, to } => {
            let to = match to {
                Place::Above(other) => Place::Above(read(other)),
                Place::Below(other) => Place::Below(read(other)),
            };
            move_track(document, &read(track), &to)
        }
        Edit::Merge {
            upper,
            lower,
            order,
        } => merge(document, &read(upper), &read(lower), order),
        Edit::Split {
            track,
            wires,
            new,
            label,
        } => split(document, &read(track), wires, *new, label),
    }
}

/// The canonical text of `text`, read for its shape alone as [`crate::format`]
/// reads it, with `edit` made and checked as [`apply`] does: what
/// `stick_edit` prints, as it knows no block. Or the diagnostics of why the
/// text's shape doesn't read, or why the edit is refused.
pub fn edit_text(text: &str, edit: &Edit) -> Result<String, Vec<Diagnostic>> {
    edit_text_in(text, None, edit)
}

/// [`edit_text`] of a track of the subcell `subcell`, or of the block's own
/// layout where it is `None`.
pub fn edit_text_in(
    text: &str,
    subcell: Option<&str>,
    edit: &Edit,
) -> Result<String, Vec<Diagnostic>> {
    let document = read_shape(text)?;
    apply_in(&document, subcell, edit).map(|edited| print(&edited))
}

/// Why [`edit`] refuses a sequence of edits: each diagnostic, at its place in
/// `text`, the canonical text of the document that the refusing check read,
/// the given text where it is the first edit's or a merge's.
#[derive(Debug)]
pub struct Refusal {
    /// The text that the diagnostics stand in.
    pub text: String,
    /// What fails, with the variants that it holds in.
    pub diagnostics: Vec<Diagnostic>,
}

/// `edits` made in turn on `document`, read from `text`, each checked as
/// [`apply`] checks it, a merge also in each of `variants` that the document
/// passes in, and the result checked whole in each of those: what it is, its
/// canonical text and its document. Or why it is refused.
///
/// In each variant that `document` passes in, of a merge's two tracks:
///
/// - no wire of one and wire of the other on a common layer may pass each
///   other, as the written order stands them, the stretches that they
///   certainly run overlapping (`Index::passing`): those can't share a place
///   in the order;
/// - the order writes no wire after one that the written order stands right
///   of it, its certain stretch wholly left of the other's.
///
/// A split writes each list that orders its track once more, for the new
/// track. Each of the two leaves out the items next to it that hold nothing of
/// its own track's wires ([`without_empty_steps`]).
///
/// The result passes `resolve` in every variant that `document` passes in,
/// and leaves no point without an image that `document` gave one there, by
/// the points' names, the labels that a merge removes and a split adds
/// read as the tracks that they come from. Steps between edits aren't
/// resolved, so an edit and its image's edit are checked as one.
pub fn edit(
    text: &str,
    document: &Document,
    edits: &[Edit],
    variants: &[VariantFacts],
) -> Result<(String, Document), Refusal> {
    edit_in(text, document, None, edits, variants)
}

/// [`edit`] of tracks of the subcell `subcell`, or of the block's own
/// layout where it is `None`: each edit is made in that scope, and the
/// points that the result leaves without an image are the scope's.
pub fn edit_in(
    text: &str,
    document: &Document,
    subcell: Option<&str>,
    edits: &[Edit],
    variants: &[VariantFacts],
) -> Result<(String, Document), Refusal> {
    // The variants that the document passes in, and the points that it
    // leaves without an image in each.
    let mut passed: Vec<(&VariantFacts, Vec<(Span, String)>)> = Vec::new();
    for variant in variants {
        let Ok(values) = evaluate(document, variant.parameters, variant.pdk.clone()) else {
            continue;
        };
        let switches = switches(document, variant.parameters, variant.pdk.clone());
        if let Ok(resolved) = resolve(document, &switches, &values, variant.facts) {
            passed.push((variant, without_image(&resolved, subcell)));
        }
    }
    let mut aliases: Vec<(String, String)> = Vec::new();
    let mut current_text = text.to_string();
    let mut current = document.clone();
    // Of each range of the current text that makes a point, the range of the
    // given text that made it, so that a point is known by what makes it,
    // whatever track its words name.
    let mut origin: BTreeMap<Span, Span> = ranges_in(document, subcell)
        .into_iter()
        .map(|r| (r, r))
        .collect();
    for one in edits {
        let next = match apply_in(&current, subcell, one) {
            Ok(next) => next,
            Err(diagnostics) => {
                return Err(Refusal {
                    text: current_text,
                    diagnostics,
                });
            }
        };
        match one {
            Edit::Merge {
                upper,
                lower,
                order,
            } => {
                let mut found = Vec::new();
                for (variant, _) in &passed {
                    found.extend(
                        judge_merge(&current, subcell, variant, upper, lower, order)
                            .into_iter()
                            .map(|d| d.in_variant(&variant.name)),
                    );
                }
                if !found.is_empty() {
                    return Err(Refusal {
                        text: current_text,
                        diagnostics: Diagnostic::merge(found),
                    });
                }
                let read = |name: &String| read::name(name).unwrap_or_else(|| name.clone());
                aliases.push((read(lower), read(upper)));
            }
            Edit::Split { track, label, .. } => {
                let read = |name: &String| read::name(name).unwrap_or_else(|| name.clone());
                aliases.push((read(label), read(track)));
            }
            Edit::Move { .. } => {}
        }
        // Read again, so that each range is the printed text's, which
        // `resolve` keys its definitions by.
        let again = |next: &Document| {
            let printed = print(next);
            match read(&printed, &document.schema) {
                Ok(reread) => Ok((printed, reread)),
                Err(diagnostics) => Err(Refusal {
                    text: printed,
                    diagnostics,
                }),
            }
        };
        let (mut printed, mut reread) = again(&next)?;
        origin = carried(&origin, subcell, &next, &reread);
        if let Edit::Split { track, label, .. } = one {
            let read = |name: &String| read::name(name).unwrap_or_else(|| name.clone());
            let passed: Vec<&VariantFacts> = passed.iter().map(|(v, _)| *v).collect();
            let (track, label) = (read(track), read(label));
            match without_empty_steps(&reread, subcell, &passed, &track, &label) {
                Ok(None) => {}
                Ok(Some(held)) => {
                    (printed, reread) = again(&held)?;
                    origin = carried(&origin, subcell, &held, &reread);
                }
                Err(twice) => {
                    return Err(Refusal {
                        text: printed,
                        diagnostics: vec![twice],
                    });
                }
            }
        }
        current = reread;
        current_text = printed;
    }
    let mut found = Vec::new();
    for (variant, before) in &passed {
        let values = match evaluate(&current, variant.parameters, variant.pdk.clone()) {
            Ok(values) => values,
            Err(failed) => {
                found.extend(failed.into_iter().map(|d| d.in_variant(&variant.name)));
                continue;
            }
        };
        let switches = switches(&current, variant.parameters, variant.pdk.clone());
        match resolve(&current, &switches, &values, variant.facts) {
            Err(failed) => found.extend(failed.into_iter().map(|d| d.in_variant(&variant.name))),
            Ok(resolved) => {
                let after = without_image(&resolved, subcell);
                for (range, point) in newly_unpaired(before, &after, &origin, &aliases) {
                    found.push(
                        Diagnostic::new(
                            range,
                            format!(
                                "the edit leaves {point} without an image under the symmetry \
                                 statements that compare it, which the text before it gave one: a \
                                 track that has another as its image is edited with it, in one \
                                 sequence"
                            ),
                        )
                        .in_variant(&variant.name),
                    );
                }
            }
        }
    }
    if found.is_empty() {
        Ok((current_text, current))
    } else {
        Err(Refusal {
            text: current_text,
            diagnostics: Diagnostic::merge(found),
        })
    }
}

/// The points of `after`, the edited text's unpaired points, each by the
/// range that makes it and its words, that `before`, the given text's, didn't
/// list: a point is known by the range of the given text that made it, which
/// `origin` gives of each range of the edited text, and by its words, the
/// labels that the edits removed or added read as the tracks that they come
/// from (`aliases`). Its words alone don't know it: a merge renames the lower
/// track's points as the upper's, so that a point that the lower left without
/// an image would stand for one of the upper's that the merge leaves without
/// one. A point that the given text made none of, or made otherwise, is new,
/// which may refuse an edit that pairs every point that it paired, but never
/// accepts one that leaves a point without an image.
fn newly_unpaired(
    before: &[(Span, String)],
    after: &[(Span, String)],
    origin: &BTreeMap<Span, Span>,
    aliases: &[(String, String)],
) -> Vec<(Span, String)> {
    let alias = |point: &str| {
        let mut point = point.to_string();
        for (from, to) in aliases {
            point = point.replace(&format!("`{from}`"), &format!("`{to}`"));
        }
        point
    };
    let mut left: BTreeMap<(Span, String), usize> = BTreeMap::new();
    for (range, point) in before {
        *left.entry((*range, alias(point))).or_default() += 1;
    }
    let mut new = Vec::new();
    for (range, point) in after {
        let made = origin.get(range).map(|&r| (r, alias(point)));
        match made.and_then(|key| left.get_mut(&key)) {
            Some(n) if *n > 0 => *n -= 1,
            _ => new.push((*range, point.clone())),
        }
    }
    new
}

/// The points that the scope `subcell` of `resolved`, or the block's own
/// layout, leaves without an image, each by the range that makes it and its
/// words: its listed points of no image alone, as an edit judges an image
/// lost, not its free ends that no statement places, which are listed too.
fn without_image(resolved: &Variant, subcell: Option<&str>) -> Vec<(Span, String)> {
    unpaired_in(resolved, subcell)
        .iter()
        .filter(|p| p.kind == Listed::NoImage)
        .map(|p| (p.range, p.point.clone()))
        .collect()
}

/// What the scope `subcell` of `resolved`, or the block's own layout,
/// lists of its symmetry.
fn unpaired_in<'v>(resolved: &'v Variant, subcell: Option<&str>) -> &'v [Unpaired] {
    match subcell.map(|name| read::name(name).unwrap_or_else(|| name.to_string())) {
        None => &resolved.unpaired,
        Some(name) => resolved
            .subcells
            .iter()
            .find(|s| s.name == name)
            .map_or(&[], |s| &s.variant.unpaired),
    }
}

/// The ranges of `document`'s scope `subcell`, or of its own layout, that
/// may make a point, as [`ranges`] lists a document's.
fn ranges_in(document: &Document, subcell: Option<&str>) -> Vec<Span> {
    scope(document, subcell).map_or_else(|_| Vec::new(), |view| ranges(&view))
}

/// The ranges of `document` that may make a point of the symmetry
/// statements, in the order of its tree: of each frame, each column's and
/// band's definition, each rail's, wire's and strap's joins, each join's own
/// and its brackets'; each track's and wire's definition besides. Two
/// documents that differ but for their ranges, as `read(print(d))` and `d`,
/// list theirs alike, a range of one at the place of the other's.
fn ranges(document: &Document) -> Vec<Span> {
    fn item<J>(found: &mut Vec<Span>, item: &Item<J>, range: impl Fn(&J) -> Span) {
        if let Item::Group(group) = item {
            found.push(group.range);
        }
        found.extend(joins(item).iter().map(range));
    }
    fn join(join: &Join) -> Span {
        match join {
            Join::Column(c) => c.range,
            Join::Via(via) => via.range,
            Join::Contacts(c) => c.range,
            Join::Gate(g) => g.range,
            Join::End(range) => *range,
        }
    }
    fn strap_join(join: &StrapJoin) -> Span {
        match join {
            StrapJoin::Name(n) => n.range,
            StrapJoin::Via(via) => via.range,
            StrapJoin::Contacts(c) => c.range,
            StrapJoin::Gate(g) => g.range,
        }
    }
    fn rail(found: &mut Vec<Span>, rail: &Labelled<Rail>) {
        found.push(rail.range);
        found.extend(rail.thing.joins.iter().map(|j| match j {
            RailJoin::Column(c) => c.range,
            RailJoin::Via(via) => via.range,
            RailJoin::Contacts(c) => c.range,
            RailJoin::Gate(g) => g.range,
        }));
    }
    fn track(found: &mut Vec<Span>, track: &Labelled<Track>) {
        found.push(track.range);
        for wire in &track.thing.wires {
            found.push(wire.range);
            for i in &wire.thing.joins {
                item(found, i, join);
            }
        }
    }
    fn straps(found: &mut Vec<Span>, straps: &[Strap]) {
        for strap in straps {
            found.push(strap.range);
            for i in &strap.joins {
                item(found, i, strap_join);
            }
        }
    }
    let mut found = Vec::new();
    for frame in &document.layout.frames {
        found.push(frame.range);
        for entry in &frame.thing.columns {
            if let ColumnsEntry::Column(column) = entry {
                found.push(column.range);
            }
        }
        for entry in &frame.thing.rows {
            match entry {
                RowsEntry::Row(row) => {
                    found.push(row.range);
                    for t in row.thing.above.iter().chain(&row.thing.below) {
                        track(&mut found, t);
                    }
                }
                RowsEntry::Resistors(r) => {
                    found.push(r.range);
                    rail(&mut found, &r.thing.body);
                }
                RowsEntry::Diodes(d) => {
                    found.push(d.range);
                    rail(&mut found, &d.thing.body);
                }
                RowsEntry::Capacitors(c) => found.push(c.range),
                RowsEntry::CapacitorUnits(u) => found.push(u.range),
                RowsEntry::Cells(c) => {
                    found.push(c.range);
                    for t in c.thing.above.iter().chain(&c.thing.below) {
                        track(&mut found, t);
                    }
                }
                RowsEntry::Rail(r) => rail(&mut found, r),
                RowsEntry::Track(t) => track(&mut found, t),
            }
        }
        straps(&mut found, &frame.thing.straps);
        for symmetry in &frame.thing.symmetry {
            found.push(symmetry.range);
        }
    }
    straps(&mut found, &document.layout.straps);
    found
}

/// `origin`, of the ranges of `edited`, carried to those of `reread`, the
/// text that `edited` prints read again: each range of `reread` with the
/// origin of the range at its place in `edited`. A range that two places of
/// `edited` share, as a split's two tracks share the track's, has none: it
/// makes no point, and a point without an origin counts as new.
fn carried(
    origin: &BTreeMap<Span, Span>,
    subcell: Option<&str>,
    edited: &Document,
    reread: &Document,
) -> BTreeMap<Span, Span> {
    let (from, to) = (ranges_in(edited, subcell), ranges_in(reread, subcell));
    if from.len() != to.len() {
        return BTreeMap::new();
    }
    let mut shared = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for range in &from {
        if !seen.insert(*range) {
            shared.insert(*range);
        }
    }
    from.iter()
        .zip(&to)
        .filter(|(f, _)| !shared.contains(*f))
        .filter_map(|(f, t)| origin.get(f).map(|&o| (*t, o)))
        .collect()
}

/// `whole`'s scope `subcell`, or its own layout, and what it builds in
/// `variant`; `None` where it doesn't, and of a subcell whose call a `when`
/// drops there, which isn't drawn there.
fn built_in(
    whole: &Document,
    subcell: Option<&str>,
    variant: &VariantFacts,
) -> Option<(Document, Variant)> {
    let values = evaluate(whole, variant.parameters, variant.pdk.clone()).ok()?;
    let switches = switches(whole, variant.parameters, variant.pdk.clone());
    let index = subcell
        .map(|name| read::name(name).unwrap_or_else(|| name.to_string()))
        .and_then(|name| whole.subcells.iter().position(|s| s.name.value == name));
    // A subcell whose call a `when` drops in the variant isn't drawn there,
    // so nothing of it is judged there, as nothing of it is checked there.
    if let Some(index) = index
        && !crate::parts::active(whole, &switches).contains(&whole.subcells[index].name.value)
    {
        return None;
    }
    let document = scope(whole, subcell).ok()?;
    let scoped = match index {
        Some(index) => switches.subcell(index),
        None => switches.block(),
    };
    // The rows of cells that call subcells, the block's or a subcell's, take
    // their pins as their contacts, as `resolve` gives them.
    let exports = resolve::exports(whole, &switches, &values, variant.facts);
    let built = build(&document.layout, scoped, &values, variant.facts, &exports).ok()?;
    Some((document, built))
}

/// `document` with the lists that a split wrote twice, of the track `kept`
/// and of the new track `made`, without the steps that hold nothing of
/// either in the variants `passed`, as the split puts each wire of the track
/// on one of the two. Each of the two lists goes from its track to the
/// nearest item on each side that it shares a layer with, leaving out those
/// between, or ends at the track. What stood before the track and what stood
/// after it keep their order, in a list without the track where neither of
/// the two names both any more. Lists that the split leaves as one split in
/// two are joined, as a merge joins them. `None` where every step holds
/// something, and why the lists can't be joined where one would name an item
/// twice. A step that holds something in one variant and nothing in another
/// stays, and is refused with the result.
fn without_empty_steps(
    document: &Document,
    subcell: Option<&str>,
    passed: &[&VariantFacts],
    kept: &str,
    made: &str,
) -> Result<Option<Document>, Diagnostic> {
    let built: Vec<(Document, Variant, &VariantFacts)> = passed
        .iter()
        .filter_map(|v| built_in(document, subcell, v).map(|(d, b)| (d, b, *v)))
        .collect();
    let indices: Vec<Index> = (built.iter())
        .map(|(_, variant, facts)| Index::new(variant, facts.facts))
        .collect();
    // Whether no variant that has the list `range` holds anything between its
    // items at the places `i` and `j`.
    let empty = |range: Span, i: usize, j: usize| {
        let mut found = false;
        for ((_, variant, _), ix) in built.iter().zip(&indices) {
            let Some(statement) = variant.statements.iter().find(|s| s.range == range) else {
                continue;
            };
            let (items, layers, across) = match &statement.kind {
                crate::variant::StatementKind::LeftToRight { items, layers } => {
                    (items, layers, true)
                }
                crate::variant::StatementKind::TopToBottom { items, layers } => {
                    (items, layers, false)
                }
                _ => continue,
            };
            if ix
                .empty_step(across, items[i], items[j], layers.as_deref())
                .is_none()
            {
                return false;
            }
            found = true;
        }
        found
    };
    let Ok(mut view) = scope(document, subcell) else {
        return Ok(None);
    };
    let mut statements: Vec<Statement> = Vec::new();
    let mut changed = false;
    let mut written = view.layout.statements.iter().peekable();
    while let Some(first) = written.next() {
        let place = |s: &Statement, name: &str| list(s)?.iter().position(|r| r.name == name);
        let pair = place(first, kept).zip(written.peek().and_then(|s| place(s, made)));
        let Some((at, _)) = pair.filter(|(a, b)| a == b) else {
            statements.push(first.clone());
            continue;
        };
        let second = written.next().expect("the copy, peeked");
        let length = list(first).map_or(0, |items| items.len());
        // Of each list, the places of its items that stay.
        let mut lists: Vec<(&Statement, Vec<usize>)> = [first, second]
            .into_iter()
            .map(|s| {
                let over = (0..at).rev().find(|&i| !empty(s.range, i, at));
                let under = (at + 1..length).find(|&j| !empty(s.range, at, j));
                let mut places: Vec<usize> = over.map_or(Vec::new(), |i| (0..=i).collect());
                places.push(at);
                places.extend(under.unwrap_or(length)..length);
                (s, places)
            })
            .collect();
        changed |= lists.iter().any(|(_, places)| places.len() < length);
        // The nearest two around the track that hold something and that no
        // list names both of.
        while let Some((i, j)) = (0..at)
            .rev()
            .flat_map(|i| (at + 1..length).map(move |j| (i, j)))
            .find(|(i, j)| {
                let both = |places: &[usize]| places.contains(i) && places.contains(j);
                !lists.iter().any(|(_, places)| both(places)) && !empty(first.range, *i, *j)
            })
        {
            lists.push((first, (0..=i).chain(j..length).collect()));
        }
        for (s, places) in &lists {
            if places.len() > 1 {
                statements.push(with_items(s, |i| places.contains(&i)));
            }
        }
    }
    if !changed {
        return Ok(None);
    }
    for track in [kept, made] {
        if let Err((range, twice)) = lists::join_at(&mut statements, track) {
            return Err(Diagnostic::new(
                range,
                format!(
                    "the split leaves this statement and an earlier one as one list, which would \
                     stand `{twice}` both before and after `{track}`"
                ),
            ));
        }
    }
    view.layout.statements = statements;
    Ok(Some(with_scope(document, subcell, view)))
}

/// The items of `statement`, if it is an ordered list.
fn list(statement: &Statement) -> Option<&[Ref<kinds::Orderable>]> {
    match &statement.kind {
        StatementKind::LeftToRight { items, .. } | StatementKind::TopToBottom { items, .. } => {
            Some(items)
        }
        _ => None,
    }
}

/// `statement`, an ordered list, with those of its items whose places `keep`
/// takes.
fn with_items(statement: &Statement, keep: impl Fn(usize) -> bool) -> Statement {
    let mut statement = statement.clone();
    if let StatementKind::LeftToRight { items, .. } | StatementKind::TopToBottom { items, .. } =
        &mut statement.kind
    {
        let mut at = 0..;
        items.retain(|_| at.next().is_some_and(&keep));
    }
    statement
}

/// A merge's checks in a variant (see [`edit`]), on `document`'s scope
/// `subcell`, or its own layout, built there: none of a subcell whose call
/// a `when` drops in the variant, which isn't drawn there.
fn judge_merge(
    whole: &Document,
    subcell: Option<&str>,
    variant: &VariantFacts,
    upper: &str,
    lower: &str,
    order: &[Which],
) -> Vec<Diagnostic> {
    let Some((document, built)) = built_in(whole, subcell, variant) else {
        return Vec::new();
    };
    let document = &document;
    let (upper, lower) = (
        &read::name(upper).unwrap_or_else(|| upper.to_string()),
        &read::name(lower).unwrap_or_else(|| lower.to_string()),
    );
    let (Ok((_, u)), Ok((_, l))) = (find(document, upper), find(document, lower)) else {
        return Vec::new();
    };
    let by_range: BTreeMap<Span, Id> = built
        .things
        .iter()
        .enumerate()
        .map(|(i, thing)| (thing.range, Id(i as u32)))
        .collect();
    let (Some(&ut), Some(&lt)) = (by_range.get(&u.range), by_range.get(&l.range)) else {
        // One of them doesn't exist here.
        return Vec::new();
    };
    let ix = Index::new(&built, variant.facts);
    let wire = |id: Id| -> String {
        let w = built.wire(id);
        match &built.thing(id).label {
            Some(label) => format!("`{label}`"),
            None => format!("the wire on {:?}", w.net),
        }
    };
    let mut found = Vec::new();
    for (a, b, layer) in ix.passing(ut, lt) {
        found.push(Diagnostic::new(
            built.thing(b).range,
            format!(
                "{} of `{lower}` and {} of `{upper}` pass each other on {layer}, as the written \
                 order stands them: two tracks merge only where their wires on a common layer can \
                 stand side by side",
                wire(b),
                wire(a)
            ),
        ));
    }
    // The merged track's wires that exist here, left to right.
    let (mut us, mut ls) = (u.thing.wires.iter(), l.thing.wires.iter());
    let merged: Vec<(Which, Id)> = order
        .iter()
        .filter_map(|which| {
            let written = match which {
                Which::Upper => us.next(),
                Which::Lower => ls.next(),
            }?;
            by_range.get(&written.range).map(|&id| (*which, id))
        })
        .collect();
    for (i, &(wa, a)) in merged.iter().enumerate() {
        for &(wb, b) in &merged[i + 1..] {
            if wa == wb {
                continue;
            }
            if let (Some(ea), Some(eb)) = (ix.extent(a), ix.extent(b))
                && order::wholly_left_of(&ix.order, &eb, &ea)
            {
                let track = |w: Which| match w {
                    Which::Upper => upper,
                    Which::Lower => lower,
                };
                found.push(Diagnostic::new(
                    built.thing(b).range,
                    format!(
                        "the order writes {} of `{}` after {} of `{}`, which the written order \
                         stands right of it: a track's wires are written left to right",
                        wire(b),
                        track(wb),
                        wire(a),
                        track(wa)
                    ),
                ));
            }
        }
    }
    found
}

/// Each two of `items`, a list's, the earlier first, neighbours before
/// others.
fn two_of<K>(items: &[Ref<K>]) -> impl Iterator<Item = (&Ref<K>, &Ref<K>)> {
    (1..items.len()).flat_map(move |apart| items.iter().zip(&items[apart..]))
}

/// A list of tracks: a channel, the run of tracks in a frame's `rows`
/// between two bands, or a row's `above` or `below`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    /// The run of tracks in frame `frame`'s `rows` that starts at `first`.
    Channel { frame: usize, first: usize },
    /// The `above` of the row at `row` in frame `frame`'s `rows`.
    Above { frame: usize, row: usize },
    /// Its `below`.
    Below { frame: usize, row: usize },
}

impl List {
    fn frame(self) -> usize {
        match self {
            List::Channel { frame, .. } | List::Above { frame, .. } | List::Below { frame, .. } => {
                frame
            }
        }
    }
}

/// A track's list, and its place there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Spot {
    list: List,
    at: usize,
}

/// The joins of an item, one or in brackets.
fn joins<J>(item: &Item<J>) -> &[J] {
    match item {
        Item::One(join) => std::slice::from_ref(join),
        Item::Group(group) => &group.joins,
    }
}

fn label(labelled: &Option<Spanned<String>>) -> &str {
    labelled.as_ref().map_or("", |l| l.value.as_str())
}

/// Every name that `document` binds in the block's own scope: its labels, of
/// every kind and alternative, its formulas' names and its subcells'. A new
/// label, as a split's, is free where it is none of these.
pub fn bound_names(document: &Document) -> BTreeSet<String> {
    definitions(document)
        .into_iter()
        .map(|(name, ..)| name)
        .chain(document.formulas.iter().map(|b| b.name.value.clone()))
        .chain(document.subcells.iter().map(|s| s.name.value.clone()))
        .collect()
}

/// Every labelled definition of `document`'s own layout: its label, its
/// kind and its range.
fn definitions(document: &Document) -> Vec<(String, Kind, Span)> {
    definitions_in(&document.layout)
}

/// Every labelled definition of `layout`, one scope's: its label, its kind
/// and its range.
pub(crate) fn definitions_in(layout: &Layout) -> Vec<(String, Kind, Span)> {
    fn add(
        found: &mut Vec<(String, Kind, Span)>,
        l: &Option<Spanned<String>>,
        kind: Kind,
        at: Span,
    ) {
        if let Some(l) = l {
            found.push((l.value.clone(), kind, at));
        }
    }
    fn wire(found: &mut Vec<(String, Kind, Span)>, wire: &Labelled<Wire>) {
        add(found, &wire.label, Kind::Wire, wire.range);
        for join in wire.thing.joins.iter().flat_map(joins) {
            match join {
                Join::Via(via) => add(found, &via.label, Kind::Via, via.range),
                Join::Contacts(c) => add(found, &c.label, Kind::Join, c.range),
                Join::Gate(g) => add(found, &g.label, Kind::Join, g.range),
                Join::Column(_) | Join::End(_) => {}
            }
        }
    }
    fn track(found: &mut Vec<(String, Kind, Span)>, track: &Labelled<Track>) {
        add(found, &track.label, Kind::Track, track.range);
        for w in &track.thing.wires {
            wire(found, w);
        }
    }
    fn rail(found: &mut Vec<(String, Kind, Span)>, rail: &Labelled<Rail>) {
        add(found, &rail.label, Kind::Rail, rail.range);
        for join in &rail.thing.joins {
            if let RailJoin::Via(via) = join {
                add(found, &via.label, Kind::Via, via.range);
            }
        }
    }
    fn straps(found: &mut Vec<(String, Kind, Span)>, straps: &[Strap]) {
        for strap in straps {
            add(found, &strap.label, Kind::Strap, strap.range);
            for join in strap.joins.iter().flat_map(joins) {
                match join {
                    StrapJoin::Via(via) => add(found, &via.label, Kind::Via, via.range),
                    StrapJoin::Contacts(c) => add(found, &c.label, Kind::Join, c.range),
                    StrapJoin::Gate(g) => add(found, &g.label, Kind::Join, g.range),
                    StrapJoin::Name(_) => {}
                }
            }
        }
    }
    let mut found = Vec::new();
    for frame in &layout.frames {
        add(&mut found, &frame.label, Kind::Frame, frame.range);
        for entry in &frame.thing.columns {
            if let ColumnsEntry::Column(column) = entry {
                add(&mut found, &column.label, Kind::Column, column.range);
            }
        }
        for entry in &frame.thing.rows {
            match entry {
                RowsEntry::Row(row) => {
                    add(&mut found, &row.label, Kind::Row, row.range);
                    for t in row.thing.above.iter().chain(&row.thing.below) {
                        track(&mut found, t);
                    }
                }
                RowsEntry::Resistors(r) => {
                    add(&mut found, &r.label, Kind::Resistors, r.range);
                    rail(&mut found, &r.thing.body);
                }
                RowsEntry::Diodes(d) => {
                    add(&mut found, &d.label, Kind::Diodes, d.range);
                    rail(&mut found, &d.thing.body);
                }
                RowsEntry::Capacitors(c) => add(&mut found, &c.label, Kind::Capacitors, c.range),
                RowsEntry::CapacitorUnits(u) => {
                    add(&mut found, &u.label, Kind::CapacitorUnits, u.range)
                }
                RowsEntry::Cells(c) => {
                    add(&mut found, &c.label, Kind::Cells, c.range);
                    for t in c.thing.above.iter().chain(&c.thing.below) {
                        track(&mut found, t);
                    }
                }
                RowsEntry::Rail(r) => rail(&mut found, r),
                RowsEntry::Track(t) => track(&mut found, t),
            }
        }
        straps(&mut found, &frame.thing.straps);
        for symmetry in &frame.thing.symmetry {
            add(&mut found, &symmetry.label, Kind::Mirror, symmetry.range);
        }
    }
    straps(&mut found, &layout.straps);
    found
}

/// The tracks of `list`.
fn tracks(document: &Document, list: List) -> Vec<&Labelled<Track>> {
    let rows = |frame: usize| &document.layout.frames[frame].thing.rows;
    match list {
        List::Channel { frame, first } => rows(frame)[first..]
            .iter()
            .map_while(|entry| match entry {
                RowsEntry::Track(track) => Some(track),
                _ => None,
            })
            .collect(),
        List::Above { frame, row } | List::Below { frame, row } => {
            match own_tracks(&rows(frame)[row]) {
                Some((above, _)) if matches!(list, List::Above { .. }) => above.iter().collect(),
                Some((_, below)) => below.iter().collect(),
                None => Vec::new(),
            }
        }
    }
}

/// `document` with the tracks of `list` replaced by `new`.
fn set_tracks(document: &mut Document, list: List, new: Vec<Labelled<Track>>) {
    let length = tracks(document, list).len();
    match list {
        List::Channel { frame, first } => {
            document.layout.frames[frame]
                .thing
                .rows
                .splice(first..first + length, new.into_iter().map(RowsEntry::Track));
        }
        List::Above { frame, row } | List::Below { frame, row } => {
            let (above, below) = match &mut document.layout.frames[frame].thing.rows[row] {
                RowsEntry::Row(r) => (&mut r.thing.above, &mut r.thing.below),
                RowsEntry::Cells(c) => (&mut c.thing.above, &mut c.thing.below),
                _ => return,
            };
            if matches!(list, List::Above { .. }) {
                *above = new;
            } else {
                *below = new;
            }
        }
    }
}

/// A list of tracks of a document.
type Tracks<'d> = &'d [Labelled<Track>];

/// A row's own tracks, `above` and `below`, a row of cells' too; `None`
/// for an entry that has none.
fn own_tracks(entry: &RowsEntry) -> Option<(Tracks<'_>, Tracks<'_>)> {
    match entry {
        RowsEntry::Row(r) => Some((&r.thing.above, &r.thing.below)),
        RowsEntry::Cells(c) => Some((&c.thing.above, &c.thing.below)),
        _ => None,
    }
}

/// The track labelled `name`, and its list and place there; or why there
/// is no such one track.
fn find<'d>(
    document: &'d Document,
    name: &str,
) -> Result<(Spot, &'d Labelled<Track>), Vec<Diagnostic>> {
    let defined: Vec<(Kind, Span)> = definitions(document)
        .into_iter()
        .filter(|(l, ..)| l == name)
        .map(|(_, kind, at)| (kind, at))
        .collect();
    let refuse = |at: Span, message: String| Err(vec![Diagnostic::new(at, message)]);
    match defined[..] {
        [] => {
            return match document.formulas.iter().find(|b| b.name.value == name) {
                Some(binding) => refuse(
                    binding.name.range,
                    format!("`{name}` names a formula, not a track"),
                ),
                None => refuse(
                    document.layout.range,
                    format!("no track is labelled `{name}`"),
                ),
            };
        }
        [(kind, at)] if kind != Kind::Track => {
            return refuse(at, format!("`{name}` labels a {kind}, not a track"));
        }
        [_, (_, at), ..] => {
            return refuse(
                at,
                format!(
                    "`{name}` labels {} things, alternatives of each other: an edit names a \
                     track that one definition makes",
                    defined.len()
                ),
            );
        }
        _ => {}
    }
    for (f, frame) in document.layout.frames.iter().enumerate() {
        let mut first = None;
        for (i, entry) in frame.thing.rows.iter().enumerate() {
            match entry {
                RowsEntry::Track(track) => {
                    let start = *first.get_or_insert(i);
                    if label(&track.label) == name {
                        let list = List::Channel {
                            frame: f,
                            first: start,
                        };
                        return Ok((
                            Spot {
                                list,
                                at: i - start,
                            },
                            track,
                        ));
                    }
                    continue;
                }
                _ => {
                    if let Some((above, below)) = own_tracks(entry) {
                        for (list, own) in [
                            (List::Above { frame: f, row: i }, above),
                            (List::Below { frame: f, row: i }, below),
                        ] {
                            if let Some(at) = own.iter().position(|t| label(&t.label) == name) {
                                return Ok((Spot { list, at }, &own[at]));
                            }
                        }
                    }
                }
            }
            first = None;
        }
    }
    refuse(
        document.layout.range,
        format!("no track is labelled `{name}`"),
    )
}

/// Where `list` stands, in words.
fn describe(document: &Document, list: List) -> String {
    let rows = &document.layout.frames[list.frame()].thing.rows;
    let band = |entry: Option<&RowsEntry>| match entry {
        Some(RowsEntry::Row(r)) => format!("`{}`", label(&r.label)),
        Some(RowsEntry::Resistors(r)) => format!("`{}`", label(&r.label)),
        Some(RowsEntry::Capacitors(c)) => format!("`{}`", label(&c.label)),
        Some(RowsEntry::CapacitorUnits(u)) => format!("`{}`", label(&u.label)),
        Some(RowsEntry::Diodes(d)) => format!("`{}`", label(&d.label)),
        Some(RowsEntry::Cells(c)) => format!("`{}`", label(&c.label)),
        Some(RowsEntry::Rail(r)) => format!("`{}`", label(&r.label)),
        _ => "the frame's edge".to_string(),
    };
    match list {
        List::Channel { first, .. } => {
            let length = tracks(document, list).len();
            let above = first.checked_sub(1).and_then(|i| rows.get(i));
            format!(
                "the channel between {} and {}",
                band(above),
                band(rows.get(first + length))
            )
        }
        List::Above { row, .. } => format!("{}'s `above`", band(rows.get(row))),
        List::Below { row, .. } => format!("{}'s `below`", band(rows.get(row))),
    }
}

/// `Ok` where `a` and `b`, tracks at `sa` and `sb`, are of one list; else
/// why an edit keeps a track in its list.
fn same_list(
    document: &Document,
    (a, sa): (&str, Spot),
    (b, sb): (&str, Spot),
    at: Span,
) -> Result<(), Vec<Diagnostic>> {
    if sa.list == sb.list {
        return Ok(());
    }
    let message = if sa.list.frame() != sb.list.frame() {
        format!("`{b}` stands in another frame than `{a}`: an edit keeps a track in its list")
    } else {
        format!(
            "`{b}` stands in {}, and `{a}` in {}: an edit keeps a track in its list, as across a \
             band, or between a row's own tracks and a channel, a track would change which rows \
             its wires may reach, or what may lie over a row, a technique's choice and not the \
             order's",
            describe(document, sb.list),
            describe(document, sa.list)
        )
    };
    Err(vec![Diagnostic::new(at, message)])
}

/// A frame's lines, top to bottom, each by its label and its definition's
/// range, which an edit keeps, so that a line is the same definition before
/// and after it: its bands and tracks, a row's own tracks around it, each of
/// a label's alternatives in its place.
fn lines(frame: &Frame) -> Vec<(String, Span)> {
    fn line<T>(l: &Labelled<T>) -> (String, Span) {
        (label(&l.label).to_string(), l.range)
    }
    let mut lines = Vec::new();
    for entry in &frame.rows {
        match entry {
            RowsEntry::Row(row) => {
                lines.extend(row.thing.above.iter().map(line));
                lines.push(line(row));
                lines.extend(row.thing.below.iter().map(line));
            }
            RowsEntry::Resistors(r) => lines.push(line(r)),
            RowsEntry::Capacitors(c) => lines.push(line(c)),
            RowsEntry::CapacitorUnits(u) => lines.push(line(u)),
            RowsEntry::Diodes(d) => lines.push(line(d)),
            RowsEntry::Cells(c) => {
                lines.extend(c.thing.above.iter().map(line));
                lines.push(line(c));
                lines.extend(c.thing.below.iter().map(line));
            }
            RowsEntry::Rail(r) => lines.push(line(r)),
            RowsEntry::Track(t) => lines.push(line(t)),
        }
    }
    lines
}

/// The place of the line defined at `range` among `lines`.
fn line_at(lines: &[(String, Span)], range: Span) -> Option<usize> {
    lines.iter().position(|(_, r)| *r == range)
}

/// What each label of a track, a wire or a via on a wire names, of every
/// frame: the definitions of the tracks that it is or stands on, by their
/// ranges, every alternative's; and whether it is a track's label itself.
fn tracks_named(document: &Document) -> BTreeMap<String, (BTreeSet<Span>, bool)> {
    let mut named: BTreeMap<String, (BTreeSet<Span>, bool)> = BTreeMap::new();
    let mut add = |track: &Labelled<Track>| {
        let entry = named.entry(label(&track.label).to_string()).or_default();
        entry.0.insert(track.range);
        entry.1 = true;
        for wire in &track.thing.wires {
            if let Some(l) = &wire.label {
                named
                    .entry(l.value.clone())
                    .or_default()
                    .0
                    .insert(track.range);
            }
            for join in wire.thing.joins.iter().flat_map(joins) {
                if let Join::Via(via) = join
                    && let Some(l) = &via.label
                {
                    named
                        .entry(l.value.clone())
                        .or_default()
                        .0
                        .insert(track.range);
                }
            }
        }
    };
    for frame in &document.layout.frames {
        for entry in &frame.thing.rows {
            match entry {
                RowsEntry::Track(track) => add(track),
                _ => {
                    if let Some((above, below)) = own_tracks(entry) {
                        above.iter().chain(below).for_each(&mut add);
                    }
                }
            }
        }
    }
    named
}

/// A symmetry statement's `within`.
fn within(kind: &SymmetryKind) -> Option<&Within> {
    match kind {
        SymmetryKind::MirrorX { within, .. }
        | SymmetryKind::MirrorY { within, .. }
        | SymmetryKind::HalfTurn { within, .. } => within.as_ref(),
    }
}

fn within_mut(kind: &mut SymmetryKind) -> Option<&mut Within> {
    match kind {
        SymmetryKind::MirrorX { within, .. }
        | SymmetryKind::MirrorY { within, .. }
        | SymmetryKind::HalfTurn { within, .. } => within.as_mut(),
    }
}

/// The lines from `within`'s first to its last, as a set of definitions,
/// among `lines`, for each definition of its first and of its last, as
/// either may have alternatives, which a variant chooses between; `None`
/// where that first stands below that last. A variant's scope is one of
/// these, of the lines that exist there, so that an edit that keeps every
/// one keeps each variant's.
fn scopes(
    lines: &[(String, Span)],
    within: &Within,
) -> BTreeMap<(Span, Span), Option<BTreeSet<Span>>> {
    let defined = |name: &str| -> Vec<(usize, Span)> {
        lines
            .iter()
            .enumerate()
            .filter(|(_, (l, _))| l == name)
            .map(|(i, (_, r))| (i, *r))
            .collect()
    };
    let mut found = BTreeMap::new();
    for (first, fr) in defined(&within.first.name) {
        for (last, lr) in defined(&within.last.name) {
            let scope =
                (first <= last).then(|| lines[first..=last].iter().map(|(_, r)| *r).collect());
            found.insert((fr, lr), scope);
        }
    }
    found
}

/// Every reference to the track `from` renamed `to`: in `within`, a
/// `mirror_y`'s `about`, an ordered list and a `between_joins` of the
/// interface, the positions that take a track.
fn rename(document: &mut Document, from: &str, to: &str) {
    fn one<K>(r: &mut Ref<K>, from: &str, to: &str) {
        if r.name == from {
            r.name = to.to_string();
        }
    }
    for frame in &mut document.layout.frames {
        for symmetry in &mut frame.thing.symmetry {
            if let Some(within) = within_mut(&mut symmetry.kind) {
                one(&mut within.first, from, to);
                one(&mut within.last, from, to);
            }
            if let SymmetryKind::MirrorY {
                about: Some(about), ..
            } = &mut symmetry.kind
            {
                one(about, from, to);
            }
        }
    }
    for statement in &mut document.layout.statements {
        if let StatementKind::TopToBottom { items, .. } | StatementKind::LeftToRight { items, .. } =
            &mut statement.kind
        {
            for item in items {
                one(item, from, to);
            }
        }
    }
    fn rename_access(access: &mut AccessExpr, from: &str, to: &str) {
        match access {
            AccessExpr::BetweenJoins { first, last, .. } => {
                for end in [first.as_mut(), last.as_mut()] {
                    if let JoinEndpoint::Label(r) = end
                        && r.name == from
                    {
                        r.name = to.to_string();
                    }
                }
            }
            AccessExpr::Union { items, .. } => {
                for item in items {
                    rename_access(item, from, to);
                }
            }
            _ => {}
        }
    }
    if let Some(iface) = &mut document.layout.interface {
        for entry in &mut iface.ports {
            if let PortEntry::Port(port) = entry {
                match &mut port.body {
                    PortBody::Single(access) => rename_access(access, from, to),
                    PortBody::Sites { sites, .. } => {
                        for (_, access) in sites {
                            rename_access(access, from, to);
                        }
                    }
                }
            }
        }
        for g in &mut iface.guarantees {
            match &mut g.kind {
                GuaranteeKind::Continuable {
                    along: Some(access),
                    ..
                }
                | GuaranteeKind::Reaches {
                    along: Some(access),
                    ..
                } => {
                    rename_access(access, from, to);
                }
                _ => {}
            }
        }
    }
}

fn move_track(document: &Document, name: &str, to: &Place) -> Result<Document, Vec<Diagnostic>> {
    let (spot, track) = find(document, name)?;
    let (other, above) = match to {
        Place::Above(other) => (other, true),
        Place::Below(other) => (other, false),
    };
    let (target, _) = find(document, other)?;
    if target == spot {
        return Err(vec![Diagnostic::new(
            track.range,
            format!("`{name}` is moved against itself: a move names another track of its list"),
        )]);
    }
    same_list(document, (name, spot), (other, target), track.range)?;
    let mut moved: Vec<Labelled<Track>> =
        tracks(document, spot.list).into_iter().cloned().collect();
    let it = moved.remove(spot.at);
    let at = moved
        .iter()
        .position(|t| label(&t.label) == other)
        .expect("the target, of the same list");
    moved.insert(if above { at } else { at + 1 }, it);
    let mut after = document.clone();
    set_tracks(&mut after, spot.list, moved);
    let frame = spot.list.frame();
    let before_lines = lines(&document.layout.frames[frame].thing);
    let after_lines = lines(&after.layout.frames[frame].thing);
    let mut diagnostics = Vec::new();
    // A `top_to_bottom` keeps the order of each two of its tracks of the
    // frame, of every definition of each.
    let named = tracks_named(document);
    let none = (BTreeSet::new(), false);
    for statement in &document.layout.statements {
        let StatementKind::TopToBottom { items, .. } = &statement.kind else {
            continue;
        };
        let reversed = |a: &str, b: &str| {
            named.get(a).unwrap_or(&none).0.iter().any(|&ta| {
                named.get(b).unwrap_or(&none).0.iter().any(|&tb| {
                    matches!(
                        (
                            line_at(&before_lines, ta),
                            line_at(&before_lines, tb),
                            line_at(&after_lines, ta),
                            line_at(&after_lines, tb),
                        ),
                        (Some(x0), Some(y0), Some(x1), Some(y1)) if x0 < y0 && x1 > y1
                    )
                })
            })
        };
        if let Some((a, b)) = two_of(items).find(|(a, b)| reversed(&a.name, &b.name)) {
            diagnostics.push(Diagnostic::new(
                statement.range,
                format!(
                    "the move stands what this statement stands above the other, `{}` above \
                     `{}`, below it",
                    a.name, b.name
                ),
            ));
        }
    }
    // A symmetry statement compares the same lines, whichever of its first's
    // and its last's alternatives a variant takes.
    for symmetry in &document.layout.frames[frame].thing.symmetry {
        if let Some(within) = within(&symmetry.kind)
            && scopes(&before_lines, within) != scopes(&after_lines, within)
        {
            diagnostics.push(Diagnostic::new(
                symmetry.range,
                format!(
                    "the move changes the lines that this statement compares, from `{}` to `{}`: \
                     a move keeps the lines of each symmetry statement",
                    within.first.name, within.last.name
                ),
            ));
        }
    }
    if diagnostics.is_empty() {
        Ok(after)
    } else {
        Err(diagnostics)
    }
}

/// A `when`'s switches, each maybe under `not`, as a set.
fn terms(when: &Option<When>) -> BTreeSet<(bool, String)> {
    when.iter()
        .flat_map(|w| &w.terms)
        .map(|t| (t.negated, t.switch.value.clone()))
        .collect()
}

fn merge(
    document: &Document,
    upper: &str,
    lower: &str,
    order: &[Which],
) -> Result<Document, Vec<Diagnostic>> {
    let (su, u) = find(document, upper)?;
    let (sl, l) = find(document, lower)?;
    if su == sl {
        return Err(vec![Diagnostic::new(
            u.range,
            format!("the merge names `{upper}` twice: it merges two tracks"),
        )]);
    }
    same_list(document, (upper, su), (lower, sl), u.range)?;
    if su.at == sl.at + 1 {
        return Err(vec![Diagnostic::new(
            u.range,
            format!("`{upper}` stands below `{lower}`: a merge names the upper track first"),
        )]);
    }
    if sl.at != su.at + 1 {
        return Err(vec![Diagnostic::new(
            u.range,
            format!(
                "`{upper}` and `{lower}` aren't neighbours in {}: a merge takes two tracks next \
                 to each other, so move one beside the other first",
                describe(document, su.list)
            ),
        )]);
    }
    let mut diagnostics = Vec::new();
    if terms(&u.thing.entry.when) != terms(&l.thing.entry.when) {
        diagnostics.push(Diagnostic::new(
            l.range,
            format!(
                "`{upper}` and `{lower}` exist under different `when`s, and a track under one: \
                 give the two one `when` first"
            ),
        ));
    }
    let why = match (&u.thing.entry.why, &l.thing.entry.why) {
        (Some(a), Some(b)) if a.value != b.value => {
            diagnostics.push(Diagnostic::new(
                b.range,
                format!(
                    "`{upper}` and `{lower}` each have a `why`, and a track has one: write them \
                     as one first"
                ),
            ));
            None
        }
        (Some(a), _) => Some(a.clone()),
        (None, b) => b.clone(),
    };
    let count = |w: Which| order.iter().filter(|o| **o == w).count();
    if count(Which::Upper) != u.thing.wires.len() || count(Which::Lower) != l.thing.wires.len() {
        diagnostics.push(Diagnostic::new(
            u.range,
            format!(
                "the order names {} of `{upper}`'s wires and {} of `{lower}`'s, where they hold {} \
                 and {}: it names each wire of the two once, in the merged track's order",
                count(Which::Upper),
                count(Which::Lower),
                u.thing.wires.len(),
                l.thing.wires.len()
            ),
        ));
    }
    // The references to the two tracks.
    let frame = su.list.frame();
    let lines = lines(&document.layout.frames[frame].thing);
    for symmetry in &document.layout.frames[frame].thing.symmetry {
        let Some(within) = within(&symmetry.kind) else {
            continue;
        };
        // Of every alternative of its first and of its last.
        let split = scopes(&lines, within)
            .into_values()
            .flatten()
            .find(|scope| scope.contains(&u.range) != scope.contains(&l.range));
        if let Some(scope) = split {
            let (inside, outside) = if scope.contains(&u.range) {
                (upper, lower)
            } else {
                (lower, upper)
            };
            diagnostics.push(Diagnostic::new(
                symmetry.range,
                format!(
                    "this statement compares `{inside}`, between `{}` and `{}`, and not \
                     `{outside}`: the merged track would hold wires that it doesn't compare",
                    within.first.name, within.last.name
                ),
            ));
        }
    }
    // A statement's two sides overlap after the merge where both are of the
    // two tracks and one is a track, as the merged track holds the other.
    let named = tracks_named(document);
    let of_pair = |name: &str| {
        named
            .get(name)
            .is_some_and(|(t, _)| t.contains(&u.range) || t.contains(&l.range))
    };
    let track = |name: &str| named.get(name).is_some_and(|(_, track)| *track) && of_pair(name);
    for statement in &document.layout.statements {
        match &statement.kind {
            StatementKind::TopToBottom { items, .. } => {
                if let Some((a, b)) =
                    two_of(items).find(|(a, b)| of_pair(&a.name) && of_pair(&b.name))
                {
                    diagnostics.push(Diagnostic::new(
                        statement.range,
                        format!(
                            "this statement stands `{}` above `{}`, of `{upper}` and `{lower}`, \
                             which one track can't: its wires stand side by side",
                            a.name, b.name
                        ),
                    ));
                }
            }
            StatementKind::LeftToRight { items, .. } => {
                if let Some((a, b)) = two_of(items).find(|(a, b)| {
                    (track(&a.name) && of_pair(&b.name)) || (track(&b.name) && of_pair(&a.name))
                }) {
                    diagnostics.push(Diagnostic::new(
                        statement.range,
                        format!(
                            "this statement orders `{}` and `{}`, of `{upper}` and `{lower}`, \
                             which a merge makes one track that holds both",
                            a.name, b.name
                        ),
                    ));
                }
            }
            _ => {}
        }
    }
    fn check_merge_access(
        access: &AccessExpr,
        upper: &str,
        lower: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        match access {
            AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                if let (JoinEndpoint::Label(a), JoinEndpoint::Label(b)) =
                    (first.as_ref(), last.as_ref())
                    && ([a.name.as_str(), b.name.as_str()] == [upper, lower]
                        || [a.name.as_str(), b.name.as_str()] == [lower, upper])
                {
                    diagnostics.push(Diagnostic::new(
                        *range,
                        format!(
                            "`between_joins` on `{}` brackets `{upper}` and `{lower}`, which one \
                             track can't hold",
                            run.name
                        ),
                    ));
                }
            }
            AccessExpr::Union { items, .. } => {
                for item in items {
                    check_merge_access(item, upper, lower, diagnostics);
                }
            }
            _ => {}
        }
    }
    if let Some(iface) = &document.layout.interface {
        for entry in &iface.ports {
            if let PortEntry::Port(port) = entry {
                match &port.body {
                    PortBody::Single(access) => {
                        check_merge_access(access, upper, lower, &mut diagnostics);
                    }
                    PortBody::Sites { sites, .. } => {
                        for (_, access) in sites {
                            check_merge_access(access, upper, lower, &mut diagnostics);
                        }
                    }
                }
            }
        }
        for g in &iface.guarantees {
            match &g.kind {
                GuaranteeKind::Continuable {
                    along: Some(access),
                    ..
                }
                | GuaranteeKind::Reaches {
                    along: Some(access),
                    ..
                } => {
                    check_merge_access(access, upper, lower, &mut diagnostics);
                }
                _ => {}
            }
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    let (mut us, mut ls) = (u.thing.wires.iter(), l.thing.wires.iter());
    let wires = order
        .iter()
        .map(|which| match which {
            Which::Upper => us.next(),
            Which::Lower => ls.next(),
        })
        .map(|wire| wire.expect("an order of the two tracks' wires").clone())
        .collect();
    let merged = Labelled {
        label: u.label.clone(),
        thing: Track {
            wires,
            entry: Entry {
                why,
                when: u.thing.entry.when.clone(),
            },
            range: u.thing.range,
        },
        range: u.range,
    };
    let mut list: Vec<Labelled<Track>> = tracks(document, su.list).into_iter().cloned().collect();
    list.splice(su.at..=sl.at, [merged]);
    let mut after = document.clone();
    set_tracks(&mut after, su.list, list);
    rename(&mut after, lower, upper);
    // Two lists of which one ends with the one track and the other starts
    // with the other are one list of the merged track.
    if let Err((range, twice)) = lists::join_at(&mut after.layout.statements, upper) {
        return Err(vec![Diagnostic::new(
            range,
            format!(
                "this statement and an earlier one, one of `{upper}` and one of `{lower}`, would \
                 stand `{twice}` both before and after the merged track"
            ),
        )]);
    }
    Ok(after)
}

fn split(
    document: &Document,
    name: &str,
    places: &[usize],
    new: Which,
    written: &str,
) -> Result<Document, Vec<Diagnostic>> {
    let (spot, track) = find(document, name)?;
    let mut diagnostics = Vec::new();
    // The label as the reader reads it, normalized, so that it prints and
    // reads back as itself, and is free by the name that it reads as.
    let normalized = read::name(written);
    let new_label = normalized.as_deref().unwrap_or(written);
    match &normalized {
        None => diagnostics.push(Diagnostic::new(
            track.range,
            format!("`{written}` isn't a name that a label can be"),
        )),
        Some(label)
            if definitions(document).iter().any(|(l, ..)| l == label)
                || document.formulas.iter().any(|b| b.name.value == *label)
                || document.subcells.iter().any(|s| s.name.value == *label) =>
        {
            let reads = if label == written {
                String::new()
            } else {
                format!(", which reads as `{label}`,")
            };
            diagnostics.push(Diagnostic::new(
                track.range,
                format!(
                    "`{written}`{reads} is bound already: the new track's label is a free name"
                ),
            ));
        }
        Some(_) => {}
    }
    let wires = &track.thing.wires;
    let other = match new {
        Which::Upper => Which::Lower,
        Which::Lower => Which::Upper,
    };
    // Of each wire, the track that it goes to.
    let order: Vec<Which> = (0..wires.len())
        .map(|i| if places.contains(&i) { new } else { other })
        .collect();
    if let Some(beyond) = places.iter().find(|&&i| i >= wires.len()) {
        diagnostics.push(Diagnostic::new(
            track.range,
            format!(
                "`{name}` has no wire at the place {}: it holds {}",
                beyond + 1,
                wires.len()
            ),
        ));
    } else if !order.contains(&new) || !order.contains(&other) {
        diagnostics.push(Diagnostic::new(
            track.range,
            format!(
                "the split leaves no wire on `{name}`, or none on the new track: it puts each \
                 wire on one of two tracks, and one at least on each"
            ),
        ));
    }
    let order = &order;
    let frame = spot.list.frame();
    for symmetry in &document.layout.frames[frame].thing.symmetry {
        if let SymmetryKind::MirrorY {
            about: Some(about), ..
        } = &symmetry.kind
            && about.name == name
        {
            diagnostics.push(Diagnostic::new(
                symmetry.range,
                format!(
                    "this statement's axis lies on `{name}`, which the split would make two \
                     tracks: split the tracks around it instead"
                ),
            ));
        }
    }
    let mut after = document.clone();
    // Rewrite `between_joins(col, track, ...)` references in `interface(...)`
    // when a track referenced by an endpoint is split.
    #[allow(clippy::too_many_arguments)]
    fn split_access(
        access: &mut AccessExpr,
        wires: &[Labelled<Wire>],
        order: &[Which],
        new: Which,
        name: &str,
        new_label: &str,
        diagnostics: &mut Vec<Diagnostic>,
    ) {
        match access {
            AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                let run_label = run.name.as_str();
                let goes: BTreeSet<Which> = wires
                    .iter()
                    .zip(order)
                    .filter(|(wire, _)| {
                        wire.thing
                            .joins
                            .iter()
                            .flat_map(joins)
                            .any(|join| match join {
                                Join::Column(c) => c.name == run_label,
                                Join::Via(via) => via.thing.column.name == run_label,
                                _ => false,
                            })
                    })
                    .map(|(_, which)| *which)
                    .collect();
                for end in [first.as_mut(), last.as_mut()] {
                    if let JoinEndpoint::Label(r) = end
                        && r.name == name
                    {
                        if goes.len() > 1 {
                            diagnostics.push(Diagnostic::new(
                                *range,
                                format!(
                                    "`between_joins` on `{run_label}` ends at `{name}`, whose \
                                     joins with it the split would put on both tracks"
                                ),
                            ));
                        } else if goes.contains(&new) {
                            r.name = new_label.to_string();
                        }
                    }
                }
            }
            AccessExpr::Union { items, .. } => {
                for item in items {
                    split_access(item, wires, order, new, name, new_label, diagnostics);
                }
            }
            _ => {}
        }
    }
    if let Some(iface) = &mut after.layout.interface {
        for entry in &mut iface.ports {
            if let PortEntry::Port(port) = entry {
                match &mut port.body {
                    PortBody::Single(access) => {
                        split_access(access, wires, order, new, name, new_label, &mut diagnostics);
                    }
                    PortBody::Sites { sites, .. } => {
                        for (_, access) in sites {
                            split_access(
                                access,
                                wires,
                                order,
                                new,
                                name,
                                new_label,
                                &mut diagnostics,
                            );
                        }
                    }
                }
            }
        }
        for g in &mut iface.guarantees {
            match &mut g.kind {
                GuaranteeKind::Continuable {
                    along: Some(access),
                    ..
                }
                | GuaranteeKind::Reaches {
                    along: Some(access),
                    ..
                } => {
                    split_access(access, wires, order, new, name, new_label, &mut diagnostics);
                }
                _ => {}
            }
        }
    }
    if !diagnostics.is_empty() {
        return Err(diagnostics);
    }
    // A `within` that ends at the track takes the new track in too.
    for symmetry in &mut after.layout.frames[frame].thing.symmetry {
        if let Some(within) = within_mut(&mut symmetry.kind) {
            match new {
                Which::Upper if within.first.name == name => {
                    within.first.name = new_label.to_string();
                }
                Which::Lower if within.last.name == name => {
                    within.last.name = new_label.to_string();
                }
                _ => {}
            }
        }
    }
    // An order of the track's holds of both tracks.
    let mut statements = Vec::new();
    for statement in &after.layout.statements {
        statements.push(statement.clone());
        let mut copy = statement.clone();
        if let StatementKind::TopToBottom { items, .. } | StatementKind::LeftToRight { items, .. } =
            &mut copy.kind
            && let Some(item) = items.iter_mut().find(|item| item.name == name)
        {
            item.name = new_label.to_string();
            statements.push(copy);
        }
    }
    after.layout.statements = statements;
    let part = |which: Which| -> Vec<Labelled<Wire>> {
        wires
            .iter()
            .zip(order)
            .filter(|(_, w)| **w == which)
            .map(|(wire, _)| wire.clone())
            .collect()
    };
    let mut kept = track.clone();
    kept.thing.wires = part(other);
    let made = Labelled {
        label: Some(Spanned {
            value: new_label.to_string(),
            range: track.label.as_ref().map_or(track.range, |l| l.range),
        }),
        thing: Track {
            wires: part(new),
            entry: Entry {
                why: None,
                when: track.thing.entry.when.clone(),
            },
            range: track.thing.range,
        },
        range: track.range,
    };
    let mut list: Vec<Labelled<Track>> = tracks(document, spot.list).into_iter().cloned().collect();
    let pair = match new {
        Which::Upper => [made, kept],
        Which::Lower => [kept, made],
    };
    list.splice(spot.at..=spot.at, pair);
    set_tracks(&mut after, spot.list, list);
    Ok(after)
}
