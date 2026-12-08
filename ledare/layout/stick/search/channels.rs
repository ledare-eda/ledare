// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A diagram's channels and the lists of tracks in them, as the search
//! frees and edits them (proposals/done/stick_blocks.md, step 6b).
//!
//! A list is what a track edit keeps a track in (stick_format.md, "Editing
//! tracks"): the run of tracks in a frame's `rows` between two bands, or a
//! row's `above` or `below`. A channel is what the search frees at once:
//! the tracks between two neighbouring bands of `rows`, a row's `above`
//! going with the channel above the row and its `below` with the one below
//! it, so that every track of a frame is in one channel.

use stick_frontend::{Document, Labelled, RowsEntry, Track};

/// Where a list stands in its frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// A run of tracks in `rows`.
    Run,
    /// The `above` of the row of this label.
    Above(String),
    /// Its `below`.
    Below(String),
}

/// A list of tracks, by their labels, top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct List {
    /// Where it stands.
    pub place: Place,
    /// Its tracks' labels, top to bottom.
    pub tracks: Vec<String>,
}

/// A channel: its frame, its name in the diagram's words, and its lists,
/// top to bottom.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    /// Its frame's index in `frames`.
    pub frame: usize,
    /// "between `a` and `b`", by the bands around it, "the frame's top" or
    /// "the frame's bottom" for an edge.
    pub name: String,
    /// Its lists, top to bottom: those of the rows' `below` and `above`
    /// around it and its runs, of which one at most stands in `rows`.
    pub lists: Vec<List>,
}

impl Channel {
    /// Its tracks' labels, top to bottom.
    pub fn tracks(&self) -> impl Iterator<Item = &String> {
        self.lists.iter().flat_map(|list| &list.tracks)
    }
}

fn label<T>(labelled: &Labelled<T>) -> String {
    labelled
        .label
        .as_ref()
        .map_or_else(String::new, |l| l.value.clone())
}

fn labels(tracks: &[Labelled<Track>]) -> Vec<String> {
    tracks.iter().map(label).collect()
}

/// Every channel of `document`'s frames, frames left to right, each top to
/// bottom, those without a track left out.
pub fn channels(document: &Document) -> Vec<Channel> {
    let mut found = Vec::new();
    for (frame, labelled) in document.layout.frames.iter().enumerate() {
        let mut above = "the frame's top".to_string();
        let mut lists: Vec<List> = Vec::new();
        let close = |lists: &mut Vec<List>, above: &str, below: &str, found: &mut Vec<Channel>| {
            let kept: Vec<List> = std::mem::take(lists)
                .into_iter()
                .filter(|list| !list.tracks.is_empty())
                .collect();
            if !kept.is_empty() {
                found.push(Channel {
                    frame,
                    name: format!("between {above} and {below}"),
                    lists: kept,
                });
            }
        };
        for entry in &labelled.thing.rows {
            let band = match entry {
                RowsEntry::Track(track) => {
                    match lists.last_mut() {
                        Some(List {
                            place: Place::Run,
                            tracks,
                        }) => tracks.push(label(track)),
                        _ => lists.push(List {
                            place: Place::Run,
                            tracks: vec![label(track)],
                        }),
                    }
                    continue;
                }
                RowsEntry::Row(_) | RowsEntry::Cells(_) => {
                    // A row's own tracks, a row of cells' too.
                    let (name, own_above, own_below) = match entry {
                        RowsEntry::Row(row) => (label(row), &row.thing.above, &row.thing.below),
                        RowsEntry::Cells(c) => (label(c), &c.thing.above, &c.thing.below),
                        _ => unreachable!("a row or a row of cells"),
                    };
                    lists.push(List {
                        place: Place::Above(name.clone()),
                        tracks: labels(own_above),
                    });
                    let band = format!("`{name}`");
                    close(&mut lists, &above, &band, &mut found);
                    lists.push(List {
                        place: Place::Below(name),
                        tracks: labels(own_below),
                    });
                    above = band;
                    continue;
                }
                RowsEntry::Resistors(r) => label(r),
                RowsEntry::Capacitors(c) => label(c),
                RowsEntry::CapacitorUnits(u) => label(u),
                RowsEntry::Diodes(d) => label(d),
                RowsEntry::Rail(r) => label(r),
            };
            let band = format!("`{band}`");
            close(&mut lists, &above, &band, &mut found);
            above = band;
        }
        close(&mut lists, &above, "the frame's bottom", &mut found);
    }
    found
}
