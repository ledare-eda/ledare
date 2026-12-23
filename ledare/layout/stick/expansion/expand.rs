// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A stick diagram's variant on its placed rows, as the routing IR's graph
//! with each name's provenance (proposals/done/stick_blocks.md, "Step 2 in
//! detail"): [`expand`].
//!
//! It makes, of each column, rail, wire and strap, in the order of the
//! text:
//!
//! - of a wire, its run on its track ([`run`]): of each contact that a
//!   `contacts` join takes, an access as a collector's (`Design.collect`),
//!   the contact's pin, a via up to the wire's layer and the escape to it,
//!   on the side of the row that the track stands on; of each gate strap
//!   that a `gate` join takes, the same, as `Design.access` makes it; but
//!   of two rows' joins that face each other, each the other's nearest
//!   across, a construction of the catalogue's ([`opposing`]), a site of
//!   the graph whose alternatives the lowering chooses among, or beyond
//!   the family's envelope its fallback, a via each; of each foot of a
//!   row of capacitor units, which a wire of a track in its channel takes,
//!   its pin, a stub on its metal to a via onto the wire's layer beyond the
//!   row's bound, the run's stop there, and an order of the two that holds
//!   the via there ([`feet`]), but of two rows' feet that face each other
//!   apart, or that a trigger opens, a construction of the catalogue's
//!   `facing_feet_on_track` within its envelope; of
//!   each terminal of a passive row of a neighbouring frame, and each pin of
//!   a row of cells, its pin, on the run where the wire is on its metal,
//!   else under a via up from it, never down; of a cell's rail pin on the
//!   wire's own metal, the rail continued from its ends (`continues`), each
//!   piece of the run on either side of it continuing it, as far as the
//!   run's end, the next rail pin or a pin on the run's metal that it
//!   doesn't continue; of
//!   each column that it lists, the via or junction where the column joins
//!   it; of a `free_end`, a junction that reaches toward its images; and of
//!   each edge in its `to`, a boundary. Its run is a segment between each
//!   two of those that stand next to each other: a column where the text
//!   writes it, and the contacts between the columns as the rows place
//!   them. A column in an `among` with contacts or gate straps lands on the
//!   run between the vias of the first and the last of them that stand
//!   where the text puts the column against the joins outside its `among`
//!   (`Via.on`; [`among`]), as `Design.land` lands one, and a column
//!   `centred_on` them rises from the
//!   middle one, or lands between the middle two, as a collector's spine;
//! - of a column ([`joins`]), its segments between the vias and junctions
//!   where things join it, top to bottom, and on to the edges in its `to`:
//!   within a frame in the order of its lines, and between two frames, whose
//!   heights the text doesn't relate, in the order that a `top_to_bottom` of
//!   two of its joins states, without which it is refused; and where it
//!   stands on a cell's rail pin that stands upright on its own metal, with
//!   no run's piece there, the rail continued from its ends (`continues`),
//!   each piece above and below it continuing it, as a wire's run continues
//!   one that lies across ([`upright`], made once the runs are);
//! - of a rail, each contact that it takes strapped on metal 1 to it, each
//!   column within its ends landed on it by a via at its pin, and each
//!   column beyond an end reached by its metal 1 taken on from that end
//!   (`continues`), on to the cell's edge where its `to` says;
//! - of a strap, its pieces: between things side by side one run, as a
//!   wire's, which lands on a rail's metal by a via, held at the rail's end
//!   on the side where its other joins stand by a within of the rail's
//!   object (graph.proto's `Within`); between things one
//!   above the other one piece for each contact and the one that faces it;
//!   and of a diode, each contact joined on metal 1 to the gate strap beside
//!   it, or to a joint, on one bus;
//! - of each port of `interface(...)`, the export of what it names
//!   ([`interface`]);
//! - of each symmetry statement ([`symmetry`]), its correspondence, its
//!   pairs the front end's images of its points taken to the nodes made of
//!   them, and of each set of gaps between rows that the statements keep
//!   each other's images, a statement that holds them equal (`Alike`); and
//!   it refuses a matched group whose centroids the gaps that the lowering
//!   derives could move apart;
//! - and then the orders that the text binds and that its ordered lists
//!   state ([`orders`]), as the graph's orders between what the rest
//!   made and the rows' bounds, rails and contacts' supports, each labelled
//!   by the statement that states it or would, and of each column written
//!   within a band's ends whose height it reaches, a within (graph.proto's
//!   `Within`) that holds it within the row's bound, labelled by the ends
//!   and the column as `columns` writes them;
//! - and of the other statements ([`written`]), the graph's spacings,
//!   widths and same metals, each named by its text; the layout's
//!   statements, which the caller states, but those that the rows draw by,
//!   which come with the rows' declarations
//!   ([`crate::statements::rows_statements`]); the cell's abutting edges
//!   and its pins' places; and the statements of the vias' cuts that the
//!   joins state, by the vias' names.
//!
//! Every name comes from the diagram's labels and words, never from a count
//! (decisions/routing.md, "The expansion names what it makes of the
//! graph and the statements from the diagram's labels, ..."):
//!
//! | What | Named | For instance |
//! | -- | -- | -- |
//! | A wire with a label | its label | `bias_wire` |
//! | A wire without one | its track and its net, and where the track holds two wires of the net, its first join | `t_tail.tail`, `t_vdd.vdd.input.left.gate` |
//! | A join, in a wire's or a strap's name | a column by its label, or its via's; a rail by its label; `contacts(of)` by its `of`; `gate(of)` by its `of` and `gate`; `of` by its band's label, and a half after it | `pair`, `pair.left.gate` |
//! | A strap | `strap.`, its net, and its first and last joins, `-` between them, or its one join | `strap.vss.tap3-vss`, `strap.top1.chain` |
//! | Where a column joins a line: a via, a junction or a landing | the via's label, or the column, `@`, and the track, rail or strap there | `tail_col@t_tail`, `vss@strap.vss.tap3-vss` |
//! | What a join makes of one contact, gate strap or terminal | the wire or strap, `/`, the rows' name of the contact: its access so, its via and its escape after it, a foot's stub | `t_tail.tail/pair.tail.sd.4`, `.via`, `.escape`, `.stub` |
//! | The construction of two rows' gate straps, contacts or capacitor units' feet that face each other ([`opposing`]) | the wire, `/`, the rows' names of the upper and the lower strap, contact or foot, `-` between them; its via slots with `.upper_via` and `.lower_via`, an alternative's items with the alternative and the catalogue's id, a fallback's with the id, a via bound to a slot the slot | `t.g/upper.g.gate.0-lower.g.gate.0`, `.upper_via`, `.aligned.v`, `.eu` |
//! | A wire's free end where a construction's vias stand beyond its stops | the wire, `.`, its side | `t.g.left` |
//! | The construction of a strap's landing on a rail's end over the rail's metal taken on ([`rail_end`]) | the landing's via, `.run_on`; each column's via slot its station with `.station_via`; an alternative's items with the alternative, the column's label and the catalogue's id; a junction of the strap's run between two columns `.between.` and its place | `strap.vss.g1-g2/g2.run_on`, `v@g2.station_via`, `.on_strap.v.u`, `.between.0` |
//! | A rail's strap to a contact | the rail, `/`, the contact: its pin on the rail so, its strap with `.strap` after it | `ground/tail.vss.sd.1.strap` |
//! | A diode's joint, beside a contact | the strap, `/`, the contact, `.joint` | `strap.x.load-load.gate/load.x.sd.2.joint` |
//! | A free end, an edge, a rail's end | the wire, column or rail, `.`, its side or edge; a rail's end with `_end` | `outn.top`, `t_in.inn.right`, `ground.left_end` |
//! | A via or pin where a strap lands on a rail | the strap, `/`, the rail; its pin with `.pin` | `strap.vss.tap3-vss/tap3.pin` |
//! | A pin at an end of a cell's rail pin that a wire, a strap or a column continues | the wire, strap or column, `/`, the rows' name of the contact, `.left_end` or `.right_end`, or of an upright one `.top_end` or `.bottom_end` | `t_vss.vss/stages.X1.vss.left_end`, `up/stages.X2.vss.top_end` |
//! | A piece | its wire, column, rail or strap, `/`, the parts of its two nodes, `-` between them, in its direction: a contact by its rows' name, a continued rail pin's end by its rows' name and `.left_end`, `.right_end`, `.top_end` or `.bottom_end`, a column's join by the column on a run and by the line on a column, an end by its side | `t_tail.tail/pair.tail.sd.1-tail_col`, `tail_col/t_tail-top`, `t_vss.vss/stages.X1.vss.left_end-left`, `up/stages.X2.vss.bottom_end-bottom` |
//! | A within, of a strap's landing at its rail's end | its label, the end in the diagram's words, `/`, and its via | `right_end(ground)/strap.vss.ground-ground2/ground` |
//! | A within, of a column written within a band's ends | its label, the band's ends and the column as `columns` writes them, `/`, and its run's piece, or its join, a via or a junction, where it has none | `left_end(tail), tail_col, right_end(tail)/tail_col/t_tail-top` |
//! | An order | its label, the statement that states it or would, as `print` writes it, and of a list of three things or more the two of them that it orders before it, `/`, and its two items | `left_to_right(a, b)/a/t-top/b/t-top`, `top_to_bottom(pair, t_tail)/row.pair/t_tail.tail/...` |
//! | A correspondence | its statement's text as `print` writes it, without its `when`, after its frame's name and `.` where the layout has several frames | `mirror_x(nets = {net("inp"): net("inn")}, columns = {inp_col: inn_col})` |
//! | A spacing, a width, the same metal | its statement's text as `print` writes it | `spacing([net("clk")], [net("tail")], times = 3)` |
//!
//! A pin keeps the rows' name of its contact, which a later join that takes
//! the contact shares. A name that two things would share is refused at
//! both their places.
//!
//! It refuses only what needs the placed rows to see, a column written
//! between two bands' ends that the rows place the other way among them:
//! what it can't draw that the text alone shows, `resolve` refuses
//! (stick_format.md, "Each variant checks", "Drawing").

use std::collections::{BTreeMap, BTreeSet};

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{
    AuthoredInterface, ColumnIndex, Expanded, FrameIndex, Freed, Origin, TrackIndex, WireIndex,
};
use graph_rust_proto::ledare::routing::{
    Export, Graph, Node, Pin, Segment, Via, node, pin, segment,
};
use lowering_rust_proto::ledare::lowering::BoundLine;
use physical_interface_rust_proto::ledare::Axis;
use placed_rust_proto::ledare::rows::{Contact, Row, Rows, contact::Kind, object::Role};
use stick_frontend::variant::{
    AlignedRails, ColumnsEntry, ContactSet, Contacts, Def, Edge, Half, Id, Item, Join, Landing, Of,
    Part, PinFilter, Point, Side, Strap, StrapJoin, Variant,
};
use stick_frontend::{Diagnostic, Facts, Span};

use crate::contacts::{self, Placed};
use crate::lines::Lines;

#[path = "among.rs"]
mod among;
#[path = "classes.rs"]
mod classes;
#[path = "feet.rs"]
mod feet;
#[path = "interface.rs"]
mod interface;
#[path = "joins.rs"]
mod joins;
#[path = "left_to_right_conflicts.rs"]
mod left_to_right_conflicts;
#[path = "opposing.rs"]
mod opposing;
#[path = "orders.rs"]
mod orders;
#[path = "rail_end.rs"]
mod rail_end;
#[path = "run.rs"]
mod run;
#[path = "stations.rs"]
mod stations;
#[path = "stepped.rs"]
mod stepped;
#[path = "symmetry.rs"]
mod symmetry;
#[path = "upright.rs"]
mod upright;
#[path = "written.rs"]
mod written;
#[path = "x_equalities.rs"]
mod x_equalities;

use stations::Station;

/// Why a set or a part of one takes no contacts as placed.
enum Untaken {
    /// Its row isn't placed, which a diagnostic says.
    Unplaced,
    /// The rows place none of the set, which the words name.
    None(String),
    /// The rows draw the set's net's region without a contact, as the
    /// words, the region's refusal, say.
    Uncontacted(String),
    /// A part takes more than it is given, how many, of the set that the
    /// words name.
    Part(Part, usize, String),
}

/// The graph that `variant` makes on `rows`, the rows as the rows'
/// placement places step 1's declarations of it, before any lowering
/// widens a gap, with `facts`, what its checks read of its block, and the
/// statements, the abutting edges, the pins' places and the layers left
/// open that its caller states on the layout; or the diagnostics, at the diagram's places, of
/// what it refuses.
pub fn expand(variant: &Variant, rows: &Rows, facts: &Facts) -> Result<Expanded, Vec<Diagnostic>> {
    expand_freeing(variant, rows, facts, &Free::Nothing)
}

/// Which tracks a search frees of their orders against each other: the
/// search's own mode of the expansion, which no build, nor the harness's
/// draw, nor the framework's entry takes (decisions/routing.md,
/// "The expansion's freeing is the search's own mode, ...").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Free {
    /// None: every two tracks of a frame keep their written order, as a
    /// build draws them.
    Nothing,
    /// The tracks of these labels: of each two of them, the orders that the
    /// written order binds are left out, the lowering choosing theirs.
    Tracks(BTreeSet<String>),
    /// Every track.
    All,
}

impl Free {
    /// Whether the track labelled `label` is freed.
    pub fn frees(&self, label: &str) -> bool {
        match self {
            Free::Nothing => false,
            Free::Tracks(labels) => labels.contains(label),
            Free::All => true,
        }
    }
}

/// [`expand`], with the orders between each two tracks that `free` frees
/// left out (`Bound::Tracks`), and the freed tracks recorded in the
/// `Expanded` (`freed`), so that what draws from it is never taken for a
/// build's. Every other order stays: of the tracks against the bands, the
/// straps and the columns, and of the diagram's own ordered lists.
/// A label of `free` that no track of the variant has is refused.
pub fn expand_freeing(
    variant: &Variant,
    rows: &Rows,
    facts: &Facts,
    free: &Free,
) -> Result<Expanded, Vec<Diagnostic>> {
    if let Free::Tracks(labels) = free {
        let tracks: BTreeSet<&str> = variant
            .things
            .iter()
            .filter(|t| matches!(t.def, Def::Track(_)))
            .filter_map(|t| t.label.as_deref())
            .collect();
        let unknown: Vec<Diagnostic> = labels
            .iter()
            .filter(|l| !tracks.contains(l.as_str()))
            .map(|l| {
                Diagnostic::new(
                    Span::default(),
                    format!("`{l}`, which the search frees, labels no track of this variant"),
                )
            })
            .collect();
        if !unknown.is_empty() {
            return Err(unknown);
        }
    }
    // Each pass opens the aligned pairs that the last one found a
    // symmetry partner of, or keeps those plain that it found none for
    // (opposing.rs, `Aligned`): each set only grows, so the passes end.
    let mut aligned = opposing::Aligned::default();
    loop {
        match expand_pass(variant, rows, facts, free, &aligned) {
            Pass::Done(result) => return *result,
            Pass::Again(more) => aligned.extend(more),
        }
    }
}

/// What a pass of the expansion ends in: its result, or the aligned pairs
/// that another pass opens or keeps plain.
enum Pass {
    Done(Box<Result<Expanded, Vec<Diagnostic>>>),
    Again(opposing::Aligned),
}

/// One pass of [`expand_freeing`], the aligned pairs that `aligned` names
/// opened or kept plain.
fn expand_pass(
    variant: &Variant,
    rows: &Rows,
    facts: &Facts,
    free: &Free,
    aligned: &opposing::Aligned,
) -> Pass {
    let placed = Placed::new(rows);
    let lines = Lines::new(variant);
    let aligned_groups = variant.aligned_rail_groups();
    let mut aligned_rails = BTreeMap::new();
    for (gi, g) in aligned_groups.iter().enumerate() {
        for &r in &g.rails {
            aligned_rails.insert(r, gi);
        }
    }
    let mut expander = Expander {
        variant,
        placed,
        lines,
        aligned_groups,
        aligned_rails,
        metals: &facts.pdk.metals,
        pads: &facts.pdk.pads,
        pdk: &facts.pdk,
        facts,
        rail_landings: Vec::new(),
        rail_beyond: BTreeMap::new(),
        opposing: Vec::new(),
        site_links: Vec::new(),
        aligned,
        aligned_more: opposing::Aligned::default(),
        aligned_plain: BTreeMap::new(),
        stepped: Vec::new(),
        stepped_plain: BTreeMap::new(),
        escaping: None,
        site_provenance: Vec::new(),
        constructions_made: Vec::new(),
        stations: BTreeMap::new(),
        made: BTreeSet::new(),
        vias: BTreeSet::new(),
        graph: Graph::default(),
        nodes: Vec::new(),
        segments: Vec::new(),
        accesses: Vec::new(),
        names: BTreeMap::new(),
        pins: BTreeSet::new(),
        pin_nodes: BTreeMap::new(),
        flush: Vec::new(),
        flush_stations: BTreeMap::new(),
        rail_ends: BTreeMap::new(),
        continued_segments: BTreeSet::new(),
        columns_made: BTreeMap::new(),
        wires_made: BTreeMap::new(),
        rails_made: BTreeMap::new(),
        straps_made: Vec::new(),
        labelled_straps: BTreeMap::new(),
        feet: Vec::new(),
        orders: Vec::new(),
        on_metal: Vec::new(),
        open_ends: Vec::new(),
        landings: Vec::new(),
        points: BTreeMap::new(),
        correspondences: Vec::new(),
        paired: BTreeSet::new(),
        idle: Vec::new(),
        join_vias: BTreeMap::new(),
        join_heads: BTreeMap::new(),
        statement_origins: Vec::new(),
        withins: Vec::new(),
        distances: Vec::new(),
        unpaired: Vec::new(),
        cell_pin_pairs: Vec::new(),
        authored_interface: None,
        bound_lines: Vec::new(),
        free,
        diagnostics: Vec::new(),
    };
    expander.validate_checked_pin_regions(rows);
    if !expander.diagnostics.is_empty() {
        return Pass::Done(Box::new(Err(expander.diagnostics)));
    }
    expander.find_stations();
    if !expander.diagnostics.is_empty() {
        return Pass::Done(Box::new(Err(expander.diagnostics)));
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
    let upright = expander.upright_stands();
    expander.continue_upright(upright);
    if !expander.diagnostics.is_empty() {
        return Pass::Done(Box::new(Err(expander.diagnostics)));
    }
    expander.orders();
    expander.feet_orders();
    expander.distances();
    let pin_table = expander.symmetry_pin_table(rows);
    expander.correspond(&pin_table);
    expander.check_x_equalities();
    expander.check_pinned(rows);
    expander.check_image_heights(rows);
    expander.check_centroids(rows, facts);
    // The statements that pair no node are refused once exported child pins
    // are listed too, and with any other refusal of the statements, all sorted
    // by place.
    let refused = !expander.diagnostics.is_empty();
    let mut written = expander.written();
    expander.expand_authored_interface(rows, &mut written.abut);
    expander.check_shield_grounding(facts);
    if !refused && !expander.diagnostics.is_empty() {
        return Pass::Done(Box::new(Err(expander.diagnostics)));
    }
    // The pairs' constructions, once every statement that may name their
    // vias is written (opposing.rs).
    // The stepped via stacks first, as the pairs' constructions take the
    // links that both read (stepped.rs).
    expander.stepped_constructions(&written.statements);
    expander.constructions(&written.statements);
    if !expander.aligned_more.is_empty() {
        return Pass::Again(expander.aligned_more);
    }
    // The feet's stubs held to the graph's rule once the constructions of
    // facing feet are sites or fallbacks, each alternative's stubs read on
    // it (feet.rs).
    expander.hold_feet();
    // The landings on rails' ends over the rails' metal taken on, once
    // every statement that may name their columns' vias is written
    // (rail_end.rs).
    expander.rail_end_sites(&mut written.statements);
    expander.unpaired_exported(&pin_table);
    expander.refuse_idle();
    if !expander.diagnostics.is_empty() {
        expander
            .diagnostics
            .sort_by_key(|d| (d.range.start, d.range.end));
        return Pass::Done(Box::new(Err(expander.diagnostics)));
    }
    written.statements.extend(expander.alike());
    let frame_fills = expander.frame_fills();
    let top_to_bottom_axes = expander.top_to_bottom_axes();
    let frames = expander.index();
    let objects = expander.row_objects(rows);
    let ordered_lists = expander.written_lists();
    let provenance = [
        expander.nodes,
        expander.segments,
        expander.accesses,
        expander.orders,
        expander.correspondences,
        expander.statement_origins,
        expander.withins,
        expander.distances,
        expander.site_provenance,
        objects,
    ]
    .concat();
    Pass::Done(Box::new(Ok(Expanded {
        graph: MessageField::some(expander.graph),
        provenance,
        statements: written.statements,
        abut: written.abut,
        frames,
        top_to_bottom: symmetry::top_to_bottom(variant),
        frame_fills,
        top_to_bottom_axes,
        meets: written.meets,
        fill_exclusions: written.fill_exclusions,
        unpaired: expander.unpaired,
        constructions: expander.constructions_made,
        cell_pin_pairs: expander.cell_pin_pairs,
        authored_interface: expander
            .authored_interface
            .map_or_else(MessageField::none, MessageField::some),
        bound_lines: expander.bound_lines,
        ordered_lists,
        freed: match free {
            Free::Nothing => MessageField::none(),
            Free::Tracks(labels) => MessageField::some(Freed {
                tracks: labels.iter().cloned().collect(),
                ..Default::default()
            }),
            Free::All => MessageField::some(Freed {
                all: true,
                ..Default::default()
            }),
        },
        ..Default::default()
    })))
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

/// A contact, gate strap or terminal that a run or a strap takes.
struct Taken<'a> {
    /// The placed contact.
    contact: &'a Contact,
    /// Of a wire's transistor contact or gate strap, the side of its row
    /// that the wire's track stands on, which it escapes up or down to;
    /// `None` for a terminal, a cell's pin, and what a strap takes.
    side: Option<Side>,
    /// Whether it is a transistor's, whose pin's native area is `auto`.
    transistor: bool,
    /// Whether it is a source or drain contact, of a `contacts` join.
    sd: bool,
    /// Of a row of capacitor units' foot, which a wire takes from a track
    /// in its channel, the side that the row's legs leave from: the run
    /// leaves it by a stub on its metal to a via beyond the row's bound
    /// ([`Expander::foot`]); `None` for anything else.
    foot: Option<Side>,
    /// The band, for the contacts of two rows that face each other.
    band: Id,
    /// The join's item and its place in the item, in its run.
    item: usize,
    part: usize,
    /// The join's call.
    range: Span,
    /// Where the join's set is written in the run: the place of the first
    /// join that takes the set, or a part of it, which the set's point of
    /// the symmetry statements holds for every part of it in the run.
    key: Span,
    /// Whether the join narrowed pins with `only`/`without`.
    filtered: bool,
    /// Its set in the diagram's words: "`pair`'s contacts of \"tail\"".
    set: String,
    /// Its set, as the symmetry statements' points name it.
    of: Of,
    net: String,
    gate: bool,
    /// True when the join explicitly requested `continues = True`.
    continues: bool,
}

/// Human-readable target description of `contact` for duplicate/conflict diagnostics.
pub(super) fn contact_target(contact: &Contact) -> String {
    if !contact.device.is_empty() && !contact.terminal.is_empty() {
        if contact.pin_key.is_empty() {
            format!("`{}.{}`", contact.device, contact.terminal)
        } else {
            format!(
                "`pin(port(\"{}.{}\"), key = {:?})`",
                contact.device, contact.terminal, contact.pin_key
            )
        }
    } else {
        format!("contact `{}`", contact.name)
    }
}

/// Resolution when two joins on the same wire or strap select the same contact.
pub(super) enum DuplicateContact {
    /// Opposite halves share the contact with matching `continues` intent:
    /// deduplicate onto the earlier join.
    DeduplicateAxis,
    /// One join requests `continues = True` and the other does not on the same
    /// contact: reject regardless of join order.
    ConflictingContinues { span: Span, message: String },
    /// Overlapping filtered or checked-pin selections: reject.
    Overlapping { span: Span, message: String },
    /// Two unfiltered joins, other than both halves' in one group, take the
    /// contact: a run refuses it (`Expander::take_joins`), and a strap
    /// between rows keeps both (`Expander::strap_sets`).
    Repeated,
}

/// Classifies a repeated contact selection between an earlier join and `current`
/// on `owner` (wire or strap description), checking `continues` consistency
/// before deduplicating shared axis contacts.
#[allow(clippy::too_many_arguments)]
pub(super) fn classify_duplicate_contact(
    owner: &str,
    contact: &Contact,
    earlier_range: Span,
    earlier_set: &str,
    earlier_filtered: bool,
    earlier_checked: bool,
    earlier_continues: bool,
    current_range: Span,
    current_set: &str,
    current_filtered: bool,
    current_continues: bool,
    opposite_halves: bool,
) -> DuplicateContact {
    let target = contact_target(contact);
    if opposite_halves {
        if earlier_continues != current_continues {
            let (with_range, with_set, without_set) = if current_continues {
                (current_range, current_set, earlier_set)
            } else {
                (earlier_range, earlier_set, current_set)
            };
            return DuplicateContact::ConflictingContinues {
                span: with_range,
                message: format!(
                    "conflicting `continues` on {owner}: {with_set} requests `continues = True` \
                     on {target}, while {without_set} selects the same contact without \
                     `continues = True`"
                ),
            };
        }
        return DuplicateContact::DeduplicateAxis;
    }
    if current_filtered || earlier_filtered || contact.checked_pin || earlier_checked {
        return DuplicateContact::Overlapping {
            span: current_range,
            message: format!(
                "overlapping selections on {owner}: {target} is selected by both {earlier_set} \
                 and {current_set}"
            ),
        };
    }
    if earlier_continues != current_continues {
        let (with_range, with_set, without_set) = if current_continues {
            (current_range, current_set, earlier_set)
        } else {
            (earlier_range, earlier_set, current_set)
        };
        return DuplicateContact::ConflictingContinues {
            span: with_range,
            message: format!(
                "conflicting `continues` on {owner}: {with_set} requests `continues = True` on \
                 {target}, while {without_set} selects the same contact without `continues = True`"
            ),
        };
    }
    DuplicateContact::Repeated
}

/// Returns `(strip_rect, upright)` when `contact` is a checked child pin
/// offering at least one continuable end on its designated strip.
pub(super) fn checked_continuable_strip(
    contact: &Contact,
) -> Option<(cell_rust_proto::ledare::Rect, bool)> {
    if !contact.checked_pin || !contact.pin_mating_ends.iter().any(|e| e.continuable) {
        return None;
    }
    let rect = contact.pin_designated_rect.as_option()?;
    if rect.x0 >= rect.x1 || rect.y0 >= rect.y1 {
        return None;
    }
    let upright = match contact.pin_designated_orientation.as_known() {
        Some(Axis::AXIS_VERTICAL) => true,
        Some(Axis::AXIS_HORIZONTAL) => false,
        _ => return None,
    };
    Some((rect.clone(), upright))
}

/// Returns the geometric window of `taken`: for an explicit `continues = True`
/// request on a checked `continuable` pin, this is the offered designated
/// strip rather than the whole pin bounding box (so an orthogonal branch
/// extending out of the pin does not affect facing, ordering, or pairing).
fn taken_window(taken: &Taken) -> cell_rust_proto::ledare::Rect {
    if taken.continues
        && let Some((strip, _)) = checked_continuable_strip(taken.contact)
    {
        return strip;
    }
    crate::contacts::window(taken.contact)
}

pub(crate) struct Expander<'a> {
    /// The tracks whose orders against each other are left out.
    free: &'a Free,
    variant: &'a Variant,
    placed: Placed<'a>,
    lines: Lines,
    /// Groups of rails in different frames held at one height by `align_axes`
    /// or inter-frame rail straps (`Variant::aligned_rail_groups`).
    aligned_groups: Vec<AlignedRails>,
    /// Map from each aligned rail `Id` to its index in `aligned_groups`.
    aligned_rails: BTreeMap<Id, usize>,
    metals: &'a [String],
    /// Of each metal but the top one, the pad on it of a via from the metal
    /// above (`PdkLayers::pads`).
    pads: &'a BTreeMap<String, (i64, i64)>,
    /// The PDK's layers, whose least widths and spaces give the escapes'
    /// pitch, of which a construction's envelope is a multiple
    /// ([`opposing`]).
    pdk: &'a stick_frontend::PdkLayers,
    /// The block's facts, whose resistance-critical nets, matched groups and
    /// devices keep a contact's escape its own, never turned along the
    /// track to the other join's via ([`opposing`]).
    facts: &'a Facts,
    /// Each strap's landing on a rail's end, which may open as a site of
    /// the rail's end's construction ([`rail_end`]).
    rail_landings: Vec<rail_end::Landed>,
    /// What each rail took on beyond each of its ends, by the rail and the
    /// end ([`rail_end`]).
    rail_beyond: BTreeMap<(Id, Edge), rail_end::Beyond>,
    /// The runs' pairs of two rows' joins that face each other, which
    /// [`Expander::constructions`] makes sites or fallbacks once every
    /// statement is written ([`opposing`]).
    opposing: Vec<opposing::Opposing>,
    /// The points that the correspondences make each other's images, either
    /// a pair's join, which join the pairs' constructions into orbits.
    site_links: Vec<opposing::Link>,
    /// The aligned pairs that this pass opens as sites or keeps on one
    /// plain via whatever their triggers, by their constructions' names
    /// ([`opposing::Aligned`]).
    aligned: &'a opposing::Aligned,
    /// Those that another pass opens or keeps plain, as this one's
    /// constructions find them ([`Expander::constructions`]).
    aligned_more: opposing::Aligned,
    /// The shared via of each aligned pair that keeps it, by the via's
    /// name: its construction's name where it could open as a site
    /// (`run/pairs.rs`), else `None`.
    aligned_plain: BTreeMap<String, Option<String>>,
    /// The runs' joins that open as stepped via stacks, which
    /// [`Expander::stepped_constructions`] makes sites once every statement
    /// is written ([`stepped`]).
    stepped: Vec<stepped::Stepped>,
    /// The plain via of each join that could open as a stepped via stack
    /// but keeps its stacked via, by the via's name: its construction's
    /// name (`run/stacks.rs`).
    stepped_plain: BTreeMap<String, Option<String>>,
    /// The contacts and gate straps that the wires' joins take from rows of
    /// transistors, found once a run needs them ([`opposing::Escaping`]).
    escaping: Option<Vec<opposing::Escaping>>,
    /// The provenance of the sites' names, slots and items and of the
    /// fallbacks' items, in the order made.
    site_provenance: Vec<Origin>,
    /// The constructions' names, in the order made (`Expanded.constructions`).
    constructions_made: Vec<String>,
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
    /// The rows' contacts whose pins the graph holds by their names.
    pins: BTreeSet<String>,
    /// Each rows' contact that the graph holds a pin of, and that pin's
    /// node: its own name, or a column's station where the column stands on
    /// a cell's pin on its own metal ([`Expander::station_pin`]), which the
    /// centre's search names (`Correspondence.about`).
    pin_nodes: BTreeMap<String, String>,
    /// The columns that stand on a cell's pin on their own metal, of which
    /// [`Expander::upright_stands`] reads those on an upright rail pin.
    flush: Vec<run::Flush>,
    /// Each station that is a cell's pin, by the pin's contact.
    flush_stations: BTreeMap<String, String>,
    /// The pins at the ends of a cell's rail pin that stands upright, which
    /// a column continues, each with the rail pin's set in the diagram's
    /// words: a station there is renamed to one of them, which stands at
    /// the rail's end, not where the column's join is (upright.rs).
    rail_ends: BTreeMap<String, String>,
    /// Segment names emitted as rail or checked-strip continuations (whether
    /// via legacy `Segment.continues` or `Pin.continues`).
    continued_segments: BTreeSet<String>,
    /// What each column made, which its orders name.
    columns_made: BTreeMap<Id, ColumnMade>,
    /// What each wire's run made, which its orders name.
    wires_made: BTreeMap<Id, run::Made>,
    /// What each rail made, for `interface(...)` access resolution.
    rails_made: BTreeMap<Id, RailMade>,
    /// What each strap between things side by side made, which the
    /// tracks' orders name, in the order of the text.
    straps_made: Vec<StrapMade>,
    /// What each labelled strap made, keyed by its `Def::Strap` [`Id`].
    labelled_straps: BTreeMap<Id, StrapExpanded>,
    /// Each foot's via that a wire made, beyond its row's bound, which an
    /// order of its own holds there ([`Expander::foot`]).
    feet: Vec<feet::Made>,
    /// The provenance of the orders, in the graph's order. The rows'
    /// objects' is made once the graph is ([`Expander::row_objects`]).
    orders: Vec<Origin>,
    /// Each run's and rail's layer and the nodes on its metal there: its
    /// stops and its landings.
    on_metal: Vec<(String, BTreeSet<String>)>,
    /// The free ends of the runs that nothing holds, which the symmetry statements
    /// that pair what stands on a run pair with its image's
    /// ([`Expander::pair_open_ends`]).
    open_ends: Vec<run::OpenEnds>,
    /// Each two columns that land on one run where its pieces don't order them,
    /// which an order holds in the order of `columns`
    /// ([`Expander::landings_orders`]).
    landings: Vec<run::Landings>,
    /// What the joins made of the points of the symmetry statements, but
    /// their columns' stations.
    points: BTreeMap<Point, symmetry::Made>,
    /// The provenance of the correspondences, in the graph's order.
    correspondences: Vec<Origin>,
    /// The symmetry statements, by their places, whose correspondences pair
    /// nodes, which hold the gaps that they keep each other's images.
    paired: BTreeSet<Span>,
    /// The symmetry statements that pair no node and would hold nothing,
    /// each by its correspondence's name, its place and why, refused unless
    /// one lists a pin (`symmetry::Expander::refuse_idle`).
    idle: Vec<(String, Span, String)>,
    /// The vias that each join made, or shares, by its place, which its
    /// `cuts` names.
    join_vias: written::JoinVias,
    /// The heads that each gate join of a row of transistors takes, by the
    /// join's place, by their pins, which its `head_cuts` names.
    join_heads: written::JoinVias,
    /// The provenance of the spacings, widths and same metals, in the
    /// graph's order.
    statement_origins: Vec<Origin>,
    /// The provenance of the withins, in the graph's order.
    withins: Vec<Origin>,
    /// The provenance of the distances, in the graph's order.
    distances: Vec<Origin>,
    /// The rows of cells' pins that a symmetry statement gives no image,
    /// listed (`Expanded.unpaired`).
    unpaired: Vec<expansion_rust_proto::ledare::stick::UnpairedPin>,
    /// The rows of cells' pins that each symmetry statement pairs as mirror
    /// images, in the order of the statements (`Expanded.cell_pin_pairs`).
    cell_pin_pairs: Vec<expansion_rust_proto::ledare::stick::CellPinPairs>,
    /// Resolved authored physical interface (or local `line_at` checks) to
    /// forward to `draw`.
    authored_interface: Option<AuthoredInterface>,
    /// Lowering `BoundLine` constraints emitted from `line_at(...)`.
    bound_lines: Vec<BoundLine>,
    diagnostics: Vec<Diagnostic>,
}

/// Port and pin provenance attached to a via `Origin` for cut-choice suggestions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OriginPin {
    pub pin: String,
    pub pin_key: String,
    pub optional_pin: bool,
    pub port_default_pins: u32,
}

/// What a rail made: its row name, native rail contact, pins, edge segments,
/// and beyond-end pieces on each side.
pub(crate) struct RailMade {
    pub row_name: String,
    pub source_contact: String,
    pub pins: Vec<String>,
    pub edges: Vec<(Edge, String, bool)>,
    pub beyond_pieces: BTreeMap<Edge, Vec<(String, Option<Id>)>>,
    pub ends: BTreeMap<Edge, String>,
}

/// What a labelled strap expanded to, for `interface(...)` access and `midline`
/// resolution.
enum StrapExpanded {
    Beside {
        line: Id,
        made: Box<run::Made>,
    },
    Rows {
        /// `(piece_name, lower_contact_name, upper_contact_name)`.
        links: Vec<(String, String, String)>,
    },
    Diode {
        /// `(piece_name, node_name, node_name)`: a tree of the contacts'
        /// pieces and the bus, whose nodes are the contacts, the gate straps
        /// and the joints.
        links: Vec<(String, String, String)>,
    },
    LonePin {
        node: String,
    },
}

/// What a column made: its nodes top to bottom, each with the lines where
/// it joins the column (empty for an edge's boundary, more than one where
/// aligned rails in different frames share one station); and its pieces, each
/// with the index in `chain` of its upper node, the lower one after it.
pub(crate) struct ColumnMade {
    chain: Vec<(String, Vec<Id>)>,
    /// Each node's part of a piece's name, as `chain`.
    keys: Vec<String>,
    pieces: Vec<(String, usize)>,
    /// Its straight runs, top to bottom, each its pieces' indices, as the
    /// lowering finds them: all of its pieces, but where it continues a
    /// cell's rail pin that stands upright, which parts it ([`upright`]).
    runs: Vec<Vec<usize>>,
}

/// What a strap between things side by side made: its name, the bands on
/// whose lines it stands, the rails and the rows whose terminals it takes,
/// and its run.
pub(crate) struct StrapMade {
    name: String,
    bands: Vec<Id>,
    made: run::Made,
}

impl Expander<'_> {
    /// Each frame's tracks and columns, with the nodes that each made
    /// (`Expanded.frames`).
    fn index(&self) -> Vec<FrameIndex> {
        let variant = self.variant;
        variant
            .frames
            .iter()
            .map(|&f| {
                let frame = variant.frame(f);
                let mut lines = Vec::new();
                for &id in &frame.rows {
                    match &variant.thing(id).def {
                        Def::Row(row) => lines.extend(row.above.iter().chain(&row.below)),
                        Def::Cells(row) => lines.extend(row.above.iter().chain(&row.below)),
                        Def::Track(_) => lines.push(id),
                        _ => {}
                    }
                }
                // A row's `above` before it and its `below` after it, a
                // row of cells' too: the row itself is no track, so the two
                // lists stand together.
                let tracks = lines
                    .into_iter()
                    .map(|t| TrackIndex {
                        label: self.label(t),
                        wires: variant
                            .track(t)
                            .wires
                            .iter()
                            .map(|&w| {
                                let wire = variant.wire(w);
                                let range = variant.thing(w).range;
                                WireIndex {
                                    name: self.wire_name(w),
                                    start: range.start,
                                    end: range.end,
                                    net: wire.net.clone(),
                                    layer: wire.layer.clone(),
                                    stops: self
                                        .wires_made
                                        .get(&w)
                                        .map(|made| made.stops.clone())
                                        .unwrap_or_default(),
                                    ..Default::default()
                                }
                            })
                            .collect(),
                        ..Default::default()
                    })
                    .collect();
                let columns = frame
                    .columns
                    .iter()
                    .filter_map(|entry| match entry {
                        ColumnsEntry::Column(c) => Some(*c),
                        _ => None,
                    })
                    .map(|c| {
                        let column = variant.column(c);
                        let range = variant.thing(c).range;
                        ColumnIndex {
                            label: self.label(c),
                            net: column.net.clone(),
                            layer: column.layer.clone(),
                            nodes: self
                                .columns_made
                                .get(&c)
                                .map(|made| made.chain.iter().map(|(n, _)| n.clone()).collect())
                                .unwrap_or_default(),
                            start: range.start,
                            end: range.end,
                            ..Default::default()
                        }
                    })
                    .collect();
                let range = variant.thing(f).range;
                FrameIndex {
                    label: variant.thing(f).label.clone().unwrap_or_default(),
                    // As the declarations name it: among several frames
                    // alone, the layout's one frame having no name.
                    name: if variant.frames.len() > 1 {
                        self.frame_name(f)
                    } else {
                        String::new()
                    },
                    start: range.start,
                    end: range.end,
                    tracks,
                    columns,
                    ..Default::default()
                }
            })
            .collect()
    }

    /// The provenance of each object of `rows`, the rows placed, that the
    /// lowering may name, whatever names it: a band's bound, a tap's rail
    /// (a row of resistors' or of a diode's body's among them), a contact's support and a
    /// row's metal, each found by its row and its role (`Object.row`,
    /// `Object.role`), never by its name's spelling, at its band's
    /// definition, with its row, in the placed rows' order. An object of a
    /// row that no band of the variant is labelled by has none, as the rows
    /// name each row by its band's label.
    fn row_objects(&self, rows: &Rows) -> Vec<Origin> {
        let variant = self.variant;
        // Each band by its label, which names its row; a row of resistors'
        // body stands in its row's, which declares it.
        let bands: BTreeMap<&str, Id> = variant
            .things
            .iter()
            .enumerate()
            .map(|(i, thing)| (Id(i as u32), thing))
            .filter(|(id, thing)| {
                matches!(
                    thing.def,
                    Def::Row(_)
                        | Def::Rail(_)
                        | Def::Resistors(_)
                        | Def::Capacitors(_)
                        | Def::CapacitorUnits(_)
                        | Def::Diodes(_)
                        | Def::Cells(_)
                ) && !self.lines.body.contains_key(id)
            })
            .filter_map(|(id, thing)| thing.label.as_deref().map(|label| (label, id)))
            .collect();
        // Each contact's support by its name, as the rows' crate names it
        // and the lowering reads it (`Placed::support`), with its contact.
        let contacts: BTreeMap<String, &Contact> = rows
            .rows
            .iter()
            .flat_map(|r| &r.contacts)
            .map(|c| (format!("native.{}", c.name), c))
            .collect();
        let mut found = Vec::new();
        for object in &rows.objects {
            let Some(&band) = bands.get(object.row.as_str()) else {
                continue;
            };
            let def = &variant.thing(band).def;
            let name = variant.name(band);
            let net = &object.net;
            let what = match object.role.as_known() {
                Some(Role::BOUND) => format!("the bound of {name}, as the rows place it"),
                Some(Role::RAIL) => format!("the rail of {name}, as the rows place it"),
                Some(Role::METAL) if matches!(def, Def::Cells(_)) => format!(
                    "the metal on {net:?} of {name}'s cells on a metal of the routing, as the \
                     rows place it"
                ),
                Some(Role::METAL) => {
                    format!("the metal on {net:?} of {name}, as the rows place it")
                }
                Some(Role::SUPPORT) => {
                    let gate = contacts
                        .get(&object.name)
                        .is_some_and(|c| c.kind.as_known() == Some(Kind::GATE));
                    let (_, what) = kinds(def, net, gate);
                    format!(
                        "the support of one of {name}'s {what} of {net:?}, as the rows place it"
                    )
                }
                _ => continue,
            };
            let mut origin = origin(&object.name, variant.thing(band).range, what);
            origin.row = object.row.clone();
            if matches!(def, Def::Row(_))
                && object.role.as_known() == Some(Role::SUPPORT)
                && let Some(contact) = contacts.get(&object.name)
            {
                origin.contact = contact.name.clone();
                origin.gate = contact.kind.as_known() == Some(Kind::GATE);
            }
            found.push(origin);
        }
        found
    }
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

fn origin_on_pin(name: &str, range: Span, what: String, pin: OriginPin) -> Origin {
    Origin {
        pin: pin.pin,
        pin_key: pin.pin_key,
        optional_pin: pin.optional_pin,
        port_default_pins: pin.port_default_pins,
        ..origin(name, range, what)
    }
}

/// What a join on a band's contacts, or a `contact_set` of them, takes of
/// the placed row (`band`, the band's definition): the contacts' kinds and
/// their words in a diagnostic. A row of transistors' source and drain
/// contacts, or where `gate` its gate straps; a passive row's terminals;
/// and a row of cells' pins, which the rows place as terminals and, where
/// a pin spans its cell edge to edge, as rails (decisions/routing.md, "A
/// row of cells places the schematic's instances ..."), both of them, as a
/// diagram names a pin by its net whatever its kind (stick_format.md,
/// "Rows of cells"). A row of capacitor units' terminals of `net` are its
/// pads, or its feet where its units' terminals b are on `net`, which
/// `resolve` holds apart. `resolve` refuses `gate` on a passive row or a
/// row of cells.
pub(crate) fn kinds(band: &Def, net: &str, gate: bool) -> (&'static [Kind], &'static str) {
    match (band, gate) {
        (Def::CapacitorUnits(u), _) if !gate && u.feet_of(net) => (&[Kind::TERMINAL], "feet"),
        (Def::CapacitorUnits(_), _) => (&[Kind::TERMINAL], "pads"),
        (Def::Resistors(_) | Def::Capacitors(_) | Def::Diodes(_), _) => {
            (&[Kind::TERMINAL], "terminals")
        }
        (Def::Cells(_), _) => (&[Kind::TERMINAL, Kind::RAIL], "pins"),
        (_, false) => (&[Kind::SD], "contacts"),
        (_, true) => (&[Kind::GATE], "gate straps"),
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

    /// `of`'s set of `what` on `net`, narrowed by `pins` when given, in the
    /// diagram's words.
    fn set_words(&self, of: &Of, what: &str, net: &str, pins: Option<&PinFilter>) -> String {
        let band = self.variant.name(of.band);
        let half = match of.half {
            None => "",
            Some(Half::Left) => " in its left half",
            Some(Half::Right) => " in its right half",
        };
        match pins {
            None => format!("{band}'s {what} of {net:?}{half}"),
            Some(filter) => format!("{band}'s {what} of {net:?}{half} ({})", filter.words()),
        }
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

    /// A `contacts` join in a wire's or a strap's name: its `of`, plus its
    /// pin filter when narrowed so distinct filtered wires or straps on one
    /// track or row keep distinct names.
    fn contacts_join_name(&self, contacts: &Contacts) -> String {
        let base = self.of_name(&contacts.of);
        match &contacts.pins {
            None => base,
            Some(filter) => {
                let items: Vec<String> = match &filter.key {
                    Some(key) => vec![key.value.clone()],
                    None => filter
                        .sorted_pins()
                        .into_iter()
                        .map(|p| match &p.pin_key {
                            None => p.name(),
                            Some(key) => format!("{}.{}", p.name(), key.value),
                        })
                        .collect(),
                };
                format!("{base}.{}.{}", filter.kind.word(), items.join(","))
            }
        }
    }

    /// A join in a wire's name.
    fn join_name(&self, join: &Join) -> String {
        match join {
            Join::Via(via) => self.via_name(*via),
            Join::Contacts(contacts) => self.contacts_join_name(contacts),
            Join::Gate(gate) => format!("{}.gate", self.of_name(&gate.of)),
            Join::End(..) => "end".to_string(),
        }
    }

    /// A join in a strap's name.
    fn strap_join_name(&self, join: &StrapJoin) -> String {
        match join {
            StrapJoin::Rail(Landing { rail, .. }) => self.label(*rail),
            StrapJoin::Via(via) => self.via_name(*via),
            StrapJoin::Contacts(contacts) => self.contacts_join_name(contacts),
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

    /// The rows' object of `role` of band `band`'s row, a row of
    /// resistors' for its body: its bound or its tap's rail, selected by
    /// row and role, whose provenance is its band's definition, as every
    /// rows' object's is ([`Expander::row_objects`]). A diagnostic at
    /// `range` where the rows place none, which `by` names.
    fn row_object(&mut self, band: Id, role: Role, range: Span, by: &str) -> Option<String> {
        let row = self.lines.band(band);
        let name = self.variant.thing(row).label.clone().unwrap_or_default();
        let kind = if role == Role::RAIL { "rail" } else { "bound" };
        let Some(object) = self.placed.object(&name, role) else {
            let message = format!(
                "{} is placed with no {kind}, which {by} names",
                self.variant.name(row)
            );
            self.fail(range, message);
            return None;
        };
        Some(object.name.clone())
    }

    /// The rows' object of rail `rail`'s metal, `native.<row>.rail`, which
    /// holds a strap's landing at its end, or a diagnostic at `range`.
    fn rail_object(&mut self, rail: Id, range: Span) -> Option<String> {
        self.row_object(rail, Role::RAIL, range, "a strap's landing at its end")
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
    /// right as placed, of a part of a half's set (`parts`) those that the
    /// part takes ([`kinds`]: a row of cells' pins, terminals and rails
    /// alike); refused where it takes nothing as placed, and at a part's
    /// place where it takes more than it is given, as only the placed rows
    /// know how many a half holds (stick_format.md, "Halves"). Where
    /// `track` is a wire's, a transistor's contacts and gate straps escape
    /// to it, on the side of their row that it stands on; a passive row's
    /// terminals and a cell's pins escape to nothing, the run landing on
    /// each where it stands. `by` names what asks for them, `the wire`,
    /// `the strap` or `the rail`, as a refusal of a region drawn without a
    /// contact names it.
    #[allow(clippy::too_many_arguments)]
    fn take(
        &mut self,
        track: Option<Id>,
        of: &Of,
        net: &str,
        gate: bool,
        parts: &[Part],
        pins: Option<&PinFilter>,
        continues: bool,
        range: Span,
        (item, part): (usize, usize),
        by: &str,
    ) -> Vec<Taken<'a>> {
        let variant = self.variant;
        let def = &variant.thing(of.band).def;
        let transistor = matches!(def, Def::Row(_));
        let foot = match def {
            Def::CapacitorUnits(units) if !gate && units.feet_of(net) => Some(units.legs),
            _ => None,
        };
        let (kinds, what) = kinds(def, net, gate);
        let set = self.set_words(of, what, net, pins);
        let side = match track {
            Some(track) if transistor => {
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
        let is_device_row = !matches!(def, Def::Cells(_));
        let mut contacts =
            match self
                .placed
                .select_checked(row, kinds, net, of.half, pins, is_device_row)
            {
                Ok(contacts) => contacts,
                Err(message) => {
                    self.fail(pins.map_or(range, |f| f.range), message);
                    return Vec::new();
                }
            };
        if contacts.is_empty() {
            let refused = (!gate)
                .then(|| self.uncontacted(&row.name, net, &set, by))
                .flatten()
                .unwrap_or_else(|| format!("{set} are none as the rows are placed"));
            self.fail(range, refused);
            return Vec::new();
        }
        if let Some(half) = of.half.filter(|_| !parts.is_empty()) {
            match contacts::part(&contacts, half, parts) {
                Ok(taken) => contacts = taken,
                Err((part, given)) => {
                    self.fail(
                        part.range,
                        format!(
                            "`{}` takes {} of {set}, of which it is given {given} as the rows \
                             are placed",
                            part.end.word(),
                            part.words()
                        ),
                    );
                    return Vec::new();
                }
            }
        }
        if gate && transistor {
            self.join_heads
                .entry(range)
                .or_default()
                .extend(contacts.iter().map(|c| c.name.clone()));
        }
        contacts
            .into_iter()
            .map(|contact| Taken {
                contact,
                side,
                transistor,
                sd: transistor && !gate,
                foot,
                band: of.band,
                item,
                part,
                range,
                key: range,
                filtered: pins.is_some(),
                set: set.clone(),
                of: *of,
                net: net.to_string(),
                gate,
                continues,
            })
            .collect()
    }

    /// The contacts that `set` names, a `contact_set` or a part of one,
    /// left to right as the rows place them, the terminals of a passive
    /// row's, the pins of a row of cells' ([`kinds`]); refused at the set's
    /// place where the rows place none, and at a part's where it takes more
    /// than it is given, as only the placed rows know how many a half holds
    /// (stick_format.md, "Halves").
    fn contact_set(&mut self, set: &ContactSet, by: &str) -> Option<Vec<&'a Contact>> {
        match self.set_contacts(set, by) {
            Ok(taken) => Some(taken),
            Err(Untaken::Unplaced) => None,
            Err(Untaken::None(words)) => {
                self.fail(
                    set.range,
                    format!("{words} are none as the rows are placed"),
                );
                None
            }
            Err(Untaken::Uncontacted(words)) => {
                self.fail(set.range, words);
                None
            }
            Err(Untaken::Part(part, given, words)) => {
                self.fail(
                    part.range,
                    format!(
                        "`{}` takes {} of {words}, of which it is given {given} as the rows \
                         are placed",
                        part.end.word(),
                        part.words()
                    ),
                );
                None
            }
        }
    }

    /// The contacts that `set` names, as [`Expander::contact_set`] takes
    /// them for `by`, or why it takes none, with no diagnostic but that of
    /// a row that isn't placed.
    fn set_contacts(&mut self, set: &ContactSet, by: &str) -> Result<Vec<&'a Contact>, Untaken> {
        let (kinds, what) = kinds(&self.variant.thing(set.of.band).def, &set.net, false);
        let words = self.set_words(&set.of, what, &set.net, set.pins.as_ref());
        let row = self.row(set.of.band, set.range).ok_or(Untaken::Unplaced)?;
        let is_device_row = !matches!(self.variant.thing(set.of.band).def, Def::Cells(_));
        let members = match self.placed.select_checked(
            row,
            kinds,
            &set.net,
            set.of.half,
            set.pins.as_ref(),
            is_device_row,
        ) {
            Ok(members) => members,
            Err(message) => return Err(Untaken::Uncontacted(message)),
        };
        if members.is_empty() {
            return Err(match self.uncontacted(&row.name, &set.net, &words, by) {
                Some(refusal) => Untaken::Uncontacted(refusal),
                None => Untaken::None(words),
            });
        }
        let Some(half) = set.of.half.filter(|_| !set.parts.is_empty()) else {
            return Ok(members);
        };
        contacts::part(&members, half, &set.parts)
            .map_err(|(part, given)| Untaken::Part(part, given, words))
    }

    /// Resolves `set`'s placed contacts (respecting half, `only`/`without` and
    /// `key` filters, and `inner`/`outer` parts) without
    /// emitting diagnostics.
    pub(super) fn resolve_contact_set_readonly(&self, set: &ContactSet) -> Vec<&'a Contact> {
        let band = self.lines.band(set.of.band);
        let (kinds, _) = kinds(&self.variant.thing(band).def, &set.net, false);
        let name = self.variant.thing(band).label.clone().unwrap_or_default();
        let Some(row) = self.placed.row(&name) else {
            return Vec::new();
        };
        let is_device_row = !matches!(self.variant.thing(band).def, Def::Cells(_));
        let Ok(members) = self.placed.select_checked(
            row,
            kinds,
            &set.net,
            set.of.half,
            set.pins.as_ref(),
            is_device_row,
        ) else {
            return Vec::new();
        };
        match set.of.half.filter(|_| !set.parts.is_empty()) {
            Some(half) => contacts::part(&members, half, &set.parts).unwrap_or_default(),
            None => members,
        }
    }

    /// Why a join of `net` on the row named `row`, `set` in the diagram's
    /// words, which `by` asks for, `the wire`, `the strap` or `the statement
    /// ...`, takes no contact where the rows draw `net`'s region without a
    /// contact (`Placed::uncontacted`): the region, its two transistors and
    /// the ways out, and, in a subcell whose part's port `net` is, the join
    /// outside its cut that made it one, which finds no contact of it
    /// either. Such a port is made by metal outside the cut alone, as a
    /// port of the block, a device's terminal or an instance's port outside
    /// it is a third thing on the net, which the rows' rule takes no region
    /// of; and the part names nothing of that metal, so that a parent's
    /// edit leaves the subcell's steps' inputs as they were (routing.md, "A
    /// part names nothing of the drawings outside its cut, ..."). None where
    /// no row draws `net` so.
    fn uncontacted(&self, row: &str, net: &str, set: &str, by: &str) -> Option<String> {
        let refusal = self.placed.uncontacted(row, net, by)?;
        let across = (self.variant.part.as_ref())
            .filter(|part| part.ports.iter().any(|port| port == net))
            .map(|part| {
                format!(
                    "; and {net} leaves the subcell `{}`, as metal of it outside the \
                     subcell's cut joins it, so the join of that metal at the cut finds no \
                     contact of it either: drop that join too, or keep the contact",
                    part.name
                )
            })
            .unwrap_or_default();
        Some(format!("{set} are none: {refusal}{across}"))
    }

    /// The `"<device>.<terminal>"` pin that selects `taken`'s contact with
    /// `only`/`without`, or `""` where the join's row does not allow pin
    /// filtering (transistor rows, subcell rows) or the contact carries no
    /// structured device/terminal.
    fn origin_pin(&self, taken: &Taken) -> OriginPin {
        if taken.gate || taken.contact.device.is_empty() || taken.contact.terminal.is_empty() {
            return OriginPin::default();
        }
        let def = &self.variant.thing(taken.band).def;
        let filterable = match def {
            Def::Cells(c) => c.subcell.is_none(),
            Def::Resistors(_) | Def::Capacitors(_) | Def::CapacitorUnits(_) | Def::Diodes(_) => {
                true
            }
            _ => false,
        };
        if !filterable {
            return OriginPin::default();
        }
        let pin = format!("{}.{}", taken.contact.device, taken.contact.terminal);
        if !taken.contact.checked_pin {
            return OriginPin {
                pin,
                ..Default::default()
            };
        }
        let (kinds, _) = kinds(def, &taken.net, false);
        let row_label = self
            .variant
            .thing(self.lines.band(taken.band))
            .label
            .as_deref()
            .unwrap_or("");
        let port_default_pins = self
            .placed
            .row(row_label)
            .map(|row| {
                self.placed.default_pin_count(
                    row,
                    kinds,
                    &taken.net,
                    taken.of.half,
                    &taken.contact.device,
                    &taken.contact.terminal,
                )
            })
            .unwrap_or(0);
        OriginPin {
            pin,
            pin_key: taken.contact.pin_key.clone(),
            optional_pin: taken.contact.optional_pin,
            port_default_pins,
        }
    }

    fn node(&mut self, kind: node::Kind, name: &str, range: Span, what: String) {
        self.node_on_pin(kind, name, range, what, OriginPin::default());
    }

    fn node_on_pin(
        &mut self,
        kind: node::Kind,
        name: &str,
        range: Span,
        what: String,
        pin: OriginPin,
    ) {
        if matches!(kind, node::Kind::Via(_)) {
            self.vias.insert(name.to_string());
            self.join_vias
                .entry(range)
                .or_default()
                .push(name.to_string());
        }
        self.graph.nodes.push(Node {
            kind: Some(kind),
            ..Default::default()
        });
        self.nodes.push(origin_on_pin(name, range, what, pin));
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

    /// Sizes the segment made last at `width` nm, its own width
    /// (`Segment.width`), as a strap's `width` sizes its pieces.
    pub(super) fn size_last(&mut self, width: i64) {
        if let Some(segment) = self.graph.segments.last_mut() {
            segment.width = width;
        }
    }

    /// The pin of `contact`, once in the graph, with the native area of a
    /// transistor's contact, `auto`, as a bundle's, or else `off`.
    fn contact_pin(&mut self, contact: &Contact, transistor: bool, range: Span, set: &str) {
        let name = &contact.name;
        if !self.pins.insert(name.clone()) {
            return;
        }
        self.pin_nodes.insert(name.clone(), name.clone());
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

    /// A pin named `name`, a column's station, on `contact`, a cell's pin
    /// that the column stands on on its own metal: the pin of the graph's
    /// that the contact's own pin would be, its native area off, as a cell's
    /// pin takes no access. The contact's pin node unless the graph holds
    /// one by the contact's own name.
    pub(super) fn station_pin(
        &mut self,
        name: &str,
        contact: &Contact,
        range: Span,
        what: String,
    ) -> bool {
        if !self.claim(name, range) {
            return false;
        }
        let kind = node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: contact.name.clone(),
            native_area: EnumValue::from(pin::NativeArea::OFF),
            ..Default::default()
        }));
        self.node(kind, name, range, what);
        self.pin_nodes
            .entry(contact.name.clone())
            .or_insert_with(|| name.to_string());
        true
    }

    /// A pin named `name` on the rows' `source`, a rail or continuable strip,
    /// whose native area is off, as `Design.pin`'s default.
    fn rail_pin(&mut self, name: &str, source: &str, range: Span, what: String) -> bool {
        self.rail_pin_with_continues(name, source, false, range, what)
    }

    /// A pin named `name` on `source` with `Pin.continues = continues`.
    pub(super) fn rail_pin_with_continues(
        &mut self,
        name: &str,
        source: &str,
        continues: bool,
        range: Span,
        what: String,
    ) -> bool {
        if !self.claim(name, range) {
            return false;
        }
        let kind = node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: source.to_string(),
            native_area: EnumValue::from(pin::NativeArea::OFF),
            continues,
            ..Default::default()
        }));
        self.node(kind, name, range, what);
        true
    }

    /// Marks an existing `Pin` node `name` as requesting a continuation.
    pub(super) fn mark_pin_continues(&mut self, name: &str) {
        for n in &mut self.graph.nodes {
            if let Some(node::Kind::Pin(p)) = &mut n.kind
                && p.name == name
            {
                p.continues = true;
            }
        }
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

    /// Makes `at`, a segment, and `parts`, segments or pins, together one
    /// pin of port `net`, the rectangle that they make, as a tap row's rail
    /// exported to both edges is one pin from edge to edge.
    fn export_parts(&mut self, net: &str, at: &str, parts: Vec<String>) {
        self.graph.exports.push(Export {
            net: net.to_string(),
            segment: at.to_string(),
            parts,
            ..Default::default()
        });
    }

    /// Exports a contiguous straight chain of segments as one combined
    /// `Export.parts` pin when none of them continues a rail or checked
    /// `continuable` strip, and as individual segment pins otherwise (since
    /// lowering reserves `Export.parts` over continued segments for a rail pin
    /// plus its own extensions).
    fn export_straight_pieces(&mut self, net: &str, pieces: &[String]) {
        let continuing = pieces.iter().any(|n| {
            self.continued_segments.contains(n)
                || self
                    .graph
                    .segments
                    .iter()
                    .any(|s| s.name == *n && s.continues)
        });
        if pieces.len() > 1 && !continuing {
            self.export_parts(net, &pieces[0], pieces[1..].to_vec());
        } else {
            for p in pieces {
                self.export(net, p, false);
            }
        }
    }
}

#[cfg(test)]
#[path = "align_lines_tests.rs"]
mod align_lines_tests;

#[cfg(test)]
#[path = "bound_lines_tests.rs"]
mod bound_lines_tests;

#[cfg(test)]
#[path = "among_tests.rs"]
mod among_tests;

#[cfg(test)]
#[path = "columns_on_cells_pins_tests.rs"]
mod columns_on_cells_pins_tests;

#[cfg(test)]
#[path = "continued_straps_tests.rs"]
mod continued_straps_tests;

#[cfg(test)]
#[path = "expand_fixtures.rs"]
mod fixtures;

#[cfg(test)]
#[path = "expand_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "gates_facing_tests.rs"]
mod gates_facing_tests;

#[cfg(test)]
#[path = "pin_filters_tests.rs"]
mod pin_filters_tests;

#[cfg(test)]
#[path = "rows_of_cells_tests.rs"]
mod rows_of_cells_tests;
