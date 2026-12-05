// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Caller-independent inputs, errors and part placement resolution for
//! `schematic_geometry` (proposals/done/schematic_geometry.md, "The crate, and what
//! it shares").
//!
//! Neither `.schi` nor `.bench` syntax enters this crate: callers construct a
//! [`SceneInput`] with entry indices and optional [`SourceSpan`]s, and map any
//! returned [`GeometryError`] back to their own source files.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use scene_rust_proto::ledare::schematic as scene_proto;
use schematic_words::Name;
use symbol_rust_proto::ledare::schematic as symbol_proto;

use crate::coords::{Direction, GridBox, GridPoint, Transform, Turn};
use crate::symbols::{
    device_symbol, device_symbol_id, implicit_bulk_symbol, implicit_bulk_symbol_id, validate_symbol,
};
use crate::wire::resolve_wire_steps;

/// Optional 1-based line and column range in a caller's source file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SourceSpan {
    /// 1-based start line.
    pub line: u32,
    /// 1-based start column (in characters).
    pub column: u32,
    /// 1-based end line.
    pub end_line: u32,
    /// 1-based end column (exclusive, in characters).
    pub end_column: u32,
}

impl SourceSpan {
    /// Creates a [`SourceSpan`].
    pub const fn new(line: u32, column: u32, end_line: u32, end_column: u32) -> Self {
        Self {
            line,
            column,
            end_line,
            end_column,
        }
    }

    /// Converts to the protobuf [`scene_proto::SourceSpan`].
    pub fn to_proto(self) -> scene_proto::SourceSpan {
        scene_proto::SourceSpan {
            line: self.line,
            column: self.column,
            end_line: self.end_line,
            end_column: self.end_column,
            ..Default::default()
        }
    }
}

/// Identifies which caller input entry a [`GeometryError`] belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryKind {
    /// Port at `SceneInput::ports[index]`.
    Port(usize),
    /// Part at `SceneInput::parts[index]`.
    Part(usize),
    /// Wire at `SceneInput::wires[index]`.
    Wire(usize),
    /// Label at `SceneInput::labels[index]`.
    Label(usize),
    /// Declared pair at `SceneInput::pairs[index]`.
    Pair(usize),
    /// Module-level error not tied to one entry.
    Module,
}

/// A refusal produced by [`part_places`] or [`crate::resolve`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeometryError {
    /// Which entry in [`SceneInput`] caused the refusal.
    pub entry: EntryKind,
    /// Optional source span copied from that entry.
    pub source: Option<SourceSpan>,
    /// Human-readable explanation, including coordinates where applicable.
    pub message: String,
}

impl GeometryError {
    /// Creates a [`GeometryError`].
    pub fn new(entry: EntryKind, source: Option<SourceSpan>, message: impl Into<String>) -> Self {
        Self {
            entry,
            source,
            message: message.into(),
        }
    }
}

impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for GeometryError {}

/// Signal direction of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortDirection {
    /// Input port (`inp`, `bias`, `clock`).
    Input,
    /// Output port (`out`).
    Output,
    /// Bidirectional port (`inout`, `supply`, `ground`).
    Inout,
}

impl PortDirection {
    /// Converts to [`scene_proto::PortDirection`].
    pub const fn to_proto(self) -> scene_proto::PortDirection {
        match self {
            Self::Input => scene_proto::PortDirection::INPUT,
            Self::Output => scene_proto::PortDirection::OUTPUT,
            Self::Inout => scene_proto::PortDirection::INOUT,
        }
    }
}

/// Semantic role of a port.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PortRole {
    /// Regular signal (`inp`, `out`, `inout`).
    Signal,
    /// Power supply (`supply`).
    Supply,
    /// Reference ground (`ground`).
    Ground,
    /// Analog bias (`bias`).
    Bias,
    /// Clock signal (`clock`).
    Clock,
}

/// Reference to a named pin on a named part (`"M1.g"`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PinRef {
    /// Part name.
    pub part: String,
    /// Pin name on that part.
    pub pin: String,
}

impl PinRef {
    /// Creates a [`PinRef`].
    pub fn new(part: impl Into<String>, pin: impl Into<String>) -> Self {
        Self {
            part: part.into(),
            pin: pin.into(),
        }
    }

    /// Converts to [`scene_proto::PinRef`].
    pub fn to_proto(&self) -> scene_proto::PinRef {
        scene_proto::PinRef {
            part: self.part.clone(),
            pin: self.pin.clone(),
            ..Default::default()
        }
    }
}

impl fmt::Display for PinRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.part, self.pin)
    }
}

/// Where a port's flag is placed (`at = (x, y)` or `at = "M1.g"`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortAt {
    /// Free grid point; reached by one wire naming `WireStep::Port`.
    Point(GridPoint),
    /// Attached directly to a part's pin, putting that pin on the port's net.
    Pin(PinRef),
}

/// A declared module port.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortInput {
    /// Port name (also the name of its net inside the module).
    pub name: String,
    /// Port signal direction.
    pub direction: PortDirection,
    /// Port role.
    pub role: PortRole,
    /// Optional flag placement.
    pub at: Option<PortAt>,
    /// `no_connect = True`: nothing inside the module connects to this port.
    pub no_connect: bool,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// Built-in device kind (PDK devices and ideal testbench elements).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DeviceKind {
    /// NMOS transistor.
    Nmos,
    /// PMOS transistor.
    Pmos,
    /// Three-terminal NPN bipolar junction transistor (`c` top, `b` left, `e` bottom).
    Npn,
    /// Three-terminal PNP bipolar junction transistor (`e` top, `b` left, `c` bottom).
    Pnp,
    /// Three-terminal PDK resistor.
    Resistor,
    /// Two-terminal PDK or ideal capacitor.
    Capacitor,
    /// Two-terminal PDK diode.
    Diode,
    /// Ideal independent voltage source (`p` positive, `n` negative).
    Vsource,
    /// Ideal independent current source (current flows `p -> n`).
    Isource,
    /// Two-terminal ideal inductor.
    Inductor,
    /// Two-terminal ideal resistor (no substrate body terminal).
    IdealResistor,
}

impl DeviceKind {
    /// Lowercase word for this device kind (`"nmos"`, `"pmos"`, ...).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nmos => "nmos",
            Self::Pmos => "pmos",
            Self::Npn => "npn",
            Self::Pnp => "pnp",
            Self::Resistor => "resistor",
            Self::Capacitor => "capacitor",
            Self::Diode => "diode",
            Self::Vsource => "vsource",
            Self::Isource => "isource",
            Self::Inductor => "inductor",
            Self::IdealResistor => "ideal_resistor",
        }
    }

    /// Canonical electrical pin names for this device kind, in symbol pin
    /// order.
    pub const fn pin_names(self) -> &'static [&'static str] {
        match self {
            Self::Nmos => &["d", "g", "s", "b"],
            Self::Pmos => &["s", "g", "d", "b"],
            Self::Npn => &["c", "b", "e"],
            Self::Pnp => &["e", "b", "c"],
            Self::Resistor => &["a", "b", "body"],
            Self::Capacitor => &["a", "b"],
            Self::Diode => &["a", "c"],
            Self::Vsource => &["p", "n"],
            Self::Isource => &["p", "n"],
            Self::Inductor => &["a", "b"],
            Self::IdealResistor => &["a", "b"],
        }
    }
}

/// Kind of a placed part in a schematic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartKind {
    /// Built-in device.
    Device(DeviceKind),
    /// Instance of a child block (or bench DUT/driver).
    Instance,
}

impl PartKind {
    /// String tag stored in `ScenePart.kind`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Device(d) => d.as_str(),
            Self::Instance => "instance",
        }
    }
}

/// A placed part in a schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct PartInput {
    /// Part name (unique within the module).
    pub name: String,
    /// Built-in device kind or child instance.
    pub kind: PartKind,
    /// Optional explicit symbol id (defaults to built-in id for devices, or
    /// `child_module` / `instance:<name>` for instances).
    pub symbol_id: Option<String>,
    /// Explicit symbol for an `Instance` (optional override for devices;
    /// defaults to built-in device symbol).
    pub symbol: Option<symbol_proto::Symbol>,
    /// Optional expected electrical port names for an `Instance` (validated
    /// against the instance's symbol in [`part_places`] and [`crate::resolve`]).
    pub expected_ports: Option<Vec<String>>,
    /// Origin placement on the integer grid.
    pub at: GridPoint,
    /// Mirror left-to-right about origin before turning.
    pub flip: bool,
    /// Counterclockwise turn in degrees (`0`, `90`, `180`, `270`).
    pub turn: i32,
    /// Device class (`"core"`, etc.); empty for instances.
    pub device_class: String,
    /// Evaluated size text displayed beside the part (e.g. `"2u/0.18u"`).
    pub size_text: String,
    /// Source formula text for the size.
    pub size_formula: String,
    /// Child module name for instances; empty for devices.
    pub child_module: String,
    /// Optional documentation string.
    pub doc: String,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// An orthogonal routing track: a vertical line `x(c)` or horizontal line
/// `y(c)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Track {
    /// Vertical line `x = c`.
    X(i32),
    /// Horizontal line `y = c`.
    Y(i32),
}

impl fmt::Display for Track {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::X(c) => write!(f, "x({c})"),
            Self::Y(c) => write!(f, "y({c})"),
        }
    }
}

/// One step in a wire's `steps` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireStep {
    /// Start or end at a part's pin (`"M1.g"`).
    Pin(PinRef),
    /// Start or end at a port's flag (`port("a")`).
    Port(String),
    /// Start or end at an explicit grid point `(x, y)`.
    Point(GridPoint),
    /// An intermediate (or terminating) track (`x(8)` or `y(24)`).
    Track(Track),
}

/// A wire statement `wire(net, steps)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireInput {
    /// Net name.
    pub net: String,
    /// Ordered steps: start anchor, zero or more tracks, and optional end
    /// anchor (or ending on the last track).
    pub steps: Vec<WireStep>,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// Where a label is placed (`at = "MP.b"` or `at = (x, y)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelAt {
    /// Attached to a part's pin, putting that pin on the label's net.
    Pin(PinRef),
    /// Placed at a point on a wire of the label's net.
    Point(GridPoint),
}

/// A label statement `label(net, at = ..., side = ...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LabelInput {
    /// Net name.
    pub net: String,
    /// Placement at a pin or on a wire.
    pub at: LabelAt,
    /// Optional explicit side override (forbidden on supply/ground labels).
    pub side: Option<Direction>,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// Structural pair intent kind used by style notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PairKind {
    /// `mirrored(a, b)`.
    Mirrored,
    /// `symmetric(a, b)`.
    Symmetric,
}

impl PairKind {
    /// Lowercase word (`"mirrored"` or `"symmetric"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mirrored => "mirrored",
            Self::Symmetric => "symmetric",
        }
    }
}

/// A declared `mirrored` or `symmetric` pair, checked by style notes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairInput {
    /// First part name.
    pub a: String,
    /// Second part name.
    pub b: String,
    /// Whether this pair is `mirrored` or `symmetric`.
    pub kind: PairKind,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// Complete caller-independent input for resolving a schematic or bench
/// fixture picture into connectivity and a [`scene_proto::Scene`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SceneInput {
    /// Module name.
    pub module: String,
    /// Source file path (for `Scene.source_path`).
    pub source_path: String,
    /// Module docstring (for `Scene.doc`).
    pub doc: String,
    /// Declared ports (empty for bench fixtures).
    pub ports: Vec<PortInput>,
    /// Placed parts in declaration order.
    pub parts: Vec<PartInput>,
    /// Wire statements in author order.
    pub wires: Vec<WireInput>,
    /// Label statements in author order.
    pub labels: Vec<LabelInput>,
    /// Declared `mirrored` / `symmetric` pairs for style checks.
    pub pairs: Vec<PairInput>,
    /// Parts excluded by `when` in this variant (`part_name -> when_text`),
    /// used to produce helpful diagnostics if referenced by a wire or label.
    pub absent_parts: BTreeMap<String, String>,
    /// Optional ground net name for portless bench fixtures so its labels are
    /// drawn with the ground symbol.
    pub ground_net: Option<String>,
    /// Whether to enforce the manufacturable module nets' rule (non-port net
    /// on >= 2 pins, non-`no_connect` port on >= 1 pin, `no_connect` port on 0
    /// pins). True for `.schi`, false for `.bench` fixtures.
    pub check_nets_rule: bool,
    /// When true, MOSFET `size_text` values are formatted in bare micrometres
    /// without `µ` suffixes, so [`crate::resolve`] appends `"W/L in µm"` to
    /// `Scene.legend`.
    pub sizes_in_um: bool,
}

/// Electrical pin table of one part for connectivity-only resolution (no
/// symbol, transform, or coordinates required).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectivityPart {
    /// Part name (unique within the module).
    pub name: String,
    /// Electrical pin names in canonical order.
    pub pins: Vec<String>,
    /// Optional source span.
    pub source: Option<SourceSpan>,
}

/// Caller-independent input for connectivity-only resolution
/// ([`crate::resolve_connectivity`]), used by circuit-only paths
/// (`ScriptGenerator`, bench runner, `hooks_spec`) that need pin-to-net
/// bindings without symbols, transforms, or picture checks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectivityInput {
    /// Declared ports (empty for bench fixtures).
    pub ports: Vec<PortInput>,
    /// Parts with their names and electrical pin tables.
    pub parts: Vec<ConnectivityPart>,
    /// Wire statements in author order.
    pub wires: Vec<WireInput>,
    /// Label statements in author order.
    pub labels: Vec<LabelInput>,
    /// Parts excluded by `when` in this variant (`part_name -> when_text`),
    /// used to produce helpful diagnostics if referenced by a wire or label.
    pub absent_parts: BTreeMap<String, String>,
    /// Optional ground net name for portless bench fixtures (used to refuse
    /// `side` on ground labels).
    pub ground_net: Option<String>,
    /// Whether to enforce the manufacturable module nets' rule.
    pub check_nets_rule: bool,
}

/// Summary of one declared port in [`Connectivity`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectivityPort {
    /// Port name.
    pub name: String,
    /// Port signal direction.
    pub direction: PortDirection,
    /// Port role.
    pub role: PortRole,
    /// Whether the port is marked `no_connect = True`.
    pub no_connect: bool,
}

/// Result of connectivity-only resolution ([`crate::resolve_connectivity`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connectivity {
    /// Per-part pin connectivity in `input.parts` order:
    /// `(part_name, vec![(pin_name, net_name), ...])`, with pins in each
    /// part's declared pin order.
    pub pin_nets: Vec<(String, Vec<(String, String)>)>,
    /// All resolved nets mapped to their connected pins, sorted by net name.
    pub nets: BTreeMap<String, Vec<PinRef>>,
    /// Declared ports in declaration order.
    pub ports: Vec<ConnectivityPort>,
}

/// Per-wire bend resolution result for `schi_places`
/// ([`resolve_wire_places`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WirePlace {
    /// Index into the caller's `wires` slice.
    pub wire_idx: usize,
    /// Net name stated on the wire.
    pub net: String,
    /// Resolved start, bend, and end points, or the error explaining why this
    /// wire could not resolve.
    pub result: Result<Vec<GridPoint>, GeometryError>,
}

/// Resolved world-space placement of a single pin on a part (for
/// `schi_places` and internal resolution).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinPlace {
    /// Pin name.
    pub name: String,
    /// World coordinate of the pin.
    pub at: GridPoint,
    /// World outward direction of the pin.
    pub direction: Direction,
    /// Whether the pin stands strictly inside its part's bounding box.
    pub inside_box: bool,
    /// World coordinate where the pin's outward ray meets the part's box edge
    /// (equal to `at` when the pin is already on the edge).
    pub box_edge: GridPoint,
}

/// Resolved world-space placement of a part (box, text room, and pins),
/// independent of wires or labels.
#[derive(Clone, Debug, PartialEq)]
pub struct PartPlace {
    /// Part name.
    pub name: String,
    /// Part kind.
    pub kind: PartKind,
    /// Resolved symbol identifier.
    pub symbol_id: String,
    /// Base (untransformed) symbol.
    pub symbol: symbol_proto::Symbol,
    /// Applied transform.
    pub transform: Transform,
    /// Transformed world bounding box.
    pub box_world: GridBox,
    /// Transformed world text room.
    pub text_room_world: GridBox,
    /// Resolved pins in symbol pin order.
    pub pins: Vec<PinPlace>,
}

/// Returns `(default_pmos_bulk, default_nmos_bulk)` from declared `ports` and
/// optional bench `ground_net`.
///
/// A polarity has an unambiguous default bulk rail iff `ports` declares
/// **exactly one** port of its role (`Supply` for PMOS, `Ground` for NMOS,
/// falling back to `ground_net` when `ports` has zero `Ground` ports).
pub(crate) fn default_bulk_nets<'a>(
    ports: &'a [PortInput],
    ground_net: Option<&'a str>,
) -> (Option<&'a str>, Option<&'a str>) {
    let mut supplies = ports.iter().filter(|p| p.role == PortRole::Supply);
    let default_pmos = match (supplies.next(), supplies.next()) {
        (Some(p), None) => Some(p.name.as_str()),
        _ => None,
    };
    let mut grounds = ports.iter().filter(|p| p.role == PortRole::Ground);
    let default_nmos = match (grounds.next(), grounds.next()) {
        (Some(p), None) => Some(p.name.as_str()),
        (None, None) => ground_net,
        _ => None,
    };
    (default_pmos, default_nmos)
}

/// Identifies the indices in `parts` of devices eligible for Ledare's compact
/// implicit-bulk/body symbols (`device:nmos_3t`, `device:pmos_3t`, and
/// `device:resistor_2t`).
///
/// A MOSFET (`b` pin) or PDK resistor (`body` pin) qualifies iff it carries no
/// custom `symbol` / `symbol_id`, its kind has an unambiguous default rail
/// (single `Supply` for PMOS, single `Ground` or bench `ground_net` for NMOS
/// and PDK resistors), its bulk/body pin has no attached wire or port flag, and
/// every `LabelAt::Pin` label on that pin (at least one) names that default
/// rail.
pub(crate) fn implicit_bulk_part_indices(
    ports: &[PortInput],
    parts: &[PartInput],
    wires: &[WireInput],
    labels: &[LabelInput],
    ground_net: Option<&str>,
) -> BTreeSet<usize> {
    let (default_pmos, default_nmos) = default_bulk_nets(ports, ground_net);
    if default_pmos.is_none() && default_nmos.is_none() {
        return BTreeSet::new();
    }

    let mut pin_wired_or_flagged: BTreeSet<(&str, &str)> = BTreeSet::new();
    for port in ports {
        if let Some(PortAt::Pin(pr)) = &port.at
            && matches!(pr.pin.as_str(), "b" | "body")
        {
            pin_wired_or_flagged.insert((pr.part.as_str(), pr.pin.as_str()));
        }
    }
    for wire in wires {
        for step in &wire.steps {
            if let WireStep::Pin(pr) = step
                && matches!(pr.pin.as_str(), "b" | "body")
            {
                pin_wired_or_flagged.insert((pr.part.as_str(), pr.pin.as_str()));
            }
        }
    }

    let mut pin_label_nets: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for label in labels {
        if let LabelAt::Pin(pr) = &label.at
            && matches!(pr.pin.as_str(), "b" | "body")
        {
            pin_label_nets
                .entry((pr.part.as_str(), pr.pin.as_str()))
                .or_default()
                .push(label.net.as_str());
        }
    }

    let mut eligible = BTreeSet::new();
    for (idx, part) in parts.iter().enumerate() {
        if part.symbol.is_some() || part.symbol_id.is_some() {
            continue;
        }
        let (bulk_pin, default_rail) = match part.kind {
            PartKind::Device(DeviceKind::Nmos) => ("b", default_nmos),
            PartKind::Device(DeviceKind::Pmos) => ("b", default_pmos),
            PartKind::Device(DeviceKind::Resistor) => ("body", default_nmos),
            _ => continue,
        };
        let Some(rail) = default_rail else {
            continue;
        };
        if pin_wired_or_flagged.contains(&(part.name.as_str(), bulk_pin)) {
            continue;
        }
        let Some(nets) = pin_label_nets.get(&(part.name.as_str(), bulk_pin)) else {
            continue;
        };
        if !nets.is_empty() && nets.iter().all(|&n| n == rail) {
            eligible.insert(idx);
        }
    }
    eligible
}

/// Resolves every part's world bounding box, text room, and pin positions and
/// directions without requiring wires or labels to pass checks (for standalone
/// placement inspection).
///
/// MOSFETs default to their 4-terminal symbols here; call
/// [`scene_part_places`] when ports, wires, and labels are available so
/// implicit-bulk MOSFETs report their compact 3-terminal boxes and text rooms.
pub fn part_places(parts: &[PartInput]) -> Result<Vec<PartPlace>, Vec<GeometryError>> {
    part_places_with_implicit(parts, &BTreeSet::new())
}

/// Resolves every part's world bounding box, text room, and pin positions and
/// directions using scene port/wire/label context so default-rail implicit-bulk
/// MOSFETs report their compact 3-terminal symbols (consistent with
/// [`crate::resolve`], used by `schi_places`).
pub fn scene_part_places(
    ports: &[PortInput],
    parts: &[PartInput],
    wires: &[WireInput],
    labels: &[LabelInput],
    ground_net: Option<&str>,
) -> Result<Vec<PartPlace>, Vec<GeometryError>> {
    let implicit = implicit_bulk_part_indices(ports, parts, wires, labels, ground_net);
    part_places_with_implicit(parts, &implicit)
}

/// Why `name` is refused if it differs from an earlier part's name only in
/// case, which SPICE reads as one name; `first` holds the first spelling of
/// each name by its lower case, and takes `name`'s if it is the first.
pub(crate) fn part_case_clash<'a>(
    name: &'a str,
    first: &mut BTreeMap<String, &'a str>,
) -> Option<String> {
    let earlier = *first.entry(name.to_ascii_lowercase()).or_insert(name);
    (earlier != name).then(|| {
        format!(
            "part `{name}` differs from part `{earlier}` only in case, which SPICE does not distinguish: name them apart"
        )
    })
}

pub(crate) fn part_places_with_implicit(
    parts: &[PartInput],
    implicit_parts: &BTreeSet<usize>,
) -> Result<Vec<PartPlace>, Vec<GeometryError>> {
    let mut errors = Vec::new();
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    let mut by_lower: BTreeMap<String, &str> = BTreeMap::new();
    let mut places = Vec::with_capacity(parts.len());

    for (idx, part) in parts.iter().enumerate() {
        let entry = EntryKind::Part(idx);
        if let Err(err) = Name::part(&part.name) {
            errors.push(GeometryError::new(entry, part.source, err.to_string()));
        }
        if !seen_names.insert(part.name.as_str()) {
            errors.push(GeometryError::new(
                entry,
                part.source,
                format!("duplicate part name `{}`", part.name),
            ));
        }
        if let Some(message) = part_case_clash(&part.name, &mut by_lower) {
            errors.push(GeometryError::new(entry, part.source, message));
        }
        let turn = match Turn::from_degrees(part.turn) {
            Some(t) => t,
            None => {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!(
                        "part `{}` has invalid `turn = {}`: expected 0, 90, 180 or 270",
                        part.name, part.turn
                    ),
                ));
                Turn::D0
            }
        };

        let (symbol_id, symbol) = match (part.kind, &part.symbol) {
            (PartKind::Device(dk), None) => {
                let (canonical_id, builtin) = if implicit_parts.contains(&idx)
                    && let (Some(imp_id), Some(imp_sym)) =
                        (implicit_bulk_symbol_id(dk), implicit_bulk_symbol(dk))
                {
                    (imp_id, imp_sym)
                } else {
                    (device_symbol_id(dk), device_symbol(dk))
                };
                let id = match &part.symbol_id {
                    None => canonical_id.to_string(),
                    Some(custom_id) => {
                        if let Err(msg) =
                            validate_device_symbol_id(&part.name, dk, custom_id, &builtin, &builtin)
                        {
                            errors.push(GeometryError::new(entry, part.source, msg));
                            continue;
                        }
                        custom_id.clone()
                    }
                };
                if let Some(expected) = &part.expected_ports {
                    let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
                    if let Err(sym_errs) = validate_symbol(&builtin, Some(&expected_refs)) {
                        for se in sym_errs {
                            errors.push(GeometryError::new(
                                entry,
                                part.source,
                                format!("part `{}` does not match expected ports: {se}", part.name),
                            ));
                        }
                        continue;
                    }
                }
                (id, builtin)
            }
            (PartKind::Device(dk), Some(sym)) => {
                if let Err(sym_errs) = validate_symbol(sym, Some(dk.pin_names())) {
                    for se in sym_errs {
                        errors.push(GeometryError::new(
                            entry,
                            part.source,
                            format!("part `{}` has invalid symbol: {se}", part.name),
                        ));
                    }
                    continue;
                }
                if let Some(expected) = &part.expected_ports {
                    let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
                    if let Err(sym_errs) = validate_symbol(sym, Some(&expected_refs)) {
                        for se in sym_errs {
                            errors.push(GeometryError::new(
                                entry,
                                part.source,
                                format!("part `{}` does not match expected ports: {se}", part.name),
                            ));
                        }
                        continue;
                    }
                }
                let builtin = device_symbol(dk);
                let canonical_id = device_symbol_id(dk);
                let id = match &part.symbol_id {
                    None => {
                        if *sym == builtin {
                            canonical_id.to_string()
                        } else {
                            format!("custom:{}", part.name)
                        }
                    }
                    Some(custom_id) => {
                        if let Err(msg) =
                            validate_device_symbol_id(&part.name, dk, custom_id, sym, &builtin)
                        {
                            errors.push(GeometryError::new(entry, part.source, msg));
                            continue;
                        }
                        custom_id.clone()
                    }
                };
                (id, sym.clone())
            }
            (PartKind::Instance, Some(sym)) => {
                let expected_refs: Option<Vec<&str>> = part
                    .expected_ports
                    .as_ref()
                    .map(|ps| ps.iter().map(String::as_str).collect());
                if let Err(sym_errs) = validate_symbol(sym, expected_refs.as_deref()) {
                    for se in sym_errs {
                        errors.push(GeometryError::new(
                            entry,
                            part.source,
                            format!("instance `{}` has invalid symbol: {se}", part.name),
                        ));
                    }
                    continue;
                }
                let id = match &part.symbol_id {
                    Some(custom_id) => {
                        if custom_id.is_empty() {
                            errors.push(GeometryError::new(
                                entry,
                                part.source,
                                format!("instance `{}` has an empty `symbol_id`", part.name),
                            ));
                            continue;
                        }
                        if custom_id.starts_with("flag:") || custom_id.starts_with("device:") {
                            errors.push(GeometryError::new(
                                entry,
                                part.source,
                                format!(
                                    "instance `{}` cannot use reserved symbol id `{custom_id}` (`flag:` and `device:` prefixes are reserved for built-in symbols)",
                                    part.name
                                ),
                            ));
                            continue;
                        }
                        custom_id.clone()
                    }
                    None => {
                        if !part.child_module.is_empty() {
                            format!("module:{}", part.child_module)
                        } else {
                            format!("instance:{}", part.name)
                        }
                    }
                };
                (id, sym.clone())
            }
            (PartKind::Instance, None) => {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!("instance `{}` has no symbol", part.name),
                ));
                continue;
            }
        };

        let transform = Transform::new(part.at, part.flip, turn);
        let base_box = symbol
            .r#box
            .as_option()
            .map(GridBox::from_proto)
            .unwrap_or_default();
        let Some(base_text_room) = symbol.text_room.as_option().map(GridBox::from_proto) else {
            errors.push(GeometryError::new(
                entry,
                part.source,
                format!("part `{}` symbol is missing its `text_room`", part.name),
            ));
            continue;
        };
        let Some(box_world) = transform.apply_box(base_box) else {
            errors.push(GeometryError::new(
                entry,
                part.source,
                format!(
                    "part `{}` symbol box {base_box} overflows i32 grid coordinates when placed at {}",
                    part.name, part.at
                ),
            ));
            continue;
        };
        let Some(text_room_world) = transform.apply_box(base_text_room) else {
            errors.push(GeometryError::new(
                entry,
                part.source,
                format!(
                    "part `{}` text room {base_text_room} overflows i32 grid coordinates when placed at {}",
                    part.name, part.at
                ),
            ));
            continue;
        };

        let mut transform_failed = false;
        for (si, shape) in symbol.shapes.iter().enumerate() {
            if transform.apply_shape(shape).is_none() {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!(
                        "part `{}` symbol shape #{si} overflows to non-finite coordinates when placed at {}",
                        part.name, part.at
                    ),
                ));
                transform_failed = true;
                break;
            }
        }
        if !transform_failed {
            for (ti, text) in symbol.texts.iter().enumerate() {
                if transform.apply_symbol_text(text).is_none() {
                    errors.push(GeometryError::new(
                        entry,
                        part.source,
                        format!(
                            "part `{}` symbol text #{ti} overflows to non-finite coordinates when placed at {}",
                            part.name, part.at
                        ),
                    ));
                    transform_failed = true;
                    break;
                }
            }
        }
        if transform_failed {
            continue;
        }

        let mut pins = Vec::with_capacity(symbol.pins.len());
        let mut pin_failed = false;
        for pin in &symbol.pins {
            let Some(local_at_proto) = pin.at.as_option() else {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!("part `{}` pin `{}` is missing `at`", part.name, pin.name),
                ));
                pin_failed = true;
                break;
            };
            let local_at = GridPoint::from_proto(local_at_proto);
            let local_dir = pin
                .direction
                .as_known()
                .and_then(Direction::from_proto)
                .unwrap_or(Direction::Right);
            let Some(at) = transform.apply_grid(local_at) else {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!(
                        "part `{}` pin `{}` overflows i32 grid coordinates when placed at {}",
                        part.name, pin.name, part.at
                    ),
                ));
                pin_failed = true;
                break;
            };
            if pin.has_label && transform.apply_symbol_pin(pin).is_none() {
                errors.push(GeometryError::new(
                    entry,
                    part.source,
                    format!(
                        "part `{}` pin `{}` label overflows to non-finite coordinates when placed at {}",
                        part.name, pin.name, part.at
                    ),
                ));
                pin_failed = true;
                break;
            }
            let direction = transform.apply_direction(local_dir);
            let inside_box = box_world.strictly_contains(at);
            let box_edge = box_world.ray_to_edge(at, direction);
            pins.push(PinPlace {
                name: pin.name.clone(),
                at,
                direction,
                inside_box,
                box_edge,
            });
        }
        if pin_failed {
            continue;
        }

        places.push(PartPlace {
            name: part.name.clone(),
            kind: part.kind,
            symbol_id,
            symbol,
            transform,
            box_world,
            text_room_world,
            pins,
        });
    }

    if errors.is_empty() {
        Ok(places)
    } else {
        Err(errors)
    }
}

fn validate_device_symbol_id(
    part_name: &str,
    dk: DeviceKind,
    custom_id: &str,
    sym: &symbol_proto::Symbol,
    builtin: &symbol_proto::Symbol,
) -> Result<(), String> {
    if custom_id.is_empty() {
        return Err(format!("part `{part_name}` has an empty `symbol_id`"));
    }
    if custom_id.starts_with("flag:") {
        return Err(format!(
            "part `{part_name}` cannot use reserved symbol id `{custom_id}` (`flag:` prefix is reserved for port flags)"
        ));
    }
    if custom_id.starts_with("device:") {
        if implicit_bulk_symbol_id(dk) == Some(custom_id) {
            return Err(format!(
                "part `{part_name}` cannot explicitly set reserved implicit-bulk symbol id `{custom_id}`; leave `symbol` and `symbol_id` unset for automatic default-rail bulk selection"
            ));
        }
        if custom_id != device_symbol_id(dk) || sym != builtin {
            return Err(format!(
                "part `{part_name}` cannot bind reserved symbol id `{custom_id}` to a different symbol definition"
            ));
        }
    }
    Ok(())
}

/// Resolves each wire's bend points independently against resolved `parts` and
/// `ports`, without failing other wires when one wire has an error or when
/// later picture checks would fail (for `schi_places`).
pub fn resolve_wire_places(
    parts: &[PartPlace],
    ports: &[PortInput],
    wires: &[WireInput],
) -> Vec<WirePlace> {
    let mut pin_lookup: BTreeMap<(&str, &str), (GridPoint, Direction, bool)> = BTreeMap::new();
    for part in parts {
        let is_mosfet = matches!(
            part.kind,
            PartKind::Device(DeviceKind::Nmos | DeviceKind::Pmos)
        );
        for pin in &part.pins {
            pin_lookup.insert(
                (part.name.as_str(), pin.name.as_str()),
                (pin.at, pin.direction, is_mosfet),
            );
        }
    }
    let mut port_map: BTreeMap<&str, &PortInput> = BTreeMap::new();
    for port in ports {
        port_map.insert(port.name.as_str(), port);
    }

    wires
        .iter()
        .enumerate()
        .map(|(idx, wire)| {
            let entry = EntryKind::Wire(idx);
            let mut port_err = None;
            let last_idx = wire.steps.len().saturating_sub(1);
            for (step_idx, step) in wire.steps.iter().enumerate() {
                if let WireStep::Port(name) = step
                    && (step_idx == 0 || step_idx == last_idx)
                {
                    match port_map.get(name.as_str()) {
                        None => {
                            port_err = Some(GeometryError::new(
                                entry,
                                wire.source,
                                format!(
                                    "wire for net `{}` names `port(\"{name}\")`, which is no port of the module",
                                    wire.net
                                ),
                            ));
                            break;
                        }
                        Some(p) if wire.net != p.name => {
                            port_err = Some(GeometryError::new(
                                entry,
                                wire.source,
                                format!(
                                    "wire for net `{}` names `port(\"{name}\")`, which belongs to port `{name}`",
                                    wire.net
                                ),
                            ));
                            break;
                        }
                        Some(p) => match &p.at {
                            None => {
                                port_err = Some(GeometryError::new(
                                    entry,
                                    wire.source,
                                    format!(
                                        "wire for net `{}` names `port(\"{name}\")`, but port `{name}` states no `at`",
                                        wire.net
                                    ),
                                ));
                                break;
                            }
                            Some(PortAt::Pin(pin_ref)) => {
                                port_err = Some(GeometryError::new(
                                    entry,
                                    wire.source,
                                    format!(
                                        "wire for net `{}` names `port(\"{name}\")`, but port `{name}` is placed at pin `{pin_ref}` (not a point)",
                                        wire.net
                                    ),
                                ));
                                break;
                            }
                            Some(PortAt::Point(_)) => {}
                        },
                    }
                }
            }

            let result = if let Some(err) = port_err {
                Err(err)
            } else {
                resolve_wire_steps(
                    idx,
                    &wire.net,
                    &wire.steps,
                    |pin_ref| {
                        pin_lookup
                            .get(&(pin_ref.part.as_str(), pin_ref.pin.as_str()))
                            .copied()
                    },
                    |port_name| match port_map.get(port_name).and_then(|p| p.at.as_ref()) {
                        Some(PortAt::Point(pt)) => Some(*pt),
                        _ => None,
                    },
                    wire.source,
                )
                .map(|rw| rw.points)
            };

            WirePlace {
                wire_idx: idx,
                net: wire.net.clone(),
                result,
            }
        })
        .collect()
}
