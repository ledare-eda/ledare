// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Per-card current attribution for the symmetry check's wiring drops, and
//! whose each card is:
//!
//! - **MOSFETs in parallel:** each card is the device's whose recognised
//!   finger holds the card's point, or a dummy's (`transistors`), and takes
//!   that device's current over its fingers times its multiplier, a dummy's
//!   none. A MOSFET alone on its nets owns its cards, which share its
//!   current equally, with no point asked for.
//! - **Diodes:** cards on the same nets share their devices' summed current
//!   equally, none's own where the devices are several, as nothing records
//!   them.
//! - **Parallel schematic passives (`A+B`):** each extracted card's
//!   whole-nanometer size is the extraction's typed result's, which the
//!   extraction measured in its own unit of length (extraction.proto's
//!   `Device.size`, `Sizes`), by the card's name (and, for a capacitor, its
//!   ordered flat plate nets `(top, bottom)`). Cards are matched to their
//!   schematic sub-pool, each sub-pool's card count is verified against the
//!   sum of its members' schematic multipliers, and each card takes an equal
//!   share (`amperes / count`) of its own sub-pool's simulated operating-point
//!   current(s). A sub-pool of one member owns its cards; the cards of a
//!   sub-pool of several are each the member whose drawn unit holds the
//!   card's point (`owners`; `Owner`), which the drops read of each member,
//!   never its current.
//! - **Single schematic passive:** a singleton card or multiple unsized cards
//!   of one member need no dimensions and keep equal shares; if a single
//!   member's multiple extracted cards carry differing dimensions, attribution
//!   is refused loudly rather than guessed with a simplified model.
//! - **Unattributable or missing passives** (a card without a size where
//!   parallel passives must be told apart, as of an extracted netlist without
//!   a typed result; mixed sized and unsized cards; unmatched size or
//!   capacitor plate order; a sub-pool whose extracted card count disagrees
//!   with its schematic multiplier sum; or a schematic parallel passive group
//!   with zero extracted cards) are refused loudly via `MirrorError` when
//!   drops solve a net they sit on.

use std::cell::{LazyCell, OnceCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use cell_tree::Tree;
use circuit_references::Reference;
use circuit_rust_proto::ledare::{Package, device};
use extraction_rust_proto::ledare::Extraction;
use extraction_rust_proto::ledare::extraction::card;
use net_names::{Key, SchematicDevice};
use pdk_rust_proto::ledare::{LayoutRules, Pdk};
use placed_passives::{Drawn, Holding};

use crate::Raised;
use crate::compare::{ExtractedCard, Schematic};
use crate::groups::listed;

/// The kind of a layout device. Only PDK resistors and PDK capacitors are
/// attributed by geometry and plate order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DeviceKind {
    Mosfet,
    Resistor,
    Capacitor,
    Diode,
}

/// Each extracted passive's width and length in whole nanometres, by its
/// card's name, as an extraction's typed result gives them (`Evidence`).
pub type Sizes = HashMap<String, (i64, i64)>;

/// The sizes of `extraction`'s devices that have one (extraction.proto's
/// `Device.size`, which the extraction writes of each PDK resistor and
/// capacitor in its own unit of length), by their cards' names.
fn sizes(extraction: &Extraction) -> Sizes {
    (extraction.cards.iter())
        .filter_map(|found| match &found.element {
            Some(card::Element::Device(device)) => (device.size.as_option())
                .map(|size| (found.name.clone(), (size.width_nm, size.length_nm))),
            _ => None,
        })
        .collect()
}

/// What the comparisons read of a block's extraction and of the cells that
/// it was extracted from: the extracted passives' sizes (`sizes`); each
/// passive's and transistor's card's point, Magic's corner of its device,
/// every one that the extraction's typed result gives of a card's name, in
/// its order (`Extraction.passives`, `Extraction.points`); and, where the
/// cells are given, the cells, whose fingers are recognised where MOSFETs in
/// parallel ask (`transistors`), and every strip and top plate that they
/// record where it stands in the top cell, with its placement
/// (`placed_passives::Drawn`), which holds an extracted passive's point
/// (decisions/signoff.md, "The symmetry check reads the cells that its
/// extraction was extracted from, ..."). Of no extraction, a fixture's
/// netlist of text, it is empty.
#[derive(Debug, Default)]
pub struct Evidence {
    sizes: Sizes,
    points: HashMap<String, Vec<(i64, i64)>>,
    cells: Option<Cells>,
}

/// The cells of a layout, and every strip and top plate that they record.
struct Cells {
    tree: Tree,
    drawn: Drawn,
}

impl std::fmt::Debug for Cells {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.drawn.fmt(f)
    }
}

impl Evidence {
    /// The evidence of `extraction`, the typed result of the extraction of
    /// `package`'s top module's layout on `pdk`, where there is one, and of
    /// `cells`, the bytes of the `Library` that it was extracted from, where
    /// they are given: the cells read once, held to be of the top module
    /// and of the PDK, and their units walked.
    ///
    /// # Errors
    ///
    /// A ValueError of cells given without an extraction, or of cells that
    /// don't decode or make no tree (`cell_tree::Refusal`), whose top cell
    /// isn't the top module or whose PDK isn't `pdk`, or with a unit placed
    /// past 64 bits.
    pub fn of(
        extraction: Option<&Extraction>,
        cells: Option<&[u8]>,
        package: &Package,
        pdk: &Pdk,
    ) -> Result<Evidence, Raised> {
        let Some(extraction) = extraction else {
            if cells.is_some() {
                return Err(Raised::new(
                    "ValueError",
                    "the layout's cells are given without the extraction whose points they hold",
                ));
            }
            return Ok(Evidence::default());
        };
        let mut points: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
        for point in extraction.passives.iter().chain(&extraction.points) {
            (points.entry(point.device.clone()).or_default()).push((point.x_nm, point.y_nm));
        }
        let cells = (cells.map(|bytes| cells_of(bytes, package, pdk))).transpose()?;
        Ok(Evidence {
            sizes: sizes(extraction),
            points,
            cells,
        })
    }

    /// The extracted passives' sizes, by their cards' names.
    #[must_use]
    pub fn sizes(&self) -> &Sizes {
        &self.sizes
    }

    /// Every point that the extraction gives of the card named `card`, in
    /// its order: none of a card without one, two or more of a name given
    /// twice.
    #[must_use]
    pub fn points(&self, card: &str) -> &[(i64, i64)] {
        self.points.get(card).map_or(&[], Vec::as_slice)
    }

    /// The units that the cells record where they stand, where the cells
    /// are given.
    #[must_use]
    pub fn drawn(&self) -> Option<&Drawn> {
        self.cells.as_ref().map(|cells| &cells.drawn)
    }
}

/// The evidence of an extraction's sizes alone, as a test of the comparison
/// gives them.
#[cfg(test)]
impl From<Sizes> for Evidence {
    fn from(sizes: Sizes) -> Evidence {
        Evidence {
            sizes,
            ..Default::default()
        }
    }
}

/// The cells `bytes`, a `Library`'s, of `package`'s top module on `pdk`, and
/// their units, as `Evidence::of` reads them; a ValueError, as the matching
/// check's of its library, where they aren't.
fn cells_of(bytes: &[u8], package: &Package, pdk: &Pdk) -> Result<Cells, Raised> {
    let refused = |words: &dyn std::fmt::Display| {
        Raised::new("ValueError", format!("the layout's cells: {words}"))
    };
    let tree = Tree::read(bytes.to_vec()).map_err(|why| refused(&why))?;
    let library = tree.library();
    if library.top != package.top {
        return Err(refused(&format_args!(
            "they are of {}, not of the circuit's top module, {}",
            library.top, package.top
        )));
    }
    if library.pdk != pdk.name {
        return Err(refused(&format_args!(
            "they are drawn on {}, not on {}",
            library.pdk, pdk.name
        )));
    }
    let drawn = Drawn::of(&tree).map_err(|overflow| refused(&overflow))?;
    Ok(Cells { tree, drawn })
}

/// The extracted cells and the layout rules of a PDK, by which a layout's
/// fingers are recognised, and what the attribution reads of a block's
/// extraction and cells (`Evidence`): its passives' sizes, and its cards'
/// points and the units that hold them.
#[derive(Clone, Debug)]
pub struct Sizing<'a> {
    pub(crate) extracted_cells: HashMap<String, String>,
    rules: &'a LayoutRules,
    evidence: &'a Evidence,
}

impl<'a> Sizing<'a> {
    /// The extracted-cell mappings and the layout rules of `pdk`, and
    /// `evidence`.
    #[must_use]
    pub fn of(pdk: &'a Pdk, evidence: &'a Evidence) -> Sizing<'a> {
        Sizing {
            extracted_cells: crate::report::extracted_cells(pdk),
            rules: &pdk.layout,
            evidence,
        }
    }

    /// The size of the extracted card named `card`, where the typed result
    /// gives one.
    fn size(&self, card: &str) -> Option<DeviceSize> {
        let &(width_nm, length_nm) = self.evidence.sizes().get(card)?;
        Some(DeviceSize {
            width_nm,
            length_nm,
        })
    }
}

/// Whole-nanometer passive size used to match extracted cards to schematic devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct DeviceSize {
    width_nm: i64,
    length_nm: i64,
}

impl DeviceSize {
    fn describe(self) -> String {
        format!(
            "{} by {} um",
            format_um::format_um(self.width_nm),
            format_um::format_um(self.length_nm)
        )
    }
}

/// Attribution result for one extracted card: which schematic device flat names
/// supply its current and how many identical cards share their sum (`amperes / copies`),
/// none of a MOSFET's card whose current isn't known, as its owner isn't; and which of
/// them the card is (`Owner`).
#[derive(Clone, Debug)]
pub(crate) struct CardAllocation {
    pub(crate) members: HashSet<String>,
    pub(crate) copies: usize,
    pub(crate) owner: Owner,
}

/// Which of the devices on its nets an extracted card is: the one device of
/// its sub-pool, or of a sub-pool of several passives or MOSFETs, the one
/// whose drawn unit holds the card's point (`owners`); none of diodes' cards
/// in parallel, which no record of the drawing tells apart (`Pooled`); a
/// dummy's, which is no device of the schematic's (`Dummy`); or why a
/// sub-pool's cards aren't told apart (`Unowned`), shared by its cards.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Owner {
    Member(String),
    Pooled,
    Dummy,
    Unowned(Rc<Unowned>),
}

/// Why the cards of a sub-pool of devices in parallel aren't told apart:
/// evidence that the extraction or the cells lack, which leaves the drops
/// that read them unchecked (`Missing`), or evidence that contradicts
/// itself, a MirrorError of the drops that read them (`Contradicted`);
/// each the words that say so.
#[derive(Debug, PartialEq)]
pub(crate) enum Unowned {
    Missing(String),
    Contradicted(String),
}

/// Result of attributing extracted cards against a schematic package: one
/// per-card allocation (or deferred error) aligned with `cards`, plus deferred
/// per-net errors for any schematic parallel passive group, and any MOSFET in
/// parallel, with zero extracted cards.
pub(crate) struct Allocation {
    pub(crate) cards: Vec<Result<CardAllocation, Rc<str>>>,
    pub(crate) net_errors: HashMap<String, Rc<str>>,
}

/// Schematic device metadata in the flat netlist.
#[derive(Clone, Debug)]
struct SchematicInfo {
    kind: DeviceKind,
    /// Its path in the schematic, as a drawn unit names its device
    /// (`placed_passives::Placed`): "C1", "X1/C1".
    path: String,
    size: Option<DeviceSize>,
    multiplier: i32,
    /// For a capacitor, its flat `(top, bottom)` plate nets in order.
    cap_ends: Option<(String, String)>,
}

/// Key identifying a distinguishable schematic passive sub-pool inside a `net_names::matched` group.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum SubPoolKey {
    Capacitor {
        ends: (String, String),
        size: Option<DeviceSize>,
    },
    Resistor(Option<DeviceSize>),
}

impl SubPoolKey {
    fn describe(&self) -> String {
        match self {
            SubPoolKey::Capacitor {
                ends: (a, b),
                size: Some(sz),
            } => format!("plates ({a}, {b}), {}", sz.describe()),
            SubPoolKey::Capacitor {
                ends: (a, b),
                size: None,
            } => format!("plates ({a}, {b})"),
            SubPoolKey::Resistor(Some(sz)) => sz.describe(),
            SubPoolKey::Resistor(None) => "no size".to_string(),
        }
    }
}

/// The kind, whole-nm size, multiplier and path, and for a capacitor its
/// ordered flat plate nets, of every layout device of `walk`, the flat
/// schematic's devices (`net_names::schematic_devices_with_paths`), by its
/// flat netlist name.
fn schematic_info(walk: &[SchematicDevice<'_>]) -> HashMap<String, SchematicInfo> {
    (walk.iter())
        .filter_map(|device| Some((device.device.name.clone(), device_info(device)?)))
        .collect()
}

/// The `SchematicInfo` of a device of the walk, matching every
/// `device::Kind` variant explicitly; none of an ideal element or a device
/// without a kind.
fn device_info(walked: &SchematicDevice<'_>) -> Option<SchematicInfo> {
    let sized = |width_nm: i64, length_nm: i64| {
        (width_nm > 0 && length_nm > 0).then_some(DeviceSize {
            width_nm,
            length_nm,
        })
    };
    let info = |kind, size, multiplier, cap_ends| SchematicInfo {
        kind,
        path: walked.path.clone(),
        size,
        multiplier,
        cap_ends,
    };
    match walked.message.kind.as_ref()? {
        device::Kind::Mosfet(m) => Some(info(DeviceKind::Mosfet, None, m.multiplier, None)),
        device::Kind::PdkResistor(r) => Some(info(
            DeviceKind::Resistor,
            sized(r.width_nm, r.length_nm),
            r.multiplier,
            None,
        )),
        device::Kind::PdkCapacitor(c) => {
            let cap_ends = match walked.device.nets.as_slice() {
                [a, b] => Some((a.clone(), b.clone())),
                _ => None,
            };
            Some(info(
                DeviceKind::Capacitor,
                sized(c.width_nm, c.length_nm),
                c.multiplier,
                cap_ends,
            ))
        }
        device::Kind::PdkDiode(_) => Some(info(DeviceKind::Diode, None, 1, None)),
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_)
        | device::Kind::Switch(_) => None,
    }
}

/// Computes the per-card current allocation (or deferred refusal reason) for
/// every extracted card matched in `cards`, and validates every schematic
/// parallel passive group (including groups with zero matched extracted cards,
/// whose errors are deferred by flat net until drops solve one of their nets),
/// of a package's flat schematic `flat`, its devices with their paths and
/// by their keys (`compare::Schematic`), and of what `sizing` reads of the
/// block's extraction and cells.
pub(crate) fn allocate_cards(
    cards: &[ExtractedCard],
    flat: &Schematic<'_>,
    sizing: &Sizing,
) -> Result<Allocation, Raised> {
    let schematic = schematic_info(&flat.walk);
    let observing = Observing::of(cards, sizing.evidence, sizing.evidence.drawn());
    let transistors = flat.transistors(cards, sizing)?;
    let mut by_group: Vec<(&str, Vec<usize>)> = Vec::new();
    let mut group_at: HashMap<&str, usize> = HashMap::new();
    for (idx, card) in cards.iter().enumerate() {
        let slot = *group_at.entry(card.name.as_str()).or_insert_with(|| {
            by_group.push((card.name.as_str(), Vec::new()));
            by_group.len() - 1
        });
        by_group[slot].1.push(idx);
    }

    // Seed validation from the schematic's own parallel groups (the exact pool
    // keys that `net_names::matched` uses, `Schematic::keyed`) so a parallel
    // passive group with zero extracted cards is still caught and deferred to
    // every flat net it sits on.
    let mut missing_groups: BTreeMap<String, (Vec<String>, BTreeSet<String>)> = BTreeMap::new();
    for mut devices in flat.keyed() {
        if devices.len() <= 1 {
            continue;
        }
        devices.sort_by(|a, b| a.name.cmp(&b.name));
        let members: Vec<String> = devices.iter().map(|d| d.name.clone()).collect();
        let group_name = members.join("+");
        if group_at.contains_key(group_name.as_str()) {
            continue;
        }
        // Diodes ask for no card, and MOSFETs for theirs in `transistors`.
        let all_non_passive = members.iter().all(|m| {
            schematic.get(m).is_some_and(|info| {
                !matches!(info.kind, DeviceKind::Resistor | DeviceKind::Capacitor)
            })
        });
        if all_non_passive {
            continue;
        }
        let nets: BTreeSet<String> = devices
            .iter()
            .flat_map(|d| d.nets.iter().take(3).cloned())
            .collect();
        missing_groups.insert(group_name, (members, nets));
    }

    let mut net_errors: HashMap<String, Rc<str>> = HashMap::new();
    for (group_name, (members, nets)) in missing_groups {
        let reason: Rc<str> =
            missing_parallel_group_error(&group_name, &members, &schematic).into();
        for net in nets {
            net_errors.entry(net).or_insert_with(|| Rc::clone(&reason));
        }
    }
    for (net, reason) in &transistors.absent {
        (net_errors.entry(net.clone())).or_insert_with(|| Rc::clone(reason));
    }

    let mut out: Vec<Option<Result<CardAllocation, Rc<str>>>> = vec![None; cards.len()];
    for (group_name, indices) in by_group {
        let attributed = match transistors.pool(&indices) {
            Some(owners) => Ok(attributed_transistors(&owners)),
            None => attribute_group(group_name, &indices, cards, &schematic, sizing, &observing),
        };
        match attributed {
            Ok(allocations) => {
                for (idx, alloc) in indices.into_iter().zip(allocations) {
                    out[idx] = Some(Ok(alloc));
                }
            }
            Err(why) => {
                let reason: Rc<str> = why.into();
                for idx in indices {
                    out[idx] = Some(Err(Rc::clone(&reason)));
                }
            }
        }
    }
    Ok(Allocation {
        cards: out
            .into_iter()
            .map(|slot| slot.expect("every card belongs to one group"))
            .collect(),
        net_errors,
    })
}

/// Builds the deferred refusal message for a schematic parallel passive group
/// that has zero matched cards in the extracted netlist.
fn missing_parallel_group_error(
    group_name: &str,
    members: &[String],
    schematic: &HashMap<String, SchematicInfo>,
) -> String {
    let mut kinds: Vec<DeviceKind> = Vec::with_capacity(members.len());
    let mut expected: usize = 0;
    for m in members {
        let Some(info) = schematic.get(m) else {
            return format!("cannot attribute {group_name}: schematic has no device {m}");
        };
        kinds.push(info.kind);
        if info.multiplier <= 0 {
            return format!(
                "cannot attribute {group_name}: {m} has non-positive multiplier {}",
                info.multiplier
            );
        }
        let Some(sum) = expected.checked_add(info.multiplier as usize) else {
            return format!("cannot attribute {group_name}: multiplier sum overflow");
        };
        expected = sum;
    }
    if kinds.iter().any(|&k| k != kinds[0]) {
        return format!("cannot attribute {group_name}: parallel devices have mixed device kinds");
    }
    let unit_word = if expected == 1 { "unit" } else { "units" };
    format!(
        "cannot attribute {group_name}: {} have {expected} {unit_word} in the schematic, \
         but 0 in the extracted netlist",
        members.join(", ")
    )
}

/// Computes per-card attribution for one `net_names::matched` group (a single device or `A+B`).
fn attribute_group(
    group_name: &str,
    indices: &[usize],
    cards: &[ExtractedCard],
    schematic: &HashMap<String, SchematicInfo>,
    sizing: &Sizing,
    observing: &Observing<'_>,
) -> Result<Vec<CardAllocation>, String> {
    let members = &cards[indices[0]].members;
    let mut kinds: Vec<DeviceKind> = Vec::with_capacity(members.len());
    for m in members {
        let Some(info) = schematic.get(m) else {
            return Err(format!(
                "cannot attribute {group_name}: schematic has no device {m}"
            ));
        };
        kinds.push(info.kind);
    }
    let kind = kinds[0];
    if kinds.iter().any(|&k| k != kind) {
        return Err(format!(
            "cannot attribute {group_name}: parallel devices have mixed device kinds"
        ));
    }

    // A MOSFET alone on its nets and diodes share their current equally,
    // the cards of diodes in parallel none's own.
    if !matches!(kind, DeviceKind::Resistor | DeviceKind::Capacitor) {
        let all: HashSet<String> = members.iter().cloned().collect();
        let owner = match members.as_slice() {
            [one] => Owner::Member(one.clone()),
            _ => Owner::Pooled,
        };
        return Ok(vec![
            CardAllocation {
                members: all,
                copies: indices.len(),
                owner,
            };
            indices.len()
        ]);
    }

    // A singleton passive card needs no dimensions: no split and no parallel members.
    if members.len() == 1 && indices.len() == 1 {
        let single: HashSet<String> = [members[0].clone()].into();
        return Ok(vec![CardAllocation {
            members: single,
            copies: 1,
            owner: Owner::Member(members[0].clone()),
        }]);
    }

    let schematic_cell = &cards[indices[0]].extracted.cell;
    let parsed_sizes: Vec<Option<DeviceSize>> = (indices.iter())
        .map(|&idx| sizing.size(&cards[idx].extracted.name))
        .collect();
    // A size that the typed result gives is above 0 in each dimension, or
    // it tells no member apart: refused, as a size that it lacks is.
    let not_positive = (indices.iter().zip(&parsed_sizes)).find_map(|(&idx, size)| {
        size.filter(|size| size.width_nm <= 0 || size.length_nm <= 0)
            .map(|size| (idx, size))
    });
    if let Some((idx, size)) = not_positive {
        return Err(format!(
            "cannot attribute {group_name}: extracted card {} ({schematic_cell}) has a size of \
             {} by {} nm in the extraction's typed result, where a size is above 0",
            cards[idx].extracted.name, size.width_nm, size.length_nm
        ));
    }

    let known_count = parsed_sizes.iter().filter(|s| s.is_some()).count();
    if known_count > 0 && known_count < parsed_sizes.len() {
        let missing = indices
            .iter()
            .zip(&parsed_sizes)
            .find_map(|(&idx, s)| {
                s.is_none()
                    .then(|| format!("{} has no size", cards[idx].extracted.name))
            })
            .unwrap_or_default();
        return Err(format!(
            "cannot attribute {group_name}: some extracted cards have sizes and others do not ({missing})"
        ));
    }

    // Multiple cards of one schematic passive: unsized cards (e.g. synthetic fixtures)
    // and uniform-size cards split equally; differing card sizes within one device
    // are refused rather than guessed with a simplified model.
    if members.len() == 1 {
        let single: HashSet<String> = [members[0].clone()].into();
        if known_count == parsed_sizes.len() {
            let distinct: BTreeSet<DeviceSize> = parsed_sizes.iter().flatten().copied().collect();
            if distinct.len() > 1 {
                let listed: Vec<String> = distinct.into_iter().map(DeviceSize::describe).collect();
                return Err(format!(
                    "cannot attribute {group_name}: extracted cards differ in size ({}); \
                     model-based current splitting across unequal cards of one device isn't supported",
                    listed.join(", ")
                ));
            }
        }
        return Ok(vec![
            CardAllocation {
                members: single,
                copies: indices.len(),
                owner: Owner::Member(members[0].clone()),
            };
            indices.len()
        ]);
    }

    // Parallel schematic passives (A+B): partition schematic members into
    // distinguishable sub-pools by size and, for capacitors, ordered flat plate nets.
    let mut subpools: BTreeMap<SubPoolKey, Vec<String>> = BTreeMap::new();
    for m in members {
        let info = &schematic[m];
        let key = match kind {
            DeviceKind::Capacitor => {
                let Some(ends) = info.cap_ends.clone() else {
                    return Err(format!(
                        "cannot attribute {group_name}: capacitor {m} has no plate nets"
                    ));
                };
                SubPoolKey::Capacitor {
                    ends,
                    size: info.size,
                }
            }
            DeviceKind::Resistor => SubPoolKey::Resistor(info.size),
            DeviceKind::Mosfet | DeviceKind::Diode => unreachable!("handled above"),
        };
        subpools.entry(key).or_default().push(m.clone());
    }

    // Cards without sizes, which parallel passives can't be told apart
    // without, whether or not the schematic's sizes differ.
    if known_count == 0 {
        return Err(format!(
            "cannot attribute {group_name}: extracted card {} ({schematic_cell}) has no size \
             in the extraction's typed result",
            cards[indices[0]].extracted.name
        ));
    }

    if let Some(missing) = members.iter().find(|m| schematic[*m].size.is_none()) {
        return Err(format!(
            "cannot attribute {group_name}: schematic device {missing} has no dimensions"
        ));
    }

    let sizes: Vec<DeviceSize> = parsed_sizes.into_iter().flatten().collect();

    assign_subpools(
        group_name, indices, cards, schematic, &subpools, kind, &sizes, observing,
    )
}

/// Assigns each card in `indices` to its exact schematic passive sub-pool in `subpools`,
/// refusing any card matching no sub-pool and any sub-pool whose extracted card count
/// disagrees with the sum of its members' schematic multipliers; and gives each card
/// its owner, a sub-pool of one member's, or of several, by `owners`.
#[allow(clippy::too_many_arguments)]
fn assign_subpools(
    group_name: &str,
    indices: &[usize],
    cards: &[ExtractedCard],
    schematic: &HashMap<String, SchematicInfo>,
    subpools: &BTreeMap<SubPoolKey, Vec<String>>,
    kind: DeviceKind,
    sizes: &[DeviceSize],
    observing: &Observing<'_>,
) -> Result<Vec<CardAllocation>, String> {
    let mut bucket: BTreeMap<SubPoolKey, Vec<usize>> = BTreeMap::new();
    for (pos, &idx) in indices.iter().enumerate() {
        let size = Some(sizes[pos]);
        let key = match kind {
            DeviceKind::Capacitor => SubPoolKey::Capacitor {
                ends: card_cap_ends(&cards[idx], group_name)?,
                size,
            },
            DeviceKind::Resistor => SubPoolKey::Resistor(size),
            DeviceKind::Mosfet | DeviceKind::Diode => unreachable!("handled above"),
        };
        if !subpools.contains_key(&key) {
            let expected: Vec<String> = subpools.keys().map(SubPoolKey::describe).collect();
            return Err(format!(
                "cannot attribute {group_name}: extracted card {} ({}, {}) matches no schematic member (schematic has {})",
                cards[idx].extracted.name,
                cards[idx].extracted.cell,
                key.describe(),
                expected.join(", ")
            ));
        }
        bucket.entry(key).or_default().push(pos);
    }

    let mut allocations: Vec<Option<CardAllocation>> = vec![None; indices.len()];
    for (key, pool_members) in subpools {
        let mut expected: usize = 0;
        for m in pool_members {
            let mult = schematic[m].multiplier;
            if mult <= 0 {
                return Err(format!(
                    "cannot attribute {group_name}: {m} has non-positive multiplier {mult}"
                ));
            }
            expected = expected
                .checked_add(mult as usize)
                .ok_or_else(|| format!("cannot attribute {group_name}: multiplier sum overflow"))?;
        }
        let positions = bucket.get(key).map(Vec::as_slice).unwrap_or(&[]);
        if positions.len() != expected {
            let verb = if pool_members.len() > 1 {
                "have"
            } else {
                "has"
            };
            let unit_word = if expected == 1 { "unit" } else { "units" };
            return Err(format!(
                "cannot attribute {group_name}: {} ({}) {verb} {expected} {unit_word} in the schematic, \
                 but {} in the extracted netlist",
                pool_members.join(", "),
                key.describe(),
                positions.len()
            ));
        }
        let set: HashSet<String> = pool_members.iter().cloned().collect();
        let copies = positions.len();
        let owners: Vec<Owner> = match pool_members.as_slice() {
            [one] => vec![Owner::Member(one.clone()); copies],
            _ => {
                let of: Vec<&ExtractedCard> =
                    positions.iter().map(|&pos| &cards[indices[pos]]).collect();
                // A passive draws as many strips or plates as its multiplier.
                let pooled: Vec<Pooled<'_>> = (pool_members.iter())
                    .map(|member| Pooled {
                        name: member,
                        path: &schematic[member].path,
                        units: i64::from(schematic[member].multiplier),
                    })
                    .collect();
                let words = Units {
                    counted: "its multiplier",
                    unit: "strip or plate",
                };
                match owners(&pooled, &of, &words, observing) {
                    Ok(found) => found.into_iter().map(Owner::Member).collect(),
                    Err(why) => vec![Owner::Unowned(Rc::new(why)); copies],
                }
            }
        };
        for (&pos, owner) in positions.iter().zip(owners) {
            allocations[pos] = Some(CardAllocation {
                members: set.clone(),
                copies,
                owner,
            });
        }
    }
    Ok(allocations.into_iter().map(Option::unwrap).collect())
}

/// Whose each extracted card of MOSFETs in parallel on the same nets is, a
/// placed block's too, or of a MOSFET that a dummy is in parallel with.
#[derive(Debug, Default)]
pub(crate) struct Transistors {
    /// By the card's place among the extracted ones; a card of a MOSFET
    /// alone on its nets, which is its own, is none of them.
    owners: HashMap<usize, Owner>,
    /// Why a net can't be read: a MOSFET in parallel on it without any card.
    pub(crate) absent: BTreeMap<String, Rc<str>>,
}

impl Transistors {
    /// Whose the extracted card at `at` is, where MOSFETs, or one and a
    /// dummy, are in parallel on its nets.
    pub(crate) fn owner(&self, at: usize) -> Option<&Owner> {
        self.owners.get(&at)
    }

    /// The owners of a pool's cards, at `indices`, where it has them.
    fn pool(&self, indices: &[usize]) -> Option<Vec<&Owner>> {
        indices.iter().map(|at| self.owner(*at)).collect()
    }
}

/// The attribution of the cards of a pool of MOSFETs, whose they are,
/// `owners`: each takes its share of its own device's current, one of as
/// many as the device's fingers times its multiplier, which `transistors`
/// held its cards to.
fn attributed_transistors(owners: &[&Owner]) -> Vec<CardAllocation> {
    let mut copies: HashMap<&str, usize> = HashMap::new();
    for owner in owners {
        if let Owner::Member(device) = owner {
            *copies.entry(device).or_default() += 1;
        }
    }
    (owners.iter())
        .map(|&owner| {
            let (members, copies) = match owner {
                Owner::Member(device) => ([device.clone()].into(), copies[device.as_str()]),
                Owner::Pooled | Owner::Dummy | Owner::Unowned(_) => (HashSet::new(), 1),
            };
            CardAllocation {
                members,
                copies,
                owner: owner.clone(),
            }
        })
        .collect()
}

/// The fingers recognised in a layout's cells, and of each dummy among them,
/// by its flat name, its path and its count of them.
struct Fingers {
    drawn: Drawn,
    dummies: HashMap<String, (String, i64)>,
}

/// The fingers of `tree`'s cells, of `package`, by the PDK's layout `rules`;
/// or why they aren't its MOSFETs', in the recognition's words.
fn fingers(tree: &Tree, package: &Package, rules: &LayoutRules) -> Result<Fingers, String> {
    let found = tree_fingers::of_tree(tree, package, rules).map_err(|refused| match refused {
        tree_fingers::Refused::Overflow => cell_tree::Overflow.to_string(),
        tree_fingers::Refused::Fingers(error) => error.to_string(),
    })?;
    let each = (found.iter()).map(|f| (f.path.as_str(), f.device.as_str(), f.channel));
    let drawn = Drawn::of_fingers(tree, each);
    let mut dummies: HashMap<String, (String, i64)> = HashMap::new();
    for (finger, unit) in found.iter().zip(drawn.units()) {
        if finger.dummy {
            let flat = cell_tree::flat_name(&finger.path, &finger.device);
            (dummies.entry(flat))
                .or_insert_with(|| (unit.placed.device.clone(), 0))
                .1 += 1;
        }
    }
    Ok(Fingers { drawn, dummies })
}

/// Whose each of the extracted `cards` of MOSFETs in parallel is, of a
/// package's flat schematic `flat` and of what `sizing` reads of the block's
/// extraction and cells: the device of the recognised finger that holds the
/// card's point, or a dummy's, of the MOSFETs of one cell on the same four
/// nets and the dummies among them (`owners`). The fingers are recognised
/// only where such MOSFETs are.
///
/// # Errors
///
/// The refusal of the dummies' walk. Evidence that is missing or contradicts
/// itself is each card's (`Unowned`), as it is asked for by net: among it the
/// recognition's refusal, and other than a card a finger.
pub(crate) fn transistors(
    cards: &[ExtractedCard],
    flat: &Schematic<'_>,
    sizing: &Sizing<'_>,
) -> Result<Transistors, Raised> {
    let mut found = Transistors::default();
    // The MOSFETs of each cell on the same four nets, by their names, and how
    // many there are on each gate, source and drain, whatever their cells.
    let mut pools: BTreeMap<Vec<&str>, (&Key, Vec<Pooled<'_>>)> = BTreeMap::new();
    let mut beside: HashMap<(&str, &BTreeSet<String>), usize> = HashMap::new();
    for (key, at) in &flat.keyed {
        let Key::Mosfet(_, gate, _, ends) = key else {
            continue;
        };
        *beside.entry((gate, ends)).or_default() += at.len();
        let mut members: Vec<Pooled<'_>> = (at.iter())
            .filter_map(|&k| match &flat.walk[k].message.kind {
                Some(device::Kind::Mosfet(m)) => Some(Pooled {
                    name: &flat.walk[k].device.name,
                    path: &flat.walk[k].path,
                    units: i64::from(m.fingers) * i64::from(m.multiplier),
                }),
                _ => None,
            })
            .collect();
        members.sort_by_key(|member| member.name);
        let names = members.iter().map(|member| member.name).collect();
        pools.insert(names, (key, members));
    }
    let mut dummies: HashMap<Key, Vec<String>> = HashMap::new();
    let tree = (sizing.evidence.cells.as_ref()).map(|cells| &cells.tree);
    let reported = tree.map(tree_fingers::dummies_by_module);
    if let Some(reported) = reported.filter(|reported| !reported.is_empty()) {
        for dummy in net_names::dummy_devices(flat.package, &reported)? {
            let key = dummy.key(&flat.mosfets, &flat.diodes);
            dummies.entry(key).or_default().push(dummy.name);
        }
    }
    let mut cards_of: HashMap<Vec<&str>, Vec<usize>> = HashMap::new();
    for (at, card) in cards.iter().enumerate() {
        let names = card.members.iter().map(String::as_str).collect();
        cards_of.entry(names).or_default().push(at);
    }
    let recognised = LazyCell::new(|| {
        tree.map(|tree| fingers(tree, flat.package, sizing.rules))
            .transpose()
    });
    let observing = LazyCell::new(|| {
        let drawn = (recognised.as_ref().ok()).and_then(Option::as_ref);
        Observing::of(cards, sizing.evidence, drawn.map(|fingers| &fingers.drawn))
    });
    for (names, (key, mut members)) in pools {
        let Key::Mosfet(_, gate, _, ends) = key else {
            unreachable!("a MOSFET's key");
        };
        let at = cards_of.get(&names).map_or(&[][..], Vec::as_slice);
        let among = dummies.get(key);
        if at.is_empty() {
            if beside[&(gate.as_str(), ends)] > 1 {
                let why: Rc<str> = miscounted(&members, 0).into();
                for net in ends.iter().chain([gate]) {
                    (found.absent.entry(net.clone())).or_insert_with(|| Rc::clone(&why));
                }
            }
            continue;
        }
        if members.len() == 1 && among.is_none() {
            continue;
        }
        let owners = match &*recognised {
            Err(why) => Err(Unowned::Contradicted(format!("{}: {why}", apart(&members)))),
            Ok(fingers) => {
                if let Some(fingers) = fingers {
                    let drawn = (among.into_iter().flatten())
                        .filter_map(|name| Some((name, fingers.dummies.get(name)?)));
                    members.extend(drawn.map(|(name, (path, units))| Pooled {
                        name,
                        path,
                        units: *units,
                    }));
                }
                let of: Vec<&ExtractedCard> = at.iter().map(|&k| &cards[k]).collect();
                let count: i128 = members.iter().map(|m| i128::from(m.units)).sum();
                let cards = of.len() as i128;
                // Without the cells, cards past the devices' may be dummies'.
                if cards < count || (cards > count && fingers.is_some()) {
                    Err(Unowned::Contradicted(miscounted(&members, of.len())))
                } else {
                    let words = Units {
                        counted: "its fingers times its multiplier",
                        unit: "finger",
                    };
                    owners(&members, &of, &words, &observing)
                }
            }
        };
        let of_device = |name: String| {
            if names.contains(&name.as_str()) {
                Owner::Member(name)
            } else {
                Owner::Dummy
            }
        };
        let owners: Vec<Owner> = match owners {
            Ok(owned) => owned.into_iter().map(of_device).collect(),
            Err(why) => vec![Owner::Unowned(Rc::new(why)); at.len()],
        };
        found.owners.extend(at.iter().copied().zip(owners));
    }
    Ok(found)
}

/// Why `members`, MOSFETs in parallel, are without a card of each of their
/// fingers, of which the extracted netlist has `cards`.
fn miscounted(members: &[Pooled<'_>], cards: usize) -> String {
    let count: i128 = members.iter().map(|m| i128::from(m.units)).sum();
    let word = if cards == 1 { "card" } else { "cards" };
    format!(
        "the extracted netlist has {cards} {word} of {}, in parallel on the same nets, whose \
         fingers are {count}",
        listed(&paths_of(members))
    )
}

/// A device of a sub-pool: its flat name, its path in the schematic, and how
/// many units it draws.
struct Pooled<'a> {
    name: &'a str,
    path: &'a str,
    units: i64,
}

fn paths_of(members: &[Pooled<'_>]) -> Vec<String> {
    members.iter().map(|m| m.path.to_string()).collect()
}

/// That the cards of `members` can't be told apart.
fn apart(members: &[Pooled<'_>]) -> String {
    format!(
        "the cards of {}, in parallel on the same nets, can't be told apart",
        listed(&paths_of(members))
    )
}

/// The words of what a member of a sub-pool draws: its count of units, "its
/// multiplier", and a unit, "strip or plate".
struct Units<'a> {
    counted: &'a str,
    unit: &'a str,
}

/// What tells the cards of devices in parallel apart (`owners`): what the
/// comparison reads of the block's extraction and cells (`Evidence`), how
/// many of the extracted netlist's cards that are schematic devices bear
/// each name, the units of the devices' kind that the cells draw, and how
/// many of each device, by its path, counted the first time that a sub-pool
/// asks.
struct Observing<'a> {
    evidence: &'a Evidence,
    named: HashMap<&'a str, usize>,
    drawn: Option<&'a Drawn>,
    counted: OnceCell<HashMap<&'a str, usize>>,
}

impl<'a> Observing<'a> {
    fn of(
        cards: &'a [ExtractedCard],
        evidence: &'a Evidence,
        drawn: Option<&'a Drawn>,
    ) -> Observing<'a> {
        let mut named: HashMap<&str, usize> = HashMap::new();
        for card in cards {
            *named.entry(card.extracted.name.as_str()).or_default() += 1;
        }
        Observing {
            evidence,
            named,
            drawn,
            counted: OnceCell::new(),
        }
    }

    /// How many units of the device `path` the cells draw; none without
    /// cells.
    fn drawn_of(&self, path: &str) -> usize {
        let counted = self.counted.get_or_init(|| {
            let mut counted: HashMap<&str, usize> = HashMap::new();
            for unit in self.drawn.map_or(&[][..], Drawn::units) {
                *counted.entry(unit.placed.device.as_str()).or_default() += 1;
            }
            counted
        });
        counted.get(path).copied().unwrap_or(0)
    }
}

/// Whose each of `cards` is, by its flat name, the cards of a sub-pool of
/// the devices in parallel `members`: MOSFETs and dummies of one cell on the
/// same nets, or passives on the same nets with the same size and, of
/// capacitors, plates the same way round, which nothing electrical tells
/// apart. Of each card, it is the member of the one unit of the whole
/// drawing that holds the card's point, Magic's corner of it
/// (`Evidence::points`; `placed_passives::Drawn::holding`), a unit of one
/// of the members, every card told before any is. Each unit is one card's
/// and each member draws as many units as it counts, so that, the
/// sub-pool's cards being as many as its members' units (`assign_subpools`,
/// `transistors`), each member owns as many cards.
///
/// # Errors
///
/// Why they aren't told apart (`Unowned`): evidence that is missing, a card
/// without a point, cells not given, or a member drawn in a cell that
/// records no unit, of a drawing before the record or drawn elsewhere; or
/// evidence that contradicts itself, a card's name borne twice or given
/// several points, a member of a recorded cell drawing other than its
/// count of units, a point in several units or in another device's,
/// two points in one unit, or, where every member's cell records its units,
/// a point in no unit. Every contradiction that the evidence at hand shows
/// comes before missing evidence, the counts of the members whose cells
/// record them and the points in recorded units among it.
fn owners(
    members: &[Pooled<'_>],
    cards: &[&ExtractedCard],
    units: &Units<'_>,
    observing: &Observing<'_>,
) -> Result<Vec<String>, Unowned> {
    let apart = apart(members);
    let contradicted = |why: String| Unowned::Contradicted(format!("{apart}: {why}"));
    // The first evidence found missing, which waits on every contradiction.
    let mut lacking: Option<String> = None;
    let mut points = Vec::with_capacity(cards.len());
    for card in cards {
        let name = card.extracted.name.as_str();
        let named = observing.named.get(name).copied().unwrap_or(0);
        if named > 1 {
            return Err(contradicted(format!(
                "{named} cards of the extracted netlist are named {name}"
            )));
        }
        match observing.evidence.points(name) {
            [] => {
                lacking.get_or_insert_with(|| {
                    format!("the extraction gives the card {name} no point")
                });
                points.push(None);
            }
            [point] => points.push(Some(*point)),
            several => {
                return Err(contradicted(format!(
                    "the extraction gives the card {name} {} points",
                    several.len()
                )));
            }
        }
    }
    let missing = |why: String| Unowned::Missing(format!("{apart}, as {why}"));
    let Some(drawn) = observing.drawn else {
        return Err(missing(lacking.unwrap_or_else(|| {
            "the layout's cells, whose units hold the cards' points, aren't given".to_string()
        })));
    };
    // Each member's cell records its units, or none, as a cell drawn before
    // the record or drawn elsewhere: then its units are unknown, and a
    // point in no unit may be one of them.
    let mut unrecorded = false;
    for &Pooled {
        path, units: count, ..
    } in members
    {
        let placed = circuit_references::join(&Reference::split(path).path);
        let cell = if placed.is_empty() {
            "the top cell".to_string()
        } else {
            format!("the cell of {placed}")
        };
        let absent = match drawn.placements().iter().find(|p| *p.path == placed) {
            None => Some(format!("{cell}, which draws {path}, is drawn elsewhere")),
            Some(placement) if !placement.recorded => Some(format!(
                "{cell}, which draws {path}, records no {} that it draws",
                units.unit
            )),
            Some(_) => None,
        };
        if let Some(why) = absent {
            unrecorded = true;
            lacking.get_or_insert(why);
            continue;
        }
        let has = observing.drawn_of(path);
        if i64::try_from(has) != Ok(count) {
            return Err(contradicted(format!(
                "{path}'s drawn units are {has}, of {} {count}",
                units.counted
            )));
        }
    }
    let of: HashMap<&str, &str> = members.iter().map(|m| (m.path, m.name)).collect();
    let held = drawn.holding(points.iter().copied(), |device| of.contains_key(device));
    let device = |unit: usize| drawn.units()[unit].placed.device.as_str();
    let mut taken: HashMap<usize, &str> = HashMap::new();
    let mut found = Vec::with_capacity(cards.len());
    for ((card, point), holding) in cards.iter().zip(&points).zip(held) {
        let name = card.extracted.name.as_str();
        let Some((x, y)) = point else {
            continue;
        };
        let at = format!("the point of the card {name}, ({x}, {y}) nm,");
        let unit = match holding {
            Holding::Held(unit) => unit,
            // Of a member whose cell records no unit, perhaps.
            Holding::Outside if unrecorded => continue,
            Holding::Outside => {
                return Err(contradicted(format!(
                    "{at} is in no unit that the cells record"
                )));
            }
            Holding::Several(units) => {
                let devices: Vec<String> = units.iter().map(|&u| device(u).to_string()).collect();
                return Err(contradicted(format!(
                    "{at} is in {} units, of {}",
                    units.len(),
                    listed(&devices)
                )));
            }
            Holding::Elsewhere(unit) => {
                return Err(contradicted(format!(
                    "{at} is in a unit of {}",
                    device(unit)
                )));
            }
            Holding::Missing => unreachable!("a card's point"),
        };
        if let Some(other) = taken.insert(unit, name) {
            return Err(contradicted(format!(
                "the points of the cards {other} and {name} are in one unit, of {}",
                device(unit)
            )));
        }
        found.push(of[device(unit)].to_string());
    }
    match lacking {
        Some(why) => Err(missing(why)),
        None => Ok(found),
    }
}

fn card_cap_ends(card: &ExtractedCard, group_name: &str) -> Result<(String, String), String> {
    match card.extracted.nets.as_slice() {
        [a, b] => Ok((a.clone(), b.clone())),
        other => Err(format!(
            "cannot attribute {group_name}: extracted capacitor card {} has {} terminals, expected 2",
            card.extracted.name,
            other.len()
        )),
    }
}
