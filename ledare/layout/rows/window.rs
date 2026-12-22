// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A pin's landing window on a row's metal (the old native_ports.py's
//! `vertical_window`; rows/native/records.rs calls [`vertical_window`]): a
//! fixed-x window covered by real native metal, narrowed from it, which need
//! be no drawn shape.

use geometry::Rect;
use spacing::Shape;
use tech::Tech;

/// Why a strap has no window.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A rule's.
    Tech(tech::Error),
    /// No native metal covers it: the old native_ports.py's `CellError`,
    /// with its words.
    Uncovered(String),
    /// A window that Python's `Rect` refuses as empty.
    Empty(geometry::Empty),
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Self {
        Error::Tech(error)
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Tech(error) => error.fmt(f),
            Error::Uncovered(words) => f.write_str(words),
            Error::Empty(empty) => empty.fmt(f),
        }
    }
}

/// The window of strap `strap`, contact `name`'s, at a fixed x, covered by
/// the largest of `shapes` of its layer and net that holds a via's width
/// across it, and that shape's rectangle. A primitive's nominal escape
/// strap may extend into empty space; this binds only the portion covered
/// by a same-net native rectangle, choosing no routing layer, direction or
/// side.
pub fn vertical_window(
    tech: &Tech,
    name: &str,
    strap: &Shape<'_>,
    shapes: &[Shape<'_>],
) -> Result<(Rect, Rect), Error> {
    let step = 2 * tech.grid();
    let width = -(-tech.width(strap.layer)?).div_euclid(step) * step;
    let cx = strap.rect.cx();
    let x = tech.snap_down(cx.abs())? * if cx < 0 { -1 } else { 1 };
    let half = width.div_euclid(2);
    let (strap_rect, mut native): (Rect, Option<Rect>) = (strap.rect, None);
    for s in shapes {
        let r = s.rect;
        if s.layer == strap.layer
            && s.net == strap.net
            && r.x0 <= x - half
            && r.x1 >= x + half
            && r.y1.min(strap_rect.y1) - r.y0.max(strap_rect.y0) >= width
        {
            let key = |r: &Rect| (r.area(), r.x0, r.y0, r.x1, r.y1);
            // Python's max keeps the first of the largest.
            if native.is_none_or(|n| key(&r) > key(&n)) {
                native = Some(r);
            }
        }
    }
    let native = native
        .ok_or_else(|| Error::Uncovered(format!("{name}: no covered native landing window")))?;
    let window = Rect::checked(
        x - half,
        strap_rect.y0.max(native.y0),
        x + half,
        strap_rect.y1.min(native.y1),
    )
    .map_err(Error::Empty)?;
    Ok((window, native))
}
