// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each block's own dummy fill, from its PDK's generator, and the marks
//! that keep a chip's fill off the block once it is filled
//! (decisions/layout_library.md, "A block carries its own fill, ...").
//!
//! The PDK's generator (`FillConfig`, `ledare/toolbox/fill/config.proto`:
//! GF180MCU's fill_all.rb, which KLayout runs, or SKY130's Magic fill style,
//! wafflefill) fills each block's cell, bottom up, on the PDK's own lattice:
//! the cell placed in a runner of its own, `ledare_fill_run`, with each fill
//! layer's `block` from the descriptor's policy (`Verification.fill`) drawn
//! where the block's fill may not go, a ring inside the box. What the
//! generator adds is the cell's fill: the polygons on the fill layers of its
//! output, flat, each as its integer points from its lowest-left, turning
//! anticlockwise (`Key`), but those that the runner held already. A block
//! whose schematic declares mirror images, where the PDK asks for it, is
//! filled as mirrored.rs says: about x = 0 and its drawn box's middle row in
//! a layout of one frame, and strip by strip about each frame's own axes in a
//! layout of several frames that lists its strips (`Cell.strips`, `Strip`).
//!
//! The fill works in two stages. While the generator runs, what a cell gets
//! is a cell of its own, the cell's name with `_fill`, placed at the origin
//! last among its elements, which holds its fill's squares, in their keys'
//! order, and then the marks over its box, each a closed rectangle from its
//! lower left, anticlockwise; so a parent's run sees its blocks' fill and
//! marks. A placed block's fill gives way to the metal that its placers draw
//! over it (pruned.rs): with its cell's run, the generator runs again on
//! each other view of that metal that a placement of it has.
//!
//! What it writes is made after every run: no drawn cell but the top's
//! places a fill cell; the top's fill cell places, after its own squares
//! and marks, the fill cell of each placement of a block below it, at any
//! depth, a whole fill's `<cell>_fill` or a pruned one beside it (pruned.rs);
//! and the fill cells follow the drawn ones, bottom up, those that no
//! placement takes left out. So a layout that places no block is written as
//! before, its top cell placing its fill cell. The marks that the PDK's
//! layer table doesn't define (`stripped`) leave every fill cell's but the
//! top's. The rest of the GDS is as drawn, as gdstk read it and wrote it
//! again (`as_gdstk_wrote`), and every structure's dates and the library's
//! are gdstk's (`DATES`), as of every GDS that Ledare writes (`gds`, which
//! writes a library as gdstk held it). A cell's box is gdstk's: of its
//! polygons, its labels' positions and what it places, an array's of its
//! cell's box at its corners (`bounding_box`). What each placement's fill
//! left out, by fill layer, is the fill's data beside the GDS
//! (fill_removed.proto); where the top cell's fill is mirrored across its
//! middle row, or in strips about their frames' axis heights, a separate
//! counting pass (`count_mirrored`, fill_mirrored.proto) compares the top
//! cell's own fill polygon counts against mirroring left to right alone.
//!
//! What the fill doesn't read as gdstk did, it refuses, each in its own
//! words, none of which a layout that Ledare draws reaches: a drawn GDS of
//! another unit than 1 nm, or with a path, or an array that gdstk wrote
//! otherwise, which cell_gds writes only of a cell drawn elsewhere, which
//! nothing but tests makes; a placement magnified, turned off the
//! quarters, or arrayed at a pitch of a fraction of a unit, a path, and
//! output of another unit than 1 nm, of the generators, whose fill is boxes
//! placed whole at 1 nm; a polygon of fewer than 3 vertices, or of more
//! than the 199 that gdstk writes as one; a cell that places itself; and a
//! fill layer's edge that takes a box past 64 bits.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fmt;
use std::os::unix::ffi::OsStrExt;
use std::path::{Component, Path, PathBuf};

use cell_rust_proto::ledare::{Cell, Geometry, Library as Cells, cell};
use circuit_rust_proto::ledare::{Package, module};
use config_rust_proto::ledare::toolbox::fill::{
    FillConfig, KlayoutFill, MagicFill, fill_config as generator,
};
use fill_mirrored_rust_proto::ledare::fill::{FillMirrored, MirroredLayer};
use fill_removed_rust_proto::ledare::fill::{FillRemoved, LayerCount, PlacedFill};
use gds::{
    Boundary, Element, ElementKind, Library, Point, Real, Reference, Structure, Text, Transform,
    Units,
};
use gdstk_repetition::Repetition;
use pdk_rust_proto::ledare::{Fill, FillLayer, Pdk};

mod mirrored;
mod pruned;
mod region_rects;

#[cfg(test)]
#[path = "fill_tests.rs"]
mod tests;

/// What a cell's fill cell is named after it (fill_cells.py's `SUFFIX`).
pub const SUFFIX: &str = "_fill";

/// How far beyond a block's box the generator's frame reaches, in nm: past
/// the spaces that it keeps from what stands outside. It rests on a bound of
/// the generators: none keeps its fill farther than this from anything that it
/// reads, the widest keepout being GF180MCU's dummy poly2's 29.7 µm from NDMY
/// (DPF.11; its scripts read each tile with 30 µm of what stands around it),
/// and from metal 3 µm at most, sky130A's; so what stands farther from every
/// square can't change the fill (decisions/layout_library.md, "A placed
/// block's fill gives way to the metal that its placers draw over it, ...").
/// What relies on it: a pruning run cuts its placers' metal to the frame
/// (`Run::generated`); and a strip's part's run (mirrored.rs's `strip_part`)
/// is given, of the images of the cell's shapes, the rings that they hide,
/// the squares placed before it and their images, only those that meet the
/// part's share grown by this much, and refuses only the boundary groups
/// that, or whose images by its flips, do (`reaches`). Each run still places
/// the whole drawn cell, and the placers' metal is cut to its frame alone. A
/// generator with a wider keepout would break all of these, and needs this
/// widened.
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

/// How a block's cell is filled: whether its fill is mirrored across its
/// axis (inside the symmetric band `[-half, +half]`), and across its drawn
/// box's middle row too (both inside the band and beyond it, as
/// `Cell.top_to_bottom` asks for, without checking the drawing against it);
/// or, of a layout of several frames, mirrored strip by strip, each about its
/// own frame's axes (`strips`, from `Cell.strips`; mirrored.rs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub mirrored: bool,
    pub across_middle: bool,
    /// Of a layout of several frames, its strips, left to right, whether or
    /// not its fill is mirrored, so that the run checks them against the box
    /// (mirrored.rs's `spanning`); its fill is mirrored strip by strip only
    /// where `mirrored`. Empty of a layout of one frame.
    pub strips: Vec<Strip>,
}

impl Plan {
    /// Whether the plan mirrors some of the cell's fill top to bottom: across
    /// its drawn box's middle row, or in a strip about its frame's axis
    /// height.
    #[must_use]
    pub fn top_to_bottom(&self) -> bool {
        self.across_middle || !self.frames_top_to_bottom().is_empty()
    }

    /// The frames whose strips the plan mirrors top to bottom, left to right:
    /// none where it mirrors nothing.
    #[must_use]
    pub fn frames_top_to_bottom(&self) -> Vec<String> {
        (self.strips.iter())
            .filter(|s| self.mirrored && s.twice_axis_y.is_some())
            .map(|s| s.frame.clone())
            .collect()
    }

    /// The plan with every mirror top to bottom dropped, its mirrors left to
    /// right kept: what the count compares the cell's fill with
    /// (`count_mirrored`).
    #[must_use]
    pub fn left_to_right(&self) -> Plan {
        Plan {
            mirrored: self.mirrored,
            across_middle: false,
            strips: (self.strips.iter())
                .map(|s| Strip {
                    twice_axis_y: None,
                    ..s.clone()
                })
                .collect(),
        }
    }
}

/// A frame's strip of a layout of several frames, as the fill reads it
/// (`Cell.strips`, cell.proto's `FillStrip`): its frame's name, its span
/// across, x0 < x1, over the drawn box's full height, and where its fill is
/// mirrored, its axes: left to right about x = `axis_x`, strictly inside the
/// strip, and top to bottom about y = `twice_axis_y` / 2, strictly inside
/// the box's height.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    pub frame: String,
    pub x0: i64,
    pub x1: i64,
    pub axis_x: Option<i64>,
    pub twice_axis_y: Option<i64>,
}

/// The strips of `cell`, a layout of several frames' (`Cell.strips`), as the
/// fill reads them; refused where a strip spans nothing, where its axis left
/// to right isn't inside it, where one doesn't start where the one before it
/// ends, where two are of one frame, and where the cell also asks for fill
/// mirrored across its drawn box's middle row (`Cell.top_to_bottom`), which
/// is of a layout of one frame. Where the box's own edges and height bound
/// the strips is the run's to check (mirrored.rs), as it knows the box.
fn strips_of(cell: &Cell) -> Result<Vec<Strip>, FillError> {
    let found = geometry(cell);
    if found.strips.is_empty() {
        return Ok(Vec::new());
    }
    let name = &cell.name;
    if found.top_to_bottom {
        return Err(failed(format!(
            "{name} asks for its fill to be mirrored across its drawn box's middle row \
             (`Cell.top_to_bottom`, of a layout of one frame) and lists the strips of a layout \
             of several frames (`Cell.strips`), which the fill doesn't read together: a cell \
             holds one or the other"
        )));
    }
    let mut read: Vec<Strip> = Vec::new();
    for strip in &found.strips {
        let (frame, x0, x1) = (&strip.frame, strip.x0, strip.x1);
        if x0 >= x1 {
            return Err(failed(format!(
                "{name}'s strip of the frame {frame} spans from {x0} to {x1} nm, where a strip \
                 spans some width from left to right"
            )));
        }
        if let Some(axis) = strip.axis_x
            && (axis <= x0 || x1 <= axis)
        {
            return Err(failed(format!(
                "{name}'s strip of the frame {frame}, from {x0} to {x1} nm, is mirrored left to \
                 right about x = {axis} nm, which isn't inside it"
            )));
        }
        if let Some(before) = read.last()
            && before.x1 != x0
        {
            return Err(failed(format!(
                "{name}'s strip of the frame {} ends at {} nm and the next, the frame {frame}'s, \
                 starts at {x0} nm, where each strip starts where the one before it ends",
                before.frame, before.x1
            )));
        }
        if read.iter().any(|s| s.frame == *frame) {
            return Err(failed(format!(
                "{name} lists two strips of the frame {frame}"
            )));
        }
        read.push(Strip {
            frame: frame.clone(),
            x0,
            x1,
            axis_x: strip.axis_x,
            twice_axis_y: strip.twice_axis_y,
        });
    }
    Ok(read)
}

/// The PDK has no fill generator, the generator failed, a placed block's fill that the fill keeps
/// whole would differ under its placers' metal (`pruned::kept_whole`), or
/// the fill meets what it doesn't read; its words.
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

/// Why a fill failed: a FillError, or what Python raised running a
/// generator, which eda.py's runners let through (`eda::Raised`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    Fill(FillError),
    Raised(eda::Raised),
}

impl From<FillError> for Failure {
    fn from(error: FillError) -> Failure {
        Failure::Fill(error)
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Fill(error) => write!(f, "FillError: {error}"),
            Failure::Raised(raised) => raised.fmt(f),
        }
    }
}

/// Fixed, deterministic reason recorded in `FillMirrored.comparison_error`
/// when the axis-only comparison run fails in a way that should not block
/// downstream checks. Every variant maps to a static sentence — never a path,
/// timestamp, PID, or log excerpt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DegradedReason {
    KlayoutFailed,
    MagicFailed,
    KlayoutWroteNothing,
    MagicWroteNothing,
    KlayoutInvalidOutput,
    MagicInvalidOutput,
    MirroredRefused,
}

impl DegradedReason {
    fn message(self) -> &'static str {
        match self {
            Self::KlayoutFailed => "KLayout exited unsuccessfully",
            Self::MagicFailed => "Magic exited unsuccessfully",
            Self::KlayoutWroteNothing => "KLayout wrote no output GDS",
            Self::MagicWroteNothing => "Magic wrote no output GDS",
            Self::KlayoutInvalidOutput => "KLayout wrote an invalid fill GDS",
            Self::MagicInvalidOutput => "Magic wrote an invalid fill GDS",
            Self::MirroredRefused => "the mirrored fill refused the layout for the axis-only run",
        }
    }
}

/// Outcome error of a single fill run (`Run::filled`, `Run::generated`,
/// `mirrored::filled`): explicitly separates downgradeable comparison
/// generator/refusal failures from fatal setup, missing-tool, input,
/// tech-file, and I/O faults. Default `From<FillError>` maps to `Fatal` so
/// only explicitly tagged generator/refusal failures can ever be downgraded.
pub(crate) enum RunError {
    Generator(DegradedReason, FillError),
    Refused(FillError),
    /// Lookup error (`try_exists` returned `Err`) on the generator output:
    /// fatal in `count_mirrored` (with `comparison`), while preserving
    /// `main`'s exact `"wrote nothing"` `FillError` on the real fill's path
    /// (`fill::fill`, with `real`).
    FatalOutputLookup {
        real: FillError,
        comparison: FillError,
    },
    Fatal(Failure),
}

impl From<FillError> for RunError {
    fn from(error: FillError) -> RunError {
        RunError::Fatal(Failure::Fill(error))
    }
}

impl From<RunError> for Failure {
    fn from(error: RunError) -> Failure {
        match error {
            RunError::Generator(_, fill)
            | RunError::Refused(fill)
            | RunError::FatalOutputLookup { real: fill, .. } => Failure::Fill(fill),
            RunError::Fatal(failure) => failure,
        }
    }
}

/// A generator's failure, `failure`, of the run that `words` names: a
/// tool that started and exited with a non-zero exit code (`code.is_some()`)
/// is tagged with its deterministic `DegradedReason`; a tool ended by a signal
/// (`code.is_none()`), a tool that could not be found/started, or a scratch,
/// log I/O, or UTF-8 failure (`eda::RunFailure::Raised`) stays fatal.
fn tool_run_error(failure: eda::RunFailure, reason: DegradedReason, words: &str) -> RunError {
    match failure {
        eda::RunFailure::Tool { error, code } => {
            let detail = failed(format!("{words} failed: {error}"));
            if code.is_some() {
                RunError::Generator(reason, detail)
            } else {
                RunError::Fatal(Failure::Fill(detail))
            }
        }
        eda::RunFailure::Raised(raised) => RunError::Fatal(Failure::Raised(raised)),
    }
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

/// Validates a path in `FillConfig` as a non-empty relative path under
/// `PDK_ROOT`, refusing empty, absolute, or parent-traversing (`..`) paths.
pub fn relative_pdk_path<'a>(field: &str, value: &'a str) -> Result<&'a str, FillError> {
    if value.is_empty() {
        return Err(failed(format!("FillConfig.{field} is empty")));
    }
    let path = Path::new(value);
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(failed(format!(
            "FillConfig.{field} must be relative to PDK_ROOT, not {}",
            ledare_literals::quoted(value)
        )));
    }
    Ok(value)
}

/// Validates `config`, requiring a generator (`klayout` or `magic`) whose
/// PDK file path (`klayout.script` or `magic.tech`) is non-empty and
/// relative to `PDK_ROOT`.
pub fn validate_config(config: &FillConfig) -> Result<(), FillError> {
    match &config.generator {
        Some(generator::Generator::Klayout(found)) => {
            relative_pdk_path("klayout.script", &found.script)?;
            Ok(())
        }
        Some(generator::Generator::Magic(found)) => {
            relative_pdk_path("magic.tech", &found.tech)?;
            Ok(())
        }
        None => Err(failed("FillConfig names no fill generator")),
    }
}

/// The PDK's KLayout fill script, where the fill tool's configuration is one.
fn klayout(config: &FillConfig) -> Option<&KlayoutFill> {
    match &config.generator {
        Some(generator::Generator::Klayout(found)) => Some(found),
        _ => None,
    }
}

/// The PDK's Magic fill style, where the fill tool's configuration is one.
fn magic(config: &FillConfig) -> Option<&MagicFill> {
    match &config.generator {
        Some(generator::Generator::Magic(found)) => Some(found),
        _ => None,
    }
}

/// The plan of each block in a layout's cells, `cells`, of the schematic
/// `package`, where the PDK mirrors a declaring block's fill
/// (`mirrored`): the top cell's and those of the blocks that it places, at
/// whatever depth, but cells drawn elsewhere, which are no block of
/// Ledare's and are filled as part of the cell that places them. A cell's
/// strips (`strips_of`) are read, refused as `strips_of` refuses them, and kept
/// in its plan, whether or not its fill is mirrored.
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
        let strips = strips_of(cell)?;
        let mirrors = mirrored && declares;
        found.insert(
            cell.name.clone(),
            Plan {
                mirrored: mirrors,
                across_middle: mirrors && geometry(cell).top_to_bottom,
                strips,
            },
        );
    }
    Ok(found)
}

/// Where the fill writes a run's files, the PDK's root, which its scripts
/// and tech file are under, and the runfiles' variables that a generator
/// runs with (`eda::Runfiles::variables`).
#[derive(Debug, Clone)]
pub struct Places {
    pub workdir: PathBuf,
    pub pdk_root: PathBuf,
    pub runfiles: Vec<(OsString, OsString)>,
}

/// A filled layout: the file's bytes, and what each placement of a block's
/// fill left out (fill_removed.proto).
#[derive(Debug, Clone, PartialEq)]
pub struct Filled {
    pub gds: Vec<u8>,
    pub removed: FillRemoved,
}

/// `drawn`, a block's GDS as its layout drew it, of the file `name`, with
/// each block's fill and marks as `planned` (`plans`) says, the blocks that
/// it places bottom up and then its top cell, each placement of a block
/// pruned under the metal that its placers draw over it (pruned.rs), in the
/// hierarchy that the module's documentation describes, and the marks that
/// are stripped taken off every fill cell but the top's.
pub fn fill(
    drawn: &[u8],
    name: &str,
    pdk: &Pdk,
    config: &FillConfig,
    tools: &Tools,
    planned: &BTreeMap<String, Plan>,
    places: &Places,
) -> Result<Filled, Failure> {
    validate_config(config)?;
    let spec: &Fill = &pdk.verification.fill;
    let read = gds::read(drawn).map_err(|error| failed(format!("{name}: {error}")))?;
    let mut library = as_gdstk_wrote(read, name)?;
    let tops: Vec<String> = library.tops().iter().map(|s| s.name.clone()).collect();
    let [top] = &tops[..] else {
        return Err(failed(format!("{name} must have one top cell")).into());
    };
    let top = top.clone();
    std::fs::create_dir_all(&places.workdir)
        .map_err(|error| failed(format!("{}: {error}", places.workdir.display())))?;
    let tech = if let Some(style) = magic(config) {
        magic_tech(&places.pdk_root, style, &places.workdir)?
    } else {
        PathBuf::new()
    };
    let blocks: BTreeSet<&str> = (planned.keys())
        .map(String::as_str)
        .filter(|cell| *cell != top)
        .collect();
    let order = bottom_up(&library, &top, &blocks, name)?;
    // Every placement of a block, and the metal that each drawn cell draws,
    // read before any fill cell is placed.
    let ways = pruned::ways(&library, &top, &blocks)?;
    let drawn = pruned::drawn(&library, &pruned::metals(pdk)?);
    let conductors = pruned::conductors(spec)?;
    let drawn_count = library.structures.len();
    // Of each block, its own fill; of each placement, the metal over it at
    // each level; and the generator's fill of each block with each view of
    // that metal.
    let mut own: BTreeMap<String, BTreeSet<Key>> = BTreeMap::new();
    let mut over: Vec<Vec<Vec<Key>>> = vec![Vec::new(); ways.len()];
    let mut seen: BTreeMap<(String, Vec<Key>), BTreeSet<Key>> = BTreeMap::new();
    for (k, cell) in order.iter().enumerate() {
        let plan = planned.get(cell).cloned().unwrap_or_default();
        let mut holder = Structure {
            name: format!("{cell}{SUFFIX}"),
            dates: DATES,
            class: None,
            elements: Vec::new(),
        };
        let mut filled = BTreeSet::new();
        if let Some(found) = bounding_box(&library, cell)? {
            let run = Run {
                cell,
                box_nm: found,
                plan: &plan,
                pdk,
                spec,
                config,
                tools,
                places,
                tech: &tech,
                over: &[],
            };
            filled = run.filled(&library, &places.workdir.join(k.to_string()))?;
            // The cell's fill with each view of its placers' metal, which the
            // generator sees with the same input as its own run, before its
            // own fill is placed in it.
            for (w, way) in ways.iter().enumerate().filter(|(_, w)| w.cell == *cell) {
                over[w] = way.over(&drawn, found);
                for shapes in &over[w] {
                    let key = (cell.clone(), shapes.clone());
                    if shapes.is_empty() || seen.contains_key(&key) {
                        continue;
                    }
                    let pruning = Run {
                        over: shapes,
                        ..run
                    };
                    let workdir = places.workdir.join(format!("{k}-{}", seen.len()));
                    let generated = pruning.filled(&library, &workdir)?;
                    pruned::kept_whole(spec, cell, &filled, &generated, way)?;
                    seen.insert(key, generated);
                }
            }
            for key in &filled {
                holder.elements.push(boundary(key)?);
            }
            let (x0, y0, x1, y1) = found;
            for mark in &spec.marks {
                let rectangle = rectangle(x0, y0, x1, y1);
                holder.elements.push(boundary(&(
                    gds_layer(mark.gds.layer)?,
                    gds_layer(mark.gds.datatype)?,
                    rectangle,
                ))?);
            }
        }
        own.insert(cell.clone(), filled);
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
    }
    // Each placement's fill: its block's own, less, at each level of its
    // way that sees metal over it, what the generator then leaves out of
    // the fill that the extraction reads as a conductor.
    let mut removed = FillRemoved::default();
    let mut taken: BTreeMap<String, BTreeMap<String, BTreeSet<Key>>> = BTreeMap::new();
    let mut references: Vec<Element> = Vec::new();
    for (w, way) in ways.iter().enumerate() {
        let whole = &own[&way.cell];
        let mut kept = whole.clone();
        for shapes in over[w].iter().filter(|shapes| !shapes.is_empty()) {
            let generated = &seen[&(way.cell.clone(), shapes.clone())];
            kept.retain(|key| !conductors.contains(&(key.0, key.1)) || generated.contains(key));
        }
        let fill_cell = if kept == *whole {
            format!("{}{SUFFIX}", way.cell)
        } else {
            pruned::pruned_name(&way.cell, &kept)
        };
        let cells = taken.entry(way.cell.clone()).or_default();
        if cells.get(&fill_cell).is_some_and(|held| *held != kept) {
            return Err(failed(format!(
                "{name}: two fills of {} take the name {fill_cell}",
                way.cell
            ))
            .into());
        }
        let mut lost: Vec<LayerCount> = Vec::new();
        for layer in &spec.layers {
            let on = (gds_layer(layer.gds.layer)?, gds_layer(layer.gds.datatype)?);
            let count = |squares: &BTreeSet<Key>| {
                (squares.iter()).filter(|(l, d, _)| (*l, *d) == on).count()
            };
            let fewer = count(whole) - count(&kept);
            if fewer > 0 {
                lost.push(LayerCount {
                    layer: layer.layer.clone(),
                    polygons: fewer as u64,
                    ..Default::default()
                });
            }
        }
        removed.placements.push(PlacedFill {
            path: way.path(),
            cell: way.cell.clone(),
            fill_cell: fill_cell.clone(),
            removed: lost,
            ..Default::default()
        });
        references.push(pruned::reference(&fill_cell, way.placed())?);
        cells.insert(fill_cell, kept);
    }
    // What is written: the drawn cells, none but the top placing its fill
    // cell; then the fill cells that the placements take, bottom up, the
    // top's last, placing every placement's.
    let stripped: BTreeSet<(u16, u16)> = (spec.marks.iter())
        .filter(|m| m.stripped)
        .map(|m| Ok((gds_layer(m.gds.layer)?, gds_layer(m.gds.datatype)?)))
        .collect::<Result<_, FillError>>()?;
    let holders = library.structures.split_off(drawn_count);
    for cell in &order[..order.len() - 1] {
        let placed = library
            .structures
            .iter_mut()
            .find(|s| s.name == *cell)
            .expect("a cell that the order found");
        placed.elements.pop();
    }
    let last = holders.len() - 1;
    for (k, mut holder) in holders.into_iter().enumerate() {
        let cell = &order[k];
        if k == last {
            holder.elements.append(&mut references);
            library.structures.push(holder);
            continue;
        }
        holder.elements.retain(|element| {
            !matches!(&element.kind, ElementKind::Boundary(b) if stripped.contains(&(b.layer, b.datatype)))
        });
        let Some(cells) = taken.get(cell) else {
            continue;
        };
        let marks = holder.elements.split_off(own[cell].len());
        if cells.contains_key(&holder.name) {
            let mut whole = holder.clone();
            whole.elements.extend(marks.iter().cloned());
            library.structures.push(whole);
        }
        for (fill_cell, kept) in cells
            .iter()
            .filter(|(fill_cell, _)| **fill_cell != holder.name)
        {
            let mut elements = kept.iter().map(boundary).collect::<Result<Vec<_>, _>>()?;
            elements.extend(marks.iter().cloned());
            library.structures.push(Structure {
                name: fill_cell.clone(),
                dates: DATES,
                class: None,
                elements,
            });
        }
    }
    library.dates = DATES;
    for structure in &mut library.structures {
        structure.dates = DATES;
    }
    Ok(Filled {
        gds: library
            .write()
            .map_err(|error| failed(format!("{name}: {error}")))?,
        removed,
    })
}

/// Result of [`count_mirrored`]: the deterministic `FillMirrored` record plus
/// any non-deterministic diagnostic text (for stderr before cleanup) when the
/// comparison run degraded cleanly.
#[derive(Debug, Clone)]
pub struct Counted {
    pub mirrored: FillMirrored,
    pub diagnostic: Option<String>,
}

/// Runs the axis-only comparison fill pass for `top` (filling placed child
/// blocks bottom up first without pruning when `order.len() > 1` so `top` sees
/// the same child fill and marks as [`fill`] gave it).
///
/// Setup faults (such as `magic_tech`) are validated by [`count_mirrored`]
/// before calling this function; inside it, only generator run failures and
/// mirrored-fill refusals return `RunError::Generator` / `RunError::Refused`,
/// while missing-tool, input, and scratch I/O faults return `RunError::Fatal`.
#[allow(clippy::too_many_arguments)]
fn axis_comparison(
    library: &mut Library,
    order: &[String],
    top: &str,
    top_box: BoxNm,
    top_plan: &Plan,
    pdk: &Pdk,
    spec: &Fill,
    config: &FillConfig,
    tools: &Tools,
    planned: &BTreeMap<String, Plan>,
    places: &Places,
    tech: &Path,
) -> Result<BTreeSet<Key>, RunError> {
    // Fill any placed child blocks bottom up (without pruning) so the top cell
    // sees the same child fill and marks as `fill` gave it. Leaf layouts have
    // `order.len() == 1`, so this loop runs zero times for them.
    for (k, cell) in order[..order.len() - 1].iter().enumerate() {
        let plan = planned.get(cell).cloned().unwrap_or_default();
        let mut child_holder = Structure {
            name: format!("{cell}{SUFFIX}"),
            dates: DATES,
            class: None,
            elements: Vec::new(),
        };
        if let Some(child_box) = bounding_box(library, cell)? {
            let run = Run {
                cell,
                box_nm: child_box,
                plan: &plan,
                pdk,
                spec,
                config,
                tools,
                places,
                tech,
                over: &[],
            };
            let generated = run.filled(library, &places.workdir.join(k.to_string()))?;
            for key in &generated {
                child_holder.elements.push(boundary(key)?);
            }
            let (x0, y0, x1, y1) = child_box;
            for mark in &spec.marks {
                let rect = rectangle(x0, y0, x1, y1);
                child_holder.elements.push(boundary(&(
                    gds_layer(mark.gds.layer)?,
                    gds_layer(mark.gds.datatype)?,
                    rect,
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
                structure: child_holder.name.clone(),
                transform: None,
                origin: Point { x: 0, y: 0 },
                array: None,
            }),
            flags: None,
            plex: None,
            properties: Vec::new(),
        });
        library.structures.push(child_holder);
    }
    // The top cell's mirrors left to right kept, every mirror top to bottom
    // dropped: of a layout of one frame, its axis alone; of one of several
    // frames, each strip's axis left to right where it has one.
    let axis_plan = top_plan.left_to_right();
    let axis_run = Run {
        cell: top,
        box_nm: top_box,
        plan: &axis_plan,
        pdk,
        spec,
        config,
        tools,
        places,
        tech,
        over: &[],
    };
    axis_run.filled(library, &places.workdir.join("axis"))
}

/// Counts the top cell's own fill polygons (excluding placed children's fill)
/// when its fill is mirrored across its drawn box's middle row as well as
/// across its axis, against mirroring across its axis alone; or, of a layout
/// of several frames whose strips are mirrored top to bottom, as drawn
/// against every one of the top cell's strips' mirrors top to bottom dropped,
/// their mirrors left to right kept, the frames named (fill_mirrored.proto).
///
/// Reads the top cell's own polygon counts as drawn directly from
/// `<top>_fill` in `filled_gds` (ignoring references to placed children's fill
/// cells and marks), and runs the generator for the top cell with its mirrors
/// top to bottom dropped (`Plan::left_to_right`; filling any placed child
/// blocks bottom up first, their plans as they are, so the top cell sees the
/// same child fill and marks as [`fill`] did). Returns an empty `FillMirrored`
/// without running any generator when the top cell's plan mirrors nothing top
/// to bottom (`Plan::top_to_bottom`).
///
/// Setup, missing-tool, input, tech-file, configuration, and I/O faults
/// (unreadable or invalid GDS, missing `<top>_fill`, missing or invalid fill
/// generator configuration, cyclic hierarchy, unreadable Magic tech file,
/// missing or unexecutable tool, scratch I/O) return `Err`. Only when the
/// comparison's generator ran and failed (or the axis-only mirrored fill
/// refused the layout) does it return `Ok` with `across_middle` true, the top
/// cell's actual counts from `filled_gds` in `layers`, and a fixed
/// deterministic `comparison_error` sentence (no paths, timestamps, PIDs, or
/// log text), plus the detailed diagnostic in [`Counted::diagnostic`] for
/// stderr.
#[allow(clippy::too_many_arguments)]
pub fn count_mirrored(
    drawn: &[u8],
    filled_gds: &[u8],
    drawn_name: &str,
    filled_name: &str,
    pdk: &Pdk,
    config: &FillConfig,
    tools: &Tools,
    planned: &BTreeMap<String, Plan>,
    places: &Places,
) -> Result<Counted, Failure> {
    validate_config(config)?;
    let read = gds::read(drawn).map_err(|error| failed(format!("{drawn_name}: {error}")))?;
    let mut library = as_gdstk_wrote(read, drawn_name)?;
    let tops: Vec<String> = library.tops().iter().map(|s| s.name.clone()).collect();
    let [top] = &tops[..] else {
        return Err(failed(format!("{drawn_name} must have one top cell")).into());
    };
    let top = top.clone();
    let top_plan = planned.get(&top).cloned().unwrap_or_default();
    if !top_plan.top_to_bottom() {
        return Ok(Counted {
            mirrored: FillMirrored::default(),
            diagnostic: None,
        });
    }
    // The frames whose strips are mirrored top to bottom, which the record
    // names; none of a layout of one frame.
    let frames = top_plan.frames_top_to_bottom();
    let spec: &Fill = &pdk.verification.fill;
    let filled_lib =
        gds::read(filled_gds).map_err(|error| failed(format!("{filled_name}: {error}")))?;
    let holder_name = format!("{top}{SUFFIX}");
    let holder = filled_lib
        .structures
        .iter()
        .find(|s| s.name == holder_name)
        .ok_or_else(|| failed(format!("{filled_name} has no fill cell {holder_name}")))?;
    let mut middle_counts: HashMap<(u16, u16), u64> = HashMap::new();
    for element in &holder.elements {
        if let ElementKind::Boundary(b) = &element.kind {
            *middle_counts.entry((b.layer, b.datatype)).or_insert(0) += 1;
        }
    }
    let fill_layers: Vec<(&str, (u16, u16))> = spec
        .layers
        .iter()
        .map(|layer| {
            Ok((
                layer.layer.as_str(),
                (gds_layer(layer.gds.layer)?, gds_layer(layer.gds.datatype)?),
            ))
        })
        .collect::<Result<_, FillError>>()?;
    std::fs::create_dir_all(&places.workdir)
        .map_err(|error| failed(format!("{}: {error}", places.workdir.display())))?;
    let blocks: BTreeSet<&str> = (planned.keys())
        .map(String::as_str)
        .filter(|cell| *cell != top)
        .collect();
    let order = bottom_up(&library, &top, &blocks, drawn_name)?;
    let Some(top_box) = bounding_box(&library, &top)? else {
        let mut mirrored = FillMirrored {
            across_middle: true,
            frames: frames.clone(),
            ..Default::default()
        };
        for (name, on) in fill_layers {
            let across_middle = middle_counts.get(&on).copied().unwrap_or(0);
            if across_middle > 0 {
                mirrored.layers.push(MirroredLayer {
                    layer: name.to_string(),
                    across_middle,
                    across_axis: 0,
                    ..Default::default()
                });
            }
        }
        return Ok(Counted {
            mirrored,
            diagnostic: None,
        });
    };
    // Prepare Magic's tech file before entering the comparison catch so an
    // unreadable or invalid PDK tech file stays fatal.
    let tech = if let Some(style) = magic(config) {
        magic_tech(&places.pdk_root, style, &places.workdir)?
    } else {
        PathBuf::new()
    };
    match axis_comparison(
        &mut library,
        &order,
        &top,
        top_box,
        &top_plan,
        pdk,
        spec,
        config,
        tools,
        planned,
        places,
        &tech,
    ) {
        Ok(axis_filled) => {
            let mut mirrored = FillMirrored {
                across_middle: true,
                frames: frames.clone(),
                ..Default::default()
            };
            for (name, on) in fill_layers {
                let across_middle = middle_counts.get(&on).copied().unwrap_or(0);
                let across_axis = axis_filled
                    .iter()
                    .filter(|(l, d, _)| (*l, *d) == on)
                    .count() as u64;
                if across_middle > 0 || across_axis > 0 {
                    mirrored.layers.push(MirroredLayer {
                        layer: name.to_string(),
                        across_middle,
                        across_axis,
                        ..Default::default()
                    });
                }
            }
            Ok(Counted {
                mirrored,
                diagnostic: None,
            })
        }
        Err(RunError::Generator(reason, detail)) => {
            let mut mirrored = FillMirrored {
                across_middle: true,
                frames: frames.clone(),
                comparison_error: reason.message().to_string(),
                ..Default::default()
            };
            for (name, on) in fill_layers {
                let across_middle = middle_counts.get(&on).copied().unwrap_or(0);
                if across_middle > 0 {
                    mirrored.layers.push(MirroredLayer {
                        layer: name.to_string(),
                        across_middle,
                        across_axis: 0,
                        ..Default::default()
                    });
                }
            }
            Ok(Counted {
                mirrored,
                diagnostic: Some(detail.0),
            })
        }
        Err(RunError::Refused(detail)) => {
            let mut mirrored = FillMirrored {
                across_middle: true,
                frames: frames.clone(),
                comparison_error: DegradedReason::MirroredRefused.message().to_string(),
                ..Default::default()
            };
            for (name, on) in fill_layers {
                let across_middle = middle_counts.get(&on).copied().unwrap_or(0);
                if across_middle > 0 {
                    mirrored.layers.push(MirroredLayer {
                        layer: name.to_string(),
                        across_middle,
                        across_axis: 0,
                        ..Default::default()
                    });
                }
            }
            Ok(Counted {
                mirrored,
                diagnostic: Some(detail.0),
            })
        }
        Err(RunError::FatalOutputLookup { comparison, .. }) => Err(Failure::Fill(comparison)),
        Err(RunError::Fatal(failure)) => Err(failure),
    }
}

/// The most vertices that gdstk writes of a polygon as one, which it cuts
/// into pieces past (`write_gds`'s `max_points`).
const MOST: usize = 199;

/// The units that gdstk writes of a library at 1 µm and 1 nm: the database
/// unit in user units, then in metres (gds.py's `UNIT` and `PRECISION`).
fn units() -> Units {
    let real = |value: f64| Real::from_f64(value).expect("a GDS real holds a unit");
    Units {
        user_units_per_database_unit: real(1e-9 / 1e-6),
        metres_per_database_unit: real(1e-9),
    }
}

/// `drawn`, a GDS of the file `name`, as gdstk read it at 1 µm and wrote
/// it again at its database unit, of 1 nm, as
/// ledare/layout/model/cell_gds_externals.rs gives gdstk's reading: version 600,
/// none of the library's optional records, gdstk's units, no structure's
/// class; and in each structure its polygons, a box's too, each its
/// vertices but a last that repeats its first, closed again, then its
/// labels, each its anchor but not its font, nor its path's type or width,
/// then its references, each of its transform its reflection, its
/// magnification and its angle turned into radians and back, but its
/// absolute bits; no node; and no element's ELFLAGS or PLEX, its properties
/// as gdstk held them. Refused where its unit isn't 1 nm, where it holds a
/// path, or an array that gdstk wrote otherwise (`gdstk_kept`), or a
/// polygon that gdstk dropped or cut.
fn as_gdstk_wrote(mut drawn: Library, name: &str) -> Result<Library, FillError> {
    let metres = drawn.units.metres_per_database_unit.to_f64();
    if metres != 1e-9 {
        return Err(failed(format!(
            "{name} is of {metres} m a unit, where the fill reads a GDS of 1 nm, as Ledare \
             writes one"
        )));
    }
    drawn.version = 600;
    drawn.options.clear();
    drawn.units = units();
    for structure in &mut drawn.structures {
        structure.class = None;
        let mut polygons = Vec::new();
        let mut labels = Vec::new();
        let mut references = Vec::new();
        for element in std::mem::take(&mut structure.elements) {
            let held = |kind| Element {
                kind,
                flags: None,
                plex: None,
                properties: held_properties(&element.properties),
            };
            match &element.kind {
                ElementKind::Node(_) => {}
                ElementKind::Boundary(b) => polygons.push(held(polygon(
                    &structure.name,
                    b.layer,
                    b.datatype,
                    &b.points,
                )?)),
                ElementKind::Box(b) => polygons.push(held(polygon(
                    &structure.name,
                    b.layer,
                    b.box_type,
                    &b.points,
                )?)),
                ElementKind::Path(_) => return Err(holds_a_path(&structure.name)),
                ElementKind::Text(text) => labels.push(held(ElementKind::Text(Text {
                    presentation: Some(text.presentation.unwrap_or(0) & 0x000F),
                    path_type: None,
                    width: None,
                    transform: text.transform.as_ref().and_then(held_transform),
                    ..text.clone()
                }))),
                ElementKind::Reference(reference) => {
                    if let Some(array) = reference.array
                        && !gdstk_kept(reference, array)
                    {
                        return Err(failed(format!(
                            "{} places {} in an array of {} by {}, which gdstk wrote otherwise, \
                             and the fill doesn't",
                            structure.name, reference.structure, array.columns, array.rows
                        )));
                    }
                    references.push(held(ElementKind::Reference(Reference {
                        transform: reference.transform.as_ref().and_then(held_transform),
                        ..reference.clone()
                    })));
                }
            }
        }
        structure.elements = polygons;
        structure.elements.extend(labels);
        structure.elements.extend(references);
    }
    Ok(drawn)
}

/// Whether gdstk wrote `reference`, of the array `array`, as the file has
/// it: its vectors as gdstk read them lie along the placed cell's axes,
/// and the endpoints round back to their file coordinates.
fn gdstk_kept(reference: &Reference, array: gds::Array) -> bool {
    use std::f64::consts::PI;
    if array.columns < 1 || array.rows < 1 {
        return false;
    }
    let coordinates = |point: Point| (f64::from(point.x), f64::from(point.y));
    let columns_end = coordinates(array.columns_end);
    let rows_end = coordinates(array.rows_end);
    let angle = (reference.transform)
        .and_then(|transform| transform.angle)
        .map_or(0.0, Real::to_f64);
    let reflected = reference
        .transform
        .is_some_and(|transform| transform.reflected());
    let repetition = Repetition::read_array(
        coordinates(reference.origin),
        columns_end,
        rows_end,
        array.columns,
        array.rows,
        angle,
        reflected,
    );
    let [_, written_columns_end, written_rows_end] = repetition.array_points();
    let rounded = |(x, y): (f64, f64)| (x.round(), y.round());
    repetition.lies_on_axes((PI / 180.0) * angle)
        && rounded(written_columns_end) == columns_end
        && rounded(written_rows_end) == rows_end
}

/// The FillError of a path in the structure `name`.
fn holds_a_path(name: &str) -> FillError {
    failed(format!("{name} holds a path, which the fill doesn't read"))
}

/// The polygon of `points` on `layer` and `datatype`, of the structure
/// `name`, as gdstk held it: its vertices, but a last point that repeats
/// its first, then its first again; refused where it has fewer than 3, or
/// more than gdstk writes as one (`MOST`).
fn polygon(
    name: &str,
    layer: u16,
    datatype: u16,
    points: &[Point],
) -> Result<ElementKind, FillError> {
    let mut vertices = points.to_vec();
    if vertices.len() > 1 && vertices.first() == vertices.last() {
        vertices.pop();
    }
    if vertices.len() < 3 || vertices.len() > MOST {
        return Err(failed(format!(
            "{name} holds a polygon on {layer}/{datatype} of {} vertices, where gdstk writes \
             one of 3 to {MOST}",
            vertices.len()
        )));
    }
    let first = vertices[0];
    vertices.push(first);
    Ok(ElementKind::Boundary(Boundary {
        layer,
        datatype,
        points: vertices,
    }))
}

/// An element's properties as gdstk held them: of an attribute given more
/// than once, its last value in the place of its first; in the reverse of
/// that order.
fn held_properties(properties: &[gds::Property]) -> Vec<gds::Property> {
    let mut held: Vec<gds::Property> = Vec::with_capacity(properties.len());
    let mut at: HashMap<i16, usize> = HashMap::new();
    for property in properties {
        match at.get(&property.attribute) {
            Some(&known) => held[known].value.clone_from(&property.value),
            None => {
                at.insert(property.attribute, held.len());
                held.push(property.clone());
            }
        }
    }
    held.reverse();
    held
}

/// A label's or a reference's transform as gdstk wrote it back (label.cpp's
/// and reference.cpp's `to_gds`): none where it held no reflection, a
/// magnification of 1 and an angle of 0, compared as floats, so that an
/// angle of -0 is 0; else its reflection but not its absolute bits, its
/// magnification where it isn't 1, and its angle where it isn't 0, turned
/// into gdstk's radians and back, each a real as gdstk encodes one.
fn held_transform(transform: &Transform) -> Option<Transform> {
    use std::f64::consts::PI;
    let magnification = transform.magnification.map_or(1.0, gdstk_real);
    let rotation = (transform.angle).map_or(0.0, |angle| PI / 180.0 * gdstk_real(angle));
    let reflected = transform.reflected();
    if rotation == 0.0 && magnification == 1.0 && !reflected {
        return None;
    }
    Some(Transform {
        flags: transform.flags & Transform::REFLECTED,
        magnification: (magnification != 1.0).then(|| gdstk_real_of(magnification)),
        angle: (rotation != 0.0).then(|| gdstk_real_of(rotation * (180.0 / PI))),
    })
}

/// Reads a GDS real with gdstk's rounding.
fn gdstk_real(real: Real) -> f64 {
    gdstk_gdsii::real_to_double(real.bytes())
}

/// Writes a GDS real with the fill's existing exponent behavior.
fn gdstk_real_of(value: f64) -> Real {
    Real::from_bytes(gdstk_gdsii::real_from_double(value))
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

/// The boundary of `key`'s polygon, closed, as gdstk writes a polygon;
/// refused of more vertices than gdstk writes as one (`MOST`).
fn boundary(key: &Key) -> Result<Element, FillError> {
    let (layer, datatype, points) = key;
    if points.len() > MOST {
        return Err(failed(format!(
            "a polygon on {layer}/{datatype} of {} vertices, more than the {MOST} that gdstk \
             writes as one, which the fill doesn't cut",
            points.len()
        )));
    }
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

/// The path of a copy, in `workdir`, of the PDK's Magic tech file, of its
/// fill style `magic`, whose output layers keep only `magic.passes`, where
/// it names any, and whose obstructions take the types of
/// `magic.keep_outs` besides theirs.
pub fn magic_tech(
    pdk_root: &Path,
    magic: &MagicFill,
    workdir: &Path,
) -> Result<PathBuf, FillError> {
    let tech = relative_pdk_path("magic.tech", &magic.tech)?;
    let source = pdk_root.join(tech);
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

/// Each structure's that `library` has, of those that each structure of
/// `library` places, in its elements' order, each once.
fn placed(library: &Library) -> Vec<Vec<usize>> {
    let indices = library.indices();
    (library.structures.iter())
        .map(|structure| {
            let mut found: Vec<usize> = Vec::new();
            for element in &structure.elements {
                if let ElementKind::Reference(r) = &element.kind
                    && let Some(&child) = indices.get(r.structure.as_str())
                    && !found.contains(&child)
                {
                    found.push(child);
                }
            }
            found
        })
        .collect()
}

/// The structures under `root` that `children` gives, each after those
/// that it places, each once; refused where one places itself, at any
/// depth, as the GDS `name` then has no bottom. A stack of its own, not a
/// call for each level.
fn walked(
    library: &Library,
    children: &[Vec<usize>],
    root: usize,
    name: &str,
) -> Result<Vec<usize>, FillError> {
    // Each structure met: whether it is still being walked.
    let mut open: HashMap<usize, bool> = HashMap::from([(root, true)]);
    let mut order = Vec::new();
    let mut stack: Vec<(usize, usize)> = vec![(root, 0)];
    while let Some((at, next)) = stack.last_mut() {
        let Some(&child) = children[*at].get(*next) else {
            open.insert(*at, false);
            order.push(*at);
            stack.pop();
            continue;
        };
        *next += 1;
        match open.get(&child) {
            Some(true) => {
                return Err(failed(format!(
                    "{name} has a cell that places itself: {}",
                    library.structures[child].name
                )));
            }
            Some(false) => {}
            None => {
                open.insert(child, true);
                stack.push((child, 0));
            }
        }
    }
    Ok(order)
}

/// The cells of `blocks` under `top`, deepest first, those of a depth by
/// name, and then `top`: each cell's blocks come before it, a cell's depth
/// its longest way down from `top`, of every way down. Refused where a
/// cell of the GDS `name` places itself.
pub fn bottom_up(
    library: &Library,
    top: &str,
    blocks: &BTreeSet<&str>,
    name: &str,
) -> Result<Vec<String>, FillError> {
    let mut order: Vec<String> = Vec::new();
    if let Some(&root) = library.indices().get(top) {
        let children = placed(library);
        let walk = walked(library, &children, root, name)?;
        // The longest way down to each, the walk's reverse placing each
        // after every cell that places it.
        let mut depth: HashMap<usize, usize> = HashMap::from([(root, 0)]);
        for &at in walk.iter().rev() {
            let Some(&level) = depth.get(&at) else {
                continue;
            };
            for &child in &children[at] {
                let deeper = depth.entry(child).or_insert(level + 1);
                *deeper = (*deeper).max(level + 1);
            }
        }
        let mut found: Vec<(usize, &str)> = (depth.iter())
            .filter(|&(&at, _)| at != root)
            .map(|(&at, &level)| (level, library.structures[at].name.as_str()))
            .filter(|(_, cell)| blocks.contains(cell))
            .collect();
        found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        order.extend(found.into_iter().map(|(_, cell)| cell.to_string()));
    }
    order.push(top.to_string());
    Ok(order)
}

/// A placement's transform of a point in nanometres: a reflection about
/// the x axis, then a turn by 0, 90, 180 or 270 degrees, at a magnification
/// of 1, as Ledare's GDS writer places a cell (cell_gds.rs); a FillError of
/// another. Another multiple of 90 degrees turns the same in integers, but
/// not in gdstk's floating point, which takes its sine and cosine in
/// radians: at 360 * 2^52 degrees, a child's top 2 um below its origin
/// flattened to 16.95 um above it.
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
        let magnification = transform.magnification.map_or(1.0, gdstk_real);
        let angle = transform.angle.map_or(0.0, gdstk_real);
        let quarters = [0.0, 90.0, 180.0, 270.0].iter().position(|&q| q == angle);
        let (Some(quarters), true) = (quarters, magnification == 1.0) else {
            return Err(failed(format!(
                "{cell} places a cell magnified {magnification} and turned {angle} degrees, which \
                 the fill doesn't read: it reads a magnification of 1 and a turn of 0, 90, 180 \
                 or 270 degrees, as Ledare writes them"
            )));
        };
        Ok(Turn {
            reflected: transform.reflected(),
            quarters: quarters as u8,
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

/// A reference's lattice: its turn, where it puts its first placement, and
/// of an AREF its grid.
struct Lattice {
    turn: Turn,
    origin: (i64, i64),
    grid: Option<Grid>,
}

/// An AREF's columns and rows, and its steps from one column to the next
/// and from one row to the next.
struct Grid {
    columns: i64,
    rows: i64,
    column: (i64, i64),
    row: (i64, i64),
}

impl Lattice {
    /// The lattice of `reference`, of the structure `cell`: its pitches the
    /// file's points' steps, which must be whole units.
    fn of(reference: &Reference, cell: &str) -> Result<Lattice, FillError> {
        let turn = Turn::of(reference.transform.as_ref(), cell)?;
        let origin = (i64::from(reference.origin.x), i64::from(reference.origin.y));
        let Some(array) = reference.array else {
            return Ok(Lattice {
                turn,
                origin,
                grid: None,
            });
        };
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
        let (columns, rows) = (i64::from(array.columns), i64::from(array.rows));
        Ok(Lattice {
            turn,
            origin,
            grid: Some(Grid {
                columns,
                rows,
                column: step(array.columns_end, columns)?,
                row: step(array.rows_end, rows)?,
            }),
        })
    }

    /// The placement of column `c` of row `r`.
    fn at(&self, c: i64, r: i64) -> Placed {
        let (column, row) = self
            .grid
            .as_ref()
            .map_or(((0, 0), (0, 0)), |g| (g.column, g.row));
        (
            self.turn,
            (
                self.origin.0 + c * column.0 + r * row.0,
                self.origin.1 + c * column.1 + r * row.1,
            ),
        )
    }
}

/// The placements of a reference, each its turn and its offset: one of an
/// SREF; of an AREF, each column of each row (`Lattice`).
fn placements(reference: &Reference, cell: &str) -> Result<Vec<Placed>, FillError> {
    let lattice = Lattice::of(reference, cell)?;
    let Some(grid) = &lattice.grid else {
        return Ok(vec![lattice.at(0, 0)]);
    };
    let mut found = Vec::new();
    for r in 0..grid.rows {
        for c in 0..grid.columns {
            found.push(lattice.at(c, r));
        }
    }
    Ok(found)
}

/// The placements of a reference's corners: one of an SREF; of an AREF,
/// the first and last columns of its first and last rows, beyond whose
/// boxes no placement's reaches (`Lattice`).
fn corners(reference: &Reference, cell: &str) -> Result<Vec<Placed>, FillError> {
    let lattice = Lattice::of(reference, cell)?;
    let Some(grid) = &lattice.grid else {
        return Ok(vec![lattice.at(0, 0)]);
    };
    let (last_column, last_row) = (grid.columns - 1, grid.rows - 1);
    Ok(vec![
        lattice.at(0, 0),
        lattice.at(last_column, 0),
        lattice.at(0, last_row),
        lattice.at(last_column, last_row),
    ])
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

/// Every polygon under the structure `name` of `library` on `layers`, or
/// on every layer where none are given, where it lands, a box's as a polygon on its box type, as gdstk's
/// `get_polygons` gives them; a FillError of a path, which the fill doesn't
/// read, and of a structure that places itself.
pub fn flat(
    library: &Library,
    name: &str,
    layers: Option<&BTreeSet<(u16, u16)>>,
) -> Result<Vec<Polygon>, FillError> {
    let on = |layer: u16, datatype: u16| layers.is_none_or(|l| l.contains(&(layer, datatype)));
    let indices = library.indices();
    let mut found = Vec::new();
    let mut stack: Vec<(usize, Vec<Placed>)> = Vec::new();
    let Some(&at) = indices.get(name) else {
        return Err(failed(format!("the GDS has no cell {name}")));
    };
    stack.push((at, Vec::new()));
    while let Some((at, chain)) = stack.pop() {
        let structure = &library.structures[at];
        // A way down longer than the structures are many passes one twice.
        if chain.len() > library.structures.len() {
            return Err(failed(format!(
                "{name} has a cell that places itself: {}",
                structure.name
            )));
        }
        let place = |point: (i64, i64)| -> (i64, i64) {
            chain.iter().rev().fold(point, |p, (turn, (dx, dy))| {
                let (x, y) = turn.apply(p);
                (x + dx, y + dy)
            })
        };
        for element in &structure.elements {
            match &element.kind {
                ElementKind::Boundary(b) if on(b.layer, b.datatype) => found.push((
                    b.layer,
                    b.datatype,
                    open_points(&b.points).into_iter().map(place).collect(),
                )),
                ElementKind::Box(b) if on(b.layer, b.box_type) => found.push((
                    b.layer,
                    b.box_type,
                    open_points(&b.points).into_iter().map(place).collect(),
                )),
                ElementKind::Path(_) => return Err(holds_a_path(&structure.name)),
                ElementKind::Reference(reference) => {
                    // Its transform read first, whatever it places.
                    let placed = placements(reference, &structure.name)?;
                    let Some(&child) = indices.get(reference.structure.as_str()) else {
                        continue;
                    };
                    for placement in placed {
                        let mut deeper = chain.clone();
                        deeper.push(placement);
                        stack.push((child, deeper));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(found)
}

/// The box of the polygons, the labels' positions and the placements under
/// the structure `name`, as gdstk's `bounding_box` gives it: each
/// structure's box once, a placement's that of its structure's box turned
/// and moved, an array's at its corners (`corners`); none of a cell of
/// nothing. Refused where a structure places itself, or holds a path.
pub fn bounding_box(library: &Library, name: &str) -> Result<Option<BoxNm>, FillError> {
    let indices = library.indices();
    let Some(&root) = indices.get(name) else {
        return Err(failed(format!("the GDS has no cell {name}")));
    };
    let children = placed(library);
    let mut boxes: HashMap<usize, Option<BoxNm>> = HashMap::new();
    for at in walked(library, &children, root, name)? {
        let structure = &library.structures[at];
        let mut found: Vec<(i64, i64)> = Vec::new();
        for element in &structure.elements {
            match &element.kind {
                ElementKind::Boundary(b) => found.extend(open_points(&b.points)),
                ElementKind::Box(b) => found.extend(open_points(&b.points)),
                ElementKind::Text(text) => {
                    found.push((i64::from(text.position.x), i64::from(text.position.y)));
                }
                ElementKind::Path(_) => return Err(holds_a_path(&structure.name)),
                ElementKind::Reference(reference) => {
                    // Its transform read first, of an empty cell too.
                    let corners = corners(reference, &structure.name)?;
                    let Some(&child) = indices.get(reference.structure.as_str()) else {
                        continue;
                    };
                    let Some(Some((x0, y0, x1, y1))) = boxes.get(&child).copied() else {
                        continue;
                    };
                    for (turn, (dx, dy)) in corners {
                        for point in [(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
                            let (x, y) = turn.apply(point);
                            found.push((x + dx, y + dy));
                        }
                    }
                }
                ElementKind::Node(_) => {}
            }
        }
        boxes.insert(at, extent(found.into_iter()));
    }
    Ok(boxes.get(&root).copied().flatten())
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
/// wrote it.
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

/// `frame` less `allowed`, as up to four rectangles.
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

/// The fill of one block's cell, `cell`, whose box is `box_nm`, with the
/// shapes `over` beside it, in its frame: none of its own run, and of a
/// pruning run the metal that its placers draw over it (pruned.rs).
#[derive(Clone, Copy)]
struct Run<'r> {
    cell: &'r str,
    box_nm: BoxNm,
    plan: &'r Plan,
    pdk: &'r Pdk,
    spec: &'r Fill,
    config: &'r FillConfig,
    tools: &'r Tools,
    places: &'r Places,
    tech: &'r Path,
    over: &'r [Polygon],
}

impl Run<'_> {
    /// The block's fill, as its plan says, with `over` in view.
    fn filled(&self, library: &Library, workdir: &Path) -> Result<BTreeSet<Key>, RunError> {
        let (x0, y0, x1, y1) = self.box_nm;
        if !self.plan.mirrored {
            // A cell's strips are checked against its box whether or not they
            // are filled apart.
            mirrored::spanning(self.cell, &self.plan.strips, self.box_nm, self.pdk.grid_nm)?;
            let whole = |f: &FillLayer| self.within(f, (x0, y0, x1, y1));
            return self.generated(library, workdir, &whole, &[], self.over, None);
        }
        mirrored::filled(self, library, workdir)
    }

    /// `(x0, y0, x1, y1)` less the fill layer `f`'s edge at each side,
    /// where the fill layer may fill; refused where the edge takes it past
    /// 64 bits.
    fn within(&self, f: &FillLayer, (x0, y0, x1, y1): BoxNm) -> Result<BoxNm, FillError> {
        let edge = f.edge_nm;
        match (
            x0.checked_add(edge),
            y0.checked_add(edge),
            x1.checked_sub(edge),
            y1.checked_sub(edge),
        ) {
            (Some(a), Some(b), Some(c), Some(d)) => Ok((a, b, c, d)),
            _ => Err(failed(format!(
                "{}'s fill layer {} has an edge of {edge} nm, which takes {}'s box past 64 bits",
                self.pdk.name, f.layer, self.cell
            ))),
        }
    }

    /// The squares that the PDK's generator draws over the cell with
    /// `extra` standing beside it, and the rectangles of `view`, the metal
    /// that the block's placers draw over it with its images, each fill
    /// layer only within `allowed(layer)` and outside `exclude`. The frame that the generator fills
    /// is the cell's and `extra`'s alone, as of the block's own run, which
    /// `view` never widens: it is cut to the frame, which reaches `MARGIN_NM`
    /// past the cell's box and `extra`, so that what it loses stands farther
    /// from every square than any distance that a generator keeps.
    fn generated(
        &self,
        library: &Library,
        workdir: &Path,
        allowed: &dyn Fn(&FillLayer) -> Result<BoxNm, FillError>,
        extra: &[Polygon],
        view: &[Polygon],
        exclude: Option<BoxNm>,
    ) -> Result<BTreeSet<Key>, RunError> {
        let excluded =
            |_: &FillLayer| -> Result<Vec<BoxNm>, FillError> { Ok(exclude.into_iter().collect()) };
        self.generated_in(library, workdir, allowed, extra, view, None, &excluded)
    }

    /// The squares that `generated` gives, in the frame `frame` where one is
    /// given, else in the frame that `generated` takes, and outside what
    /// `exclude` gives of each fill layer. A strip's run (mirrored.rs) gives
    /// its frame, which the box and its images about the strip's axes alone
    /// set, so that a pruning run, whose squares beside it may be fewer, fills
    /// the frame of the block's own run; everything that it gives the
    /// generator stands inside it.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn generated_in(
        &self,
        library: &Library,
        workdir: &Path,
        allowed: &dyn Fn(&FillLayer) -> Result<BoxNm, FillError>,
        extra: &[Polygon],
        view: &[Polygon],
        frame: Option<BoxNm>,
        exclude: &dyn Fn(&FillLayer) -> Result<Vec<BoxNm>, FillError>,
    ) -> Result<BTreeSet<Key>, RunError> {
        std::fs::create_dir_all(workdir)
            .map_err(|error| failed(format!("{}: {error}", workdir.display())))?;
        let frame = match frame {
            Some(frame) => frame,
            None => {
                let cell_box = bounding_box(library, self.cell)?;
                // Around all that the runner holds, `extra` too, which a
                // mirrored fill's images take past an off-centre box: the
                // generator fills the runner's extent, and only the frame is
                // blocked.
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
                (
                    x0 - MARGIN_NM,
                    y0 - MARGIN_NM,
                    x1 + MARGIN_NM,
                    y1 + MARGIN_NM,
                )
            }
        };
        let mut blocked: BTreeMap<(u16, u16), Vec<BoxNm>> = BTreeMap::new();
        for layer in &self.spec.layers {
            let region = Some(allowed(layer)?);
            let mut boxes = outside(frame, region);
            boxes.extend(exclude(layer)?);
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
        let (fx0, fy0, fx1, fy1) = frame;
        for (layer, datatype, points) in view {
            let (x0, y0, x1, y1) = crate::extent(points.iter().copied()).expect("a rectangle");
            let (x0, y0, x1, y1) = (x0.max(fx0), y0.max(fy0), x1.min(fx1), y1.min(fy1));
            if x0 < x1 && y0 < y1 {
                runner
                    .elements
                    .push(boundary(&(*layer, *datatype, rectangle(x0, y0, x1, y1)))?);
            }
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
        // What an earlier run left in a working directory given again taken
        // away first, so that a generator that writes nothing is refused,
        // not read for the old fill.
        match std::fs::remove_file(&result) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(failed(format!("{}: {error}", result.display())).into());
            }
            _ => {}
        }
        let words = format!("{}'s fill of {}", self.pdk.name, self.cell);
        let is_klayout = klayout(self.config).is_some();
        let before = if let Some(klayout) = klayout(self.config) {
            let script_rel = relative_pdk_path("klayout.script", &klayout.script)?;
            // The paths' bytes as they are, as Python gave KLayout them.
            let mut variables: BTreeMap<String, OsString> = (klayout.variables.iter())
                .map(|v| (v.name.clone(), OsString::from(&v.value)))
                .collect();
            variables.insert("input".to_string(), source.clone().into_os_string());
            variables.insert("output".to_string(), result.clone().into_os_string());
            variables.insert("threads".to_string(), OsString::from("1"));
            let script = eda::pathlib(self.places.pdk_root.join(script_rel).as_os_str());
            eda::run_klayout_exit(
                &self.tools.klayout,
                &self.places.runfiles,
                &self.places.pdk_root,
                &script,
                &variables,
                workdir,
            )
            .map_err(|failure| tool_run_error(failure, DegradedReason::KlayoutFailed, &words))?;
            keys(&flat(&alone, "ledare_fill_run", Some(&layers))?, &layers)
        } else {
            // The script as Python wrote it, the paths' bytes as they are.
            let quoted = |value: &[u8]| eda::tcl_string(value).map_err(failed);
            let style = magic(self.config)
                .map(|m| m.style.clone())
                .unwrap_or_default();
            let script = [
                &b"drc off\ncrashbackups stop\nlocking disable\ntech unlock *\nscalegrid 1 2\nsnap \
                  internal\ngds rescale false\ngds drccheck no\n"[..],
                &eda::load_top_cell(&source).map_err(failed)?,
                b"\nflatten -nolabels ledare_fill_flat\nload ledare_fill_flat\ncif ostyle ",
                &quoted(style.as_bytes())?,
                b"\ngds write ",
                &quoted(result.as_os_str().as_bytes())?,
                b"\n",
            ]
            .concat();
            eda::run_magic_with_tech_exit(
                &self.tools.magic,
                &self.places.runfiles,
                &self.places.pdk_root,
                self.tech,
                &script,
                workdir,
            )
            .map_err(|failure| tool_run_error(failure, DegradedReason::MagicFailed, &words))?;
            // The style writes the fill alone.
            BTreeSet::new()
        };
        let wrote_nothing = if is_klayout {
            DegradedReason::KlayoutWroteNothing
        } else {
            DegradedReason::MagicWroteNothing
        };
        let invalid_output = if is_klayout {
            DegradedReason::KlayoutInvalidOutput
        } else {
            DegradedReason::MagicInvalidOutput
        };
        match result.try_exists() {
            Ok(true) => {}
            Ok(false) => {
                return Err(RunError::Generator(
                    wrote_nothing,
                    failed(format!("{words} wrote nothing; see {}", workdir.display())),
                ));
            }
            Err(error) => {
                return Err(RunError::FatalOutputLookup {
                    real: failed(format!("{words} wrote nothing; see {}", workdir.display())),
                    comparison: failed(format!("{}: {error}", result.display())),
                });
            }
        }
        let written = std::fs::read(&result)
            .map_err(|error| failed(format!("{}: {error}", result.display())))?;
        let filled = gds::read(&written).map_err(|error| {
            RunError::Generator(invalid_output, failed(format!("{words}: {error}")))
        })?;
        let nanometre = filled.units.metres_per_database_unit.to_f64();
        if nanometre != 1e-9 {
            return Err(RunError::Generator(
                invalid_output,
                failed(format!(
                    "{words} wrote a GDS of {nanometre} m a unit, not 1 nm"
                )),
            ));
        }
        let tops: Vec<String> = filled.tops().iter().map(|s| s.name.clone()).collect();
        let [top] = &tops[..] else {
            return Err(RunError::Generator(
                invalid_output,
                failed(format!("{words} wrote {} top cells, not one", tops.len())),
            ));
        };
        let found = keys(
            &flat(&filled, top, Some(&layers))
                .map_err(|error| RunError::Generator(invalid_output, error))?,
            &layers,
        );
        Ok(found.difference(&before).cloned().collect())
    }
}

/// A library of `runner`, the cell `cell` and every cell that it places,
/// at the drawn library's units: the generator's input.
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
