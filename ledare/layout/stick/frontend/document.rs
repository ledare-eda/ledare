// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `Document`: a stick diagram's tree as written, each node with its text
//! range.
//!
//! The types follow the words' signatures in stick_format.md, "Signatures":
//!
//! - a definition position holds a [`Labelled<T>`], a thing and its label;
//! - a reference position holds a [`Ref<K>`], a name bound to things of the
//!   kinds that `K` names ([`kinds`]);
//! - a formula position holds a [`Formula<T>`] that fits the type `T`
//!   ([`types`]), and a keyword that may be left out an `Option` of one.
//!
//! The formulas' tree, a [`Formula<T>`]'s [`Node`] and a [`Binding`] among
//! it, is the crate `formulas`' (ledare/file_format/formulas/), which a
//! drawn schematic's front end shares, and so is an entry's [`When`].
//!
//! So a thing has one place in the `Document`, and every other mention of it is
//! a `Ref`. A `Document` that [`read`](crate::read) returns resolves every name
//! to a binding of a kind that its position allows, and types every formula.
//!
//! Lists of entries that the text leaves out are empty here, and an empty list
//! isn't printed: the canonical text leaves it out.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use formulas::Schema;
pub use formulas::{
    ArithOp, Binding, CompareOp, Expr, Formula, LogicOp, Node, Span, Spanned, When, WhenTerm,
};

/// A stick diagram that reads: its file comment, its note, its named formulas,
/// in order, its subcells, and its layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The schema that typed its formulas: what `p()` and `pdk()` read.
    pub schema: Arc<Schema>,
    /// The leading comment lines without their '#' markers or separator spaces.
    pub file_comment: Vec<String>,
    /// The diagram's note: the module docstring, the file's first statement.
    pub note: Option<Spanned<String>>,
    /// `n = formula`, at the top of the file, in order.
    pub formulas: Vec<Binding>,
    /// `def name(): ...`, at the top of the file, in order.
    pub subcells: Vec<Subcell>,
    /// `layout(...)`, the file's last statement.
    pub layout: Layout,
    /// The top-level formulas that its layout reads, by name, in the order
    /// of the file: those that a formula or a `when` of it names, and those
    /// that they name, transitively, as a [`Subcell`]'s `globals` are its.
    pub globals: Vec<String>,
}

impl Document {
    /// The subcell `name`, if the file defines one.
    pub fn subcell(&self, name: &str) -> Option<&Subcell> {
        self.subcells.iter().find(|s| s.name.value == name)
    }
}

/// A subcell: `def name():`, a function of no arguments at the file's top,
/// whose body is its note, its formulas, then `return layout(...)`
/// (stick_format.md, "Subcells"). Its formulas and labels are its own, as a
/// Python function's are, and the file's top-level formulas are visible in
/// it, where a name of its own doesn't shadow them.
#[derive(Clone, Debug, PartialEq)]
pub struct Subcell {
    /// Its name, which a row of cells' call, `cell(name())`, names.
    pub name: Spanned<String>,
    /// Its note: its docstring, its body's first statement.
    pub note: Option<Spanned<String>>,
    /// Its own formulas, `n = formula`, in order.
    pub formulas: Vec<Binding>,
    /// The layout that it returns.
    pub layout: Layout,
    /// The file's top-level formulas that it reads, by name, in the order of
    /// the file: those that a formula or a `when` of it names where it binds
    /// no name of its own, and those that they name, transitively. With its
    /// own formulas and layout, they are all that it reads of the file.
    pub globals: Vec<String>,
    /// The `def`, its body included.
    pub range: Span,
}

/// A thing at its definition, and its label: `name := word(...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Labelled<T> {
    /// The label, if the text writes one. Rows, passive rows, rails, tracks
    /// and columns always have one.
    pub label: Option<Spanned<String>>,
    /// The thing.
    pub thing: T,
    /// The definition, label included.
    pub range: Span,
}

/// A name at a reference position, bound to a thing of a kind that `K`
/// allows.
pub struct Ref<K> {
    /// The label that it names.
    pub name: String,
    /// Where the text writes it.
    pub range: Span,
    kind: PhantomData<fn() -> K>,
}

impl<K> Ref<K> {
    /// A reference to `name`, written at `range`.
    pub fn new(name: String, range: Span) -> Ref<K> {
        Ref {
            name,
            range,
            kind: PhantomData,
        }
    }
}

impl<K> Clone for Ref<K> {
    fn clone(&self) -> Self {
        Ref::new(self.name.clone(), self.range)
    }
}

impl<K> PartialEq for Ref<K> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.range == other.range
    }
}

impl<K> fmt::Debug for Ref<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Ref({} {:?})", self.name, self.range)
    }
}

/// An entry's `why` and `when`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    /// `why = "..."`: a note for the reader.
    pub why: Option<Spanned<String>>,
    /// `when = ...`: the switches under which the entry exists.
    pub when: Option<When>,
}

/// `layout(...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Optional explicit physical interface (`interface = interface(...)`).
    pub interface: Option<Interface>,
    /// The frames, left to right.
    pub frames: Vec<Labelled<Frame>>,
    /// `align = "top"` or `"bottom"`.
    pub align: Option<Formula<Option<types::VEdge>>>,
    /// The straps that join things of two frames.
    pub straps: Vec<Strap>,
    /// Every statement but the symmetry statements.
    pub statements: Vec<Statement>,
    /// The call.
    pub range: Span,
}

/// `interface(*, exports, landmarks = {}, guarantees = [], requires_from_parent = [])`.
#[derive(Clone, Debug, PartialEq)]
pub struct Interface {
    /// What the layout gives its parent (`expose`, `forward`, `forward_group`) in authored order.
    pub ports: Vec<PortEntry>,
    /// Named local line landmarks (`landmarks = {"name": line_expr, ...}`).
    pub landmarks: Vec<(Spanned<String>, LineExpr)>,
    /// Span of the `landmarks` dict literal if written.
    pub landmarks_range: Option<Span>,
    /// Public guarantees (`abut(...)`, `line_at(landmark(...), ...)`).
    pub guarantees: Vec<GuaranteeDecl>,
    /// Connection requirements from parent (`connect(...)`).
    pub requires_from_parent: Vec<ConnectDecl>,
    /// The `interface(...)` call span.
    pub range: Span,
}

/// What an entry of an interface names that its parent joins. A block's own
/// layout names the ports that its schematic declares. A subcell has no
/// schematic and so no ports: it names the nets of its block that leave it.
///
/// The document holds the word that the text writes, as a subcell printed
/// apart, its derived source, stands where a block's own layout does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    /// `port("inp")`, of a block.
    Port,
    /// `net("tail")`, of a subcell.
    Net,
}

impl Crossing {
    /// The reference that the text writes, `port("inp")` or `net("tail")`.
    pub fn written(self, name: &str) -> String {
        self.kind().written(name)
    }

    /// The kind of the reference.
    pub fn kind(self) -> reference_kinds::Kind {
        match self {
            Crossing::Port => reference_kinds::Kind::OwnPort,
            Crossing::Net => reference_kinds::Kind::Net,
        }
    }
}

/// One entry in `interface(exports = [...])`: `expose(...)`, `forward(...)`, or
/// `forward_group(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum PortEntry {
    /// `expose(net("a"), ...)`: a port's own access.
    Port(PortDecl),
    /// Whole-port forward `forward(port("X.p"))`.
    Forward(ForwardDecl),
    /// Whole-group forward `forward_group(part("X"), "group", without = [...])`.
    ForwardGroup(ForwardGroupDecl),
}

impl PortEntry {
    /// Conditional `when` guard and `why` note on this port entry.
    pub fn entry(&self) -> &Entry {
        match self {
            PortEntry::Port(p) => &p.entry,
            PortEntry::Forward(f) => &f.entry,
            PortEntry::ForwardGroup(fg) => &fg.entry,
        }
    }
}

/// `forward(port("X.p"), *, when = True, why = "...")`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForwardDecl {
    /// The port's name, `X.p`, at its reference.
    pub pin: Spanned<String>,
    /// Direct schematic instance name (`X`).
    pub instance: String,
    /// Child port name (`pin`).
    pub child_port: String,
    /// Conditional `when` guard and `why` note.
    pub entry: Entry,
    /// Call span.
    pub range: Span,
}

/// `forward_group(part("X"), "group", *, without = [...], when = True,
/// why = "...")`.
#[derive(Clone, Debug, PartialEq)]
pub struct ForwardGroupDecl {
    /// Direct schematic instance name (`X`).
    pub instance: Spanned<String>,
    /// Child port group name (`group`).
    pub group: Spanned<String>,
    /// Excluded child port names (`without = [...]`).
    pub without: Vec<Spanned<String>>,
    /// Span of `without = [...]` if written.
    pub without_range: Option<Span>,
    /// Conditional `when` guard and `why` note.
    pub entry: Entry,
    /// Call span.
    pub range: Span,
}

/// `expose(port, access, *, when = True)` or
/// `expose(port, *, pins, optional_pins = [], when = True)`.
#[derive(Clone, Debug, PartialEq)]
pub struct PortDecl {
    /// What the text names it as ([`Crossing`]).
    pub of: Crossing,
    /// The block's port, or the net that leaves a subcell.
    pub name: Spanned<String>,
    /// Single unnamed access expression or named pins dictionary.
    pub body: PortBody,
    /// Conditional `when` guard and `why` note.
    pub entry: Entry,
    /// The `expose(...)` call span.
    pub range: Span,
}

/// The pin specification of a [`PortDecl`].
#[derive(Clone, Debug, PartialEq)]
pub enum PortBody {
    /// Single unnamed pin: `expose(net("a"), access)`.
    Single(AccessExpr),
    /// Named pins dictionary: `expose(net("vdd"), pins = {...},
    /// optional_pins = [...])`.
    Pins {
        /// Ordered `(pin_key, access_expr)` entries from the literal dict.
        pins: Vec<(Spanned<String>, AccessExpr)>,
        /// Span of the `pins = {...}` dict literal.
        pins_range: Span,
        /// Optional pin keys declared in `optional_pins = [...]`.
        optional_pins: Vec<Spanned<String>>,
        /// Span of the `optional_pins = [...]` list if written.
        optional_range: Option<Span>,
    },
}

/// An access expression selecting local metal or a placed child pin.
#[derive(Clone, Debug, PartialEq)]
pub enum AccessExpr {
    /// Bare reference to a labelled wire, column, rail, or strap.
    Run(Ref<kinds::Conductor>),
    /// `edge_part(run, edge)`: outermost piece of `run` to `edge` stopping at
    /// the first join.
    EdgePart {
        /// Target conductor reference.
        run: Ref<kinds::Conductor>,
        /// Cell edge reached by the conductor.
        edge: Formula<types::Edge>,
        /// Call span.
        range: Span,
    },
    /// `run_at_end(run, edge)`: entire straight run reaching `edge`.
    RunAtEnd {
        /// Target conductor reference.
        run: Ref<kinds::Conductor>,
        /// Cell edge reached by the conductor.
        edge: Formula<types::Edge>,
        /// Call span.
        range: Span,
    },
    /// `between_joins(run, first, last)`: continuous subrun between two joins
    /// or endpoint selections on `run`.
    BetweenJoins {
        /// Target conductor reference.
        run: Ref<kinds::Conductor>,
        /// First stop along the conductor.
        first: Box<JoinEndpoint>,
        /// Second stop along the conductor.
        last: Box<JoinEndpoint>,
        /// Call span.
        range: Span,
    },
    /// `pin(port("X1.vdd"))` or `pin(port("X1.vdd"), key = "top")`: direct
    /// child pin selection.
    Pin {
        /// Child instance pin and optional pin key.
        pin: PinEntry,
        /// Call span.
        range: Span,
    },
    /// `contact_set(row, net, ...)`: singleton private subcell contact selection.
    ContactSet(ContactSet),
    /// `union(first, second, *more)`: combines two or more access expressions.
    Union {
        /// Member access expressions in authored order.
        items: Vec<AccessExpr>,
        /// Call span.
        range: Span,
    },
}

impl AccessExpr {
    /// The span of this access expression.
    pub fn range(&self) -> Span {
        match self {
            AccessExpr::Run(r) => r.range,
            AccessExpr::EdgePart { range, .. }
            | AccessExpr::RunAtEnd { range, .. }
            | AccessExpr::BetweenJoins { range, .. }
            | AccessExpr::Pin { range, .. }
            | AccessExpr::Union { range, .. } => *range,
            AccessExpr::ContactSet(set) => set.range,
        }
    }
}

/// One endpoint of `between_joins(run, first, last)`: a labelled endpoint
/// (column, track, rail, via, join), a `contact_set(...)` of a net of its own,
/// or the run's own joins by `contacts(...)` or `gate(...)`, of the run's net
/// and without construction options like `cuts`.
#[derive(Clone, Debug, PartialEq)]
pub enum JoinEndpoint {
    /// Labelled thing or join stopping the run.
    Label(Ref<kinds::JoinEndpoint>),
    /// Contact set stopping the run.
    ContactSet(ContactSet),
    /// `contacts(of)`: the run's joins with contacts stopping it.
    Contacts {
        /// Whose contacts.
        of: ContactsOf,
        /// Optional `inner`/`outer` part selectors.
        parts: Vec<Part>,
        /// `only = [...]` or `without = [...]`.
        pins: Option<PinFilter>,
        /// Call span.
        range: Span,
    },
    /// `gate(of)`: the run's joins with gate straps stopping it.
    Gate {
        /// Target row or half-row.
        of: Of,
        /// Optional `inner`/`outer` part selectors.
        parts: Vec<Part>,
        /// Call span.
        range: Span,
    },
}

impl JoinEndpoint {
    /// The span of this endpoint reference.
    pub fn range(&self) -> Span {
        match self {
            JoinEndpoint::Label(r) => r.range,
            JoinEndpoint::ContactSet(set) => set.range,
            JoinEndpoint::Contacts { range, .. } | JoinEndpoint::Gate { range, .. } => *range,
        }
    }
}

/// Target of `midline(...)`: a labelled local conductor, a direct child
/// `pin(...)`, or a singleton `contact_set(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum MidlineSource {
    /// Labelled wire, column, rail, or straight strap.
    Conductor(Ref<kinds::Conductor>),
    /// Direct child pin selection (`pin(port("X1.y")[, key = "k"])`).
    Pin {
        /// Child instance pin and optional pin key.
        pin: PinEntry,
        /// Call span.
        range: Span,
    },
    /// Singleton contact set on a private subcell row.
    ContactSet(ContactSet),
}

impl MidlineSource {
    /// The span of this source expression.
    pub fn range(&self) -> Span {
        match self {
            MidlineSource::Conductor(r) => r.range,
            MidlineSource::Pin { range, .. } => *range,
            MidlineSource::ContactSet(set) => set.range,
        }
    }
}

/// Target of `landmark_of(target, name)`: a direct child (`part("XC")`) or a
/// row of one cell (`kc`).
#[derive(Clone, Debug, PartialEq)]
pub enum LandmarkTarget {
    /// Direct schematic child instance name.
    Instance(Spanned<String>),
    /// A row of one cell, by its label.
    Row(Ref<kinds::Cells>),
}

impl LandmarkTarget {
    /// The span of this target.
    pub fn range(&self) -> Span {
        match self {
            LandmarkTarget::Instance(s) => s.range,
            LandmarkTarget::Row(r) => r.range,
        }
    }
}

/// A line expression used in `landmarks`, `line_at`, and `align_lines`.
#[derive(Clone, Debug, PartialEq)]
pub enum LineExpr {
    /// `axis(mirror)`: symmetry axis of a labelled whole-frame `mirror_x` or
    /// `mirror_y`.
    Axis {
        /// Reference to a labelled whole-frame mirror statement.
        mirror: Ref<kinds::Mirror>,
        /// Call span.
        range: Span,
    },
    /// `midline(first)` or `midline(first, second)`.
    Midline {
        /// First conductor or placed pin source.
        first: Box<MidlineSource>,
        /// Optional second parallel source to bisect with `first`.
        second: Option<Box<MidlineSource>>,
        /// Call span.
        range: Span,
    },
    /// `landmark("name")`: local landmark lookup.
    Landmark {
        /// Name declared in this layout's `interface.landmarks`.
        name: Spanned<String>,
        /// Call span.
        range: Span,
    },
    /// `landmark_of(target, "name")`: child block or private row landmark.
    LandmarkOf {
        /// The direct child, or the row of one cell.
        target: LandmarkTarget,
        /// Public landmark name exported by the child.
        name: Spanned<String>,
        /// Call span.
        range: Span,
    },
}

impl LineExpr {
    /// The span of this line expression.
    pub fn range(&self) -> Span {
        match self {
            LineExpr::Axis { range, .. }
            | LineExpr::Midline { range, .. }
            | LineExpr::Landmark { range, .. }
            | LineExpr::LandmarkOf { range, .. } => *range,
        }
    }
}

/// Which coordinate keyword `line_at(line, x = ... | y = ...)` specifies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LineCoord {
    /// Vertical line coordinate (`x = ...`).
    X,
    /// Horizontal line coordinate (`y = ...`).
    Y,
}

impl LineCoord {
    /// The keyword spelling (`"x"` or `"y"`).
    pub fn word(self) -> &'static str {
        match self {
            LineCoord::X => "x",
            LineCoord::Y => "y",
        }
    }
}

/// `line_at(line, x = value | y = value, when = ...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct LineAtSpec {
    /// Target line expression.
    pub line: LineExpr,
    /// Whether `x` or `y` was supplied.
    pub coord: LineCoord,
    /// Formula evaluating to a coordinate in nm or `None` (inactive).
    pub value: Formula<Option<types::Int>>,
    /// Call span.
    pub range: Span,
}

/// One guarantee inside `interface(guarantees = [...])`.
#[derive(Clone, Debug, PartialEq)]
pub struct GuaranteeDecl {
    /// Guarantee kind (`abut` or `line_at`).
    pub kind: GuaranteeKind,
    /// Conditional `when` guard and `why` note.
    pub entry: Entry,
    /// Call span.
    pub range: Span,
}

/// Guarantee forms supported in `interface(guarantees = [...])`.
#[derive(Clone, Debug, PartialEq)]
pub enum GuaranteeKind {
    /// `abut(edge, *more_edges)`.
    Abut {
        /// Cell edges that may abut neighboring cells.
        edges: Vec<Formula<types::Edge>>,
    },
    /// `line_at(landmark("name"), x = ... | y = ...)`.
    LineAt(LineAtSpec),
    /// `continuable(port, *, key = None, along = None, to = None)`.
    Continuable {
        /// What the text names it as ([`Crossing`]).
        of: Crossing,
        /// The block's port, or the net that leaves a subcell.
        port: Spanned<String>,
        /// Optional local pin key (omitted for a sole pin).
        pin_key: Option<Spanned<String>>,
        /// Optional straight conductor, piece, or placed pin designating the strip.
        along: Option<Box<AccessExpr>>,
        /// Optional local outline edge (`"left"`, `"right"`, `"top"`, `"bottom"`).
        to: Option<Formula<Option<types::Edge>>>,
    },
    /// `reaches(port, *, to, key = None, along = None)`.
    Reaches {
        /// What the text names it as ([`Crossing`]).
        of: Crossing,
        /// The block's port, or the net that leaves a subcell.
        port: Spanned<String>,
        /// Required local outline edge or list of edges (`"left"`, `"right"`, `"top"`, `"bottom"`).
        to: Formula<types::Edges>,
        /// Optional local pin key (omitted for a sole pin).
        pin_key: Option<Spanned<String>>,
        /// Optional straight conductor, piece, or placed pin designating the strip.
        along: Option<Box<AccessExpr>>,
    },
    /// `reaches(port_group("g"), *, to)`.
    ReachesGroup {
        /// Local schematic port group name.
        group: Spanned<String>,
        /// Required local outline edge or list of edges (`"left"`, `"right"`, `"top"`, `"bottom"`).
        to: Formula<types::Edges>,
    },
}

/// `connect(port, *, all_of | any_of | all_pins = True, when = True)`.
#[derive(Clone, Debug, PartialEq)]
pub struct ConnectDecl {
    /// Target port name.
    pub port: Spanned<String>,
    /// Connection policy form (`all_of`, `any_of`, or `all_pins = True`).
    pub kind: ConnectKind,
    /// Conditional `when` guard and `why` note.
    pub entry: Entry,
    /// Call span.
    pub range: Span,
}

/// The requirement form of a [`ConnectDecl`].
#[derive(Clone, Debug, PartialEq)]
pub enum ConnectKind {
    /// Every listed pin must be connected (`all_of = [...]`).
    AllOf {
        /// Required pin keys.
        pins: Vec<Spanned<String>>,
        /// Span of the keyword argument value.
        range: Span,
    },
    /// At least one listed pin must be connected (`any_of = [...]`).
    AnyOf {
        /// Alternative pin keys.
        pins: Vec<Spanned<String>>,
        /// Span of the keyword argument value.
        range: Span,
    },
    /// Every pin of the port must be connected (`all_pins = True`).
    AllPins {
        /// Span of the keyword argument value.
        range: Span,
    },
}

/// `frame(...)`: rows and columns that stand together.
#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    /// The columns and the bands' ends, left to right.
    pub columns: Vec<ColumnsEntry>,
    /// The rows, passive rows, rails and tracks, top to bottom.
    pub rows: Vec<RowsEntry>,
    /// The straps whose joins are all of this frame.
    pub straps: Vec<Strap>,
    /// Its symmetry statements.
    pub symmetry: Vec<Symmetry>,
    /// Its `why` and `when`: a frame that doesn't exist in a variant takes
    /// every entry of its lists with it.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// An entry of a frame's `columns`.
// Most entries are columns, so boxing them would save no memory.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum ColumnsEntry {
    /// A column.
    Column(Labelled<Column>),
    /// `left_end(...)`.
    LeftEnd(Ends),
    /// `right_end(...)`.
    RightEnd(Ends),
}

/// `left_end(a, b)` or `right_end(a, b)`: the left or right ends of bands.
#[derive(Clone, Debug, PartialEq)]
pub struct Ends {
    /// The bands, in the order of `rows`.
    pub bands: Vec<Ref<kinds::Band>>,
    /// Its `why` and `when`: an entry that doesn't exist in a variant
    /// takes no part in its order there, as a column's doesn't.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// An entry of a frame's `rows`.
#[derive(Clone, Debug, PartialEq)]
pub enum RowsEntry {
    /// A row of transistors.
    Row(Labelled<Row>),
    /// A row of resistors.
    Resistors(Labelled<Resistors>),
    /// A row of capacitors.
    Capacitors(Labelled<Capacitors>),
    /// A row of capacitor units.
    CapacitorUnits(Labelled<CapacitorUnits>),
    /// A row of a diode.
    Diodes(Labelled<Diodes>),
    /// A row of cells.
    Cells(Labelled<Cells>),
    /// A rail.
    Rail(Labelled<Rail>),
    /// A track in the channel between rows.
    Track(Labelled<Track>),
}

/// `row(...)`: one row of transistors.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The row's pattern, in `place_rows`'s syntax.
    pub pattern: Formula<types::Pattern>,
    /// Tracks that may lie over the row, above its middle, top to bottom.
    pub above: Vec<Labelled<Track>>,
    /// Tracks that may lie over the row, below its middle, top to bottom.
    pub below: Vec<Labelled<Track>>,
    /// Which side its sources and drains are contacted from.
    pub sd: Formula<types::Side>,
    /// Dummy fingers at each end.
    pub dummies: Option<Formula<Option<types::Int>>>,
    /// Whether its end sources butt the taps beside them.
    pub butted: Option<Formula<Option<types::Bool>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `resistors(...)`: a row of resistors, and its own tap.
#[derive(Clone, Debug, PartialEq)]
pub struct Resistors {
    /// The row's pattern.
    pub pattern: Formula<types::Pattern>,
    /// The rail of its own tap, the units' body.
    pub body: Box<Labelled<Rail>>,
    /// Which side of the resistors their own tap stands on ("down" or "up").
    pub tap: Formula<types::Side>,
    /// The units that it turns.
    pub turned: Option<Turned>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// A row's `turned`: the units or instances that it turns, each
/// counterclockwise, as a list or a dict.
#[derive(Clone, Debug, PartialEq)]
pub enum Turned {
    /// `turned = [part("R1")]`, a formula: each part a half turn, 180.
    Halves(Formula<Option<types::List<types::Part>>>),
    /// `turned = {part("R1"): 180}`, a literal dict: each part, a reference,
    /// and its turn, 90, 180 or 270, a formula.
    Angles {
        /// Each part's name and its turn, in the order written.
        turns: Vec<(Spanned<String>, Formula<types::Int>)>,
        /// The dict.
        range: Span,
    },
}

impl Turned {
    /// Where it is written.
    pub fn range(&self) -> Span {
        match self {
            Turned::Halves(formula) => formula.node.range,
            Turned::Angles { range, .. } => *range,
        }
    }
}

/// `capacitors(...)`: a row of one capacitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Capacitors {
    /// The row's pattern.
    pub pattern: Formula<types::Pattern>,
    /// The side of its top plates on which its bottom plate's cuts stand,
    /// as drawn before it is turned.
    pub contacts: Formula<types::HEdge>,
    /// Its capacitor's turn.
    pub turned: Option<Turned>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `capacitor_units(...)`: a row of capacitor units, one unit of a
/// capacitor of the schematic at each place of its pattern, or none at a
/// `-`, with at most one `|` for an axis, each unit's leg leaving on the
/// row's `legs` side, towards the channel where its feet's track stands.
#[derive(Clone, Debug, PartialEq)]
pub struct CapacitorUnits {
    /// The row's pattern.
    pub pattern: Formula<types::Pattern>,
    /// The side that its units' legs leave from, `"down"` or `"up"`.
    pub legs: Formula<types::Side>,
    /// The capacitors whose units it turns.
    pub turned: Option<Turned>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `diodes(...)`: a row of one diode, and its own tap.
#[derive(Clone, Debug, PartialEq)]
pub struct Diodes {
    /// The row's pattern.
    pub pattern: Formula<types::Pattern>,
    /// The rail of its own tap, the diode's body: its terminal in the
    /// substrate or the well.
    pub body: Box<Labelled<Rail>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `cells(...)` or `cell(...)`: a row of cells, the schematic's instances,
/// each placed as the cell that its block's own target drew, or one subcell
/// of the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Cells {
    /// What the row places, and how each lies.
    pub of: CellsOf,
    /// Tracks that may lie over the row, above its middle, top to bottom.
    pub above: Vec<Labelled<Track>>,
    /// Tracks that may lie over the row, below its middle, top to bottom.
    pub below: Vec<Labelled<Track>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// What a row of cells places, and how each lies.
#[derive(Clone, Debug, PartialEq)]
pub enum CellsOf {
    /// `cells(pattern, ...)`: the instances of a pattern.
    Pattern {
        /// The row's pattern: the instances, left to right, `|` the axis.
        pattern: Formula<types::Pattern>,
        /// The instances that it mirrors left to right, before it turns them.
        mirrored: Option<Formula<Option<types::List<types::Part>>>>,
        /// The instances that it turns.
        turned: Option<Turned>,
    },
    /// `cell(child, ...)`: one child alone.
    One {
        /// The child.
        child: Child,
        /// Whether it is mirrored left to right, before it is turned.
        mirrored: Option<Formula<Option<types::Bool>>>,
        /// Its turn, counterclockwise: 0, 90, 180 or 270.
        turned: Option<Formula<Option<types::Int>>>,
    },
}

impl CellsOf {
    /// The subcell that the row places, at its call.
    pub fn subcell(&self) -> Option<&Spanned<String>> {
        match self {
            CellsOf::One {
                child: Child::Subcell(name),
                ..
            } => Some(name),
            _ => None,
        }
    }
}

/// The one child of a `cell(...)`.
#[derive(Clone, Debug, PartialEq)]
pub enum Child {
    /// `part("XC")`: an instance of the schematic, by its name.
    Part(Spanned<String>),
    /// `name()`: the subcell `name`. The call is a subcell's one place.
    Subcell(Spanned<String>),
}

/// `rail(...)`: a row of taps and its metal 1 rail.
#[derive(Clone, Debug, PartialEq)]
pub struct Rail {
    /// The rail's net.
    pub net: Spanned<String>,
    /// Its joins.
    pub joins: Vec<RailJoin>,
    /// The tap's rows of contacts.
    pub contact_rows: Option<Formula<Option<types::Int>>>,
    /// The rail's width; the PDK's without one.
    pub width: Option<Formula<Option<types::Int>>>,
    /// The top rail of the ring that this rail is the bottom of.
    pub ring: Option<Ref<kinds::Rail>>,
    /// The room for cuts at its joins with columns.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The edges that it runs on to.
    pub to: Option<Formula<Option<types::HEdges>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// A rail's join.
#[derive(Clone, Debug, PartialEq)]
pub enum RailJoin {
    /// A column that lands on the rail.
    Column(Ref<kinds::Column>),
    /// `via(column, ...)`.
    Via(Labelled<Via>),
    /// `contacts(row)`: contacts strapped to the rail.
    Contacts(Contacts<Of>),
    /// `gate(row)`: gate straps strapped to the rail.
    Gate(Gate),
}

/// `track(...)`: one horizontal track.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Its wires, left to right.
    pub wires: Vec<Labelled<Wire>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `wire(...)`: one horizontal piece on its track.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    /// The wire's net.
    pub net: Spanned<String>,
    /// What it joins, in the reader's order ([`crate::canonical`]).
    pub joins: Vec<Item<Join>>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// The room for cuts at its joins with columns.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The edges that it runs on to.
    pub to: Option<Formula<Option<types::HEdges>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// What a wire or a strap lists: a join, or joins with where its columns stand
/// against its contacts and gate straps.
#[derive(Clone, Debug, PartialEq)]
pub enum Item<J> {
    /// One join, which says only that the two are connected.
    One(J),
    /// `among(...)`.
    Among(Group<J>),
    /// `in_order(...)`.
    InOrder(InOrder<J>),
}

/// `among(join, ...)`: each column stands at or between the outermost contacts
/// and gate straps beside it.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<J> {
    /// The joins, contacts and gate straps before columns.
    pub joins: Vec<J>,
    /// The call.
    pub range: Span,
}

/// `in_order(item, ...)`: each column stands right of the contacts and gate
/// straps in the items before its own, and left of those in the items after.
#[derive(Clone, Debug, PartialEq)]
pub struct InOrder<J> {
    /// The items, left to right.
    pub items: Vec<InOrderItem<J>>,
    /// The call.
    pub range: Span,
}

/// An item of an `in_order`: a join, or an `among`.
#[derive(Clone, Debug, PartialEq)]
pub enum InOrderItem<J> {
    /// One join.
    One(J),
    /// `among(...)`.
    Among(Group<J>),
}

impl<J> InOrderItem<J> {
    /// Its joins.
    pub fn joins(&self) -> &[J] {
        match self {
            InOrderItem::One(join) => std::slice::from_ref(join),
            InOrderItem::Among(group) => &group.joins,
        }
    }
}

impl<J> Item<J> {
    /// Its joins, those of the groups in it too.
    pub fn joins(&self) -> Vec<&J> {
        match self {
            Item::One(join) => vec![join],
            Item::Among(group) => group.joins.iter().collect(),
            Item::InOrder(list) => list.items.iter().flat_map(InOrderItem::joins).collect(),
        }
    }

    /// The ranges of its calls, of the groups in it too.
    pub fn groups(&self) -> Vec<Span> {
        match self {
            Item::One(_) => Vec::new(),
            Item::Among(group) => vec![group.range],
            Item::InOrder(list) => std::iter::once(list.range)
                .chain(list.items.iter().filter_map(|item| match item {
                    InOrderItem::One(_) => None,
                    InOrderItem::Among(group) => Some(group.range),
                }))
                .collect(),
        }
    }
}

/// A wire's join.
#[derive(Clone, Debug, PartialEq)]
pub enum Join {
    /// A column of the wire's net.
    Column(Ref<kinds::Column>),
    /// `via(column, ...)`.
    Via(Labelled<Via>),
    /// `contacts(of)`.
    Contacts(Contacts),
    /// `gate(of)`.
    Gate(Gate),
    /// `free_end("left")` or `free_end("right")`: the wire ends on that side at
    /// nothing.
    End(Side, Span),
}

/// `via(column, cuts = ...)`: a join with a column, written so where it says
/// something of its own via or a statement names it; in a strap's joins,
/// `via(rail, cuts = ...)` too, the strap's landing on the rail, where it
/// says something of the landing's via (`K` is `kinds::ColumnOrRail`).
#[derive(Clone, Debug, PartialEq)]
pub struct Via<K = kinds::Column> {
    /// The column, or in a strap's joins the column or the rail.
    pub column: Ref<K>,
    /// The room for cuts.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The call.
    pub range: Span,
}

/// `contacts(of)`: every contact of its owner's net, the wire's, the rail's or
/// the strap's, in a row, a half or a passive row, optionally narrowed by `only`/`without` on a row of cells or a passive
/// row; or, as a wire's join, a part of a half's, `inner(contacts(...), n)`
/// or `outer(...)`, the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct Contacts<O = ContactsOf> {
    /// Its label, where a statement names its vias (`no_end_pads`' `at`):
    /// a wire's or a strap's join, a part's on its outermost word.
    pub label: Option<Spanned<String>>,
    /// Whose contacts.
    pub of: O,
    /// The room for cuts at each.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set, and always none on a rail
    /// or a strap.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]`: schematic pins selected or excluded
    /// on a row of schematic instances or a passive row; always `None` on a
    /// rail or inside `inner`/`outer`.
    pub pins: Option<PinFilter>,
    /// `continues = True`: request a same-layer, same-width continuation of the
    /// offered strip on the joined row of cells; always `None` on a rail or
    /// inside `inner`/`outer`.
    pub continues: Option<Formula<Option<types::Bool>>>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `gate(of)`: one via on each gate strap of its owner's net, the wire's, the
/// rail's or the strap's, in a row or a half; or, as a wire's join, a part of a half's, `inner(gate(...), n)` or
/// `outer(...)`, the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// Its label, where a statement names its vias, as a `contacts`
    /// join's.
    pub label: Option<Spanned<String>>,
    /// Whose gate straps.
    pub of: Of,
    /// The room for cuts at each.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The cuts of each head that it lands on, `"one"`: the head holds one
    /// cut, on every cut layer of its stack, where the rows draw two.
    pub head_cuts: Option<Formula<Option<types::HeadCuts>>>,
    /// The parts taken of the set, as a `contacts` join's.
    pub parts: Vec<Part>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// A row or a half of one: whose contacts or gate straps.
#[derive(Clone, Debug, PartialEq)]
pub enum Of {
    /// A row.
    Row(Ref<kinds::Row>),
    /// `left(row)` or `right(row)`.
    Half(Half),
}

/// A row, a half of one, a passive row or a row of cells: whose contacts.
#[derive(Clone, Debug, PartialEq)]
pub enum ContactsOf {
    /// A row, a passive row or a row of cells.
    Whole(Ref<kinds::Contacted>),
    /// `left(row)` or `right(row)`.
    Half(Half),
}

/// `left(row)` or `right(row)`: the part of a row, or of a row of cells, on
/// one side of its `|`.
#[derive(Clone, Debug, PartialEq)]
pub struct Half {
    /// Which side.
    pub side: Side,
    /// The row.
    pub row: Ref<kinds::Halved>,
    /// The call.
    pub range: Span,
}

/// Left or right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// `left(...)`.
    Left,
    /// `right(...)`.
    Right,
}

/// `contact_set(of, net)`: a net's contacts, which `centred_on`, `about`, `left_to_right`,
/// `meet` and `line_up` name, optionally narrowed by `only`/`without`; or a
/// part of them, `inner(set, n)` or `outer(set, n)`, the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactSet {
    /// Whose contacts.
    pub of: ContactsOf,
    /// Their net.
    pub net: Spanned<String>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set.
    pub parts: Vec<Part>,
    /// `only = [...]` or `without = [...]`: schematic pins selected or excluded
    /// on a row of schematic instances or a passive row; always `None` inside
    /// `inner`/`outer`.
    pub pins: Option<PinFilter>,
    /// The call `contact_set(...)`.
    pub set: Span,
    /// The whole reference, its words of parts included.
    pub range: Span,
}

/// `inner(set, n)` or `outer(set, n)`: the `n` contacts or gate straps of
/// a set nearest to the frame's axis, or farthest from it, as the rows
/// place them; all but the `|n|` at the other end where `n` is negative.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Which end the part is counted from.
    pub end: PartEnd,
    /// How many; one where it is left out.
    pub n: Option<Formula<types::Int>>,
    /// The call.
    pub range: Span,
}

/// The end of a set that a part is counted from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartEnd {
    /// `inner`: nearest to the frame's axis.
    Inner,
    /// `outer`: farthest from it.
    Outer,
}

impl PartEnd {
    /// The word.
    pub fn word(self) -> &'static str {
        match self {
            PartEnd::Inner => "inner",
            PartEnd::Outer => "outer",
        }
    }

    /// The other end.
    pub fn other(self) -> PartEnd {
        match self {
            PartEnd::Inner => PartEnd::Outer,
            PartEnd::Outer => PartEnd::Inner,
        }
    }
}

/// How a pin filter chooses among a net's pins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PinFilterKind {
    /// `only = [...]`: keep only the listed pins.
    Only,
    /// `without = [...]`: drop the listed pins from the default set.
    Without,
    /// `key = "..."`: keep the pin of that key on every participating pin.
    Key,
}

impl PinFilterKind {
    /// The keyword name.
    pub fn word(self) -> &'static str {
        match self {
            PinFilterKind::Only => "only",
            PinFilterKind::Without => "without",
            PinFilterKind::Key => "key",
        }
    }

    /// Whether this filter lists bare/keyed pin selectors (`only` / `without`).
    pub fn is_pin_list(self) -> bool {
        matches!(self, PinFilterKind::Only | PinFilterKind::Without)
    }
}

/// One `port("<instance>.<port>")`, `term("<device>.<terminal>")` or
/// `pin(port("<device>.<terminal>"), key = "<key>")` entry in a pin filter or
/// access expression, with its span in the source text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinEntry {
    /// The schematic instance or passive device name.
    pub device: String,
    /// The port or terminal name on `device`.
    pub terminal: String,
    /// Which of the two the text writes: a port's or a terminal's.
    pub kind: reference_kinds::Kind,
    /// Optional pin key (`pin(port("X1.vdd"), key = "top")`).
    pub pin_key: Option<Spanned<String>>,
    /// The selector's span.
    pub range: Span,
}

impl PinEntry {
    /// The pin's spelling, `device.terminal`.
    pub fn name(&self) -> String {
        format!("{}.{}", self.device, self.terminal)
    }

    /// As the text writes it: `port("X1.y")`, `term("R1.a")` or
    /// `pin(port("X1.y"), key = "top")`.
    pub fn code(&self) -> String {
        let pin = self.kind.written(&self.name());
        match &self.pin_key {
            None => pin,
            Some(key) => format!("pin({pin}, key = {:?})", key.value),
        }
    }
}

/// `only = [...]`, `without = [...]` or `key = "..."` on `contacts(...)` or
/// `contact_set(...)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PinFilter {
    /// Which filter keyword was used.
    pub kind: PinFilterKind,
    /// The listed pin selectors for `Only`/`Without` (empty for `Key`).
    pub pins: Vec<PinEntry>,
    /// The pin key of `Key` (`None` for `Only`/`Without`).
    pub key: Option<Spanned<String>>,
    /// The keyword argument's value span.
    pub range: Span,
}

impl PinFilter {
    /// Whether a legacy/device contact's `(device, terminal)` passes a whole-port
    /// filter (`Only`/`Without` without pin keys).
    pub fn matches(&self, device: &str, terminal: &str) -> bool {
        let listed = self
            .pins
            .iter()
            .any(|p| p.device == device && p.terminal == terminal && p.pin_key.is_none());
        match self.kind {
            PinFilterKind::Only => listed,
            PinFilterKind::Without => !listed,
            PinFilterKind::Key => false,
        }
    }

    /// Whether any selector in this filter depends on checked child pin
    /// membership (either a keyed `pin(...)` selector or `key`).
    pub fn uses_pins(&self) -> bool {
        self.key.is_some() || self.pins.iter().any(|p| p.pin_key.is_some())
    }

    /// The listed pins sorted lexicographically by `(device, terminal, pin)`
    /// (`None` before `Some(key)`).
    pub fn sorted_pins(&self) -> Vec<&PinEntry> {
        let mut pins: Vec<&PinEntry> = self.pins.iter().collect();
        pins.sort_by(|a, b| {
            (
                a.device.as_str(),
                a.terminal.as_str(),
                a.pin_key.as_ref().map(|s| s.value.as_str()),
            )
                .cmp(&(
                    b.device.as_str(),
                    b.terminal.as_str(),
                    b.pin_key.as_ref().map(|s| s.value.as_str()),
                ))
        });
        pins
    }

    /// Sorted `(device, terminal, pin)` triples, independent of source spans
    /// or written order.
    pub fn sorted_triples(&self) -> Vec<(&str, &str, Option<&str>)> {
        self.sorted_pins()
            .into_iter()
            .map(|p| {
                (
                    p.device.as_str(),
                    p.terminal.as_str(),
                    p.pin_key.as_ref().map(|s| s.value.as_str()),
                )
            })
            .collect()
    }

    /// Sorted `(device, terminal)` pairs for whole-port filters.
    pub fn sorted_pairs(&self) -> Vec<(&str, &str)> {
        self.sorted_pins()
            .into_iter()
            .map(|p| (p.device.as_str(), p.terminal.as_str()))
            .collect()
    }

    /// Whether two filters have the same kind and selectors (ignoring spans and
    /// written order).
    pub fn same(&self, other: &Self) -> bool {
        let key = |filter: &Self| filter.key.as_ref().map(|key| key.value.clone());
        self.kind == other.kind
            && key(self) == key(other)
            && self.sorted_triples() == other.sorted_triples()
    }

    /// As the rows crate's [`rows::declarations::PinFilter`], sorted.
    pub fn to_rows(&self) -> rows::declarations::PinFilter {
        if let Some(key) = &self.key {
            return rows::declarations::PinFilter::Key(key.value.clone());
        }
        let pins: Vec<rows::declarations::PinRef> = self
            .sorted_pins()
            .into_iter()
            .map(|p| rows::declarations::PinRef {
                device: p.device.clone(),
                terminal: p.terminal.clone(),
                block: p.kind == reference_kinds::Kind::PartPort,
                pin_key: p.pin_key.as_ref().map(|s| s.value.clone()),
            })
            .collect();
        if self.kind == PinFilterKind::Only {
            rows::declarations::PinFilter::Only(pins)
        } else {
            rows::declarations::PinFilter::Without(pins)
        }
    }

    /// Canonical filter clause for diagnostics, e.g. `only = [port("X3.y")]` or
    /// `key = "top"`.
    pub fn words(&self) -> String {
        if let Some(key) = &self.key {
            return format!("key = {:?}", key.value);
        }
        let items: Vec<String> = self.sorted_pins().into_iter().map(PinEntry::code).collect();
        format!("{} = [{}]", self.kind.word(), items.join(", "))
    }
}

/// `column(...)`: one vertical wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// The column's net.
    pub net: Spanned<String>,
    /// The contacts whose middle it stands on.
    pub centred_on: Option<ContactSet>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// Its width; the layer's least without one.
    pub width: Option<Formula<Option<types::Int>>>,
    /// The bands that `columns` orders it on neither side of, in the order
    /// written, each once; empty where `unordered` is left out.
    pub unordered: Vec<Ref<kinds::Band>>,
    /// The edges that it runs on to.
    pub to: Option<Formula<Option<types::VEdges>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `strap(...)`: straight wire that takes no track.
#[derive(Clone, Debug, PartialEq)]
pub struct Strap {
    /// Optional label (`name := strap(...)`) when named by an interface or line
    /// expression.
    pub label: Option<Spanned<String>>,
    /// The strap's net.
    pub net: Spanned<String>,
    /// Its joins.
    pub joins: Vec<Item<StrapJoin>>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// The room for cuts at its joins with columns.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// Its pieces' width in nm; its net's on its layer without one.
    pub width: Option<Formula<Option<types::Int>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// A strap's join.
#[derive(Clone, Debug, PartialEq)]
pub enum StrapJoin {
    /// A column or a rail.
    Name(Ref<kinds::ColumnOrRail>),
    /// `via(column, ...)`, or unlabelled `via(rail, cuts = ...)`, the
    /// strap's landing on the rail.
    Via(Labelled<Via<kinds::ColumnOrRail>>),
    /// `contacts(of)`.
    Contacts(Contacts),
    /// `gate(of)`.
    Gate(Gate),
}

/// A symmetry statement, in its frame's `symmetry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Symmetry {
    /// Optional label on a whole-frame `mirror_x` or `mirror_y` (`name :=
    /// mirror_x(...)`), referenced via `axis(name)`.
    pub label: Option<Spanned<String>>,
    /// Which, and its arguments.
    pub kind: SymmetryKind,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `mirror_x`, `mirror_y` or `half_turn`.
#[derive(Clone, Debug, PartialEq)]
pub enum SymmetryKind {
    /// `mirror_x(...)`: swaps left and right.
    MirrorX {
        /// Partner nets.
        nets: Nets,
        /// Partner columns.
        columns: Vec<(Ref<kinds::Column>, Ref<kinds::Column>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
    },
    /// `mirror_y(...)`: swaps up and down.
    MirrorY {
        /// Partner nets.
        nets: Nets,
        /// Partner columns.
        columns: Vec<(Ref<kinds::Column>, Ref<kinds::Column>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
        /// The track that the axis lies on.
        about: Option<Ref<kinds::Track>>,
        /// The row of cells whose subcell is its own image top to bottom,
        /// whose own axis height the statement relies on for its frame's
        /// fill.
        axis: Option<Ref<kinds::Cells>>,
    },
    /// `half_turn(...)`: both.
    HalfTurn {
        /// Partner nets.
        nets: Nets,
        /// Partner columns.
        columns: Vec<(Ref<kinds::Column>, Ref<kinds::Column>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
        /// Two sets of contacts, midway between whose first the centre is.
        about: Option<Box<About>>,
    },
}

/// A symmetry statement's `nets`: the pairs written, or the schematic's.
#[derive(Clone, Debug, PartialEq)]
pub enum Nets {
    /// `nets = {net("a"): net("b")}`: partner nets, as written; none where `nets` is
    /// left out.
    Pairs(Vec<(Spanned<String>, Spanned<String>)>),
    /// `nets = schematic()`: the nets' images that the schematic's pairs
    /// give, of the statement's frame; the call.
    Schematic(Span),
}

impl Default for Nets {
    fn default() -> Nets {
        Nets::Pairs(Vec::new())
    }
}

/// `within = [first, last]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Within {
    /// The first line.
    pub first: Ref<kinds::Line>,
    /// The last line.
    pub last: Ref<kinds::Line>,
    /// The list.
    pub range: Span,
}

/// `about = [contact_set(...), contact_set(...)]` of a `half_turn`.
#[derive(Clone, Debug, PartialEq)]
pub struct About {
    /// The first set.
    pub a: ContactSet,
    /// The second set.
    pub b: ContactSet,
    /// The list.
    pub range: Span,
}

/// A statement of the layout's `statements`.
#[derive(Clone, Debug, PartialEq)]
pub struct Statement {
    /// Which, and its arguments.
    pub kind: StatementKind,
    /// Its `why` and `when`. `allow_min_space`, `no_widening`, `no_end_pads`,
    /// `allow_unrelated_conductors`, `require` and `exclude_fill` always
    /// have a `why`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// The statements, by word.
#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
    /// `spacing(a, b, times = k)`.
    Spacing {
        /// The first nets.
        a: Formula<types::List<types::Net>>,
        /// The second nets.
        b: Formula<types::List<types::Net>>,
        /// How many least spaces apart.
        times: Formula<types::Int>,
    },
    /// `allow_min_space(nets = [...], layers = [...], why = ...)`.
    AllowMinSpace {
        /// Between wires of these nets only.
        nets: Option<Formula<Option<types::List<types::Net>>>>,
        /// The layers that use their least spaces.
        layers: Option<Formula<Option<types::List<types::PdkLayer>>>>,
    },
    /// `no_widening(nets = [...], layers = [...], why = ...)`.
    NoWidening {
        /// Lines of these nets only, every net where none.
        nets: Option<Formula<Option<types::List<types::Net>>>>,
        /// The metals that stay at their drawn width without G13 widening,
        /// every metal where none.
        layers: Option<Formula<Option<types::List<types::PdkLayer>>>>,
    },
    /// `no_end_pads(nets = [...], layers = [...], at = [...], why = ...)`.
    NoEndPads {
        /// The nets whose cuts take no end pads, every net where none.
        nets: Option<Formula<Option<types::List<types::Net>>>>,
        /// The layers, every metal where none.
        layers: Option<Formula<Option<types::List<types::PdkLayer>>>>,
        /// The joins whose vias alone it releases, by their labels: none
        /// where it releases its nets' every via.
        at: Vec<Ref<kinds::Released>>,
    },
    /// `keep_clear(first, through = last)`.
    KeepClear {
        /// The first band.
        first: Ref<kinds::Band>,
        /// The last band, of a span of more than one.
        through: Option<Ref<kinds::Band>>,
    },
    /// `same_metal(devices, coverage = ...)`.
    SameMetal {
        /// The devices.
        devices: Formula<types::List<types::Member>>,
        /// `"none"` or `"equal"`.
        coverage: Formula<types::Coverage>,
    },
    /// `min_width(nets, value, layers = [...])`.
    Width {
        /// The nets.
        nets: Formula<types::List<types::Net>>,
        /// The width, in nm; `None` removes the statement.
        value: Formula<Option<types::Int>>,
        /// The metals that it holds on.
        layers: Option<Formula<Option<types::List<types::Layer>>>>,
    },
    /// `shield(net, by = net)`.
    Shield {
        /// The shielded net.
        net: Formula<types::Net>,
        /// The shield's net.
        by: Formula<types::Net>,
    },
    /// `allow_unrelated_conductors(devices, why = ...)`.
    AllowUnrelatedConductors {
        /// The devices.
        devices: Formula<types::List<types::Member>>,
    },
    /// `require(test, why = ...)`.
    Require {
        /// What the parameters must make true.
        test: Formula<types::Bool>,
    },
    /// `single_cuts(nets)`.
    SingleCuts {
        /// The nets.
        nets: Formula<types::List<types::Net>>,
    },
    /// `left_to_right(a, b, ..., layers = [...])`: two things or more, each
    /// left of every later one.
    LeftToRight {
        /// The things, left to right.
        items: Vec<Ref<kinds::Orderable>>,
        /// The layers.
        layers: Option<Formula<Option<types::List<types::Layer>>>>,
    },
    /// `left_to_right(column, set)` or `left_to_right(set, column)`: a
    /// column beside contacts of a set, or of a part of one.
    LeftToRightOfContacts {
        /// The column.
        column: Ref<kinds::Column>,
        /// The contacts.
        contacts: ContactSet,
        /// Whether the column stands left of them, written first.
        column_first: bool,
    },
    /// `top_to_bottom(a, b, ..., layers = [...])`: two things or more, each
    /// above every later one.
    TopToBottom {
        /// The things, top to bottom.
        items: Vec<Ref<kinds::Orderable>>,
        /// The layers.
        layers: Option<Formula<Option<types::List<types::Layer>>>>,
    },
    /// `least_gap(a, b, length)`.
    LeastGap {
        /// One neighbour.
        a: Ref<kinds::GapEnd>,
        /// The other.
        b: Ref<kinds::GapEnd>,
        /// The gap, in nm; `None` removes the statement.
        length: Formula<Option<types::Int>>,
    },
    /// `exact_gap(a, b, length)`.
    ExactGap {
        /// One neighbour.
        a: Ref<kinds::GapEnd>,
        /// The other.
        b: Ref<kinds::GapEnd>,
        /// The gap, in nm; `None` removes the statement.
        length: Formula<Option<types::Int>>,
    },
    /// `max_centre_distance(a, b, length)`: two columns' centre lines at most a length
    /// apart across x, or two joins' points at most a length apart up and
    /// down.
    MaxCentreDistance {
        /// One column, or one join.
        a: Ref<kinds::Gapped>,
        /// The other.
        b: Ref<kinds::Gapped>,
        /// The most, in nm; `None` removes the statement.
        length: Formula<Option<types::Int>>,
    },
    /// `meet(a, b)`: two sets of pins of rows of cells that abut, `a`'s row
    /// above `b`'s, which stand at one place across and are joined by
    /// touching.
    Meet {
        /// The pins of the row above.
        a: ContactSet,
        /// The pins of the row below.
        b: ContactSet,
    },
    /// `line_up(a, b)`: two sets of pins of rows of cells of one frame,
    /// `b`'s row moved across so that the middle of its pins stands at the
    /// middle of `a`'s; it joins nothing.
    LineUp {
        /// The pins of the row that stands.
        a: ContactSet,
        /// The pins of the row, or of the half, that moves.
        b: ContactSet,
    },
    /// `exclude_fill(row, ..., why = ...)`: these rows of cells' cells and
    /// passive rows' devices stated as `Layout.exclude_fill` states them.
    ExcludeFill {
        /// The rows of cells, resistors or capacitors.
        rows: Vec<Ref<kinds::Excluded>>,
    },
    /// `align_lines(first, second, *more)`: align horizontal lines across
    /// frames side by side in exact quarter-nm arithmetic.
    AlignLines {
        /// Two or more horizontal line expressions.
        lines: Vec<LineExpr>,
    },
    /// `line_at(line, *, x | y, when = True)`: local line position constraint
    /// or check.
    LineAt(LineAtSpec),
}

/// The kinds of things, and the unions of them that references name.
pub mod kinds {
    use std::fmt;

    /// A kind of thing.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
    pub enum Kind {
        /// `row(...)`.
        Row,
        /// `resistors(...)`.
        Resistors,
        /// `capacitors(...)`.
        Capacitors,
        /// `capacitor_units(...)`.
        CapacitorUnits,
        /// `diodes(...)`.
        Diodes,
        /// `cells(...)`.
        Cells,
        /// `rail(...)`.
        Rail,
        /// `track(...)`.
        Track,
        /// `column(...)`.
        Column,
        /// `wire(...)`.
        Wire,
        /// `via(...)`.
        Via,
        /// A join on contacts or gate straps, `contacts(...)` or `gate(...)`,
        /// or a part of one.
        Join,
        /// `frame(...)`.
        Frame,
        /// `strap(...)`.
        Strap,
        /// Whole-frame `mirror_x(...)` or `mirror_y(...)`.
        Mirror,
    }

    impl Kind {
        /// The word that defines it.
        pub fn word(self) -> &'static str {
            match self {
                Kind::Row => "row",
                Kind::Resistors => "resistors",
                Kind::Capacitors => "capacitors",
                Kind::CapacitorUnits => "capacitor_units",
                Kind::Diodes => "diodes",
                Kind::Cells => "cells",
                Kind::Rail => "rail",
                Kind::Track => "track",
                Kind::Column => "column",
                Kind::Wire => "wire",
                Kind::Via => "via",
                Kind::Join => "join",
                Kind::Frame => "frame",
                Kind::Strap => "strap",
                Kind::Mirror => "mirror",
            }
        }

        /// Whether its label is bound only where a statement names it, so
        /// that a label that nothing names is refused.
        pub fn labelled_where_named(self) -> bool {
            matches!(
                self,
                Kind::Wire | Kind::Via | Kind::Join | Kind::Frame | Kind::Strap | Kind::Mirror
            )
        }
    }

    impl fmt::Display for Kind {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str(self.word())
        }
    }

    /// The kinds that a reference position allows.
    pub trait RefKind {
        /// The kinds.
        const KINDS: &'static [Kind];
        /// The signature's name of them.
        const NAME: &'static str;

        /// What to write instead of a thing of `kind`, which the position
        /// doesn't take, where the position says it.
        fn advice(_kind: Kind) -> Option<&'static str> {
            None
        }
    }

    macro_rules! ref_kind {
        ($(#[$doc:meta])* $name:ident, $text:expr, [$($kind:ident),*]) => {
            $(#[$doc])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum $name {}
            impl RefKind for $name {
                const KINDS: &'static [Kind] = &[$(Kind::$kind),*];
                const NAME: &'static str = $text;
            }
        };
    }

    ref_kind!(
        /// A row of transistors.
        Row, "Row", [Row]);
    ref_kind!(
        /// A rail.
        Rail, "Rail", [Rail]);
    ref_kind!(
        /// A track.
        Track, "Track", [Track]);
    ref_kind!(
        /// A row of cells.
        Cells, "Cells", [Cells]);
    ref_kind!(
        /// What `exclude_fill` names.
        Excluded, "Cells | Resistors | Capacitors | CapacitorUnits",
        [Cells, Resistors, Capacitors, CapacitorUnits]);
    ref_kind!(
        /// A column.
        Column, "Column", [Column]);
    ref_kind!(
        /// What `left_end`, `right_end`, `keep_clear` and the gaps name.
        Band, "Band", [Row, Resistors, Capacitors, CapacitorUnits, Diodes, Cells, Rail]);
    ref_kind!(
        /// What `within` names.
        Line, "Line", [Row, Resistors, Capacitors, CapacitorUnits, Diodes, Cells, Rail, Track]);
    ref_kind!(
        /// What `left_to_right` and `top_to_bottom` name.
        Orderable, "Orderable", [Column, Track, Wire, Via]);
    ref_kind!(
        /// What `no_end_pads`' `at` names: a join's vias.
        Released, "Via | Join", [Via, Join]);
    ref_kind!(
        /// What the gaps name.
        GapEnd, "GapEnd", [Row, Resistors, Capacitors, CapacitorUnits, Diodes, Cells, Rail, Frame]);
    ref_kind!(
        /// Whose contacts `contacts` and `contact_set` name.
        Contacted, "Row | Resistors | Capacitors | CapacitorUnits | Diodes | Cells",
        [Row, Resistors, Capacitors, CapacitorUnits, Diodes, Cells]);
    ref_kind!(
        /// What `left` and `right` take the halves of.
        Halved, "Row | Cells | CapacitorUnits", [Row, Cells, CapacitorUnits]);
    ref_kind!(
        /// A strap's join by name.
        ColumnOrRail, "Column | Rail", [Column, Rail]);

    /// What `max_centre_distance` names: two columns, held near each other across x,
    /// or two joins, labelled vias, held near each other up and down; of a
    /// track, a wire, a rail or a join on contacts or gate straps, it says
    /// what to write.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Gapped {}

    impl RefKind for Gapped {
        const KINDS: &'static [Kind] = &[Kind::Column, Kind::Via];
        const NAME: &'static str = "Column | Via";

        fn advice(kind: Kind) -> Option<&'static str> {
            match kind {
                Kind::Track => Some(
                    "a track has no one height, each of its wires taking its own, so `max_centre_distance` \
                     bounds a join on it, labelled in its wire's list, `j := via(column)`",
                ),
                Kind::Wire => Some(
                    "`max_centre_distance` bounds a join on it, labelled in its list, `j := via(column)`, \
                     the point that the bound holds",
                ),
                Kind::Rail => Some(
                    "`max_centre_distance` bounds a labelled via on the rail, `v := via(column)` in its \
                     list",
                ),
                Kind::Join => Some(
                    "a join on contacts or gate straps stands at each of them, so `max_centre_distance` \
                     bounds a labelled via",
                ),
                _ => None,
            }
        }
    }
    ref_kind!(
        /// A local conductor handle in `interface(...)` and `midline(...)`.
        Conductor, "Wire | Column | Rail | Strap", [Wire, Column, Rail, Strap]);
    ref_kind!(
        /// A labelled whole-frame `mirror_x` or `mirror_y` for `axis(...)`.
        Mirror, "Mirror", [Mirror]);
    ref_kind!(
        /// A labelled join endpoint for `between_joins(run, first, last)`.
        JoinEndpoint, "Column | Track | Rail | Via | Join", [Column, Track, Rail, Via, Join]);
}

/// The types of formula positions, as the signatures write them: those of
/// every format, `Bool`, `Int`, and the compound `List<T>`,
/// `BoolOr<T>` and `T?`, which are the crate `formulas`', and the string
/// types of Stick's own signatures.
pub mod types {
    use formulas::{Names, Strings, Value, formula_type};
    use reference_kinds::{Kind, Reach};

    pub use formulas::types::{Bool, BoolOr, BoolOrValue, FormulaType, Int, List, expect, name};

    fn string(value: &Value) -> Option<String> {
        match value {
            Value::Str(value) => Some(value.clone()),
            _ => None,
        }
    }

    /// An edge or a list of them, as a list.
    fn edges(value: &Value) -> Option<Vec<String>> {
        match value {
            Value::Str(value) => Some(vec![value.clone()]),
            Value::List(values) => Some(values.clone()),
            _ => None,
        }
    }

    /// The layers that wires are on.
    pub const LAYERS: &[&str] = &["m1", "m2", "m3", "m4", "m5"];
    /// `VEdge`'s values.
    pub const V_EDGES: &[&str] = &["bottom", "top"];
    /// `HEdge`'s values.
    pub const H_EDGES: &[&str] = &["left", "right"];
    /// `Edge`'s values.
    pub const EDGES: &[&str] = &["bottom", "left", "right", "top"];
    /// `Side`'s values.
    pub const SIDES: &[&str] = &["down", "up"];
    /// `Coverage`'s values.
    pub const COVERAGES: &[&str] = &["equal", "none"];
    /// `Cuts`' values.
    pub const CUTS: &[&str] = &["one", "two_x", "two_y"];
    /// `HeadCuts`' values: a head's only choice, its one cut.
    pub const HEAD_CUTS: &[&str] = &["one"];

    formula_type!(
    /// A net of the block's schematic, checked in each variant.
    Net, String, |v| string(v), |e| e.reference = Some(Names {
        kind: Kind::Net,
        reach: Reach::Local,
    }));
    formula_type!(
    /// A part of the schematic, checked in each variant.
    Part, String, |v| string(v), |e| e.reference = Some(Names {
        kind: Kind::Part,
        reach: Reach::Local,
    }));
    formula_type!(
    /// A part of the schematic or of a block placed in it, checked in
    /// each variant.
    Member, String, |v| string(v), |e| e.reference = Some(Names {
        kind: Kind::Part,
        reach: Reach::Inside,
    }));
    formula_type!(
        /// A row's pattern, checked in each variant.
        Pattern, String, |v| string(v), |e| e.str = Some(Strings::Any));
    formula_type!(
        /// `"m1"` to `"m5"`.
        Layer, String, |v| string(v), |e| e.str = Some(Strings::Of(LAYERS)));
    formula_type!(
        /// A layer of the PDK's descriptor, checked in each variant.
        PdkLayer, String, |v| string(v), |e| e.str = Some(Strings::Any));
    formula_type!(
        /// `"top"` or `"bottom"`.
        VEdge, String, |v| string(v), |e| e.str = Some(Strings::Of(V_EDGES)));
    formula_type!(
        /// `"left"` or `"right"`.
        HEdge, String, |v| string(v), |e| e.str = Some(Strings::Of(H_EDGES)));
    formula_type!(
        /// A `VEdge` or an `HEdge`.
        Edge, String, |v| string(v), |e| e.str = Some(Strings::Of(EDGES)));
    formula_type!(
        /// `"up"` or `"down"`.
        Side, String, |v| string(v), |e| e.str = Some(Strings::Of(SIDES)));
    formula_type!(
        /// `"none"` or `"equal"`.
        Coverage, String, |v| string(v), |e| e.str = Some(Strings::Of(COVERAGES)));
    formula_type!(
        /// `"one"`, `"two_x"` or `"two_y"`.
        Cuts, String, |v| string(v), |e| e.str = Some(Strings::Of(CUTS)));
    formula_type!(
        /// `"one"`, a gate's head's cuts.
        HeadCuts, String, |v| string(v), |e| e.str = Some(Strings::Of(HEAD_CUTS)));
    formula_type!(
    /// A `VEdge` or a list of them.
    VEdges, Vec<String>, |v| edges(v), |e| {
        e.str = Some(Strings::Of(V_EDGES));
        e.list = Some(Strings::Of(V_EDGES));
    });
    formula_type!(
    /// An `HEdge` or a list of them.
    HEdges, Vec<String>, |v| edges(v), |e| {
        e.str = Some(Strings::Of(H_EDGES));
        e.list = Some(Strings::Of(H_EDGES));
    });
    formula_type!(
    /// An `Edge` or a list of them.
    Edges, Vec<String>, |v| edges(v), |e| {
        e.str = Some(Strings::Of(EDGES));
        e.list = Some(Strings::Of(EDGES));
    });
}
