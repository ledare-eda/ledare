//! Each block's own dummy fill, from its PDK's generator, and the marks
//! that keep a chip's fill off the block once it is filled, as fill.py
//! fills it, to the byte (proposals/layout_in_rust.md, step 10;
//! decisions/layout_library.md, "A block carries its own fill, ...").
//!
//! The PDK's generator (`Verification.fill`: GF180MCU's fill_all.rb, which
//! KLayout runs, or SKY130's Magic fill style, wafflefill) fills each block's
//! cell, bottom up, on the PDK's own lattice: the cell placed in a runner of
//! its own, `ledare_fill_run`, with each fill layer's `block` drawn where the
//! block's fill may not go, a ring inside the box and the whole box on a layer
//! that the block leaves open (`plans`). What the generator adds is the cell's
//! fill: the polygons on the fill layers of its output, flat, each as its
//! integer points from its lowest-left, turning anticlockwise (`Key`), but
//! those that the runner held already. A block whose schematic declares
//! mirror images, where the PDK asks for it, is refused until 10a-2 ports its
//! mirrored fill.
//!
//! What a cell gets is a cell of its own, the cell's name with `_fill`, placed
//! at the origin last among its elements, which holds its fill's squares, in
//! their keys' order, and then the marks over its box, each a closed
//! rectangle from its lower left, anticlockwise; the cells added after the
//! drawn ones, bottom up. The marks that the PDK's layer table doesn't define
//! (`stripped`) leave every cell's but the top's. The rest of the GDS is as
//! drawn, every structure's dates and the library's those that gdstk wrote,
//! so that the file is the one that fill.py's gdstk wrote, which every
//! check reads (`gds`, which writes a library as gdstk held it).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::path::{Path, PathBuf};

use cell_rust_proto::ledare::{Cell, Geometry, Library as Cells, cell};
use circuit_rust_proto::ledare::{Package, module};
use gds::{Boundary, Element, ElementKind, Library, Point, Reference, Structure};
use pdk_rust_proto::ledare::{
    Fill, FillLayer, FillMark, KlayoutFill, MagicFill, Pdk, fill as generator,
};

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;

/// What a cell's fill cell is named after it (fill_cells.py's `SUFFIX`).
pub const SUFFIX: &str = "_fill";

/// How far beyond a block's box the generator's frame reaches, in nm: past
/// the spaces that it keeps from what stands outside.
const MARGIN_NM: i64 = 40_000;

/// The dates that gdstk writes of every structure and of the library, its
/// timestamp, 1 January 2000 (gds.py's `TIMESTAMP`), as GDS's years from
/// 1900.
const DATES: [i16; 12] = [100, 1, 1, 0, 0, 0, 100, 1, 1, 0, 0, 0];

/// A rectangle in nanometres: x0, y0, x1, y1.
pub type BoxNm = (i64, i64, i64, i64);

/// A polygon's GDS layer and datatype, and its points in nanometres.
pub type Polygon = (u16, u16, Vec<(i64, i64)>);

/// A polygon as its layer, its datatype and its points from its lowest-left
/// point, turning anticlockwise (`canonical`), by which a generator's output
/// is told from what it read, whichever tool wrote it.
pub type Key = (u16, u16, Vec<(i64, i64)>);

/// The tools that run the PDKs' generators: KLayout's strmrun and Magic.
#[derive(Debug, Clone)]
pub struct Tools {
    pub klayout: PathBuf,
    pub magic: PathBuf,
}

/// How a block's cell is filled: the layers that it leaves open, and
/// whether its fill is mirrored across its axis, and across its middle
/// row too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub open: BTreeSet<String>,
    pub mirrored: bool,
    pub across_middle: bool,
}

/// The PDK has no fill generator, a block leaves open part of what a mark
/// keeps, the generator failed, or the fill meets what it doesn't read;
/// its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FillError(pub String);

impl fmt::Display for FillError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for FillError {}

fn failed(words: impl Into<String>) -> FillError {
    FillError(words.into())
}

/// A cell's geometry, a default one's of a cell drawn elsewhere, as a
/// message's field reads where it isn't set.
fn geometry(cell: &Cell) -> &Geometry {
    static NONE: std::sync::OnceLock<Geometry> = std::sync::OnceLock::new();
    match &cell.body {
        Some(cell::Body::Geometry(geometry)) => geometry,
        _ => NONE.get_or_init(Geometry::default),
    }
}

/// Whether `cell` is drawn elsewhere, of a GDS of its own.
fn drawn_elsewhere(cell: &Cell) -> bool {
    matches!(&cell.body, Some(cell::Body::ExternalGds(_)))
}

/// The PDK's KLayout fill script, where its generator is one.
fn klayout(spec: &Fill) -> Option<&KlayoutFill> {
    match &spec.generator {
        Some(generator::Generator::Klayout(found)) => Some(found),
        _ => None,
    }
}

/// The PDK's Magic fill style, where its generator is one.
fn magic(spec: &Fill) -> Option<&MagicFill> {
    match &spec.generator {
        Some(generator::Generator::Magic(found)) => Some(found),
        _ => None,
    }
}

/// The plan of each block in a layout's cells, `cells`, of the schematic
/// `package`, where the PDK mirrors a declaring block's fill
/// (`mirrored`): the top cell's and those of the blocks that it places, at
/// whatever depth, but cells drawn elsewhere, which are no block of
/// Ledare's and are filled as part of the cell that places them (fill.py's
/// `plans`).
pub fn plans(
    cells: &Cells,
    package: &Package,
    mirrored: bool,
) -> Result<BTreeMap<String, Plan>, FillError> {
    let external: BTreeSet<&str> = (cells.cells.iter())
        .filter(|c| drawn_elsewhere(c))
        .map(|c| c.name.as_str())
        .collect();
    let placed: BTreeSet<&str> = (cells.cells.iter())
        .filter(|c| !drawn_elsewhere(c))
        .flat_map(|c| geometry(c).placements.iter())
        .map(|p| p.cell.as_str())
        .filter(|cell| !external.contains(cell))
        .collect();
    // The last module of each name, as a dict of them keeps it.
    let modules: HashMap<&str, &circuit_rust_proto::ledare::Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let mut found = BTreeMap::new();
    for cell in &cells.cells {
        if !placed.contains(cell.name.as_str()) && cell.name != cells.top {
            continue;
        }
        let declares = match modules.get(cell.name.as_str()) {
            Some(module) if matches!(module.body, Some(module::Body::Netlist(_))) => {
                // `pairs(module) or mirrored(module)`: the second asked only
                // where the first finds none.
                let pairs =
                    circuit::symmetry::pairs(module).map_err(|error| failed(error.to_string()))?;
                !pairs.is_empty()
                    || !circuit::symmetry::mirrored(module)
                        .map_err(|error| failed(error.to_string()))?
                        .is_empty()
            }
            _ => false,
        };
        let open = (geometry(cell).open_layers.iter())
            .flat_map(|s| s.layers.iter().cloned())
            .collect();
        found.insert(
            cell.name.clone(),
            Plan {
                open,
                mirrored: mirrored && declares,
                across_middle: mirrored && declares && geometry(cell).top_to_bottom,
            },
        );
    }
    Ok(found)
}

/// Where the fill writes a run's files, and the PDK's root, which its
/// scripts and tech file are under.
#[derive(Debug, Clone)]
pub struct Places {
    pub workdir: PathBuf,
    pub pdk_root: PathBuf,
}

/// `drawn`, a block's GDS as its layout drew it, of the file `name`, with
/// each block's fill and marks as `planned` (`plans`) says, the blocks that
/// it places bottom up and then its top cell, and the marks that are
/// stripped taken off every cell but the top's: the file's bytes (fill.py's
/// `fill`).
pub fn fill(
    drawn: &[u8],
    name: &str,
    pdk: &Pdk,
    tools: &Tools,
    planned: &BTreeMap<String, Plan>,
    places: &Places,
) -> Result<Vec<u8>, FillError> {
    let spec: &Fill = &pdk.verification.fill;
    if klayout(spec).is_none() && magic(spec).is_none() {
        return Err(failed(format!(
            "{}'s descriptor names no fill generator",
            pdk.name
        )));
    }
    let mut library = gds::read(drawn).map_err(|error| failed(format!("{name}: {error}")))?;
    let tops: Vec<String> = library.tops().iter().map(|s| s.name.clone()).collect();
    let [top] = &tops[..] else {
        return Err(failed(format!("{name} must have one top cell")));
    };
    let top = top.clone();
    std::fs::create_dir_all(&places.workdir)
        .map_err(|error| failed(format!("{}: {error}", places.workdir.display())))?;
    let tech = if let Some(style) = magic(spec) {
        magic_tech(&places.pdk_root, style, &places.workdir)?
    } else {
        PathBuf::new()
    };
    let blocks: BTreeSet<&str> = (planned.keys())
        .map(String::as_str)
        .filter(|cell| *cell != top)
        .collect();
    let order = bottom_up(&library, &top, &blocks);
    let mut holders: Vec<usize> = Vec::new();
    for (k, cell) in order.iter().enumerate() {
        let plan = planned.get(cell).cloned().unwrap_or_default();
        let marks = marks(spec, &plan, cell)?;
        let mut holder = Structure {
            name: format!("{cell}{SUFFIX}"),
            dates: DATES,
            class: None,
            elements: Vec::new(),
        };
        if let Some(found) = bounding_box(&library, cell)? {
            let run = Run {
                cell,
                box_nm: found,
                plan: &plan,
                pdk,
                spec,
                tools,
                pdk_root: &places.pdk_root,
                tech: &tech,
            };
            let filled = run.filled(&library, &places.workdir.join(k.to_string()))?;
            for key in &filled {
                holder.elements.push(boundary(key)?);
            }
            let (x0, y0, x1, y1) = found;
            for mark in &marks {
                let rectangle = rectangle(x0, y0, x1, y1);
                holder.elements.push(boundary(&(
                    gds_layer(mark.gds.layer)?,
                    gds_layer(mark.gds.datatype)?,
                    rectangle,
                ))?);
            }
        }
        let placed = library
            .structures
            .iter_mut()
            .find(|s| s.name == *cell)
            .expect("a cell that the order found");
        placed.elements.push(Element {
            kind: ElementKind::Reference(Reference {
                structure: holder.name.clone(),
                transform: None,
                origin: Point { x: 0, y: 0 },
                array: None,
            }),
            flags: None,
            plex: None,
            properties: Vec::new(),
        });
        library.structures.push(holder);
        holders.push(library.structures.len() - 1);
    }
    let stripped: BTreeSet<(u16, u16)> = (spec.marks.iter())
        .filter(|m| m.stripped)
        .map(|m| Ok((gds_layer(m.gds.layer)?, gds_layer(m.gds.datatype)?)))
        .collect::<Result<_, FillError>>()?;
    for &holder in &holders[..holders.len().saturating_sub(1)] {
        library.structures[holder].elements.retain(|element| {
            !matches!(&element.kind, ElementKind::Boundary(b) if stripped.contains(&(b.layer, b.datatype)))
        });
    }
    library.dates = DATES;
    for structure in &mut library.structures {
        structure.dates = DATES;
    }
    library
        .write()
        .map_err(|error| failed(format!("{name}: {error}")))
}

/// The points of the rectangle from (x0, y0) to (x1, y1), from its lower
/// left, anticlockwise, as gdstk's `rectangle` gives them.
fn rectangle(x0: i64, y0: i64, x1: i64, y1: i64) -> Vec<(i64, i64)> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

/// A GDS layer's or datatype's number, which two bytes hold.
fn gds_layer(number: i32) -> Result<u16, FillError> {
    u16::try_from(number).map_err(|_| failed(format!("a GDS layer of {number}, past 0 to 65,535")))
}

/// A coordinate in nanometres as GDS holds it, at 1 nm a unit.
fn coordinate(value: i64) -> Result<i32, FillError> {
    i32::try_from(value).map_err(|_| {
        failed(format!(
            "a coordinate of {value} nm, past the 32 bits that GDS holds"
        ))
    })
}

/// The boundary of `key`'s polygon, closed, as gdstk writes a polygon.
fn boundary(key: &Key) -> Result<Element, FillError> {
    let (layer, datatype, points) = key;
    let mut written = (points.iter())
        .map(|&(x, y)| {
            Ok(Point {
                x: coordinate(x)?,
                y: coordinate(y)?,
            })
        })
        .collect::<Result<Vec<_>, FillError>>()?;
    if let Some(&first) = written.first() {
        written.push(first);
    }
    Ok(Element {
        kind: ElementKind::Boundary(Boundary {
            layer: *layer,
            datatype: *datatype,
            points: written,
        }),
        flags: None,
        plex: None,
        properties: Vec::new(),
    })
}

/// The marks of a block's box: each but those of what it leaves open; the
/// FillError of one that it leaves open in part, which then can't be marked.
pub fn marks<'s>(spec: &'s Fill, plan: &Plan, name: &str) -> Result<Vec<&'s FillMark>, FillError> {
    let mut found = Vec::new();
    for mark in &spec.marks {
        let keeps: BTreeSet<&str> = mark.keeps.iter().map(String::as_str).collect();
        let open: BTreeSet<&str> = plan.open.iter().map(String::as_str).collect();
        let shared: Vec<&str> = keeps.intersection(&open).copied().collect();
        let closed: Vec<&str> = keeps.difference(&open).copied().collect();
        if !shared.is_empty() && !closed.is_empty() {
            return Err(failed(format!(
                "{name} leaves {} open but not {}, which {} keeps the fill out of with it: leave all \
                 of them open, or none",
                shared.join(", "),
                closed.join(", "),
                mark.name
            )));
        }
        if shared.is_empty() {
            found.push(mark);
        }
    }
    Ok(found)
}

/// Whether `line`, stripped of its leading space, starts with `word` and
/// then what `after` accepts, of the character after it, none at the end.
fn starts_with_word(line: &str, word: &str, after: impl Fn(Option<char>) -> bool) -> bool {
    line.trim_start()
        .strip_prefix(word)
        .is_some_and(|rest| after(rest.chars().next()))
}

/// Whether `c` ends a word as a regex's `\b` reads it after a word's last
/// character: none, or no letter, digit or underscore.
fn word_ends(c: Option<char>) -> bool {
    c.is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
}

/// A copy of the PDK's Magic tech file in `workdir` whose fill style's
/// output layers keep only `magic.passes`, where it names any, and whose
/// obstructions take the types of `magic.keep_outs` besides theirs; the copy's path (fill.py's `_magic_tech`), of the PDK's Magic
/// fill style `magic`.
pub fn magic_tech(
    pdk_root: &Path,
    magic: &MagicFill,
    workdir: &Path,
) -> Result<PathBuf, FillError> {
    let source = pdk_root.join(&magic.tech);
    let text = std::fs::read_to_string(&source)
        .map_err(|error| failed(format!("{}: {error}", source.display())))?;
    let lines: Vec<&str> = text.lines().collect();
    let name = magic.style.split('(').next().unwrap_or("");
    let start = lines.iter().position(|line| {
        line.trim_start().strip_prefix("style").is_some_and(|rest| {
            rest.starts_with(char::is_whitespace)
                && rest
                    .trim_start()
                    .strip_prefix(name)
                    .is_some_and(|after| word_ends(after.chars().next()))
        })
    });
    let Some(start) = start else {
        return Err(failed(format!("{} has no style {name}", magic.tech)));
    };
    let end = (start + 1..lines.len())
        .find(|&k| {
            starts_with_word(lines[k], "style", |c| c.is_some_and(char::is_whitespace))
                || starts_with_word(lines[k], "end", word_ends)
        })
        .unwrap_or(lines.len());
    let section = &lines[start + 1..end];
    // The passes: the templayers that place slots.
    let mut passes: BTreeSet<&str> = BTreeSet::new();
    let mut current: Option<&str> = None;
    for line in section {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.first().copied() {
            Some("templayer") if words.len() >= 2 => current = Some(words[1]),
            Some("layer" | "variants") => current = None,
            Some("slots") => {
                if let Some(pass) = current {
                    passes.insert(pass);
                }
            }
            _ => {}
        }
    }
    let keep: BTreeSet<&str> = magic.passes.iter().map(String::as_str).collect();
    let missing: Vec<&str> = keep.difference(&passes).copied().collect();
    if !missing.is_empty() {
        return Err(failed(format!(
            "{}'s {} has no fill pass {}",
            magic.tech,
            magic.style,
            missing.join(", ")
        )));
    }
    // Each keep-out's type and what it adds, the last of a type, as a dict
    // of them keeps it.
    let mut extra: HashMap<&str, &[String]> = HashMap::new();
    for keep_out in &magic.keep_outs {
        extra.insert(keep_out.r#type.as_str(), &keep_out.also);
    }
    let kept_of = |names: &str| -> Vec<String> {
        names
            .split(',')
            .filter(|s| !passes.contains(s) || keep.contains(s))
            .map(str::to_string)
            .collect()
    };
    let mut out: Vec<String> = Vec::new();
    let mut output = false;
    for line in section {
        let words: Vec<&str> = line.split_whitespace().collect();
        match words.first().copied() {
            Some("templayer") => output = false,
            Some("layer") => output = true,
            _ => {}
        }
        let mut written = (*line).to_string();
        if output && !keep.is_empty() && words.len() >= 2 {
            if words[0] == "layer" && words.len() >= 3 {
                let kept = kept_of(words[2]);
                let kept = if kept.is_empty() {
                    "ledare_none".to_string()
                } else {
                    kept.join(",")
                };
                written = format!(" layer {} {kept}", words[1]);
            } else if words[0] == "or" {
                let kept = kept_of(words[1]);
                written = if kept.is_empty() {
                    format!("#{line}")
                } else {
                    format!(" or {}", kept.join(","))
                };
            }
        } else if !output && !extra.is_empty() {
            let at = match words.first().copied() {
                Some("templayer") => Some(2),
                Some("or") => Some(1),
                _ => None,
            };
            if let Some(at) = at
                && words.len() > at
            {
                let types: Vec<&str> = words[at].split(',').collect();
                let mut added: Vec<&str> = Vec::new();
                for typ in &types {
                    for also in extra.get(typ).copied().unwrap_or(&[]) {
                        if !types.contains(&also.as_str()) && !added.contains(&also.as_str()) {
                            added.push(also);
                        }
                    }
                }
                if !added.is_empty() {
                    written = format!("{},{}", line.trim_end(), added.join(","));
                }
            }
        }
        out.push(written);
    }
    let mut text: Vec<String> = lines[..=start].iter().map(|l| (*l).to_string()).collect();
    text.push(" templayer ledare_none".to_string());
    text.extend(out);
    text.extend(lines[end..].iter().map(|l| (*l).to_string()));
    let file = Path::new(&magic.tech)
        .file_name()
        .map_or_else(|| PathBuf::from("tech"), PathBuf::from);
    let path = workdir.join(file);
    std::fs::write(&path, text.join("\n") + "\n")
        .map_err(|error| failed(format!("{}: {error}", path.display())))?;
    Ok(path)
}

/// The cells of `blocks` under `top`, deepest first, those of a depth by
/// name, and then `top`: each cell's blocks come before it (fill.py's
/// `_bottom_up`).
pub fn bottom_up(library: &Library, top: &str, blocks: &BTreeSet<&str>) -> Vec<String> {
    let indices = library.indices();
    let mut depth: HashMap<String, usize> = HashMap::new();
    // Walked with a stack of its own, a frame each reference, each
    // structure's references in their order, as the Python's recursion
    // walked them.
    let mut stack: Vec<(usize, usize, usize)> = Vec::new();
    if let Some(&at) = indices.get(top) {
        stack.push((at, 0, 0));
    }
    while let Some(frame) = stack.last_mut() {
        let (at, next, level) = *frame;
        let references: Vec<&str> = (library.structures[at].elements.iter())
            .filter_map(|e| match &e.kind {
                ElementKind::Reference(r) => Some(r.structure.as_str()),
                _ => None,
            })
            .collect();
        let Some(&child) = references.get(next) else {
            stack.pop();
            continue;
        };
        frame.1 += 1;
        let Some(&child_at) = indices.get(child) else {
            continue;
        };
        if blocks.contains(child) && depth.get(child).is_none_or(|&d| d < level + 1) {
            depth.insert(child.to_string(), level + 1);
        }
        stack.push((child_at, 0, level + 1));
    }
    let mut order: Vec<String> = depth.keys().cloned().collect();
    order.sort_by(|a, b| depth[b].cmp(&depth[a]).then_with(|| a.cmp(b)));
    order.push(top.to_string());
    order
}

/// A placement's transform of a point in nanometres: a reflection about
/// the x axis, then a turn by a multiple of 90 degrees, at a magnification
/// of 1, the fill's own; a FillError of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Turn {
    reflected: bool,
    quarters: u8,
}

impl Turn {
    const NONE: Turn = Turn {
        reflected: false,
        quarters: 0,
    };

    fn of(transform: Option<&gds::Transform>, cell: &str) -> Result<Turn, FillError> {
        let Some(transform) = transform else {
            return Ok(Turn::NONE);
        };
        let magnification = transform.magnification.map_or(1.0, gds::Real::to_f64);
        let angle = transform.angle.map_or(0.0, gds::Real::to_f64);
        let quarters = angle / 90.0;
        if magnification != 1.0 || quarters.fract() != 0.0 {
            return Err(failed(format!(
                "{cell} places a cell magnified {magnification} and turned {angle} degrees, which \
                 the fill doesn't read"
            )));
        }
        Ok(Turn {
            reflected: transform.reflected(),
            quarters: quarters.rem_euclid(4.0) as u8,
        })
    }

    fn apply(self, (x, y): (i64, i64)) -> (i64, i64) {
        let y = if self.reflected { -y } else { y };
        match self.quarters {
            1 => (-y, x),
            2 => (-x, -y),
            3 => (y, -x),
            _ => (x, y),
        }
    }
}

/// A placement: its turn, and where it puts the placed cell's origin.
type Placed = (Turn, (i64, i64));

/// The placements of a reference, each its turn and its offset: one of an
/// SREF; of an AREF, each column of each row, its pitches the file's points'
/// steps, which must be whole units.
fn placements(reference: &Reference, cell: &str) -> Result<Vec<Placed>, FillError> {
    let turn = Turn::of(reference.transform.as_ref(), cell)?;
    let origin = (i64::from(reference.origin.x), i64::from(reference.origin.y));
    let Some(array) = reference.array else {
        return Ok(vec![(turn, origin)]);
    };
    let columns = i64::from(array.columns);
    let rows = i64::from(array.rows);
    let step = |end: Point, count: i64| -> Result<(i64, i64), FillError> {
        let dx = i64::from(end.x) - origin.0;
        let dy = i64::from(end.y) - origin.1;
        if count <= 0 || dx % count != 0 || dy % count != 0 {
            return Err(failed(format!(
                "{cell} places an array of {} by {} whose pitch isn't a whole unit",
                array.columns, array.rows
            )));
        }
        Ok((dx / count, dy / count))
    };
    let column = step(array.columns_end, columns)?;
    let row = step(array.rows_end, rows)?;
    let mut found = Vec::new();
    for r in 0..rows {
        for c in 0..columns {
            found.push((
                turn,
                (
                    origin.0 + c * column.0 + r * row.0,
                    origin.1 + c * column.1 + r * row.1,
                ),
            ));
        }
    }
    Ok(found)
}

/// A boundary's points without the one that closes it, as gdstk reads a
/// polygon.
fn open_points(points: &[Point]) -> Vec<(i64, i64)> {
    let mut found: Vec<(i64, i64)> = (points.iter())
        .map(|p| (i64::from(p.x), i64::from(p.y)))
        .collect();
    if found.len() > 1 && found.first() == found.last() {
        found.pop();
    }
    found
}

/// Every polygon under the structure `name` of `library`, where it lands, a
/// box's as a polygon on its box type, as gdstk's `get_polygons` gives them;
/// a FillError of a path, which the fill doesn't read.
pub fn flat(library: &Library, name: &str) -> Result<Vec<Polygon>, FillError> {
    let indices = library.indices();
    let mut found = Vec::new();
    let mut stack: Vec<(usize, Vec<Placed>)> = Vec::new();
    let Some(&at) = indices.get(name) else {
        return Err(failed(format!("the GDS has no cell {name}")));
    };
    stack.push((at, Vec::new()));
    while let Some((at, chain)) = stack.pop() {
        let structure = &library.structures[at];
        let place = |point: (i64, i64)| -> (i64, i64) {
            chain.iter().rev().fold(point, |p, (turn, (dx, dy))| {
                let (x, y) = turn.apply(p);
                (x + dx, y + dy)
            })
        };
        for element in &structure.elements {
            match &element.kind {
                ElementKind::Boundary(b) => found.push((
                    b.layer,
                    b.datatype,
                    open_points(&b.points).into_iter().map(place).collect(),
                )),
                ElementKind::Box(b) => found.push((
                    b.layer,
                    b.box_type,
                    open_points(&b.points).into_iter().map(place).collect(),
                )),
                ElementKind::Path(_) => {
                    return Err(failed(format!(
                        "{} holds a path, which the fill doesn't read",
                        structure.name
                    )));
                }
                ElementKind::Reference(reference) => {
                    let Some(&child) = indices.get(reference.structure.as_str()) else {
                        continue;
                    };
                    for placement in placements(reference, &structure.name)? {
                        let mut deeper = chain.clone();
                        deeper.push(placement);
                        stack.push((child, deeper));
                    }
                }
                ElementKind::Text(_) | ElementKind::Node(_) => {}
            }
        }
    }
    Ok(found)
}

/// The box of the polygons and placements under the structure `name`, as
/// gdstk's `bounding_box` gives it: none of a cell of nothing.
pub fn bounding_box(library: &Library, name: &str) -> Result<Option<BoxNm>, FillError> {
    Ok(extent(
        flat(library, name)?
            .iter()
            .flat_map(|(_, _, points)| points.iter().copied()),
    ))
}

/// The box of `points`, none of none.
fn extent(points: impl Iterator<Item = (i64, i64)>) -> Option<BoxNm> {
    points.fold(None, |found, (x, y)| match found {
        None => Some((x, y, x, y)),
        Some((x0, y0, x1, y1)) => Some((x0.min(x), y0.min(y), x1.max(x), y1.max(y))),
    })
}

/// `points`, a polygon's, from its lowest-left point and turning
/// anticlockwise, so that a polygon gives the same points whichever tool
/// wrote it (fill.py's `_canonical`).
pub fn canonical(points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    let Some(k) = (0..points.len()).min_by_key(|&k| points[k]) else {
        return Vec::new();
    };
    let mut turned: Vec<(i64, i64)> = points[k..].iter().chain(&points[..k]).copied().collect();
    let area: i128 = (0..turned.len())
        .map(|i| {
            let (x0, y0) = turned[i];
            let (x1, y1) = turned[(i + 1) % turned.len()];
            i128::from(x0) * i128::from(y1) - i128::from(x1) * i128::from(y0)
        })
        .sum();
    if area < 0 {
        turned[1..].reverse();
    }
    turned
}

/// The polygons of `polygons` on `layers`, each its key.
fn keys(polygons: &[Polygon], layers: &BTreeSet<(u16, u16)>) -> BTreeSet<Key> {
    (polygons.iter())
        .filter(|(layer, datatype, _)| layers.contains(&(*layer, *datatype)))
        .map(|(layer, datatype, points)| (*layer, *datatype, canonical(points)))
        .collect()
}

/// `frame` less `allowed`, as up to four rectangles (fill.py's `_outside`).
fn outside(frame: BoxNm, allowed: Option<BoxNm>) -> Vec<BoxNm> {
    let Some((ax0, ay0, ax1, ay1)) = allowed.filter(|a| a.0 < a.2 && a.1 < a.3) else {
        return vec![frame];
    };
    let (fx0, fy0, fx1, fy1) = frame;
    vec![
        (fx0, fy0, fx1, ay0),
        (fx0, ay1, fx1, fy1),
        (fx0, ay0, ax0, ay1),
        (ax1, ay0, fx1, ay1),
    ]
}

/// The fill of one block's cell, `cell`, whose box is `box_nm`.
struct Run<'r> {
    cell: &'r str,
    box_nm: BoxNm,
    plan: &'r Plan,
    pdk: &'r Pdk,
    spec: &'r Fill,
    tools: &'r Tools,
    pdk_root: &'r Path,
    tech: &'r Path,
}

impl Run<'_> {
    /// The block's own fill, as its plan says.
    fn filled(&self, library: &Library, workdir: &Path) -> Result<BTreeSet<Key>, FillError> {
        let (x0, y0, x1, y1) = self.box_nm;
        if !self.plan.mirrored {
            let whole = |f: &FillLayer| {
                (
                    x0 + f.edge_nm,
                    y0 + f.edge_nm,
                    x1 - f.edge_nm,
                    y1 - f.edge_nm,
                )
            };
            return self.generated(library, workdir, &whole, &[], None);
        }
        Err(failed(format!(
            "{}'s fill is mirrored, which fill.py fills and this doesn't yet \
             (proposals/layout_in_rust.md, step 10a-2)",
            self.cell
        )))
    }

    /// The squares that the PDK's generator draws over the cell with
    /// `extra` standing beside it, each fill layer only within
    /// `allowed(layer)` and outside `exclude`, and none on a layer that the
    /// plan leaves open (fill.py's `_generated`).
    fn generated(
        &self,
        library: &Library,
        workdir: &Path,
        allowed: &dyn Fn(&FillLayer) -> BoxNm,
        extra: &[Polygon],
        exclude: Option<BoxNm>,
    ) -> Result<BTreeSet<Key>, FillError> {
        std::fs::create_dir_all(workdir)
            .map_err(|error| failed(format!("{}: {error}", workdir.display())))?;
        let cell_box = bounding_box(library, self.cell)?;
        // Around all that the runner holds, `extra` too, which a mirrored
        // fill's images take past an off-centre box: the generator fills the
        // runner's extent, and only the frame is blocked.
        let extent = extent(
            (cell_box
                .into_iter()
                .flat_map(|(a, b, c, d)| [(a, b), (c, d)]))
            .chain(
                extra
                    .iter()
                    .flat_map(|(_, _, points)| points.iter().copied()),
            ),
        )
        .expect("a cell of shapes");
        let (x0, y0, x1, y1) = (
            self.box_nm.0.min(extent.0),
            self.box_nm.1.min(extent.1),
            self.box_nm.2.max(extent.2),
            self.box_nm.3.max(extent.3),
        );
        let frame = (
            x0 - MARGIN_NM,
            y0 - MARGIN_NM,
            x1 + MARGIN_NM,
            y1 + MARGIN_NM,
        );
        let mut blocked: BTreeMap<(u16, u16), Vec<BoxNm>> = BTreeMap::new();
        for layer in &self.spec.layers {
            let region = (!self.plan.open.contains(&layer.layer)).then(|| allowed(layer));
            let mut boxes = outside(frame, region);
            boxes.extend(exclude);
            blocked
                .entry((
                    gds_layer(layer.block.layer)?,
                    gds_layer(layer.block.datatype)?,
                ))
                .or_default()
                .extend(boxes);
        }
        let mut runner = Structure {
            name: "ledare_fill_run".to_string(),
            dates: DATES,
            class: None,
            elements: vec![Element {
                kind: ElementKind::Reference(Reference {
                    structure: self.cell.to_string(),
                    transform: None,
                    origin: Point { x: 0, y: 0 },
                    array: None,
                }),
                flags: None,
                plex: None,
                properties: Vec::new(),
            }],
        };
        for polygon in extra {
            runner.elements.push(boundary(polygon)?);
        }
        for ((layer, datatype), boxes) in &blocked {
            for &(bx0, by0, bx1, by1) in boxes {
                if bx1 > bx0 && by1 > by0 {
                    runner.elements.push(boundary(&(
                        *layer,
                        *datatype,
                        rectangle(bx0, by0, bx1, by1),
                    ))?);
                }
            }
        }
        let alone = alone(library, self.cell, runner)?;
        let source = workdir.join("cell.gds");
        let bytes = alone
            .write()
            .map_err(|error| failed(format!("{}: {error}", source.display())))?;
        std::fs::write(&source, bytes)
            .map_err(|error| failed(format!("{}: {error}", source.display())))?;
        let layers: BTreeSet<(u16, u16)> = (self.spec.layers.iter())
            .map(|l| Ok((gds_layer(l.gds.layer)?, gds_layer(l.gds.datatype)?)))
            .collect::<Result<_, FillError>>()?;
        let result = workdir.join("filled.gds");
        let words = format!("{}'s fill of {}", self.pdk.name, self.cell);
        let before = if let Some(klayout) = klayout(self.spec) {
            let mut variables: BTreeMap<String, String> = (klayout.variables.iter())
                .map(|v| (v.name.clone(), v.value.clone()))
                .collect();
            variables.insert("input".to_string(), source.display().to_string());
            variables.insert("output".to_string(), result.display().to_string());
            variables.insert("threads".to_string(), "1".to_string());
            let script = self.pdk_root.join(&klayout.script);
            eda::run_klayout(
                &self.tools.klayout,
                self.pdk_root,
                &script,
                &variables,
                workdir,
            )
            .map_err(|error| failed(format!("{words} failed: {error}")))?;
            keys(&flat(&alone, "ledare_fill_run")?, &layers)
        } else {
            let quoted = |value: &str| eda::tcl_string(value).map_err(failed);
            let script = format!(
                "drc off\ncrashbackups stop\nlocking disable\ntech unlock *\nscalegrid 1 2\nsnap \
                 internal\ngds rescale false\ngds drccheck no\n{}\nflatten -nolabels \
                 ledare_fill_flat\nload ledare_fill_flat\ncif ostyle {}\ngds write {}\n",
                eda::load_top_cell(&source).map_err(failed)?,
                quoted(
                    &magic(self.spec)
                        .map(|m| m.style.clone())
                        .unwrap_or_default()
                )?,
                quoted(&result.display().to_string())?,
            );
            let tech = self.tech.display().to_string();
            eda::run_magic_with_tech(&self.tools.magic, self.pdk_root, &tech, &script, workdir)
                .map_err(|error| failed(format!("{words} failed: {error}")))?;
            // The style writes the fill alone.
            BTreeSet::new()
        };
        if !result.exists() {
            return Err(failed(format!(
                "{words} wrote nothing; see {}",
                workdir.display()
            )));
        }
        let written = std::fs::read(&result)
            .map_err(|error| failed(format!("{}: {error}", result.display())))?;
        let filled = gds::read(&written).map_err(|error| failed(format!("{words}: {error}")))?;
        let nanometre = filled.units.metres_per_database_unit.to_f64();
        if nanometre != 1e-9 {
            return Err(failed(format!(
                "{words} wrote a GDS of {nanometre} m a unit, not 1 nm"
            )));
        }
        let tops: Vec<String> = filled.tops().iter().map(|s| s.name.clone()).collect();
        let [top] = &tops[..] else {
            return Err(failed(format!(
                "{words} wrote {} top cells, not one",
                tops.len()
            )));
        };
        let found = keys(&flat(&filled, top)?, &layers);
        Ok(found.difference(&before).cloned().collect())
    }
}

/// A library of `runner`, the cell `cell` and every cell that it places,
/// at the drawn library's units, as fill.py's gdstk wrote the generator's
/// input.
fn alone(library: &Library, cell: &str, runner: Structure) -> Result<Library, FillError> {
    let indices = library.indices();
    let mut wanted: Vec<usize> = Vec::new();
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    let mut stack: Vec<usize> = indices.get(cell).copied().into_iter().collect();
    while let Some(at) = stack.pop() {
        if !seen.insert(at) {
            continue;
        }
        wanted.push(at);
        for element in &library.structures[at].elements {
            if let ElementKind::Reference(r) = &element.kind
                && let Some(&child) = indices.get(r.structure.as_str())
            {
                stack.push(child);
            }
        }
    }
    let mut structures = vec![runner];
    structures.extend(wanted.into_iter().map(|at| library.structures[at].clone()));
    Ok(Library {
        version: library.version,
        dates: DATES,
        name: "library".to_string(),
        options: Vec::new(),
        units: library.units,
        structures,
    })
}
