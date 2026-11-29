// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Write-back: what a freed lowering chose of its tracks' heights, as track
//! edits of the diagram's text (stick_format.md, "Editing tracks"), which
//! `stick_frontend::edit` makes and checks, so that every proposal is a
//! text that the front end accepts, lowered strictly
//! (proposals/done/stick_blocks.md, step 6b).
//!
//! Of each list of freed tracks, by the heights at which the lowering stood
//! each wire, a wire by its run's stops, so a wire without a horizontal
//! piece too:
//!
//! 1. **Splits.** A track whose wires stand on both sides of another track
//!    of its list is split: its wires below the other track's lowest go to
//!    a new track just below it, labelled after it, until none is.
//! 2. **Moves.** The tracks are ordered by their middle heights, top to
//!    bottom, ties and tracks that don't stand in the variant keeping their
//!    order: one that doesn't stand stays below the track before it.
//! 3. **Merges.** Two neighbouring tracks whose wires' heights overlap and
//!    of which no wire of one and wire of the other pass each other on a
//!    layer, their x-extents overlapping, are merged, their wires ordered
//!    by their left ends, each track's in its own order; where that order
//!    can't hold both, they aren't.
//!
//! The edits are made in that order, splits, moves and merges, list by
//! list in the order of the text, as one sequence.

use std::collections::{BTreeMap, BTreeSet};

use stick_frontend::{Document, Edit, Labelled, Place, RowsEntry, Track, Which, bound_names};

use crate::channels::channels;
use draw_report_rust_proto::ledare::stick::search::DrawReport;

/// Where a lowering stood a wire: its run's height, its stops' leftmost
/// and rightmost x, and its layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    /// Its height.
    pub y: i64,
    /// Its leftmost stop's x.
    pub x_low: i64,
    /// Its rightmost stop's x.
    pub x_high: i64,
    /// Its layer.
    pub layer: String,
}

/// A track of a list where a lowering stood it: its label and its wires in
/// their written order, each where it stands, `None` where it doesn't, as
/// in a variant without it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// Its label.
    pub label: String,
    /// Its wires.
    pub wires: Vec<Option<At>>,
}

impl Placed {
    /// The lowest and the highest of its wires' heights, if any stands.
    pub(crate) fn heights(&self) -> Option<(i64, i64)> {
        let ys = self.wires.iter().flatten().map(|at| at.y);
        let low = ys.clone().min()?;
        Some((low, ys.max()?))
    }
}

/// The edits that make the list `tracks`, top to bottom as written, stand
/// as their wires stand, splits, moves and merges (the module's rules);
/// `fresh` gives a new track's label of the label of the track that it is
/// split from.
pub fn list_edits(tracks: &[Placed], fresh: &mut impl FnMut(&str) -> String) -> Vec<Edit> {
    let mut edits = Vec::new();
    let mut model: Vec<Placed> = tracks.to_vec();
    // Splits, until no track stands on both sides of another.
    while let Some((t, low)) = straddling(&model) {
        let (stay, go): (Vec<_>, Vec<_>) = model[t]
            .wires
            .iter()
            .cloned()
            .enumerate()
            .partition(|(_, at)| at.as_ref().is_none_or(|at| at.y >= low));
        let label = fresh(&model[t].label);
        edits.push(Edit::Split {
            track: model[t].label.clone(),
            wires: go.iter().map(|(i, _)| *i).collect(),
            new: Which::Lower,
            label: label.clone(),
        });
        model[t].wires = stay.into_iter().map(|(_, at)| at).collect();
        model.insert(
            t + 1,
            Placed {
                label,
                wires: go.into_iter().map(|(_, at)| at).collect(),
            },
        );
    }
    // Moves, to the order of the middle heights.
    let mut keyed: Vec<(i64, usize)> = Vec::new();
    let mut last = i64::MAX;
    for (i, track) in model.iter().enumerate() {
        if let Some((low, high)) = track.heights() {
            last = low + (high - low) / 2;
        }
        keyed.push((last, i));
    }
    keyed.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let target: Vec<Placed> = keyed.iter().map(|&(_, i)| model[i].clone()).collect();
    let mut current: Vec<String> = model.iter().map(|t| t.label.clone()).collect();
    for (i, track) in target.iter().enumerate() {
        if current[i] == track.label {
            continue;
        }
        edits.push(Edit::Move {
            track: track.label.clone(),
            to: Place::Above(current[i].clone()),
        });
        let from = current
            .iter()
            .position(|l| *l == track.label)
            .expect("a track of the list");
        let moved = current.remove(from);
        current.insert(i, moved);
    }
    // Merges of neighbours, top to bottom.
    let mut merged: Option<Placed> = None;
    for track in target {
        let Some(upper) = merged.take() else {
            merged = Some(track);
            continue;
        };
        match merge_order(&upper, &track, true) {
            Some(order) => {
                edits.push(Edit::Merge {
                    upper: upper.label.clone(),
                    lower: track.label.clone(),
                    order: order.clone(),
                });
                let (mut us, mut ls) = (upper.wires.iter(), track.wires.iter());
                let wires = order
                    .iter()
                    .map(|which| match which {
                        Which::Upper => us.next(),
                        Which::Lower => ls.next(),
                    })
                    .map(|at| at.expect("an order of the two tracks' wires").clone())
                    .collect();
                merged = Some(Placed {
                    label: upper.label,
                    wires,
                });
            }
            None => merged = Some(track),
        }
    }
    edits
}

/// The first track of `model`, in its order, whose wires stand on both
/// sides of another's, with that other track's lowest height.
fn straddling(model: &[Placed]) -> Option<(usize, i64)> {
    for (t, track) in model.iter().enumerate() {
        for (u, other) in model.iter().enumerate() {
            if t == u {
                continue;
            }
            let Some((low, high)) = other.heights() else {
                continue;
            };
            let ys: Vec<i64> = track.wires.iter().flatten().map(|at| at.y).collect();
            if ys.iter().any(|&y| y > high) && ys.iter().any(|&y| y < low) {
                return Some((t, low));
            }
        }
    }
    None
}

/// The order of the merge of `upper` and `lower`, of each wire of the
/// merged track which track it is of, where the two stand at overlapping
/// heights, if `heights` asks it, no wire of one and wire of the other pass
/// each other, and their wires ordered by their left ends keep each
/// track's own order; `None` where not.
pub(crate) fn merge_order(upper: &Placed, lower: &Placed, heights: bool) -> Option<Vec<Which>> {
    let (ul, uh) = upper.heights()?;
    let (ll, lh) = lower.heights()?;
    if heights && (ul > lh || ll > uh) {
        return None;
    }
    for a in upper.wires.iter().flatten() {
        for b in lower.wires.iter().flatten() {
            if a.layer == b.layer && a.x_low < b.x_high && b.x_low < a.x_high {
                return None;
            }
        }
    }
    // Each wire's key, its left end, or a wire's that doesn't stand that of
    // the one before it in its track.
    let keys = |wires: &[Option<At>]| -> Vec<i64> {
        let mut last = i64::MIN;
        wires
            .iter()
            .map(|at| {
                if let Some(at) = at {
                    last = at.x_low;
                }
                last
            })
            .collect()
    };
    let (ku, kl) = (keys(&upper.wires), keys(&lower.wires));
    let (mut i, mut j) = (0, 0);
    let mut order = Vec::new();
    let mut lefts = Vec::new();
    while i < ku.len() || j < kl.len() {
        let take_upper = j == kl.len() || (i < ku.len() && ku[i] <= kl[j]);
        if take_upper {
            order.push(Which::Upper);
            if let Some(at) = &upper.wires[i] {
                lefts.push(at.x_low);
            }
            i += 1;
        } else {
            order.push(Which::Lower);
            if let Some(at) = &lower.wires[j] {
                lefts.push(at.x_low);
            }
            j += 1;
        }
    }
    lefts.windows(2).all(|w| w[0] <= w[1]).then_some(order)
}

/// Every track of `document` by its label, its first definition where it
/// has alternatives, which an edit then refuses.
fn tracks_of(document: &Document) -> BTreeMap<String, &Labelled<Track>> {
    let mut found = BTreeMap::new();
    for frame in &document.layout.frames {
        for entry in &frame.thing.rows {
            let tracks: Vec<&Labelled<Track>> = match entry {
                RowsEntry::Track(track) => vec![track],
                RowsEntry::Row(row) => row.thing.above.iter().chain(&row.thing.below).collect(),
                RowsEntry::Cells(row) => row.thing.above.iter().chain(&row.thing.below).collect(),
                _ => Vec::new(),
            };
            for track in tracks {
                if let Some(label) = &track.label {
                    found.entry(label.value.clone()).or_insert(track);
                }
            }
        }
    }
    found
}

/// A channel's list where a lowering stood its tracks.
pub(crate) struct PlacedList {
    /// The channel's name ("between `a` and `b`").
    pub channel: String,
    /// The list, in words: "the channel's run", "`r`'s `above`".
    pub list: String,
    /// Its tracks, top to bottom as written, where each stood.
    pub tracks: Vec<Placed>,
}

/// Each channel's lists of `document`, the text that `report` was drawn
/// from, where its lowering stood their tracks, in the order of the text,
/// channels and lists.
pub(crate) fn placed_lists(document: &Document, report: &DrawReport) -> Vec<Vec<PlacedList>> {
    // Where each wire stood, by its track and its definition's range.
    let mut stood: BTreeMap<(String, u32, u32), At> = BTreeMap::new();
    for frame in &report.frames {
        for track in &frame.tracks {
            for wire in &track.wires {
                stood.insert(
                    (track.label.clone(), wire.start, wire.end),
                    At {
                        y: wire.y,
                        x_low: wire.x_low,
                        x_high: wire.x_high,
                        layer: wire.layer.clone(),
                    },
                );
            }
        }
    }
    let tracks = tracks_of(document);
    channels(document)
        .into_iter()
        .map(|channel| {
            channel
                .lists
                .iter()
                .map(|list| PlacedList {
                    channel: channel.name.clone(),
                    list: match &list.place {
                        crate::channels::Place::Run => "the channel's run".to_string(),
                        crate::channels::Place::Above(row) => format!("`{row}`'s `above`"),
                        crate::channels::Place::Below(row) => format!("`{row}`'s `below`"),
                    },
                    tracks: list
                        .tracks
                        .iter()
                        .map(|label| Placed {
                            label: label.clone(),
                            wires: tracks.get(label).map_or_else(Vec::new, |track| {
                                track
                                    .thing
                                    .wires
                                    .iter()
                                    .map(|wire| {
                                        stood
                                            .get(&(label.clone(), wire.range.start, wire.range.end))
                                            .cloned()
                                    })
                                    .collect()
                            }),
                        })
                        .collect(),
                })
                .collect()
        })
        .collect()
}

/// A new label maker for `document`: of a track's label, the first of
/// `<label>_2`, `<label>_3`, ... that nothing binds, nor an earlier call
/// gave.
pub(crate) fn fresh_labels(document: &Document) -> impl FnMut(&str) -> String {
    let mut bound: BTreeSet<String> = bound_names(document);
    move |base: &str| -> String {
        let name = (2..)
            .map(|k| format!("{base}_{k}"))
            .find(|name| !bound.contains(name))
            .expect("a free name");
        bound.insert(name.clone());
        name
    }
}

/// The edits that write back what the freed lowering of `report` chose of
/// the lists whose tracks `frees` all frees, of `document`, the text that
/// it was drawn from: each list's (`list_edits`), lists in the order of the
/// text, a split's new track labelled after its track, `_2` on, by the first
/// name free.
pub fn write_back(
    document: &Document,
    report: &DrawReport,
    frees: impl Fn(&str) -> bool,
) -> Vec<Edit> {
    let mut fresh = fresh_labels(document);
    let mut edits = Vec::new();
    for lists in placed_lists(document, report) {
        for list in lists {
            if !list.tracks.iter().all(|t| frees(&t.label)) {
                continue;
            }
            edits.extend(list_edits(&list.tracks, &mut fresh));
        }
    }
    edits
}

/// A track of a freed solve that stood beyond its list, among another
/// list's tracks of its channel, which no track edit can move it to
/// (stick_format.md, "Editing tracks"): a track of a row's `above` among
/// the run above the row, say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inexpressible {
    /// Its channel's name.
    pub channel: String,
    /// The track's label.
    pub track: String,
    /// Its list, in words.
    pub list: String,
    /// The track of the list written above its own that one of its wires
    /// stood above.
    pub beyond: String,
}

/// The tracks of `report`'s freed solve, of the channels whose tracks
/// `frees` all frees, that stood beyond their lists: of two lists of a
/// channel, one written above the other, each track of the lower list of
/// which a wire stood above a wire of a track of the upper list on their
/// common layer, each wire at its run's height, a wire without a horizontal
/// piece at its stops', as the write-back counts it. No edit keeps such
/// heights: a track stays in its list, and the strict order binds the two
/// lists' tracks on their common layers. Each such track once, with the
/// first track of the upper list that it stood beyond.
pub fn inexpressible(
    document: &Document,
    report: &DrawReport,
    frees: impl Fn(&str) -> bool,
) -> Vec<Inexpressible> {
    let mut found = Vec::new();
    for lists in placed_lists(document, report) {
        if !lists
            .iter()
            .flat_map(|l| &l.tracks)
            .all(|t| frees(&t.label))
        {
            continue;
        }
        for (j, lower) in lists.iter().enumerate() {
            for track in &lower.tracks {
                let beyond = lists[..j].iter().flat_map(|l| &l.tracks).find(|up| {
                    track.wires.iter().flatten().any(|w| {
                        up.wires
                            .iter()
                            .flatten()
                            .any(|u| u.layer == w.layer && w.y > u.y)
                    })
                });
                if let Some(up) = beyond {
                    found.push(Inexpressible {
                        channel: lower.channel.clone(),
                        track: track.label.clone(),
                        list: lower.list.clone(),
                        beyond: up.label.clone(),
                    });
                }
            }
        }
    }
    found
}
