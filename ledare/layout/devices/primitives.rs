//! Primitives drawn from a PDK's rules: arrays of contacts and vias, the
//! metal around them, and stacks of vias from one conductor up to another,
//! of primitives.py, which calls them. Each function returns shapes; it
//! adds nothing to a cell itself.

use pdk_rust_proto::ledare::Cut;
use tech::Tech;

use crate::{Error, Rect, Result, Shape, bounding, ceil, floor, get, put};

/// What a stack of vias holds, by a cut's name and a conductor's: how far
/// that conductor's pad encloses the cut on every side at least (`via`'s
/// `around`).
pub type Around = Vec<(String, Vec<(String, i64)>)>;

/// A conductor's pad's direction, by conductor (`via`'s `horizontal`).
pub type Horizontal = Vec<(String, bool)>;

/// The cut named `name`.
pub(crate) fn cut<'a>(tech: &'a Tech, name: &str) -> Result<&'a Cut> {
    Ok(tech.cut(name)?)
}

/// The cut that joins conductor `below` to `above`.
pub(crate) fn cut_between<'a>(tech: &'a Tech, below: &str, above: &str) -> Result<&'a Cut> {
    Ok(&tech.pdk().layout.cuts[tech.cut_between(below, above)?])
}

/// The conductor above "m1" and the cut to it, the first via.
pub(crate) fn first_via(tech: &Tech) -> Result<&Cut> {
    let conductors = tech.conductors();
    let m1 = conductors
        .iter()
        .position(|layer| *layer == "m1")
        .ok_or_else(|| Error::Value("tuple.index(x): x not in tuple".to_string()))?;
    let above = conductors
        .get(m1 + 1)
        .ok_or_else(|| Error::Index("tuple index out of range".to_string()))?;
    cut_between(tech, "m1", above)
}

/// `a + b`, refused past 64 bits, which Python's ints would hold and no
/// layout reaches: the rules' own refusal (`tech::Error::Overflow`).
fn plus(a: i64, b: i64) -> Result<i64> {
    a.checked_add(b).ok_or(Error::Tech(tech::Error::Overflow))
}

/// `a - b`, refused past 64 bits.
fn minus(a: i64, b: i64) -> Result<i64> {
    a.checked_sub(b).ok_or(Error::Tech(tech::Error::Overflow))
}

/// `a * b`, refused past 64 bits.
fn times(a: i64, b: i64) -> Result<i64> {
    a.checked_mul(b).ok_or(Error::Tech(tech::Error::Overflow))
}

/// How many cuts fit in a row `length` long (at least one).
pub fn cut_count(tech: &Tech, cut: &str, length: i64) -> Result<i64> {
    let c = self::cut(tech, cut)?;
    Ok(floor(plus(length, c.space_nm)?, plus(c.size_nm, c.space_nm)?)?.max(1))
}

/// The space that a guard ring's column of `contact_rows` rows of contacts
/// keeps between its contacts and from its tap rows', both ways: the
/// array's, where the PDK has an array rule (GF180MCU's CO.2b) and the rows
/// are as many as an array counts, as the column's contacts and its tap
/// rows' may form one array as the PDK's deck reads one; else None, the
/// contacts' own space.
pub fn ring_space(tech: &Tech, contact_rows: i64) -> Result<Option<i64>> {
    let c = cut(tech, "contact")?;
    if c.array_space_nm != 0 && contact_rows >= i64::from(c.array_cuts) {
        return Ok(Some(c.array_space_nm));
    }
    Ok(None)
}

/// The space that a guard ring's column of `contact_rows` rows of contacts
/// keeps from its tap rows' contacts: the array's (`ring_space`) or the
/// contacts' own; or, where the PDK says how its decks read contacts as
/// one array (`Cut.array_reach_nm`), a grid step past that reach, which
/// keeps the column's contacts and the tap rows' apart as two (GF180MCU's
/// CO.2b).
pub fn ring_gap(tech: &Tech, contact_rows: i64) -> Result<i64> {
    let mut space = match ring_space(tech, contact_rows)? {
        Some(space) if space != 0 => space,
        _ => cut(tech, "contact")?.space_nm,
    };
    let reach = cut(tech, "contact")?.array_reach_nm;
    if reach != 0 {
        space = space.max(reach + tech.grid());
    }
    Ok(space)
}

/// The largest array of cuts that fits in `region`, centred in it. At
/// least one cut, centred, even if `region` is smaller than a cut. An array
/// as long both ways as the cut's `array_cuts` keeps its cuts its
/// `array_space_nm` apart, where the PDK has that rule (GF180MCU's V*.2b),
/// which may fit fewer. Given `space`, the cuts keep it both ways, however
/// many fit: a guard ring's column keeps an array's space where its cuts
/// may join its tap rows' in one (`mos::tap_row`'s `array_across`).
///
/// Its arithmetic is exact within 64 bits and refuses past them, where a
/// region's width, a count's span or a cut's place would pass them
/// (`tech::Error::Overflow`), rather than panic. A region that holds in 64
/// bits but is very wide gets a cut at every pitch of it, as Python's did.
pub fn cuts(
    tech: &Tech,
    cut: &str,
    region: &Rect,
    net: &str,
    space: Option<i64>,
) -> Result<Vec<Shape>> {
    let c = self::cut(tech, cut)?;
    let size = c.size_nm;
    // Each extent is read where Python read it, after the columns' count,
    // so that a count that stops (a pitch of 0) stops before the height.
    let overflow = || Error::Tech(tech::Error::Overflow);
    let width = || region.checked_width().ok_or_else(overflow);
    let height = || region.checked_height().ok_or_else(overflow);
    let fitting = |space: i64| -> Result<(i64, i64)> {
        let pitch = plus(size, space)?;
        let columns = floor(plus(width()?, space)?, pitch)?.max(1);
        let rows = floor(plus(height()?, space)?, pitch)?.max(1);
        Ok((columns, rows))
    };
    if let Some(space) = space {
        let (columns, rows) = fitting(space)?;
        return grid(tech, cut, region, net, size, space, columns, rows);
    }
    let mut space = c.space_nm;
    let mut columns = cut_count(tech, cut, width()?)?;
    let mut rows = cut_count(tech, cut, height()?)?;
    if c.array_space_nm != 0 && columns.min(rows) >= i64::from(c.array_cuts) {
        space = c.array_space_nm;
        (columns, rows) = fitting(space)?;
    }
    grid(tech, cut, region, net, size, space, columns, rows)
}

/// `columns` by `rows` cuts `space` apart, centred in `region`, column by
/// column.
#[allow(clippy::too_many_arguments)]
fn grid(
    tech: &Tech,
    cut: &str,
    region: &Rect,
    net: &str,
    size: i64,
    space: i64,
    columns: i64,
    rows: i64,
) -> Result<Vec<Shape>> {
    let pitch = plus(size, space)?;
    let span = |count: i64| plus(times(count, size)?, times(count - 1, space)?);
    let x0 = tech.snap_down(minus(region.cx(), floor(span(columns)?, 2)?)?)?;
    let y0 = tech.snap_down(minus(region.cy(), floor(span(rows)?, 2)?)?)?;
    let mut found = Vec::new();
    for i in 0..columns {
        let x = plus(x0, times(i, pitch)?)?;
        for j in 0..rows {
            let y = plus(y0, times(j, pitch)?)?;
            found.push(Shape::new(
                cut,
                Rect::checked(x, y, plus(x, size)?, plus(y, size)?)?,
                net,
            ));
        }
    }
    Ok(found)
}

/// The smallest rectangle on `layer` that encloses `inner` (cuts) as the
/// rules require, and is at least `layer`'s minimum width and, if `area`,
/// its minimum area. The larger "end" enclosure is on the left and right
/// if `horizontal`, at the top and bottom if not; by default, at the ends
/// of the longer side.
pub fn enclose(
    tech: &Tech,
    layer: &str,
    inner: &[Shape],
    horizontal: Option<bool>,
    area: bool,
) -> Result<Rect> {
    let Some(first) = inner.first() else {
        return Err(Error::Value("no rectangles to bound".to_string()));
    };
    let rects: Vec<Rect> = inner.iter().map(|shape| shape.rect).collect();
    enclose_rects(tech, layer, &first.layer, &rects, horizontal, area)
}

/// `enclose` of cuts on layer `cut` at `rects`, of which there is one at
/// least.
pub fn enclose_rects(
    tech: &Tech,
    layer: &str,
    cut: &str,
    rects: &[Rect],
    horizontal: Option<bool>,
    area: bool,
) -> Result<Rect> {
    let bounds = bounding(rects.iter().copied())?;
    let enclosure = tech.enclosure(layer, cut)?;
    let horizontal = horizontal.unwrap_or(bounds.width() >= bounds.height());
    let rect = if horizontal {
        bounds.grown(enclosure.ends, enclosure.sides)?
    } else {
        bounds.grown(enclosure.sides, enclosure.ends)?
    };
    at_least(tech, layer, &rect, horizontal, area)
}

/// `rect`, grown about its centre to `layer`'s minimum width and (if
/// `area`) area: the area by lengthening it along x if `horizontal`, along
/// y if not.
pub fn at_least(
    tech: &Tech,
    layer: &str,
    rect: &Rect,
    horizontal: bool,
    area: bool,
) -> Result<Rect> {
    let width = tech.width(layer)?;
    let grid = tech.grid();
    // Grow symmetrically by whole grid steps on each side.
    let mut rect = *rect;
    if rect.width() < width {
        rect = rect.grown(half(width - rect.width(), grid)?, 0)?;
    }
    if rect.height() < width {
        rect = rect.grown(0, half(width - rect.height(), grid)?)?;
    }
    let least = if area { tech.area(layer)? } else { 0 };
    if least != 0 && rect.area() < least {
        if horizontal {
            let need = ceil(least, rect.height())? - rect.width();
            rect = rect.grown(half(need, grid)?, 0)?;
        } else {
            let need = ceil(least, rect.width())? - rect.height();
            rect = rect.grown(0, half(need, grid)?)?;
        }
    }
    Ok(rect)
}

/// Half of `amount`, rounded up to the grid.
fn half(amount: i64, grid: i64) -> Result<i64> {
    Ok(ceil(amount, 2 * grid)? * grid)
}

/// What a stack of vias asks besides its ends and point (`via`).
#[derive(Clone, Debug, Default)]
pub struct Stack {
    /// By conductor, whether its pad's long side runs along x.
    pub horizontal: Horizontal,
    /// The conductors whose pads are on larger shapes of the net.
    pub landed: Vec<String>,
    /// By cut, the region about the point that its pads may fill.
    pub regions: Vec<(String, Rect)>,
    /// By cut and conductor, the least enclosure on every side.
    pub around: Around,
    /// By cut, its own point.
    pub centers: Vec<(String, (i64, i64))>,
}

/// A stack of cuts at (x, y) from conductor `bottom` up to `top`, with a
/// pad on every conductor from `bottom` to `top`, as primitives.py's `via`
/// says: the cuts, then the pads, by conductor, in the order first padded.
pub fn via(
    tech: &Tech,
    bottom: &str,
    top: &str,
    x: i64,
    y: i64,
    net: &str,
    stack: &Stack,
) -> Result<Vec<Shape>> {
    let conductors = tech.conductors();
    let cuts_list = &tech.pdk().layout.cuts;
    let mut found: Vec<Shape> = Vec::new();
    let mut pads: Vec<(String, Rect)> = Vec::new();
    let mut bottom = bottom.to_string();
    for index in tech.stack(&bottom, top)? {
        let cut = &cuts_list[index];
        let (cx, cy) = get(&stack.centers, &cut.name).copied().unwrap_or((x, y));
        let size = cut.size_nm;
        let below = below_of(cut, &bottom)?;
        let layers: Vec<&str> = [below, cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let mut squares = vec![Shape::new(
            &cut.name,
            Rect::centered(cx, cy, size, size)?,
            net,
        )];
        let around = get(&stack.around, &cut.name);
        if let Some(region) = get(&stack.regions, &cut.name) {
            let inset = array_inset(tech, &cut.name, &layers, around.map(Vec::as_slice))?;
            let inner = region.moved(cx, cy).grown(-inset, -inset)?;
            if inner.width() >= size && inner.height() >= size {
                squares = cuts(tech, &cut.name, &inner, net, None)?;
            }
        }
        found.extend(squares.iter().cloned());
        for layer in &layers {
            let along_x = match get(&stack.horizontal, layer) {
                Some(along) => *along,
                None => default_horizontal(tech, layer),
            };
            let landed = stack.landed.iter().any(|l| l == layer);
            let mut pad = enclose(tech, layer, &squares, Some(along_x), !landed)?;
            let least = around
                .and_then(|figures| get(figures, layer))
                .copied()
                .unwrap_or(0);
            if least != 0 {
                let bounds = bounding(squares.iter().map(|square| square.rect))?;
                let grow = tech.snap_up(least)?;
                pad = pad.union(&bounds.grown(grow, grow)?);
            }
            let pad = match get(&pads, layer) {
                Some(before) => before.union(&pad),
                None => pad,
            };
            put(&mut pads, layer, pad);
        }
        bottom = cut.above.clone();
    }
    found.extend(
        pads.iter()
            .map(|(layer, rect)| Shape::new(layer, *rect, net)),
    );
    Ok(found)
}

/// The conductor below `cut` that a stack from `bottom` stands on: `bottom`
/// where the cut joins it, else the first that it joins.
fn below_of<'a>(cut: &'a Cut, bottom: &'a str) -> Result<&'a str> {
    if cut.below.iter().any(|b| b == bottom) {
        return Ok(bottom);
    }
    cut.below
        .first()
        .map(String::as_str)
        .ok_or_else(|| Error::Index("list index out of range".to_string()))
}

/// For `via`'s `regions`: each cut of the stack from `bottom` up to `top`
/// as `cuts` cuts in a row about the via's point, along `along`, "x" or
/// "y", the region that their pads hold them in by `array_inset`, by cut.
/// Empty for one cut.
pub fn row_regions(
    tech: &Tech,
    bottom: &str,
    top: &str,
    cuts: i64,
    along: &str,
    around: &Around,
) -> Result<Vec<(String, Rect)>> {
    if cuts < 2 {
        return Ok(Vec::new());
    }
    if along != "x" && along != "y" {
        return Err(Error::Tech(tech::Error::Rules(format!(
            "cuts stand along x or y, not {}",
            tech::repr(along)
        ))));
    }
    let conductors = tech.conductors();
    let cuts_list = &tech.pdk().layout.cuts;
    let mut regions: Vec<(String, Rect)> = Vec::new();
    let mut below = bottom.to_string();
    for index in tech.stack(bottom, top)? {
        let cut = &cuts_list[index];
        let layers: Vec<&str> = [below_of(cut, &below)?, cut.above.as_str()]
            .into_iter()
            .filter(|layer| conductors.contains(layer))
            .collect();
        let figures = get(around, &cut.name).map(Vec::as_slice);
        let inset = array_inset(tech, &cut.name, &layers, figures)?;
        let long = cuts * cut.size_nm + (cuts - 1) * cut.space_nm + 2 * inset;
        let short = cut.size_nm + 2 * inset;
        let (w, h) = if along == "x" {
            (long, short)
        } else {
            (short, long)
        };
        let region = Rect::checked(
            floor(-w, 2)?,
            floor(-h, 2)?,
            w - floor(w, 2)?,
            h - floor(h, 2)?,
        )?;
        put(&mut regions, &cut.name, region);
        below = cut.above.clone();
    }
    Ok(regions)
}

/// How far an array of `cut`'s cuts stands within the region that its pads
/// may fill (`via`'s `regions`): the most, over the conductors `layers`
/// that it joins, of their end enclosure of it, or of the figure that
/// `around` gives by conductor, on the grid, where that is more, as the PDK
/// asks for a matched device's cuts (`Tech::matched_enclosure`).
pub fn array_inset(
    tech: &Tech,
    cut: &str,
    layers: &[&str],
    around: Option<&[(String, i64)]>,
) -> Result<i64> {
    let mut inset: Option<i64> = None;
    for layer in layers {
        let ends = tech.enclosure(layer, cut)?.ends;
        let figure = around
            .and_then(|figures| get(figures, layer))
            .copied()
            .unwrap_or(0);
        let reach = ends.max(tech.snap_up(figure)?);
        inset = Some(inset.map_or(reach, |most| most.max(reach)));
    }
    Ok(inset.unwrap_or(0))
}

/// Whether a pad on `layer` runs along x by default: on even metals
/// ("m2", "m4"), as wires usually run, and along y on odd ones and other
/// conductors.
pub fn default_horizontal(tech: &Tech, layer: &str) -> bool {
    tech.pdk()
        .layout
        .metals
        .iter()
        .position(|metal| metal == layer)
        .is_some_and(|index| index % 2 == 1)
}

/// The pad on conductor `layer` around one `cut` in a wire, centred on the
/// origin.
pub fn via_pad(tech: &Tech, layer: &str, cut: &str, horizontal: bool) -> Result<Rect> {
    let size = self::cut(tech, cut)?.size_nm;
    let square = Rect::centered(0, 0, size, size)?;
    enclose_rects(tech, layer, cut, &[square], Some(horizontal), false)
}
