// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The heights of several frames' lines in Logical, solved together.
//!
//! solve_y.rs stacks each frame's lines, its rows and its tracks, on its own.
//! Three kinds of the graph's constraints relate lines of two frames: an order up
//! and down; a piece of a column, whose ends stand one above the other; and a
//! straight run across, which stands at one height wherever it lands. [`hold`]
//! places the frames that these relate so that each holds.
//!
//! Every constraint is a least difference of two heights. Within a frame, each
//! line stands above the next by at least the gap of the frame's own stack.
//! Between frames, the upper thing stands above the lower one by what two tracks
//! of one channel keep, from where each stands: a track's middle, a pin's place
//! in its row, or a row's edge. So a line can stand between two lines of
//! another frame, whose gap grows for it. Two things of one run share a height,
//! a pin anywhere between its ends. The system has a solution unless differences
//! that must be positive make a cycle; a longest path finds either.
//!
//! Some of what is asked gives way. Where a cycle runs through one of these, what
//! comes first here is left out, and only then is a cycle a contradiction of the
//! inputs, which is reported by its constraints, and one of its orders is left
//! out:
//!
//! - heights that a parent promises equal (`align_lines`) and the middles of what
//!   one run lands on are equal: of an equality, the direction that the cycle runs
//!   through is left out, and the other stays;
//! - the heights within a row stay as the row draws them, and else the row grows
//!   between them, which no block needs yet;
//! - a row and its own tracks, and cells that abut, stay next to each other.
//!
//! The longest paths give the least total height that holds all. At that height,
//! and by the same means, every gap of a frame stays as its own stack has it, so
//! that lines that nothing parts stay together, and two runs that would lie on
//! each other ([`Relations::crowded`]) stand apart, as they stand or else the
//! other way round; where a cycle runs through both, the gap gives way. Two runs
//! that no order at that height parts take the height that they need. What room
//! is left then goes half above and half under: each line stands midway between
//! its lowest and its highest place, which holds every constraint, as both do.
//!
//! Frames that nothing relates stay as solve_y.rs stands them, and so do those of
//! a related group whose relations all hold there already.

use std::collections::{BTreeMap, BTreeSet};

use graph_rust_proto::ledare::routing::{node, segment, spatial_order};
use placed_rust_proto::ledare::rows::contact;

use super::constraints::Equivalences;
use super::solve_y::YPlacement;
use super::tracks::TracksData;
use super::{OrdersHeld, PlaceInput, RowKind, UnionFind};

/// Where in a line, a row or a track, a thing stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum At {
    /// In its middle, as every node of a track and a rail's pin.
    Middle,
    /// At its top or its bottom edge.
    Top,
    Bottom,
    /// In a row, midway between these two heights as placed, in nanometres.
    Nm(f64, f64),
}

/// A place in a line, a row or a track by its name, or in a line of its own,
/// a height that wires share and that no row or track gives.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Spot {
    pub(super) line: String,
    pub(super) at: At,
}

/// One frame's own stack: its lines from the top down.
pub(super) struct Stack {
    pub(super) frame: String,
    pub(super) height: f64,
    pub(super) lines: Vec<Line>,
}

/// A line of a stack, its top and its bottom measured down from the stack's
/// top.
pub(super) struct Line {
    pub(super) name: String,
    pub(super) top: f64,
    pub(super) bottom: f64,
    pub(super) is_row: bool,
    /// The row that it belongs to: a row to itself, and its own tracks to it.
    pub(super) of_row: Option<String>,
    /// Whether it stays next to the line above it: a row and its own tracks,
    /// or cells that abut.
    pub(super) joined: bool,
}

/// Where node `name` stands by itself: on its track, or on its pin's row.
pub(super) fn own_spot(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    tracks: &TracksData,
    name: &str,
) -> Option<Spot> {
    if let Some(track) = tracks.on_track.get(&eq.upright.find_ro(name)) {
        return Some(match tracks.pin_anchored_track.get(track) {
            Some((row, nm)) => Spot {
                line: row.clone(),
                at: At::Nm(*nm, *nm),
            },
            None => Spot {
                line: track.clone(),
                at: At::Middle,
            },
        });
    }
    pin_spot(input, name)
}

/// Where pin `name` stands in its row.
fn pin_spot(input: &PlaceInput<'_>, name: &str) -> Option<Spot> {
    let Some(node::Kind::Pin(p)) = input.node_by_name.get(name) else {
        return None;
    };
    let ci = input.contacts_i.get(&p.source)?;
    let on_rail = ci.kind == Some(contact::Kind::RAIL)
        && input.row_kinds.get(&ci.row) == Some(&RowKind::Taps);
    Some(Spot {
        line: ci.row.clone(),
        at: if on_rail {
            At::Middle
        } else {
            At::Nm(ci.rect[1] as f64, ci.rect[3] as f64)
        },
    })
}

/// The graph's constraint that `upper` stands above `lower`, or no lower than it
/// where the two `meet`, as a conflict names it.
struct Above {
    upper: Spot,
    lower: Spot,
    meet: bool,
    what: String,
}

/// What the graph says of the heights of the frames' lines, and where its runs
/// across stand.
pub(super) struct Relations {
    /// Each line's frame, by the line's name.
    frames: BTreeMap<String, String>,
    above: Vec<Above>,
    /// Each two things of two frames that one straight run lands on.
    level: Vec<(Spot, Spot)>,
    /// Each wire across, and each tap row's rail.
    runs: Vec<Run>,
}

impl Relations {
    pub(super) fn new(input: &PlaceInput<'_>, eq: &Equivalences, tracks: &TracksData) -> Self {
        let mut frames = BTreeMap::new();
        for (frame, stack) in &tracks.frame_stacks {
            for (_, line) in stack {
                frames.insert(line.clone(), frame.clone());
            }
        }
        let mut of_class: BTreeMap<String, Spot> = BTreeMap::new();
        for name in &input.node_names {
            if let Some(spot) = own_spot(input, eq, tracks, name) {
                of_class.entry(eq.upright.find_ro(name)).or_insert(spot);
            }
        }
        let mut runs: BTreeMap<String, Run> = BTreeMap::new();
        for seg in &input.graph.segments {
            if !matches!(
                seg.direction.as_known(),
                Some(segment::Direction::LEFT | segment::Direction::RIGHT)
            ) {
                continue;
            }
            let class = eq.upright.find_ro(&seg.start);
            let run = runs.entry(class.clone()).or_insert_with(|| Run {
                on: (of_class.get(&class).cloned()).unwrap_or_else(|| free_spot(&class)),
                places: BTreeSet::new(),
                half: WIRE,
            });
            run.places.extend([seg.start.clone(), seg.end.clone()]);
        }
        let rails = (input.row_kinds.iter())
            .filter(|(_, kind)| **kind == RowKind::Taps)
            .map(|(row, _)| Run {
                on: Spot {
                    line: row.clone(),
                    at: At::Middle,
                },
                places: BTreeSet::from(["L", "R"].map(|end| format!("row.{row}:{end}"))),
                half: RAIL,
            });
        let levels = levels(input, eq, tracks, &frames);
        let mut above = constraints(input, eq, tracks, &of_class, &levels);
        let known = |spot: &Spot| frames.contains_key(&spot.line) || is_free(&spot.line);
        above.retain(|c| known(&c.upper) && known(&c.lower));
        let level = levels.into_iter().map(|(a, b)| (a.1, b.1));
        Self {
            above,
            level: level.filter(|(a, b)| known(a) && known(b)).collect(),
            runs: (runs.into_values().chain(rails))
                .filter(|run| known(&run.on))
                .collect(),
            frames,
        }
    }

    /// The stack that `line` stands in. A line of its own is a stack of one line,
    /// by its name.
    fn stack_of(&self, line: &str) -> String {
        let frame = self.frames.get(line);
        frame.map_or_else(|| line.to_owned(), |frame| format!("frame {frame}"))
    }

    fn in_one_stack(&self, a: &Spot, b: &Spot) -> bool {
        self.stack_of(&a.line) == self.stack_of(&b.line)
    }

    /// Each two runs of two frames that pass each other across, by where `across`
    /// has each node and row's end, and lie on each other in `placed`, the upper
    /// first.
    fn crowded(
        &self,
        input: &PlaceInput<'_>,
        placed: &YPlacement,
        across: &dyn Fn(&str) -> f64,
    ) -> Vec<(Spot, Spot)> {
        let mut runs: Vec<(f64, f64, f64, &Run)> = (self.runs.iter())
            .map(|run| {
                let xs = || run.places.iter().map(|p| across(p));
                let x0 = xs().fold(f64::INFINITY, f64::min);
                let x1 = xs().fold(f64::NEG_INFINITY, f64::max);
                (placed.y_of(input, &run.on), x0, x1, run)
            })
            .collect();
        runs.sort_by(|a, b| b.0.total_cmp(&a.0));
        // What one run lands on stands at one height.
        let level = |a: &Spot, b: &Spot| {
            let same = |(c, d): &(Spot, Spot)| (c, d) == (a, b) || (d, c) == (a, b);
            self.level.iter().any(same)
        };
        let mut found: Vec<(Spot, Spot)> = Vec::new();
        for (i, &(y, x0, x1, upper)) in runs.iter().enumerate() {
            let near = runs[i + 1..]
                .iter()
                .take_while(|run| y - run.0 < 2.0 * RAIL);
            for &(under, u0, u1, lower) in near {
                let passes = x1.min(u1) - x0.max(u0) > SLACK;
                let (upper, lower, apart) = (&upper.on, &lower.on, upper.half + lower.half);
                if passes
                    && y - under < apart
                    && !self.in_one_stack(upper, lower)
                    && !level(upper, lower)
                {
                    found.push((upper.clone(), lower.clone()));
                }
            }
        }
        found
    }
}

/// A straight run across: where it stands, its nodes or, of a rail, its row's
/// ends, and half the height that it takes in the drawing.
struct Run {
    on: Spot,
    places: BTreeSet<String>,
    half: f64,
}

/// Half the height of a wire with its vias' glyphs, and of a tap row's rail.
const WIRE: f64 = 4.0;
const RAIL: f64 = 7.0;

/// The graph's orders up and down, its columns' pieces and the runs across that
/// land on `levels`, each between things of two lines and once. The cell's top
/// and bottom edges, which stand outside everything, take no part, and neither
/// do two things of one row, whose own drawing places them: an order between
/// those is neither held, counted nor reported.
fn constraints(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    tracks: &TracksData,
    of_class: &BTreeMap<String, Spot>,
    levels: &[Level],
) -> Vec<Above> {
    let of_node = |name: &str| -> Option<Spot> {
        use graph_rust_proto::ledare::routing::boundary::Side;
        let class = eq.upright.find_ro(name);
        let at_edge = matches!(input.node_by_name.get(name)?, node::Kind::Boundary(b)
            if matches!(b.side.as_known(), Some(Side::TOP | Side::BOTTOM)));
        own_spot(input, eq, tracks, name)
            .or_else(|| of_class.get(&class).cloned())
            .or_else(|| (!at_edge).then(|| free_spot(&class)))
    };
    // What of `item` faces the other: a row's edge or an object's, a segment's
    // ends, or a node.
    let of_item = |item: &str, is_upper: bool| -> Vec<Spot> {
        if let Some(row) = input.obj_row.get(item) {
            let edge = if is_upper { At::Bottom } else { At::Top };
            let rect = (input.obj_rect.get(item).copied())
                .or_else(|| input.contacts_i.get(item).map(|c| c.rect));
            let at = match rect {
                Some(r) if item != format!("row.{row}") => {
                    let nm = if is_upper { r[1] } else { r[3] } as f64;
                    At::Nm(nm, nm)
                }
                _ => edge,
            };
            return vec![Spot {
                line: row.clone(),
                at,
            }];
        }
        let ends = match input.seg_by_name.get(item) {
            Some(s) => vec![s.start.as_str(), s.end.as_str()],
            None => vec![item],
        };
        ends.into_iter().filter_map(of_node).collect()
    };
    let mut found: Vec<Above> = Vec::new();
    let mut add = |upper: &str, lower: &str, what: String| {
        for u in of_item(upper, true) {
            for l in of_item(lower, false) {
                if u.line != l.line && !found.iter().any(|f| f.upper == u && f.lower == l) {
                    found.push(Above {
                        upper: u.clone(),
                        lower: l,
                        meet: false,
                        what: what.clone(),
                    });
                }
            }
        }
    };
    for order in &input.graph.orders {
        use spatial_order::Direction;
        let down = match order.direction.as_known() {
            Some(Direction::TOP_TO_BOTTOM) => true,
            Some(Direction::BOTTOM_TO_TOP) => false,
            _ => continue,
        };
        let label = if order.label.is_empty() {
            &order.name
        } else {
            &order.label
        };
        for two in order.items.windows(2) {
            let (upper, lower) = if down {
                (&two[0], &two[1])
            } else {
                (&two[1], &two[0])
            };
            add(upper, lower, format!("`{upper}` above `{lower}` ({label})"));
        }
    }
    for seg in &input.graph.segments {
        let (upper, lower) = match seg.direction.as_known() {
            Some(segment::Direction::UP) => (&seg.end, &seg.start),
            Some(segment::Direction::DOWN) => (&seg.start, &seg.end),
            _ => continue,
        };
        let what = format!("`{upper}` above `{lower}` (the piece `{}`)", seg.name);
        add(upper, lower, what);
    }
    for (a, b) in levels {
        let what = format!("`{}` and `{}` on one run", a.0, b.0);
        let end = |spot: &Spot, high: bool| match spot.at {
            At::Nm(lo, hi) => {
                let nm = if high { hi } else { lo };
                Spot {
                    line: spot.line.clone(),
                    at: At::Nm(nm, nm),
                }
            }
            _ => spot.clone(),
        };
        for (upper, lower) in [(&a.1, &b.1), (&b.1, &a.1)] {
            found.push(Above {
                upper: end(upper, true),
                lower: end(lower, false),
                meet: true,
                what: what.clone(),
            });
        }
    }
    found
}

/// Two things that one straight run lands on, each by name and where it stands.
type Level = ((String, Spot), (String, Spot));

/// Each two things of two frames that one straight run lands on, by name and
/// where they stand: a track of one and the pins of another, or where the run is
/// no track's, the pins.
fn levels(
    input: &PlaceInput<'_>,
    eq: &Equivalences,
    tracks: &TracksData,
    frames: &BTreeMap<String, String>,
) -> Vec<Level> {
    let mut landed: BTreeMap<String, Vec<(String, Spot)>> = BTreeMap::new();
    for name in &input.node_names {
        let class = eq.upright.find_ro(name);
        let Some(spot) = pin_spot(input, name) else {
            continue;
        };
        let on = landed.entry(class.clone()).or_insert_with(|| {
            let track = tracks.on_track.get(&class);
            let spot = track.and_then(|_| own_spot(input, eq, tracks, name));
            spot.map(|spot| (spot.line.clone(), spot))
                .into_iter()
                .collect()
        });
        on.push((name.clone(), spot));
    }
    let mut found: Vec<Level> = Vec::new();
    for (class, on) in landed {
        // Of a track, only it with each pin, as a frame's own stack may draw
        // its track beside a tall pin of its own.
        let firsts = if tracks.on_track.contains_key(&class) {
            1
        } else {
            on.len()
        };
        for (i, a) in on.iter().enumerate().take(firsts) {
            for b in &on[i + 1..] {
                let known = found.iter().any(|(c, d)| c.1 == a.1 && d.1 == b.1);
                if frames.get(&a.1.line) != frames.get(&b.1.line) && !known {
                    found.push((a.clone(), b.clone()));
                }
            }
        }
    }
    found
}

/// The line of its own that the nodes of class `class` stand on.
pub(super) fn free_line(class: &str) -> String {
    format!("$free:{class}")
}

fn free_spot(class: &str) -> Spot {
    Spot {
        line: free_line(class),
        at: At::Middle,
    }
}

/// What asks for a difference. Of the first ones, the first gives way first, as
/// the module's documentation says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Why {
    /// A frame's gap stays as its own stack has it.
    Near,
    /// The two runs `pair` that would lie on each other stand apart, as they were
    /// found, or else `turned` the other way round. At the least height, those go
    /// first for which it wasn't `raised`.
    Apart {
        raised: bool,
        turned: bool,
        pair: usize,
    },
    /// An equality: a promised one, or of what one run lands on.
    Promised,
    /// The heights within row `.1` of stack `.0`.
    InRow(usize, usize),
    /// A gap between lines that stay next to each other.
    Joined,
    /// The bottom and the least total height.
    Ends,
    /// The order of the places in row `.1` of stack `.0`.
    Row(usize, usize),
    /// Line `.1` of stack `.0` above the next.
    Stack(usize, usize),
    /// Constraint `.0` of the graph's.
    Graph(usize),
}

/// `to` stands at least `least` above `from`.
#[derive(Debug, Clone, Copy)]
struct Edge {
    from: usize,
    to: usize,
    least: f64,
    why: Why,
}

impl Edge {
    /// The same difference, measured down.
    fn turned(&self) -> Self {
        Self {
            from: self.to,
            to: self.from,
            ..*self
        }
    }
}

const SLACK: f64 = 1e-6;

/// The lowest heights at or above `base` that hold `edges`, or a cycle of them
/// that no heights hold.
fn lowest(base: &[f64], edges: &[Edge]) -> Result<Vec<f64>, Vec<usize>> {
    let mut y = base.to_vec();
    let mut by: Vec<Option<usize>> = vec![None; y.len()];
    let mut last = None;
    for _ in 0..=y.len() {
        last = None;
        for (i, e) in edges.iter().enumerate() {
            if y[e.from] + e.least > y[e.to] + SLACK {
                y[e.to] = y[e.from] + e.least;
                by[e.to] = Some(i);
                last = Some(e.to);
            }
        }
        if last.is_none() {
            return Ok(y);
        }
    }
    // Back along what raised it, far enough to stand on the cycle.
    let back = |at: usize| edges[by[at].expect("raised")].from;
    let mut at = last.expect("a height still rises");
    for _ in 0..y.len() {
        at = back(at);
    }
    let start = at;
    let mut cycle = Vec::new();
    loop {
        cycle.push(by[at].expect("raised"));
        at = back(at);
        if at == start {
            return Err(cycle);
        }
    }
}

/// A line's heights in the system: of a row, one for each place in it that a
/// constraint reads, from its bottom up, and of any other line its bottom's.
pub(super) struct Stops {
    /// Each one's height over the line's bottom, and its number.
    at: Vec<(f64, usize)>,
    /// Of a row that grows, the heights as placed of the pins and objects that
    /// a constraint reads.
    pub(super) read: Vec<f64>,
}

impl Stops {
    /// The number of the height `over` the line's bottom, and what is left of
    /// `over`.
    fn of(&self, over: f64) -> (usize, f64) {
        let near = self.at.iter().rev().find(|s| s.0 <= over + SLACK);
        let &(base, i) = near.unwrap_or(&self.at[0]);
        (i, over - base)
    }

    /// How high a place `over` the line's bottom stands, by `y`.
    pub(super) fn height_of(&self, over: f64, y: &[f64]) -> f64 {
        let k = (self.at.iter().rposition(|s| s.0 <= over + SLACK)).unwrap_or(0);
        let (o0, i0) = self.at[k];
        match self.at.get(k + 1) {
            Some(&(o1, i1)) => y[i0] + (over - o0) / (o1 - o0) * (y[i1] - y[i0]),
            None => y[i0] + over - o0,
        }
    }
}

/// The heights of the lines that a part's constraints relate, and what holds
/// between them.
struct System<'a> {
    stops: BTreeMap<&'a str, Stops>,
    /// Each height's least.
    base: Vec<f64>,
    edges: Vec<Edge>,
    /// Of each stack, its highest height's number and what lies over it.
    tops: Vec<(usize, f64)>,
}

impl<'a> System<'a> {
    /// The lines that `spots` name on no stack, and those of the stacks `theirs`,
    /// by their numbers; `over` gives how high a spot is over its line's bottom.
    fn new(
        theirs: &[(usize, &'a Stack)],
        spots: &[&'a Spot],
        over: impl Fn(&Spot) -> f64,
        grown: &BTreeSet<String>,
        track_height: f64,
    ) -> Self {
        let mut system = Self {
            stops: BTreeMap::new(),
            base: Vec::new(),
            edges: Vec::new(),
            tops: Vec::new(),
        };
        for spot in spots {
            if is_free(&spot.line) && !system.stops.contains_key(spot.line.as_str()) {
                let half = track_height * 0.5;
                let alone = Stops {
                    at: vec![(0.0, system.base.len())],
                    read: Vec::new(),
                };
                system.stops.insert(&spot.line, alone);
                system.tops.push((system.base.len(), half));
                system.base.push(half);
            }
        }
        for &(s, stack) in theirs {
            for (k, line) in stack.lines.iter().enumerate() {
                let inside = spots.iter().filter(|spot| spot.line == line.name);
                let height = line.bottom - line.top;
                let mut heights = vec![0.0];
                let mut read = Vec::new();
                if line.is_row {
                    for spot in inside {
                        heights.push(over(spot).clamp(0.0, height));
                        if let (At::Nm(lo, hi), true) = (spot.at, grown.contains(&line.name)) {
                            read.push(f64::midpoint(lo, hi));
                        }
                    }
                    heights.push(height);
                    heights.sort_by(f64::total_cmp);
                    heights.dedup_by(|b, a| *b - *a <= SLACK);
                }
                let first = system.base.len();
                system.base.resize(first + heights.len(), 0.0);
                let own = Stops {
                    at: heights.into_iter().zip(first..).collect(),
                    read,
                };
                for two in own.at.windows(2) {
                    let ((o0, from), (o1, to)) = (two[0], two[1]);
                    system.edge(from, to, o1 - o0, Why::Row(s, k));
                    system.edge(to, from, o0 - o1, Why::InRow(s, k));
                }
                if let Some(above) = k.checked_sub(1).map(|k| &stack.lines[k]) {
                    let (from, rest) = own.of(height);
                    let least = rest + line.top - above.bottom;
                    let to = system.stops[above.name.as_str()].at[0].1;
                    system.edge(from, to, least, Why::Stack(s, k - 1));
                    if line.joined {
                        system.edge(to, from, -least, Why::Joined);
                    }
                }
                if k == 0 {
                    let (top, rest) = own.of(height);
                    system.tops.push((top, rest + line.top));
                }
                if k + 1 == stack.lines.len() {
                    system.base[first] = stack.height - line.bottom;
                }
                system.stops.insert(&line.name, own);
            }
        }
        system
    }

    fn edge(&mut self, from: usize, to: usize, least: f64, why: Why) {
        self.edges.push(Edge {
            from,
            to,
            least,
            why,
        });
    }

    /// The height at `spot`, `over` its line's bottom.
    fn at(&self, spot: &Spot, over: f64) -> (usize, f64) {
        self.stops[spot.line.as_str()].of(over)
    }

    /// Leaves out what of `cycle` asks for it by `why`.
    fn leave_out(&mut self, mut cycle: Vec<usize>, why: Why) {
        cycle.retain(|&i| self.edges[i].why == why);
        cycle.sort_unstable();
        for i in cycle.into_iter().rev() {
            self.edges.swap_remove(i);
        }
    }

    /// Leaves out what of `cycle` asks for it by `why`, and where that stands two
    /// runs of `apart` apart as they were found, stands them the other way round.
    fn give_way(&mut self, cycle: Vec<usize>, why: Why, apart: &[(Edge, Edge)]) {
        self.leave_out(cycle, why);
        if let Why::Apart {
            turned: false,
            pair,
            ..
        } = why
        {
            self.edges.push(apart[pair].1);
        }
    }

    /// Each height at the least total height that holds all, by the lowest ones
    /// `low`: every gap of a stack as the stack has it, but where a cycle at that
    /// height runs through it, and then midway between its lowest and its highest.
    /// What stands two runs of `apart` apart at that height is `within`.
    fn settle(
        mut self,
        low: &[f64],
        within: &[Edge],
        apart: &[(Edge, Edge)],
    ) -> (BTreeMap<&'a str, Stops>, Vec<f64>) {
        let tops = self.tops.iter();
        let height = tops.map(|&(top, over)| low[top] + over).fold(0.0, f64::max);
        let near: Vec<Edge> = (self.edges.iter())
            .filter(|e| matches!(e.why, Why::Stack(..)))
            .map(|e| Edge {
                least: -e.least,
                why: Why::Near,
                ..e.turned()
            })
            .collect();
        self.edges.extend(near);
        self.edges.extend(within);
        // The bottom is a height too, under which no line stands and over which
        // none stands higher than the total.
        let bottom = self.base.len();
        for (i, least) in self.base.clone().into_iter().enumerate() {
            self.edge(bottom, i, least, Why::Ends);
        }
        for (top, over) in self.tops.clone() {
            self.edge(top, bottom, over - height, Why::Ends);
        }
        while let Err(cycle) = lowest(&vec![0.0; bottom + 1], &self.edges) {
            let first = cycle.iter().map(|&i| self.edges[i].why).min();
            let first = first.expect("a cycle");
            self.give_way(cycle, first, apart);
        }
        self.edges.retain(|e| e.why != Why::Ends);

        let low = lowest(&self.base, &self.edges).expect("no cycle, as with the ends");
        // The highest, as the lowest of the heights measured down from the top.
        let mut down = vec![0.0; low.len()];
        for &(top, over) in &self.tops {
            down[top] = over;
        }
        let turned: Vec<Edge> = self.edges.iter().map(Edge::turned).collect();
        let down = lowest(&down, &turned).expect("no cycle, as upwards");
        let y = (low.iter().zip(&down))
            .map(|(low, down)| f64::midpoint(*low, height - down))
            .collect();
        (self.stops, y)
    }
}

/// What two tracks of one channel keep: the space between them, and their
/// height, which a pin takes too.
#[derive(Clone, Copy)]
pub(super) struct Room {
    pub(super) gap: f64,
    pub(super) height: f64,
}

/// Places the frames that `relations` relate so that these hold, from where each
/// one's own stack stands it, `own`, and stands runs apart that would lie on each
/// other, by where `across` has each node and row's end.
pub(super) fn place(
    input: &PlaceInput<'_>,
    tracks: &TracksData,
    relations: &Relations,
    stacks: &[Stack],
    room: Room,
    own: &YPlacement,
    across: &dyn Fn(&str) -> f64,
) -> YPlacement {
    // Two runs that are found on each other stand apart from there on, which can
    // bring others together. Where they still are at the least height, the frames
    // take the height that they need.
    let mut apart: Vec<Crowd> = Vec::new();
    loop {
        let mut placed = own.clone();
        placed.conflicts = hold(input, relations, stacks, room, &apart, &mut placed);
        let mut more = false;
        for (upper, lower) in relations.crowded(input, &placed, across) {
            let known = |c: &&mut Crowd| {
                (&c.upper, &c.lower) == (&upper, &lower) || (&c.lower, &c.upper) == (&upper, &lower)
            };
            if let Some(known) = apart.iter_mut().find(known) {
                more |= !known.raises;
                known.raises = true;
            } else {
                more = true;
                apart.push(Crowd {
                    upper,
                    lower,
                    raises: false,
                });
            }
        }
        if !more {
            placed.stand_on_pins(input, tracks);
            return placed;
        }
    }
}

/// Two runs that would lie on each other, as they were found, and whether the
/// frames take more height to stand them apart.
struct Crowd {
    upper: Spot,
    lower: Spot,
    raises: bool,
}

/// Places the frames that `relations` relate so that these hold, and the runs of
/// `apart` not on each other; gives back the contradictions of the inputs, each
/// a sentence.
fn hold(
    input: &PlaceInput<'_>,
    relations: &Relations,
    stacks: &[Stack],
    room: Room,
    apart: &[Crowd],
    placed: &mut YPlacement,
) -> Vec<String> {
    let constraints = &relations.above;
    let top = placed.band_y.values().map(|b| b.1).fold(0.0, f64::max);
    let low = placed.band_y.values().map(|b| b.0).fold(0.0, f64::min);
    let of_constraints = constraints.iter().flat_map(|c| [&c.upper, &c.lower]);
    for spot in of_constraints.chain(apart.iter().flat_map(|c| [&c.upper, &c.lower])) {
        if is_free(&spot.line) {
            let middle = f64::midpoint(low, top);
            placed.free_y.insert(spot.line.clone(), middle);
        }
    }

    // How far below and above where a thing stands its line reaches, which no
    // thing of another line enters.
    let reach = |at: At| match at {
        At::Top | At::Bottom => 0.0,
        At::Middle | At::Nm(..) => room.height * 0.5,
    };
    let between = |upper: &Spot, lower: &Spot| reach(upper.at) + room.gap + reach(lower.at);
    let least = |c: &Above| {
        if c.meet {
            0.0
        } else if relations.in_one_stack(&c.upper, &c.lower) {
            // The stack parts its lines itself.
            SLACK * 2.0
        } else {
            between(&c.upper, &c.lower)
        }
    };
    let stands = |placed: &YPlacement, upper: &Spot, lower: &Spot, least: f64| {
        placed.y_of(input, upper) - placed.y_of(input, lower) >= least - SLACK
    };
    let holds = |c: &Above, placed: &YPlacement| stands(placed, &c.upper, &c.lower, least(c));

    // The frames that are related, through others too, by an equality or by two
    // runs that stand apart.
    let mut equal: Vec<(Spot, Spot)> = (placed.child_promised_pairs.iter())
        .filter_map(|(a, b, _)| {
            let spot = |key: &str| {
                let (row, nm) = placed.promised_y_key_map.get(key)?;
                relations.frames.contains_key(row).then(|| Spot {
                    line: row.clone(),
                    at: At::Nm(*nm, *nm),
                })
            };
            Some((spot(a)?, spot(b)?))
        })
        .filter(|(a, b)| !relations.in_one_stack(a, b))
        .collect();
    equal.extend(relations.level.iter().cloned());
    let mut related = UnionFind::default();
    let two = |c: &Above| (c.upper.clone(), c.lower.clone());
    let crowds = apart.iter().map(|c| (c.upper.clone(), c.lower.clone()));
    for (a, b) in (constraints.iter().map(two))
        .chain(equal.iter().cloned())
        .chain(crowds)
    {
        related.join(&relations.stack_of(&a.line), &relations.stack_of(&b.line));
    }
    let part_of = |line: &str| related.find_ro(&relations.stack_of(line));
    let broken: BTreeSet<String> = (constraints.iter())
        .filter(|c| !holds(c, placed))
        .map(|c| part_of(&c.upper.line))
        .chain(apart.iter().map(|c| part_of(&c.upper.line)))
        .collect();

    let mut conflicts = Vec::new();
    for part in &broken {
        let of_part = |line: &str| part_of(line) == *part;
        let theirs: Vec<(usize, &Above)> = (constraints.iter().enumerate())
            .filter(|(_, c)| of_part(&c.upper.line))
            .collect();
        let equal: Vec<&(Spot, Spot)> = equal.iter().filter(|(a, _)| of_part(&a.line)).collect();
        let apart: Vec<&Crowd> = (apart.iter()).filter(|c| of_part(&c.upper.line)).collect();
        let stacks_of_part: Vec<(usize, &Stack)> = (stacks.iter().enumerate())
            .filter(|(_, s)| s.lines.first().is_some_and(|l| of_part(&l.name)))
            .collect();
        let spots: Vec<&Spot> = (theirs.iter())
            .flat_map(|(_, c)| [&c.upper, &c.lower])
            .chain(equal.iter().flat_map(|(a, b)| [a, b]))
            .chain(apart.iter().flat_map(|c| [&c.upper, &c.lower]))
            .collect();
        // Again once for each row that has to grow, whose pins stand by their
        // middles from there on.
        loop {
            let over = |spot: &Spot| placed.y_of(input, spot) - placed.bottom_of(&spot.line);
            let mut system = System::new(&stacks_of_part, &spots, over, &placed.grown, room.height);
            let differences =
                (theirs.iter())
                    .map(|(i, c)| (&c.upper, &c.lower, least(c), Why::Graph(*i)))
                    .chain(equal.iter().flat_map(|(a, b)| {
                        [(a, b, 0.0, Why::Promised), (b, a, 0.0, Why::Promised)]
                    }));
            let difference = |system: &System, upper: &Spot, lower: &Spot, least: f64, why| {
                let (to, up) = system.at(upper, over(upper));
                let (from, down) = system.at(lower, over(lower));
                let least = least + down - up;
                Edge {
                    from,
                    to,
                    least,
                    why,
                }
            };
            for (upper, lower, least, why) in differences {
                let edge = difference(&system, upper, lower, least, why);
                system.edges.push(edge);
            }
            let stand_apart: Vec<(Edge, Edge)> = (apart.iter().enumerate())
                .map(|(pair, c)| {
                    let (a, b) = (&c.upper, &c.lower);
                    let least = between(a, b);
                    let why = |turned| Why::Apart {
                        raised: c.raises,
                        turned,
                        pair,
                    };
                    (
                        difference(&system, a, b, least, why(false)),
                        difference(&system, b, a, least, why(true)),
                    )
                })
                .collect();

            let mut within = Vec::new();
            for (crowd, edges) in apart.iter().zip(&stand_apart) {
                if crowd.raises {
                    system.edges.push(edges.0);
                } else {
                    within.push(edges.0);
                }
            }

            let mut said = Vec::new();
            let mut grows = None;
            let low = loop {
                let cycle = match lowest(&system.base, &system.edges) {
                    Ok(low) => break Some(low),
                    Err(cycle) => cycle,
                };
                let why: BTreeSet<Why> = cycle.iter().map(|&i| system.edges[i].why).collect();
                let (first, last) = (why.first().expect("a cycle"), why.last().expect("a cycle"));
                match *first {
                    Why::InRow(s, k) if !placed.grown.contains(&stacks[s].lines[k].name) => {
                        grows = Some(stacks[s].lines[k].name.clone());
                        break None;
                    }
                    Why::Apart { .. } | Why::Promised | Why::InRow(..) | Why::Joined => {
                        system.give_way(cycle, *first, &stand_apart)
                    }
                    _ => {
                        let of = |why: &Why| match *why {
                            Why::Graph(c) => constraints[c].what.clone(),
                            Why::Stack(s, k) => stack_text(&stacks[s], k),
                            Why::Row(s, k) => {
                                format!("the places in row `{}` as placed", stacks[s].lines[k].name)
                            }
                            _ => unreachable!("what gives way is left out"),
                        };
                        let all: BTreeSet<String> = why.iter().map(of).collect();
                        let all: Vec<String> = all.into_iter().collect();
                        said.push(format!("these can't hold together: {}", all.join("; ")));
                        system.leave_out(cycle, *last);
                    }
                }
            };
            let Some(low) = low else {
                placed.grown.extend(grows);
                continue;
            };
            // What is left of contradictory constraints may hold where the
            // frames stand already, with no run on another.
            let kept: BTreeSet<Why> = system.edges.iter().map(|e| e.why).collect();
            let still =
                |(i, c): &(usize, &Above)| !kept.contains(&Why::Graph(*i)) || holds(c, placed);
            if said.is_empty() || !apart.is_empty() || !theirs.iter().all(still) {
                let (stops, y) = system.settle(&low, &within, &stand_apart);
                placed.take(input, stacks, &stops, &y);
            }
            conflicts.extend(said);
            break;
        }
    }
    conflicts
}

/// Of the graph's constraints up and down, and of those between two frames, how
/// many there are and how many `placed` doesn't hold.
pub(super) fn held(
    input: &PlaceInput<'_>,
    relations: &Relations,
    placed: &YPlacement,
) -> (OrdersHeld, OrdersHeld) {
    let (mut all, mut between) = (OrdersHeld::default(), OrdersHeld::default());
    for c in &relations.above {
        let apart = placed.y_of(input, &c.upper) - placed.y_of(input, &c.lower);
        let count = |of: &mut OrdersHeld| {
            of.all += 1;
            of.broken += usize::from(if c.meet {
                apart < -SLACK
            } else {
                apart <= SLACK
            });
        };
        count(&mut all);
        if !relations.in_one_stack(&c.upper, &c.lower) {
            count(&mut between);
        }
    }
    (all, between)
}

fn is_free(line: &str) -> bool {
    line.starts_with("$free:")
}

/// Line `k` of `stack` above the next, as a conflict names it.
fn stack_text(stack: &Stack, k: usize) -> String {
    let (upper, lower) = (&stack.lines[k], &stack.lines[k + 1]);
    let frame = if stack.frame.is_empty() {
        "the layout".to_owned()
    } else {
        format!("frame `{}`", stack.frame)
    };
    format!("{frame} stands `{}` above `{}`", upper.name, lower.name)
}

#[cfg(test)]
#[path = "heights_tests.rs"]
mod tests;
