// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Wire track resolution and orthogonal segment geometry
//! (proposals/done/schematic_geometry.md, "Wires").

use std::fmt;

use crate::coords::{Direction, GridPoint};
use crate::input::{EntryKind, GeometryError, PinRef, SourceSpan, Track, WireStep};

/// An axis-aligned line on the integer grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    /// Vertical line `x = c`.
    Vertical(i32),
    /// Horizontal line `y = c`.
    Horizontal(i32),
}

impl Line {
    fn from_track(t: Track) -> Self {
        match t {
            Track::X(c) => Self::Vertical(c),
            Track::Y(c) => Self::Horizontal(c),
        }
    }

    fn from_pin(at: GridPoint, dir: Direction) -> Self {
        if dir.is_horizontal() {
            Self::Horizontal(at.y)
        } else {
            Self::Vertical(at.x)
        }
    }

    fn is_parallel(self, other: Self) -> bool {
        matches!(
            (self, other),
            (Self::Vertical(_), Self::Vertical(_)) | (Self::Horizontal(_), Self::Horizontal(_))
        )
    }

    fn contains(self, p: GridPoint) -> bool {
        match self {
            Self::Vertical(x) => p.x == x,
            Self::Horizontal(y) => p.y == y,
        }
    }

    fn perpendicular_through(self, p: GridPoint) -> Self {
        match self {
            Self::Vertical(_) => Self::Horizontal(p.y),
            Self::Horizontal(_) => Self::Vertical(p.x),
        }
    }

    fn intersect(self, other: Self) -> Option<GridPoint> {
        match (self, other) {
            (Self::Vertical(x), Self::Horizontal(y)) | (Self::Horizontal(y), Self::Vertical(x)) => {
                Some(GridPoint::new(x, y))
            }
            _ => None,
        }
    }

    fn axis_word(self) -> &'static str {
        match self {
            Self::Vertical(_) => "column",
            Self::Horizontal(_) => "row",
        }
    }
}

impl fmt::Display for Line {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Vertical(x) => write!(f, "x({x})"),
            Self::Horizontal(y) => write!(f, "y({y})"),
        }
    }
}

/// A non-degenerate horizontal or vertical grid segment, normalized so `a < b`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Segment {
    pub a: GridPoint,
    pub b: GridPoint,
}

impl Segment {
    /// Creates a canonicalized segment (`a < b`) from two distinct
    /// axis-aligned points.
    pub fn new(p1: GridPoint, p2: GridPoint) -> Option<Self> {
        if p1 == p2 || (p1.x != p2.x && p1.y != p2.y) {
            return None;
        }
        if p1 < p2 {
            Some(Self { a: p1, b: p2 })
        } else {
            Some(Self { a: p2, b: p1 })
        }
    }

    pub fn is_horizontal(self) -> bool {
        self.a.y == self.b.y
    }

    /// Whether `p` lies anywhere on the closed segment `[a, b]`.
    pub fn contains_point(self, p: GridPoint) -> bool {
        if self.is_horizontal() {
            p.y == self.a.y && self.a.x <= p.x && p.x <= self.b.x
        } else {
            p.x == self.a.x && self.a.y <= p.y && p.y <= self.b.y
        }
    }

    /// Whether `p` lies strictly in the open interior `(a, b)`.
    pub fn strictly_contains_point(self, p: GridPoint) -> bool {
        if self.is_horizontal() {
            p.y == self.a.y && self.a.x < p.x && p.x < self.b.x
        } else {
            p.x == self.a.x && self.a.y < p.y && p.y < self.b.y
        }
    }

    /// Whether two collinear segments overlap over a positive-length stretch.
    pub fn collinear_overlap(self, other: Self) -> bool {
        if self.is_horizontal() && other.is_horizontal() && self.a.y == other.a.y {
            self.a.x.max(other.a.x) < self.b.x.min(other.b.x)
        } else if !self.is_horizontal() && !other.is_horizontal() && self.a.x == other.a.x {
            self.a.y.max(other.a.y) < self.b.y.min(other.b.y)
        } else {
            false
        }
    }

    /// If two collinear segments touch or overlap, returns one point in their
    /// intersection.
    pub fn collinear_touch_point(self, other: Self) -> Option<GridPoint> {
        if self.is_horizontal() && other.is_horizontal() && self.a.y == other.a.y {
            let lo = self.a.x.max(other.a.x);
            let hi = self.b.x.min(other.b.x);
            if lo <= hi {
                return Some(GridPoint::new(lo, self.a.y));
            }
        } else if !self.is_horizontal() && !other.is_horizontal() && self.a.x == other.a.x {
            let lo = self.a.y.max(other.a.y);
            let hi = self.b.y.min(other.b.y);
            if lo <= hi {
                return Some(GridPoint::new(self.a.x, lo));
            }
        }
        None
    }

    /// If two perpendicular segments intersect, returns `(point,
    /// strictly_interior_in_both)`.
    pub fn perpendicular_intersection(self, other: Self) -> Option<(GridPoint, bool)> {
        let (h, v) = if self.is_horizontal() && !other.is_horizontal() {
            (self, other)
        } else if !self.is_horizontal() && other.is_horizontal() {
            (other, self)
        } else {
            return None;
        };
        let p = GridPoint::new(v.a.x, h.a.y);
        if h.contains_point(p) && v.contains_point(p) {
            let strict = h.strictly_contains_point(p) && v.strictly_contains_point(p);
            Some((p, strict))
        } else {
            None
        }
    }

    /// Whether two segments share at least one grid point (crossing, endpoint,
    /// T-junction, or overlap).
    pub fn intersects_any(self, other: Self) -> bool {
        self.collinear_touch_point(other).is_some()
            || self.perpendicular_intersection(other).is_some()
    }

    /// Exact Manhattan distance from `p` to the closest point on this segment,
    /// computed in `i64` so it cannot overflow for any `i32` coordinates.
    pub fn distance_to_point(self, p: GridPoint) -> i64 {
        if self.is_horizontal() {
            let cx = p.x.clamp(self.a.x, self.b.x);
            (i64::from(p.x) - i64::from(cx)).abs() + (i64::from(p.y) - i64::from(self.a.y)).abs()
        } else {
            let cy = p.y.clamp(self.a.y, self.b.y);
            (i64::from(p.x) - i64::from(self.a.x)).abs() + (i64::from(p.y) - i64::from(cy)).abs()
        }
    }
}

impl fmt::Display for Segment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}..{}", self.a, self.b)
    }
}

/// Resolved endpoint information passed into wire chaining.
#[derive(Clone, Debug)]
pub(crate) enum Anchor {
    Pin {
        pin_ref: PinRef,
        at: GridPoint,
        dir: Direction,
        is_mosfet: bool,
    },
    Port {
        port: String,
        at: GridPoint,
    },
    Point {
        at: GridPoint,
    },
}

impl Anchor {
    fn at(&self) -> GridPoint {
        match self {
            Self::Pin { at, .. } | Self::Port { at, .. } | Self::Point { at } => *at,
        }
    }

    fn describe(&self) -> String {
        match self {
            Self::Pin { pin_ref, at, .. } => format!("`{pin_ref}` at {at}"),
            Self::Port { port, at } => format!("port `{port}` at {at}"),
            Self::Point { at } => format!("point {at}"),
        }
    }
}

/// A wire whose steps have been chained into concrete bend points and segments.
#[derive(Clone, Debug)]
pub(crate) struct ResolvedWire {
    pub wire_idx: usize,
    pub net: String,
    pub points: Vec<GridPoint>,
    pub segments: Vec<Segment>,
    pub start_pin: Option<PinRef>,
    pub end_pin: Option<PinRef>,
    pub start_port: Option<String>,
    pub end_port: Option<String>,
    pub source: Option<SourceSpan>,
}

/// Resolves `steps` into a [`ResolvedWire`], validating step positions, line
/// chaining, non-zero segment lengths, pin outward sides, and non-self-overlap.
///
/// `lookup_pin` returns `(at, dir, is_mosfet)` for a pin reference so a 2-step
/// wire between a MOSFET's `b` pin and its `s` or `d` pin auto-routes along
/// the tight outer box-perimeter corner.
pub(crate) fn resolve_wire_steps(
    wire_idx: usize,
    net: &str,
    steps: &[WireStep],
    lookup_pin: impl Fn(&PinRef) -> Option<(GridPoint, Direction, bool)>,
    lookup_port_point: impl Fn(&str) -> Option<GridPoint>,
    source: Option<SourceSpan>,
) -> Result<ResolvedWire, GeometryError> {
    let entry = EntryKind::Wire(wire_idx);
    let err = |msg: String| GeometryError::new(entry, source, msg);

    if steps.len() < 2 {
        return Err(err(format!(
            "wire for net `{net}` has {} step(s): a wire needs at least two steps",
            steps.len()
        )));
    }

    // Check that start is an anchor, middle steps are tracks, and end is an
    // anchor or track.
    let resolve_anchor = |step: &WireStep| -> Result<Anchor, GeometryError> {
        match step {
            WireStep::Pin(pin_ref) => {
                let (at, dir, is_mosfet) = lookup_pin(pin_ref).ok_or_else(|| {
                    err(format!(
                        "wire for net `{net}` names unknown connection `{pin_ref}`"
                    ))
                })?;
                Ok(Anchor::Pin {
                    pin_ref: pin_ref.clone(),
                    at,
                    dir,
                    is_mosfet,
                })
            }
            WireStep::Port(name) => {
                let at = lookup_port_point(name).ok_or_else(|| {
                    err(format!(
                        "wire for net `{net}` names `port(\"{name}\")` which has no point flag"
                    ))
                })?;
                Ok(Anchor::Port {
                    port: name.clone(),
                    at,
                })
            }
            WireStep::Point(at) => {
                if at.x < 0 || at.y < 0 {
                    return Err(err(format!(
                        "wire for net `{net}` has negative point coordinate {at}"
                    )));
                }
                Ok(Anchor::Point { at: *at })
            }
            WireStep::Track(t) => Err(err(format!(
                "wire for net `{net}` cannot start on track `{t}`: start at a terminal, a port or a point"
            ))),
        }
    };

    let start = resolve_anchor(&steps[0])?;

    let last_idx = steps.len() - 1;
    let mut tracks: Vec<Track> = Vec::new();
    for step in &steps[1..last_idx] {
        match step {
            WireStep::Track(t) => {
                check_track_non_negative(net, *t, entry, source)?;
                tracks.push(*t);
            }
            WireStep::Port(name) => {
                return Err(err(format!(
                    "wire for net `{net}` places `port(\"{name}\")` in the middle of its steps: a port flag may only be at the start or end"
                )));
            }
            WireStep::Pin(pin_ref) => {
                return Err(err(format!(
                    "wire for net `{net}` places `{pin_ref}` in the middle of its steps: only tracks may appear between ends"
                )));
            }
            WireStep::Point(at) => {
                return Err(err(format!(
                    "wire for net `{net}` places point {at} in the middle of its steps: only tracks may appear between ends"
                )));
            }
        }
    }

    let end_opt = match &steps[last_idx] {
        WireStep::Track(t) => {
            check_track_non_negative(net, *t, entry, source)?;
            tracks.push(*t);
            None
        }
        other => Some(resolve_anchor(other)?),
    };

    // Check consecutive tracks alternate.
    for pair in tracks.windows(2) {
        let l1 = Line::from_track(pair[0]);
        let l2 = Line::from_track(pair[1]);
        if l1.is_parallel(l2) {
            return Err(err(format!(
                "wire for net `{net}` has consecutive parallel tracks `{}` and `{}`: tracks must alternate between `x(...)` and `y(...)`",
                pair[0], pair[1]
            )));
        }
    }

    // Build point sequence from lines.
    let mut is_same_part_bulk_hook = false;
    let points = match (end_opt.as_ref(), tracks.is_empty()) {
        // Case 1: ends on its last track (tracks is non-empty).
        (None, _) => {
            let mut lines = Vec::with_capacity(tracks.len() + 1);
            let first_track = Line::from_track(tracks[0]);
            match &start {
                Anchor::Pin {
                    pin_ref, at, dir, ..
                } => {
                    let pin_line = Line::from_pin(*at, *dir);
                    if pin_line.is_parallel(first_track) {
                        return Err(err(parallel_pin_track_msg(
                            pin_ref,
                            *at,
                            pin_line,
                            first_track,
                            true,
                        )));
                    }
                    lines.push(pin_line);
                }
                Anchor::Port { at, .. } | Anchor::Point { at } => {
                    if first_track.contains(*at) {
                        if tracks.len() == 1 {
                            return Err(err(format!(
                                "wire for net `{net}` starts at {} which is already on its terminating track `{}`: zero-length segment",
                                start.describe(),
                                tracks[0]
                            )));
                        }
                        // Start takes first_track directly.
                    } else {
                        lines.push(first_track.perpendicular_through(*at));
                    }
                }
            }
            for t in &tracks {
                lines.push(Line::from_track(*t));
            }
            let mut pts = Vec::with_capacity(lines.len());
            pts.push(start.at());
            for pair in lines.windows(2) {
                let bend = pair[0].intersect(pair[1]).ok_or_else(|| {
                    err(format!(
                        "wire for net `{net}` has parallel lines `{}` and `{}`",
                        pair[0], pair[1]
                    ))
                })?;
                pts.push(bend);
            }
            pts
        }
        // Case 2: direct 2-step wire with no tracks.
        (Some(end), true) => match (&start, end) {
            (
                Anchor::Pin {
                    pin_ref: p1,
                    at: at1,
                    dir: d1,
                    is_mosfet: mos1,
                },
                Anchor::Pin {
                    pin_ref: p2,
                    at: at2,
                    dir: d2,
                    is_mosfet: mos2,
                },
            ) => {
                let l1 = Line::from_pin(*at1, *d1);
                let l2 = Line::from_pin(*at2, *d2);
                if l1 == l2 {
                    vec![*at1, *at2]
                } else if l1.is_parallel(l2) {
                    let needed = match l1 {
                        Line::Horizontal(_) => "an `x(...)`",
                        Line::Vertical(_) => "a `y(...)`",
                    };
                    return Err(err(format!(
                        "wire for net `{net}` connects `{p1}` at {at1} ({l1}) directly to `{p2}` at {at2} ({l2}), which run parallel: add {needed} track between them"
                    )));
                } else if *mos1
                    && *mos2
                    && p1.part == p2.part
                    && matches!(
                        (p1.pin.as_str(), p2.pin.as_str()),
                        ("b", "s" | "d") | ("s" | "d", "b")
                    )
                {
                    // Same-part MOSFET bulk-to-source/drain tie: route along
                    // the tight outer box-perimeter corner instead of
                    // intersecting the pin rays inside the transistor box.
                    let p_l1 = l1.perpendicular_through(*at1);
                    let p_l2 = l2.perpendicular_through(*at2);
                    let corner = p_l1.intersect(p_l2).expect("perpendicular lines intersect");
                    is_same_part_bulk_hook = true;
                    vec![*at1, corner, *at2]
                } else {
                    let bend = l1.intersect(l2).expect("perpendicular lines intersect");
                    vec![*at1, bend, *at2]
                }
            }
            (
                Anchor::Pin {
                    at: at1, dir: d1, ..
                },
                Anchor::Port { at: at2, .. } | Anchor::Point { at: at2 },
            ) => {
                let l1 = Line::from_pin(*at1, *d1);
                if l1.contains(*at2) {
                    vec![*at1, *at2]
                } else {
                    let l2 = l1.perpendicular_through(*at2);
                    let bend = l1.intersect(l2).expect("perpendicular lines intersect");
                    vec![*at1, bend, *at2]
                }
            }
            (
                Anchor::Port { at: at1, .. } | Anchor::Point { at: at1 },
                Anchor::Pin {
                    at: at2, dir: d2, ..
                },
            ) => {
                let l2 = Line::from_pin(*at2, *d2);
                if l2.contains(*at1) {
                    vec![*at1, *at2]
                } else {
                    let l1 = l2.perpendicular_through(*at1);
                    let bend = l1.intersect(l2).expect("perpendicular lines intersect");
                    vec![*at1, bend, *at2]
                }
            }
            (
                Anchor::Port { at: at1, .. } | Anchor::Point { at: at1 },
                Anchor::Port { at: at2, .. } | Anchor::Point { at: at2 },
            ) => {
                if at1.x == at2.x || at1.y == at2.y {
                    vec![*at1, *at2]
                } else {
                    return Err(err(format!(
                        "wire for net `{net}` joins {} to {} with no track between them, and they share neither row nor column",
                        start.describe(),
                        end.describe()
                    )));
                }
            }
        },
        // Case 3: both start and end anchors, with 1+ tracks between them.
        (Some(end), false) => {
            let mut lines = Vec::with_capacity(tracks.len() + 2);
            let first_track = Line::from_track(tracks[0]);
            let last_track = Line::from_track(*tracks.last().expect("tracks non-empty"));

            match &start {
                Anchor::Pin {
                    pin_ref, at, dir, ..
                } => {
                    let pin_line = Line::from_pin(*at, *dir);
                    if pin_line.is_parallel(first_track) {
                        return Err(err(parallel_pin_track_msg(
                            pin_ref,
                            *at,
                            pin_line,
                            first_track,
                            true,
                        )));
                    }
                    lines.push(pin_line);
                }
                Anchor::Port { at, .. } | Anchor::Point { at } => {
                    if !first_track.contains(*at) {
                        lines.push(first_track.perpendicular_through(*at));
                    }
                }
            }

            for t in &tracks {
                lines.push(Line::from_track(*t));
            }

            match end {
                Anchor::Pin {
                    pin_ref, at, dir, ..
                } => {
                    let pin_line = Line::from_pin(*at, *dir);
                    if last_track.is_parallel(pin_line) {
                        return Err(err(parallel_pin_track_msg(
                            pin_ref, *at, pin_line, last_track, false,
                        )));
                    }
                    lines.push(pin_line);
                }
                Anchor::Port { at, .. } | Anchor::Point { at } => {
                    if !last_track.contains(*at) {
                        lines.push(last_track.perpendicular_through(*at));
                    }
                }
            }

            let mut pts = Vec::with_capacity(lines.len() + 1);
            pts.push(start.at());
            for pair in lines.windows(2) {
                let bend = pair[0].intersect(pair[1]).ok_or_else(|| {
                    err(format!(
                        "wire for net `{net}` has parallel lines `{}` and `{}`",
                        pair[0], pair[1]
                    ))
                })?;
                pts.push(bend);
            }
            pts.push(end.at());
            pts
        }
    };

    // Validate segments: non-zero length, axis-aligned, no negative coords.
    let mut segments = Vec::with_capacity(points.len().saturating_sub(1));
    for (seg_idx, pair) in points.windows(2).enumerate() {
        let (p0, p1) = (pair[0], pair[1]);
        if p0.x < 0 || p0.y < 0 || p1.x < 0 || p1.y < 0 {
            return Err(err(format!(
                "wire for net `{net}` reaches a negative coordinate ({p0} -> {p1})"
            )));
        }
        if p0 == p1 {
            return Err(err(format!(
                "wire for net `{net}` has a zero-length segment at {p0} (segment {})",
                seg_idx + 1
            )));
        }
        let seg = Segment::new(p0, p1).ok_or_else(|| {
            err(format!(
                "wire for net `{net}` has non-orthogonal segment {p0} -> {p1}"
            ))
        })?;
        segments.push(seg);
    }

    if is_same_part_bulk_hook {
        // On a same-part MOSFET bulk perimeter hook, each leg travels along
        // the OTHER pin's outward direction to meet at the outer box corner.
        if let (
            Anchor::Pin {
                pin_ref: p1,
                at: at1,
                dir: d1,
                ..
            },
            Some(Anchor::Pin {
                pin_ref: p2,
                at: at2,
                dir: d2,
                ..
            }),
        ) = (&start, &end_opt)
        {
            let leave_start =
                Direction::between(points[0], points[1]).expect("non-zero orthogonal");
            if leave_start != *d2 {
                return Err(err(format!(
                    "wire for net `{net}` leaves `{p1}` at {at1} going {leave_start}, on its inner side: expected {d2} towards `{p2}`"
                )));
            }
            let n = points.len();
            let leave_end =
                Direction::between(points[n - 1], points[n - 2]).expect("non-zero orthogonal");
            if leave_end != *d1 {
                return Err(err(format!(
                    "wire for net `{net}` enters `{p2}` at {at2} from its inner side (towards {leave_end}): expected {d1} towards `{p1}`"
                )));
            }
        }
    } else {
        // Validate start pin leaves on its outer side.
        if let Anchor::Pin {
            pin_ref, at, dir, ..
        } = &start
        {
            let leave_dir = Direction::between(points[0], points[1]).expect("non-zero orthogonal");
            if leave_dir != *dir {
                return Err(err(format!(
                    "wire for net `{net}` leaves `{pin_ref}` at {at} going {leave_dir}, on its inner side: `{pin_ref}` points {dir}"
                )));
            }
        }

        // Validate end pin is entered on its outer side.
        if let Some(Anchor::Pin {
            pin_ref, at, dir, ..
        }) = &end_opt
        {
            let n = points.len();
            let leave_from_end =
                Direction::between(points[n - 1], points[n - 2]).expect("non-zero orthogonal");
            if leave_from_end != *dir {
                return Err(err(format!(
                    "wire for net `{net}` enters `{pin_ref}` at {at} from its inner side (towards {leave_from_end}): `{pin_ref}` points {dir}"
                )));
            }
        }
    }

    // Refuse a wire doubling back or overlapping its own stretch.
    for i in 0..segments.len() {
        for j in (i + 1)..segments.len() {
            if segments[i].collinear_overlap(segments[j]) {
                return Err(err(format!(
                    "wire for net `{net}` runs twice over its own stretch ({} and {})",
                    segments[i], segments[j]
                )));
            }
        }
    }

    let start_pin = match &start {
        Anchor::Pin { pin_ref, .. } => Some(pin_ref.clone()),
        _ => None,
    };
    let start_port = match &start {
        Anchor::Port { port, .. } => Some(port.clone()),
        _ => None,
    };
    let end_pin = match &end_opt {
        Some(Anchor::Pin { pin_ref, .. }) => Some(pin_ref.clone()),
        _ => None,
    };
    let end_port = match &end_opt {
        Some(Anchor::Port { port, .. }) => Some(port.clone()),
        _ => None,
    };

    Ok(ResolvedWire {
        wire_idx,
        net: net.to_string(),
        points,
        segments,
        start_pin,
        end_pin,
        start_port,
        end_port,
        source,
    })
}

fn check_track_non_negative(
    net: &str,
    track: Track,
    entry: EntryKind,
    source: Option<SourceSpan>,
) -> Result<(), GeometryError> {
    let val = match track {
        Track::X(c) | Track::Y(c) => c,
    };
    if val < 0 {
        return Err(GeometryError::new(
            entry,
            source,
            format!("wire for net `{net}` has negative track `{track}`"),
        ));
    }
    Ok(())
}

fn parallel_pin_track_msg(
    pin_ref: &PinRef,
    at: GridPoint,
    pin_line: Line,
    track: Line,
    leaving: bool,
) -> String {
    let verb = if leaving { "leaves" } else { "is entered" };
    if pin_line == track {
        format!(
            "`{pin_ref}` is at {at} and {verb} along its {}, which `{track}` is too: leave the track out",
            pin_line.axis_word()
        )
    } else {
        format!(
            "`{pin_ref}` is at {at} and {verb} along its {} `{pin_line}`, which is parallel to `{track}`",
            pin_line.axis_word()
        )
    }
}
