// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integer grid coordinates, bounding boxes, cardinal directions and symbol
//! transforms (proposals/done/schematic_geometry.md, "Coordinates" and "Parts").
//!
//! Coordinates live on one integer grid with `x` running right and `y` running
//! down. A [`Transform`] mirrors left-to-right first (`flip`), then turns
//! counterclockwise as the page is seen (`turn`: 0, 90, 180 or 270 degrees),
//! and finally translates by `at`.

use std::fmt;

use buffa::{EnumValue, MessageField};
use symbol_rust_proto::ledare::schematic::{self as proto, path_segment, shape};

/// Normalize `-0.0` to `+0.0` so transformed floating-point coordinates are
/// canonical and deterministic.
pub(crate) fn clean_zero(v: f64) -> f64 {
    if v == 0.0 { 0.0 } else { v }
}

/// An integer point on the schematic grid, with `x` right and `y` down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GridPoint {
    /// Horizontal coordinate, increasing to the right.
    pub x: i32,
    /// Vertical coordinate, increasing downward.
    pub y: i32,
}

impl GridPoint {
    /// Creates a grid point `(x, y)`.
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    /// Steps one grid unit in `dir`, returning `None` on `i32` overflow.
    pub const fn step(self, dir: Direction) -> Option<Self> {
        let (dx, dy) = dir.delta();
        let x = self.x as i64 + dx as i64;
        let y = self.y as i64 + dy as i64;
        if x < i32::MIN as i64 || x > i32::MAX as i64 || y < i32::MIN as i64 || y > i32::MAX as i64
        {
            return None;
        }
        Some(Self {
            x: x as i32,
            y: y as i32,
        })
    }

    /// Manhattan distance `|dx| + |dy|` to `other`, computed in `i64` so it
    /// cannot overflow for any pair of `i32` coordinates.
    pub const fn manhattan(self, other: Self) -> i64 {
        let dx = (self.x as i64 - other.x as i64).abs();
        let dy = (self.y as i64 - other.y as i64).abs();
        dx + dy
    }

    /// Converts to the protobuf [`proto::GridPoint`].
    pub fn to_proto(self) -> proto::GridPoint {
        proto::GridPoint {
            x: self.x,
            y: self.y,
            ..Default::default()
        }
    }

    /// Reads from a protobuf [`proto::GridPoint`].
    pub fn from_proto(p: &proto::GridPoint) -> Self {
        Self { x: p.x, y: p.y }
    }
}

impl fmt::Display for GridPoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {})", self.x, self.y)
    }
}

/// A floating-point coordinate in grid units (used in artwork and text).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    /// Horizontal coordinate in grid units.
    pub x: f64,
    /// Vertical coordinate in grid units.
    pub y: f64,
}

impl Point {
    /// Creates a floating-point coordinate `(x, y)`.
    pub fn new(x: f64, y: f64) -> Self {
        Self {
            x: clean_zero(x),
            y: clean_zero(y),
        }
    }

    /// Converts to the protobuf [`proto::Point`].
    pub fn to_proto(self) -> proto::Point {
        proto::Point {
            x: clean_zero(self.x),
            y: clean_zero(self.y),
            ..Default::default()
        }
    }

    /// Reads from a protobuf [`proto::Point`].
    pub fn from_proto(p: &proto::Point) -> Self {
        Self::new(p.x, p.y)
    }
}

/// An axis-aligned box on the schematic grid, from `(min_x, min_y)` to
/// `(max_x, max_y)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct GridBox {
    /// Left edge `x`.
    pub min_x: i32,
    /// Top edge `y`.
    pub min_y: i32,
    /// Right edge `x`.
    pub max_x: i32,
    /// Bottom edge `y`.
    pub max_y: i32,
}

impl GridBox {
    /// Creates a box from `(min_x, min_y)` to `(max_x, max_y)`.
    pub const fn new(min_x: i32, min_y: i32, max_x: i32, max_y: i32) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// Whether the box has strictly positive width and height.
    pub const fn is_valid(self) -> bool {
        self.min_x < self.max_x && self.min_y < self.max_y
    }

    /// Width in grid steps, computed in `i64` so it cannot overflow.
    pub const fn width(self) -> i64 {
        self.max_x as i64 - self.min_x as i64
    }

    /// Height in grid steps, computed in `i64` so it cannot overflow.
    pub const fn height(self) -> i64 {
        self.max_y as i64 - self.min_y as i64
    }

    /// Whether `p` lies inside or on the boundary of the box.
    pub const fn contains(self, p: GridPoint) -> bool {
        self.min_x <= p.x && p.x <= self.max_x && self.min_y <= p.y && p.y <= self.max_y
    }

    /// Whether `p` lies strictly inside the box (not on its boundary).
    pub const fn strictly_contains(self, p: GridPoint) -> bool {
        self.min_x < p.x && p.x < self.max_x && self.min_y < p.y && p.y < self.max_y
    }

    /// Whether `p` lies on the boundary of the box.
    pub const fn on_edge(self, p: GridPoint) -> bool {
        self.contains(p) && !self.strictly_contains(p)
    }

    /// Whether any corner of the box has a negative coordinate.
    pub const fn reaches_negative(self) -> bool {
        self.min_x < 0 || self.min_y < 0
    }

    /// Whether the closed boxes touch (sharing an edge or corner) or overlap.
    pub const fn touches_or_overlaps(self, other: Self) -> bool {
        self.min_x <= other.max_x
            && other.min_x <= self.max_x
            && self.min_y <= other.max_y
            && other.min_y <= self.max_y
    }

    /// Whether the open interiors of the two boxes overlap.
    pub const fn interiors_overlap(self, other: Self) -> bool {
        self.min_x < other.max_x
            && other.min_x < self.max_x
            && self.min_y < other.max_y
            && other.min_y < self.max_y
    }

    /// The point on the box's edge reached by starting at `p` (inside or on
    /// the box) and moving along `dir`. If `p` is already on an edge that
    /// `dir` points out of, returns `p`.
    pub const fn ray_to_edge(self, p: GridPoint, dir: Direction) -> GridPoint {
        match dir {
            Direction::Left => GridPoint::new(self.min_x, p.y),
            Direction::Right => GridPoint::new(self.max_x, p.y),
            Direction::Up => GridPoint::new(p.x, self.min_y),
            Direction::Down => GridPoint::new(p.x, self.max_y),
        }
    }

    /// Closed intersection of an axis-aligned segment `(a, b)` with this
    /// closed box. Returns `(lo, hi)` ordered with `lo <= hi`, or `None` if
    /// disjoint.
    pub fn segment_intersection(
        self,
        a: GridPoint,
        b: GridPoint,
    ) -> Option<(GridPoint, GridPoint)> {
        if a.y == b.y {
            let y = a.y;
            if y < self.min_y || y > self.max_y {
                return None;
            }
            let x0 = a.x.min(b.x).max(self.min_x);
            let x1 = a.x.max(b.x).min(self.max_x);
            if x0 <= x1 {
                Some((GridPoint::new(x0, y), GridPoint::new(x1, y)))
            } else {
                None
            }
        } else if a.x == b.x {
            let x = a.x;
            if x < self.min_x || x > self.max_x {
                return None;
            }
            let y0 = a.y.min(b.y).max(self.min_y);
            let y1 = a.y.max(b.y).min(self.max_y);
            if y0 <= y1 {
                Some((GridPoint::new(x, y0), GridPoint::new(x, y1)))
            } else {
                None
            }
        } else {
            None
        }
    }

    /// Whether an axis-aligned segment `(a, b)` enters the strict open
    /// interior of this box.
    pub fn segment_enters_interior(self, a: GridPoint, b: GridPoint) -> bool {
        if a.y == b.y {
            let y = a.y;
            if y <= self.min_y || y >= self.max_y {
                return false;
            }
            let lo = a.x.min(b.x);
            let hi = a.x.max(b.x);
            lo < self.max_x && hi > self.min_x
        } else if a.x == b.x {
            let x = a.x;
            if x <= self.min_x || x >= self.max_x {
                return false;
            }
            let lo = a.y.min(b.y);
            let hi = a.y.max(b.y);
            lo < self.max_y && hi > self.min_y
        } else {
            false
        }
    }

    /// Converts to the protobuf [`proto::GridBox`].
    pub fn to_proto(self) -> proto::GridBox {
        proto::GridBox {
            min_x: self.min_x,
            min_y: self.min_y,
            max_x: self.max_x,
            max_y: self.max_y,
            ..Default::default()
        }
    }

    /// Reads from a protobuf [`proto::GridBox`].
    pub fn from_proto(b: &proto::GridBox) -> Self {
        Self {
            min_x: b.min_x,
            min_y: b.min_y,
            max_x: b.max_x,
            max_y: b.max_y,
        }
    }
}

impl fmt::Display for GridBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "({}, {})..({}, {})",
            self.min_x, self.min_y, self.max_x, self.max_y
        )
    }
}

/// An axis-aligned floating-point bounding box in grid units (used for
/// provisional text bounds shared between style checks and the renderer).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FloatBox {
    /// Left edge `x` in grid units.
    pub min_x: f64,
    /// Top edge `y` in grid units.
    pub min_y: f64,
    /// Right edge `x` in grid units.
    pub max_x: f64,
    /// Bottom edge `y` in grid units.
    pub max_y: f64,
}

impl FloatBox {
    /// Creates a [`FloatBox`] from `(min_x, min_y)` to `(max_x, max_y)`.
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x: clean_zero(min_x),
            min_y: clean_zero(min_y),
            max_x: clean_zero(max_x),
            max_y: clean_zero(max_y),
        }
    }

    /// Whether an axis-aligned integer grid segment `(a, b)` intersects this
    /// closed rectangle.
    pub fn intersects_segment(self, a: GridPoint, b: GridPoint) -> bool {
        let ax = f64::from(a.x);
        let ay = f64::from(a.y);
        let bx = f64::from(b.x);
        let by = f64::from(b.y);
        if a.y == b.y {
            let y = ay;
            let lo = ax.min(bx);
            let hi = ax.max(bx);
            y >= self.min_y && y <= self.max_y && lo <= self.max_x && hi >= self.min_x
        } else if a.x == b.x {
            let x = ax;
            let lo = ay.min(by);
            let hi = ay.max(by);
            x >= self.min_x && x <= self.max_x && lo <= self.max_y && hi >= self.min_y
        } else {
            false
        }
    }
}

/// A cardinal direction on the schematic grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// `-x`.
    Left,
    /// `+x`.
    Right,
    /// `-y`.
    Up,
    /// `+y`.
    Down,
}

impl Direction {
    /// Parses `"left"`, `"right"`, `"up"` or `"down"`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            _ => None,
        }
    }

    /// Lowercase word for this direction.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    /// Unit step `(dx, dy)` in this direction, with `y` down.
    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
            Self::Up => (0, -1),
            Self::Down => (0, 1),
        }
    }

    /// Opposite direction.
    pub const fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Down,
            Self::Down => Self::Up,
        }
    }

    /// Whether this direction is `Left` or `Right`.
    pub const fn is_horizontal(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }

    /// Whether this direction is `Up` or `Down`.
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Up | Self::Down)
    }

    /// Mirrors left-to-right (`Left <-> Right`, `Up`/`Down` unchanged).
    pub const fn flip(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Up => Self::Up,
            Self::Down => Self::Down,
        }
    }

    /// Turns counterclockwise as the page is seen (`(dx, dy) -> (dy, -dx)` per
    /// 90°).
    pub const fn turn(self, turn: Turn) -> Self {
        match turn {
            Turn::D0 => self,
            Turn::D90 => match self {
                Self::Right => Self::Up,
                Self::Up => Self::Left,
                Self::Left => Self::Down,
                Self::Down => Self::Right,
            },
            Turn::D180 => self.opposite(),
            Turn::D270 => match self {
                Self::Right => Self::Down,
                Self::Down => Self::Left,
                Self::Left => Self::Up,
                Self::Up => Self::Right,
            },
        }
    }

    /// Direction from `from` to `to` if they are distinct and axis-aligned.
    pub fn between(from: GridPoint, to: GridPoint) -> Option<Self> {
        if from == to {
            return None;
        }
        if from.y == to.y {
            Some(if to.x > from.x {
                Self::Right
            } else {
                Self::Left
            })
        } else if from.x == to.x {
            Some(if to.y > from.y { Self::Down } else { Self::Up })
        } else {
            None
        }
    }

    /// Converts to the protobuf [`proto::Direction`].
    pub const fn to_proto(self) -> proto::Direction {
        match self {
            Self::Left => proto::Direction::LEFT,
            Self::Right => proto::Direction::RIGHT,
            Self::Up => proto::Direction::UP,
            Self::Down => proto::Direction::DOWN,
        }
    }

    /// Reads from a protobuf [`proto::Direction`].
    pub const fn from_proto(d: proto::Direction) -> Option<Self> {
        match d {
            proto::Direction::LEFT => Some(Self::Left),
            proto::Direction::RIGHT => Some(Self::Right),
            proto::Direction::UP => Some(Self::Up),
            proto::Direction::DOWN => Some(Self::Down),
            proto::Direction::DIRECTION_UNSPECIFIED => None,
        }
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Horizontal text anchor relative to its `(x, y)` point.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextAnchor {
    /// Text starts at `x` and extends right.
    Start,
    /// Text is centered at `x`.
    Middle,
    /// Text ends at `x` and extends left.
    End,
}

impl TextAnchor {
    /// Parses SVG `text-anchor` values (`"start"`, `"middle"`, `"end"`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "start" => Some(Self::Start),
            "middle" => Some(Self::Middle),
            "end" => Some(Self::End),
            _ => None,
        }
    }

    /// Swaps `Start` and `End`, keeping `Middle`.
    pub const fn swap_lr(self) -> Self {
        match self {
            Self::Start => Self::End,
            Self::Middle => Self::Middle,
            Self::End => Self::Start,
        }
    }

    /// Converts to the protobuf [`proto::TextAnchor`].
    pub const fn to_proto(self) -> proto::TextAnchor {
        match self {
            Self::Start => proto::TextAnchor::START,
            Self::Middle => proto::TextAnchor::MIDDLE,
            Self::End => proto::TextAnchor::END,
        }
    }

    /// Reads from a protobuf [`proto::TextAnchor`].
    pub const fn from_proto(a: proto::TextAnchor) -> Option<Self> {
        match a {
            proto::TextAnchor::START => Some(Self::Start),
            proto::TextAnchor::MIDDLE => Some(Self::Middle),
            proto::TextAnchor::END => Some(Self::End),
            proto::TextAnchor::TEXT_ANCHOR_UNSPECIFIED => None,
        }
    }
}

/// Counterclockwise rotation on the schematic grid, as the page is seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Turn {
    /// 0 degrees (identity).
    #[default]
    D0,
    /// 90 degrees counterclockwise: `(dx, dy) -> (dy, -dx)`.
    D90,
    /// 180 degrees: `(dx, dy) -> (-dx, -dy)`.
    D180,
    /// 270 degrees counterclockwise: `(dx, dy) -> (-dy, dx)`.
    D270,
}

impl Turn {
    /// Parses `0`, `90`, `180` or `270`.
    pub const fn from_degrees(deg: i32) -> Option<Self> {
        match deg {
            0 => Some(Self::D0),
            90 => Some(Self::D90),
            180 => Some(Self::D180),
            270 => Some(Self::D270),
            _ => None,
        }
    }

    /// Angle in degrees (`0`, `90`, `180` or `270`).
    pub const fn degrees(self) -> i32 {
        match self {
            Self::D0 => 0,
            Self::D90 => 90,
            Self::D180 => 180,
            Self::D270 => 270,
        }
    }

    /// Whether this is a quarter turn (`90` or `270`).
    pub const fn is_quarter(self) -> bool {
        matches!(self, Self::D90 | Self::D270)
    }

    /// The companion turn for a left-right mirror image (`0->0`, `180->180`,
    /// `90->270`, `270->90`).
    pub const fn mirror_companion(self) -> Self {
        match self {
            Self::D0 => Self::D0,
            Self::D90 => Self::D270,
            Self::D180 => Self::D180,
            Self::D270 => Self::D90,
        }
    }
}

/// Placement and orientation of a symbol on the schematic grid.
///
/// `flip` is applied first (`(dx, dy) -> (-dx, dy)`), then `turn`
/// counterclockwise as the page is seen, then translation by `at`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Transform {
    /// World coordinate of the symbol's origin `(0, 0)`.
    pub at: GridPoint,
    /// Mirror left-to-right about the origin before turning.
    pub flip: bool,
    /// Counterclockwise turn about the origin after flipping.
    pub turn: Turn,
}

impl Transform {
    /// Creates a transform placing the origin at `at` with `flip` and `turn`.
    pub const fn new(at: GridPoint, flip: bool, turn: Turn) -> Self {
        Self { at, flip, turn }
    }

    /// Applies `flip` then `turn` to an integer offset `(dx, dy)` in `i64` so
    /// negating `i32::MIN` cannot overflow.
    pub const fn apply_offset_grid(self, dx: i32, dy: i32) -> (i64, i64) {
        let dx = dx as i64;
        let dy = dy as i64;
        let fx = if self.flip { -dx } else { dx };
        let fy = dy;
        match self.turn {
            Turn::D0 => (fx, fy),
            Turn::D90 => (fy, -fx),
            Turn::D180 => (-fx, -fy),
            Turn::D270 => (-fy, fx),
        }
    }

    /// Applies `flip`, `turn`, and translation by `at` to a local grid point,
    /// returning `None` if the result cannot fit in `i32`.
    pub const fn apply_grid(self, p: GridPoint) -> Option<GridPoint> {
        let (rx, ry) = self.apply_offset_grid(p.x, p.y);
        let x = self.at.x as i64 + rx;
        let y = self.at.y as i64 + ry;
        if x < i32::MIN as i64 || x > i32::MAX as i64 || y < i32::MIN as i64 || y > i32::MAX as i64
        {
            return None;
        }
        Some(GridPoint::new(x as i32, y as i32))
    }

    /// Applies `flip`, `turn`, and translation by `at` to a local float point,
    /// returning `None` if any input or transformed coordinate is non-finite.
    pub fn apply_point(self, p: Point) -> Option<Point> {
        if !p.x.is_finite() || !p.y.is_finite() {
            return None;
        }
        let fx = if self.flip { -p.x } else { p.x };
        let fy = p.y;
        let (rx, ry) = match self.turn {
            Turn::D0 => (fx, fy),
            Turn::D90 => (fy, -fx),
            Turn::D180 => (-fx, -fy),
            Turn::D270 => (-fy, fx),
        };
        let x = f64::from(self.at.x) + rx;
        let y = f64::from(self.at.y) + ry;
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        Some(Point::new(x, y))
    }

    /// Applies `flip` then `turn` to a cardinal direction.
    pub const fn apply_direction(self, dir: Direction) -> Direction {
        let flipped = if self.flip { dir.flip() } else { dir };
        flipped.turn(self.turn)
    }

    /// Applies this transform to a local [`GridBox`] and re-normalizes
    /// `(min_x, min_y)..(max_x, max_y)`, returning `None` if any transformed
    /// corner overflows `i32`.
    pub const fn apply_box(self, b: GridBox) -> Option<GridBox> {
        let Some(c1) = self.apply_grid(GridPoint::new(b.min_x, b.min_y)) else {
            return None;
        };
        let Some(c2) = self.apply_grid(GridPoint::new(b.max_x, b.max_y)) else {
            return None;
        };
        let (min_x, max_x) = if c1.x <= c2.x {
            (c1.x, c2.x)
        } else {
            (c2.x, c1.x)
        };
        let (min_y, max_y) = if c1.y <= c2.y {
            (c1.y, c2.y)
        } else {
            (c2.y, c1.y)
        };
        Some(GridBox::new(min_x, min_y, max_x, max_y))
    }

    /// Adjusts a text anchor so text remains upright while staying on the
    /// transformed side of its anchor point.
    ///
    /// - Flipping swaps `Start` and `End`.
    /// - Turning 180° swaps `Start` and `End`.
    /// - Quarter turns (90°/270°) move horizontal edges onto vertical edges,
    ///   centering the text (`Middle`).
    pub const fn apply_text_anchor(self, anchor: TextAnchor) -> TextAnchor {
        let after_flip = if self.flip { anchor.swap_lr() } else { anchor };
        match self.turn {
            Turn::D0 => after_flip,
            Turn::D180 => after_flip.swap_lr(),
            Turn::D90 | Turn::D270 => TextAnchor::Middle,
        }
    }

    /// Transforms a protobuf [`proto::SymbolText`], keeping letters upright,
    /// returning `None` if the transformed coordinates are non-finite.
    pub fn apply_symbol_text(self, text: &proto::SymbolText) -> Option<proto::SymbolText> {
        let pt = self.apply_point(Point::new(text.x, text.y))?;
        let anchor = text
            .anchor
            .as_known()
            .and_then(TextAnchor::from_proto)
            .unwrap_or(TextAnchor::Start);
        Some(proto::SymbolText {
            x: pt.x,
            y: pt.y,
            anchor: EnumValue::from(self.apply_text_anchor(anchor).to_proto()),
            text: text.text.clone(),
            css_class: text.css_class.clone(),
            ..Default::default()
        })
    }

    /// Transforms a protobuf [`proto::SymbolPin`], including its optional label
    /// position and anchor, returning `None` if grid or float coordinates
    /// overflow.
    pub fn apply_symbol_pin(self, pin: &proto::SymbolPin) -> Option<proto::SymbolPin> {
        let at = pin
            .at
            .as_option()
            .map(GridPoint::from_proto)
            .unwrap_or_default();
        let transformed_at = self.apply_grid(at)?;
        let dir = pin
            .direction
            .as_known()
            .and_then(Direction::from_proto)
            .map(|d| self.apply_direction(d).to_proto())
            .unwrap_or(proto::Direction::DIRECTION_UNSPECIFIED);
        let label_at = match pin.label_at.as_option() {
            Some(p) => MessageField::some(self.apply_point(Point::from_proto(p))?.to_proto()),
            None => MessageField::none(),
        };
        let label_anchor = pin
            .label_anchor
            .as_known()
            .and_then(TextAnchor::from_proto)
            .map(|a| self.apply_text_anchor(a).to_proto())
            .unwrap_or(proto::TextAnchor::TEXT_ANCHOR_UNSPECIFIED);
        Some(proto::SymbolPin {
            name: pin.name.clone(),
            at: MessageField::some(transformed_at.to_proto()),
            direction: EnumValue::from(dir),
            label: pin.label.clone(),
            has_label: pin.has_label,
            label_at,
            label_anchor: EnumValue::from(label_anchor),
            ..Default::default()
        })
    }

    /// Transforms a protobuf [`proto::Shape`], updating arc sweep flags on
    /// reflection, arc `x_rotation` on flip and turn, and rect/ellipse axes on
    /// quarter turns. Returns `None` if any coordinate or extent is non-finite.
    pub fn apply_shape(self, shape_proto: &proto::Shape) -> Option<proto::Shape> {
        let pt_opt = |opt: Option<&proto::Point>| {
            Some(match opt {
                Some(p) => MessageField::some(self.apply_point(Point::from_proto(p))?.to_proto()),
                None => MessageField::none(),
            })
        };
        let kind = match shape_proto.kind.as_ref() {
            None => None,
            Some(k) => Some(match k {
                shape::Kind::Path(path) => {
                    let mut segments = Vec::with_capacity(path.segments.len());
                    for seg in &path.segments {
                        let seg_kind = match seg.kind.as_ref() {
                            None => None,
                            Some(sk) => Some(match sk {
                                path_segment::Kind::MoveTo(m) => {
                                    path_segment::Kind::MoveTo(Box::new(proto::MoveTo {
                                        to: pt_opt(m.to.as_option())?,
                                        ..Default::default()
                                    }))
                                }
                                path_segment::Kind::LineTo(l) => {
                                    path_segment::Kind::LineTo(Box::new(proto::LineTo {
                                        to: pt_opt(l.to.as_option())?,
                                        ..Default::default()
                                    }))
                                }
                                path_segment::Kind::CubicTo(c) => {
                                    path_segment::Kind::CubicTo(Box::new(proto::CubicTo {
                                        c1: pt_opt(c.c1.as_option())?,
                                        c2: pt_opt(c.c2.as_option())?,
                                        to: pt_opt(c.to.as_option())?,
                                        ..Default::default()
                                    }))
                                }
                                path_segment::Kind::QuadTo(q) => {
                                    path_segment::Kind::QuadTo(Box::new(proto::QuadTo {
                                        c: pt_opt(q.c.as_option())?,
                                        to: pt_opt(q.to.as_option())?,
                                        ..Default::default()
                                    }))
                                }
                                path_segment::Kind::ArcTo(a) => {
                                    if !a.rx.is_finite()
                                        || !a.ry.is_finite()
                                        || !a.x_rotation.is_finite()
                                    {
                                        return None;
                                    }
                                    // Reflection negates x_rotation and flips sweep.
                                    // CCW turn by `turn` degrees subtracts `turn` from SVG's CW x_rotation.
                                    let rot_after_flip = if self.flip {
                                        -a.x_rotation
                                    } else {
                                        a.x_rotation
                                    };
                                    let rot = clean_zero(
                                        (rot_after_flip - f64::from(self.turn.degrees()))
                                            .rem_euclid(360.0),
                                    );
                                    if !rot.is_finite() {
                                        return None;
                                    }
                                    let sweep = if self.flip { !a.sweep } else { a.sweep };
                                    path_segment::Kind::ArcTo(Box::new(proto::ArcTo {
                                        rx: a.rx,
                                        ry: a.ry,
                                        x_rotation: rot,
                                        large_arc: a.large_arc,
                                        sweep,
                                        to: pt_opt(a.to.as_option())?,
                                        ..Default::default()
                                    }))
                                }
                                path_segment::Kind::Close(_) => {
                                    path_segment::Kind::Close(Box::default())
                                }
                            }),
                        };
                        segments.push(proto::PathSegment {
                            kind: seg_kind,
                            ..Default::default()
                        });
                    }
                    shape::Kind::Path(Box::new(proto::Path {
                        segments,
                        ..Default::default()
                    }))
                }
                shape::Kind::Line(line) => shape::Kind::Line(Box::new(proto::Line {
                    from: pt_opt(line.from.as_option())?,
                    to: pt_opt(line.to.as_option())?,
                    ..Default::default()
                })),
                shape::Kind::Polyline(poly) => {
                    let mut points = Vec::with_capacity(poly.points.len());
                    for p in &poly.points {
                        points.push(self.apply_point(Point::from_proto(p))?.to_proto());
                    }
                    shape::Kind::Polyline(Box::new(proto::Polyline {
                        points,
                        ..Default::default()
                    }))
                }
                shape::Kind::Polygon(poly) => {
                    let mut points = Vec::with_capacity(poly.points.len());
                    for p in &poly.points {
                        points.push(self.apply_point(Point::from_proto(p))?.to_proto());
                    }
                    shape::Kind::Polygon(Box::new(proto::Polygon {
                        points,
                        ..Default::default()
                    }))
                }
                shape::Kind::Rect(rect) => {
                    if !rect.width.is_finite()
                        || !rect.height.is_finite()
                        || rect.width < 0.0
                        || rect.height < 0.0
                        || !rect.rx.is_finite()
                        || !rect.ry.is_finite()
                        || rect.rx < 0.0
                        || rect.ry < 0.0
                    {
                        return None;
                    }
                    let x2 = rect.x + rect.width;
                    let y2 = rect.y + rect.height;
                    if !x2.is_finite() || !y2.is_finite() {
                        return None;
                    }
                    let p1 = self.apply_point(Point::new(rect.x, rect.y))?;
                    let p2 = self.apply_point(Point::new(x2, y2))?;
                    let width = (p1.x - p2.x).abs();
                    let height = (p1.y - p2.y).abs();
                    if !width.is_finite() || !height.is_finite() {
                        return None;
                    }
                    let (rx, ry) = if self.turn.is_quarter() {
                        (rect.ry, rect.rx)
                    } else {
                        (rect.rx, rect.ry)
                    };
                    shape::Kind::Rect(Box::new(proto::Rect {
                        x: clean_zero(p1.x.min(p2.x)),
                        y: clean_zero(p1.y.min(p2.y)),
                        width: clean_zero(width),
                        height: clean_zero(height),
                        rx: clean_zero(rx),
                        ry: clean_zero(ry),
                        ..Default::default()
                    }))
                }
                shape::Kind::Circle(circle) => {
                    if !circle.r.is_finite() || circle.r < 0.0 {
                        return None;
                    }
                    let c = self.apply_point(Point::new(circle.cx, circle.cy))?;
                    if !(c.x + circle.r).is_finite()
                        || !(c.x - circle.r).is_finite()
                        || !(c.y + circle.r).is_finite()
                        || !(c.y - circle.r).is_finite()
                    {
                        return None;
                    }
                    shape::Kind::Circle(Box::new(proto::Circle {
                        cx: c.x,
                        cy: c.y,
                        r: circle.r,
                        ..Default::default()
                    }))
                }
                shape::Kind::Ellipse(ellipse) => {
                    if !ellipse.rx.is_finite()
                        || !ellipse.ry.is_finite()
                        || ellipse.rx < 0.0
                        || ellipse.ry < 0.0
                    {
                        return None;
                    }
                    let c = self.apply_point(Point::new(ellipse.cx, ellipse.cy))?;
                    let (rx, ry) = if self.turn.is_quarter() {
                        (ellipse.ry, ellipse.rx)
                    } else {
                        (ellipse.rx, ellipse.ry)
                    };
                    if !(c.x + rx).is_finite()
                        || !(c.x - rx).is_finite()
                        || !(c.y + ry).is_finite()
                        || !(c.y - ry).is_finite()
                    {
                        return None;
                    }
                    shape::Kind::Ellipse(Box::new(proto::Ellipse {
                        cx: c.x,
                        cy: c.y,
                        rx: clean_zero(rx),
                        ry: clean_zero(ry),
                        ..Default::default()
                    }))
                }
            }),
        };
        Some(proto::Shape {
            css_class: shape_proto.css_class.clone(),
            kind,
            ..Default::default()
        })
    }
}

#[cfg(test)]
#[path = "coords_tests.rs"]
mod tests;
