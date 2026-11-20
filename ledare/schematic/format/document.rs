//! A `.schi` file that reads: its named formulas and its schematic, as the
//! file states them (proposals/done/schematic_format.md, "The format"). Each part
//! of it keeps its range in the text, where an error of it stands and where
//! the declarations place it. A formula is kept as its tree, which the
//! reader typed at its position.
//!
//! What a keyword whose value is a literal gives where a call leaves it out,
//! its table's default, is no different from that value written: the model
//! holds the value, and the printer leaves a default out, as it says
//! nothing. A keyword whose value is a formula is kept as written, a
//! default's value too, as a formula is.

pub use formulas::{Binding, Node, Span, Spanned, When, WhenTerm};
pub use schematic_words::{DeviceWord, GroupWord, NetWord, PairWord, PortWord, PresetWord, Size};

use formulas::Expr;

/// A `.schi` file that reads: its named formulas, in order, and its
/// schematic.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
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

fn schematic(schematic: &mut Schematic) {
    for port in &mut schematic.ports {
        spanned(&mut port.name);
        optional(&mut port.edge);
        optional(&mut port.complement);
        optional(&mut port.doc);
        port.range = Span::default();
    }
    schematic.ports_range = Span::default();
    for sheet in &mut schematic.drawing.sheets {
        sheet.range = Span::default();
        when(&mut sheet.when);
        optional(&mut sheet.doc);
        sheet.call = Span::default();
    }
    schematic.drawing.range = Span::default();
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
        when(&mut part.when);
        optional(&mut part.doc);
        part.range = Span::default();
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
            IntentKind::ForwardBiased {
                device,
                terminal,
                why,
            } => {
                spanned(device);
                spanned(terminal);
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

/// `schematic(...)`: the block's ports, its drawing, the part that each drawn
/// element is, its intents, the tests of its parameters, and its doc.
#[derive(Clone, Debug, PartialEq)]
pub struct Schematic {
    /// The module's interface, in the order of its SPICE pins.
    pub ports: Vec<Port>,
    /// Where `ports`' list stands.
    pub ports_range: Span,
    /// The drawing.
    pub drawing: Drawing,
    /// Each drawn element's part, in the author's order.
    pub parts: Vec<Part>,
    /// The intents, in the order that the module holds them.
    pub intents: Vec<Intent>,
    /// What the parameters must be for the schematic, `requires`.
    pub requires: Vec<Require>,
    /// The file's doc.
    pub doc: Option<Spanned<String>>,
    /// The call.
    pub range: Span,
}

/// A port: its word, which gives its direction and its role, and its name.
#[derive(Clone, Debug, PartialEq)]
pub struct Port {
    /// The word, `inp`.
    pub word: &'static PortWord,
    /// The port's name.
    pub name: Spanned<String>,
    /// The edge of the block's cell that it stands at, `"top"`; none where
    /// it says `edge = None` or nothing.
    pub edge: Option<Spanned<String>>,
    /// A clock's other phase, by its port's name.
    pub complement: Option<Spanned<String>>,
    /// `no_connect = True`: nothing in the module connects it.
    pub no_connect: bool,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of its word.
    pub range: Span,
}

/// The drawing: one raw string, or a list of sheets, `[sheet(r"""..."""),
/// ...]`, each with the `when` of what it draws (proposals/done/schematic_format.md,
/// "The drawing"). A variant's drawing is its sheets that exist, in order,
/// with an empty line between two (`file_drawing::Sheets`). One sheet with
/// neither a `when` nor a doc is the string alone, which the printer writes.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawing {
    /// The sheets, one or more, in order.
    pub sheets: Vec<Sheet>,
    /// The drawing as written: the string, or the list.
    pub range: Span,
}

/// A sheet of the drawing: its text between its quotes, which is its value,
/// where that text stands in the file, and the `when` of what it draws.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    /// The text, its lines ending as the file writes them.
    pub text: String,
    /// Where the text between the quotes stands.
    pub range: Span,
    /// `when = ...`: the switches under which it exists.
    pub when: Option<When>,
    /// Its doc.
    pub doc: Option<Spanned<String>>,
    /// The call of `sheet`, or the string where the drawing is one.
    pub call: Span,
}

/// A part: a drawn element's name, its key in `parts`, and what it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// The element's name.
    pub name: Spanned<String>,
    /// A device, or an instance of a child.
    pub kind: PartKind,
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
    /// The word, `nmos`, which gives its kind and its pins.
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

/// Names written as a list of string literals, `["M1", "M2"]`.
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
    /// Two parts related by a symmetry, or mirrored.
    Pair {
        /// `symmetric` or `mirrored`.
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
    /// `forward_biased(device, terminal, why = ...)`.
    ForwardBiased {
        /// The MOSFET.
        device: Spanned<String>,
        /// `"d"` or `"s"`, which validation holds.
        terminal: Spanned<String>,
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
