// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A layout extracted with its parasitics, flat, with the net names of its
//! schematic, as the toolbox's extraction program runs it, step by step in
//! extraction.py's order, each refusal Python's (its docstring said why each
//! step): the GDS flattened (`flat`) and extracted by Magic with resistance,
//! with the rc file of the extraction tool's configuration (`Tools::rc`),
//! Magic's netlist parsed by the grammar of external SPICE, its transistors'
//! points, its MIM capacitors' plates and its resistors' points read
//! (`readers`), a copy with every
//! net labelled extracted again, the diodes in the netlists' units
//! (`in_netlist_units`), the two nodes of each resistor under the least of
//! Ledare's netlists joined (`small_resistors`, Ledare's own step), coupling
//! capacitances on port-less resistive nets centred (`coupling_center`), the
//! floating fill taken out (`floating`), the nets
//! named (`named`) and checked against the schematic (`net_names::check`),
//! the turned MIM capacitors swapped back (`turned::intended`), each
//! transistor's diffusion figured of the flat layout (`diffusions`), and what
//! else it found (`Found`), which the program writes as the fields of the
//! extraction's typed result, and its text by the card writer
//! (ledare/circuit/extraction_cards.rs).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use circuit_rust_proto::ledare::{Device, Package};
use eda::{Failure, ToolError};
use magic_netlist::{Item, Spice};
use net_names::{Card, NAMES_ERROR, Raised};
use pdk_rust_proto::ledare::Pdk;
use sha2::{Digest, Sha256};

use crate::{coupling_center, diffusions, flat, floating, named, pins, readers, small_resistors};

/// Why the extraction failed: a tool, eda.py's ToolError, or what Python
/// raised, the class by its traceback's name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    Tool(String),
    Raised(String, String),
}

impl From<Raised> for Stop {
    fn from(raised: Raised) -> Stop {
        Stop::Raised(raised.class, raised.words)
    }
}

impl From<eda::Raised> for Stop {
    fn from(raised: eda::Raised) -> Stop {
        Stop::Raised(raised.class.to_string(), raised.words)
    }
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        match failure {
            Failure::Tool(ToolError(words)) => Stop::Tool(words),
            Failure::Raised(raised) => Stop::from(raised),
        }
    }
}

impl From<flat::Failure> for Stop {
    fn from(failure: flat::Failure) -> Stop {
        match failure {
            flat::Failure::Tool(words) => Stop::Tool(words),
            flat::Failure::Raised(raised) => Stop::from(raised),
            flat::Failure::Refused(words) => Stop::Raised("refused".to_string(), words),
            flat::Failure::Touching(words) => Stop::Tool(words),
        }
    }
}

fn value_error(words: String) -> Stop {
    Stop::Raised("ValueError".to_string(), words)
}

/// The tools that the extraction runs, and where their files are.
pub struct Tools {
    /// Magic's wrapper, which finds Magic in its runfiles.
    pub magic: PathBuf,
    /// The runfiles' variables, which the tools' wrappers read.
    pub runfiles: Vec<(std::ffi::OsString, std::ffi::OsString)>,
    /// The PDK's root, its files' directory.
    pub pdk_root: PathBuf,
    /// The rc file that Magic starts both its runs with, relative to
    /// `pdk_root`: the extraction tool's configuration's (its `magicrc`),
    /// which loads the PDK's copy of its tech file for the parasitic
    /// extraction, where it has one (decisions/signoff.md, "The parasitic
    /// extraction reads a copy of a PDK's Magic tech file, ...").
    pub rc: String,
}

/// What the extraction checks the netlist's names against: the schematic
/// that the layout is of, the dummies that its cells report, by module, and
/// the top plates of its MIM capacitors that stand turned a quarter.
pub struct Schematic<'a> {
    pub package: Option<&'a Package>,
    pub dummies: HashMap<String, Vec<Device>>,
    pub turned: Vec<turned::Box4>,
}

/// What else the extraction found, beside its netlist, which the program
/// writes as the marks of its message's fields.
pub struct Found {
    /// The GDS's SHA-256, in hex.
    pub gds_sha256: String,
    /// The names check's words, where the nets aren't named as the
    /// schematic's.
    pub naming_problem: Option<String>,
    /// Each transistor's point, by its card's name, in nm.
    pub points: Vec<(String, i64, i64)>,
    /// How many transistors' squares are estimated, of how many, and the
    /// most that the estimate adds to a terminal, in ohms; None of no
    /// transistor.
    pub estimated_squares: Option<(u64, u64, f64)>,
    /// The squares of the block's own fill taken out, and the areas that its
    /// cells state fill-sensitive.
    pub own_fill: (u64, u64),
    /// Summary counters from port-less coupling capacitance centering.
    pub coupling_center: coupling_center::Centered,
}

/// What the extraction found: Magic's netlist, parsed, named and given its
/// diffusions, and what else it found; where Magic wrote its netlist in the
/// working directory, which the text written of the extraction's message
/// replaces; where each placed block's pin is in the netlist (pins.rs); each
/// diode's junction, exact, by its card's name (`readers::diode_junctions`);
/// and a point of each PDK resistor's and MIM capacitor's card that Magic's
/// resistance extraction writes a device of again, by its name, in nm,
/// sorted (`readers::resistor_points`, `readers::plate_points`): the last
/// three the message records and its text doesn't hold.
pub struct Extracted {
    pub spice: Spice,
    pub found: Found,
    pub netlist: PathBuf,
    pub pins: Vec<extraction_rust_proto::ledare::extraction::Pin>,
    pub junctions: HashMap<String, (i64, i64)>,
    pub passives: Vec<extraction_rust_proto::ledare::extraction::Point>,
}

/// `path` for diagnostics, replacing non-UTF-8 bytes with U+FFFD.
fn named(path: &Path) -> String {
    eda::fs_str(path.as_os_str())
}

/// The SHA-256 of the file `gds`, in hex (eda.py's `gds_sha256`).
fn sha256(gds: &Path) -> Result<String, Stop> {
    let bytes = std::fs::read(gds).map_err(|error| eda::os_raised(&error, gds))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// `value` as a Tcl word, or the ValueError of one that braces can't quote.
fn tcl(value: &[u8]) -> Result<Vec<u8>, Stop> {
    eda::tcl_string(value).map_err(value_error)
}

/// The resistors whose models have their heads' resistance, each a line of
/// Tcl, `extresist modelheads <cell>`.
fn heads(pdk: &Pdk) -> Result<Vec<u8>, Stop> {
    let mut heads = Vec::new();
    for class in pdk.resistor_classes.iter().filter(|c| c.heads_in_model) {
        heads.extend_from_slice(b"extresist modelheads ");
        heads.extend(tcl(class.cell.as_bytes())?);
        heads.push(b'\n');
    }
    Ok(heads)
}

/// The script that extracts the flat layout `flat` with its parasitics and
/// its resistance, the resistors' `heads`, the placed blocks' pins' points
/// (`points`, pins.rs's `script`), its netlist written to `netlist`.
fn parasitics_script(
    heads: &[u8],
    points: &[u8],
    flat: &Path,
    netlist: &Path,
) -> Result<Vec<u8>, Stop> {
    use std::os::unix::ffi::OsStrExt;
    let loaded = eda::load_top_cell(flat).map_err(value_error)?;
    let out = tcl(netlist.as_os_str().as_bytes())?;
    let mark = eda::MARK;
    Ok([
        &loaded[..],
        // `extresist threshold 0` / `mindelay 0`: by default Magic leaves out
        // nets whose resistance it estimates at under 10 ohms or RC delay
        // under 1 ps, but resistance also matters at DC (e.g. current-mirror
        // sources) and the estimate leaves out contacts and vias (a GF180MCU
        // transistor's drain wiring estimated under 10 ohms has 15).
        b"
extract do capacitance
extract do coupling
extract do resistance
extresist threshold 0
extresist mindelay 0
# Magic removes an extracted resistor R when a live one- or two-edge parallel
# bypass has resistance below 0.001 * R (Magic's default is 1%). The check is
# local to each deletion, so removals can accumulate and do not by themselves
# bound mirror differences or transient error; see
# docs/internal/decisions/signoff.md for the corpus qualification across
# symmetry, IR drops, and post-layout specs.
extresist prune 1e-3
# Magic drops resistors below `minres` (default 1 ohm) where it can, and in
# doing so can merge a port's node into another, which then has the other's
# name, leaving the port unconnected. 1 milliohm keeps them.
extresist minres 1
# Do not extract lateral resistance through the global p-substrate layer, which
# Magic fills to the cell's bounding box as a 1D sheet and so shifts with
# unrelated shapes and parent placement; attach each global-substrate device
# terminal directly to its nearest reachable tap while keeping n-wells, tap
# contacts, metal wiring, and .ext capacitances unchanged (Magic is patched for
# this; see docs/internal/decisions/signoff.md).
extresist idealsub on
# The resistors whose models have their heads' resistance, contacts and all,
# which their nets' networks then leave out (Magic is patched for this).
",
        heads,
        // The placed blocks' pins' points, which Magic carries through the
        // networks without changing them (Magic is patched for this), none
        // of a layout that places no block.
        points,
        // `ext2spice scale off`: write physical units rather than Magic's
        // internal units with a global `.option scale` (which would otherwise
        // rescale every other device, e.g. on GF180MCU).
        b"extract all
ext2spice extresist on
ext2spice format ngspice
ext2spice scale off
ext2spice subcircuit top on
ext2spice cthresh 0
ext2spice -o ",
        &out[..],
        format!(
            "
# Micrometres per unit of Magic's coordinates, as in the .res.ext file.
puts \"{mark} SCALE [cif scale out]\"
"
        )
        .as_bytes(),
    ]
    .concat())
}

/// `gds` flattened as `_flat` writes it into `workdir`'s `flat.gds`, made
/// with the directories above it; with `nets`, each net labelled, those
/// that a cell doesn't label at its blocks' pins on them where `package`,
/// the schematic, says which net each pin is on.
fn flattened(
    gds: &Path,
    workdir: &Path,
    nets: bool,
    pdk: &Pdk,
    package: Option<&Package>,
) -> Result<PathBuf, Stop> {
    // The fill's layers read first, as Python evaluated `_flat`'s
    // arguments, then the pins'.
    let fill = flat::fill_layers(pdk)?;
    let pins = if nets {
        flat::pin_layers(pdk)
    } else {
        HashSet::new()
    };
    let circuit = package.filter(|_| nets).map(|package| flat::Circuit {
        package,
        drawing: flat::drawing_layers(pdk),
    });
    let bytes = std::fs::read(gds).map_err(|error| eda::os_raised(&error, gds))?;
    let copy = flat::flat(&bytes, &named(gds), nets, &pins, &fill, circuit.as_ref())?;
    std::fs::create_dir_all(workdir).map_err(|error| eda::os_raised(&error, workdir))?;
    let path = workdir.join("flat.gds");
    let written = copy
        .write()
        .map_err(|error| Stop::Raised("refused".to_string(), error.to_string()))?;
    std::fs::write(&path, written).map_err(|error| eda::os_raised(&error, &path))?;
    Ok(path)
}

/// Each file of `workdir` whose name ends in `.res.points`, a points' file
/// of Magic's of an earlier run, removed; any other entry of such a name,
/// as a directory, is left, which Magic can't write over.
fn stale_points(workdir: &Path) -> Result<(), Stop> {
    let entries = std::fs::read_dir(workdir).map_err(|error| eda::os_raised(&error, workdir))?;
    for entry in entries {
        let entry = entry.map_err(|error| eda::os_raised(&error, workdir))?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|error| eda::os_raised(&error, &path))?;
        if path.to_string_lossy().ends_with(".res.points") && !kind.is_dir() {
            std::fs::remove_file(&path).map_err(|error| eda::os_raised(&error, &path))?;
        }
    }
    Ok(())
}

/// The file at `path` as `read_text` reads it.
fn text(path: &Path) -> Result<String, Stop> {
    Ok(eda::read_text(path)?)
}

/// `spice`, a netlist that Magic extracted with its parasitics, parsed,
/// with each diode's area and perimeter divided by what Magic multiplies
/// them by beyond the netlists' units (eda.py's `extracted_in_netlist_units`):
/// each a number as ngspice reads a parameter, divided, and written as
/// Python's repr writes it; a card of a cell whose class has neither factor
/// past 1, or that lacks its area or its perimeter, as it is.
///
/// # Errors
///
/// What Python raised of a card without its parts or a value that isn't a
/// number.
pub fn in_netlist_units(spice: &Spice, pdk: &Pdk) -> Result<Spice, Raised> {
    let mut classes = HashMap::new();
    for class in &pdk.diode_classes {
        let given = &class.spice;
        // Each factor below 1 refused, whatever the other: the descriptor's
        // rules refuse it, and Python divided by it, 0 a ZeroDivisionError.
        for (what, factor) in [
            ("area", given.extracted_area_factor),
            ("perimeter", given.extracted_perimeter_factor),
        ] {
            if factor < 1 {
                return Err(Raised::new(
                    "refused",
                    format!(
                        "the diode class of {} has an extracted {what} factor of {factor}, where \
                         it is 1 at least",
                        class.cell
                    ),
                ));
            }
        }
        if given.extracted_area_factor > 1 || given.extracted_perimeter_factor > 1 {
            classes.insert(class.cell.as_str(), &**given);
        }
    }
    let mut body = Vec::with_capacity(spice.body.len());
    for item in &spice.body {
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        let given = if "XD".contains(Card::kind(card)?) {
            classes.get(Card::value(card)?)
        } else {
            None
        };
        let Some(given) = given else {
            body.push(item.clone());
            continue;
        };
        // `{area: its factor, perimeter: its factor}`, the perimeter's where
        // both are one name.
        let mut factors: HashMap<&str, i64> = HashMap::new();
        factors.insert(&given.area, given.extracted_area_factor);
        factors.insert(&given.perimeter, given.extracted_perimeter_factor);
        let values = card.parameters();
        let value_of = |name: &str| values.iter().find(|(known, _)| *known == name).map(|p| p.1);
        if value_of(&given.area).is_none() || value_of(&given.perimeter).is_none() {
            body.push(item.clone());
            continue;
        }
        let mut words = Vec::with_capacity(card.words.len());
        for word in &card.words {
            let name = word.split_once('=').map_or(word.as_str(), |(name, _)| name);
            match (factors.get(name), value_of(name)) {
                (Some(&factor), Some(value)) => {
                    let divided = net_names::number(value, 0)? / factor as f64;
                    words.push(format!("{name}={}", ledare_literals::float(divided)));
                }
                // A word of a factor's name that no parameter gives: the
                // KeyError of `values[name]`.
                (Some(_), None) => {
                    return Err(Raised::new("KeyError", ledare_literals::quoted(name)));
                }
                _ => words.push(word.clone()),
            }
        }
        let mut card = card.clone();
        card.words = words;
        body.push(Item::Card(card));
    }
    Ok(Spice {
        body,
        ..spice.clone()
    })
}

/// The cells that Magic extracts devices of `pdk` as, where they differ
/// from the schematic's, and the schematic's (eda.py's `extracted_cells`).
fn extracted_cells(pdk: &Pdk) -> HashMap<String, String> {
    (pdk.capacitor_classes.iter())
        .filter(|c| !c.extracted_cell.is_empty())
        .map(|c| (c.extracted_cell.clone(), c.cell.clone()))
        .collect()
}

/// How many areas the cells of the GDS `bytes`, the block's own and its
/// blocks', state fill-sensitive, each where it lands (extraction.py's
/// `_stated_exclusions`): each cell's shapes on the first of the PDK's
/// stated exclusions' layers, times the ways that it is placed from the
/// top, each reference once whatever its array, counted down the
/// hierarchy, not walked path by path.
///
/// # Errors
///
/// What the crate `gds` doesn't read, a GDS of other than one top cell, as
/// Python refused to unpack it, and a count past 64 bits, which Python's
/// ints would have held.
pub fn stated_exclusions(bytes: &[u8], pdk: &Pdk) -> Result<u64, Stop> {
    let rules = &pdk.layout;
    let names: HashSet<&str> = rules
        .stated_fill_exclusions
        .iter()
        .take(1)
        .map(String::as_str)
        .collect();
    let layers: HashSet<(i32, i32)> = (rules.layers.iter())
        .filter(|layer| names.contains(layer.name.as_str()))
        .map(|layer| (layer.gds.layer, layer.gds.datatype))
        .collect();
    let library =
        gds::read(bytes).map_err(|error| Stop::Raised("refused".to_string(), error.to_string()))?;
    let tops = library.tops();
    let [top] = tops[..] else {
        return Err(value_error(if tops.len() > 1 {
            "too many values to unpack (expected 1)".to_string()
        } else {
            "not enough values to unpack (expected 1, got 0)".to_string()
        }));
    };
    let indices = library.indices();
    let structures = &library.structures;
    // The cells under the top, each after every cell that places it, by a
    // walk of the hierarchy's own; and how many ways each is placed.
    let mut order: Vec<usize> = Vec::new();
    let mut state: HashMap<usize, bool> = HashMap::new();
    let root = indices[top.name.as_str()];
    let children = |at: usize| -> Vec<usize> {
        (structures[at].elements.iter())
            .filter_map(|e| match &e.kind {
                gds::ElementKind::Reference(r) => indices.get(r.structure.as_str()).copied(),
                _ => None,
            })
            .collect()
    };
    let mut stack: Vec<(usize, Vec<usize>, usize)> = vec![(root, children(root), 0)];
    state.insert(root, true);
    while let Some((at, placed, next)) = stack.last_mut() {
        let Some(&child) = placed.get(*next) else {
            state.insert(*at, false);
            order.push(*at);
            stack.pop();
            continue;
        };
        *next += 1;
        match state.get(&child) {
            Some(true) => {
                return Err(Stop::Raised(
                    "RecursionError".to_string(),
                    "maximum recursion depth exceeded".to_string(),
                ));
            }
            Some(false) => {}
            None => {
                state.insert(child, true);
                stack.push((child, children(child), 0));
            }
        }
    }
    order.reverse();
    let mut ways: HashMap<usize, u64> = HashMap::from([(root, 1)]);
    for &at in &order {
        let mine = ways.get(&at).copied().unwrap_or(0);
        for child in children(at) {
            let held = ways.entry(child).or_insert(0);
            *held = held.checked_add(mine).ok_or_else(|| {
                Stop::Raised("refused".to_string(), "a count past 64 bits".to_string())
            })?;
        }
    }
    let suffix = "_fill";
    let mut count: u64 = 0;
    for &at in &order {
        let cell = &structures[at];
        let polygons = (cell.elements.iter()).filter_map(|e| match &e.kind {
            gds::ElementKind::Boundary(b) => Some((b.layer, b.datatype)),
            gds::ElementKind::Box(b) => Some((b.layer, b.box_type)),
            _ => None,
        });
        if cell.name.ends_with(suffix) {
            continue;
        }
        let own = polygons
            .filter(|&(l, d)| layers.contains(&(i32::from(l), i32::from(d))))
            .count() as u64;
        let placed = if at == root {
            1
        } else {
            ways.get(&at).copied().unwrap_or(0)
        };
        count = own
            .checked_mul(placed)
            .and_then(|n| count.checked_add(n))
            .ok_or_else(|| {
                Stop::Raised("refused".to_string(), "a count past 64 bits".to_string())
            })?;
    }
    Ok(count)
}

/// The pins of `spice`'s subcircuit that no element uses (extraction.py's
/// `_unconnected_pins`).
pub(crate) fn unconnected_pins(spice: &Spice) -> Vec<&str> {
    let used: HashSet<&str> = spice.cards().flat_map(|card| Card::nodes(card)).collect();
    (spice.pins.iter())
        .map(String::as_str)
        .filter(|pin| !used.contains(pin))
        .collect()
}

/// That every pin of `spice`, the netlist extracted of `gds` and written to
/// `netlist`, is connected to something: eda.py's ToolError of the pins
/// that no element uses, naming them, the GDS and the netlist, which the
/// extraction writes first, so that it can be looked at.
///
/// # Errors
///
/// That ToolError.
pub fn connected(spice: &Spice, gds: &Path, netlist: &Path) -> Result<(), Stop> {
    let unconnected = unconnected_pins(spice);
    if unconnected.is_empty() {
        return Ok(());
    }
    Err(Stop::Tool(format!(
        "pins {} of {} are connected to nothing in the extracted netlist {}",
        unconnected.join(", "),
        named(gds),
        named(netlist)
    )))
}

/// That Magic warned of nothing as it extracted `gds` on `pdk` (`warnings`),
/// as a netlist that may not be of the layout as drawn is one that nothing
/// may simulate.
///
/// # Errors
///
/// The ToolError of its warnings, each with where it is.
fn unwarned(warnings: &[magic_extraction::Warning], pdk: &Pdk, gds: &Path) -> Result<(), Stop> {
    if warnings.is_empty() {
        return Ok(());
    }
    let listed: Vec<String> = warnings.iter().map(ToString::to_string).collect();
    Err(Stop::Tool(format!(
        "magic's extraction of {} on {} warns, so its netlist may not be of the layout as \
         drawn:\n  {}",
        named(gds),
        pdk.name,
        listed.join("\n  ")
    )))
}

/// Extracts the top cell of `gds` with its parasitics, for simulation, in
/// `workdir`, made absolute, as extraction.py's `extract_parasitics`
/// extracted it (see the module's documentation), but its diffusions: the
/// netlist and what else the extraction found, and Magic's netlist's path,
/// `extracted.spice` there, which the pins' check names (`connected`).
///
/// # Errors
///
/// eda.py's ToolError, in its words, where a tool fails or doesn't write
/// what the extraction reads, or Magic warns of what it extracts
/// (`unwarned`), or the netlist is outside the grammar of
/// external SPICE, or has a resistor under the least of Ledare's netlists
/// between two pins (`small_resistors::fold`), or a MIM capacitor's plate
/// can't be told where one stands turned; and what Python raised, by its
/// class.
pub fn extract_parasitics(
    tools: &Tools,
    pdk: &Pdk,
    cards: &CardFormat,
    gds: &Path,
    workdir: &Path,
    schematic: &Schematic<'_>,
) -> Result<Extracted, Stop> {
    // Made absolute, as Magic runs in it and reads the paths that its
    // script names from there.
    let workdir = &eda::absolute(workdir);
    let gds_hash = sha256(gds)?;
    let netlist = workdir.join("extracted.spice");
    // The heads' Tcl first, then the flat copy, as Python evaluated them;
    // then the placed blocks' pins' shapes, of the GDS that the copy read.
    let heads = heads(pdk)?;
    let flat_copy = flattened(gds, workdir, false, pdk, None)?;
    let gds_bytes = std::fs::read(gds).map_err(|error| eda::os_raised(&error, gds))?;
    let shapes = flat::placed_pins(&gds_bytes, &named(gds), &flat::pin_layers(pdk))?;
    let script = parasitics_script(&heads, &pins::script(&shapes), &flat_copy, &netlist)?;
    // A points' file of an earlier run in the working directory, which Magic
    // leaves where it can't write its own, taken out first.
    stale_points(workdir)?;
    let run = |script: &[u8], workdir: &Path| {
        let found = magic_extraction::extract(
            &tools.magic,
            &tools.runfiles,
            &tools.pdk_root,
            &tools.rc,
            script,
            gds,
            workdir,
        )?;
        unwarned(&found.warnings, pdk, gds)?;
        Ok::<_, Stop>((found.cell, found.lines))
    };
    let (cell, lines) = run(&script, workdir)?;
    let not_extracted = |log: &Path| {
        Stop::Tool(format!(
            "magic did not extract {}; see {}",
            named(gds),
            named(log)
        ))
    };
    if !netlist.exists() {
        return Err(not_extracted(&workdir.join("magic.log")));
    }
    let scale = match lines.iter().find_map(|s| s.strip_prefix("SCALE ")) {
        Some(read) => Some(readers::float(read)?),
        None => None,
    };
    let res_ext = workdir.join(format!("{cell}.res.ext"));
    let Some(scale) = scale.filter(|_| res_ext.exists()) else {
        return Err(not_extracted(&workdir.join("magic.log")));
    };
    if !(scale.is_finite() && scale > 0.0) {
        return Err(Stop::Raised(
            "refused".to_string(),
            format!("Magic's CIF scale of {scale} um a unit, where it is a length"),
        ));
    }
    let read = text(&netlist)?;
    let vocabulary = magic_netlist::vocabulary(Some((pdk, &cards.mosfet_parameters[..])))
        .map_err(value_error)?;
    let spice = magic_netlist::parse_extracted(&cell, &read, &vocabulary).map_err(|error| {
        Stop::Tool(format!(
            "magic's netlist of {} is outside the grammar of external SPICE: {error}",
            named(gds)
        ))
    })?;
    // Magic's files, each read once, as Python read them, and their
    // records checked against what Magic writes before any is read.
    let res_ext_text = text(&res_ext)?;
    let ext_path = workdir.join(format!("{cell}.ext"));
    let ext = text(&ext_path)?;
    let cells = readers::device_cells(pdk);
    let ext_scale = readers::check_records(&ext, &named(&ext_path), &readers::EXT_KINDS, &cells)?;
    let res_scale = readers::check_records(
        &res_ext_text,
        &named(&res_ext),
        &readers::RES_EXT_KINDS,
        &cells,
    )?;
    let unlike = |file: &Path| {
        Stop::Raised(
            "refused".to_string(),
            format!(
                "{} gives another scale than {}, of the same extraction",
                named(file),
                named(&ext_path)
            ),
        )
    };
    if res_scale != ext_scale {
        return Err(unlike(&res_ext));
    }
    // Where Magic put the placed blocks' pins' points, by its netlist's
    // nodes.
    let refused = |words: String| Stop::Raised("refused".to_string(), words);
    let mut placed = pins::Records::default();
    if !shapes.is_empty() {
        // Magic reports a points' file that it can't open and extracts on
        // without the points, which the extraction refuses.
        let points_path = workdir.join(format!("{cell}.res.points"));
        if !points_path.is_file() {
            return Err(Stop::Tool(format!(
                "magic wrote no points' file {} of the pins of the blocks that {} places; see {}",
                named(&points_path),
                named(gds),
                named(&workdir.join("magic.log"))
            )));
        }
        let read = pins::records(&text(&points_path)?, &named(&points_path), shapes.len())
            .map_err(refused)?;
        placed = pins::in_netlist(read, &spice).map_err(refused)?;
    }
    let found = readers::points(&spice, &res_ext_text, scale, cards)?;
    let plates = readers::plate_points(&spice, &ext, &res_ext_text, scale, pdk, cards)?;
    let junctions = readers::diode_junctions(&spice, &ext, &res_ext_text, scale, pdk)?;
    if let Some(words) = readers::check_plates(&spice, &plates, &schematic.turned, pdk)? {
        return Err(Stop::Tool(words));
    }
    // A point of each passive's card, its device's corner: the plates', and
    // the resistors' of their own join.
    let mut points: Vec<(String, (i64, i64))> =
        readers::resistor_points(&spice, &ext, &res_ext_text, scale, pdk)?
            .into_iter()
            .chain(plates.iter().map(|(name, point)| (name.clone(), *point)))
            .collect();
    points.sort();
    let passives: Vec<extraction_rust_proto::ledare::extraction::Point> = (points.into_iter())
        .map(
            |(device, (x_nm, y_nm))| extraction_rust_proto::ledare::extraction::Point {
                device,
                x_nm,
                y_nm,
                ..Default::default()
            },
        )
        .collect();
    let points: Vec<(String, i64, i64)> = (found.iter())
        .map(|(name, x, y)| (name.to_string(), *x, *y))
        .collect();
    let names_dir = workdir.join("names");
    let labelled = flattened(gds, &names_dir, true, pdk, schematic.package)?;
    let script = [
        eda::load_top_cell(&labelled).map_err(value_error)?,
        b"extract all\n".to_vec(),
    ]
    .concat();
    run(&script, &names_dir)?;
    let named_ext = names_dir.join(format!("{cell}.ext"));
    if !named_ext.exists() {
        return Err(not_extracted(&names_dir.join("magic.log")));
    }
    let spice = in_netlist_units(&spice, pdk)?;
    // The resistors that Magic left under the least of Ledare's netlists,
    // each one's two nodes joined, after the readers above, which match
    // Magic's names in its own files: the transistors' points and the
    // plates'.
    let (spice, joins) = small_resistors::fold_joined(&spice).map_err(|words| {
        Stop::Tool(format!(
            "magic's netlist of {} has a resistor that the extraction can't take out: {words}",
            named(gds)
        ))
    })?;
    // A point's weight of a node joined into another is that one's.
    let placed = pins::renamed(placed, &joins);
    // The squares of the block's own fill, each a conductor that joins no
    // net, taken out; but the substrate, which only capacitors touch where
    // no pin is on it. Centre coupling on port-less resistive nets first so
    // inter-net and floating-fill couplings both sit at the net's electrical
    // centre before fill elimination runs.
    let kept: HashSet<String> = readers::substrates(&ext).into_iter().collect();
    let (spice, centered) = coupling_center::center(&spice, &kept)?;
    let (spice, taken) = floating::eliminate(&spice, &kept)?;
    let mut problem = None;
    let mut spice = spice;
    let named_text = text(&named_ext)?;
    if readers::check_records(&named_text, &named(&named_ext), &readers::EXT_KINDS, &cells)?
        != ext_scale
    {
        return Err(unlike(&named_ext));
    }
    let mut renaming = HashMap::new();
    let checked =
        named::named_nets_renaming(&spice, &ext, &named_text).and_then(|(renamed, by)| {
            spice = renamed;
            renaming = by;
            match schematic.package {
                Some(package) => {
                    let cards: Vec<_> = spice.cards().collect();
                    net_names::check(&cards, package, &extracted_cells(pdk), &schematic.dummies)
                }
                None => Ok(()),
            }
        });
    match checked {
        Ok(()) => {}
        Err(raised) if raised.class == NAMES_ERROR => {
            problem = Some(raised.words);
        }
        Err(raised) => return Err(Stop::from(raised)),
    }
    let placed = pins::renamed(placed, &renaming);
    let spice = intended(&spice, pdk, &plates, &schematic.turned)?;
    // Each transistor's diffusion, of the flat layout that Magic extracted.
    let flat_path = workdir.join("flat.gds");
    let flat_bytes =
        std::fs::read(&flat_path).map_err(|error| eda::os_raised(&error, &flat_path))?;
    let flat_library = gds::read(&flat_bytes)
        .map_err(|error| Stop::Raised("refused".to_string(), error.to_string()))?;
    let figured = (|| {
        let layers = diffusions::diffusion_layers(pdk)?;
        let shapes = diffusions::shapes(&flat_library, &layers, &flat_path.to_string_lossy())?;
        diffusions::diffusions(&shapes, &found)
    })()
    .map_err(|failure| match failure {
        diffusions::Failure::Tool(words) => Stop::Tool(words),
        diffusions::Failure::Raised(class, words) => Stop::Raised(class, words),
    })?;
    let spice = with_diffusions(&spice, &figured, cards)?;
    let estimated = estimated_squares(&figured, pdk)?;
    let bytes = std::fs::read(gds).map_err(|error| eda::os_raised(&error, gds))?;
    let stated = stated_exclusions(&bytes, pdk)?;
    let squares = u64::try_from(taken.nodes)
        .map_err(|_| Stop::Raised("refused".to_string(), "a count past 64 bits".to_string()))?;
    let pins = pins::recorded(
        &shapes,
        &placed,
        &spice,
        schematic.package,
        problem.is_none(),
        scale,
    )
    .map_err(refused)?;
    Ok(Extracted {
        spice,
        found: Found {
            gds_sha256: gds_hash,
            naming_problem: problem,
            points,
            estimated_squares: estimated,
            own_fill: (squares, stated),
            coupling_center: centered,
        },
        netlist,
        pins,
        junctions,
        passives,
    })
}

/// `spice`, parsed, with each transistor of `figured` given its nrd, nrs,
/// sa and sb, the last two in the netlists' unit of length (`cards`',
/// the simulator's configuration's `length_unit_m`), as its w and l, each
/// to six digits (extraction.py's `_with_diffusions`, which says why).
fn with_diffusions(
    spice: &Spice,
    figured: &[(String, diffusions::Diffusion)],
    cards: &CardFormat,
) -> Result<Spice, Stop> {
    let by_name: HashMap<&str, &diffusions::Diffusion> =
        figured.iter().map(|(name, d)| (name.as_str(), d)).collect();
    let metres = 1e-9 / cards.length_unit_m;
    let g = |value: f64| python_format::format_general(value, 6);
    let mut body = Vec::with_capacity(spice.body.len());
    for item in &spice.body {
        let Item::Card(card) = item else {
            body.push(item.clone());
            continue;
        };
        let Some(d) = by_name.get(Card::name(card)?) else {
            body.push(item.clone());
            continue;
        };
        let mut card = card.clone();
        card.words.extend([
            format!("nrd={}", g(d.nrd)),
            format!("nrs={}", g(d.nrs)),
            format!("sa={}", g(d.sa_nm as f64 * metres)),
            format!("sb={}", g(d.sb_nm as f64 * metres)),
        ]);
        body.push(Item::Card(card));
    }
    Ok(Spice {
        body,
        ..spice.clone()
    })
}

/// How many of `figured` rest on Ledare's estimate, of how many, and the
/// most that it adds to a terminal at the PDK's diffusion sheet
/// resistance, in ohms; None of no transistor.
fn estimated_squares(
    figured: &[(String, diffusions::Diffusion)],
    pdk: &Pdk,
) -> Result<Option<(u64, u64, f64)>, Stop> {
    // The sheet resistance read first, of no transistor too, as Python
    // read it.
    let unset = quantity_rust_proto::ledare::Quantity::default();
    let given = pdk.diffusion_sheet_resistance.as_option().unwrap_or(&unset);
    let rsh = quantity::value_in(given, "ohm/sq").map_err(|error| {
        Stop::Raised(
            "ledare.quantity.quantity.QuantityError".to_string(),
            error.to_string(),
        )
    })?;
    let Some(first) = figured.first() else {
        return Ok(None);
    };
    // Python's `max`: the first where none after is greater.
    let most = (figured[1..].iter()).fold(first.1.beyond, |most, (_, d)| {
        if d.beyond > most { d.beyond } else { most }
    });
    let estimated = figured.iter().filter(|(_, d)| d.estimated).count();
    Ok(Some((estimated as u64, figured.len() as u64, rsh * most)))
}

/// `spice` with the width and the length of each MIM capacitor whose unit
/// stands turned a quarter swapped back to its schematic's (the old turned.py's
/// `intended`, by the crate `turned`): its KeyError where Python raised it.
fn intended(
    spice: &Spice,
    pdk: &Pdk,
    plates: &HashMap<String, (i64, i64)>,
    turned: &[turned::Box4],
) -> Result<Spice, Stop> {
    let mut read: Vec<(usize, &str, &str, Vec<&str>)> = Vec::new();
    for (k, item) in spice.body.iter().enumerate() {
        if let Item::Card(card) = item {
            let words = card.words.iter().map(String::as_str).collect();
            read.push((k, Card::name(card)?, Card::value(card)?, words));
        }
    }
    let cards: Vec<turned::Card<'_>> = (read.iter())
        .map(|(_, name, cell, words)| turned::Card { name, cell, words })
        .collect();
    let points: Vec<(&str, (i64, i64))> = (plates.iter())
        .map(|(name, &point)| (name.as_str(), point))
        .collect();
    let swapped =
        turned::intended(&cards, pdk, &points, turned).map_err(|turned::MissingKey(key)| {
            Stop::Raised("KeyError".to_string(), ledare_literals::quoted(&key))
        })?;
    let Some(swapped) = swapped else {
        return Ok(spice.clone());
    };
    let mut body = spice.body.clone();
    for ((k, ..), words) in read.iter().zip(swapped) {
        if let (Some(words), Item::Card(card)) = (words, &mut body[*k]) {
            card.words = words;
        }
    }
    Ok(Spice {
        body,
        ..spice.clone()
    })
}

/// The dummies that the cells of `cells` report, by module, as
/// reported_dummies.py's `of_library` gave them: of cells of one name,
/// the last's dummies.
#[must_use]
pub fn reported_dummies(cells: &cell_rust_proto::ledare::Library) -> HashMap<String, Vec<Device>> {
    let mut found: BTreeMap<usize, (String, Vec<Device>)> = BTreeMap::new();
    let mut at: HashMap<&str, usize> = HashMap::new();
    for (k, cell) in cells.cells.iter().enumerate() {
        let Some(cell_rust_proto::ledare::cell::Body::Geometry(geometry)) = &cell.body else {
            continue;
        };
        if geometry.dummies.is_empty() {
            continue;
        }
        let place = *at.entry(cell.name.as_str()).or_insert(k);
        found.insert(place, (cell.name.clone(), geometry.dummies.clone()));
    }
    found.into_values().collect()
}
