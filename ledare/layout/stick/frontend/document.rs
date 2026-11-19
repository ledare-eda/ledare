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
//! So a thing has one place in the `Document`, and every other mention of it is
//! a `Ref`. A `Document` that [`read`](crate::read) returns resolves every name
//! to a binding of a kind that its position allows, and types every formula.
//!
//! Lists of entries that the text leaves out are empty here, and an empty list
//! isn't printed: the canonical text leaves it out.

use std::fmt;
use std::marker::PhantomData;
use std::sync::Arc;

use crate::schema::Schema;

/// A range of the text, in bytes: `start..end`.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Span {
    /// The first byte.
    pub start: u32,
    /// The byte after the last.
    pub end: u32,
}

impl Span {
    /// The range `start..end`.
    pub fn new(start: u32, end: u32) -> Span {
        Span { start, end }
    }
}

impl fmt::Debug for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "@{}..{}", self.start, self.end)
    }
}

/// A value and its range in the text: a literal string, such as a net, a
/// `why` or a key, or a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spanned<T> {
    /// The value.
    pub value: T,
    /// Where the text writes it.
    pub range: Span,
}

/// A stick diagram that reads: its named formulas, in order, and its layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The schema that typed its formulas: what `p()` and `pdk()` read.
    pub schema: Arc<Schema>,
    /// `n = formula`, at the top of the file, in order.
    pub formulas: Vec<Binding>,
    /// `layout(...)`, the file's last statement.
    pub layout: Layout,
}

/// A named formula, `name = formula`.
#[derive(Clone, Debug, PartialEq)]
pub struct Binding {
    /// The name that it binds.
    pub name: Spanned<String>,
    /// The formula, of whatever type it has.
    pub value: Node,
    /// The whole line, name to formula.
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

/// A formula at a position of type `T`, which it fits.
pub struct Formula<T> {
    /// The formula's tree.
    pub node: Node,
    ty: PhantomData<fn() -> T>,
}

impl<T> Formula<T> {
    /// The formula of `node`, at a position of type `T`.
    pub fn new(node: Node) -> Formula<T> {
        Formula {
            node,
            ty: PhantomData,
        }
    }
}

impl<T> Clone for Formula<T> {
    fn clone(&self) -> Self {
        Formula::new(self.node.clone())
    }
}

impl<T> PartialEq for Formula<T> {
    fn eq(&self, other: &Self) -> bool {
        self.node == other.node
    }
}

impl<T> fmt::Debug for Formula<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "F({:?})", self.node)
    }
}

/// A formula's node: an expression and its range.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    /// What it computes.
    pub expr: Expr,
    /// Where the text writes it, without the parentheses around it.
    pub range: Span,
}

/// A formula's expression. Parentheses aren't kept: the printer writes those
/// that the operators' precedence needs.
#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    /// `True` or `False`.
    Bool(bool),
    /// An integer: a length in nm, or a count.
    Int(i64),
    /// A string.
    Str(String),
    /// `None`.
    None,
    /// A list of string literals, `["R1", "R2"]`.
    List(Vec<Spanned<String>>),
    /// The name of a formula bound above.
    Name(String),
    /// A parameter, `p().field.field`: the fields' names.
    Parameter(Vec<Spanned<String>>),
    /// `pdk()`.
    Pdk,
    /// `body if test else orelse`.
    If {
        /// The condition, a `Bool`.
        test: Box<Node>,
        /// The value where it holds.
        body: Box<Node>,
        /// The value where it doesn't.
        orelse: Box<Node>,
    },
    /// A table, `{"a": x, "b": y}[key]`. Its entries are in the order of their
    /// keys, alphabetical, which is how the printer writes them.
    Table {
        /// Each key and its value.
        entries: Vec<(Spanned<String>, Node)>,
        /// The formula that chooses the entry.
        key: Box<Node>,
    },
    /// `not operand`.
    Not(Box<Node>),
    /// `-operand`.
    Neg(Box<Node>),
    /// `left op right`, on integers.
    Arith {
        /// The operator.
        op: ArithOp,
        /// The left operand.
        left: Box<Node>,
        /// The right operand.
        right: Box<Node>,
    },
    /// `left op right`, a comparison, never chained.
    Compare {
        /// The operator.
        op: CompareOp,
        /// The left operand.
        left: Box<Node>,
        /// The right operand.
        right: Box<Node>,
    },
    /// `a and b and ...`, or `a or b or ...`.
    Logic {
        /// `and` or `or`.
        op: LogicOp,
        /// Two or more operands.
        operands: Vec<Node>,
    },
}

/// An arithmetic operator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithOp {
    /// `+`
    Add,
    /// `-`
    Sub,
    /// `*`
    Mul,
    /// `//`
    FloorDiv,
    /// `%`
    Mod,
}

impl ArithOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            ArithOp::Add => "+",
            ArithOp::Sub => "-",
            ArithOp::Mul => "*",
            ArithOp::FloorDiv => "//",
            ArithOp::Mod => "%",
        }
    }
}

/// A comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompareOp {
    /// `==`
    Eq,
    /// `!=`
    NotEq,
    /// `<`
    Lt,
    /// `<=`
    LtE,
    /// `>`
    Gt,
    /// `>=`
    GtE,
}

impl CompareOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            CompareOp::Eq => "==",
            CompareOp::NotEq => "!=",
            CompareOp::Lt => "<",
            CompareOp::LtE => "<=",
            CompareOp::Gt => ">",
            CompareOp::GtE => ">=",
        }
    }
}

/// `and` or `or`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogicOp {
    /// `and`
    And,
    /// `or`
    Or,
}

impl LogicOp {
    /// The operator as written.
    pub fn as_str(self) -> &'static str {
        match self {
            LogicOp::And => "and",
            LogicOp::Or => "or",
        }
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

/// `when = a and not b`: a conjunction of switches.
#[derive(Clone, Debug, PartialEq)]
pub struct When {
    /// The switches, each maybe under `not`.
    pub terms: Vec<WhenTerm>,
    /// The whole condition.
    pub range: Span,
}

/// A switch in a `when`, or `not` a switch.
#[derive(Clone, Debug, PartialEq)]
pub struct WhenTerm {
    /// Whether it is written `not switch`.
    pub negated: bool,
    /// The name of a formula of type `Bool`.
    pub switch: Spanned<String>,
    /// The term, `not` included.
    pub range: Span,
}

/// `layout(...)`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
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
    /// The units that stand upside down.
    pub turned: Option<Formula<Option<types::List<types::Device>>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `capacitors(...)`: a row of one capacitor.
#[derive(Clone, Debug, PartialEq)]
pub struct Capacitors {
    /// The row's pattern.
    pub pattern: Formula<types::Pattern>,
    /// The side of its top plates on which its bottom plate's cuts stand.
    pub contacts: Formula<types::HEdge>,
    /// The units that stand upside down.
    pub turned: Option<Formula<Option<types::List<types::Device>>>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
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
    /// The piece of it that is a pin.
    pub pin: Option<Pin<types::BoolOr<types::HEdge>, kinds::Column>>,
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
    /// `contacts(row, net)`: contacts strapped to the rail.
    Contacts(Contacts<Of>),
}

/// `pin = ...`: a formula, or the piece between two things.
#[derive(Clone, Debug, PartialEq)]
pub enum Pin<T, K> {
    /// `True`, or an edge.
    Formula(Formula<Option<T>>),
    /// `[a, b]`: the piece between two things joined to it.
    Between {
        /// The first.
        a: Ref<K>,
        /// The second.
        b: Ref<K>,
        /// The list.
        range: Span,
    },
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
    /// Its joins, left to right.
    pub joins: Vec<Item<Join>>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// The room for cuts at its joins with columns.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The edges that it runs on to.
    pub to: Option<Formula<Option<types::HEdges>>>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin<types::BoolOr<types::HEdge>, kinds::Column>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// A join, or joins in square brackets, which stand among each other.
#[derive(Clone, Debug, PartialEq)]
pub enum Item<J> {
    /// One join.
    One(J),
    /// `[a, b, ...]`.
    Group(Group<J>),
}

/// Joins in square brackets.
#[derive(Clone, Debug, PartialEq)]
pub struct Group<J> {
    /// The joins.
    pub joins: Vec<J>,
    /// The brackets.
    pub range: Span,
}

/// A wire's join.
#[derive(Clone, Debug, PartialEq)]
pub enum Join {
    /// A column of the wire's net.
    Column(Ref<kinds::Column>),
    /// `via(column, ...)`.
    Via(Labelled<Via>),
    /// `contacts(of, net)`.
    Contacts(Contacts),
    /// `gate(of, net)`.
    Gate(Gate),
    /// `end()`: the wire ends here at nothing.
    End(Span),
}

/// `via(column, cuts = ...)`: a join with a column, written so where it says
/// something of its own via or a statement names it.
#[derive(Clone, Debug, PartialEq)]
pub struct Via {
    /// The column.
    pub column: Ref<kinds::Column>,
    /// The room for cuts.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The call.
    pub range: Span,
}

/// `contacts(of, net)`: every contact of `net` in a row, a half or a passive
/// row; or, as a wire's join, a part of a half's, `inner(contacts(...), n)`
/// or `outer(...)`, the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct Contacts<O = ContactsOf> {
    /// Whose contacts.
    pub of: O,
    /// Their net.
    pub net: Spanned<String>,
    /// The room for cuts at each.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set, and always none on a rail
    /// or a strap.
    pub parts: Vec<Part>,
    /// The join, its words of parts included.
    pub range: Span,
}

/// `gate(of, net)`: one via on each gate strap of `net` in a row or a half;
/// or, as a wire's join, a part of a half's, `inner(gate(...), n)` or
/// `outer(...)`, the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct Gate {
    /// Whose gate straps.
    pub of: Of,
    /// Their net.
    pub net: Spanned<String>,
    /// The room for cuts at each.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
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

/// A row, a half of one, or a passive row: whose contacts.
#[derive(Clone, Debug, PartialEq)]
pub enum ContactsOf {
    /// A row or a passive row.
    Whole(Ref<kinds::Contacted>),
    /// `left(row)` or `right(row)`.
    Half(Half),
}

/// `left(row)` or `right(row)`: the part of a row on one side of its `|`.
#[derive(Clone, Debug, PartialEq)]
pub struct Half {
    /// Which side.
    pub side: Side,
    /// The row.
    pub row: Ref<kinds::Row>,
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

/// `contact_set(of, net)`: a net's contacts, which `over`, `about` and
/// `left_of` name; or a part of them, `inner(set, n)` or `outer(set, n)`,
/// the words nested.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactSet {
    /// Whose contacts.
    pub of: ContactsOf,
    /// Their net.
    pub net: Spanned<String>,
    /// The parts taken of the set, innermost word first, each of what the
    /// one before leaves: none for the whole set.
    pub parts: Vec<Part>,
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

/// `column(...)`: one vertical wire.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    /// The column's net.
    pub net: Spanned<String>,
    /// The contacts whose middle it stands on.
    pub over: Option<ContactSet>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// The edges that it runs on to.
    pub to: Option<Formula<Option<types::VEdges>>>,
    /// The piece of it that is a pin.
    pub pin: Option<Pin<types::BoolOr<types::VEdge>, kinds::TrackOrRail>>,
    /// Its `why` and `when`.
    pub entry: Entry,
    /// The call.
    pub range: Span,
}

/// `strap(...)`: straight wire that takes no track.
#[derive(Clone, Debug, PartialEq)]
pub struct Strap {
    /// The strap's net.
    pub net: Spanned<String>,
    /// Its joins.
    pub joins: Vec<Item<StrapJoin>>,
    /// Its layer.
    pub layer: Option<Formula<Option<types::Layer>>>,
    /// The room for cuts at its joins with columns.
    pub cuts: Option<Formula<Option<types::Cuts>>>,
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
    /// `via(column, ...)`.
    Via(Labelled<Via>),
    /// `contacts(of, net)`.
    Contacts(Contacts),
    /// `gate(of, net)`.
    Gate(Gate),
}

/// A symmetry statement, in its frame's `symmetry`.
#[derive(Clone, Debug, PartialEq)]
pub struct Symmetry {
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
        nets: Vec<(Spanned<String>, Spanned<String>)>,
        /// Partner columns.
        columns: Vec<(Ref<kinds::Column>, Ref<kinds::Column>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
    },
    /// `mirror_y(...)`: swaps up and down.
    MirrorY {
        /// Partner nets.
        nets: Vec<(Spanned<String>, Spanned<String>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
        /// The track that the axis lies on.
        about: Option<Ref<kinds::Track>>,
    },
    /// `half_turn(...)`: both.
    HalfTurn {
        /// Partner nets.
        nets: Vec<(Spanned<String>, Spanned<String>)>,
        /// Partner columns.
        columns: Vec<(Ref<kinds::Column>, Ref<kinds::Column>)>,
        /// The lines between which it speaks.
        within: Option<Within>,
        /// Two sets of contacts, midway between whose first the centre is.
        about: Option<Box<About>>,
    },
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
    /// Its `why` and `when`. `least_spaces`, `allow_unrelated_conductors` and
    /// `require` always have a `why`.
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
    /// `least_spaces(nets = [...], layers = [...], why = ...)`.
    LeastSpaces {
        /// Between wires of these nets only.
        nets: Option<Formula<Option<types::List<types::Net>>>>,
        /// The layers that use their least spaces.
        layers: Option<Formula<Option<types::List<types::PdkLayer>>>>,
    },
    /// `clear(first, last)`.
    Clear {
        /// The first band.
        first: Ref<kinds::Band>,
        /// The last band.
        last: Option<Ref<kinds::Band>>,
    },
    /// `same_metal(devices, coverage = ...)`.
    SameMetal {
        /// The devices.
        devices: Formula<types::List<types::Device>>,
        /// `"none"` or `"equal"`.
        coverage: Formula<types::Coverage>,
    },
    /// `width(nets, value, layers = [...])`.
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
        devices: Formula<types::List<types::Device>>,
    },
    /// `abut(edge, ...)`.
    Abut {
        /// The edges.
        edges: Vec<Formula<types::Edge>>,
    },
    /// `pins_at(p().pins)`.
    PinsAt {
        /// The pins' placements.
        pins: Formula<types::Pins>,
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
    /// `left_of(a, b, layers = [...])`.
    LeftOf {
        /// What stands left.
        a: Ref<kinds::Orderable>,
        /// What stands right.
        b: Ref<kinds::Orderable>,
        /// The layers.
        layers: Option<Formula<Option<types::List<types::Layer>>>>,
    },
    /// `left_of(column, set)` or `left_of(set, column)`: a column beside
    /// contacts of a set, or of a part of one.
    LeftOfContacts {
        /// The column.
        column: Ref<kinds::Column>,
        /// The contacts.
        contacts: ContactSet,
        /// Whether the column stands left of them, written first.
        column_first: bool,
    },
    /// `above(a, b, layers = [...])`.
    Above {
        /// What stands above.
        a: Ref<kinds::Orderable>,
        /// What stands below.
        b: Ref<kinds::Orderable>,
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
    /// `cut_choices("heuristic")`.
    CutChoices {
        /// The mode, `"heuristic"`.
        mode: Spanned<String>,
    },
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
        /// `frame(...)`.
        Frame,
    }

    impl Kind {
        /// The word that defines it.
        pub fn word(self) -> &'static str {
            match self {
                Kind::Row => "row",
                Kind::Resistors => "resistors",
                Kind::Capacitors => "capacitors",
                Kind::Rail => "rail",
                Kind::Track => "track",
                Kind::Column => "column",
                Kind::Wire => "wire",
                Kind::Via => "via",
                Kind::Frame => "frame",
            }
        }

        /// Whether its label is bound only where a statement names it, so
        /// that a label that nothing names is refused.
        pub fn labelled_where_named(self) -> bool {
            matches!(self, Kind::Wire | Kind::Via | Kind::Frame)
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
        /// A column.
        Column, "Column", [Column]);
    ref_kind!(
        /// What `left_end`, `right_end`, `clear` and the gaps name.
        Band, "Band", [Row, Resistors, Capacitors, Rail]);
    ref_kind!(
        /// What `within` names.
        Line, "Line", [Row, Resistors, Capacitors, Rail, Track]);
    ref_kind!(
        /// What `left_of` and `above` name.
        Orderable, "Orderable", [Column, Track, Wire, Via]);
    ref_kind!(
        /// What the gaps name.
        GapEnd, "GapEnd", [Row, Resistors, Capacitors, Rail, Frame]);
    ref_kind!(
        /// Whose contacts `contacts` and `contact_set` name.
        Contacted, "Row | Resistors | Capacitors", [Row, Resistors, Capacitors]);
    ref_kind!(
        /// A strap's join by name.
        ColumnOrRail, "Column | Rail", [Column, Rail]);
    ref_kind!(
        /// What a column's `pin = [a, b]` names.
        TrackOrRail, "Track | Rail", [Track, Rail]);
}

/// The types of formula positions, as the signatures write them.
pub mod types {
    use std::marker::PhantomData;

    use crate::evaluate::{EdgePin, Value};
    use crate::typing::{Expect, Strings};

    /// A formula type: what a position of it takes, and what a formula of it
    /// evaluates to.
    pub trait FormulaType {
        /// A value of the type in a variant: `i64` for an `Int`, `String`
        /// for a string type, `Option<_>` for a `T?`.
        type Value;
        /// Adds what the type takes to `expect`.
        fn expect(expect: &mut Expect);
        /// The type's name, as the signatures write it.
        fn name() -> String;
        /// `value` as a value of the type, if it is one.
        fn value(value: &Value) -> Option<Self::Value>;
    }

    /// What a position of type `T` takes.
    pub(crate) fn expect<T: FormulaType>() -> Expect {
        let mut expect = Expect::default();
        T::expect(&mut expect);
        expect
    }

    /// The name of `T`.
    pub fn name<T: FormulaType>() -> String {
        T::name()
    }

    macro_rules! scalar {
        ($(#[$doc:meta])* $name:ident, $value:ty, |$v:ident| $read:expr, |$e:ident| $body:expr) => {
            $(#[$doc])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum $name {}
            impl FormulaType for $name {
                type Value = $value;
                fn expect($e: &mut Expect) {
                    $body;
                }
                fn name() -> String {
                    stringify!($name).to_string()
                }
                fn value($v: &Value) -> Option<$value> {
                    $read
                }
            }
        };
    }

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

    scalar!(
        /// `True` or `False`.
        Bool, bool, |v| match v { Value::Bool(b) => Some(*b), _ => None }, |e| e.bool = true);
    scalar!(
        /// An integer: a length in nm, or a count.
        Int, i64, |v| match v { Value::Int(i) => Some(*i), _ => None }, |e| e.int = true);
    scalar!(
        /// A net of the block's schematic, checked in each variant.
        Net, String, |v| string(v), |e| e.str = Some(Strings::Any));
    scalar!(
        /// A device of the schematic, checked in each variant.
        Device, String, |v| string(v), |e| e.str = Some(Strings::Any));
    scalar!(
        /// A row's pattern, checked in each variant.
        Pattern, String, |v| string(v), |e| e.str = Some(Strings::Any));
    scalar!(
        /// `"m1"` to `"m5"`.
        Layer, String, |v| string(v), |e| e.str = Some(Strings::Of(LAYERS)));
    scalar!(
        /// A layer of the PDK's descriptor, checked in each variant.
        PdkLayer, String, |v| string(v), |e| e.str = Some(Strings::Any));
    scalar!(
        /// `"top"` or `"bottom"`.
        VEdge, String, |v| string(v), |e| e.str = Some(Strings::Of(V_EDGES)));
    scalar!(
        /// `"left"` or `"right"`.
        HEdge, String, |v| string(v), |e| e.str = Some(Strings::Of(H_EDGES)));
    scalar!(
        /// A `VEdge` or an `HEdge`.
        Edge, String, |v| string(v), |e| e.str = Some(Strings::Of(EDGES)));
    scalar!(
        /// `"up"` or `"down"`.
        Side, String, |v| string(v), |e| e.str = Some(Strings::Of(SIDES)));
    scalar!(
        /// `"none"` or `"equal"`.
        Coverage, String, |v| string(v), |e| e.str = Some(Strings::Of(COVERAGES)));
    scalar!(
        /// `"one"`, `"two_x"` or `"two_y"`.
        Cuts, String, |v| string(v), |e| e.str = Some(Strings::Of(CUTS)));
    scalar!(
        /// The parameters' pin placements, a `repeated ledare.EdgePin` field.
        Pins, Vec<EdgePin>, |v| match v { Value::Pins(pins) => Some(pins.clone()), _ => None }, |e| e.pins = true);
    scalar!(
    /// A `VEdge` or a list of them.
    VEdges, Vec<String>, |v| edges(v), |e| {
        e.str = Some(Strings::Of(V_EDGES));
        e.list = Some(Strings::Of(V_EDGES));
    });
    scalar!(
    /// An `HEdge` or a list of them.
    HEdges, Vec<String>, |v| edges(v), |e| {
        e.str = Some(Strings::Of(H_EDGES));
        e.list = Some(Strings::Of(H_EDGES));
    });

    /// A list of a string type `T`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct List<T>(PhantomData<fn() -> T>);

    impl<T: FormulaType> FormulaType for List<T> {
        type Value = Vec<String>;
        fn expect(e: &mut Expect) {
            let mut item = Expect::default();
            T::expect(&mut item);
            e.list = item.str;
        }
        fn name() -> String {
            format!("List[{}]", T::name())
        }
        fn value(value: &Value) -> Option<Vec<String>> {
            match value {
                Value::List(values) => Some(values.clone()),
                _ => None,
            }
        }
    }

    /// `Bool` or `T`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct BoolOr<T>(PhantomData<fn() -> T>);

    /// A value of a `Bool | T`.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub enum BoolOrValue<V> {
        /// `True` or `False`.
        Bool(bool),
        /// A `T`.
        Value(V),
    }

    impl<T: FormulaType> FormulaType for BoolOr<T> {
        type Value = BoolOrValue<T::Value>;
        fn expect(e: &mut Expect) {
            e.bool = true;
            T::expect(e);
        }
        fn name() -> String {
            format!("Bool | {}", T::name())
        }
        fn value(value: &Value) -> Option<Self::Value> {
            match value {
                Value::Bool(b) => Some(BoolOrValue::Bool(*b)),
                other => T::value(other).map(BoolOrValue::Value),
            }
        }
    }

    /// `T?`: `T` or `None`.
    impl<T: FormulaType> FormulaType for Option<T> {
        type Value = Option<T::Value>;
        fn expect(e: &mut Expect) {
            e.none = true;
            T::expect(e);
        }
        fn name() -> String {
            let name = T::name();
            if name.contains(' ') {
                format!("({name})?")
            } else {
                format!("{name}?")
            }
        }
        fn value(value: &Value) -> Option<Self::Value> {
            match value {
                Value::None => Some(None),
                other => T::value(other).map(Some),
            }
        }
    }
}
