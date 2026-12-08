// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate `rows_inputs`: the rows' placement's inputs beside the
//! declarations, what a layout's schematic and statements give the
//! placement's request, and the check of the rows' pairs against the
//! schematic's symmetry (proposals/done/procedural_layouts.md, step 2a), which
//! rows/inputs.py calls through `ledare.layout.rows._placement` and a
//! program that places rows without Python links.
//!
//! - [`request`] writes a [`PlaceRequest`] of the declarations, the
//!   schematic's module, the layout's statements and the PDK's rules: the
//!   rows' figures kept at the PDK's least ([`least_rows`]), the devices
//!   whose cuts the rows enclose as matched ([`matched`]), the matched
//!   groups that ask for one current direction ([`current`]) and the nets
//!   that keep single cuts (`statements::single_nets`), each sorted as
//!   Python's request sorted them.
//! - [`check_pairs`] compares the rows' mirror images, which the rows'
//!   crate gives (`mirroring::images`, `resistor_images`,
//!   `instance_images`), and the capacitors of the rows that a frame's
//!   symmetry statement makes each other's images (`DeclaredFrame.images`),
//!   with the
//!   schematic's symmetric and mirrored pairs (`circuit::symmetry`), in
//!   rows/inputs.py's words, each problem of a row after its source.
//! - [`frames_mirroring_pairs`] names the frames whose rows mirror a pair of
//!   the schematic's about their own axis, which the drawing program's
//!   strips mirror left to right (proposals/frame_fill.md).
//!
//! A crate of its own beside the rows' crate, as inputs.py is beside
//! native.py, so that the rows' crate keeps no dependency on the circuit's
//! library or the statements'.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use buffa::MessageField;
use circuit::modules::Modules;
use circuit::symmetry::{self, Choices, Map};
use circuit::{Missing, intents};
use circuit_rust_proto::ledare::{
    Module, Package, PdkCapacitor, PdkResistor, device, match_group, module,
};
use ledare_literals::quoted;
use part_rust_proto::ledare::stick::{self as message_part, Part};
use pdk_rust_proto::ledare::Pdk;
use placement_rust_proto::ledare::rows::{self as message, Declarations, PlaceRequest};
use rows::declarations::{
    CellRow, EMPTY_PLACE, Resistors, instance_images, located, resistor_images, resistors_repr,
    unit_places_all, unit_sides,
};
use rows::messages::native_of;
use rows::mirroring;
use rows::native::Native;
use statements::{Relaxed, Stated};

/// The rows' figures that `statements` keep at the PDK's least
/// (`least_spaces` of "poly" or "diff"), the block's own (`least_rows`):
/// every layer of each such statement.
pub fn least_rows(statements: &[Stated]) -> BTreeSet<String> {
    statements
        .iter()
        .filter_map(|s| match s {
            Stated::Relaxation(r)
                if r.kind == Relaxed::LeastSpaces
                    && r.layers.iter().any(|l| l == "poly" || l == "diff") =>
            {
                Some(r.layers.iter().cloned())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

/// The matched devices of `module` whose cuts `statements` keep at their
/// layers' own least enclosures (`no_matched_enclosures`; `declined_cuts`):
/// each that a statement names, or every matched device where one names
/// none.
fn declined_cuts<'a>(module: &'a Module, statements: &'a [Stated]) -> BTreeSet<&'a str> {
    let declined: Vec<&statements::NoMatchedEnclosures> = statements
        .iter()
        .filter_map(|s| match s {
            Stated::NoMatchedEnclosures(n) => Some(n),
            _ => None,
        })
        .collect();
    if declined.iter().any(|s| s.devices.is_empty()) {
        return intents::matched_members(module);
    }
    declined
        .iter()
        .flat_map(|s| s.devices.iter().map(String::as_str))
        .collect()
}

/// The devices of `module`, by name, whose cuts the rows and the resistors
/// enclose as the PDK asks for a matched device's (`matched`): those in
/// any of its matched groups and those that carry a net that it states
/// resistance-critical (`intents::enclosed_as_matched`), but those that
/// `statements` keep at their layers' own least enclosures.
pub fn matched(module: &Module, statements: &[Stated]) -> BTreeSet<String> {
    let declined = declined_cuts(module, statements);
    intents::enclosed_as_matched(module)
        .into_iter()
        .filter(|d| !declined.contains(d))
        .map(str::to_string)
        .collect()
}

/// The matched groups of `module` that ask for the same current direction,
/// by their members, in the order of its intents (`current`), whose rows
/// the planning turns for it where turning them can (rows/planning.rs's
/// `plan`).
pub fn current(module: &Module) -> Vec<BTreeSet<String>> {
    intents::asking(module, match_group::Geometry::CURRENT_DIRECTION)
        .into_iter()
        .map(|members| members.into_iter().map(str::to_string).collect())
        .collect()
}

/// The request that places `declarations` of `module`'s devices on
/// `rules`, the PDK's descriptor, with the layout's `statements` as they
/// stand: [`least_rows`], [`matched`], [`current`], the nets that keep
/// single cuts and the names that statements of single cuts name
/// ([`single_at`]), each sorted, a group's members too. No legacy rail widths,
/// nor gaps that a lowering found, which no derivation gives.
pub fn request(
    rules: &Pdk,
    declarations: &Declarations,
    module: &Module,
    statements: &[Stated],
) -> PlaceRequest {
    PlaceRequest {
        rules: MessageField::some(rules.clone()),
        least_rows: least_rows(statements).into_iter().collect(),
        declarations: MessageField::some(declarations.clone()),
        circuit: MessageField::some(module.clone()),
        matched: matched(module, statements).into_iter().collect(),
        current: current(module)
            .into_iter()
            .map(|members| message::Members {
                members: members.into_iter().collect(),
                ..Default::default()
            })
            .collect(),
        single: statements::single_nets(statements).into_iter().collect(),
        single_at: single_at(statements).into_iter().collect(),
        ..Default::default()
    }
}

/// Every name that `statements`' statements of single cuts name (`at`),
/// sorted: the routing's vias and the rows' heads by their pins, of which
/// the rows draw their own heads with one cut (`PlaceRequest.single_at`).
pub fn single_at(statements: &[Stated]) -> BTreeSet<String> {
    statements::single_vias(statements)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// Of each capacitor of `module` that a drawing and the subcells that its
/// rows of cells place draw in part, in rows of capacitor units, the units
/// that the drawing's own rows are to draw (`PlaceRequest.units`), sorted by
/// device: its part's count of it, `part`, a subcell's own drawing's, or the
/// multiplier of the block's own layout, None, less what the parts of
/// `subcells` count of it, a part's units, or every unit of one that a part
/// names whole. Of the capacitors that `part` or a part of `subcells` counts
/// alone (`Part.units`): one that none counts, the drawing's rows hold
/// whole, as before subcells drew in part.
pub fn own_units(
    module: &Module,
    part: Option<&Part>,
    subcells: &[message::Subcell],
) -> Vec<message_part::Units> {
    let capacitors: BTreeMap<&str, i64> = match &module.body {
        Some(module::Body::Netlist(netlist)) => (netlist.devices.iter())
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkCapacitor(c)) => {
                    Some((d.name.as_str(), i64::from(c.multiplier)))
                }
                _ => None,
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    let parts: Vec<&Part> = subcells.iter().filter_map(|s| s.part.as_option()).collect();
    // What a part counts of `device`: its units, every one where it names
    // it whole, or none.
    let counted = |part: &Part, device: &str, multiplier: i64| -> i64 {
        match part.units.iter().find(|u| u.device == device) {
            Some(units) => units.count,
            None if part.devices.iter().any(|d| d == device) => multiplier,
            None => 0,
        }
    };
    let named: BTreeSet<&str> = (part.into_iter().chain(parts.iter().copied()))
        .flat_map(|p| p.units.iter().map(|u| u.device.as_str()))
        .collect();
    let mut found = Vec::new();
    for device in named {
        let Some(&multiplier) = capacitors.get(device) else {
            continue;
        };
        let subtree = part.map_or(multiplier, |p| counted(p, device, multiplier));
        let callees: i64 = parts.iter().map(|p| counted(p, device, multiplier)).sum();
        found.push(message_part::Units {
            device: device.to_string(),
            count: subtree.saturating_sub(callees),
            ..Default::default()
        });
    }
    found
}

/// The modules of `package` that `module`'s instances name, and those that
/// theirs name in turn, each once, sorted by name: what a request carries
/// of the blocks that rows of cells place (`PlaceRequest.modules`). A
/// module that the package lacks is none of them; the placement refuses a
/// row of cells that needs it.
pub fn modules(package: &Package, module: &Module) -> Vec<Module> {
    let by_name: BTreeMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let named = |m: &Module| -> Vec<String> {
        match &m.body {
            Some(module::Body::Netlist(netlist)) => {
                netlist.instances.iter().map(|i| i.module.clone()).collect()
            }
            _ => Vec::new(),
        }
    };
    let mut found: BTreeMap<String, Module> = BTreeMap::new();
    let mut next = named(module);
    while let Some(name) = next.pop() {
        if found.contains_key(&name) {
            continue;
        }
        if let Some(m) = by_name.get(name.as_str()) {
            next.extend(named(m));
            found.insert(name, (*m).clone());
        }
    }
    found.into_values().collect()
}

/// Why the rows' pairs can't be checked, or what is wrong with them: each
/// the error that the old rows/inputs.py's `check_pairs` raised.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// A `RowsError`, in its words: the rows' pairs against the
    /// schematic's, or a mirrored row's halves of different lengths.
    Rows(String),
    /// The circuit's symmetry's own: its pairs that are no pairs, or a
    /// part that the package lacks, as `circuit::symmetry` fails.
    Circuit(symmetry::Failure),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Rows(words) => f.write_str(words),
            Failure::Circuit(failure) => write!(f, "{failure}"),
        }
    }
}

impl std::error::Error for Failure {}

impl From<symmetry::Failure> for Failure {
    fn from(failure: symmetry::Failure) -> Self {
        Failure::Circuit(failure)
    }
}

/// A pair of names, `(a, b)`.
type Pair = (String, String);

/// A symmetry that the rows' pairs are in: the pairs that the rows mirror
/// and the schematic doesn't declare symmetric, and those of the parts
/// drawn elsewhere that it needs.
type Undeclared = (Vec<Pair>, Vec<Pair>);

/// What the rows mirror: each device in a mirrored row, its image (itself
/// on the axis) and the number of the first row that mirrors it, of
/// `listed`.
type Pictured = BTreeMap<String, (String, usize)>;

/// The capacitors that the frames' symmetry statements picture, each with
/// its image and the number of its first row, of `listed`
/// ([`capacitor_images`]).
type StatementPairs = Vec<(String, String, usize)>;

/// Problems of rows, each the number of a row, of `listed`, and what is
/// wrong after it.
type RowProblems = Vec<(usize, String)>;

/// Checks that rows with an axis mirror each of the symmetric and mirrored
/// pairs of `module`, a schematic's module in `package`, that they draw,
/// and put on the axis no device that is in one; and that the schematic
/// declares each pair of transistors, of resistors and of instances that
/// they mirror, so
/// that their parasitics are checked as far as the circuit allows
/// (the old rows/inputs.py's `check_pairs`). Pairs that are a symmetry of the
/// circuit, with the pairs of other parts that it needs, must be symmetric
/// pairs; others, such as a current mirror's, whose diode is on one side,
/// and which the layout mirrors only to match them, mirrored pairs.
///
/// The rows are `declarations`' of every frame, each mirrored about its
/// frame's axis, as placed: an item that is no declaration, which the
/// placement refuses first, is none of them. They are numbered as the
/// Python numbered them, the rows of transistors and taps first, then the
/// passive rows and the rows of cells, in the frames' order; a problem of
/// a row stands after its source and its code. Where no row has an axis of
/// its own, rows of transistors aren't checked, as a common centroid row is
/// symmetric another way; but a device or an instance that the schematic
/// pairs, in a passive row or a row of cells without an axis, is refused
/// whatever the other rows, as such a row names each once and so one
/// without an axis mirrors no pair, unless it is a capacitor whose row a
/// symmetry statement of its frame makes another's image
/// ([`capacitor_images`]): those pictured so are held to the schematic's
/// pairs as a mirrored row's are, and their plates to the circuit's
/// symmetry ([`plates`]), but they switch on no check of the rows of
/// transistors. A mirrored row of cells mirrors each
/// instance to the one at its mirrored place, as a row of resistors does
/// (decisions/rows.md, "A row's axis mirrors the schematic's pairs.").
pub fn check_pairs(
    package: &Package,
    module: &Module,
    declarations: &Declarations,
) -> Result<(), Failure> {
    check_pairs_among(package, module, declarations, &[])
}

/// [`check_pairs`] of rows among which rows of cells place `subcells`, the
/// subcells of the layout's own stick diagram (rows/placement.proto,
/// `Subcell`), each by its part's name: a subcell is transparent, so that
/// its row draws the devices and the instances that its part owns, each its
/// own mirror image but those that the schematic pairs or mirrors with
/// another that it owns, which its own rows mirror about its axis where its
/// part has one, a real one, at its x = 0, on which it stands on its row's
/// (`instances::Subcell`). A subcell that owns a device of a pair and has no
/// axis is refused, as a row without one is, whatever the subcell's own
/// rows' check found of rows without one, which checks no common centroid
/// row; and the rest is checked against the whole circuit, as a subcell's
/// own rows are, its part being a cut of the circuit, not a circuit.
pub fn check_pairs_among(
    package: &Package,
    module: &Module,
    declarations: &Declarations,
    subcells: &[message::Subcell],
) -> Result<(), Failure> {
    check_pairs_for(package, module, declarations, subcells, false)
}

/// [`check_pairs_among`], with `in_subcell` stating whether these rows are
/// a subcell's own layout rather than the block's: a subcell can't pair
/// two different rows of capacitors top to bottom (`images` in a script,
/// or a stick frame's `mirror_y`/`half_turn`), so its missing-pair
/// message doesn't suggest doing so there.
pub fn check_pairs_for(
    package: &Package,
    module: &Module,
    declarations: &Declarations,
    subcells: &[message::Subcell],
    in_subcell: bool,
) -> Result<(), Failure> {
    let parts: BTreeMap<&str, &Part> = subcells
        .iter()
        .filter_map(|s| s.part.as_option())
        .map(|p| (p.name.as_str(), p))
        .collect();
    let frames: Vec<&message::DeclaredFrame> = declarations
        .frames
        .iter()
        .filter(|frame| !frame.other)
        .collect();
    let framed_rows: Vec<(usize, Native)> = frames
        .iter()
        .enumerate()
        .flat_map(|(frame_index, frame)| {
            frame
                .rows
                .iter()
                .map(move |row| (frame_index, native_of(row)))
        })
        .collect();
    let rows: Vec<Native> = framed_rows.iter().map(|(_, row)| row.clone()).collect();
    let cells_with_frame: Vec<(usize, CellRow)> = framed_rows
        .iter()
        .filter_map(|(frame_index, row)| match row {
            Native::Cell(cell) => Some((*frame_index, cell.clone())),
            _ => None,
        })
        .collect();
    let cells: Vec<CellRow> = cells_with_frame
        .iter()
        .map(|(_, cell)| cell.clone())
        .collect();
    // The rows that name each device or instance once, passive rows and
    // rows of cells, whose pairs are refused in a row without an axis
    // whatever the other rows.
    let passive_with_frame: Vec<(usize, &Native)> = framed_rows
        .iter()
        .filter(|(_, row)| {
            matches!(
                row,
                Native::Resistors(_)
                    | Native::Capacitors(_)
                    | Native::CapacitorUnits(_)
                    | Native::Diodes(_)
                    | Native::Instances(_)
            )
        })
        .map(|(frame_index, row)| (*frame_index, row))
        .collect();
    let passive: Vec<&Native> = passive_with_frame.iter().map(|(_, row)| *row).collect();
    let listed: Vec<Native> = cells
        .iter()
        .cloned()
        .map(Native::Cell)
        .chain(passive.iter().map(|row| (*row).clone()))
        .collect();
    let frame_of_listed: Vec<usize> = cells_with_frame
        .iter()
        .map(|(frame_index, _)| *frame_index)
        .chain(
            passive_with_frame
                .iter()
                .map(|(frame_index, _)| *frame_index),
        )
        .collect();
    // Each device in a mirrored row of `cells`, its image under the axis
    // (itself on the axis) and the number of the first row that mirrors
    // it, as a dict of the crate's images holds them; halves of different
    // lengths a RowsError, after the row's source.
    let mut pictured: Pictured = mirroring::images(&cells)
        .map_err(Failure::Rows)?
        .into_iter()
        .collect();
    for (k, row) in passive.iter().enumerate() {
        let images = match row {
            Native::Resistors(resistors) => resistor_images(resistors),
            Native::Instances(instances) => instance_images(instances)
                .into_iter()
                .filter(|(name, _)| !parts.contains_key(name.as_str()))
                .collect(),
            _ => Vec::new(),
        };
        for (device, image) in images {
            pictured.entry(device).or_insert((image, cells.len() + k));
        }
    }
    // A subcell with an axis mirrors each pair of what it owns about it,
    // its own rows' check having held them to the schematic's, where it
    // stands alone in its row, on the row's axis: one among other cells is
    // refused, as the placement refuses it, and so is one that draws a
    // member of a pair, whose place against the block's axis its row keeps
    // (`instances::Subcell::alone`). Any other stands among a row's cells.
    // Of a pair that it draws in part, some units of a member, it mirrors
    // those that its part states it pictures (`Part.pictured`), which every
    // drawing that draws units of a member does ([`unpictured`]). Its
    // credits join the drawing's own images after its rows' capacitors',
    // so that a member that the drawing's own rows picture is held to the
    // schematic's pair as they picture it, which a tile's credit doesn't
    // answer for: a row `C1 C3 | C2 C4` beside tiles of C1 and C2 and of
    // C3 and C4 pictures the wrong members.
    let mut credits: Vec<(String, (String, usize))> = Vec::new();
    let mut top_to_bottom_credits: Vec<(String, (String, usize))> = Vec::new();
    if !parts.is_empty() {
        let pairs = symmetry::pairs(module)?;
        let mirrors = symmetry::mirrored(module)?;
        let alone = |part: &&Part| {
            part.axis || (pairs.iter().chain(&mirrors)).any(|(a, b)| owns(part, a) || owns(part, b))
        };
        for (k, row) in passive.iter().enumerate() {
            let Native::Instances(instances) = row else {
                continue;
            };
            let names = instances.names();
            if names.len() > 1
                && let Some(name) = names
                    .iter()
                    .find(|n| parts.get(n.as_str()).is_some_and(alone))
            {
                let listed = &Native::Instances(instances.clone());
                return Err(Failure::Rows(located(
                    &listed.source().map(str::to_string),
                    &format!(
                        "{}: the subcell {name} {}",
                        listed.code(),
                        rows::instances::ALONE
                    ),
                )));
            }
            for name in names {
                let Some(part) = parts.get(name.as_str()) else {
                    continue;
                };
                let is_t2b_pair = |a: &str, b: &str| {
                    part.top_to_bottom_devices.iter().any(|d| d == a)
                        && part.top_to_bottom_devices.iter().any(|d| d == b)
                };
                let is_l2r_pair = |a: &str, b: &str| {
                    if !part.axis || !pictures(part, a, b) {
                        return false;
                    }
                    if !part.left_to_right_devices.is_empty() {
                        part.left_to_right_devices.iter().any(|d| d == a)
                            && part.left_to_right_devices.iter().any(|d| d == b)
                    } else {
                        // Backwards-compatible fallback for hand-built Part
                        // fixtures in unit tests that set `axis: true` without
                        // `left_to_right_devices`: skip pairs exclusively in
                        // `top_to_bottom_devices`.
                        !is_t2b_pair(a, b)
                    }
                };
                for (a, b) in pairs.iter().chain(&mirrors) {
                    if is_l2r_pair(a, b) {
                        credits.push((a.clone(), (b.clone(), cells.len() + k)));
                    } else if !in_part(part, a) && !in_part(part, b) && is_t2b_pair(a, b) {
                        // Top-to-bottom-only pairs are added after `let axis`,
                        // so a top-to-bottom subcell never switches on the
                        // parent's `|` check; partial-unit pairs split across
                        // subcells keep `Part.pictured` / `|`.
                        top_to_bottom_credits.push((a.clone(), (b.clone(), cells.len() + k)));
                    }
                }
            }
        }
    }
    // Whether a row with an axis of its own pictures a pair: rows of
    // transistors are held to the schematic's pairs only then, and the
    // pairs that a symmetry statement or a top-to-bottom-only subcell
    // pictures don't switch them on (decisions/rows.md, "A row's axis
    // mirrors the schematic's pairs.").
    let axis = !pictured.is_empty()
        || !credits.is_empty()
        || passive
            .iter()
            .any(|row| matches!(row, Native::CapacitorUnits(u) if u.right.is_some()));
    if pictured.is_empty()
        && credits.is_empty()
        && top_to_bottom_credits.is_empty()
        && passive.is_empty()
        && frames.iter().all(|frame| frame.images.is_empty())
    {
        return Ok(());
    }
    let mirrors = "the rows mirror";
    // `text` about row `k`, after where it was declared.
    let at = |k: usize, text: &str| -> String {
        let row = &listed[k];
        located(
            &row.source().map(str::to_string),
            &format!("{}: {text}", row.code()),
        )
    };
    // Where a subcell draws units of a pair's member, every contribution
    // pictures the pair about the one axis, which a row's pictured partner
    // no longer stands for.
    if !parts.is_empty() {
        let (pairs, mirrors) = (symmetry::pairs(module)?, symmetry::mirrored(module)?);
        let kinds = [(&pairs, "pairs"), (&mirrors, "mirrors")];
        let imaged = imaged_rows(&frames, &rows, cells.len());
        let problems: Vec<String> =
            unpictured(&kinds, &parts, &passive, &listed, cells.len(), &imaged)
                .into_iter()
                .map(|(k, text)| at(k, &text))
                .collect();
        if !problems.is_empty() {
            return Err(Failure::Rows(problems.join("; ")));
        }
    }
    // The capacitors pictured by mirrored rows of capacitor units and by
    // frames' symmetry statements, checked together so that every unit of a
    // capacitor has units of one capacitor as its images across every row
    // that draws it, each with its image and the number of its row.
    let stated = match capacitor_images(&frames, &rows, &listed, cells.len()) {
        Ok(stated) => stated,
        Err(conflicts) => {
            let words: Vec<String> = conflicts.iter().map(|(k, text)| at(*k, text)).collect();
            return Err(Failure::Rows(words.join("; ")));
        }
    };
    for (device, image, k) in &stated {
        pictured
            .entry(device.clone())
            .or_insert((image.clone(), *k));
    }
    // The resistors pictured top to bottom by frames' symmetry statements
    // (`DeclaredFrame.images`), added after `axis` so they don't switch on
    // the `|` pairs check for transistor rows.
    let (resistor_stated, resistor_row_pairs) =
        match statement_resistor_images(&frames, &rows, &listed, cells.len()) {
            Ok(found) => found,
            Err(conflicts) => {
                let words: Vec<String> = conflicts.iter().map(|(k, text)| at(*k, text)).collect();
                return Err(Failure::Rows(words.join("; ")));
            }
        };
    for (device, image, k) in &resistor_stated {
        pictured
            .entry(device.clone())
            .or_insert((image.clone(), *k));
    }
    // The transistors pictured top to bottom by a subcell's whole-frame
    // `mirror_y` (`DeclaredFrame.images`), added after `axis` so they don't
    // switch on the `|` check when alone, yet still satisfy the check when
    // another row of the subcell has a `|` axis.
    let transistor_stated = match statement_transistor_images(&frames, &rows, &listed, cells.len())
    {
        Ok(found) => found,
        Err(conflicts) => {
            let words: Vec<String> = conflicts.iter().map(|(k, text)| at(*k, text)).collect();
            return Err(Failure::Rows(words.join("; ")));
        }
    };
    for (device, image, k) in &transistor_stated {
        pictured
            .entry(device.clone())
            .or_insert((image.clone(), *k));
    }
    for (device, credit) in credits.into_iter().chain(top_to_bottom_credits) {
        pictured.entry(device).or_insert(credit);
    }
    let declared = symmetry::pairs(module)?;
    let mirrored_pairs = symmetry::mirrored(module)?;
    let kinds = [(&declared, "pairs"), (&mirrored_pairs, "mirrors")];
    let mut problems: Vec<String> = Vec::new();
    for (device, (image, k)) in &pictured {
        for (pairs, verb) in kinds {
            let Some(paired) = pairs.get(device) else {
                continue;
            };
            if paired == image {
                continue;
            }
            let place = if image == device {
                "on the axis".to_string()
            } else {
                format!("mirrored to {image}")
            };
            problems.push(at(
                *k,
                &format!("{device} is {place}, but the schematic {verb} it with {paired}"),
            ));
        }
    }
    // Each device drawn, and the first row it is in: where no row has an
    // axis, the passive rows' only. Also record which rows and frames draw
    // each device so missing-pair hints only suggest remedies the host allows.
    let mut drawn: BTreeMap<String, usize> = BTreeMap::new();
    let mut drawn_rows: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    let mut drawn_frames: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
    for (k, row) in listed.iter().enumerate() {
        let names: Vec<String> = match row {
            Native::Cell(CellRow::Transistors(t)) if axis => t.names().cloned().collect(),
            Native::Resistors(r) => r.names(),
            Native::Capacitors(c) => c.names.clone(),
            Native::CapacitorUnits(u) => u.names(),
            Native::Diodes(d) => d.names.clone(),
            Native::Instances(i) => i
                .names()
                .into_iter()
                .flat_map(|name| match parts.get(name.as_str()) {
                    Some(part) => part
                        .devices
                        .iter()
                        .chain(&part.instances)
                        .cloned()
                        .collect(),
                    None => vec![name],
                })
                .collect(),
            _ => Vec::new(),
        };
        for name in names {
            drawn.entry(name.clone()).or_insert(k);
            drawn_rows.entry(name.clone()).or_default().insert(k);
            drawn_frames
                .entry(name)
                .or_default()
                .insert(frame_of_listed[k]);
        }
    }
    for (device, &k) in &drawn {
        for (pairs, verb) in kinds {
            let Some(paired) = pairs.get(device) else {
                continue;
            };
            if pictured.contains_key(device) {
                continue;
            }
            let owner = parts.values().find(|p| owns(p, device));
            let different_frames = drawn_frames.get(paired).is_some_and(|other_frames| {
                let own_frames = &drawn_frames[device];
                own_frames.len() > 1 || other_frames.len() > 1 || own_frames != other_frames
            });
            let same_row_only = drawn_rows.get(paired).is_some_and(|other_rows| {
                let own_rows = &drawn_rows[device];
                own_rows.len() == 1 && own_rows == other_rows
            });
            // The partner drawn in no row of the layout, which no advice to
            // pair two rows fits: there is one row.
            let undrawn = !drawn.contains_key(paired);
            let why = if let Some(part) = owner {
                if !owns(part, paired) {
                    if part.axis || part.top_to_bottom_devices.iter().any(|d| d == device) {
                        format!(
                            "{device} is in the subcell {}, and {paired} isn't",
                            part.name
                        )
                    } else {
                        format!(
                            "{device} is in the subcell {}, which has no axis",
                            part.name
                        )
                    }
                } else if part.top_to_bottom {
                    format!(
                        "{device} and {paired} are in the subcell {}, whose `top_to_bottom` \
                         mirrors its fill without picturing {device} and {paired} as images: give \
                         `{}` a vertical axis (`|`) or a checked top-to-bottom pairing of \
                         {device} and {paired} (in a stick diagram, a whole-frame `mirror_y` \
                         pairing their rows and contacts; in a script, `images` for passive rows)",
                        part.name, part.name
                    )
                } else {
                    format!(
                        "{device} is in the subcell {}, which has no axis",
                        part.name
                    )
                }
            } else if undrawn && matches!(listed[k], Native::Capacitors(_)) {
                if in_subcell {
                    format!(
                        "{paired} isn't drawn in the layout, and a row of a capacitor has no \
                         axis: draw {paired} first, in a row of this subcell's one frame paired \
                         top to bottom (in a stick diagram, a whole-frame mirror_y without \
                         within; in a script, `top_to_bottom()` before single-frame \
                         `place_rows(..., images = ...)`)"
                    )
                } else {
                    format!(
                        "{paired} isn't drawn in the layout, and a row of a capacitor has no \
                         axis: draw {paired} first, in a row of this frame that the frame makes \
                         this row's image (in a stick diagram, a mirror_y, or a half_turn \
                         without about, of the frame whose band order pairs the two rows; in a \
                         script, `images` on `frame` or single-frame `place_rows`)"
                    )
                }
            } else if undrawn && matches!(listed[k], Native::CapacitorUnits(_)) {
                if in_subcell {
                    format!(
                        "{paired} isn't drawn in the layout: draw it first, in this row with an \
                         axis (`|`), its units opposite {device}'s, or in a second row paired \
                         top to bottom in this subcell's one frame (a whole-frame mirror_y in a \
                         diagram, or `top_to_bottom()` before single-frame `place_rows(..., \
                         images = ...)` in a script)"
                    )
                } else {
                    format!(
                        "{paired} isn't drawn in the layout: draw it first, in this row with an \
                         axis (`|`), its units opposite {device}'s, or in a row of this frame \
                         that the frame makes this row's image (`images` on `frame` or \
                         single-frame `place_rows`)"
                    )
                }
            } else if matches!(listed[k], Native::Capacitors(_)) {
                if in_subcell {
                    if different_frames {
                        format!(
                            "{device} and {paired} stand in different frames: a row of a \
                             capacitor has no axis, and a subcell pairs two capacitor rows top to \
                             bottom only within one frame (in a stick diagram, a whole-frame \
                             mirror_y without within; in a script, `top_to_bottom()` before \
                             single-frame `place_rows(..., images = ...)`), or draw {device} and \
                             {paired} in one frame of the block's own layout"
                        )
                    } else {
                        format!(
                            "nothing makes their rows each other's images: a row of a capacitor \
                             has no axis, so pair the two rows top to bottom in this subcell's \
                             one frame (in a stick diagram, a whole-frame mirror_y without \
                             within; in a script, `top_to_bottom()` before single-frame \
                             `place_rows(..., images = ...)`), or draw {device} and {paired} in \
                             one frame of the block's own layout"
                        )
                    }
                } else if different_frames {
                    format!(
                        "{device} and {paired} stand in different frames: a row of a capacitor \
                         has no axis, and row images pair two different rows within one frame; \
                         put the rows that draw {device} and {paired} in one frame and make them \
                         each other's images there (in a stick diagram, a mirror_y, or a \
                         half_turn without about, of the frame whose band order pairs the two \
                         rows; in a script, `images` on `frame` or single-frame `place_rows`)"
                    )
                } else {
                    format!(
                        "nothing makes their rows each other's images: a row of a capacitor has \
                         no axis, so its frame must make its row the image of the row that draws \
                         {paired} (in a stick diagram, a mirror_y, or a half_turn without about, \
                         of the frame whose band order pairs the two rows; in a script, `images` \
                         on `frame` or single-frame `place_rows`)"
                    )
                }
            } else if matches!(listed[k], Native::CapacitorUnits(_)) {
                if in_subcell {
                    if different_frames {
                        format!(
                            "{device} and {paired} stand in different frames: put {device} and \
                             {paired} in one row with an axis (`|`), their units opposite each \
                             other, or draw them in two rows of one frame of a top-to-bottom \
                             subcell (a whole-frame mirror_y in a diagram, or `top_to_bottom()` \
                             before single-frame `place_rows(..., images = ...)` in a script)"
                        )
                    } else {
                        format!(
                            "{device} is in no row with an axis, and nothing makes its row \
                             another's image: put {device} and {paired} in one row with an axis \
                             (`|`), their units opposite each other, or pair their two rows top \
                             to bottom in this subcell's one frame (a whole-frame mirror_y in a \
                             diagram, or `top_to_bottom()` before single-frame `place_rows(..., \
                             images = ...)` in a script)"
                        )
                    }
                } else if different_frames {
                    format!(
                        "{device} and {paired} stand in different frames: put {device} and \
                         {paired} in one row with an axis (`|`), their units opposite each other, \
                         or put their rows in one frame and pair those two different rows with \
                         `images` on `frame` or single-frame `place_rows`"
                    )
                } else if same_row_only {
                    format!(
                        "{device} is in no row with an axis, and nothing makes its row another's \
                         image: put {device} and {paired} in one row with an axis (`|`), their \
                         units opposite each other, or draw them in two different rows in one \
                         frame and pair those rows with `images` on `frame` or single-frame \
                         `place_rows`"
                    )
                } else {
                    format!(
                        "{device} is in no row with an axis, and nothing makes its row another's \
                         image: put {device} and {paired} in one row with an axis (`|`), their \
                         units opposite each other, or have their frame make those two different \
                         rows each other's images (`images` on `frame` or single-frame \
                         `place_rows`)"
                    )
                }
            } else if matches!(listed[k], Native::Resistors(_)) {
                if in_subcell {
                    if undrawn {
                        format!(
                            "{paired} isn't drawn in the layout: draw it first, in this row with \
                             an axis (`|`), or in a second resistor row with the opposite `tap` \
                             side paired top to bottom in this subcell's one frame (a \
                             whole-frame mirror_y in a diagram, or `top_to_bottom()` before \
                             single-frame `place_rows(..., images = ...)` in a script)"
                        )
                    } else if different_frames {
                        format!(
                            "{device} and {paired} stand in different frames: put {device} and \
                             {paired} in one row with an axis (`|`) in one frame, or in two rows \
                             with opposite `tap` sides in one frame of a top-to-bottom subcell \
                             (a whole-frame mirror_y in a diagram, or `top_to_bottom()` before \
                             single-frame `place_rows(..., images = ...)` in a script)"
                        )
                    } else {
                        format!(
                            "{device} is in no row with an axis, and nothing makes its row \
                             another's image: put {device} and {paired} in one row with an axis \
                             (`|`), or pair their two rows with opposite `tap` sides top to \
                             bottom in this subcell's one frame (a whole-frame mirror_y in a \
                             diagram, or `top_to_bottom()` before single-frame `place_rows(..., \
                             images = ...)` in a script)"
                        )
                    }
                } else if undrawn {
                    format!(
                        "{paired} isn't drawn in the layout: draw it first, in this row with an \
                         axis (`|`), or in a second resistor row of this frame with the opposite \
                         `tap` side made this row's image (in a stick diagram, a mirror_y, or a \
                         half_turn without about; in a script, `images` on `frame` or \
                         single-frame `place_rows`)"
                    )
                } else if different_frames {
                    format!(
                        "{device} and {paired} stand in different frames: put {device} and \
                         {paired} in one row with an axis (`|`), or in two rows of one frame \
                         with opposite `tap` sides made each other's images"
                    )
                } else if same_row_only {
                    format!(
                        "{device} is in no row with an axis, and nothing makes its row another's \
                         image: put {device} and {paired} opposite each other about an axis \
                         (`|`), or in two rows of one frame with opposite `tap` sides made each \
                         other's images"
                    )
                } else {
                    format!(
                        "{device} is in no row with an axis, and nothing makes its row another's \
                         image: put {device} and {paired} in one row with an axis (`|`), or make \
                         their rows each other's images with opposite `tap` sides (in a stick \
                         diagram, a mirror_y, or a half_turn without about; in a script, `images` \
                         on `frame` or single-frame `place_rows`)"
                    )
                }
            } else if matches!(listed[k], Native::Diodes(_)) {
                "a row of a diode has no axis, so it mirrors no pair".to_string()
            } else {
                format!("{device} is in no row with an axis")
            };
            problems.push(at(
                k,
                &format!("the schematic {verb} {device} with {paired}, but {why}"),
            ));
        }
    }
    if !problems.is_empty() {
        return Err(Failure::Rows(problems.join("; ")));
    }
    if pictured.is_empty() {
        return Ok(());
    }
    let modules = Modules::of(package);
    let resistor_rows: Vec<&Resistors> = passive
        .iter()
        .filter_map(|row| match row {
            Native::Resistors(r) => Some(r),
            _ => None,
        })
        .collect();
    problems.extend(turned(
        &modules,
        module,
        &resistor_rows,
        &resistor_row_pairs,
        &listed,
        &declared,
        &mirrored_pairs,
    )?);
    problems.extend(plates(
        &modules,
        module,
        &stated,
        &declared,
        &mirrored_pairs,
        &at,
    )?);
    if !problems.is_empty() {
        return Err(Failure::Rows(problems.join("; ")));
    }
    // Each pair that the rows mirror but the schematic doesn't declare
    // symmetric, mirrored or not, is tried in turn: the first symmetry
    // found is to be declared, and the pairs in none mirrored.
    let mut symmetric: Option<Undeclared> = None;
    let mut unmatched: Vec<Pair> = Vec::new();
    let candidates: Vec<Pair> = pictured
        .iter()
        .filter(|(device, (image, _))| *device < image && !declared.contains_key(*device))
        .map(|(device, (image, _))| (device.clone(), image.clone()))
        .collect();
    for pair in candidates {
        if symmetric
            .as_ref()
            .is_some_and(|(mirrored, _)| mirrored.contains(&pair))
        {
            continue;
        }
        let found = undeclared_symmetry(
            &modules,
            &module.name,
            &pair,
            &declared,
            &mirrored_pairs,
            &pictured,
            &drawn,
        )?;
        match found {
            None => {
                if !mirrored_pairs.contains_key(&pair.0) {
                    unmatched.push(pair);
                }
            }
            Some(found) => {
                if symmetric.is_none() {
                    symmetric = Some(found);
                }
            }
        }
    }
    let named = |pairs: &[Pair]| -> String {
        pairs
            .iter()
            .map(|(a, b)| format!("({a}, {b})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    if let Some((mirrored, others)) = &symmetric {
        let with = if others.is_empty() {
            String::new()
        } else {
            format!("with {} ", named(others))
        };
        let instead = mirrored
            .iter()
            .chain(others)
            .any(|(a, _)| mirrored_pairs.contains_key(a));
        problems.push(format!(
            "{mirrors} {}, which {with}is a symmetry of the circuit: declare them as symmetric \
             pairs in the schematic{}; add ParasiticSymmetry() to require equal parasitics",
            named(mirrored),
            if instead {
                ", not as mirrored ones"
            } else {
                ""
            }
        ));
    }
    if !unmatched.is_empty() {
        problems.push(format!(
            "{mirrors} {}, which the schematic neither pairs nor mirrors, and which are no \
             symmetry of the circuit: declare them as mirrored pairs (`Mirrored(...)` in \
             `intents=`); add ParasiticSymmetry() to require equal parasitics",
            named(&unmatched)
        ));
    }
    // The advice names pairs to declare, which it checks against the
    // circuit's symmetry alone: of capacitors that a row's axis or its
    // frame's images picture, it says what it leaves to the check once
    // they are declared, rather than promise that declaring them suffices.
    let advised: Vec<Pair> = symmetric
        .iter()
        .flat_map(|(mirrored, _)| mirrored.iter())
        .chain(&unmatched)
        .filter(|(a, b)| stated.iter().any(|(x, y, _)| x == a && y == b))
        .cloned()
        .collect();
    if !advised.is_empty() {
        problems.push(format!(
            "{} {} capacitors that a row's axis or its frame's images picture: the advice to \
             declare them doesn't check that each one's top plate would then be the other's \
             image, nor that the declarations would validate, which the rows' check and the \
             schematic's validation do once they are declared",
            named(&advised),
            if advised.len() == 1 {
                "are"
            } else {
                "are pairs of"
            }
        ));
    }
    if !problems.is_empty() {
        return Err(Failure::Rows(problems.join("; ")));
    }
    Ok(())
}

/// The frames of `declarations`, by name, whose rows mirror a pair of
/// `module`'s about the frame's own axis: two different devices or
/// instances that the schematic declares symmetric or mirrored, at each
/// other's mirrored places in a row with an axis (`|`) of transistors, of
/// resistors, of cells or of capacitor units, or owned by a subcell with an
/// axis among `subcells`, which stands on its row's axis and mirrors what it
/// owns about it, as [`check_pairs_among`] credits it. A frame of a layout
/// of several frames is mirrored left to right where its rows hold such a
/// pair (proposals/frame_fill.md, "A strip's mirrors"). A device on the
/// axis, its own image, is none, as `M0 | M0` proves no pair; and two rows
/// that a symmetry statement makes each other's images top to bottom
/// picture their pair about no axis across, so they count for none. The
/// rows are taken as [`check_pairs_among`], which refused their pairs where
/// they are wrong, takes them: a row that it refuses mirrors nothing here.
pub fn frames_mirroring_pairs(
    module: &Module,
    declarations: &Declarations,
    subcells: &[message::Subcell],
) -> Result<BTreeSet<String>, Failure> {
    let parts: BTreeMap<&str, &Part> = subcells
        .iter()
        .filter_map(|s| s.part.as_option())
        .map(|p| (p.name.as_str(), p))
        .collect();
    let pairs = symmetry::pairs(module)?;
    let mirrors = symmetry::mirrored(module)?;
    let declared = |a: &str, b: &str| {
        a != b
            && [&pairs, &mirrors]
                .iter()
                .any(|map| map.get(a).is_some_and(|p| p == b))
    };
    let mut found = BTreeSet::new();
    for frame in declarations.frames.iter().filter(|frame| !frame.other) {
        let rows: Vec<Native> = frame.rows.iter().map(native_of).collect();
        let cells: Vec<CellRow> = rows
            .iter()
            .filter_map(|row| match row {
                Native::Cell(cell) => Some(cell.clone()),
                _ => None,
            })
            .collect();
        let mut images: Vec<(String, String)> = mirroring::images(&cells)
            .unwrap_or_default()
            .into_iter()
            .map(|(device, (image, _))| (device, image))
            .collect();
        for row in &rows {
            match row {
                Native::Resistors(resistors) => images.extend(resistor_images(resistors)),
                Native::CapacitorUnits(units) => {
                    images.extend(rows::declarations::unit_images(units).unwrap_or_default());
                }
                Native::Instances(instances) => {
                    images.extend(
                        instance_images(instances)
                            .into_iter()
                            .filter(|(name, _)| !parts.contains_key(name.as_str())),
                    );
                    for name in instances.names() {
                        let Some(part) = parts.get(name.as_str()).filter(|p| p.axis) else {
                            continue;
                        };
                        for (a, b) in pairs.iter().chain(&mirrors) {
                            let is_l2r = if !part.left_to_right_devices.is_empty() {
                                part.left_to_right_devices.iter().any(|d| d == a)
                                    && part.left_to_right_devices.iter().any(|d| d == b)
                            } else {
                                let t2b = part.top_to_bottom_devices.iter().any(|d| d == a)
                                    && part.top_to_bottom_devices.iter().any(|d| d == b);
                                !t2b
                            };
                            if pictures(part, a, b) && is_l2r {
                                images.push((a.clone(), b.clone()));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if images.iter().any(|(a, b)| declared(a, b)) {
            found.insert(frame.name.clone());
        }
    }
    Ok(found)
}

/// A pair of resistor rows that a frame's symmetry statement makes each
/// other's images top to bottom (`DeclaredFrame.images`): the upper and
/// lower rows' indices in `listed`, and whether mirrored across x too
/// (`half_turn`).
type ResistorRowPair = (usize, usize, bool);

/// The resistors that `frames`' symmetry statements (`DeclaredFrame.images`)
/// picture, pairing two rows of resistors top to bottom: each resistor at
/// place `i` of the upper row with the resistor at place `i` of the lower
/// row (`mirror_y`), or at `n - 1 - i` (`half_turn`, `across`). Returns the
/// pictured `(device, image, row_index)` triples and the validated row pairs
/// for [`turned`].
///
/// Refused where a statement makes a row of resistors its own image, pairs
/// a row of resistors that has an axis (`|`) top to bottom, pairs two rows
/// with different counts of resistors, or assigns a resistor two different
/// images across statements.
fn statement_resistor_images(
    frames: &[&message::DeclaredFrame],
    rows: &[Native],
    listed: &[Native],
    cells: usize,
) -> Result<(StatementPairs, Vec<ResistorRowPair>), RowProblems> {
    let numbers = listed_numbers(rows, cells);
    let mut row_pairs: Vec<ResistorRowPair> = Vec::new();
    let mut start = 0;
    for frame in frames {
        for image in &frame.images {
            let (a, b) = (image.a as usize, image.b as usize);
            if a < frame.rows.len()
                && b < frame.rows.len()
                && let (Some(ka), Some(kb)) = (numbers[start + a], numbers[start + b])
                && matches!(listed[ka], Native::Resistors(_))
                && matches!(listed[kb], Native::Resistors(_))
            {
                row_pairs.push((ka, kb, image.across));
            }
        }
        start += frame.rows.len();
    }
    if row_pairs.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mut problems: RowProblems = Vec::new();
    let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
    let mut pictured: StatementPairs = Vec::new();
    for &(ka, kb, across) in &row_pairs {
        let (Native::Resistors(ra), Native::Resistors(rb)) = (&listed[ka], &listed[kb]) else {
            continue;
        };
        if ka == kb {
            problems.push((
                ka,
                "is its own image under its frame's symmetry statement, but a row of resistors' \
                 tap stands on one side"
                    .to_string(),
            ));
            continue;
        }
        if ra.right.is_some() || rb.right.is_some() {
            let bad = if ra.right.is_some() { ka } else { kb };
            problems.push((
                bad,
                "has an axis (`|`) and is also paired top to bottom by its frame's symmetry \
                 statement: a row of resistors with an axis mirrors its resistors left to right, \
                 and each resistor is drawn once"
                    .to_string(),
            ));
            continue;
        }
        let (upper, lower) = (ra.names(), rb.names());
        if upper.len() != lower.len() {
            problems.push((
                ka,
                format!(
                    "draws {} {} and {} draws {}, so they can't be top-to-bottom images",
                    upper.len(),
                    if upper.len() == 1 {
                        "resistor"
                    } else {
                        "resistors"
                    },
                    listed[kb].code(),
                    lower.len()
                ),
            ));
            continue;
        }
        for (i, a) in upper.iter().enumerate() {
            let j = if across { lower.len() - 1 - i } else { i };
            let b = &lower[j];
            for (from, to, k) in [(a, b, ka), (b, a, kb)] {
                match seen.get(from) {
                    Some((prev, other)) if prev != to => {
                        let there = if *other == k {
                            "here too".to_string()
                        } else {
                            format!("in {}", listed[*other].code())
                        };
                        problems.push((
                            k,
                            format!(
                                "{from} is mirrored to {prev} {there} and to {to} here: each \
                                 resistor has one mirror image"
                            ),
                        ));
                    }
                    Some(_) => {}
                    None => {
                        seen.insert(from.clone(), (to.clone(), k));
                        pictured.push((from.clone(), to.clone(), k));
                    }
                }
            }
        }
    }
    if problems.is_empty() {
        Ok((pictured, row_pairs))
    } else {
        Err(problems)
    }
}

/// The transistors that a subcell's whole-frame `mirror_y` (`DeclaredFrame.images`
/// with `!across`) pictures top to bottom: each device at slot `i` of the upper
/// row with the device at slot `i` of the lower row (per half where both rows
/// have `|`). Added after `let axis` in [`check_pairs_for`] so a top-to-bottom
/// pair does not trigger the `|` check on its own, while still being credited
/// when another row of the subcell has a `|` axis.
fn statement_transistor_images(
    frames: &[&message::DeclaredFrame],
    rows: &[Native],
    listed: &[Native],
    cells: usize,
) -> Result<StatementPairs, RowProblems> {
    let numbers = listed_numbers(rows, cells);
    let mut row_pairs: Vec<(usize, usize)> = Vec::new();
    let mut start = 0;
    for frame in frames {
        for image in &frame.images {
            if image.across {
                continue;
            }
            let (a, b) = (image.a as usize, image.b as usize);
            if a < frame.rows.len()
                && b < frame.rows.len()
                && let (Some(ka), Some(kb)) = (numbers[start + a], numbers[start + b])
                && matches!(listed[ka], Native::Cell(CellRow::Transistors(_)))
                && matches!(listed[kb], Native::Cell(CellRow::Transistors(_)))
            {
                row_pairs.push((ka, kb));
            }
        }
        start += frame.rows.len();
    }
    if row_pairs.is_empty() {
        return Ok(Vec::new());
    }
    let mut problems: RowProblems = Vec::new();
    let mut seen: BTreeMap<String, (String, usize)> = BTreeMap::new();
    let mut pictured: StatementPairs = Vec::new();
    for &(ka, kb) in &row_pairs {
        let (Native::Cell(CellRow::Transistors(ta)), Native::Cell(CellRow::Transistors(tb))) =
            (&listed[ka], &listed[kb])
        else {
            continue;
        };
        if ka == kb {
            problems.push((
                ka,
                "is its own image under its frame's symmetry statement, but a row of transistors' \
                 sources and drains stand on one side"
                    .to_string(),
            ));
            continue;
        }
        let slices: Option<Vec<(&String, &String)>> = match (&ta.right, &tb.right) {
            (None, None) if ta.left.len() == tb.left.len() => {
                Some(ta.left.iter().zip(&tb.left).collect())
            }
            (Some(ra), Some(rb)) if ta.left.len() == tb.left.len() && ra.len() == rb.len() => Some(
                ta.left
                    .iter()
                    .zip(&tb.left)
                    .chain(ra.iter().zip(rb))
                    .collect(),
            ),
            _ => None,
        };
        let Some(slots) = slices else {
            problems.push((
                ka,
                format!(
                    "draws {} and {} draws {}, so their transistor rows can't be top-to-bottom \
                     images",
                    ta.left.len() + ta.right.as_ref().map_or(0, Vec::len),
                    listed[kb].code(),
                    tb.left.len() + tb.right.as_ref().map_or(0, Vec::len),
                ),
            ));
            continue;
        };
        for (a, b) in slots {
            for (from, to, k) in [(a, b, ka), (b, a, kb)] {
                match seen.get(from) {
                    Some((prev, other)) if prev != to => {
                        let there = if *other == k {
                            "here too".to_string()
                        } else {
                            format!("in {}", listed[*other].code())
                        };
                        problems.push((
                            k,
                            format!(
                                "{from} is mirrored to {prev} {there} and to {to} here: each \
                                 transistor has one mirror image"
                            ),
                        ));
                    }
                    Some(_) => {}
                    None => {
                        seen.insert(from.clone(), (to.clone(), k));
                        pictured.push((from.clone(), to.clone(), k));
                    }
                }
            }
        }
    }
    if problems.is_empty() {
        Ok(pictured)
    } else {
        Err(problems)
    }
}

/// How mirrored rows of resistors, and pairs of resistor rows made each
/// other's images top to bottom (`row_pairs`), turn a pair that `module`,
/// among `modules`, declares symmetric or mirrored other than as mirror
/// images (`_turned`): its two resistors' terminals at mirrored places,
/// each at the top or the bottom as `flipped` turns it, or, a pair that
/// lies across (`turned` a quarter), its left and right ends as its turn
/// puts them (90 stands a at the left, 270 at the right), must be on nets
/// that are each other's mirror images where they have one
/// (`symmetry::partial`: every net, for a symmetric circuit; with mirrored
/// pairs, those that its pairs map), as a resistor's ends are either way
/// round in the circuit's symmetry. For top-to-bottom pairs, both resistors
/// must be turned a quarter or neither, and their body nets must also be
/// mirror images where mapped. None, if its pairs aren't a symmetry, which
/// validation reports. Each problem after its row's source and its code.
fn turned(
    modules: &Modules,
    module: &Module,
    passive: &[&Resistors],
    row_pairs: &[ResistorRowPair],
    listed: &[Native],
    declared: &Map,
    mirrored_pairs: &Map,
) -> Result<Vec<String>, Failure> {
    let images = match symmetry::partial(modules, &module.name) {
        Ok(images) => images,
        Err(symmetry::Failure::Symmetry(_)) => return Ok(Vec::new()),
        Err(failure) => return Err(failure.into()),
    };
    let resistors: BTreeMap<&str, &PdkResistor> = match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkResistor(r)) => Some((d.name.as_str(), &**r)),
                _ => None,
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    let resistor = |name: &str| -> Result<&PdkResistor, Failure> {
        resistors
            .get(name)
            .copied()
            .ok_or_else(|| Failure::Circuit(symmetry::Failure::Missing(Missing(quoted(name)))))
    };
    // The image of `net`, or `other` where it has none (`images.get(net,
    // other)`).
    let image = |net: &str, other: &str| -> String {
        images
            .get(net)
            .cloned()
            .unwrap_or_else(|| other.to_string())
    };
    // Resistor `name`'s quarter turn in `row`, where it lies across.
    let quarter =
        |row: &Resistors, name: &str| row.turned.iter().find(|(n, _)| n == name).map(|(_, a)| *a);
    // The nets at the top and the bottom of resistor `name` in `row`, or at
    // its left end and its right where it lies across.
    let ends = |row: &Resistors, name: &str| -> Result<(String, String), Failure> {
        let r = resistor(name)?;
        let a_first = match quarter(row, name) {
            Some(angle) => angle == 90,
            None => !row.flipped_names.iter().any(|f| f == name),
        };
        Ok(if a_first {
            (r.a.clone(), r.b.clone())
        } else {
            (r.b.clone(), r.a.clone())
        })
    };
    let mut problems = Vec::new();
    for row in passive {
        let mut pairs = resistor_images(row);
        pairs.sort();
        for (a, b) in &pairs {
            if a > b || (declared.get(a) != Some(b) && mirrored_pairs.get(a) != Some(b)) {
                continue;
            }
            let (here, there) = (ends(row, a)?, ends(row, b)?);
            // Lying across, the left end faces the right end of the image.
            let across = quarter(row, a).is_some();
            let places = if across {
                [
                    ("left end", &here.0, &there.1),
                    ("right end", &here.1, &there.0),
                ]
            } else {
                [("top", &here.0, &there.0), ("bottom", &here.1, &there.1)]
            };
            let mut wrong = places
                .into_iter()
                .filter(|(_, net, other)| image(net, other) != **other);
            let Some((place, net, other)) = wrong.next() else {
                continue;
            };
            let swapped = if across {
                image(&here.0, &there.0) == there.0 && image(&here.1, &there.1) == there.1
            } else {
                image(&here.0, &there.1) == there.1 && image(&here.1, &there.0) == there.0
            };
            let fix = match (swapped, quarter(row, b)) {
                (false, _) => String::new(),
                (true, Some(angle)) => format!(
                    ": turn {b} the other way ({} in turned), or {a}",
                    if angle == 90 { 270 } else { 90 }
                ),
                (true, None) => {
                    let named = if row.flipped_names.iter().any(|f| f == b) {
                        "leave it out of"
                    } else {
                        "name it in"
                    };
                    format!(": turn {b} over ({named} flipped), or {a}")
                }
            };
            problems.push(located(
                &row.source,
                &format!(
                    "{}: {a} and {b} are mirror images, but {a}'s {place} is on {net} and \
                     {b}'s on {other}, which isn't {net}'s mirror image, {}{fix}",
                    resistors_repr(row),
                    images[net.as_str()]
                ),
            ));
        }
    }
    for &(ka, kb, across) in row_pairs {
        let (Native::Resistors(ra_row), Native::Resistors(rb_row)) = (&listed[ka], &listed[kb])
        else {
            continue;
        };
        let (upper, lower) = (ra_row.names(), rb_row.names());
        for (i, a) in upper.iter().enumerate() {
            let j = if across { lower.len() - 1 - i } else { i };
            let b = &lower[j];
            if declared.get(a) != Some(b) && mirrored_pairs.get(a) != Some(b) {
                continue;
            }
            let (qa, qb) = (quarter(ra_row, a), quarter(rb_row, b));
            if qa.is_some() != qb.is_some() {
                let (turned_name, other_name) = if qa.is_some() { (a, b) } else { (b, a) };
                problems.push(located(
                    &ra_row.source,
                    &format!(
                        "{}: turns {turned_name} a quarter, but not {other_name}, its mirror \
                         image; turn both of a pair alike",
                        resistors_repr(ra_row)
                    ),
                ));
                continue;
            }
            let (ra, rb) = (resistor(a)?, resistor(b)?);
            let body_mismatch = match images.get(&ra.body) {
                Some(expected) => expected != &rb.body,
                None => ra.body != rb.body,
            };
            if body_mismatch {
                let detail = match images.get(&ra.body) {
                    Some(expected) => format!("which isn't {}'s mirror image, {expected}", ra.body),
                    None => "which aren't mirror images".to_string(),
                };
                problems.push(located(
                    &ra_row.source,
                    &format!(
                        "{}: {a} and {b} are mirror images, but {a}'s body is on {} and {b}'s \
                         on {}, {detail}",
                        resistors_repr(ra_row),
                        ra.body,
                        rb.body,
                    ),
                ));
                continue;
            }
            let (here, there) = (ends(ra_row, a)?, ends(rb_row, b)?);
            let horizontal = qa.is_some();
            // Top-to-bottom reflection always swaps top and bottom on
            // upright units; horizontal units swap left/right under a
            // half_turn (`across`) and keep left/left under mirror_y.
            let swap = if horizontal { across } else { true };
            let places = if horizontal {
                if swap {
                    [
                        ("left end", "right end", &here.0, &there.1),
                        ("right end", "left end", &here.1, &there.0),
                    ]
                } else {
                    [
                        ("left end", "left end", &here.0, &there.0),
                        ("right end", "right end", &here.1, &there.1),
                    ]
                }
            } else {
                [
                    ("top", "bottom", &here.0, &there.1),
                    ("bottom", "top", &here.1, &there.0),
                ]
            };
            let mut wrong = places
                .into_iter()
                .filter(|(_, _, net, other)| image(net, other) != **other);
            let Some((place, other_place, net, other)) = wrong.next() else {
                continue;
            };
            let swapped = if swap {
                image(&here.0, &there.0) == there.0 && image(&here.1, &there.1) == there.1
            } else {
                image(&here.0, &there.1) == there.1 && image(&here.1, &there.0) == there.0
            };
            let fix = match (swapped, qb) {
                (false, _) => String::new(),
                (true, Some(angle)) => format!(
                    ": turn {b} the other way ({} in turned), or {a}",
                    if angle == 90 { 270 } else { 90 }
                ),
                (true, None) => {
                    let named = if rb_row.flipped_names.iter().any(|f| f == b) {
                        "leave it out of"
                    } else {
                        "name it in"
                    };
                    format!(": turn {b} over ({named} flipped), or {a}")
                }
            };
            problems.push(located(
                &ra_row.source,
                &format!(
                    "{}: {a} and {b} are mirror images, but {a}'s {place} is on {net} and \
                     {b}'s {other_place} on {other}, which isn't {net}'s mirror image, {}{fix}",
                    resistors_repr(ra_row),
                    images[net.as_str()]
                ),
            ));
        }
    }
    Ok(problems)
}

/// What a place of a row of a capacitor or of capacitor units shows as its
/// image under a mirrored row's axis or its frame's symmetry statements.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Seen {
    /// A unit of this capacitor, at the mirrored place of the other half or
    /// of the image row.
    Capacitor(String),
    /// An empty place, or none, at the mirrored place.
    Empty,
    /// Nothing: no axis and no statement makes the row another's image
    /// (`units` true for a row of capacitor units).
    Unpaired(bool),
}

impl Seen {
    fn said(&self) -> String {
        match self {
            Seen::Capacitor(name) => name.clone(),
            Seen::Empty => "an empty place".to_string(),
            Seen::Unpaired(false) => {
                "nothing, as no symmetry statement makes that row another's image".to_string()
            }
            Seen::Unpaired(true) => {
                "nothing, as that row has no axis and no symmetry statement makes it another's \
                 image"
                    .to_string()
            }
        }
    }
}

/// The places of a row of a capacitor, one, or of capacitor units, its
/// pattern's, left to right; none of any other row.
fn capacitor_places(row: &Native) -> Option<Vec<String>> {
    match row {
        Native::Capacitors(c) => Some(c.names.clone()),
        Native::CapacitorUnits(u) => Some(unit_places_all(u)),
        _ => None,
    }
}

/// The capacitors that mirrored rows of capacitor units and `frames`'
/// symmetry statements (`DeclaredFrame.images`) picture, together: of each
/// mirrored row of units, the capacitor at each place the image of the one
/// at the mirrored place of the other half; and of each two rows of a
/// capacitor or of capacitor units that a statement makes each other's
/// images, the capacitor at each place the image of the one at the same
/// place of the image row across, or at the mirrored place where the pair
/// is `across`, each row centred on the axis by its places
/// (decisions/rows.md, "A row of capacitor units draws ..."); a capacitor
/// whose units' images are its own is its own image. Each with its image
/// and the number of the first row of it in `listed`, `rows` the frames'
/// rows in turn, of which `cells` rows of transistors and taps stand first
/// in `listed`. A pair of rows in `frame.images` that isn't of a capacitor
/// or of its units, or that names a row that its frame hasn't, which the
/// placement refuses, pictures nothing.
///
/// Refused, each the number of a row and what is wrong after it, where a
/// mirrored row of units has invalid halves, or where a capacitor's units
/// have units of more than one capacitor as their images across the rows
/// that draw it: an empty place, a unit of another, or a row that neither
/// has an axis nor is paired by a statement.
fn capacitor_images(
    frames: &[&message::DeclaredFrame],
    rows: &[Native],
    listed: &[Native],
    cells: usize,
) -> Result<StatementPairs, RowProblems> {
    let numbers = listed_numbers(rows, cells);
    let mut pairs: Vec<(usize, usize, bool)> = Vec::new();
    let mut start = 0;
    for frame in frames {
        for image in &frame.images {
            let (a, b) = (image.a as usize, image.b as usize);
            if a < frame.rows.len()
                && b < frame.rows.len()
                && let (Some(ka), Some(kb)) = (numbers[start + a], numbers[start + b])
                && capacitor_places(&listed[ka]).is_some()
                && capacitor_places(&listed[kb]).is_some()
            {
                pairs.push((ka, kb, image.across));
            }
        }
        start += frame.rows.len();
    }
    let axis_units: Vec<usize> = listed
        .iter()
        .enumerate()
        .filter_map(|(k, row)| match row {
            Native::CapacitorUnits(u) if u.right.is_some() => Some(k),
            _ => None,
        })
        .collect();
    if pairs.is_empty() && axis_units.is_empty() {
        return Ok(Vec::new());
    }
    // What each capacitor's units show as their images, each with its
    // row's number, in the rows' order.
    let mut seen: BTreeMap<String, Vec<(usize, Seen)>> = BTreeMap::new();
    let mut paired: BTreeSet<usize> = BTreeSet::new();
    let mut invalid: RowProblems = Vec::new();
    for &k in &axis_units {
        let Native::CapacitorUnits(units) = &listed[k] else {
            continue;
        };
        let Some(right) = &units.right else {
            continue;
        };
        if let Err(wrong) = unit_sides(&units.places, Some(right)) {
            invalid.push((k, wrong.0));
            continue;
        }
        paired.insert(k);
        for (a, b) in units.places.iter().zip(right.iter().rev()) {
            for (here, there) in [(a, b), (b, a)] {
                if here == EMPTY_PLACE {
                    continue;
                }
                let shown = if there != EMPTY_PLACE {
                    Seen::Capacitor(there.clone())
                } else {
                    Seen::Empty
                };
                seen.entry(here.clone()).or_default().push((k, shown));
            }
        }
    }
    if !invalid.is_empty() {
        return Err(invalid);
    }
    for &(ka, kb, across) in &pairs {
        paired.extend([ka, kb]);
        let (upper, lower) = (
            capacitor_places(&listed[ka]).unwrap_or_default(),
            capacitor_places(&listed[kb]).unwrap_or_default(),
        );
        for (from, to, k) in [(&upper, &lower, ka), (&lower, &upper, kb)] {
            let (n, m) = (from.len() as i64, to.len() as i64);
            for (i, name) in from.iter().enumerate() {
                if name == EMPTY_PLACE {
                    continue;
                }
                // Twice the place's distance from the axis, in places, and
                // its image's.
                let twice = 2 * i as i64 - (n - 1);
                let image = if across { -twice } else { twice };
                let j = image + (m - 1);
                let found = if j.rem_euclid(2) == 0 {
                    usize::try_from(j / 2).ok().and_then(|j| to.get(j))
                } else {
                    None
                };
                let shown = match found {
                    Some(other) if other != EMPTY_PLACE => Seen::Capacitor(other.clone()),
                    _ => Seen::Empty,
                };
                seen.entry(name.clone()).or_default().push((k, shown));
            }
        }
    }
    // A row of a capacitor's units with neither an axis nor a statement
    // pairing it shows nothing, which the capacitor's units in a paired row
    // then differ from.
    for (k, row) in listed.iter().enumerate() {
        if paired.contains(&k) {
            continue;
        }
        let units = matches!(row, Native::CapacitorUnits(_));
        for name in capacitor_places(row).unwrap_or_default() {
            if let Some(found) = seen.get_mut(&name) {
                found.push((k, Seen::Unpaired(units)));
            }
        }
    }
    let mut pictured: StatementPairs = Vec::new();
    let mut conflicts: RowProblems = Vec::new();
    for (name, found) in &mut seen {
        found.sort();
        let (k, first) = found[0].clone();
        match found.iter().find(|(_, s)| *s != first) {
            None => {
                if let Seen::Capacitor(image) = first {
                    pictured.push((name.clone(), image, k));
                } else {
                    conflicts.push((
                        k,
                        format!(
                            "{name} is mirrored to {} by its frame's symmetry statement: every \
                             unit of a capacitor has a unit of a capacitor as its image",
                            first.said()
                        ),
                    ));
                }
            }
            Some((other, second)) => {
                let there = if *other == k {
                    "here too".to_string()
                } else {
                    format!("in {}", listed[*other].code())
                };
                conflicts.push((
                    k,
                    format!(
                        "{name} is mirrored to {} here and to {} {there}: every unit of a \
                         capacitor has units of one capacitor as its images, in every row that \
                         draws it",
                        first.said(),
                        second.said()
                    ),
                ));
            }
        }
    }
    if conflicts.is_empty() {
        Ok(pictured)
    } else {
        Err(conflicts)
    }
}

/// The maps of a module's nets' mirror images that hold a pictured
/// capacitor's plates: the symmetric pairs' (`symmetry::mirror`), in which
/// every net has an image, and the one with the mirrored pairs too
/// (`symmetry::partial`), which leaves without one each net that the pairs
/// don't all map; each None where its pairs aren't a symmetry, which
/// validation reports.
struct Maps {
    symmetric: Option<Map>,
    partial: Option<Map>,
}

impl Maps {
    /// The maps of module `name` among `modules`.
    fn of(modules: &Modules, name: &str) -> Result<Maps, Failure> {
        let held = |found: Result<Map, symmetry::Failure>| match found {
            Ok(images) => Ok(Some(images)),
            Err(symmetry::Failure::Symmetry(_)) => Ok(None),
            Err(failure) => Err(Failure::from(failure)),
        };
        Ok(Maps {
            symmetric: held(symmetry::mirror(modules, name))?,
            partial: held(symmetry::partial(modules, name))?,
        })
    }
}

/// Which evidence holds a pictured capacitor's plates ([`plate_evidence`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Held {
    /// The symmetric pairs' map, in which every net has an image: of a pair
    /// that the schematic declares symmetric, and of a capacitor that is
    /// its own image.
    Symmetric,
    /// The map with the mirrored pairs, and the nets that the pair shares:
    /// of a pair that the schematic declares mirrored and no more, and of
    /// a capacitor that is its own image where it has mirrored pairs.
    Mirrored,
}

/// What the evidence says of one plate of a pictured capacitor whose net is
/// `net`, where the same plate of its image is on `other`: whether `net`'s
/// image is `other`, or None where nothing says what its image is.
///
/// - Held by the symmetric map, `images`, every net has an image, which
///   must be `other`; a net without one there is a mismatch, as the map
///   leaves none out of a symmetry.
/// - Held by the map with the mirrored pairs, `net`'s image is, in this
///   order: the map's, where it has one; `net` itself, where it is one of
///   `shared`, the nets on which both capacitors of the pair stand, since a
///   net that the two share is on the same plate of both whatever the
///   circuit's other intents leave the map without; else unknown.
///
/// A supply's or a ground's port isn't taken as its own image where one
/// capacitor alone stands on it: a block may have two supplies or two
/// grounds, two domains, that a mirrored relationship makes each other's
/// images, which the map says where its pairs map them.
fn plate_evidence(
    held: Held,
    images: &Map,
    shared: &BTreeSet<&str>,
    net: &str,
    other: &str,
) -> Option<bool> {
    match (images.get(net), held) {
        (Some(image), _) => Some(image == other),
        (None, Held::Symmetric) => Some(false),
        (None, Held::Mirrored) if shared.contains(net) => Some(net == other),
        (None, Held::Mirrored) => None,
    }
}

/// The evidence that holds the plates of each of `stated` (each a
/// capacitor that a row's axis or a frame's row images picture, its image
/// and its row's number, of [`capacitor_images`]) where `symmetric` and
/// `mirrored` are the schematic's pairs: a pair that they declare
/// symmetric, the symmetric map; mirrored and no more, the map with the
/// mirrored pairs and the nets that the pair shares; a capacitor that is
/// its own image, the symmetric map, and where there are mirrored pairs the
/// map with them too; a pair that they don't declare, none, as the
/// undeclared symmetry's search advises what to declare.
fn held_by(
    stated: &[(String, String, usize)],
    symmetric: &Map,
    mirrored: &Map,
) -> Vec<(usize, Held)> {
    let mut found = Vec::new();
    for (k, (a, b, _)) in stated.iter().enumerate() {
        if a == b {
            found.push((k, Held::Symmetric));
            if !mirrored.is_empty() {
                found.push((k, Held::Mirrored));
            }
        } else if a < b {
            if symmetric.get(a) == Some(b) {
                found.push((k, Held::Symmetric));
            } else if mirrored.get(a) == Some(b) {
                found.push((k, Held::Mirrored));
            }
        }
    }
    found
}

/// How the capacitors that a symmetry statement pictures, `stated` (each
/// with its image and its row's number, of [`capacitor_images`]), stand
/// against the symmetry of `module`, among `modules`, whose pairs are
/// `declared` and `mirrored_pairs`: a capacitor's `a` is its top plate and
/// its `b` its bottom plate as drawn, which no drawing swaps, so of a pair
/// the image of each plate's net must be the same plate's net of the
/// other, and of a capacitor that is its own image each plate's net its
/// own image, as a mirrored row of resistors' ends are held ([`turned`]);
/// a pair that the evidence takes the other way round is refused, with no
/// turn to suggest ([`plates_under`], [`plate_evidence`]). Each problem
/// after its row's source and its code, of `at`.
fn plates(
    modules: &Modules,
    module: &Module,
    stated: &[(String, String, usize)],
    declared: &Map,
    mirrored_pairs: &Map,
    at: &dyn Fn(usize, &str) -> String,
) -> Result<Vec<String>, Failure> {
    let checked = held_by(stated, declared, mirrored_pairs);
    if checked.is_empty() {
        return Ok(Vec::new());
    }
    let maps = Maps::of(modules, &module.name)?;
    plates_under(module, &maps, stated, &checked, at)
}

/// What [`plates`] refuses of `checked`, each the number of one of
/// `stated` and the evidence that holds it, of `maps`: each plate of each
/// capacitor of a pair against the same plate of the other, from both
/// sides, so that a net known on one plate of one and on the other plate
/// of the other is refused whichever of the two holds the evidence
/// ([`plate_evidence`]). A pair of which nothing is known passes: nothing
/// says which way round it is, and `mirrored` asks no more.
fn plates_under(
    module: &Module,
    maps: &Maps,
    stated: &[(String, String, usize)],
    checked: &[(usize, Held)],
    at: &dyn Fn(usize, &str) -> String,
) -> Result<Vec<String>, Failure> {
    let capacitors: BTreeMap<&str, &PdkCapacitor> = match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist
            .devices
            .iter()
            .filter_map(|d| match &d.kind {
                Some(device::Kind::PdkCapacitor(c)) => Some((d.name.as_str(), &**c)),
                _ => None,
            })
            .collect(),
        _ => BTreeMap::new(),
    };
    let capacitor = |name: &str| -> Result<&PdkCapacitor, Failure> {
        capacitors
            .get(name)
            .copied()
            .ok_or_else(|| Failure::Circuit(symmetry::Failure::Missing(Missing(quoted(name)))))
    };
    let mut problems: Vec<String> = Vec::new();
    for &(index, held) in checked {
        let (a, b, k) = &stated[index];
        let images = match held {
            Held::Symmetric => maps.symmetric.as_ref(),
            Held::Mirrored => maps.partial.as_ref(),
        };
        let Some(images) = images else {
            continue;
        };
        let (here, there) = (capacitor(a)?, capacitor(b)?);
        let shared: BTreeSet<&str> = [here.a.as_str(), here.b.as_str()]
            .into_iter()
            .filter(|n| *n == there.a || *n == there.b)
            .collect();
        let plates = [
            ("top plate, a,", (a, &here.a), (b, &there.a)),
            ("bottom plate, b,", (a, &here.b), (b, &there.b)),
        ];
        let wrong = plates.iter().find_map(|(plate, one, other)| {
            [(one, other), (other, one)].into_iter().find_map(|(x, y)| {
                (plate_evidence(held, images, &shared, x.1, y.1) == Some(false))
                    .then_some((*plate, x, y))
            })
        });
        let Some((plate, (from, net), (to, other))) = wrong else {
            continue;
        };
        let known = match images.get(net.as_str()) {
            Some(image) => format!("whose mirror image is {image}"),
            None if shared.contains(net.as_str()) => {
                "which both stand on, so that it is its own image".to_string()
            }
            None => "which has no mirror image under the schematic's pairs".to_string(),
        };
        let words = if a == b {
            format!(
                "{a} is its own image, but its {plate} is on {net}, {known}: a capacitor's \
                 plates aren't interchangeable, so a capacitor that is its own image stands \
                 between nets that are each their own mirror image"
            )
        } else {
            format!(
                "{a} and {b} are mirror images, but {from}'s {plate} is on {net}, {known}, and \
                 {to}'s on {other}: a capacitor's plates aren't interchangeable, so a pair is \
                 drawn as mirror images only where the circuit takes one's top plate for the \
                 other's"
            )
        };
        let found = at(*k, &words);
        if !problems.contains(&found) {
            problems.push(found);
        }
    }
    Ok(problems)
}

/// Whether subcell `part` owns the device or instance `name`.
fn owns(part: &Part, name: &str) -> bool {
    part.devices
        .iter()
        .chain(&part.instances)
        .any(|d| d == name)
}

/// Whether the subtree of `part` draws some units of the capacitor `name`
/// and not all (`Part.units`).
fn in_part(part: &Part, name: &str) -> bool {
    part.units.iter().any(|u| u.device == name)
}

/// Whether a subcell of `part`, standing alone on its row's axis, pictures
/// the pair `a` and `b` about it for its placer: one that draws units of a
/// member where its part states that it pictures the pair
/// (`Part.pictured`), its own rows' check and its callees' having held each
/// of its contributions to it; and any other where it owns both members, as
/// its own rows' check held them to the schematic's.
fn pictures(part: &Part, a: &str, b: &str) -> bool {
    if in_part(part, a) || in_part(part, b) {
        [a, b].iter().all(|m| part.pictured.iter().any(|p| p == m))
    } else {
        owns(part, a) && owns(part, b)
    }
}

/// Each row's number in `listed`, by its number in `rows`, the frames'
/// rows in turn, of which `cells` rows of transistors and taps stand first
/// in `listed`, then the passive rows and the rows of cells; None for a row
/// that `listed` hasn't.
fn listed_numbers(rows: &[Native], cells: usize) -> Vec<Option<usize>> {
    let (mut cell, mut other) = (0, 0);
    rows.iter()
        .map(|row| match row {
            Native::Cell(_) => {
                cell += 1;
                Some(cell - 1)
            }
            Native::Other(_) => None,
            _ => {
                other += 1;
                Some(cells + other - 1)
            }
        })
        .collect()
}

/// The numbers in `listed` of the rows that a frame's symmetry statement
/// pictures top to bottom (`DeclaredFrame.images`, `images` in a script), of
/// `frames`, whose rows are `rows` in turn, `cells` rows of transistors and
/// taps first in `listed`.
fn imaged_rows(
    frames: &[&message::DeclaredFrame],
    rows: &[Native],
    cells: usize,
) -> BTreeSet<usize> {
    let numbers = listed_numbers(rows, cells);
    let mut found = BTreeSet::new();
    let mut start = 0;
    for frame in frames {
        for image in &frame.images {
            for row in [image.a as usize, image.b as usize] {
                if row < frame.rows.len()
                    && let Some(k) = numbers[start + row]
                {
                    found.insert(k);
                }
            }
        }
        start += frame.rows.len();
    }
    found
}

/// Of each pair of `kinds`' (the schematic's symmetric pairs and its
/// mirrored ones, each with its verb) that a subcell placed by `passive`'s
/// rows of cells draws in part, some units of a member, each contribution
/// to it that doesn't picture it about the drawing's one axis, at its
/// x = 0, as each does once a subcell draws units of a member
/// (proposals/parallel_passives.md, step 3b): each with the number of its
/// row in `listed`, after `cells` rows of transistors and taps, and what is
/// wrong. A placed subcell that draws units of a member and whose part
/// doesn't picture the pair ([`pictures`]); a row of capacitor units that
/// draws units of a member and that a frame's symmetry statement pictures
/// top to bottom, about another axis, of `imaged`, naming the subcell; and
/// one without an axis of its own. Where no subcell draws units of a
/// member, any one row that pictures the pair answers for all, as before.
fn unpictured(
    kinds: &[(&Map, &str)],
    parts: &BTreeMap<&str, &Part>,
    passive: &[&Native],
    listed: &[Native],
    cells: usize,
    imaged: &BTreeSet<usize>,
) -> RowProblems {
    let mut found: RowProblems = Vec::new();
    for (pairs, verb) in kinds {
        for (a, b) in pairs.iter().filter(|(a, b)| a < b) {
            let members = [a.as_str(), b.as_str()];
            // Each subcell placed here that draws units of a member, with
            // the number of its row of cells in `listed`.
            let tiles: Vec<(usize, &Part)> = (passive.iter().enumerate())
                .filter_map(|(k, row)| match row {
                    Native::Instances(instances) => Some((cells + k, instances.names())),
                    _ => None,
                })
                .flat_map(|(k, names)| names.into_iter().map(move |name| (k, name)))
                .filter_map(|(k, name)| parts.get(name.as_str()).map(|part| (k, *part)))
                .filter(|(_, part)| members.iter().any(|m| in_part(part, m)))
                .collect();
            let Some(&(_, tile)) = tiles.first() else {
                continue;
            };
            for &(k, part) in &tiles {
                if pictures(part, a, b) {
                    continue;
                }
                let member = if in_part(part, a) { a } else { b };
                found.push((
                    k,
                    format!(
                        "the schematic {verb} {a} with {b}, and the subcell {} draws units of \
                         {member} but doesn't picture the pair about its axis, at its x = 0: a \
                         subcell that draws units of a pair's member pictures the pair, each of \
                         its own rows that draws units of either a mirrored row of units (`|`), \
                         and each subcell that it places that draws units of either picturing \
                         it, alone in its row of cells and turned no quarter",
                        part.name
                    ),
                ));
            }
            for (j, row) in listed.iter().enumerate() {
                let Native::CapacitorUnits(units) = row else {
                    continue;
                };
                let names = units.names();
                let Some(member) = members.iter().find(|m| names.iter().any(|n| n == *m)) else {
                    continue;
                };
                let rule = "where a subcell draws units of a pair's member, every row that draws \
                            units of either pictures the pair about that one axis, a mirrored \
                            row of units (`|`), their units opposite each other";
                if imaged.contains(&j) {
                    found.push((
                        j,
                        format!(
                            "`images` pictures {member} top to bottom, about an axis across its \
                             frame, but the subcell {} pictures the pair {a} and {b} about its \
                             axis, at its x = 0, on the row's: {rule}, and no statement pairs \
                             its rows top to bottom",
                            tile.name
                        ),
                    ));
                } else if units.right.is_none() {
                    found.push((
                        j,
                        format!(
                            "{member} is in a row without an axis, but the subcell {} pictures \
                             the pair {a} and {b} about its axis, at its x = 0, on the row's: \
                             {rule}",
                            tile.name
                        ),
                    ));
                }
            }
        }
    }
    found
}

/// The pairs that the rows mirror, `pair` among them, which with the
/// declared symmetric pairs and those of the parts drawn elsewhere that
/// they need (resistors or blocks, say) are a symmetry of module `name`
/// among `modules`, but which the schematic doesn't declare symmetric, and
/// those other pairs; None if there is no such symmetry
/// (`_undeclared_symmetry`).
///
/// The rows' other pairs may be pairs or their own mirror images, as a
/// current mirror's, which the rows mirror only to match it, and so may
/// mirrored pairs drawn elsewhere. Every other device that the rows draw is
/// its own mirror image: those on the axis, and those in rows without one.
fn undeclared_symmetry(
    modules: &Modules,
    name: &str,
    pair: &Pair,
    declared: &Map,
    mirrored_pairs: &Map,
    pictured: &Pictured,
    drawn: &BTreeMap<String, usize>,
) -> Result<Option<Undeclared>, Failure> {
    let mut choices: Choices = drawn.keys().map(|d| (d.clone(), vec![d.clone()])).collect();
    for (d, other) in mirrored_pairs {
        choices.insert(d.clone(), vec![other.clone(), d.clone()]);
    }
    for (device, (image, _)) in pictured {
        let options = if image != device {
            vec![image.clone(), device.clone()]
        } else {
            vec![device.clone()]
        };
        choices.insert(device.clone(), options);
    }
    for (d, image) in declared {
        choices.insert(d.clone(), vec![image.clone()]);
    }
    let (a, b) = pair;
    choices.insert(a.clone(), vec![b.clone()]);
    choices.insert(b.clone(), vec![a.clone()]);
    let Some(found) = symmetry::complete(modules, name, &choices)? else {
        return Ok(None);
    };
    let mirrored: Vec<Pair> = found
        .iter()
        .filter(|(d, image)| d < image && pictured.contains_key(*d) && !declared.contains_key(*d))
        .map(|(d, image)| (d.clone(), image.clone()))
        .collect();
    let others: Vec<Pair> = found
        .iter()
        .filter(|(d, image)| d < image && !drawn.contains_key(*d) && !declared.contains_key(*d))
        .map(|(d, image)| (d.clone(), image.clone()))
        .collect();
    Ok(Some((mirrored, others)))
}

#[cfg(test)]
#[path = "inputs_tests.rs"]
mod tests;
