// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A `.schi` file that reads: its named formulas and its schematic, as the
//! file states them (proposals/done/schematic_format.md, "The format";
//! proposals/done/schematic_geometry.md, "The format"). Each part of it keeps its
//! range in the text, where an error of it stands and where the declarations
//! place it. A formula is kept as its tree, which the reader typed at its
//! position.
//!
//! What a keyword whose value is a literal gives where a call leaves it out,
//! its table's default, is no different from that value written: the model
//! holds the value, and the printer leaves a default out, as it says
//! nothing. A keyword whose value is a formula is kept as written, a
//! default's value too, as a formula is.

pub use formulas::{Binding, Node, Span, Spanned, When, WhenTerm};
pub use schematic_words::{DeviceWord, GroupWord, NetWord, PairWord, PortWord, PresetWord, Size};

use formulas::Expr;
use reference_kinds::Kind;

/// A `.schi` file that reads: its file comment, its named formulas, in order,
/// and its schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The leading comment lines without their `#` markers or separator spaces.
    pub file_comment: Vec<String>,
    /// The formulas bound at the top of the file, `name = formula`.
    pub formulas: Vec<Binding>,
    /// `schematic(...)`.
    pub schematic: Schematic,
}

impl Document {
    /// The document with every range in it unset: what it states, which a
    /// text and its canonical text share, as the formatter's check of its
    /// output compares them.
    pub(crate) fn erased(&self) -> Document {
        let mut document = self.clone();
        for binding in &mut document.formulas {
            spanned(&mut binding.name);
            node(&mut binding.value);
            binding.range = Span::default();
        }
        schematic(&mut document.schematic);
        document
    }
}

fn spanned<T>(value: &mut Spanned<T>) {
    value.range = Span::default();
}

fn optional<T>(value: &mut Option<Spanned<T>>) {
    if let Some(value) = value {
        spanned(value);
    }
}

fn names(names: &mut Names) {
    names.iter_mut().for_each(spanned);
}

fn when(when: &mut Option<When>) {
    if let Some(when) = when {
        for term in &mut when.terms {
            spanned(&mut term.switch);
            term.range = Span::default();
        }
        when.range = Span::default();
    }
}

fn node(node: &mut Node) {
    node.range = Span::default();
    match &mut node.expr {
        Expr::Bool(_) | Expr::Int(_) | Expr::Str(_) | Expr::None | Expr::Name(_) | Expr::Pdk => {}
        Expr::List(values) | Expr::Parameter(values) => values.iter_mut().for_each(spanned),
        // No formula of a schematic's gives a reference (`Host::references`).
        Expr::Reference(_) | Expr::References(_) => {}
        Expr::If { test, body, orelse } => {
            self::node(test);
            self::node(body);
            self::node(orelse);
        }
        Expr::Table { entries, key } => {
            for (written, value) in entries {
                spanned(written);
                self::node(value);
            }
            self::node(key);
        }
        Expr::Not(operand) | Expr::Neg(operand) => self::node(operand),
        Expr::Arith { left, right, .. } | Expr::Compare { left, right, .. } => {
            self::node(left);
            self::node(right);
        }
        Expr::Logic { operands, .. } => operands.iter_mut().for_each(self::node),
    }
}

fn path(path: &mut Path) {
    path.fields.iter_mut().for_each(spanned);
    path.range = Span::default();
}

fn ratio(ratio: &mut Ratio) {
    match ratio {
        Ratio::Int(value) => spanned(value),
        Ratio::Pair { range, .. } => *range = Span::default(),
        Ratio::Path(at) => path(at),
    }
}

fn erase_point(point: &mut Point) {
    point.range = Span::default();
}

fn erase_connection_ref(connection_ref: &mut ConnectionRef) {
    connection_ref.range = Span::default();
}

fn erase_symbol(symbol: &mut BlockSymbol) {
    match symbol {
        BlockSymbol::Outline(outline) => {
            for slot in outline
                .left
                .iter_mut()
                .chain(&mut outline.right)
                .chain(&mut outline.top)
                .chain(&mut outline.bottom)
            {
                slot.range = Span::default();
            }
            optional(&mut outline.size);
            for (k, v) in &mut outline.names {
                spanned(k);
                spanned(v);
            }
            optional(&mut outline.label);
            optional(&mut outline.art);
            outline.range = Span::default();
        }
        BlockSymbol::Drawn(drawn) => {
            erase_point(&mut drawn.box_min);
            erase_point(&mut drawn.box_max);
            drawn.box_range = Span::default();
            for pin in &mut drawn.pins {
                spanned(&mut pin.name);
                erase_point(&mut pin.at);
                spanned(&mut pin.direction);
                pin.range = Span::default();
            }
            spanned(&mut drawn.art);
            drawn.range = Span::default();
        }
    }
}

fn erase_port(port: &mut Port) {
    spanned(&mut port.name);
    optional(&mut port.complement);
    if let Some(at) = &mut port.at {
        match at {
            PortAt::Point(pt) => erase_point(pt),
            PortAt::Connection(connection) => erase_connection_ref(connection),
        }
    }
    optional(&mut port.doc);
    port.range = Span::default();
}

fn schematic(schematic: &mut Schematic) {
    for entry in &mut schematic.ports {
        match entry {
            PortEntry::Port(port) => erase_port(port),
            PortEntry::Group(group) => {
                spanned(&mut group.name);
                for port in &mut group.ports {
                    erase_port(port);
                }
                optional(&mut group.doc);
                group.range = Span::default();
            }
        }
    }
    schematic.ports_range = Span::default();
    if let Some(symbol) = &mut schematic.symbol {
        erase_symbol(symbol);
    }
    for part in &mut schematic.parts {
        spanned(&mut part.name);
        match &mut part.kind {
            PartKind::Device(device) => {
                spanned(&mut device.class);
                match &mut device.sizing {
                    Sizing::Keywords(sizes) => sizes.iter_mut().for_each(|(_, size)| node(size)),
                    Sizing::Size { size, copies } => {
                        path(size);
                        copies.iter_mut().for_each(node);
                    }
                    Sizing::DummySwitch {
                        switch,
                        ratio: given,
                        range,
                    } => {
                        path(switch);
                        self::ratio(given);
                        *range = Span::default();
                    }
                }
                device.range = Span::default();
            }
            PartKind::Instance(instance) => {
                spanned(&mut instance.child);
                instance.range = Span::default();
            }
        }
        erase_point(&mut part.placement.at);
        when(&mut part.when);
        optional(&mut part.doc);
        part.range = Span::default();
    }
    for wire in &mut schematic.wires {
        spanned(&mut wire.net);
        for step in &mut wire.steps {
            match step {
                WireStep::Connection(connection) => erase_connection_ref(connection),
                WireStep::Port(name) => spanned(name),
                WireStep::Point(pt) => erase_point(pt),
                WireStep::X(val, range) | WireStep::Y(val, range) => {
                    spanned(val);
                    *range = Span::default();
                }
            }
        }
        wire.steps_range = Span::default();
        when(&mut wire.when);
        optional(&mut wire.doc);
        wire.range = Span::default();
    }
    for label in &mut schematic.labels {
        spanned(&mut label.net);
        match &mut label.at {
            LabelAt::Connection(connection) => erase_connection_ref(connection),
            LabelAt::Point(pt) => erase_point(pt),
        }
        optional(&mut label.side);
        when(&mut label.when);
        optional(&mut label.doc);
        label.range = Span::default();
    }
    for intent in &mut schematic.intents {
        match &mut intent.kind {
            IntentKind::Preset {
                members,
                electrical,
                without,
                ..
            } => {
                names(members);
                electrical.iter_mut().for_each(names);
                names(without);
            }
            IntentKind::PresetMatch {
                members,
                level,
                electrical,
                without,
            } => {
                names(members);
                node(level);
                electrical.iter_mut().for_each(names);
                names(without);
            }
            IntentKind::Pair { a, b, .. } => {
                spanned(a);
                spanned(b);
            }
            IntentKind::ParasiticSymmetry {
                nets,
                exclude_capacitances,
                ..
            } => {
                names(nets);
                for (a, b) in exclude_capacitances {
                    spanned(a);
                    spanned(b);
                }
            }
            IntentKind::AgingCritical { device } => spanned(device),
            IntentKind::Net { net, .. } => spanned(net),
            IntentKind::ForwardBiased { junction, why } => {
                erase_connection_ref(junction);
                spanned(why);
            }
            IntentKind::DummySwitch {
                dummy,
                switch,
                node,
                ratio,
            } => {
                spanned(dummy);
                spanned(switch);
                spanned(node);
                self::ratio(ratio);
            }
            IntentKind::Group { members, .. } => names(members),
        }
        when(&mut intent.when);
        optional(&mut intent.doc);
        intent.range = Span::default();
    }
    for require in &mut schematic.requires {
        node(&mut require.test);
        spanned(&mut require.why);
        require.range = Span::default();
    }
    optional(&mut schematic.doc);
    schematic.range = Span::default();
}

/// `schematic(...)`: the block's ports, optional symbol, placed parts, wires,
/// labels, intents, parameter checks, and doc.
#[derive(Clone, Debug, PartialEq)]
pub struct Schematic {
    /// The module's interface, in its order: ungrouped ports
    /// and named `port_group(...)` declarations.
    pub ports: Vec<PortEntry>,
    /// Where `ports`' list stands.
    pub ports_range: Span,
    /// Optional block symbol (`box`, `triangle`, `trapezoid`, or `drawn`).
    pub symbol: Option<BlockSymbol>,
    /// Each element's part, in the author's order.
    pub parts: Vec<Part>,
    /// Wire statements, in author order.
    pub wires: Vec<Wire>,
    /// Label statements, in author order.
    pub labels: Vec<Label>,
    /// The intents, in the order that the module holds them.
    pub intents: Vec<Intent>,
    /// What the parameters must be for the schematic, `requires`.
    pub requires: Vec<Require>,
    /// The file's doc.
    pub doc: Option<Spanned<String>>,
    /// The call.
    pub range: Span,
}

impl Schematic {
    /// Every declared port in flat order, expanding port groups in place.
    pub fn flat_ports(&self) -> impl Iterator<Item = &Port> {
        flat_ports(&self.ports)
    }

    /// Mutable iterator over every declared port in flat order.
    pub fn flat_ports_mut(&mut self) -> impl Iterator<Item = &mut Port> {
        self.ports.iter_mut().flat_map(|entry| match entry {
            PortEntry::Port(port) => std::slice::from_mut(port).iter_mut(),
            PortEntry::Group(group) => group.ports.iter_mut(),
        })
    }
}

/// Every port in `entries` in flat order, expanding port groups in place.
pub fn flat_ports(entries: &[PortEntry]) -> impl Iterator<Item = &Port> {
    entries.iter().flat_map(|entry| match entry {
        PortEntry::Port(port) => std::slice::from_ref(port).iter(),
        PortEntry::Group(group) => group.ports.iter(),
    })
}

/// One entry in `schematic(ports = [...])`: an ungrouped port or a named
/// ordered port group.
#[derive(Clone, Debug, PartialEq)]
pub enum PortEntry {
    /// An ungrouped port.
    Port(Port),
    /// A named ordered group of ports, `port_group(name, [...])`.
    Group(PortGroup),
}

/// A named ordered port group, `port_group("outputs", [out("outa"), ...])`.
#[derive(Clone, Debug, PartialEq)]
pub struct PortGroup {
    /// The group's name.
    pub name: Spanned<String>,
    /// Its member ports in declaration order.
    pub ports: Vec<Port>,
    /// Its optional doc.
    pub doc: Option<Spanned<String>>,
    /// The call of `port_group`.
    pub range: Span,
}

/// An integer grid point `(x, y)` with its source span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    /// Horizontal grid coordinate.
    pub x: i32,
    /// Vertical grid coordinate.
    pub y: i32,
    /// Source span of `(x, y)`.
    pub range: Span,
}

/// A reference to a connection of a part, `term("M1.d")` of a device or
/// `port("X1.y")` of a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionRef {
    /// Which of the two the text writes.
    pub kind: Kind,
    /// Part name.
    pub part: String,
    /// Connection name on that part.
    pub name: String,
    /// Source span of the reference.
    pub range: Span,
}

/// Where a port's flag stands in geometry form (`at = (x, y)` or `at = term("M1.d")`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PortAt {
    /// Free grid point `(x, y)`.
    Point(Point),
    /// Attached directly to a part's connection, `term("M1.d")`.
    Connection(ConnectionRef),
}

/// A port: its word, which gives its direction and its role, and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// The word, `inp`.
    pub word: &'static PortWord,
    /// The port's name.
    pub name: Spanned<String>,
    /// A clock's other phase, by its port's name.
    pub complement: Option<Spanned<String>>,
    /// `no_connect = True`: nothing in the module connects it.
    pub no_connect: bool,
    /// Optional flag placement in geometry form (`at = (x, y)` or `at = term("M1.d")`).
    pub at: Option<PortAt>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of its word.
    pub range: Span,
}

/// Geometry placement of a part (`at`, `flip`, `turn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    /// Symbol origin on the integer grid, `at = (x, y)`.
    pub at: Point,
    /// Mirror left-to-right about origin before turning (`flip = True`, default `False`).
    pub flip: bool,
    /// Counterclockwise turn in degrees (`0`, `90`, `180`, or `270`, default `0`).
    pub turn: i32,
}

/// A part: an element's name, its key in `parts`, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The element's name.
    pub name: Spanned<String>,
    /// A device, or an instance of a child.
    pub kind: PartKind,
    /// Geometry placement (`at`, `flip`, `turn`).
    pub placement: Placement,
    /// `when = ...`: the switches under which it exists.
    pub when: Option<When>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The entry, its name to its word's call.
    pub range: Span,
}

/// What a part is.
#[derive(Clone, Debug, PartialEq)]
pub enum PartKind {
    /// A device of the PDK's.
    Device(Device),
    /// An instance of a child.
    Instance(Instance),
}

/// A device: its kind's word, its class and its size.
#[derive(Clone, Debug, PartialEq)]
pub struct Device {
    /// The word, `nmos`, which gives its kind and its connections.
    pub word: &'static DeviceWord,
    /// The PDK's class, by the name that its descriptor gives it.
    pub class: Spanned<String>,
    /// Its size.
    pub sizing: Sizing,
    /// The call of its word.
    pub range: Span,
}

/// How a device's call gives its size.
#[derive(Clone, Debug, PartialEq)]
pub enum Sizing {
    /// By keyword: each size that the call gives, in its word's order, a
    /// formula; those that it leaves out are their defaults.
    Keywords(Vec<(Size, Node)>),
    /// `size = p().input`: a MOSFET's four sizes as a `ledare.MosfetSize`,
    /// and `copies = n`, a formula of a count, where the call gives it: that
    /// many of the size in parallel.
    Size {
        /// The size.
        size: Path,
        /// `copies`.
        copies: Option<Node>,
    },
    /// `size = dummy_switch_size(p().switch, ratio)`: the size of a dummy
    /// switch `ratio` as wide as a switch of the size at the path.
    DummySwitch {
        /// The switch's size.
        switch: Path,
        /// How wide the dummy is, by the switch.
        ratio: Ratio,
        /// The call of `dummy_switch_size`.
        range: Span,
    },
}

/// A path to a message of the parameters, `p().input`, which a position
/// that takes a message reads: no formula yields one.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// The fields' names, from the parameters message.
    pub fields: Vec<Spanned<String>>,
    /// The path as written.
    pub range: Span,
}

/// An instance of the child that the block's BUILD names for a field,
/// `instance(child("field"))`.
#[derive(Clone, Debug, PartialEq)]
pub struct Instance {
    /// The field.
    pub child: Spanned<String>,
    /// The call of `instance`.
    pub range: Span,
}

/// One step in a wire's `steps` list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WireStep {
    /// Start or end at a part's connection, `term("M1.g")`.
    Connection(ConnectionRef),
    /// Start or end at a port's flag, `port("a")`.
    Port(Spanned<String>),
    /// Start or end at an explicit grid point, `(x, y)`.
    Point(Point),
    /// A vertical track, `x(8)`.
    X(Spanned<i32>, Span),
    /// A horizontal track, `y(24)`.
    Y(Spanned<i32>, Span),
}

/// A wire statement, `wire(net, steps, when = ..., doc = ...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// Net name.
    pub net: Spanned<String>,
    /// Ordered wire steps.
    pub steps: Vec<WireStep>,
    /// Span of the `steps` list.
    pub steps_range: Span,
    /// `when = ...`: the switches under which this wire exists.
    pub when: Option<When>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of `wire`.
    pub range: Span,
}

/// Where a label stands: at a connection (`term("MP.b")`) or at a point (`(x,
/// y)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LabelAt {
    /// Attached to a part's connection.
    Connection(ConnectionRef),
    /// Placed at a point on a wire.
    Point(Point),
}

/// Side override on a non-supply/ground label (`"top"`, `"bottom"`, `"left"`, `"right"`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelSide {
    /// `"top"` (above, `Direction::Up`).
    Top,
    /// `"bottom"` (below, `Direction::Down`).
    Bottom,
    /// `"left"` (`Direction::Left`).
    Left,
    /// `"right"` (`Direction::Right`).
    Right,
}

impl LabelSide {
    /// The string written in a `.schi` file.
    pub const fn as_str(self) -> &'static str {
        match self {
            LabelSide::Top => "top",
            LabelSide::Bottom => "bottom",
            LabelSide::Left => "left",
            LabelSide::Right => "right",
        }
    }

    /// Parses `"top"`, `"bottom"`, `"left"`, or `"right"`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "top" => Some(LabelSide::Top),
            "bottom" => Some(LabelSide::Bottom),
            "left" => Some(LabelSide::Left),
            "right" => Some(LabelSide::Right),
            _ => None,
        }
    }
}

/// A label statement, `label(net, at = ..., side = ..., when = ..., doc = ...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    /// Net name.
    pub net: Spanned<String>,
    /// Placement at a terminal, a port or a point.
    pub at: LabelAt,
    /// Optional explicit side override (`"top"`, `"bottom"`, `"left"`, `"right"`).
    pub side: Option<Spanned<LabelSide>>,
    /// `when = ...`: the switches under which this label exists.
    pub when: Option<When>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of `label`.
    pub range: Span,
}

/// Which built-in outline word a block's `symbol` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineKind {
    /// `box(...)`.
    Box,
    /// `triangle(...)`.
    Triangle,
    /// `trapezoid(...)`.
    Trapezoid,
}

impl OutlineKind {
    /// The word as written in a `.schi` file.
    pub const fn word(self) -> &'static str {
        match self {
            OutlineKind::Box => "box",
            OutlineKind::Triangle => "triangle",
            OutlineKind::Trapezoid => "trapezoid",
        }
    }
}

/// One slot in an outline side list (`port("a")` or `None`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineSlot {
    /// Port name, or `None` for an empty slot.
    pub port: Option<String>,
    /// Source span of the reference or `None`.
    pub range: Span,
}

/// A block symbol declared with one of Ledare's outlines (`box`, `triangle`,
/// `trapezoid`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutlineSymbol {
    /// Which outline word (`box`, `triangle`, or `trapezoid`).
    pub kind: OutlineKind,
    /// Left-side pin slots from top to bottom.
    pub left: Vec<OutlineSlot>,
    /// Right-side pin slots from top to bottom.
    pub right: Vec<OutlineSlot>,
    /// Top-side pin slots from left to right.
    pub top: Vec<OutlineSlot>,
    /// Bottom-side pin slots from left to right.
    pub bottom: Vec<OutlineSlot>,
    /// Optional explicit even `(width, height)` size.
    pub size: Option<Spanned<(i32, i32)>>,
    /// Display-name overrides per port, in author order.
    pub names: Vec<(Spanned<String>, Spanned<String>)>,
    /// Optional bold interior block label.
    pub label: Option<Spanned<String>>,
    /// Optional SVG artwork overlay.
    pub art: Option<Spanned<String>>,
    /// The call of `box`, `triangle`, or `trapezoid`.
    pub range: Span,
}

/// One pin entry inside `drawn(pins = {port("a"): symbol_pin((x, y), "left"), ...})`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnPin {
    /// Pin (port) name.
    pub name: Spanned<String>,
    /// Pin coordinate relative to the symbol's origin `(0, 0)`.
    pub at: Point,
    /// Outward direction string (`"left"`, `"right"`, `"up"`, or `"down"`).
    pub direction: Spanned<String>,
    /// Span of the dict entry.
    pub range: Span,
}

/// A custom block symbol declared with `drawn(box = ..., pins = ..., art = ...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawnSymbol {
    /// Top-left corner of the symbol's box relative to origin `(0, 0)`.
    pub box_min: Point,
    /// Bottom-right corner of the symbol's box relative to origin `(0, 0)`.
    pub box_max: Point,
    /// Span of the `box` tuple.
    pub box_range: Span,
    /// Pins in author order.
    pub pins: Vec<DrawnPin>,
    /// SVG artwork string.
    pub art: Spanned<String>,
    /// The call of `drawn`.
    pub range: Span,
}

/// Optional `symbol = ...` declaration on `schematic(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BlockSymbol {
    /// An outline (`box`, `triangle`, or `trapezoid`).
    Outline(OutlineSymbol),
    /// Custom artwork (`drawn`).
    Drawn(DrawnSymbol),
}

impl BlockSymbol {
    /// The source span of the symbol call.
    pub fn range(&self) -> Span {
        match self {
            BlockSymbol::Outline(o) => o.range,
            BlockSymbol::Drawn(d) => d.range,
        }
    }
}

/// An intent.
#[derive(Clone, Debug, PartialEq)]
pub struct Intent {
    /// What it states.
    pub kind: IntentKind,
    /// `when = ...`: the switches under which it exists.
    pub when: Option<When>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of its word.
    pub range: Span,
}

/// Names written as a list of references, `[part("M1"), part("M2")]`, or of
/// string literals, as a preset's intents' words are.
pub type Names = Vec<Spanned<String>>;

/// What an intent states, by its word.
#[derive(Clone, Debug, PartialEq)]
pub enum IntentKind {
    /// A matching preset over `members`.
    Preset {
        /// `precise_match`, `moderate_match` or `minimal_match`.
        word: PresetWord,
        /// The group's parts.
        members: Names,
        /// `electrical`: the electrical intents in place of the preset's;
        /// none for the preset's own.
        electrical: Option<Names>,
        /// `without`: the preset's geometric intents that it leaves out.
        without: Names,
    },
    /// `preset_match(members, level = formula)`: the preset that the level
    /// chooses in each variant.
    PresetMatch {
        /// The group's parts.
        members: Names,
        /// The level, a formula of `Level`.
        level: Node,
        /// As a preset's.
        electrical: Option<Names>,
        /// As a preset's.
        without: Names,
    },
    /// Two parts related by a symmetry, mirrored, or a differential pair.
    Pair {
        /// `symmetric`, `mirrored` or `differential_pair`.
        word: PairWord,
        /// One part.
        a: Spanned<String>,
        /// The other.
        b: Spanned<String>,
    },
    /// `parasitic_symmetry(...)`.
    ParasiticSymmetry {
        /// The nets whose comparisons it limits itself to; none for all.
        nets: Names,
        /// Whether it holds the capacitances equal.
        capacitance: bool,
        /// Whether it holds the resistances equal.
        resistance: bool,
        /// The pairs of nets whose capacitance it doesn't compare.
        exclude_capacitances: Vec<(Spanned<String>, Spanned<String>)>,
    },
    /// `aging_critical(device)`.
    AgingCritical {
        /// The MOSFET.
        device: Spanned<String>,
    },
    /// A net's classification.
    Net {
        /// `sensitive`, `aggressor`, `speed_critical` or
        /// `resistance_critical`.
        word: NetWord,
        /// The net.
        net: Spanned<String>,
    },
    /// `forward_biased(junction, why = ...)`.
    ForwardBiased {
        /// The MOSFET's drain or source, which validation holds it to.
        junction: ConnectionRef,
        /// Why, prose.
        why: Spanned<String>,
    },
    /// `dummy_switch(dummy, switch = ..., node = ..., ratio = ...)`.
    DummySwitch {
        /// The dummy.
        dummy: Spanned<String>,
        /// Its switch.
        switch: Spanned<String>,
        /// The switch's node that it is on.
        node: Spanned<String>,
        /// How wide it is, by the switch.
        ratio: Ratio,
    },
    /// A group of one property alone over `members`.
    Group {
        /// The property's word, `common_centroid`.
        word: &'static GroupWord,
        /// The group's parts.
        members: Names,
    },
}

/// A dummy switch's ratio: written, or a path to a `ledare.Ratio`.
#[derive(Clone, Debug, PartialEq)]
pub enum Ratio {
    /// An int, `1`: `n / 1`.
    Int(Spanned<i64>),
    /// A pair of ints, `(1, 2)`: its numerator and its denominator.
    Pair {
        /// The numerator.
        numerator: i64,
        /// The denominator.
        denominator: i64,
        /// The pair as written.
        range: Span,
    },
    /// A path to a `ledare.Ratio` of the parameters.
    Path(Path),
}

/// `require(test, why = "...")`: a test of the parameters that every variant
/// passes, and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Require {
    /// The test, a formula of `Bool`.
    pub test: Node,
    /// Why, prose.
    pub why: Spanned<String>,
    /// The call.
    pub range: Span,
}
