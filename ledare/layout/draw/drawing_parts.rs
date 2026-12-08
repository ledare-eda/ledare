// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The parts of a drawing that its graph's names belong to, which the
//! lowering's narrowing of a conflict drops whole before it drops rows, and
//! by which a conflict's words count its rows (lowering.proto's `Parts`;
//! decisions/routing.md, "An infeasible lowering reports a conflict: ...").
//! Two levels: a stick diagram's frames, where it has several, and then its
//! items, each a thing that the diagram writes once.
//!
//! An item is the track or the column that holds a node of the graph, as the
//! open pairs of a work limit's words are grouped (`holders`), each node of
//! all that hold it and a segment of the holder of both its ends; else, of an
//! object of the placed rows, its band (`Origin.row`), with the band's
//! offset, `$row.<band>`; else the entry that makes the name, by its text
//! range (`Origin`'s `start` and `end`), as a strap, a statement or a
//! script's word's call. A frame's members are its items', its tracks' and
//! columns' and those whose entries stand within its `frame(...)`, and its
//! offset, `$frame.<name>`. What the layout itself writes, as a strap
//! between frames, is of no frame. A script's drawing has no frames' tracks
//! or columns, and its words' calls stand anywhere in its text, so it has
//! items alone. Each level's parts stand in the diagram's order: the
//! frames left to right, the tracks and the columns as the index gives them,
//! then the bands and entries in the order that the expansion names them.

use std::collections::{BTreeMap, HashMap};

use conflicts::{Part, Parts};
use expansion_rust_proto::ledare::stick::Expanded;

/// What an item is, which its words say.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A track, by its label.
    Track(String),
    /// A column, by its label.
    Column(String),
    /// A band of the placed rows, by its label (`Origin.row`).
    Band(String),
    /// The entry of the diagram's or the script's text that makes its
    /// names, by the first of them, with its range in bytes.
    Entry {
        first: String,
        start: usize,
        end: usize,
    },
}

/// One of a drawing's items.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    /// The names of the graph's and the lowering's own variables' points
    /// that are of it, in the order found, each once.
    pub members: Vec<String>,
    /// Its frame's place among `DrawingParts::frames`, none where it is the
    /// layout's own or the drawing has no frames.
    pub frame: Option<usize>,
}

impl Item {
    /// Its name as the request gives it and a conflict gives it back: its
    /// words without a place.
    pub fn key(&self) -> String {
        match &self.kind {
            Kind::Track(label) => format!("the track `{label}`"),
            Kind::Column(label) => format!("the column `{label}`"),
            Kind::Band(label) => format!("the band `{label}`"),
            Kind::Entry { first, .. } => format!("the entry that makes {first}"),
        }
    }
}

/// One of a diagram's frames.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// Its name as the rows' declarations give it (`FrameIndex.name`).
    pub name: String,
    pub start: usize,
    pub end: usize,
    pub members: Vec<String>,
}

impl Frame {
    /// Its name as the request gives it and a conflict gives it back.
    pub fn key(&self) -> String {
        format!("the frame `{}`", self.name)
    }
}

/// A drawing's frames, where it is a diagram of several, and its items.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DrawingParts {
    pub frames: Vec<Frame>,
    pub items: Vec<Item>,
}

impl DrawingParts {
    /// The parts of `expanded`, a script's where `script`.
    pub fn of(expanded: &Expanded, script: bool) -> DrawingParts {
        let mut frames: Vec<Frame> = Vec::new();
        if !script && expanded.frames.len() > 1 {
            for frame in &expanded.frames {
                frames.push(Frame {
                    name: frame.name.clone(),
                    start: frame.start as usize,
                    end: frame.end as usize,
                    members: Vec::new(),
                });
            }
        }
        // The frame whose definition holds the text range `start..end`.
        let within = |frames: &[Frame], start: usize, end: usize| -> Option<usize> {
            frames
                .iter()
                .position(|f| f.start <= start && end <= f.end && f.start < f.end)
        };
        let mut items: Vec<Item> = Vec::new();
        // Each name's items, by their places, as found.
        let mut of: HashMap<String, Vec<usize>> = HashMap::new();
        if !script {
            for (f, frame) in expanded.frames.iter().enumerate() {
                let frame_of = (!frames.is_empty()).then_some(f);
                for track in &frame.tracks {
                    items.push(Item {
                        kind: Kind::Track(track.label.clone()),
                        members: Vec::new(),
                        frame: frame_of,
                    });
                    let at = items.len() - 1;
                    for wire in &track.wires {
                        for stop in &wire.stops {
                            add(&mut items, &mut of, at, stop);
                        }
                    }
                }
                for column in &frame.columns {
                    items.push(Item {
                        kind: Kind::Column(column.label.clone()),
                        members: Vec::new(),
                        frame: frame_of,
                    });
                    let at = items.len() - 1;
                    for node in &column.nodes {
                        add(&mut items, &mut of, at, node);
                    }
                }
            }
        }
        // A segment of the holder of both its ends, a track's run or a
        // column's piece; one whose ends no one holder holds, as a strap's
        // piece from its landing to a column, or a column's from its
        // station to a track, is of what makes it, below, never of one end's
        // holder alone, which would put a strap between frames in one
        // frame's column (Sol's review of #301).
        let segments = expanded
            .graph
            .as_option()
            .map(|graph| graph.segments.as_slice())
            .unwrap_or_default();
        let held: HashMap<String, Vec<usize>> = of.clone();
        for segment in segments {
            let none = Vec::new();
            let start = held.get(&segment.start).unwrap_or(&none);
            let end = held.get(&segment.end).unwrap_or(&none);
            if let Some(&at) = start.iter().find(|at| end.contains(at)) {
                add(&mut items, &mut of, at, &segment.name);
            }
        }
        // The rest: a placed row's object of its band, any other name of
        // the entry that makes it.
        let mut bands: BTreeMap<String, usize> = BTreeMap::new();
        let mut entries: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for origin in &expanded.provenance {
            if of.contains_key(&origin.name) {
                continue;
            }
            let (start, end) = (origin.start as usize, origin.end as usize);
            let frame = within(&frames, start, end);
            let at = if !origin.row.is_empty() {
                *bands.entry(origin.row.clone()).or_insert_with(|| {
                    items.push(Item {
                        kind: Kind::Band(origin.row.clone()),
                        members: Vec::new(),
                        frame,
                    });
                    items.len() - 1
                })
            } else {
                *entries.entry((start, end)).or_insert_with(|| {
                    items.push(Item {
                        kind: Kind::Entry {
                            first: origin.name.clone(),
                            start,
                            end,
                        },
                        members: Vec::new(),
                        frame,
                    });
                    items.len() - 1
                })
            };
            add(&mut items, &mut of, at, &origin.name);
            if !origin.row.is_empty() {
                add(&mut items, &mut of, at, &format!("$row.{}", origin.row));
            }
        }
        // Each frame's members: its items', each once, and its offset.
        for item in &items {
            if let Some(f) = item.frame {
                for member in &item.members {
                    if !frames[f].members.contains(member) {
                        frames[f].members.push(member.clone());
                    }
                }
            }
        }
        for frame in &mut frames {
            if !frame.name.is_empty() {
                frame.members.push(format!("$frame.{}", frame.name));
            }
        }
        DrawingParts { frames, items }
    }

    /// Whether it has a level of frames, the first.
    pub fn framed(&self) -> bool {
        !self.frames.is_empty()
    }

    /// As the request gives them: the frames' level where it has one, then
    /// the items'; none where it has no item.
    pub fn parts(&self) -> Parts {
        if self.items.is_empty() {
            return Parts::default();
        }
        let mut levels = Vec::new();
        if self.framed() {
            levels.push(
                self.frames
                    .iter()
                    .map(|frame| Part {
                        name: frame.key(),
                        members: frame.members.clone(),
                    })
                    .collect(),
            );
        }
        levels.push(
            self.items
                .iter()
                .map(|item| Part {
                    name: item.key(),
                    members: item.members.clone(),
                })
                .collect(),
        );
        Parts { levels }
    }
}

/// `name` made a member of the item at `at`, once, as `of` keeps each
/// name's items.
fn add(items: &mut [Item], of: &mut HashMap<String, Vec<usize>>, at: usize, name: &str) {
    let places = of.entry(name.to_string()).or_default();
    if !places.contains(&at) {
        places.push(at);
        items[at].members.push(name.to_string());
    }
}

#[cfg(test)]
#[path = "drawing_parts_tests.rs"]
mod tests;
