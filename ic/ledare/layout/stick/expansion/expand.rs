//! A stick diagram's variant on its placed rows, as the routing IR's graph
//! with each name's provenance (proposals/stick_blocks.md, "Step 2 in
//! detail"): [`expand`].
//!
//! It makes, of each column, rail, wire and strap, in the order of the
//! text:
//!
//! - of a wire, its run on its track ([`run`]): of each contact that a
//!   `contacts` join takes, an access as a collector's (`Design.collect`),
//!   the contact's pin, a via up to the wire's layer and the escape to it,
//!   on the side of the row that the track stands on; of each gate strap
//!   that a `gate` join takes, the same, as `Design.access` makes it; of
//!   each terminal of a passive row of a neighbouring frame, its pin, on the
//!   run where the wire is on the terminal's metal, else under a via; of
//!   each column that it lists, the via or junction where the column joins
//!   it; of an `end()`, a junction that reaches toward its images; and of
//!   each edge in its `to`, a boundary. Its run is a segment between each
//!   two of those that stand next to each other: a column where the text
//!   writes it, and the contacts between the columns as the rows place
//!   them. A column in brackets with contacts or gate straps lands on the
//!   run between the vias of the first and the last of them (`Via.on`), as
//!   `Design.land` lands one, and a column `over` them rises from the
//!   middle one, or lands between the middle two, as a collector's spine;
//! - of a column ([`joins`]), its segments between the vias and junctions
//!   where things join it, top to bottom, and on to the edges in its `to`:
//!   within a frame in the order of its lines, and between two frames, whose
//!   heights the text doesn't relate, in the order that an `above` between
//!   two of its joins states, without which it is refused;
//! - of a rail, each contact that it takes strapped on metal 1 to it, each
//!   column within its ends landed on it by a via at its pin, and each
//!   column beyond an end reached by its metal 1 taken on from that end
//!   (`continues`), on to the cell's edge where its `to` says;
//! - of a strap, its pieces: between things side by side one run, as a
//!   wire's, which lands on a rail's metal by a via; between things one
//!   above the other one piece for each contact and the one that faces it;
//!   and of a diode, each contact joined on metal 1 to the gate strap beside
//!   it, or to a joint, on one bus;
//! - of each `pin`, the export of its piece;
//! - of each symmetry statement ([`symmetry`]), its correspondence, its
//!   pairs the front end's images of its points taken to the nodes made of
//!   them, and of each set of gaps between rows that the statements keep
//!   each other's images, a statement that holds them equal (`Alike`); and
//!   it refuses a matched group whose centroids the gaps that the lowering
//!   derives could move apart;
//! - and then the orders that the text binds and its `left_of` and `above`
//!   statements ([`orders`]), as the graph's orders between what the rest
//!   made and the rows' bounds and rails, each labelled by the statement
//!   that states it or would.
//!
//! Every name comes from the diagram's labels and words, never from a count
//! (decisions/authored_routing.md, "The expansion names what it makes of the
//! graph and the statements from the diagram's labels, ..."):
//!
//! | What | Named | For instance |
//! | -- | -- | -- |
//! | A wire with a label | its label | `bias_wire` |
//! | A wire without one | its track and its net, and where the track holds two wires of the net, its first join | `t_tail.tail`, `t_vdd.vdd.input.left.gate` |
//! | A join, in a wire's or a strap's name | a column by its label, or its via's; a rail by its label; `contacts(of, net)` by its `of`; `gate(of, net)` by its `of` and `gate`; `of` by its band's label, and a half after it | `pair`, `pair.left.gate` |
//! | A strap | `strap.`, its net, and its first and last joins, `-` between them, or its one join | `strap.vss.tap3-vss`, `strap.top1.chain` |
//! | Where a column joins a line: a via, a junction or a landing | the via's label, or the column, `@`, and the track, rail or strap there | `tail_col@t_tail`, `vss@strap.vss.tap3-vss` |
//! | What a join makes of one contact, gate strap or terminal | the wire or strap, `/`, the rows' name of the contact: its access so, its via and its escape after it | `t_tail.tail/pair.tail.sd.4`, `.via`, `.escape` |
//! | A rail's strap to a contact | the rail, `/`, the contact: its pin on the rail so, its strap with `.strap` after it | `ground/tail.vss.sd.1.strap` |
//! | A diode's joint, beside a contact | the strap, `/`, the contact, `.joint` | `strap.x.load-load.gate/load.x.sd.2.joint` |
//! | A free end, an edge, a rail's end | the wire, column or rail, `.`, its side or edge; a rail's end with `_end` | `outn.top`, `t_in.inn.right`, `ground.left_end` |
//! | A via or pin where a strap lands on a rail | the strap, `/`, the rail; its pin with `.pin` | `strap.vss.tap3-vss/tap3.pin` |
//! | A piece | its wire, column, rail or strap, `/`, the parts of its two nodes, `-` between them, in its direction: a contact by its rows' name, a column's join by the column on a run and by the line on a column, an end by its side | `t_tail.tail/pair.tail.sd.1-tail_col`, `tail_col/t_tail-top` |
//! | An order | its label, the statement that states it or would, as `print` writes it, `/`, and its two items | `left_of(a, b)/a/t-top/b/t-top`, `above(pair, t_tail)/row.pair/t_tail.tail/...` |
//! | A correspondence | its statement's text as `print` writes it, without its `when`, after its frame's name and `.` where the layout has several frames | `mirror_x(nets = {"inp": "inn"}, columns = {inp_col: inn_col})` |
//!
//! A pin keeps the rows' name of its contact, which a later join that takes
//! the contact shares. A name that two things would share is refused at
//! both their places.
//!
//! What step 2f adds, the other statements and the cuts, `expand` refuses
//! at its place until it draws them, so that no graph leaves out what its
//! diagram says. Only a test may have them left out, and says which
//! ([`expand_leaving_out`], [`NotYet`]): 2c's harness, which draws the seven
//! example diagrams through the lowering, `finish`, DRC and LVS before that
//! step lands. 2f removes its kinds, as 2d removed the orders' and 2e the
//! symmetry statements', and the option. It refuses, besides, only what
//! needs the placed rows to see, a column written between two bands' ends
//! that the rows place the other way among them: what it can't draw that
//! the text alone shows, `resolve` refuses (stick_format.md, "Each variant
//! checks", "Drawing").

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{Expanded, Origin};
use graph_rust_proto::ledare::routing::{
    Export, Graph, Node, Pin, Segment, Via, node, pin, segment,
};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact::Kind};
use stick_frontend::variant::{
    Def, Edge, Half, Id, Item, Join, Of, Point, RailJoin, Side, StatementKind, Strap, StrapJoin,
    Variant,
};
use stick_frontend::{Diagnostic, Facts, Span};

use crate::contacts::Placed;
use crate::lines::Lines;

#[path = "joins.rs"]
mod joins;
#[path = "orders.rs"]
mod orders;
#[path = "run.rs"]
mod run;
#[path = "stations.rs"]
mod stations;
#[path = "symmetry.rs"]
mod symmetry;

use stations::Station;

/// The graph that `variant` makes on `rows`, the rows as the rows'
/// placement places step 1's declarations of it, before any lowering
/// widens a gap, with `facts`, what its checks read of its block; or the
/// diagnostics, at the diagram's places, of what it refuses.
pub fn expand(variant: &Variant, rows: &Rows, facts: &Facts) -> Result<Expanded, Vec<Diagnostic>> {
    expand_leaving_out(variant, rows, facts, &BTreeSet::new())
}

/// What step 2f draws, which [`expand`] refuses until it does, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotYet {
    /// The statements but the orders and the gaps, which 2f draws.
    Statements,
    /// A join's `cuts`, or its wire's, rail's or strap's, which 2f draws.
    Cuts,
}

impl NotYet {
    /// Every kind, in the order of their steps.
    pub const ALL: [NotYet; 2] = [NotYet::Statements, NotYet::Cuts];

    /// Its word, as `stick_expand --leave-out` takes it.
    pub fn word(self) -> &'static str {
        match self {
            NotYet::Statements => "statements",
            NotYet::Cuts => "cuts",
        }
    }

    /// The kind of `word`, `None` for no kind's.
    pub fn of_word(word: &str) -> Option<NotYet> {
        NotYet::ALL.into_iter().find(|kind| kind.word() == word)
    }
}

/// The kinds of what step 2f draws that `variant` holds, which
/// [`expand`] refuses.
pub fn not_yet_held(variant: &Variant) -> BTreeSet<NotYet> {
    not_yet(variant).into_iter().map(|(kind, _)| kind).collect()
}

/// The graph that [`expand`] makes, with what `variant` holds of the kinds
/// of `leave_out` left out rather than refused: for tests alone, which say
/// what they leave out ([`not_yet_held`] gives what that is), as 2c's
/// harness draws the seven example diagrams through the lowering, `finish`,
/// DRC and LVS before 2f draws those kinds (proposals/stick_blocks.md,
/// "The harness"). The graph then leaves out what the diagram says, which
/// `expand` never does.
pub fn expand_leaving_out(
    variant: &Variant,
    rows: &Rows,
    facts: &Facts,
    leave_out: &BTreeSet<NotYet>,
) -> Result<Expanded, Vec<Diagnostic>> {
    let refused = not_yet(variant)
        .into_iter()
        .filter(|(kind, _)| !leave_out.contains(kind))
        .map(|(_, diagnostic)| diagnostic)
        .collect();
    let placed = Placed::new(rows);
    let lines = Lines::new(variant);
    let mut expander = Expander {
        variant,
        placed,
        lines,
        metals: &facts.pdk.metals,
        stations: BTreeMap::new(),
        made: BTreeSet::new(),
        vias: BTreeSet::new(),
        graph: Graph::default(),
        nodes: Vec::new(),
        segments: Vec::new(),
        accesses: Vec::new(),
        names: BTreeMap::new(),
        pins: BTreeSet::new(),
        columns_made: BTreeMap::new(),
        wires_made: BTreeMap::new(),
        orders: Vec::new(),
        objects: Vec::new(),
        on_metal: Vec::new(),
        points: BTreeMap::new(),
        correspondences: Vec::new(),
        paired: BTreeSet::new(),
        diagnostics: refused,
    };
    if !expander.diagnostics.is_empty() {
        return Err(expander.diagnostics);
    }
    expander.find_stations();
    if !expander.diagnostics.is_empty() {
        return Err(expander.diagnostics);
    }
    for entry in entries(variant) {
        match entry {
            Entry::Thing(id) => match &variant.thing(id).def {
                Def::Column(_) => expander.column(id),
                Def::Rail(_) => expander.rail(id),
                Def::Wire(_) => expander.wire(id),
                _ => {}
            },
            Entry::Strap(strap) => expander.strap(strap),
        }
    }
    if !expander.diagnostics.is_empty() {
        return Err(expander.diagnostics);
    }
    expander.orders();
    expander.correspond();
    expander.check_pinned(rows);
    expander.check_centroids(rows, facts);
    if !expander.diagnostics.is_empty() {
        expander
            .diagnostics
            .sort_by_key(|d| (d.range.start, d.range.end));
        return Err(expander.diagnostics);
    }
    let statements = expander.alike();
    let provenance = [
        expander.nodes,
        expander.segments,
        expander.accesses,
        expander.orders,
        expander.correspondences,
        expander.objects,
    ]
    .concat();
    Ok(Expanded {
        graph: MessageField::some(expander.graph),
        provenance,
        statements,
        ..Default::default()
    })
}

/// What the expansion expands, in the order of the text.
enum Entry<'v> {
    /// A column, a rail or a wire.
    Thing(Id),
    /// A frame's strap or the layout's.
    Strap(&'v Strap),
}

fn entries(variant: &Variant) -> Vec<Entry<'_>> {
    let mut found: Vec<(u32, Entry)> = Vec::new();
    for (i, thing) in variant.things.iter().enumerate() {
        if matches!(thing.def, Def::Column(_) | Def::Rail(_) | Def::Wire(_)) {
            found.push((thing.range.start, Entry::Thing(Id(i as u32))));
        }
    }
    for strap in all_straps(variant) {
        found.push((strap.range.start, Entry::Strap(strap)));
    }
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, entry)| entry).collect()
}

/// Every strap: each frame's, then the layout's.
fn all_straps(variant: &Variant) -> impl Iterator<Item = &Strap> {
    variant
        .frames
        .iter()
        .flat_map(|&f| variant.frame(f).straps.iter())
        .chain(&variant.straps)
}

/// What step 2f expands, which `expand` refuses until it does, each at its
/// place, with its kind.
fn not_yet(variant: &Variant) -> Vec<(NotYet, Diagnostic)> {
    let mut found = Vec::new();
    let mut refuse = |kind: NotYet, range: Span, what: &str, step: &str| {
        found.push((
            kind,
            Diagnostic::new(
                range,
                format!(
                    "the expansion doesn't draw {what} yet, which step {step} of \
                     proposals/stick_blocks.md adds"
                ),
            ),
        ));
    };
    let mut cuts = |range: Span, set: Option<stick_frontend::variant::Cuts>| {
        if set.is_some() {
            refuse(NotYet::Cuts, range, "a join's `cuts`", "2f");
        }
    };
    for thing in &variant.things {
        match &thing.def {
            Def::Wire(wire) => {
                for join in wire.joins.iter().flat_map(Item::joins) {
                    match join {
                        Join::Contacts(c) => cuts(c.range, c.cuts),
                        Join::Gate(g) => cuts(g.range, g.cuts),
                        Join::Via(_) | Join::End(_) => {}
                    }
                }
            }
            Def::Rail(rail) => {
                for join in &rail.joins {
                    if let RailJoin::Contacts(c) = join {
                        cuts(c.range, c.cuts);
                    }
                }
            }
            // Its own `cuts`, or its wire's, rail's or strap's.
            Def::Via(via) => cuts(thing.range, via.cuts),
            _ => {}
        }
    }
    for strap in all_straps(variant) {
        for join in strap.joins.iter().flat_map(Item::joins) {
            match join {
                StrapJoin::Contacts(c) => cuts(c.range, c.cuts),
                StrapJoin::Gate(g) => cuts(g.range, g.cuts),
                StrapJoin::Rail(_) | StrapJoin::Via(_) => {}
            }
        }
    }
    for statement in &variant.statements {
        match statement.kind {
            // The rows' declarations state the gaps (step 1), and the
            // graph's orders the orders ([`orders`]).
            StatementKind::LeastGap { .. }
            | StatementKind::ExactGap { .. }
            | StatementKind::LeftOf { .. }
            | StatementKind::Above { .. } => {}
            _ => refuse(NotYet::Statements, statement.range, "this statement", "2f"),
        }
    }
    found.sort_by_key(|(_, d)| (d.range.start, d.range.end));
    found
}

/// A contact, gate strap or terminal that a run or a strap takes.
struct Taken<'a> {
    /// The placed contact.
    contact: &'a Contact,
    /// Of a wire's transistor contact or gate strap, the side of its row
    /// that the wire's track stands on, which it escapes up or down to;
    /// `None` for a terminal, and for what a strap takes.
    side: Option<Side>,
    /// Whether it is a transistor's, whose pin's native area is `auto`.
    transistor: bool,
    /// Whether it is a source or drain contact, of a `contacts` join.
    sd: bool,
    /// The band, for the contacts of two rows that face each other.
    band: Id,
    /// The join's item and its place in the item, in its run.
    item: usize,
    part: usize,
    /// The join's call.
    range: Span,
    /// Its set in the diagram's words: "`pair`'s contacts of \"tail\"".
    set: String,
    /// Its set, as the symmetry statements' points name it.
    of: Of,
    net: String,
    gate: bool,
}

pub(crate) struct Expander<'a> {
    variant: &'a Variant,
    placed: Placed<'a>,
    lines: Lines,
    metals: &'a [String],
    /// Where each column joins a line, by the column and the line.
    stations: BTreeMap<(Id, Id), Station>,
    /// The stations whose nodes the graph holds.
    made: BTreeSet<String>,
    /// The names of the vias that the graph holds.
    vias: BTreeSet<String>,
    graph: Graph,
    /// The provenance of the nodes, the segments and the accesses, each in
    /// the graph's order.
    nodes: Vec<Origin>,
    segments: Vec<Origin>,
    accesses: Vec<Origin>,
    /// Every name made, with the place of what made it.
    names: BTreeMap<String, Span>,
    /// The rows' contacts whose pins the graph holds.
    pins: BTreeSet<String>,
    /// What each column made, which its orders name.
    columns_made: BTreeMap<Id, ColumnMade>,
    /// What each wire's run made, which its orders name.
    wires_made: BTreeMap<Id, run::Made>,
    /// The provenance of the orders, in the graph's order, and of the rows'
    /// objects that they name, in the order first named.
    orders: Vec<Origin>,
    objects: Vec<Origin>,
    /// Each run's and rail's layer and the nodes on its metal there: its
    /// stops and its landings.
    on_metal: Vec<(String, BTreeSet<String>)>,
    /// What the joins made of the points of the symmetry statements, but
    /// their columns' stations.
    points: BTreeMap<Point, symmetry::Made>,
    /// The provenance of the correspondences, in the graph's order.
    correspondences: Vec<Origin>,
    /// The symmetry statements, by their places, whose correspondences pair
    /// nodes, which hold the gaps that they keep each other's images.
    paired: BTreeSet<Span>,
    diagnostics: Vec<Diagnostic>,
}

/// What a column made: its nodes top to bottom, each with the line where
/// it joins the column, `None` for an edge's boundary; and its pieces, each
/// with the index in `chain` of its upper node, the lower one after it.
pub(crate) struct ColumnMade {
    chain: Vec<(String, Option<Id>)>,
    pieces: Vec<(String, usize)>,
}

fn origin(name: &str, range: Span, what: String) -> Origin {
    Origin {
        name: name.to_string(),
        start: range.start,
        end: range.end,
        what,
        ..Default::default()
    }
}

/// An edge's side of a boundary.
fn boundary_side(edge: Edge) -> graph_rust_proto::ledare::routing::boundary::Side {
    use graph_rust_proto::ledare::routing::boundary::Side as B;
    match edge {
        Edge::Top => B::TOP,
        Edge::Bottom => B::BOTTOM,
        Edge::Left => B::LEFT,
        Edge::Right => B::RIGHT,
    }
}

impl<'a> Expander<'a> {
    fn fail(&mut self, range: Span, text: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, text));
    }

    /// Takes `name` for what the text at `range` makes, or refuses it at
    /// both places where something has it already.
    fn claim(&mut self, name: &str, range: Span) -> bool {
        if let Some(&other) = self.names.get(name) {
            let message = format!(
                "the expansion names two things {name:?}, of this entry and another, which \
                 its rule of names doesn't tell apart"
            );
            self.fail(other, message.clone());
            self.fail(range, message);
            return false;
        }
        self.names.insert(name.to_string(), range);
        true
    }

    /// The label of `id`, or its word where it has none, which a band, a
    /// track, a rail and a column always have.
    fn label(&self, id: Id) -> String {
        let thing = self.variant.thing(id);
        thing
            .label
            .clone()
            .unwrap_or_else(|| thing.def.word().to_string())
    }

    /// `of` in a name: its band's label, and its half after it.
    fn of_name(&self, of: &Of) -> String {
        let band = self.label(of.band);
        match of.half {
            None => band,
            Some(Half::Left) => format!("{band}.left"),
            Some(Half::Right) => format!("{band}.right"),
        }
    }

    /// `of`'s set of `what` on `net`, in the diagram's words.
    fn set_words(&self, of: &Of, what: &str, net: &str) -> String {
        let band = self.variant.name(of.band);
        let half = match of.half {
            None => "",
            Some(Half::Left) => " in its left half",
            Some(Half::Right) => " in its right half",
        };
        format!("{band}'s {what} of {net:?}{half}")
    }

    /// The name of wire `id`: its label, or its track's and its net, and
    /// its first join where its track holds two wires of its net.
    fn wire_name(&self, id: Id) -> String {
        let variant = self.variant;
        if let Some(label) = &variant.thing(id).label {
            return label.clone();
        }
        let wire = variant.wire(id);
        let track = variant.track(wire.track);
        let base = format!("{}.{}", self.label(wire.track), wire.net);
        let shared = track
            .wires
            .iter()
            .filter(|&&w| variant.wire(w).net == wire.net)
            .count()
            > 1;
        let first = wire.joins.first().and_then(|item| item.joins().first());
        match first {
            Some(join) if shared => format!("{base}.{}", self.join_name(join)),
            _ => base,
        }
    }

    /// A column's join in a name: its via's label, else the column's.
    fn via_name(&self, via: Id) -> String {
        match &self.variant.thing(via).label {
            Some(label) => label.clone(),
            None => self.label(self.variant.via(via).column),
        }
    }

    /// A join in a wire's name.
    fn join_name(&self, join: &Join) -> String {
        match join {
            Join::Via(via) => self.via_name(*via),
            Join::Contacts(contacts) => self.of_name(&contacts.of),
            Join::Gate(gate) => format!("{}.gate", self.of_name(&gate.of)),
            Join::End(_) => "end".to_string(),
        }
    }

    /// A join in a strap's name.
    fn strap_join_name(&self, join: &StrapJoin) -> String {
        match join {
            StrapJoin::Rail(rail) => self.label(*rail),
            StrapJoin::Via(via) => self.via_name(*via),
            StrapJoin::Contacts(contacts) => self.of_name(&contacts.of),
            StrapJoin::Gate(gate) => format!("{}.gate", self.of_name(&gate.of)),
        }
    }

    /// A strap's name: its net and its first and last joins, or its one
    /// join.
    fn strap_name(&self, strap: &Strap) -> String {
        let joins: Vec<&StrapJoin> = strap.joins.iter().flat_map(Item::joins).collect();
        let first = joins.first().map(|j| self.strap_join_name(j));
        let last = joins.last().map(|j| self.strap_join_name(j));
        match (first, last) {
            (Some(first), Some(last)) if first != last => {
                format!("strap.{}.{first}-{last}", strap.net)
            }
            (Some(first), _) => format!("strap.{}.{first}", strap.net),
            _ => format!("strap.{}", strap.net),
        }
    }

    /// The index of `layer` among the metals, bottom up.
    fn metal(&self, layer: &str) -> Option<usize> {
        self.metals.iter().position(|m| m == layer)
    }

    /// The placed row of band `band`, a row of resistors' for its body, or
    /// a diagnostic at `range`.
    fn row(&mut self, band: Id, range: Span) -> Option<&'a Row> {
        let band = self.lines.band(band);
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        let found = self.placed.row(&name);
        if found.is_none() {
            let message = format!(
                "{} isn't among the placed rows that the expansion was given",
                self.variant.name(band)
            );
            self.fail(range, message);
        }
        found
    }

    /// The placed rail of rail `rail`, a tap row's or a row of resistors'
    /// body's, or a diagnostic at `range`.
    fn rail_contact(&mut self, rail: Id, range: Span) -> Option<&'a Contact> {
        let row = self.row(rail, range)?;
        let found = row.rail.as_option();
        if found.is_none() {
            let message = format!(
                "{} is placed with no rail",
                self.variant.name(self.lines.band(rail))
            );
            self.fail(range, message);
        }
        found
    }

    /// What a `contacts` or `gate` join of a run or a strap takes, left to
    /// right as placed; refused where it takes nothing as placed. Where
    /// `track` is a wire's, a transistor's contacts and gate straps escape
    /// to it, on the side of their row that it stands on.
    #[allow(clippy::too_many_arguments)]
    fn take(
        &mut self,
        track: Option<Id>,
        of: &Of,
        net: &str,
        gate: bool,
        range: Span,
        item: usize,
        part: usize,
    ) -> Vec<Taken<'a>> {
        let variant = self.variant;
        let passive = matches!(
            variant.thing(of.band).def,
            Def::Resistors(_) | Def::Capacitors(_)
        );
        let (kind, what) = match (passive, gate) {
            (true, _) => (Kind::TERMINAL, "terminals"),
            (false, false) => (Kind::SD, "contacts"),
            (false, true) => (Kind::GATE, "gate straps"),
        };
        let set = self.set_words(of, what, net);
        let side = match track {
            Some(track) if !passive => {
                let at = |id: Id| self.lines.at.get(&id).copied();
                match (at(track), at(of.band)) {
                    (Some((tf, t)), Some((bf, b))) if tf == bf => {
                        Some(if t < b { Side::Up } else { Side::Down })
                    }
                    _ => {
                        self.fail(
                            range,
                            format!(
                                "{} stands in another frame than the wire's track, {}",
                                variant.name(of.band),
                                variant.name(track)
                            ),
                        );
                        return Vec::new();
                    }
                }
            }
            _ => None,
        };
        let Some(row) = self.row(of.band, range) else {
            return Vec::new();
        };
        let contacts = self.placed.select(row, kind, net, of.half);
        if contacts.is_empty() {
            self.fail(range, format!("{set} are none as the rows are placed"));
            return Vec::new();
        }
        contacts
            .into_iter()
            .map(|contact| Taken {
                contact,
                side,
                transistor: !passive,
                sd: kind == Kind::SD,
                band: of.band,
                item,
                part,
                range,
                set: set.clone(),
                of: *of,
                net: net.to_string(),
                gate,
            })
            .collect()
    }

    fn node(&mut self, kind: node::Kind, name: &str, range: Span, what: String) {
        if matches!(kind, node::Kind::Via(_)) {
            self.vias.insert(name.to_string());
        }
        self.graph.nodes.push(Node {
            kind: Some(kind),
            ..Default::default()
        });
        self.nodes.push(origin(name, range, what));
    }

    #[allow(clippy::too_many_arguments)]
    fn segment(
        &mut self,
        name: &str,
        layer: &str,
        start: &str,
        end: &str,
        direction: segment::Direction,
        continues: bool,
        range: Span,
        what: String,
    ) {
        self.graph.segments.push(Segment {
            name: name.to_string(),
            layer: layer.to_string(),
            start: start.to_string(),
            end: end.to_string(),
            direction: EnumValue::from(direction),
            continues,
            ..Default::default()
        });
        self.segments.push(origin(name, range, what));
    }

    /// The pin of `contact`, once in the graph, with the native area of a
    /// transistor's contact, `auto`, as a bundle's, or else `off`.
    fn contact_pin(&mut self, contact: &Contact, transistor: bool, range: Span, set: &str) {
        let name = &contact.name;
        if !self.pins.insert(name.clone()) {
            return;
        }
        if !self.claim(name, range) {
            return;
        }
        let area = if transistor {
            pin::NativeArea::AUTO
        } else {
            pin::NativeArea::OFF
        };
        let kind = node::Kind::Pin(Box::new(Pin {
            name: name.clone(),
            source: name.clone(),
            native_area: EnumValue::from(area),
            ..Default::default()
        }));
        self.node(kind, name, range, format!("one of {set}"));
    }

    /// The pin of `taken`'s contact, once in the graph.
    fn pin(&mut self, taken: &Taken) {
        self.contact_pin(taken.contact, taken.transistor, taken.range, &taken.set);
    }

    /// A pin named `name` on the rows' `source`, a rail, whose native area
    /// is off, as `Design.pin`'s default.
    fn rail_pin(&mut self, name: &str, source: &str, range: Span, what: String) -> bool {
        if !self.claim(name, range) {
            return false;
        }
        let kind = node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: source.to_string(),
            native_area: EnumValue::from(pin::NativeArea::OFF),
            ..Default::default()
        }));
        self.node(kind, name, range, what);
        true
    }

    fn via(&mut self, name: &str, bottom: &str, top: &str, at: Option<&str>) -> node::Kind {
        node::Kind::Via(Box::new(Via {
            name: name.to_string(),
            bottom: bottom.to_string(),
            top: top.to_string(),
            at: at.map(String::from),
            ..Default::default()
        }))
    }

    /// A boundary named `name` on `layer` at `edge`.
    fn boundary(&mut self, name: &str, layer: &str, edge: Edge, range: Span, what: String) -> bool {
        if !self.claim(name, range) {
            return false;
        }
        let kind = node::Kind::Boundary(Box::new(graph_rust_proto::ledare::routing::Boundary {
            name: name.to_string(),
            layer: layer.to_string(),
            side: EnumValue::from(boundary_side(edge)),
            ..Default::default()
        }));
        self.node(kind, name, range, what);
        true
    }

    /// Makes `at`, a segment or a pin, a pin of port `net`; with `run`, the
    /// whole straight run that the segment is in.
    fn export(&mut self, net: &str, at: &str, run: bool) {
        self.graph.exports.push(Export {
            net: net.to_string(),
            segment: at.to_string(),
            run,
            ..Default::default()
        });
    }
}

#[cfg(test)]
#[path = "expand_tests.rs"]
mod tests;
