// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rows' declarations, as rows/declarations.py and rows/native.py make
//! them: their values ([`Transistors`], [`Taps`], [`Resistors`],
//! [`Capacitors`], [`Diodes`], and [`Instances`], a row of cells, with the [`Meet`]s
//! and [`LineUp`]s between rows of cells, which no Python states), a row's
//! pattern ([`parse_row`]), what each constructor refuses, and each
//! declaration written as the code that makes it.
//!
//! A check returns what is wrong, its [`Wrong`], which the caller puts
//! after what it called: Python's `row` and `tap` after the call and the
//! line that wrote it, a stick diagram at the place of the statement.

use ledare_literals::quoted;

use crate::text::{Value, quote, split, strs_code};

/// The marks between two neighbours of a row, the devices' own: one that
/// shares their diffusion, stepped where their widths differ, one that
/// keeps it apart, and one that shares it as the first does and keeps the
/// shared region's contact.
pub use devices::mos::{BREAK, KEEP, SHARE};

/// The marks between neighbours, as a row string writes them.
pub const MARKS: [&str; 3] = [SHARE, BREAK, KEEP];
/// A row string's glyphs between names: the axis and the marks.
const GLYPHS: [&str; 4] = ["|", SHARE, BREAK, KEEP];

/// What is wrong with a declaration, and what would be valid: the end of
/// its error, which the caller begins with what was called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wrong(pub String);

impl std::fmt::Display for Wrong {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn wrong<T>(text: impl Into<String>) -> Result<T, Wrong> {
    Err(Wrong(text.into()))
}

/// A row's pattern: the left side, the whole row or the left half of a
/// mirrored one, the right half if it has an axis, and the marks between
/// the left side's neighbours, none where it has no mark.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub left: Vec<String>,
    pub right: Option<Vec<String>>,
    pub marks: Vec<String>,
}

impl Pattern {
    /// Its devices, left to right.
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.left.iter().chain(self.right.iter().flatten())
    }
}

/// Where a declaration was written, "ota_layout.py:31"; None, or "", where
/// no message can name it.
pub type Source = Option<String>;

/// A row of transistors, as `Transistors` holds it (declarations.py): its
/// pattern's sides and marks, and its options as Python gave them, which
/// `row` checks and the rows' checks check again where a row was made
/// otherwise.
/// Mirrored: `ledare.layout.rows.declarations.Transistors`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transistors {
    pub name: String,
    pub left: Vec<String>,
    pub right: Option<Vec<String>>,
    pub marks: Vec<String>,
    pub sd: Value,
    pub dummies: Value,
    pub butted: Value,
    pub source: Source,
}

impl Transistors {
    /// Its devices, left to right.
    pub fn names(&self) -> impl Iterator<Item = &String> {
        self.left.iter().chain(self.right.iter().flatten())
    }
}

/// A row of taps, as `Taps` holds it (declarations.py).
/// Mirrored: `ledare.layout.rows.declarations.Taps`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taps {
    pub name: String,
    pub net: String,
    pub rail_width: Value,
    pub contact_rows: Value,
    pub width: Value,
    pub ring: String,
    pub around: String,
    pub source: Source,
}

impl Taps {
    /// A row of taps on `net`, with every option at its default, as
    /// `Taps(net)` makes it, from nowhere (`source=None`).
    pub fn on(net: &str) -> Taps {
        Taps {
            name: String::new(),
            net: net.to_string(),
            rail_width: Value::None,
            contact_rows: Value::Int(1),
            width: Value::None,
            ring: String::new(),
            around: String::new(),
            source: None,
        }
    }
}

/// A row of transistors or of taps, which the rows' checks check.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CellRow {
    Taps(Taps),
    Transistors(Transistors),
}

impl CellRow {
    /// The declaration as the code that makes it.
    pub fn code(&self) -> String {
        match self {
            CellRow::Taps(taps) => taps_repr(taps),
            CellRow::Transistors(row) => transistors_repr(row),
        }
    }
}

/// An item that a declaration's call was given among rows: a row of
/// transistors or of taps, or anything else, by its value.
// A few per ring, read once each: a box would cost an allocation each for
// no saving.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Item {
    Row(CellRow),
    Other(Value),
}

impl Item {
    fn code(&self) -> String {
        match self {
            Item::Row(row) => row.code(),
            Item::Other(value) => value.code(),
        }
    }
}

/// A row of resistors, as native.py's `Resistors` holds it.
/// Mirrored: `ledare.layout.rows.native.Resistors`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resistors {
    pub left: Vec<String>,
    pub right: Option<Vec<String>>,
    pub name: Value,
    /// The side of the resistors that their own substrate tap stands on,
    /// as given: "down" or "up".
    pub tap: Value,
    /// The resistors drawn upside down, as Python gave them: a str, which
    /// is refused, or a collection of names, as written in its code.
    pub flipped: Value,
    /// The names of `flipped`, where it is no str.
    pub flipped_names: Vec<String>,
    /// The resistors turned a quarter, counterclockwise, each by its name
    /// and its turn, 90 or 270, in the order given: each lies across, its
    /// ends at its left and its right ([`check_turned_resistors`]).
    pub turned: Vec<(String, i64)>,
    /// Where it was written, which its refusals stand after, as a row of
    /// transistors' do.
    pub source: Source,
}

impl Resistors {
    /// Its resistors, left to right.
    pub fn names(&self) -> Vec<String> {
        self.left
            .iter()
            .chain(self.right.iter().flatten())
            .cloned()
            .collect()
    }
}

/// A row of one capacitor, as native.py's `Capacitors` holds it.
/// Mirrored: `ledare.layout.rows.native.Capacitors`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Capacitors {
    pub names: Vec<String>,
    pub name: Value,
    pub contacts: Value,
    /// Its capacitor turned counterclockwise, by its name and its turn, 90,
    /// 180 or 270, once at most: its drawing turned about its origin, the
    /// side of its bottom plate's cuts that `contacts` states turning with
    /// it ([`check_turned_capacitors`]).
    pub turned: Vec<(String, i64)>,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

/// A row of one diode, as native.py's `Diodes` holds it (Stick's and a
/// script's `diodes`; declarations.proto's `Diodes`).
/// Mirrored: `ledare.layout.rows.native.Diodes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diodes {
    pub names: Vec<String>,
    pub name: Value,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

/// An empty place of a row of capacitor units' pattern, which keeps its
/// pitch and draws nothing.
pub const EMPTY_PLACE: &str = "-";

/// A row of capacitor units, as native.py's `CapacitorUnits` holds it
/// (declarations.proto's `CapacitorUnits`): `places`, the whole row or a
/// mirrored row's left half, and `right`, a mirrored row's right half, as
/// many places, an empty place mirroring an empty place; at each place a
/// capacitor's name or [`EMPTY_PLACE`]; the side that its units' legs leave
/// from as given, "down" or "up"; and its capacitors turned, by name,
/// counterclockwise, each unit of one about its own centre.
/// Mirrored: `ledare.layout.rows.native.CapacitorUnits`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapacitorUnits {
    pub places: Vec<String>,
    pub right: Option<Vec<String>>,
    pub name: Value,
    pub legs: Value,
    pub turned: Vec<(String, i64)>,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

impl CapacitorUnits {
    /// Its capacitors, each once, in the order of their first places.
    pub fn names(&self) -> Vec<String> {
        let mut found: Vec<String> = Vec::new();
        for place in self.places.iter().chain(self.right.iter().flatten()) {
            if place != EMPTY_PLACE && !found.contains(place) {
                found.push(place.clone());
            }
        }
        found
    }
}

/// Every place of a row of capacitor units, left to right: `places` alone
/// where it has no axis, else `places` then `right`.
pub fn unit_places_all(row: &CapacitorUnits) -> Vec<String> {
    row.places
        .iter()
        .chain(row.right.iter().flatten())
        .cloned()
        .collect()
}

/// How many units of `capacitor` a row of units, `row`, draws.
pub fn unit_count(row: &CapacitorUnits, capacitor: &str) -> usize {
    row.places
        .iter()
        .chain(row.right.iter().flatten())
        .filter(|p| *p == capacitor)
        .count()
}

/// Each capacitor of a mirrored row of units and its mirror image, the one at
/// the mirrored place of the other half, skipping empty places, in the order
/// of a dict filled from the left half; none for a row without an axis; or
/// what is wrong where a capacitor mirrors onto two different capacitors.
pub fn unit_images(row: &CapacitorUnits) -> Result<Vec<(String, String)>, Wrong> {
    let Some(right) = &row.right else {
        return Ok(Vec::new());
    };
    let mut found = InOrder::default();
    for (a, b) in row.places.iter().zip(right.iter().rev()) {
        if a == EMPTY_PLACE || b == EMPTY_PLACE {
            continue;
        }
        for (from, to) in [(a, b), (b, a)] {
            if let Some((_, existing)) = found.0.iter().find(|(k, _)| k == from) {
                if existing != to {
                    return wrong(format!(
                        "{from} is mirrored to {existing} and to {to}; every unit of a capacitor \
                         must mirror onto units of one capacitor"
                    ));
                }
            } else {
                found.insert(from.clone(), to.clone());
            }
        }
    }
    Ok(found.0)
}

/// The turn of `capacitor`'s units in a row of units, `row`, 0 where it
/// turns none.
pub fn unit_turn(row: &CapacitorUnits, capacitor: &str) -> i64 {
    row.turned
        .iter()
        .find(|(n, _)| n == capacitor)
        .map_or(0, |(_, a)| *a)
}

/// A row of cells, the schematic's instances by name, as native.py's
/// `Instances` holds it (Stick's `cells`; declarations.proto's
/// `Instances`): `left`, the whole row or a mirrored row's left half, and
/// `right`, a mirrored row's right half; the instances mirrored left to
/// right before they are turned; and each instance turned, by its name,
/// counterclockwise, in degrees, as given.
/// Mirrored: `ledare.layout.rows.native.Instances`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Instances {
    pub left: Vec<String>,
    pub right: Option<Vec<String>>,
    pub name: Value,
    pub mirrored: Vec<String>,
    pub turned: Vec<(String, i64)>,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

impl Instances {
    /// Its instances, left to right.
    pub fn names(&self) -> Vec<String> {
        self.left
            .iter()
            .chain(self.right.iter().flatten())
            .cloned()
            .collect()
    }
}

/// Which of a row of cells' cells a meet's pins are of: the whole row's,
/// or a mirrored row's left or right half's (declarations.proto's
/// `PinSet.Half`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    Whole,
    Left,
    Right,
}

/// One device or instance pin, optionally naming one site on a checked child
/// block (declarations.proto's `PinRef`): `device` (such as `"X3"`), `terminal`
/// (such as `"y"`), and optional `site` key (such as `"top"`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct PinRef {
    pub device: String,
    pub terminal: String,
    pub site: Option<String>,
}

impl PinRef {
    /// Constructs a bare pin reference without a site key.
    pub fn bare(device: impl Into<String>, terminal: impl Into<String>) -> Self {
        Self {
            device: device.into(),
            terminal: terminal.into(),
            site: None,
        }
    }

    /// Constructs a keyed site reference `site("device.terminal", "key")`.
    pub fn keyed(
        device: impl Into<String>,
        terminal: impl Into<String>,
        site: impl Into<String>,
    ) -> Self {
        Self {
            device: device.into(),
            terminal: terminal.into(),
            site: Some(site.into()),
        }
    }

    /// The circuit pin part, `device.terminal`, such as `"X3.y"`.
    pub fn pin_written(&self) -> String {
        format!("{}.{}", self.device, self.terminal)
    }

    /// Human-readable written form: `"X3.y"` for a bare pin, or
    /// `site("X3.y", "top")` for a keyed site.
    pub fn written(&self) -> String {
        match &self.site {
            None => self.pin_written(),
            Some(key) => format!("site({}, {})", quote(&self.pin_written()), quote(key)),
        }
    }

    /// Code literal form inside a filter list: `"X3.y"` for a bare pin, or
    /// `site("X3.y", "top")` for a keyed site.
    pub fn code(&self) -> String {
        match &self.site {
            None => quote(&self.pin_written()),
            Some(key) => format!("site({}, {})", quote(&self.pin_written()), quote(key)),
        }
    }
}

/// Which pins or sites of a row or half on a net a `contact_set` or `contacts`
/// selects (declarations.proto's `PinSet.filter`):
/// - `Only(pins)`: union of listed bare pins (each denoting its default
///   non-optional sites) and keyed `site(pin, key)` selectors.
/// - `Without(pins)`: default non-optional sites minus the listed selectors.
/// - `OnlySites(sites)`: expand each literal site key on every participating
///   pin of this net in the row/half.
/// - `WithoutSites(sites)`: default non-optional sites minus the expanded keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinFilter {
    Only(Vec<PinRef>),
    Without(Vec<PinRef>),
    OnlySites(Vec<String>),
    WithoutSites(Vec<String>),
}

impl PinFilter {
    /// The filter keyword (`"only"`, `"without"`, `"only_sites"`, or
    /// `"without_sites"`).
    pub fn keyword(&self) -> &'static str {
        match self {
            PinFilter::Only(_) => "only",
            PinFilter::Without(_) => "without",
            PinFilter::OnlySites(_) => "only_sites",
            PinFilter::WithoutSites(_) => "without_sites",
        }
    }

    /// Whether a legacy/unchecked `(device, terminal)` pair matches a whole-pin
    /// filter (`Only`/`Without` without site keys). Prefer
    /// [`resolve_pin_site_filter`] wherever placed site metadata is available.
    pub fn matches(&self, device: &str, terminal: &str) -> bool {
        let has = |pins: &[PinRef]| {
            pins.iter()
                .any(|p| p.device == device && p.terminal == terminal && p.site.is_none())
        };
        match self {
            PinFilter::Only(pins) => has(pins),
            PinFilter::Without(pins) => !has(pins),
            PinFilter::OnlySites(_) | PinFilter::WithoutSites(_) => false,
        }
    }

    /// Formats the filter entries for code representation (`only = [...]`, etc.).
    pub fn code_items(&self) -> Vec<String> {
        match self {
            PinFilter::Only(pins) | PinFilter::Without(pins) => {
                pins.iter().map(PinRef::code).collect()
            }
            PinFilter::OnlySites(sites) | PinFilter::WithoutSites(sites) => {
                sites.iter().map(|s| quote(s)).collect()
            }
        }
    }

    /// Formats the filter entries for diagnostic display.
    pub fn display_items(&self) -> Vec<String> {
        match self {
            PinFilter::Only(pins) | PinFilter::Without(pins) => {
                pins.iter().map(PinRef::written).collect()
            }
            PinFilter::OnlySites(sites) | PinFilter::WithoutSites(sites) => {
                sites.iter().map(|s| quote(s)).collect()
            }
        }
    }
}

/// One placed contact candidate on a target net in a row or half, used by
/// [`resolve_pin_site_filter`].
#[derive(Clone, Copy, Debug)]
pub struct SiteCandidate<'a> {
    /// Caller-chosen index identifying this contact in physical order.
    pub index: usize,
    /// Instance or device name (e.g. `"X1"`, `"R1"`).
    pub device: &'a str,
    /// Port or terminal name (e.g. `"vdd"`, `"a"`).
    pub terminal: &'a str,
    /// Site key on a checked child interface (`""` for single unnamed site or
    /// non-checked/device contact).
    pub site_key: &'a str,
    /// Whether this contact is an optional site (excluded from default sets).
    pub optional_site: bool,
    /// Whether this contact was projected from a checked `PhysicalInterface`.
    pub checked_site: bool,
}

/// Context describing the cells/devices in a row or half for rich filter error
/// messages (missing occurrence, missing pin, wrong net, device row refusal).
pub trait FilterScope {
    /// Human-readable description of the row or half (e.g. `"row upper"`,
    /// `"the left half of row arrays"`).
    fn scope_name(&self) -> String;
    /// Whether this row is a device row (transistors, resistors, capacitors,
    /// diodes, taps) rather than a row of block cells.
    fn is_device_row(&self) -> bool;
    /// Whether `device` is present in this row/half.
    fn has_device(&self, device: &str) -> bool;
    /// Nets connected to `(device, terminal)` in this row/half; empty if
    /// `device` has no such pin/port.
    fn pin_nets(&self, device: &str, terminal: &str) -> Vec<&str>;
}

/// Resolves an optional [`PinFilter`] over the placed `candidates` on `net` in
/// physical order, enforcing every pin- and site-filter rule:
/// - Default set omits `optional_site` contacts.
/// - Bare `PinRef` denotes its pin's part of the default set.
/// - Keyed `site(pin, key)` resolves against all sites (including optional),
///   rejecting stale keys even in `without`.
/// - `only_sites` / `without_sites` expand each literal site key on every
///   participating pin on `net` (including pins tied together), rejecting
///   device rows, unnamed sites, or missing keys with occurrence, local port,
///   and available names.
/// - Rejects optional sites in `without` or `without_sites`.
/// - Rejects duplicate or overlapping selections within the filter (allowing a
///   bare pin alongside one of its optional sites in `only`).
///
/// Returns the selected candidate `index` values in physical order, or an error
/// message. When `allow_empty_unfiltered` is true and `filter` is `None`, an
/// empty candidate list returns `Ok(Vec::new())`; when `filter` is `Some(_)`,
/// an empty result is returned as `Ok(Vec::new())` if `allow_empty_filtered` is
/// true (so row placement can format its standard empty-pins refusal) or as
/// `Err(...)` if `allow_empty_filtered` is false.
pub fn resolve_pin_site_filter(
    candidates: &[SiteCandidate<'_>],
    net: &str,
    filter: Option<&PinFilter>,
    scope: &dyn FilterScope,
    allow_empty_filtered: bool,
) -> Result<Vec<usize>, String> {
    let default_positions: Vec<usize> = candidates
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.optional_site)
        .map(|(pos, _)| pos)
        .collect();

    let Some(filter) = filter else {
        return Ok(default_positions
            .into_iter()
            .map(|pos| candidates[pos].index)
            .collect());
    };

    let format_available = |device: &str, terminal: &str| -> String {
        let names: Vec<String> = candidates
            .iter()
            .filter(|c| c.device == device && c.terminal == terminal && !c.site_key.is_empty())
            .map(|c| quote(c.site_key))
            .collect();
        if names.is_empty() {
            "none (unnamed site)".to_string()
        } else {
            names.join(", ")
        }
    };

    match filter {
        PinFilter::Only(list) | PinFilter::Without(list) => {
            let is_without = matches!(filter, PinFilter::Without(_));
            let keyword = filter.keyword();
            if list.is_empty() {
                return Err(format!(
                    "{keyword} names no pin: give one or more as \"instance.pin\""
                ));
            }
            let mut seen_refs: std::collections::BTreeSet<(&str, &str, Option<&str>)> =
                std::collections::BTreeSet::new();
            let mut selected_positions: std::collections::BTreeSet<usize> =
                std::collections::BTreeSet::new();
            let mut matched_by: Vec<Option<String>> = vec![None; candidates.len()];

            for pin_ref in list {
                if pin_ref.device.is_empty() || pin_ref.terminal.is_empty() {
                    return Err(format!(
                        "{keyword} names {}: each pin is \"instance.pin\"",
                        quoted(&pin_ref.written())
                    ));
                }
                if !seen_refs.insert((
                    pin_ref.device.as_str(),
                    pin_ref.terminal.as_str(),
                    pin_ref.site.as_deref(),
                )) {
                    let display = if pin_ref.site.is_none() {
                        quoted(&pin_ref.written())
                    } else {
                        pin_ref.written()
                    };
                    return Err(format!(
                        "{keyword} names {display} twice: name each pin once"
                    ));
                }
                if !scope.has_device(&pin_ref.device) {
                    let noun = if scope.is_device_row() {
                        "device"
                    } else {
                        "cell"
                    };
                    let display = if pin_ref.site.is_none() {
                        quoted(&pin_ref.written())
                    } else {
                        pin_ref.written()
                    };
                    return Err(format!(
                        "{keyword} names {display}, but {} is no {noun} of {}",
                        pin_ref.device,
                        scope.scope_name()
                    ));
                }
                let matching_nets = scope.pin_nets(&pin_ref.device, &pin_ref.terminal);
                if matching_nets.is_empty() {
                    let display = if pin_ref.site.is_none() {
                        quoted(&pin_ref.written())
                    } else {
                        pin_ref.written()
                    };
                    return Err(format!(
                        "{keyword} names {display}, but {} has no pin {}",
                        pin_ref.device,
                        quoted(&pin_ref.terminal)
                    ));
                }
                if !matching_nets.contains(&net) {
                    let display = if pin_ref.site.is_none() {
                        quoted(&pin_ref.written())
                    } else {
                        pin_ref.written()
                    };
                    return Err(format!(
                        "{keyword} names {display}, whose net is {}, not {}",
                        quoted(matching_nets[0]),
                        quoted(net)
                    ));
                }

                let pin_positions: Vec<usize> = candidates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.device == pin_ref.device && c.terminal == pin_ref.terminal)
                    .map(|(pos, _)| pos)
                    .collect();

                let entry_positions: Vec<usize> = match &pin_ref.site {
                    None => {
                        let non_opt: Vec<usize> = pin_positions
                            .iter()
                            .copied()
                            .filter(|&pos| !candidates[pos].optional_site)
                            .collect();
                        if non_opt.is_empty() {
                            return Err(format!(
                                "{keyword} names {}, which has no default (non-optional) sites on \
                                 net {}",
                                quoted(&pin_ref.written()),
                                quoted(net)
                            ));
                        }
                        non_opt
                    }
                    Some(key) => {
                        if key.is_empty() {
                            return Err(format!(
                                "{keyword} names {} with an empty site key",
                                pin_ref.written()
                            ));
                        }
                        if scope.is_device_row() {
                            return Err(format!(
                                "{keyword} names {}, but {} is a device row and schematic device \
                                 terminals have no named sites",
                                pin_ref.written(),
                                scope.scope_name()
                            ));
                        }
                        if pin_positions
                            .iter()
                            .all(|&pos| !candidates[pos].checked_site)
                        {
                            return Err(format!(
                                "{keyword} names {}, but instance {} port {} has no checked \
                                 physical interface with named sites",
                                pin_ref.written(),
                                pin_ref.device,
                                quoted(&pin_ref.terminal)
                            ));
                        }
                        if pin_positions
                            .iter()
                            .all(|&pos| candidates[pos].site_key.is_empty())
                        {
                            return Err(format!(
                                "{keyword} names {}, but instance {} port {} exposes a single \
                                 unnamed site (available sites: none)",
                                pin_ref.written(),
                                pin_ref.device,
                                quoted(&pin_ref.terminal)
                            ));
                        }
                        let matched: Vec<usize> = pin_positions
                            .iter()
                            .copied()
                            .filter(|&pos| candidates[pos].site_key == key.as_str())
                            .collect();
                        if matched.is_empty() {
                            return Err(format!(
                                "{keyword} names {}, but instance {} port {} has no site {} \
                                 (available sites: {})",
                                pin_ref.written(),
                                pin_ref.device,
                                quoted(&pin_ref.terminal),
                                quote(key),
                                format_available(&pin_ref.device, &pin_ref.terminal)
                            ));
                        }
                        if is_without && matched.iter().any(|&pos| candidates[pos].optional_site) {
                            return Err(format!(
                                "{keyword} names {}, but site {} of instance {} port {} is an \
                                 optional site and is already excluded by default",
                                pin_ref.written(),
                                quote(key),
                                pin_ref.device,
                                quoted(&pin_ref.terminal)
                            ));
                        }
                        matched
                    }
                };

                for pos in entry_positions {
                    if let Some(prev) = &matched_by[pos] {
                        let c = &candidates[pos];
                        let site_desc = if c.site_key.is_empty() {
                            format!("{}.{}", c.device, c.terminal)
                        } else {
                            format!("site(\"{}.{}\", \"{}\")", c.device, c.terminal, c.site_key)
                        };
                        return Err(format!(
                            "{keyword} selects {site_desc} more than once (via {prev} and {})",
                            pin_ref.code()
                        ));
                    }
                    matched_by[pos] = Some(pin_ref.code());
                    selected_positions.insert(pos);
                }
            }

            let result: Vec<usize> = if is_without {
                default_positions
                    .into_iter()
                    .filter(|pos| !selected_positions.contains(pos))
                    .map(|pos| candidates[pos].index)
                    .collect()
            } else {
                selected_positions
                    .into_iter()
                    .map(|pos| candidates[pos].index)
                    .collect()
            };
            if result.is_empty() && !allow_empty_filtered {
                return Err(format!(
                    "{keyword} leaves no contacts of net {} in {}",
                    quoted(net),
                    scope.scope_name()
                ));
            }
            Ok(result)
        }
        PinFilter::OnlySites(keys) | PinFilter::WithoutSites(keys) => {
            let is_without = matches!(filter, PinFilter::WithoutSites(_));
            let keyword = filter.keyword();
            if keys.is_empty() {
                return Err(format!(
                    "{keyword} names no site: give one or more site key names"
                ));
            }
            if scope.is_device_row() {
                return Err(format!(
                    "{keyword} cannot be used on {}: device terminals have no named sites",
                    scope.scope_name()
                ));
            }
            let mut seen_keys: std::collections::BTreeSet<&str> = std::collections::BTreeSet::new();
            for key in keys {
                if key.is_empty() {
                    return Err(format!("{keyword} contains an empty site key"));
                }
                if !seen_keys.insert(key.as_str()) {
                    return Err(format!(
                        "{keyword} names site {} twice: name each site key once",
                        quote(key)
                    ));
                }
            }

            // Collect every participating (device, terminal) on this net in order.
            let mut pins: Vec<(&str, &str)> = Vec::new();
            for c in candidates {
                if !pins.contains(&(c.device, c.terminal)) {
                    pins.push((c.device, c.terminal));
                }
            }
            if pins.is_empty() {
                if allow_empty_filtered {
                    return Ok(Vec::new());
                }
                return Err(format!(
                    "{keyword}: there are no pins of net {} in {}",
                    quoted(net),
                    scope.scope_name()
                ));
            }

            let mut selected_positions: std::collections::BTreeSet<usize> =
                std::collections::BTreeSet::new();
            for (device, terminal) in pins {
                let pin_positions: Vec<usize> = candidates
                    .iter()
                    .enumerate()
                    .filter(|(_, c)| c.device == device && c.terminal == terminal)
                    .map(|(pos, _)| pos)
                    .collect();
                if pin_positions
                    .iter()
                    .all(|&pos| !candidates[pos].checked_site)
                {
                    return Err(format!(
                        "{keyword} cannot select named sites on instance {device} port {} in {}: \
                         it has no checked physical interface",
                        quoted(terminal),
                        scope.scope_name()
                    ));
                }
                if pin_positions
                    .iter()
                    .all(|&pos| candidates[pos].site_key.is_empty())
                {
                    return Err(format!(
                        "{keyword} cannot select named sites on instance {device} port {} in {}: \
                         it exposes a single unnamed site (available sites: none)",
                        quoted(terminal),
                        scope.scope_name()
                    ));
                }
                for key in keys {
                    let matched: Vec<usize> = pin_positions
                        .iter()
                        .copied()
                        .filter(|&pos| candidates[pos].site_key == key.as_str())
                        .collect();
                    if matched.is_empty() {
                        return Err(format!(
                            "{keyword} names site {}, which does not exist on instance {device} \
                             port {} in {} (available sites: {})",
                            quote(key),
                            quoted(terminal),
                            scope.scope_name(),
                            format_available(device, terminal)
                        ));
                    }
                    if is_without && matched.iter().any(|&pos| candidates[pos].optional_site) {
                        return Err(format!(
                            "{keyword} names site {}, which is an optional site on instance \
                             {device} port {} and is already excluded by default",
                            quote(key),
                            quoted(terminal)
                        ));
                    }
                    selected_positions.extend(matched);
                }
            }

            let result: Vec<usize> = if is_without {
                default_positions
                    .into_iter()
                    .filter(|pos| !selected_positions.contains(pos))
                    .map(|pos| candidates[pos].index)
                    .collect()
            } else {
                selected_positions
                    .into_iter()
                    .map(|pos| candidates[pos].index)
                    .collect()
            };
            if result.is_empty() && !allow_empty_filtered {
                return Err(format!(
                    "{keyword} leaves no contacts of net {} in {}",
                    quoted(net),
                    scope.scope_name()
                ));
            }
            Ok(result)
        }
    }
}

/// The pins of a row of cells, or of a half of a mirrored one, on one of
/// the layout's nets (declarations.proto's `PinSet`, Stick's
/// `contact_set(row, net)`), optionally narrowed by `only`, `without`,
/// `only_sites`, or `without_sites`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pins {
    pub row: String,
    pub half: Half,
    pub net: String,
    pub filter: Option<PinFilter>,
}

/// Two sets of pins of neighbouring rows of cells that stand at one place
/// across and join by touching (declarations.proto's `Meet`, Stick's
/// `meet(a, b)`): `b`'s row, or its half, is moved across to `a`'s pins.
/// It has no Python of its own: only a stick diagram states one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meet {
    pub a: Pins,
    pub b: Pins,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

/// Two sets of pins of rows of cells of one frame, on one net, whose
/// middles stand at one place across (declarations.proto's `LineUp`,
/// `line_up(a, b)`): `b`'s row, or its half, is moved across to `a`'s
/// pins, as a meet moves it, and joined to nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LineUp {
    pub a: Pins,
    pub b: Pins,
    /// Where it was written, which its refusals stand after.
    pub source: Source,
}

/// Two rows of a frame that a symmetry statement makes each other's images
/// top to bottom (declarations.proto's `RowImage`, Stick's `mirror_y`,
/// and its `half_turn` about the frame's axis), by their places among the
/// frame's rows, `a` the upper; one place twice for a row that is its own
/// image. Only a stick diagram writes one, of rows of a capacitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct RowImage {
    pub a: usize,
    pub b: usize,
    /// Mirrored across x about the frame's axis as well, as a
    /// `half_turn` turns it.
    pub across: bool,
}

/// A set of a meet's or a line-up's pins as the diagram writes it:
/// `contact_set(left(arrays), "topp")` or
/// `contact_set(cells, "fb", only = ["X3.y"])`.
pub fn pins_repr(pins: &Pins) -> String {
    let row = match pins.half {
        Half::Whole => pins.row.clone(),
        Half::Left => format!("left({})", pins.row),
        Half::Right => format!("right({})", pins.row),
    };
    let filter = match &pins.filter {
        None => String::new(),
        Some(filter) => {
            format!(
                ", {} = [{}]",
                filter.keyword(),
                filter.code_items().join(", ")
            )
        }
    };
    format!("contact_set({row}, {}{filter})", quote(&pins.net))
}

/// A meet as the stick diagram that states it writes it, its rows by
/// their names: `meet(contact_set(comparator, "topp"),
/// contact_set(left(arrays), "topp"))`.
pub fn meet_repr(meet: &Meet) -> String {
    format!("meet({}, {})", pins_repr(&meet.a), pins_repr(&meet.b))
}

/// A line-up as the layout that states it writes it, its rows by their
/// names: `line_up(contact_set(upper, "bot11"), contact_set(lower,
/// "bot11"))`.
pub fn line_up_repr(line_up: &LineUp) -> String {
    format!(
        "line_up({}, {})",
        pins_repr(&line_up.a),
        pins_repr(&line_up.b)
    )
}

/// Each instance of a mirrored row of cells and its mirror image, the one
/// at the mirrored place of the other half, as a row of resistors'
/// ([`resistor_images`]); none for a row without an axis.
pub fn instance_images(row: &Instances) -> Vec<(String, String)> {
    images(&row.left, row.right.as_deref())
}

// --- Patterns ---------------------------------------------------------------

/// What is wrong with a mark that isn't between two names.
fn misplaced(mark: &str) -> Wrong {
    Wrong(format!(
        "\"{mark}\" stands between two devices' names, as in \"M1 ~ M2\": a mark at a row's \
         end, or beside its axis, where the nets decide, joins nothing"
    ))
}

/// The names of a side of a row string, its `words`, and the marks between
/// them, "" where there is none.
fn side(words: &[&str]) -> Result<(Vec<String>, Vec<String>), Wrong> {
    let mut names: Vec<String> = Vec::new();
    let mut marks: Vec<String> = Vec::new();
    let mut mark: Option<&str> = None;
    for &word in words {
        if MARKS.contains(&word) {
            if names.is_empty() || mark.is_some() {
                return Err(misplaced(word));
            }
            mark = Some(word);
            continue;
        }
        if !names.is_empty() {
            marks.push(mark.unwrap_or("").to_string());
        }
        names.push(word.to_string());
        mark = None;
    }
    if let Some(mark) = mark {
        return Err(misplaced(mark));
    }
    Ok((names, marks))
}

/// The marks, or none where every one is "".
fn some(marks: Vec<String>) -> Vec<String> {
    if marks.iter().any(|mark| !mark.is_empty()) {
        marks
    } else {
        Vec::new()
    }
}

/// The pattern of row string `text` (declarations.py's `row`): names
/// left to right, apart from one another at Python's whitespace, with
/// "|", apart from the names, for the axis of a mirrored row, which names
/// as many on each side, and a mark, apart from the names, between two
/// neighbours, a mirrored row's right half the same marks at the mirrored
/// places.
pub fn parse_row(text: &str) -> Result<Pattern, Wrong> {
    if text.contains('\n') || text.contains('\r') {
        return wrong(
            "a row string is one row; declare each row with a row(...) of its own, from the top \
             down",
        );
    }
    if text.contains('#') {
        return wrong("a row string names devices; write a comment after it, as Python's");
    }
    let words = split(text);
    if words.first() == Some(&"tap") {
        let taps = if words.len() == 2 {
            format!("tap({})", quote(words[1]))
        } else {
            "tap(net)".to_string()
        };
        return wrong(format!(
            "a row string names devices; write a tap row as {taps}"
        ));
    }
    for word in &words {
        let Some(glyph) = GLYPHS
            .iter()
            .find(|&&glyph| word.contains(glyph) && *word != glyph)
        else {
            continue;
        };
        let (what, example) = if *glyph == "|" {
            ("\"|\", the axis,".to_string(), "M1 | M2".to_string())
        } else {
            (format!("\"{glyph}\", a mark,"), format!("M1 {glyph} M2"))
        };
        return wrong(format!(
            "{} isn't a device's name; {what} stands apart from the names, as in \"{example}\"",
            quote(word)
        ));
    }
    let axes = words.iter().filter(|&&word| word == "|").count();
    if axes > 1 {
        return wrong(format!("it has {axes} axes; a row has at most one \"|\""));
    }
    let no_devices = "it names no devices; a row names one or more";
    let Some(k) = words.iter().position(|&word| word == "|") else {
        let (left, marks) = side(&words)?;
        if left.is_empty() {
            return wrong(no_devices);
        }
        return Ok(Pattern {
            left,
            right: None,
            marks: some(marks),
        });
    };
    let (left, marks) = side(&words[..k])?;
    let (right, right_marks) = side(&words[k + 1..])?;
    if left.is_empty() && right.is_empty() {
        return wrong(no_devices);
    }
    if left.len() != right.len() {
        let devices = if left.len() == 1 { "device" } else { "devices" };
        return wrong(format!(
            "it names {} {devices} left of the axis and {} right of it; a mirrored row names as \
             many on each side, each the mirror image of the one at the mirrored place",
            left.len(),
            right.len()
        ));
    }
    if right_marks.iter().ne(marks.iter().rev()) {
        return wrong(
            "its right half's marks aren't the mirror images of its left half's: a mirrored row \
             is written \"MD3 ~ M3 | M4 ~ MD4\", each mark at the mirrored place, as the halves \
             are drawn as mirror images",
        );
    }
    Ok(Pattern {
        left,
        right: Some(right),
        marks: some(marks),
    })
}

/// The names, marks and axis of a row joined as text, which may not read
/// back; None where its marks aren't one fewer than a side's names.
fn row_text(row: &Transistors) -> Option<String> {
    let marks: Vec<&str> = if row.marks.is_empty() {
        vec![""; row.left.len().saturating_sub(1)]
    } else {
        row.marks.iter().map(String::as_str).collect()
    };
    fn joined<'a>(
        names: &'a [String],
        between: impl ExactSizeIterator<Item = &'a str>,
    ) -> Option<Vec<&'a str>> {
        let mut words: Vec<&str> = names.iter().take(1).map(String::as_str).collect();
        if between.len() != names.len().saturating_sub(1) {
            return None;
        }
        for (mark, name) in between.zip(names.iter().skip(1)) {
            if !mark.is_empty() {
                words.push(mark);
            }
            words.push(name);
        }
        Some(words)
    }
    let mut words = joined(&row.left, marks.iter().copied())?;
    if let Some(right) = &row.right {
        words.push("|");
        words.extend(joined(right, marks.iter().rev().copied())?);
    }
    Some(words.join(" "))
}

// --- Calls ------------------------------------------------------------------

/// The call of `name` with these arguments, as code; keywords whose value
/// is None are left out, as not given.
fn call(name: &str, arguments: &[String], keywords: &[(&str, Value)]) -> String {
    let mut given: Vec<String> = arguments.to_vec();
    given.extend(
        keywords
            .iter()
            .filter(|(_, value)| *value != Value::None)
            .map(|(keyword, value)| format!("{keyword}={}", value.code())),
    );
    format!("{name}({})", given.join(", "))
}

/// `value` where Python takes it for true, else None: `value or None`.
fn or_none(value: &Value) -> Value {
    if value.truthy() {
        value.clone()
    } else {
        Value::None
    }
}

/// `text` where it isn't empty, else None.
fn str_or_none(text: &str) -> Value {
    if text.is_empty() {
        Value::None
    } else {
        Value::Str(text.to_string())
    }
}

/// `text` after where its declaration was written, as the rows' messages
/// name it: "ota_layout.py:31: ..."; `text` alone for a declaration
/// without a source.
pub fn located(source: &Source, text: &str) -> String {
    match source.as_deref() {
        Some(source) if !source.is_empty() => format!("{source}: {text}"),
        _ => text.to_string(),
    }
}

/// A row of taps on `net` as a declaration writes it, tap("vss"): how the
/// rows' messages name a tap row.
pub fn tap_item(net: &str) -> String {
    call("tap", &[quote(net)], &[])
}

/// A row of taps as the code that makes it, `tap(...)`.
pub fn taps_repr(taps: &Taps) -> String {
    let contact_rows = if taps.contact_rows.is_one() {
        Value::None
    } else {
        taps.contact_rows.clone()
    };
    call(
        "tap",
        &[quote(&taps.net)],
        &[
            ("name", str_or_none(&taps.name)),
            ("rail_width", taps.rail_width.clone()),
            ("contact_rows", contact_rows),
            ("width", taps.width.clone()),
            ("ring", str_or_none(&taps.ring)),
            ("around", str_or_none(&taps.around)),
        ],
    )
}

/// A row of transistors as the code that makes it: `row(...)` where its
/// pattern and options read back so, else `Transistors(...)`.
pub fn transistors_repr(row: &Transistors) -> String {
    if let Some(text) = row_text(row) {
        let reads = parse_row(&text).is_ok_and(|pattern| {
            pattern.left == row.left && pattern.right == row.right && pattern.marks == row.marks
        });
        let sd = matches!(&row.sd, Value::None) || is_sd(&row.sd);
        if reads && sd && row.dummies.whole().is_some() {
            return call(
                "row",
                &[quote(&text)],
                &[
                    ("sd", row.sd.clone()),
                    ("dummies", or_none(&row.dummies)),
                    ("butted", or_none(&row.butted)),
                    ("name", str_or_none(&row.name)),
                ],
            );
        }
    }
    let right = match &row.right {
        None => String::new(),
        Some(right) => format!(", {}", strs_code(right)),
    };
    let sd = match &row.sd {
        Value::None => "None".to_string(),
        Value::Str(text) => quote(text),
        other => other.repr(),
    };
    let dummies = if row.dummies.is_zero() {
        String::new()
    } else {
        format!(", dummies={}", row.dummies.repr())
    };
    let butted = if row.butted.truthy() {
        format!(", butted={}", row.butted.repr())
    } else {
        String::new()
    };
    let name = if row.name.is_empty() {
        String::new()
    } else {
        format!(", name={}", quoted(&row.name))
    };
    let marks = if row.marks.is_empty() {
        String::new()
    } else {
        format!(", marks={}", strs_code(&row.marks))
    };
    format!(
        "Transistors({}{right}, sd={sd}{dummies}{butted}{name}{marks})",
        strs_code(&row.left)
    )
}

/// Whether `sd` is a row's turning, "up" or "down".
pub fn is_sd(sd: &Value) -> bool {
    matches!(sd.str(), Some("up" | "down"))
}

/// A row of resistors as the code that makes it, `resistors(...)`.
pub fn resistors_repr(row: &Resistors) -> String {
    let mut text = row.left.join(" ");
    if let Some(right) = &row.right {
        text += " | ";
        text += &right.join(" ");
    }
    let flipped = if row.flipped.truthy() {
        format!(", flipped={}", row.flipped.repr())
    } else {
        String::new()
    };
    format!(
        "resistors({}, name={}, tap={}{flipped}{})",
        quoted(&text),
        row.name.repr(),
        row.tap.repr(),
        turns_repr(&row.turned)
    )
}

/// A row's turns as its code writes them, `, turned={'R1': 90}`, or
/// nothing where it turns none.
fn turns_repr(turned: &[(String, i64)]) -> String {
    if turned.is_empty() {
        return String::new();
    }
    let items: Vec<String> = turned
        .iter()
        .map(|(n, d)| format!("{}: {d}", quoted(n)))
        .collect();
    format!(", turned={{{}}}", items.join(", "))
}

/// A row of a capacitor as the code that makes it, `capacitors(...)`.
pub fn capacitors_repr(row: &Capacitors) -> String {
    format!(
        "capacitors({}, name={}, contacts={}{})",
        quoted(&row.names.join(" ")),
        row.name.repr(),
        row.contacts.repr(),
        turns_repr(&row.turned)
    )
}

/// A row of a diode as the code that makes it, `diodes(...)`.
pub fn diodes_repr(row: &Diodes) -> String {
    format!(
        "diodes({}, name={})",
        quoted(&row.names.join(" ")),
        row.name.repr()
    )
}

/// A row of capacitor units as the code that makes it,
/// `capacitor_units(...)`.
pub fn capacitor_units_repr(row: &CapacitorUnits) -> String {
    let mut text = row.places.join(" ");
    if let Some(right) = &row.right {
        text += " | ";
        text += &right.join(" ");
    }
    format!(
        "capacitor_units({}, name={}, legs={}{})",
        quoted(&text),
        row.name.repr(),
        row.legs.repr(),
        turns_repr(&row.turned)
    )
}

// --- Constructors -----------------------------------------------------------

/// What `row(names, sd=..., dummies=..., butted=...)` writes, as code.
pub fn row_call(names: &str, sd: &Value, dummies: &Value, butted: &Value) -> String {
    call(
        "row",
        &[quote(names)],
        &[
            ("sd", sd.clone()),
            ("dummies", or_none(dummies)),
            ("butted", or_none(butted)),
        ],
    )
}

/// The pattern of `row(names, sd=..., dummies=..., butted=...)`, or what is
/// wrong with it: a string that isn't a row ([`parse_row`]), then its
/// turning ([`sd`]), its dummies ([`dummies`]) and its butting
/// ([`butted`]).
pub fn row(names: &str, sd: &Value, dummies: &Value, butted: &Value) -> Result<Pattern, Wrong> {
    let pattern = parse_row(names)?;
    self::sd(sd)?;
    self::dummies(dummies)?;
    self::butted(butted)?;
    Ok(pattern)
}

/// What is wrong with a row's turning that is neither "up" nor "down".
pub fn sd(sd: &Value) -> Result<(), Wrong> {
    if is_sd(sd) {
        return Ok(());
    }
    wrong(format!(
        "sd is {}; a row's sources and drains are \"up\" or \"down\"",
        sd.code()
    ))
}

/// What is wrong with a row's dummies that aren't a whole number from 0.
pub fn dummies(dummies: &Value) -> Result<(), Wrong> {
    if dummies.whole().is_some() {
        return Ok(());
    }
    wrong(format!(
        "dummies is {}; a row's dummies are a whole number from 0, the dummy fingers at each of \
         its ends",
        dummies.code()
    ))
}

/// What is wrong with a row's butting that isn't a bool.
pub fn butted(butted: &Value) -> Result<(), Wrong> {
    if matches!(butted, Value::Bool(_)) {
        return Ok(());
    }
    wrong(format!(
        "butted is {}; whether a row's ends are butted to taps is True or False",
        butted.code()
    ))
}

/// Whether `value` is a positive whole number, as a length is.
fn positive(value: &Value) -> bool {
    value.whole().is_some_and(|n| n > 0)
}

/// What is wrong with a row of taps (`Taps.__post_init__`), in this order:
/// its rail's width ([`rail_width`]), its contact rows ([`contact_rows`]),
/// its width ([`width`]), and a width with contact rows
/// ([`width_or_rows`]).
pub fn check_taps(taps: &Taps) -> Result<(), Wrong> {
    rail_width(&taps.rail_width)?;
    contact_rows(&taps.contact_rows)?;
    width(&taps.width)?;
    width_or_rows(&taps.width, &taps.contact_rows)
}

/// What is wrong with a rail's width that is neither a positive whole
/// number of nm nor None, or is past [`crate::stacking::REACH`].
pub fn rail_width(rail_width: &Value) -> Result<(), Wrong> {
    if rail_width
        .whole()
        .is_some_and(|nm| nm > crate::stacking::REACH)
    {
        return wrong(format!(
            "rail_width is {}; a rail is at most 2^53 nm tall, far beyond any layout, so that \
             the placement's sums of it stay within 64 bits",
            rail_width.code()
        ));
    }
    if *rail_width == Value::None || positive(rail_width) {
        return Ok(());
    }
    wrong(format!(
        "rail_width is {}; a rail's width is a positive whole number of nanometres, or None for \
         the PDK's least",
        rail_width.code()
    ))
}

/// What is wrong with a tap's contact rows that aren't a whole number from
/// 1.
pub fn contact_rows(contact_rows: &Value) -> Result<(), Wrong> {
    if positive(contact_rows) {
        return Ok(());
    }
    wrong(format!(
        "contact_rows is {}; a tap's contact rows are a whole number from 1",
        contact_rows.code()
    ))
}

/// What is wrong with a tap's width that is neither a positive whole number
/// of nm nor None.
pub fn width(width: &Value) -> Result<(), Wrong> {
    if *width == Value::None || positive(width) {
        return Ok(());
    }
    wrong(format!(
        "width is {}; a tap's width is a positive whole number of nanometres, or None for what \
         its contacts need",
        width.code()
    ))
}

/// What is wrong with a tap of a width that states its contact rows too.
pub fn width_or_rows(width: &Value, contact_rows: &Value) -> Result<(), Wrong> {
    if *width == Value::None || contact_rows.is_one() {
        return Ok(());
    }
    wrong(
        "a tap of a width holds as many rows of contacts as fit in it: state its width or its \
         contact_rows, not both",
    )
}

/// What `ring(*rows, name=...)` writes, as code.
pub fn ring_call(rows: &[Item], name: &Value) -> String {
    let rows: Vec<String> = rows.iter().map(Item::code).collect();
    call("ring", &rows, &[("name", name.clone())])
}

/// The ring that the ring `name` of `rows` surrounds, "" for none, or what
/// is wrong with it (declarations.py's `ring`): its rows are its top tap,
/// the rows that it surrounds and its bottom tap, which are one net's and
/// no other ring's; and between them a row of transistors or more, or one
/// ring of the other region's taps, on another net, and nothing else.
pub fn ring(rows: &[Item], name: &Value) -> Result<String, Wrong> {
    let named = name
        .str()
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    if !named {
        return wrong(format!(
            "name is {}; a ring's name is letters, digits or '_'",
            name.code()
        ));
    }
    let taps = |item: &Item| match item {
        Item::Row(CellRow::Taps(taps)) => Some(taps.clone()),
        _ => None,
    };
    let transistors = |item: &Item| matches!(item, Item::Row(CellRow::Transistors(_)));
    if rows.len() < 3 || !rows.iter().all(|item| matches!(item, Item::Row(_))) {
        return wrong(
            "a ring is its top tap, the rows that it surrounds and its bottom tap: tap(...), one \
             row(...) or more, tap(...)",
        );
    }
    let (Some(top), Some(bottom)) = (taps(&rows[0]), taps(&rows[rows.len() - 1])) else {
        return wrong(
            "a ring's first and last rows are its taps, tap(...), at its top and its bottom",
        );
    };
    if top.net != bottom.net {
        return wrong(format!(
            "its top tap is on {} and its bottom tap on {}; a ring's taps are on one net",
            top.net, bottom.net
        ));
    }
    if !top.ring.is_empty() || !bottom.ring.is_empty() {
        return wrong("its taps are another ring's already; rings don't share taps");
    }
    let between = &rows[1..rows.len() - 1];
    if !between.iter().any(transistors) {
        return wrong("a ring surrounds one row of transistors or more");
    }
    let inner = between
        .iter()
        .filter(|item| taps(item).is_some_and(|t| !t.ring.is_empty()))
        .count();
    if inner == 0 {
        return Ok(String::new());
    }
    let first = taps(&between[0]);
    let last = taps(&between[between.len() - 1]);
    if let Some(first) = &first
        && !first.around.is_empty()
    {
        return wrong(format!(
            "ring {} surrounds a ring already; a ring around a ring is the outer of two",
            quoted(&first.ring)
        ));
    }
    let ring_of_rings = || {
        wrong(
            "a ring surrounds rows, or one ring and nothing else beside it: *ring(tap(...), \
             *ring(...), tap(...), name=...)",
        )
    };
    let (Some(first), Some(last)) = (first, last) else {
        return ring_of_rings();
    };
    if first.ring != last.ring || first.ring.is_empty() || inner != 2 {
        return ring_of_rings();
    }
    if first.net == top.net {
        return wrong(format!(
            "it surrounds ring {} on {}, its own net; a ring around a ring is of the other \
             region's taps, on another net",
            quoted(&first.ring),
            top.net
        ));
    }
    Ok(first.ring)
}

/// What `resistors(names, name=..., tap=...)` writes, as code.
pub fn resistors_call(names: &str, name: &Value, tap: &Value) -> String {
    format!(
        "resistors({}, name={}, tap={})",
        quoted(names),
        name.repr(),
        tap.repr()
    )
}

/// What is wrong with a tap on neither side of a row of resistors.
pub fn tap(tap: &Value) -> Result<(), Wrong> {
    if matches!(tap.str(), Some("down" | "up")) {
        return Ok(());
    }
    wrong(format!(
        "tap is {}; its substrate tap stands \"down\" (below the resistors) or \"up\" (above them)",
        tap.repr()
    ))
}

/// What is wrong with the units of a row of resistors that stand upside
/// down, given as a str rather than names.
fn flipped_str(flipped: &str) -> Wrong {
    let flipped = quoted(flipped);
    Wrong(format!(
        "flipped is {flipped}; it names resistors, as flipped=({flipped},)"
    ))
}

/// The sides of `resistors(names, name=..., tap=..., flipped=...)`
/// (native.py), or what is wrong with them: flipped given as a str, the
/// str that it was given as if it was; then its string's ([`halves`]),
/// then its tap ([`tap`]).
pub fn resistors(
    names: &str,
    flipped: Option<&str>,
    tap: &Value,
) -> Result<(Vec<String>, Option<Vec<String>>), Wrong> {
    if let Some(flipped) = flipped {
        return Err(flipped_str(flipped));
    }
    let sides = halves(names)?;
    self::tap(tap)?;
    Ok(sides)
}

/// The sides of the string of a row of resistors or of cells, `names`,
/// names apart at Python's whitespace, "|" between a mirrored row's halves,
/// or what is wrong with it: a "|" against a name, and more than one axis.
fn halves(names: &str) -> Result<(Vec<String>, Option<Vec<String>>), Wrong> {
    let words = split(names);
    if words.iter().any(|word| word.contains('|') && *word != "|") {
        return wrong("\"|\", the axis, stands apart from the names");
    }
    let axes = words.iter().filter(|&&word| word == "|").count();
    if axes > 1 {
        return wrong(format!("it has {axes} axes; a row has at most one \"|\""));
    }
    let owned = |words: &[&str]| words.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    Ok(match words.iter().position(|&word| word == "|") {
        Some(k) => (owned(&words[..k]), Some(owned(&words[k + 1..]))),
        None => (owned(&words), None),
    })
}

/// What is wrong with a row of resistors (`Resistors.__post_init__`), in
/// this order: flipped given as a str, then its sides
/// ([`resistor_sides`]), then its tap ([`tap`]), then its flipped units
/// ([`resistors_flipped`]), then its quarter turns
/// ([`check_turned_resistors`]).
pub fn check_resistors(row: &Resistors) -> Result<(), Wrong> {
    if let Value::Str(text) = &row.flipped {
        return Err(flipped_str(text));
    }
    resistor_sides(&row.left, row.right.as_deref())?;
    self::tap(&row.tap)?;
    resistors_flipped(&row.names(), &row.flipped_names)?;
    check_turned_resistors(row)
}

/// What is wrong with a row of resistors' quarter turns: a name that isn't
/// the row's or is turned twice, a turn other than 90 and 270, which lay a
/// unit across (a half turn is `flipped`), a resistor both turned and
/// flipped, and, in a mirrored row, a resistor turned a quarter whose mirror
/// image isn't, as the two are drawn as mirror images.
pub fn check_turned_resistors(row: &Resistors) -> Result<(), Wrong> {
    let names = row.names();
    let mut seen: Vec<&str> = Vec::new();
    for (name, angle) in &row.turned {
        if !names.contains(name) {
            return wrong(format!("turns {name}, which it doesn't name"));
        }
        if seen.contains(&name.as_str()) {
            return wrong(format!("turns {name} twice; name each resistor once"));
        }
        seen.push(name);
        check_turn(name, *angle)?;
        if *angle == 180 {
            return wrong(format!(
                "turns {name} 180 degrees; a resistor stands upside down by `flipped`, and \
                 `turned` lays it across, 90 or 270"
            ));
        }
        if row.flipped_names.contains(name) {
            return wrong(format!(
                "turns {name} a quarter and flips it; name it in one of the two"
            ));
        }
    }
    for (a, b) in resistor_images(row) {
        let quarter = |n: &str| row.turned.iter().any(|(t, _)| t == n);
        if quarter(&a) && !quarter(&b) {
            return wrong(format!(
                "turns {a} a quarter, but not {b}, its mirror image; turn both of a pair alike"
            ));
        }
    }
    Ok(())
}

/// What is wrong with a row of resistors' sides: no names, halves of
/// different lengths, and a name twice.
pub fn resistor_sides(left: &[String], right: Option<&[String]>) -> Result<(), Wrong> {
    sides_of(
        left,
        right,
        "resistors",
        "a resistor row draws each resistor once, each multiplier a strip of its own",
    )
}

/// What is wrong with the sides of a row of `kind`, resistors or
/// instances: no names, halves of different lengths, and a name twice,
/// which `once` says why.
fn sides_of(
    left: &[String],
    right: Option<&[String]>,
    kind: &str,
    once: &str,
) -> Result<(), Wrong> {
    let names: Vec<&String> = left.iter().chain(right.into_iter().flatten()).collect();
    if names.is_empty() {
        return wrong(format!("it names no {kind}; a row names one or more"));
    }
    if let Some(right) = right
        && left.len() != right.len()
    {
        return wrong(format!(
            "it names {} left of the axis and {} right of it; a mirrored row names as many on \
             each side, each the mirror image of the one at the mirrored place",
            left.len(),
            right.len()
        ));
    }
    let mut twice: Vec<&str> = names
        .iter()
        .filter(|n| names.iter().filter(|m| m == n).count() > 1)
        .map(|n| n.as_str())
        .collect();
    twice.sort();
    twice.dedup();
    if !twice.is_empty() {
        return wrong(format!("names {} more than once; {once}", twice.join(", ")));
    }
    Ok(())
}

/// The turns that `turned` gives a unit or an instance, counterclockwise in
/// degrees: a list's names are each turned 180.
pub const TURNS: [i64; 3] = [90, 180, 270];

/// What is wrong with turning `name` through `angle`: an angle other than
/// [`TURNS`]'.
pub fn check_turn(name: &str, angle: i64) -> Result<(), Wrong> {
    if TURNS.contains(&angle) {
        return Ok(());
    }
    wrong(format!(
        "turns {name} {angle} degrees; a turn is counterclockwise, 90, 180 or 270"
    ))
}

/// A diagram's or a script's row of resistors' `turned`, each name and its
/// turn in the order written, as the rows' `Resistors` holds it: its
/// `flipped` names, the units that a half turn stands upside down, which for
/// a resistor's strip is its flip top to bottom, as a strip is symmetric
/// left to right; and its `turned`, the units that a quarter turn lays
/// across, 90 or 270, each in the order written. A name written twice is
/// wrong, as is a turn other than [`TURNS`]'.
pub fn resistors_turns(turned: &[(String, i64)]) -> Result<ResistorTurns, Wrong> {
    let mut found = ResistorTurns::default();
    for (name, angle) in turned {
        if found.flipped.contains(name) || found.turned.iter().any(|(n, _)| n == name) {
            return wrong(format!("turns {name} twice; name each unit once"));
        }
        check_turn(name, *angle)?;
        if *angle == 180 {
            found.flipped.push(name.clone());
        } else {
            found.turned.push((name.clone(), *angle));
        }
    }
    Ok(found)
}

/// A row of resistors' turns as the rows' `Resistors` holds them
/// ([`resistors_turns`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResistorTurns {
    /// The units turned a half, its `flipped_names`.
    pub flipped: Vec<String>,
    /// The units turned a quarter, 90 or 270, its `turned`.
    pub turned: Vec<(String, i64)>,
}

/// What is wrong with a row of resistors' units that stand upside down:
/// one that isn't the row's, of `names`.
pub fn resistors_flipped(names: &[String], flipped: &[String]) -> Result<(), Wrong> {
    let mut others: Vec<&str> = flipped
        .iter()
        .filter(|n| !names.contains(n))
        .map(String::as_str)
        .collect();
    others.sort();
    others.dedup();
    if others.is_empty() {
        return Ok(());
    }
    wrong(format!(
        "flips {}, which it doesn't name",
        others.join(", ")
    ))
}

/// Each resistor of a mirrored row and its mirror image, in the order of a
/// dict that Python fills from the axis out (`Resistors.images`).
pub fn resistor_images(row: &Resistors) -> Vec<(String, String)> {
    images(&row.left, row.right.as_deref())
}

/// Each name of a mirrored row of sides `left` and `right` and the name at
/// its mirrored place, `left`'s first and `right`'s last, and so on, each
/// pair both ways round, in `left`'s order; none without `right`.
fn images(left: &[String], right: Option<&[String]>) -> Vec<(String, String)> {
    let Some(right) = right else {
        return Vec::new();
    };
    let mut found = InOrder::default();
    for (a, b) in left.iter().zip(right.iter().rev()) {
        found.insert(a.clone(), b.clone());
        found.insert(b.clone(), a.clone());
    }
    found.0
}

/// What `instances(names, name=...)` writes, as code.
pub fn instances_call(names: &str, name: &Value) -> String {
    format!("instances({}, name={})", quoted(names), name.repr())
}

/// The sides of `instances(names, name=..., ...)` (rows/testing.py), the row of
/// cells of Stick's `cells`, or what is wrong with its string
/// ([`halves`]).
pub fn instances(names: &str) -> Result<(Vec<String>, Option<Vec<String>>), Wrong> {
    halves(names)
}

/// What is wrong with a row of cells (`Instances.__post_init__`), in this
/// order: its sides (no names, halves of different lengths, a name twice),
/// the instances that it mirrors ([`instances_mirrored`]), and those that
/// it turns ([`instances_turned`]).
pub fn check_instances(row: &Instances) -> Result<(), Wrong> {
    sides_of(
        &row.left,
        row.right.as_deref(),
        "instances",
        "a row of cells places each instance once",
    )?;
    instances_mirrored(&row.names(), &row.mirrored)?;
    instances_turned(&row.names(), &row.turned)
}

/// The names of `listed` that `names` lacks, and those that it lists more
/// than once, each sorted, once.
fn strays_and_twice<'a>(
    names: &[String],
    listed: impl Iterator<Item = &'a String> + Clone,
) -> (Vec<&'a str>, Vec<&'a str>) {
    let mut strays: Vec<&str> = listed
        .clone()
        .filter(|n| !names.contains(n))
        .map(String::as_str)
        .collect();
    strays.sort();
    strays.dedup();
    let mut twice: Vec<&str> = listed
        .clone()
        .filter(|n| listed.clone().filter(|m| m == n).count() > 1)
        .map(String::as_str)
        .collect();
    twice.sort();
    twice.dedup();
    (strays, twice)
}

/// What is wrong with the instances that a row of cells of `names` mirrors,
/// `mirrored`: one that isn't the row's, and one named twice.
pub fn instances_mirrored(names: &[String], mirrored: &[String]) -> Result<(), Wrong> {
    let (strays, twice) = strays_and_twice(names, mirrored.iter());
    if !strays.is_empty() {
        return wrong(format!(
            "mirrors {}, which it doesn't name",
            strays.join(", ")
        ));
    }
    if !twice.is_empty() {
        return wrong(format!(
            "mirrors {} twice; name each instance that it mirrors once",
            twice.join(", ")
        ));
    }
    Ok(())
}

/// What is wrong with the instances that a row of cells of `names` turns,
/// `turned`: one that isn't the row's, one named twice, and a turn of none
/// of [`TURNS`] ([`check_turn`]), as a cell turns in any of them.
pub fn instances_turned(names: &[String], turned: &[(String, i64)]) -> Result<(), Wrong> {
    let (strays, twice) = strays_and_twice(names, turned.iter().map(|(n, _)| n));
    if !strays.is_empty() {
        return wrong(format!(
            "turns {}, which it doesn't name",
            strays.join(", ")
        ));
    }
    if !twice.is_empty() {
        return wrong(format!(
            "turns {} twice; give each instance that it turns one turn",
            twice.join(", ")
        ));
    }
    for (name, degrees) in turned {
        check_turn(name, *degrees)?;
    }
    Ok(())
}

/// A row of cells as the code that makes it, `instances(...)`, its
/// mirrored and its turned instances where it has some.
pub fn instances_repr(row: &Instances) -> String {
    let mut text = row.left.join(" ");
    if let Some(right) = &row.right {
        text += " | ";
        text += &right.join(" ");
    }
    let mirrored = if row.mirrored.is_empty() {
        String::new()
    } else {
        format!(", mirrored={}", crate::text::strs_repr(&row.mirrored))
    };
    let turned = if row.turned.is_empty() {
        String::new()
    } else {
        let items: Vec<String> = row
            .turned
            .iter()
            .map(|(n, d)| format!("{}: {d}", quoted(n)))
            .collect();
        format!(", turned={{{}}}", items.join(", "))
    };
    format!(
        "instances({}, name={}{mirrored}{turned})",
        quoted(&text),
        row.name.repr()
    )
}

/// What `capacitors(names, name=..., contacts=...)` writes, as code.
pub fn capacitors_call(names: &str, name: &Value, contacts: &Value) -> String {
    format!(
        "capacitors({}, name={}, contacts={})",
        quoted(names),
        name.repr(),
        contacts.repr()
    )
}

/// The capacitor of `capacitors(names, name=..., contacts=...)`
/// (`Capacitors` in native.py), or what is wrong with it: an axis ([`capacitor_words`]),
/// then contacts on neither side ([`contacts`]).
pub fn capacitors(names: &str, contacts: &Value) -> Result<Vec<String>, Wrong> {
    let words = capacitor_words(names)?;
    self::contacts(contacts)?;
    Ok(words)
}

/// The words of a row of a capacitor's string, or what is wrong with it: a
/// "|", as it has no axis.
pub fn capacitor_words(names: &str) -> Result<Vec<String>, Wrong> {
    let words = split(names);
    if words.iter().any(|word| word.contains('|')) {
        return wrong("a row draws one capacitor, so it has no axis, \"|\"");
    }
    Ok(words.iter().map(|word| word.to_string()).collect())
}

/// What is wrong with a row of a capacitor (`Capacitors.__post_init__`): no
/// capacitor or several ([`one_capacitor`]), then contacts on neither side
/// ([`contacts`]).
pub fn check_capacitors(row: &Capacitors) -> Result<(), Wrong> {
    one_capacitor(&row.names)?;
    contacts(&row.contacts)?;
    check_turned_capacitors(row)
}

/// What is wrong with a row of a capacitor's turn: a name that isn't its
/// capacitor's, more than one turn, and a turn other than 90, 180 and 270.
pub fn check_turned_capacitors(row: &Capacitors) -> Result<(), Wrong> {
    if row.turned.len() > 1 {
        return wrong("turns its capacitor more than once; give it one turn");
    }
    for (name, angle) in &row.turned {
        if !row.names.contains(name) {
            return wrong(format!("turns {name}, which it doesn't name"));
        }
        check_turn(name, *angle)?;
    }
    Ok(())
}

/// What is wrong with a row of a capacitor's `names` that aren't one.
pub fn one_capacitor(names: &[String]) -> Result<(), Wrong> {
    if names.is_empty() {
        return wrong("it names no capacitor; a row names one");
    }
    if names.len() > 1 {
        return wrong(format!(
            "it names {} capacitors; a row draws one capacitor: put each in a row of its own",
            names.len()
        ));
    }
    Ok(())
}

/// What is wrong with contacts on neither side of a capacitor's top plates.
pub fn contacts(contacts: &Value) -> Result<(), Wrong> {
    if matches!(contacts.str(), Some("left" | "right")) {
        return Ok(());
    }
    wrong(format!(
        "contacts is {}; its bottom plate's cuts stand \"left\" or \"right\" of its top plates",
        contacts.repr()
    ))
}

/// What `diodes(names, name=...)` writes, as code.
pub fn diodes_call(names: &str, name: &Value) -> String {
    format!("diodes({}, name={})", quoted(names), name.repr())
}

/// The diode of `diodes(names, name=...)`, or what is wrong with it: a
/// mark or an axis, as a row of one diode has neither, then no diode or
/// several ([`one_diode`]).
pub fn diodes(names: &str) -> Result<Vec<String>, Wrong> {
    let words = split(names);
    if let Some(glyph) = GLYPHS
        .iter()
        .find(|glyph| words.iter().any(|word| word.contains(**glyph)))
    {
        return wrong(format!(
            "its pattern holds {}; a row draws one diode, so it has no axis or marks",
            quoted(glyph)
        ));
    }
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    one_diode(&words)?;
    Ok(words)
}

/// What is wrong with a row of a diode (`Diodes.__post_init__`): its
/// pattern ([`diodes`]).
pub fn check_diodes(row: &Diodes) -> Result<(), Wrong> {
    diodes(&row.names.join(" ")).map(|_| ())
}

/// What is wrong with a row of a diode's `names` that aren't one.
pub fn one_diode(names: &[String]) -> Result<(), Wrong> {
    if names.is_empty() {
        return wrong("it names no diode; a row names one");
    }
    if names.len() > 1 {
        return wrong(format!(
            "it names {} diodes; a row draws one diode, with its own tap: put each in a \
             row of its own",
            names.len()
        ));
    }
    Ok(())
}

/// What `capacitor_units(pattern, name=..., legs=...)` writes, as code.
pub fn capacitor_units_call(pattern: &str, name: &Value, legs: &Value) -> String {
    format!(
        "capacitor_units({}, name={}, legs={})",
        quoted(pattern),
        name.repr(),
        legs.repr()
    )
}

/// The sides of `capacitor_units(pattern, name=..., legs=...)`
/// (native.py), or what is wrong with them ([`unit_places`]), then with
/// its legs ([`legs`]).
pub fn capacitor_units(
    pattern: &str,
    legs: &Value,
) -> Result<(Vec<String>, Option<Vec<String>>), Wrong> {
    let sides = unit_places(pattern)?;
    self::legs(legs)?;
    Ok(sides)
}

/// The sides of a row of capacitor units' pattern, its words, with `|` at
/// most once between a mirrored row's halves, or what is wrong with it: a
/// mark, a `|` against a name, more than one `|`, no capacitor, halves of
/// different lengths, or an empty place not mirroring an empty place.
pub fn unit_places(pattern: &str) -> Result<(Vec<String>, Option<Vec<String>>), Wrong> {
    let words = split(pattern);
    if let Some(mark) = MARKS
        .iter()
        .find(|mark| words.iter().any(|word| word.contains(**mark)))
    {
        return wrong(format!(
            "its pattern holds {}; a row of units names a capacitor or \"{EMPTY_PLACE}\" at each \
             place, with \"|\" at most once for an axis and no marks",
            quoted(mark)
        ));
    }
    let (left, right) = halves(pattern)?;
    unit_sides(&left, right.as_deref())?;
    Ok((left, right))
}

/// What is wrong with a row of capacitor units' sides: a glyph inside a
/// place, no capacitor, halves of different lengths, or a capacitor standing
/// opposite an empty place.
pub fn unit_sides(left: &[String], right: Option<&[String]>) -> Result<(), Wrong> {
    let all: Vec<&String> = left.iter().chain(right.into_iter().flatten()).collect();
    if let Some(glyph) = GLYPHS
        .iter()
        .find(|glyph| all.iter().any(|place| place.contains(**glyph)))
    {
        return wrong(format!(
            "its pattern holds {}; a row of units names a capacitor or \"{EMPTY_PLACE}\" at each \
             place, with \"|\" at most once for an axis and no marks",
            quoted(glyph)
        ));
    }
    if all
        .iter()
        .flat_map(|place| split(place))
        .all(|word| word == EMPTY_PLACE)
    {
        return wrong(format!(
            "it names no capacitor; a row of units names a capacitor at one place at least, and \
             \"{EMPTY_PLACE}\" at an empty one"
        ));
    }
    if let Some(right) = right {
        if left.len() != right.len() {
            let places = if left.len() == 1 { "place" } else { "places" };
            return wrong(format!(
                "it has {} {places} left of the axis and {} right of it; a mirrored row has as \
                 many places on each side, each the mirror image of the one at the mirrored place",
                left.len(),
                right.len()
            ));
        }
        for (a, b) in left.iter().zip(right.iter().rev()) {
            if (a == EMPTY_PLACE) != (b == EMPTY_PLACE) {
                let name = if a == EMPTY_PLACE { b } else { a };
                return wrong(format!(
                    "{name} stands opposite an empty place, \"{EMPTY_PLACE}\"; in a mirrored row \
                     of units an empty place mirrors an empty place"
                ));
            }
        }
    }
    Ok(())
}

/// What is wrong with legs on neither side of a row of units.
pub fn legs(legs: &Value) -> Result<(), Wrong> {
    if matches!(legs.str(), Some("down" | "up")) {
        return Ok(());
    }
    wrong(format!(
        "legs is {}; its units' legs leave them \"down\" or \"up\", towards a channel",
        legs.repr()
    ))
}

/// What is wrong with a row of capacitor units (`CapacitorUnits.__post_init__`):
/// its sides ([`unit_sides`]), its legs ([`legs`]), then its turns: a
/// capacitor that it doesn't name, one named twice, a turn of none of
/// [`TURNS`], and, in a mirrored row, a pair's units turned a quarter on
/// one side and not the other.
pub fn check_capacitor_units(row: &CapacitorUnits) -> Result<(), Wrong> {
    unit_sides(&row.places, row.right.as_deref())?;
    legs(&row.legs)?;
    let names = row.names();
    let (strays, twice) = strays_and_twice(&names, row.turned.iter().map(|(n, _)| n));
    if !strays.is_empty() {
        return wrong(format!(
            "turns {}, which it doesn't name",
            strays.join(", ")
        ));
    }
    if !twice.is_empty() {
        return wrong(format!(
            "turns {} twice; give each capacitor that it turns one turn",
            twice.join(", ")
        ));
    }
    for (name, degrees) in &row.turned {
        check_turn(name, *degrees)?;
    }
    if let Some(right) = &row.right {
        let quarter = |n: &str| unit_turn(row, n) % 180 == 90;
        for (a, b) in row.places.iter().zip(right.iter().rev()) {
            if a == EMPTY_PLACE {
                continue;
            }
            if quarter(a) != quarter(b) {
                let (turned, other) = if quarter(a) { (a, b) } else { (b, a) };
                return wrong(format!(
                    "turns {turned} a quarter, but not {other}, its mirror image; turn both of a \
                     pair alike"
                ));
            }
        }
    }
    Ok(())
}

/// What `frame(name)` writes, as code, as its errors name it.
pub fn frame_call(name: &Value) -> String {
    format!("frame({})", name.repr())
}

/// What is wrong with a frame of `rows` rows named `name` (native.py's
/// `Frame.__post_init__`): a name that isn't an ASCII letter or `_`, then
/// alphanumeric characters or `_` (`char::is_alphanumeric() || '_'`), and no
/// rows.
pub fn check_frame(name: &Value, rows: usize) -> Result<(), Wrong> {
    let named = name.str().is_some_and(|name| {
        let mut chars = name.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(crate::text::is_word)
    });
    if !named {
        return wrong("a frame's name is a letter or _, then letters, digits or _");
    }
    if rows == 0 {
        return wrong("a frame holds one row or more");
    }
    Ok(())
}

/// A dict of Python's, in the order that its keys were first inserted, a
/// key inserted again keeping its place.
pub(crate) struct InOrder<K, V>(pub Vec<(K, V)>);

impl<K, V> Default for InOrder<K, V> {
    fn default() -> Self {
        InOrder(Vec::new())
    }
}

impl<K: PartialEq, V> InOrder<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn insert(&mut self, key: K, value: V) {
        match self.0.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => *v = value,
            None => self.0.push((key, value)),
        }
    }

    /// The value of `key`, inserted as `value` if it has none.
    pub fn setdefault(&mut self, key: K, value: V) -> &mut V {
        let k = match self.0.iter().position(|(k, _)| *k == key) {
            Some(k) => k,
            None => {
                self.0.push((key, value));
                self.0.len() - 1
            }
        };
        &mut self.0[k].1
    }
}

#[cfg(test)]
#[path = "declarations_tests.rs"]
mod tests;
