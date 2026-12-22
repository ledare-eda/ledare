// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The keep-off of matched groups' gates, a technique, the same metal over
//! a matched group's gates. The keep-off holds the routing's metal off the
//! gates (a statement's coverage "none", and the matched groups that ask
//! for no unrelated conductors, `intent_groups`), and equal coverage
//! places what crosses them so that each member's share under it is the
//! same; each a generator of the solve's choices (`kept_off`) and a check
//! of the drawing (`check_kept_off`, `check_held`), as decisions/routing.md,
//! "A statement of the same metal over a matched group's gates, ...", "A
//! statement of the same metal by equal coverage, ...", "The lowering
//! keeps other nets' routing off the gates of a matched group that ..."
//! and "The lowering keeps other nets' routing off a placed block's matched
//! gates, ..." hold them. Its gates are the layout's own, the channels of
//! the fingers that its rows and subcells drew (`Rows.fingers`) among the
//! shapes drawn before the routing less those that the blocks placed in its
//! rows of cells draw (`own_shapes`), and those blocks', from the rows'
//! records of their groups (`Rows.matched_groups`), named by their members'
//! paths.
//!
//! It computes exactly: the coordinates' sums and differences in i128,
//! which holds every such value of 64-bit edges; the areas, which a
//! product of two spans makes, and what multiplies them, in `BigInt`; a
//! value that the solve takes is refused past its 64 bits as the
//! Constraints refuse one, in their words (`add_wide`, `kept_rows`), a
//! restriction of the input (decisions/routing.md, "The
//! lowering's requests and its results, ... are messages ..."). Its
//! iterations keep a stated order, never a hash's, as the order reaches
//! the solve's rows and a refusal's words: its mappings are
//! insertion-ordered (`exact::Ordered`), its sets sorted. A decodable
//! request that it can't lower it refuses, in its own words (a gate's edge
//! off the grid that the routing may cross within MP.10's 1 % or under
//! equal coverage, a crossing's place narrower than the grid, a row's
//! constant off the grid, gates less than a grid square, an area past the
//! rules' 128 bits); what panics is what no decodable request reaches. A crossing's band and a conflict's
//! bound it holds exact, and a message that takes them refuses them past
//! 64 bits (`results::band_unheld`, `KeptOff::unheld`).

use std::collections::{BTreeSet, HashMap};

use circuit_rust_proto::ledare::{Module, Mosfet, Netlist, intent, match_group, module};
use constraints::{Chooses, Constraints, Placing, in_64_bits};
use differences::Growing;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::Graph;
use graph_rust_proto::ledare::routing::same_metal::Coverage;
use lowered_rows::Rows;
use metric::{BINARY, CHOICE, Conflict, Determined, Error, Row, Solver};
use num_bigint::{BigInt, Sign};
use num_integer::Integer;
use num_traits::{One, Signed, ToPrimitive, Zero};
use placed::{MatchedGroup, MatchedMember};
use placing::{Expr, Footprint, Wide, um};
use python_format::{format_g, format_general};
use request::Request;
use results::{Band, Crossing};
use shapes::Shape;
use statements::{
    COVERING, EQUAL_METAL, EQUAL_METAL_PARTS, PlacedGroup, SameMetal, Stated, UNDER_COVERING,
    by_path, counts_over_gate, matched_statement_problem,
};
use tech::Tech;

/// A matched device's gate that the keep-off holds the routing's metal
/// over (`Gate`): the statement, or the group that asks for no unrelated
/// conductors, its coverage, the member, its channel, and the channel as a
/// footprint that moves with its row and frame. A placed block's gate,
/// from the rows' records (placed.proto's `MatchedMember`), gives too the
/// block's cell, as the record names it (`MatchedMember.instance`), and the
/// bound of the row of cells that places it (`placed`, by which a conflict
/// over it names the row of cells, which a client places); the names that
/// a conflict over it gives besides its shape's owner, the bound and, of a
/// statement by paths, the statement (`places`); and that it is a record's
/// (`recorded`), over which only what moves with it counts before the
/// routing (`Moves::invariant`). A gate of the layout's own gives none of
/// them, and counts what stands over it where the pass places the rows. A
/// placed block's gate is held as a leaf's on every layer, as the routing
/// may stand over a placed block on `m1` to `m5`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gate {
    pub statement: String,
    pub coverage: String,
    pub member: String,
    pub channel: Rect,
    pub at: Footprint,
    pub placed: Option<(String, String)>,
    pub places: Vec<String>,
    pub recorded: bool,
}

impl Gate {
    /// A gate of the layout's own, of `statement` at `coverage`.
    pub fn own(
        statement: &str,
        coverage: &str,
        member: &str,
        channel: Rect,
        at: Footprint,
    ) -> Gate {
        Gate {
            statement: statement.to_string(),
            coverage: coverage.to_string(),
            member: member.to_string(),
            channel,
            at,
            placed: None,
            places: Vec::new(),
            recorded: false,
        }
    }

    /// Whether `shape`, drawn before the routing, counts over it as it
    /// stands before the routing (`counts_before`): over a record's gate,
    /// where it moves with the gate (`Moves::invariant`), so that the
    /// child's own metal counts and a parent's shape that the solve may
    /// move off doesn't, which the drawing measures where the rows stand;
    /// over the layout's own, wherever it moves, where the pass places the
    /// rows, as the keep-off counted it before a placed block's gates
    /// reached it, so that no leaf's solve changes.
    fn counts_before(&self, shape: &Shape, moves: &Moves<'_>) -> bool {
        !self.recorded || moves.invariant(shape, &self.at)
    }
}

/// How much of a held member's gate area the drawing may leave under other
/// nets' conductors (`Ceiling`, `check_held`): MP.10's 1 %, or what the
/// shapes drawn before the routing that count over the gates cover where
/// that is more (`Gate::counts_before`), as each member's budget is what of
/// the 1 % they leave, of
/// the layout's own groups and of a placed block's group that meets the 1 %
/// before the routing (`OnePercent`); and of a placed block's group that
/// falls short of it there, no more than those shapes cover, its block's
/// own metal, its inherited union, which the parent's drawing leaves as it
/// found it (`Inherited`), so that the parent never adds to a shortfall
/// that is its child's, though an absolute 1 % would refuse a child left
/// as it was.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ceiling {
    OnePercent,
    Inherited,
}

/// A member that the keep-off holds for no unrelated conductors, as the
/// drawing checks it (`Held`, `check_held`): its group's name, the member,
/// its own nets, its gates, its gate area, what of it the conductors of
/// other nets drawn before the routing that count over the gates cover
/// (`fixed`, `Gate::counts_before`: of a placed block's member, its
/// inherited union, of what moves with it), and its ceiling.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub group: String,
    pub member: String,
    pub own: BTreeSet<String>,
    pub gates: Vec<Gate>,
    pub area: BigInt,
    pub fixed: BigInt,
    pub ceiling: Ceiling,
}

/// What the keep-off states of a lowering (`kept_off`'s result): the gates
/// that the graph's statements of the same metal hold its metal over, the
/// members that it holds for no unrelated conductors (`held`), the
/// conflict of a choice whose every option the other constraints'
/// differences rule out, if one is, with why its message can't hold it
/// where a row's bound passes 64 bits (`unheld`), and the shapes that cross
/// a matched band under equal coverage.
#[derive(Clone, Debug, Default)]
pub struct KeptOff {
    pub gates: Vec<Gate>,
    pub held: Vec<Held>,
    pub ruled_out: Option<Conflict>,
    pub unheld: Option<String>,
    pub crossed: BTreeSet<Crossing>,
}

/// The variables that move a shape drawn before the routing, its frame's
/// across, its row's and the row's that its top stands by, each "$zero"
/// where none moves it (`Moves`), as `placing::moving` moves it where no
/// row is pinned: by which an overlap of it with a gate is invariant, the
/// same wherever the solve places the rows, or movable
/// (decisions/routing.md, "The lowering keeps other nets' routing off a
/// placed block's matched gates, ...").
#[derive(Clone, Copy)]
pub struct Moves<'m> {
    pub rows: &'m Ordered<Shape, String>,
    pub tops: &'m Ordered<Shape, String>,
    pub frames: &'m Ordered<Shape, String>,
}

impl Moves<'_> {
    /// `shape`'s variables: across, its bottom's and its top's.
    fn of(&self, shape: &Shape) -> (&str, &str, &str) {
        fn named<'o>(of: &'o Ordered<Shape, String>, shape: &Shape) -> &'o str {
            of.get(shape)
                .filter(|v| !v.is_empty())
                .map_or("$zero", String::as_str)
        }
        let row = named(self.rows, shape);
        let top = if self.tops.get(shape).is_some() {
            named(self.tops, shape)
        } else {
            row
        };
        (named(self.frames, shape), row, top)
    }

    /// Whether `shape`'s overlap with a gate at `gate` is invariant: it
    /// moves with the gate's frame and the gate's row, and its top stands
    /// by its own row, as no guard ring's piece's does; or both are fixed.
    pub fn invariant(&self, shape: &Shape, gate: &Footprint) -> bool {
        let (across, row, top) = self.of(shape);
        across == gate.x0.variable && row == gate.y0.variable && top == row
    }
}

/// The matched groups of the blocks that `request`'s rows of cells place,
/// as its rows record them (`Rows.matched_groups`), none without rows.
fn records(request: &Request) -> &[MatchedGroup] {
    request
        .placed
        .native_rows
        .as_ref()
        .map_or(&[], |rows| rows.matched_groups.as_slice())
}

/// The records' groups as a statement by paths names them
/// (`statements::PlacedGroup`), which `matched_statement_problem` checks.
fn placed_groups(request: &Request) -> Vec<PlacedGroup> {
    records(request)
        .iter()
        .map(|g| PlacedGroup {
            group: g.group.clone(),
            members: g.members.clone(),
            mosfets: g.held.iter().map(|m| m.member.clone()).collect(),
            no_unrelated_conductors: g.no_unrelated_conductors,
            equal_metal_coverage: g.equal_metal_coverage,
        })
        .collect()
}

/// The shapes drawn before the routing among which the layout's own
/// devices' gates are recognised (`own_shapes`): `base_shapes` less the
/// channels that the blocks that its rows of cells place draw
/// (`Rows.placed_channels`), each a diffusion shape of no net at a recorded
/// rectangle, which stands where the rows stand, as the shapes do. So a
/// child's finger whose nets the layout joins to one of its own MOSFET's
/// terminals isn't taken for that MOSFET, by the identity that the placing
/// step recorded rather than a guess from its place; a layout that places
/// no block has none.
fn own_shapes(request: &Request, base_shapes: &[Shape]) -> Vec<Shape> {
    let placed: BTreeSet<(i64, i64, i64, i64)> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|rows| &rows.placed_channels)
        .flat_map(|p| &p.channels)
        .map(|r| (r.x0, r.y0, r.x1, r.y1))
        .collect();
    base_shapes
        .iter()
        .filter(|s| {
            !(s.layer == "diff"
                && s.net.is_empty()
                && placed.contains(&(s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1)))
        })
        .cloned()
        .collect()
}

/// The fingers that the layout's own rows and subcells drew, where the rows
/// stand (`Rows.fingers`).
fn fingers_of(request: &Request) -> &[(Rect, String)] {
    (request.placed.native_rows.as_ref()).map_or(&[], |rows| &rows.fingers)
}

/// A module's netlist, an empty one where its body is none, as a
/// message's unset field reads.
fn netlist(module: &Module) -> &Netlist {
    static EMPTY: std::sync::OnceLock<Netlist> = std::sync::OnceLock::new();
    match &module.body {
        Some(module::Body::Netlist(netlist)) => netlist,
        _ => EMPTY.get_or_init(Netlist::default),
    }
}

/// `key`'s value in `map`, which holds every key that the keep-off asks
/// it of; a missing one is a bug.
fn entry<'m, V>(map: &'m Ordered<String, V>, key: &str) -> &'m V {
    map.get(key).expect("a member's entry")
}

/// The matched groups that ask for no unrelated conductors (`IntentGroups`,
/// `intent_groups`): each named for a reason, with its MOSFET members; each
/// member's own nets, its terminals', in the layout's names; and of the
/// groups of the blocks that the rows of cells place, from the rows'
/// records, each group's record by its name (`placed`).
#[derive(Clone, Debug, Default)]
pub struct IntentGroups {
    pub groups: Vec<(String, Vec<String>)>,
    pub own: Ordered<String, BTreeSet<String>>,
    pub placed: Ordered<String, MatchedGroup>,
}

/// The matched groups that ask for no unrelated conductors, but those that
/// the layout allows them over (`allow_unrelated_conductors`), each named
/// for a reason, with its members that are MOSFETs, of two or more; and
/// each member's own nets, its terminals'. The layout's own groups are its
/// schematic's; a placed block's are the rows' records of them
/// (`Rows.matched_groups`), held by default, as a leaf's are, named as the
/// matching test names them, "no unrelated conductors over XC/M1+M2", each
/// member by its path, its nets in the layout's names, and waived by a
/// statement that names the whole group by its members' paths, as a
/// leaf's is by its members (decisions/routing.md, "The lowering keeps
/// other nets' routing off a placed block's matched gates, ...").
pub fn intent_groups(request: &Request) -> IntentGroups {
    let allowed: Vec<BTreeSet<&str>> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::AllowUnrelatedConductors(a) => {
                Some(a.members.iter().map(String::as_str).collect())
            }
            _ => None,
        })
        .collect();
    let mut found = own_intent_groups(request, &allowed);
    for record in records(request) {
        let whole: BTreeSet<&str> = record.members.iter().map(String::as_str).collect();
        if !record.no_unrelated_conductors || record.held.len() < 2 || allowed.contains(&whole) {
            continue;
        }
        let name = format!("no unrelated conductors over {}", record.group);
        found.groups.push((
            name.clone(),
            record.held.iter().map(|m| m.member.clone()).collect(),
        ));
        for m in &record.held {
            found
                .own
                .insert(m.member.clone(), m.nets.iter().cloned().collect());
        }
        found.placed.insert(name, record.clone());
    }
    found
}

/// The layout's own matched groups that ask for no unrelated conductors,
/// but those that `allowed` waives (`intent_groups`).
fn own_intent_groups(request: &Request, allowed: &[BTreeSet<&str>]) -> IntentGroups {
    let known = mosfets_of(&request.circuit.module);
    let asks = match_group::Geometry::NO_UNRELATED_CONDUCTORS as i32;
    let mut groups = Vec::new();
    let mut own: Ordered<String, BTreeSet<String>> = Ordered::new();
    for i in &netlist(&request.circuit.module).intents {
        let Some(intent::Kind::Match(group)) = &i.kind else {
            continue;
        };
        if !group.geometry.iter().any(|g| g.to_i32() == asks) {
            continue;
        }
        let members: Vec<String> = group
            .members
            .iter()
            .filter(|m| known.contains_key(m.as_str()))
            .cloned()
            .collect();
        let whole: BTreeSet<&str> = group.members.iter().map(String::as_str).collect();
        if members.len() < 2 || allowed.contains(&whole) {
            continue;
        }
        groups.push((
            format!(
                "no unrelated conductors over {}",
                circuit_references::group(&members)
            ),
            members.clone(),
        ));
        for m in &members {
            let device = known.get(m.as_str()).expect("a member that is a MOSFET");
            own.insert(
                m.clone(),
                [&device.d, &device.g, &device.s, &device.b]
                    .into_iter()
                    .cloned()
                    .collect(),
            );
        }
    }
    IntentGroups {
        groups,
        own,
        placed: Ordered::new(),
    }
}

/// Refuses a waiver of `request`'s that names a device by its path
/// ([`by_path`]) and isn't all the members of one of the matched groups of
/// the blocks that its rows of cells place that asks for no unrelated
/// conductors, or names devices both ways, by
/// `statements::matched_statement_problem`, the check that `Layout.state`
/// makes of it too (`waivers_checked`); `stated_gates` checks a statement
/// of the same metal so. A waiver by bare names is `Layout.state`'s to
/// check, as before.
fn waivers_checked(request: &Request) -> Result<(), Error> {
    let groups = placed_groups(request);
    for s in &request.stated {
        if let Stated::AllowUnrelatedConductors(a) = s
            && a.members.iter().any(|m| by_path(m))
            && let Some(wrong) = matched_statement_problem(
                &request.circuit.module,
                &request.circuit.name,
                request.placed.frozen,
                s,
                &groups,
                request.circuit.cut,
            )
        {
            return Err(Error::Refused(wrong));
        }
    }
    Ok(())
}

/// The MOSFETs of `module`, by name, in `statements::mosfets`' order.
fn mosfets_of(module: &Module) -> Ordered<String, Mosfet> {
    let mut found = Ordered::new();
    for (name, mosfet) in statements::mosfets(module) {
        found.insert(name, mosfet);
    }
    found
}

/// `crossings` for `kept_off` (`classifying`): the shapes that cross a
/// matched band under `graph`'s statements of equal coverage as the
/// discovery problem found them, or None for the keep-off to find them in
/// this lowering's problem, which is the discovery problem where the rows'
/// offsets are free (`free`, of `names`) or there are none. Panics on
/// pinned rows where the graph states equal coverage and no crossings are
/// given, a bug: a lowering on pinned rows is given the crossings that the
/// discovery problem found.
pub fn classifying<'c>(
    graph: &Graph,
    crossings: Option<&'c BTreeSet<Crossing>>,
    names: &[String],
    free: &[String],
) -> Option<&'c BTreeSet<Crossing>> {
    let equal = graph
        .same_metals
        .iter()
        .any(|m| m.coverage.as_known() == Some(Coverage::EQUAL));
    assert!(
        !(crossings.is_none() && equal && !names.is_empty() && free.is_empty()),
        "a lowering on pinned rows takes the crossings that the discovery problem found, and \
         finds none"
    );
    crossings
}

/// A statement's coverage as a word, "none" or "equal", as a gate holds it
/// (`Gate.coverage`): the decoding refuses any other (graph_messages.rs).
fn coverage_word(coverage: &buffa::EnumValue<Coverage>) -> &'static str {
    match coverage.as_known() {
        Some(Coverage::EQUAL) => "equal",
        _ => "none",
    }
}

/// The crossing of `f`'s owner and layer of the band `band` (`Crossing`),
/// its bottom and top exact, as every value derived from the request's
/// coordinates is held: a message that takes it refuses it past 64 bits
/// (`results::band_unheld`).
fn crossing_of(f: &Footprint, band: &Band) -> Crossing {
    Crossing {
        owner: f.owner.clone(),
        layer: f.layer.clone(),
        band: band.clone(),
    }
}

/// Where the routing crosses an edge of a gate of a group that asks for no
/// unrelated conductors (`Keeping::crossed_by`'s entries): the crossing's
/// variable, the gate's edge, the sign of its depth (the variable less the
/// edge), and the length of the member's gates that it covers a unit deep.
#[derive(Clone, Debug)]
struct Crossed {
    name: String,
    edge: Expr,
    sign: i128,
    length: i128,
}

/// What `kept_off`'s relations read and add as they go: the constraints;
/// each member's gate area, and the area of it under the conductors of
/// other nets drawn before the routing, of the groups that ask for no
/// unrelated conductors, and the members that the routing may cover none
/// of (`zero`, `share`); and the routing's crossings of their gates'
/// edges, each a variable of the solve's (`crossed`), by member
/// (`crossed_by`).
struct Keeping<'c, S: Solver + Clone> {
    constraints: &'c mut Constraints<S>,
    area: Ordered<String, BigInt>,
    fixed: Ordered<String, BigInt>,
    zero: BTreeSet<String>,
    placed: Ordered<String, (String, Vec<String>)>,
    grid: i64,
    crossed_by: Ordered<String, Vec<Crossed>>,
    crossed: Vec<String>,
}

impl<S: Solver + Clone> Keeping<'_, S> {
    /// `high >= low`, where `high` is a gate's edge, or a band's, along
    /// `axis`, that `low` stays short of, or `low` one that `high` stays
    /// beyond (`into`, where crossing it raises the other) (`kept_beyond`):
    /// where `covers`
    /// gives the length of each member's gates that crossing it a unit deep
    /// covers, of a group that asks for no unrelated conductors, the other
    /// may cross it as deep as the member's share of MP.10's 1 % lets it,
    /// at a point of the solve's between the edge and that depth, which the
    /// member's row holds within its share (`crossed_by`); else it stays
    /// beyond the edge. Refused, in words that name `statement`, the gate
    /// and the edge, where the edge that it may cross stands off the grid
    /// (`on_grid`).
    #[allow(clippy::too_many_arguments)]
    fn kept_beyond(
        &mut self,
        low: &Expr,
        high: &Expr,
        reason: &str,
        covers: &Ordered<String, i128>,
        into: bool,
        owner: &str,
        axis: char,
        statement: &str,
    ) -> Result<Wide, Error> {
        if covers.is_empty() {
            return Ok(difference(low, high, reason, owner));
        }
        let edge = if into { high } else { low };
        on_grid(
            self.constraints,
            edge,
            axis,
            &format!("{statement}: {reason}"),
        )?;
        let deepest = self.depth(covers);
        let name = format!("$crossing.{}", self.crossed.len());
        self.crossed.push(name.clone());
        // A variable of the solve's own, which places no shape, numbered as
        // this pass makes it (`Constraints.slack`).
        self.constraints.slack.insert(name.clone());
        let (deep, shallow) = if into {
            (deepest, BigInt::zero())
        } else {
            (BigInt::zero(), deepest)
        };
        let offset = BigInt::from(edge.offset);
        add_wide(
            self.constraints,
            &edge.variable,
            &name,
            &offset - shallow,
            reason,
        )?;
        add_wide(
            self.constraints,
            &name,
            &edge.variable,
            -offset - deep,
            reason,
        )?;
        for (member, length) in covers.iter() {
            self.crossed_by
                .setdefault(member.clone(), Vec::new)
                .push(Crossed {
                    name: name.clone(),
                    edge: edge.clone(),
                    sign: if into { 1 } else { -1 },
                    length: *length,
                });
        }
        let at = Expr::new(&name, 0);
        Ok(if into {
            difference(low, &at, reason, owner)
        } else {
            difference(&at, high, reason, owner)
        })
    }

    /// Guarded analogue of `kept_beyond` for a site alternative's footprint
    /// (`kept_beyond_guarded`): when `covers` is non-empty (an intent group
    /// with MP.10's 1% coverage allowance) and `depth(covers) > 0`, allocates a
    /// `$crossing.*` slack variable that shares the member's `crossed_by`
    /// budget, pins it to `edge` (zero depth) whenever `guard` is 0 via a
    /// linear row in `sited_rows`, and returns the `guard`-enforced side row
    /// against that slack variable.
    #[allow(clippy::too_many_arguments)]
    fn kept_beyond_guarded(
        &mut self,
        low: &Expr,
        high: &Expr,
        reason: &str,
        covers: &Ordered<String, i128>,
        into: bool,
        axis: char,
        statement: &str,
        names: &[String],
        guard: &str,
        sited_rows: &mut Vec<WideRow>,
    ) -> Result<WideRow, Error> {
        if covers.is_empty() {
            return Ok(side_row(self.constraints, low, high, reason, names)?.guarded(Some(guard)));
        }
        let edge = if into { high } else { low };
        on_grid(
            self.constraints,
            edge,
            axis,
            &format!("{statement}: {reason}"),
        )?;
        let deepest = self.depth(covers);
        if deepest == BigInt::zero() {
            return Ok(side_row(self.constraints, low, high, reason, names)?.guarded(Some(guard)));
        }
        let name = format!("$crossing.{}", self.crossed.len());
        self.crossed.push(name.clone());
        self.constraints.slack.insert(name.clone());
        let (deep, shallow) = if into {
            (deepest.clone(), BigInt::zero())
        } else {
            (BigInt::zero(), deepest.clone())
        };
        let offset = BigInt::from(edge.offset);
        add_wide(
            self.constraints,
            &edge.variable,
            &name,
            &offset - shallow,
            reason,
        )?;
        add_wide(
            self.constraints,
            &name,
            &edge.variable,
            -offset - deep,
            reason,
        )?;
        // Gate the crossing depth by `guard`: when `guard == 0`, `name == edge`
        // so the inactive alternative consumes zero MP.10 budget.
        let deep_units = &deepest / BigInt::from(self.grid);
        let (a, b, units) = if into {
            self.constraints
                .unpinned(&name, &edge.variable, -edge.offset)
        } else {
            self.constraints
                .unpinned(&edge.variable, &name, edge.offset)
        };
        let mut terms: Vec<(String, BigInt)> = Vec::new();
        if b != "$zero" {
            terms.push((b, BigInt::one()));
        }
        if a != "$zero" {
            terms.push((a, -BigInt::one()));
        }
        terms.push((guard.to_string(), deep_units));
        sited_rows.push(WideRow::new(
            terms,
            BigInt::from(units),
            None,
            format!("{reason}: crossing depth only when drawn"),
            names.to_vec(),
        ));
        for (member, length) in covers.iter() {
            self.crossed_by
                .setdefault(member.clone(), Vec::new)
                .push(Crossed {
                    name: name.clone(),
                    edge: edge.clone(),
                    sign: if into { 1 } else { -1 },
                    length: *length,
                });
        }
        let at = Expr::new(&name, 0);
        let row = if into {
            side_row(self.constraints, low, &at, reason, names)?
        } else {
            side_row(self.constraints, &at, high, reason, names)?
        };
        Ok(row.guarded(Some(guard)))
    }

    /// How deep a crossing may go into gates that it covers so: the least
    /// share of MP.10's 1 % of its members' areas, on the grid (`depth`).
    fn depth(&self, covers: &Ordered<String, i128>) -> BigInt {
        let grid = BigInt::from(self.grid);
        let deepest = covers
            .iter()
            .map(|(m, length)| self.share(m).div_floor(&BigInt::from(*length.max(&1))))
            .min();
        match deepest {
            None => BigInt::zero(),
            Some(deepest) => deepest.div_floor(&grid) * &grid,
        }
    }

    /// What of MP.10's 1 % of `member`'s gate area the routing's crossings
    /// may cover (`share`): the 1 % less what other nets' conductors drawn
    /// before the routing cover there, none less; and none at all of a
    /// member of a placed block's group that falls short of the 1 % before
    /// the routing (`zero`), as the parent's routing then adds nothing.
    fn share(&self, member: &str) -> BigInt {
        if self.zero.contains(member) {
            return BigInt::zero();
        }
        (entry(&self.area, member).div_floor(&BigInt::from(100)) - entry(&self.fixed, member))
            .max(BigInt::zero())
    }
}

/// Refuses `edge`, of a gate that the routing may cross, where it stands
/// off the grid, from its row or frame or, where that is pinned, as
/// placed, in words that `what` begins (`on_grid`): of a group that asks
/// for no unrelated conductors, as the keep-off makes a crossing
/// (`Keeping::kept_beyond`), and under a statement of equal coverage, as it
/// states one (`crossed_on_grid`). Both hold where the routing crosses an
/// edge by a coordinate of the solve's, on the grid. The keep-off's
/// member's row counts the crossing of every option, taken or not: one not
/// taken stands at its edge, which off the grid it can't, so the row would
/// count a depth that nothing covers, and the lowering would fail where a
/// layout exists. Equal coverage's places stand between the points where
/// the shape's edges meet the gates', which an edge off the grid puts off
/// it, where its rows would round a place and the areas at its ends, and
/// could miss the best place or admit one that the drawing's check refuses
/// after the solve. No layout that `finish` passes has a shape off the grid
/// (decisions/routing.md, "The lowering's requests and its
/// results, ... are messages ...").
fn on_grid<S: Solver + Clone>(
    constraints: &Constraints<S>,
    edge: &Expr,
    axis: char,
    what: &str,
) -> Result<(), Error> {
    let grid = constraints.grid;
    let pinned = constraints.pinned.get(&edge.variable);
    let point = edge.offset + pinned.map_or(0, |&v| i128::from(v));
    if exact::floor_mod_wide(point, grid.into()) == 0 {
        return Ok(());
    }
    let reference = if pinned.is_some() {
        "$zero"
    } else {
        edge.variable.as_str()
    };
    Err(Error::Refused(format!(
        "{what}: the edge at {}, off the {grid} nm grid on which the solve holds how deep the \
         routing crosses it",
        where_at(point, axis, reference),
    )))
}

/// The length of each member's gates of `band` that crossing them a unit
/// deep covers, along x or along y: none of a statement's (`cover`).
fn cover(band: &[Gate], along: char, intent: bool) -> Ordered<String, i128> {
    let mut out: Ordered<String, i128> = Ordered::new();
    if !intent {
        return out;
    }
    for g in band {
        let c = &g.channel;
        let length = if along == 'x' {
            i128::from(c.x1) - i128::from(c.x0)
        } else {
            i128::from(c.y1) - i128::from(c.y0)
        };
        *out.setdefault(g.member.clone(), || 0) += length;
    }
    out
}

/// `b >= a + distance` as `Constraints::add` takes it, of a distance held
/// exactly, which may pass 128 bits: refused where `add` would refuse it,
/// past the pinned variables' values and rounded up to the grid, in its
/// words, where it passes what `add` computes in.
fn add_wide<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    a: &str,
    b: &str,
    distance: BigInt,
    reason: &str,
) -> Result<(), Error> {
    // Far past 64 bits, so that `add`'s own sums stay in 128.
    let limit = BigInt::one() << 100;
    if distance.abs() < limit {
        let d = distance.to_i128().expect("a distance of 100 bits");
        return constraints.add(a, b, d, reason, &[], "");
    }
    let mut kept = distance;
    if let Some(&at) = constraints.pinned.get(a) {
        kept += at;
    }
    if let Some(&at) = constraints.pinned.get(b) {
        kept -= at;
    }
    let grid = BigInt::from(constraints.grid);
    let kept = -((-kept).div_floor(&grid)) * &grid;
    Err(Error::Refused(format!(
        "{reason}: {b} - {a} >= {kept} nm, past the 64 bits in which the solve holds a \
         difference"
    )))
}

/// A row of the solve as the keep-off makes it, before the Constraints take
/// it: each coefficient and bound exact, which `kept_rows` holds in the
/// solve's 64 bits or refuses.
#[derive(Clone, Debug)]
struct WideRow {
    terms: Vec<(String, BigInt)>,
    lower: BigInt,
    upper: Option<BigInt>,
    reason: String,
    names: Vec<String>,
    unit: String,
    enforcement: Option<(String, bool)>,
}

impl WideRow {
    fn new(
        terms: Vec<(String, BigInt)>,
        lower: BigInt,
        upper: Option<BigInt>,
        reason: String,
        names: Vec<String>,
    ) -> WideRow {
        WideRow {
            terms,
            lower,
            upper,
            reason,
            names,
            unit: String::new(),
            enforcement: None,
        }
    }

    /// The row, held only where the binary `guard` is 1 (`guarded`), a
    /// site's alternative's or two together's.
    fn guarded(self, guard: Option<&str>) -> WideRow {
        WideRow {
            enforcement: guard.map(|g| (g.to_string(), false)),
            ..self
        }
    }
}

/// `rows`, each refused where a coefficient or a bound of it passes the 64
/// bits in which the solve holds a row, the first in their order, as the
/// crate `constraints`' `row` refuses one, in its words.
fn kept_rows(rows: Vec<WideRow>) -> Result<Vec<Row>, Error> {
    let narrow = |v: &BigInt| v.to_i64().filter(|v| in_64_bits(i128::from(*v)));
    let mut kept = Vec::with_capacity(rows.len());
    for row in rows {
        let mut terms = Vec::with_capacity(row.terms.len());
        for (name, k) in &row.terms {
            let Some(k64) = narrow(k) else {
                return Err(Error::Refused(format!(
                    "{}: {name}'s coefficient {k}, past the 64 bits in which the solve holds \
                     a row",
                    row.reason
                )));
            };
            terms.push((name.clone(), k64));
        }
        let mut bounds = Vec::new();
        for bound in std::iter::once(&row.lower).chain(row.upper.as_ref()) {
            let Some(b) = narrow(bound) else {
                return Err(Error::Refused(format!(
                    "{}: a bound of {bound} grid steps, past the 64 bits in which the solve \
                     holds a row",
                    row.reason
                )));
            };
            bounds.push(b);
        }
        kept.push(Row {
            terms,
            lower: bounds[0],
            upper: row.upper.as_ref().map(|_| bounds[1]),
            reason: row.reason,
            names: row.names,
            unit: row.unit,
            source: String::new(),
            enforcement: row.enforcement,
        });
    }
    Ok(kept)
}

/// What the keep-off reads of the shapes drawn before the routing
/// (`Before`): the shapes, what moves each with the rows and frames, each
/// row's and frame's offset by its variable, and the objects that the
/// routing keeps its shapes from, among them each row of cells' bound,
/// which a conflict over a placed block's gate names.
#[derive(Clone, Copy)]
pub struct Before<'a> {
    pub shapes: &'a [Shape],
    pub moves: Moves<'a>,
    pub rows_at: &'a Ordered<String, i64>,
    pub objects: &'a Ordered<String, lowered_rows::Object>,
}

/// The gates that `graph`'s statements of the same metal hold its metal
/// over (`kept_off`): each of the members' channels among the shapes drawn
/// before the routing (`statements::gates`), moving with its row and frame,
/// the layout's own by the fingers that its rows drew, among them less the
/// placed blocks' channels (`own_shapes`), a placed block's from the rows' records; and
/// `constraints` that keep each of `footprints` on a conductor that the
/// matching test reads (`statements::COVERING`) off them, where the
/// differences don't already. The gates of one extent in y, of one row,
/// are a band, from left to right. A footprint that the differences hold
/// across a band in y, as a column over its row, stands in one of the
/// places beside its gates or between two of them where it fits; one that
/// they hold across it in x, as a track along it, below or above it; any
/// other on one side of each gate, left, right, below or above. The metric
/// solve chooses (`Constraints::one_of`), as it chooses coordinates. A
/// statement of equal coverage keeps them off its gates likewise, but for
/// the shapes of a fixed extent that cross a band, columns and tracks
/// (`crossing`), which the solve places so that each member's share under
/// them is the same (`covered_equally`), as the discovery problem reads
/// them, or as it found them (`crossings`, `classifying`), on rows that the
/// gaps pin. A row that no solve holds, a
/// conflict, where a shape drawn before the routing stands over a gate of
/// a statement of coverage "none" and moves with it (`invariant_covered`).
/// With them, the members held for no
/// unrelated conductors, which the drawing checks (`check_held`), the
/// conflict of a choice whose every option the other constraints'
/// differences rule out, if one is, and the crossings.
pub fn kept_off<S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    before: &Before<'_>,
    crossings: Option<&BTreeSet<Crossing>>,
    tech: &Tech,
) -> Result<KeptOff, Error> {
    let found = kept_off_with(
        request,
        graph,
        constraints,
        footprints,
        &mut Guarded::default(),
        before,
        crossings,
        tech,
    )?;
    Ok(found.kept)
}

/// A footprint of a site's alternative's (`GuardedFootprint`;
/// proposals/done/lowering_construction_choices.md, "Sound pre-solve pruning +
/// exact CP-SAT enforcement"), drawn only where `guard`, its alternative's
/// binary, is 1: its site, by name, and its alternative's own differences
/// (`context`, its place among `Guarded::probes`), the graph's without
/// sites with the alternative's, frozen, by which the keep-off proves it
/// off a gate or across a band as `kept_off` proves a footprint of the
/// graph's by the differences of the solve.
pub struct GuardedFootprint<'a> {
    pub footprint: &'a Footprint,
    pub guard: &'a str,
    pub site: &'a str,
    pub context: usize,
}

/// The footprints of the sites' alternatives that the keep-off holds off
/// the gates with the graph's own (`Guarded`): each with its guard, and the
/// frozen differences of each alternative's own, by its place, which only
/// answer bounds (`Constraints::between`). None of a graph without sites.
pub struct Guarded<'a, S: Solver + Clone> {
    pub footprints: Vec<GuardedFootprint<'a>>,
    pub probes: &'a mut [Constraints<S>],
    /// Original unfiltered `Placed.bound_lines` when `request` is a filtered
    /// site-base request (`site_base`), so keep-off big-M accounts for deferred
    /// site-only mirror bindings too.
    pub bound_lines: Option<&'a [request::BoundLine]>,
    /// Full correspondence count including site-supplied correspondences.
    pub correspondences: Option<usize>,
}

impl<S: Solver + Clone> Default for Guarded<'_, S> {
    fn default() -> Self {
        Guarded {
            footprints: Vec::new(),
            probes: &mut [],
            bound_lines: None,
            correspondences: None,
        }
    }
}

/// What the keep-off states of a graph of sites (`GuardedKeptOff`): what
/// `kept_off` states of the graph's own footprints, each crossing of a
/// band by a site's footprint with the binary that draws it, which the
/// decision carries where the solve takes it, and the binaries of the sides
/// of gates that the sites' footprints take, which the solve's ties break
/// after the sites' own.
#[derive(Clone, Debug, Default)]
pub struct GuardedKeptOff {
    pub kept: KeptOff,
    pub crossed: Vec<(String, Crossing)>,
    pub binaries: Vec<String>,
}

/// `kept_off` of a graph of sites (`kept_off_guarded`): the graph's own
/// footprints as `kept_off` keeps them, and each of `guarded`'s, a site's
/// alternative's, kept off the same gates where its binary is 1, proved
/// apart or across a band by its alternative's own frozen differences, so
/// that no gap that a row or a frame leaves free and no coordinate that
/// another alternative pins makes a side seem open or shut: under a
/// statement of equal coverage, where those differences fix how it crosses
/// a band, one more crossing of the statement's, its place held where its
/// binary is 1, its share of each member's gates counted there alone, in
/// the one sum of the statement's shares over every crossing, of the
/// graph's and of every site's (`covered_equally`), so that two sites'
/// alternatives that each leave the shares unequal may together hold them
/// equal; else on one side of each gate that it may stand beside, one of
/// them exactly where its binary is 1 (`sum_side s == b`), and its
/// alternative ruled out where it can stand beside none.
#[allow(clippy::too_many_arguments)]
pub fn kept_off_guarded<S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    guarded: &mut Guarded<'_, S>,
    before: &Before<'_>,
    crossings: Option<&BTreeSet<Crossing>>,
    tech: &Tech,
) -> Result<GuardedKeptOff, Error> {
    kept_off_with(
        request,
        graph,
        constraints,
        footprints,
        guarded,
        before,
        crossings,
        tech,
    )
}

#[allow(clippy::too_many_arguments)]
fn kept_off_with<S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    guarded: &mut Guarded<'_, S>,
    before: &Before<'_>,
    crossings: Option<&BTreeSet<Crossing>>,
    tech: &Tech,
) -> Result<GuardedKeptOff, Error> {
    let statements = &graph.same_metals;
    waivers_checked(request)?;
    // The matched groups that ask for no unrelated conductors, but those
    // that the layout allows them over (`allow_unrelated_conductors`): the
    // routing of a net other than a member's terminals' is kept off its
    // gates, within MP.10's 1 % of its gate area (decisions/
    // routing.md, "The lowering keeps other nets' routing off the
    // gates of a matched group that asks for no unrelated conductors ...").
    let intent = intent_groups(request);
    let intents: BTreeSet<&str> = intent.groups.iter().map(|(n, _)| n.as_str()).collect();
    if statements.is_empty() && intent.groups.is_empty() {
        return Ok(GuardedKeptOff::default());
    }
    let equal: BTreeSet<&str> = statements
        .iter()
        .filter(|m| coverage_word(&m.coverage) == "equal")
        .map(|m| m.name.as_str())
        .collect();
    let mosfets = statements::mosfets(&request.circuit.module);
    let own_shapes = own_shapes(request, before.shapes);
    let placing = GatePlaces::of(request, before);
    let mut gates = stated_gates(request, graph, &own_shapes, &mosfets, &placing)?;
    let covered = invariant_covered(&gates, before);
    // Each member's gate area and the area of it under the conductors of
    // other nets that are drawn before the routing and count over it
    // (`Gate::counts_before`), which the routing's share of MP.10's 1 %
    // leaves out.
    let found = intent_gates(
        &intent,
        &own_shapes,
        fingers_of(request),
        &mosfets,
        before,
        &placing,
        &mut gates,
    )?;
    if gates.is_empty() {
        return Ok(GuardedKeptOff::default());
    }
    let stated: Vec<Gate> = gates
        .iter()
        .filter(|g| !intents.contains(g.statement.as_str()))
        .cloned()
        .collect();
    match constraints.check_differences() {
        Ok(()) => {}
        // The solve reports the contradiction; nothing can be proven.
        Err(Error::Constraint { .. }) => {
            return Ok(GuardedKeptOff {
                kept: KeptOff {
                    gates: stated,
                    held: found.held,
                    ..KeptOff::default()
                },
                ..GuardedKeptOff::default()
            });
        }
        Err(error) => return Err(error),
    }
    let bands = bands(&gates);
    // More than any distance between two coordinates of the solve: the
    // drawing's extent, twice round, and 0.1 mm; the extent of the shapes
    // drawn before the routing and of the gates, of which a placed block's
    // are its record's, which a request may give without the block's
    // shapes.
    let span = |low: i64, high: i64| i128::from(high) - i128::from(low);
    let extent: Vec<Rect> = before
        .shapes
        .iter()
        .map(|s| s.rect)
        .chain(gates.iter().map(|g| g.channel))
        .collect();
    let x0 = extent.iter().map(|r| r.x0).min().expect("a gate");
    let y0 = extent.iter().map(|r| r.y0).min().expect("a gate");
    let x1 = extent.iter().map(|r| r.x1).max().expect("a gate");
    let y1 = extent.iter().map(|r| r.y1).max().expect("a gate");
    let base_big = 2 * (span(x0, x1) + span(y0, y1)) + 100_000;
    let farthest = [x0, y0, x1, y1]
        .into_iter()
        .map(|edge| i128::from(edge).abs())
        .max()
        .unwrap_or(0);
    let bound_lines = guarded.bound_lines.unwrap_or(&request.placed.bound_lines);
    let correspondences = guarded
        .correspondences
        .unwrap_or(graph.correspondences.len());
    let big = request::bound_lines_big_nm(
        base_big,
        farthest,
        bound_lines,
        request.placed.native_rows.as_ref(),
        correspondences,
        tech.grid(),
    );
    let mut pending: Vec<Pending> = Vec::new();
    // The shapes that cross the gates of each statement of equal coverage.
    let mut crossing: Ordered<String, Vec<CrossingShape>> = Ordered::new();
    let mut crossed: BTreeSet<Crossing> = BTreeSet::new();
    let mut keeping = Keeping {
        constraints,
        area: found.area,
        fixed: found.fixed,
        zero: found.zero,
        placed: found.placed,
        grid: tech.grid(),
        crossed_by: Ordered::new(),
        crossed: Vec::new(),
    };
    let given = Given {
        intents: &intents,
        own: &intent.own,
        equal: &equal,
        crossings,
    };
    for f in footprints {
        if !COVERING.contains(&f.layer.as_str()) && !UNDER_COVERING.contains(&f.layer.as_str()) {
            continue;
        }
        pending.extend(footprint_kept(
            &mut keeping,
            f,
            &bands,
            &given,
            &mut crossing,
            &mut crossed,
        )?);
    }
    let (conflict, unheld) = match stated_choices(keeping.constraints, request, &pending, big)? {
        Some(explained) => {
            let (conflict, unheld) = explained.held();
            (Some(conflict), unheld)
        }
        None => (None, None),
    };
    // The sites' alternatives' footprints, each where its binary is 1.
    let mut sited = Sited::default();
    for g in guarded.footprints.iter() {
        if !COVERING.contains(&g.footprint.layer.as_str())
            && !UNDER_COVERING.contains(&g.footprint.layer.as_str())
        {
            continue;
        }
        let probe = &mut guarded.probes[g.context];
        guarded_kept(&mut keeping, probe, g, &bands, &given, &mut sited)?;
    }
    equal_statements(
        keeping.constraints,
        graph,
        &gates,
        &crossing,
        &mut sited.crossing,
        guarded.probes,
        before,
        big,
    )?;
    // Each member's gates under the routing's crossings, with what is drawn
    // over them before it, within MP.10's 1 % of their area.
    budgets(&mut keeping)?;
    // What stands over a statement's gates wherever the rows stand, which no
    // solve can keep off.
    if !covered.is_empty() {
        let rows = kept_rows(covered)?;
        keeping.constraints.transient(rows, &[], &[]);
    }
    if !sited.rows.is_empty() {
        let rows = kept_rows(std::mem::take(&mut sited.rows))?;
        keeping.constraints.transient(rows, &[], &[]);
    }
    Ok(GuardedKeptOff {
        kept: KeptOff {
            gates: stated,
            held: found.held,
            ruled_out: conflict,
            unheld,
            crossed,
        },
        crossed: sited.crossed,
        binaries: sited.binaries,
    })
}

/// A crossing of a band by a site's alternative's footprint under a
/// statement of equal coverage (`GuardedCrossing`): the binary that draws
/// it, its site, its place among the probes and how it crosses.
struct GuardedCrossing {
    guard: String,
    site: String,
    context: usize,
    crossed: CrossingShape,
}

/// What the keep-off states of the sites' footprints as it goes (`Sited`):
/// the rows, held where their binaries are 1, the crossings by statement,
/// each crossing with its binary, and the binaries of the sides that they
/// take.
#[derive(Default)]
struct Sited {
    rows: Vec<WideRow>,
    crossing: Ordered<String, Vec<GuardedCrossing>>,
    crossed: Vec<(String, Crossing)>,
    binaries: Vec<String>,
}

/// The binaries of the sides of gates that the sites' footprints take, of
/// the solve's own (`SIDE`): `$site.$keep.<n>.<k>`, which no site's binary
/// is, as a site's name never starts with `$`.
const SIDE: &str = "$site.$keep.";

/// `g`, a site's alternative's footprint, kept off the gates of each of
/// `bands` where its binary is 1 (`guarded_kept`), as `footprint_kept`
/// keeps the graph's, by its alternative's own frozen differences
/// (`probe`): nothing where they keep it off the band; under a statement of
/// equal coverage, where they fix how it crosses the band, a crossing
/// (`crossing_shape`); else, of each gate that they don't keep it off, the
/// sides that they leave it, one of which it takes exactly where its binary
/// is 1, its alternative ruled out where they leave none.
fn guarded_kept<S: Solver + Clone>(
    keeping: &mut Keeping<'_, S>,
    probe: &mut Constraints<S>,
    g: &GuardedFootprint<'_>,
    bands: &Ordered<Band, Vec<Gate>>,
    given: &Given<'_>,
    sited: &mut Sited,
) -> Result<(), Error> {
    let f = g.footprint;
    let what = format!("{} ({}, {})", f.object(), f.layer, f.net);
    let names = vec![g.site.to_string(), f.object().to_string()];
    for (key, whole) in bands.iter() {
        let statement = whole[0].statement.as_str();
        let intent = given.intents.contains(statement);
        let band: Vec<Gate> = whole
            .iter()
            .filter(|gate| {
                if intent {
                    counts_over_gate(&f.layer, &f.net, Some(entry(given.own, &gate.member)))
                } else {
                    COVERING.contains(&f.layer.as_str())
                }
            })
            .cloned()
            .collect();
        if band.is_empty() {
            continue;
        }
        let (first, last) = (&band[0].at, &band[band.len() - 1].at);
        let mut apart = false;
        for (low, high) in [
            (&f.x1, &first.x0),
            (&last.x1, &f.x0),
            (&f.y1, &first.y0),
            (&first.y1, &f.y0),
        ] {
            if holds(probe, low, high)? {
                apart = true;
                break;
            }
        }
        if apart {
            continue;
        }
        let listed = given
            .crossings
            .is_none_or(|c| c.contains(&crossing_of(f, key)));
        if given.equal.contains(statement)
            && listed
            && let Some(crosses) = crossing_shape(probe, f, &band)?
        {
            sited
                .crossed
                .push((g.guard.to_string(), crossing_of(f, key)));
            if !crosses.spans.is_empty() {
                sited
                    .crossing
                    .setdefault(statement.to_string(), Vec::new)
                    .push(GuardedCrossing {
                        guard: g.guard.to_string(),
                        site: g.site.to_string(),
                        context: g.context,
                        crossed: crosses,
                    });
            }
            continue;
        }
        struct OpenSide<'a> {
            low: &'a Expr,
            high: &'a Expr,
            word: &'static str,
            covers: Ordered<String, i128>,
            into: bool,
            axis: char,
        }
        for gate in &band {
            let c = &gate.at;
            let sides: [(&Expr, &Expr, &str, char, bool); 4] = [
                (&f.x1, &c.x0, "left of", 'y', true),
                (&c.x1, &f.x0, "right of", 'y', false),
                (&f.y1, &c.y0, "below", 'x', true),
                (&c.y1, &f.y0, "above", 'x', false),
            ];
            let mut open: Vec<OpenSide<'_>> = Vec::new();
            let mut kept = false;
            for (low, high, word, along, into) in sides {
                let (a, b, distance) = before(low, high);
                let (least, most) = probe.between(a, b)?;
                if least.is_some_and(|l| l >= distance) {
                    kept = true;
                    break;
                }
                let covers = cover(std::slice::from_ref(gate), along, intent);
                let max_depth = if covers.is_empty() {
                    BigInt::zero()
                } else {
                    keeping.depth(&covers)
                };
                if most.is_none_or(|m| BigInt::from(m) >= BigInt::from(distance) - &max_depth) {
                    let axis = if along == 'y' { 'x' } else { 'y' };
                    open.push(OpenSide {
                        low,
                        high,
                        word,
                        covers,
                        into,
                        axis,
                    });
                }
            }
            if kept {
                continue;
            }
            let named = gate_named(gate);
            let mut each = names.clone();
            each.extend(gate.places.iter().cloned());
            match open.as_slice() {
                [] => sited.rows.push(WideRow::new(
                    vec![(g.guard.to_string(), BigInt::one())],
                    BigInt::zero(),
                    Some(BigInt::zero()),
                    format!(
                        "{statement}: {what} can stand on no side of {named}, where site {}'s \
                         alternative draws it",
                        g.site
                    ),
                    each,
                )),
                [s] => {
                    let side_r = keeping.kept_beyond_guarded(
                        s.low,
                        s.high,
                        &format!("{statement}: {what} {} {named}", s.word),
                        &s.covers,
                        s.into,
                        s.axis,
                        statement,
                        &each,
                        g.guard,
                        &mut sited.rows,
                    )?;
                    sited.rows.push(side_r);
                }
                _ => {
                    let n = sited.binaries.len();
                    let mut chosen: Vec<(String, BigInt)> = Vec::new();
                    for (k, s) in open.iter().enumerate() {
                        let side = format!("{SIDE}{n}.{k}");
                        let side_r = keeping.kept_beyond_guarded(
                            s.low,
                            s.high,
                            &format!("{statement}: {what} {} {named}", s.word),
                            &s.covers,
                            s.into,
                            s.axis,
                            statement,
                            &each,
                            &side,
                            &mut sited.rows,
                        )?;
                        sited.rows.push(side_r);
                        chosen.push((side, BigInt::one()));
                    }
                    sited.binaries.extend(chosen.iter().map(|(b, _)| b.clone()));
                    chosen.push((g.guard.to_string(), -BigInt::one()));
                    sited.rows.push(WideRow::new(
                        chosen,
                        BigInt::zero(),
                        Some(BigInt::zero()),
                        format!(
                            "{statement}: {what} off {named}, on one of its sides where site {}'s \
                             alternative draws it",
                            g.site
                        ),
                        each,
                    ));
                }
            }
        }
    }
    Ok(())
}

/// `high >= low` as a row of the solve (`side_row`), its variables as the
/// edges state them, in grid steps, rounded up; a difference that the
/// pinned variables decide, a row of no terms.
fn side_row<S: Solver + Clone>(
    constraints: &Constraints<S>,
    low: &Expr,
    high: &Expr,
    reason: &str,
    names: &[String],
) -> Result<WideRow, Error> {
    let (a, b, distance) = before(low, high);
    let (a, b, units) = constraints.unpinned(a, b, distance);
    let terms = if a == b {
        Vec::new()
    } else {
        let mut terms = Vec::new();
        if b != "$zero" {
            terms.push((b, BigInt::one()));
        }
        if a != "$zero" {
            terms.push((a, -BigInt::one()));
        }
        terms
    };
    Ok(WideRow::new(
        terms,
        BigInt::from(units),
        None,
        reason.to_string(),
        names.to_vec(),
    ))
}

/// What `footprint_kept` reads of `kept_off`'s: the names of the groups
/// that ask for no unrelated conductors, each member's own nets, the
/// statements of equal coverage, and the crossings that the discovery
/// found, if given.
struct Given<'a> {
    intents: &'a BTreeSet<&'a str>,
    own: &'a Ordered<String, BTreeSet<String>>,
    equal: &'a BTreeSet<&'a str>,
    crossings: Option<&'a BTreeSet<Crossing>>,
}

/// How the keep-off places a gate (`GatePlaces`): each of the shapes drawn
/// before the routing with the variables that move it, each row's and
/// frame's offset, the frame of each row by its variable where frames stand
/// side by side, and the objects, among them the rows of cells' bounds.
struct GatePlaces<'a> {
    moves: Moves<'a>,
    rows_at: &'a Ordered<String, i64>,
    frames: Ordered<String, String>,
    objects: &'a Ordered<String, lowered_rows::Object>,
}

impl<'a> GatePlaces<'a> {
    fn of(request: &Request, before: &Before<'a>) -> GatePlaces<'a> {
        let rows: Option<&Rows> = request.placed.native_rows.as_ref();
        let mut frames = Ordered::new();
        if let Some(rows) = rows.filter(|r| !r.frames.is_empty()) {
            for r in &rows.rows {
                frames.insert(r.name.clone(), format!("$frame.{}", r.frame));
            }
        }
        GatePlaces {
            moves: before.moves,
            rows_at: before.rows_at,
            frames,
            objects: before.objects,
        }
    }

    /// `member`'s gate, `rect`, of the layout's own, moving with its row
    /// and its frame, of `statement` at `coverage`.
    fn own(&self, statement: &str, coverage: &str, member: &str, rect: &Rect) -> Gate {
        let shape = Shape::new("diff", *rect, "");
        let row = self.moves.rows.get(&shape).filter(|r| !r.is_empty());
        let frame = self.moves.frames.get(&shape).filter(|f| !f.is_empty());
        let at = moving_gate(
            member,
            rect,
            row.map(String::as_str),
            frame.map(String::as_str),
            self.rows_at,
        );
        Gate::own(statement, coverage, member, *rect, at)
    }

    /// `held`'s gate, `rect`, a placed block's, of `statement` at
    /// `coverage`, moving with the row of cells that places it and that
    /// row's frame, as the rows' record of it gives them; with its cell and
    /// its row's bound, where the objects hold it, and `places`, the names
    /// besides the bound by which a conflict over it says where it is
    /// stated.
    fn placed(
        &self,
        statement: &str,
        coverage: &str,
        held: &MatchedMember,
        rect: &Rect,
        places: &[String],
    ) -> Gate {
        let row = format!("$row.{}", held.row);
        let row = self.rows_at.get(&row).map(|_| row);
        let frame = self.frames.get(&held.row).cloned();
        let at = moving_gate(
            &held.member,
            rect,
            row.as_deref(),
            frame.as_deref(),
            self.rows_at,
        );
        let mut gate = Gate::own(statement, coverage, &held.member, *rect, at);
        gate.recorded = true;
        let bound = format!("row.{}", held.row);
        if self.objects.get(bound.as_str()).is_some() {
            gate.placed = Some((held.instance.clone(), bound.clone()));
            gate.places.push(bound);
        }
        gate.places.extend(places.iter().cloned());
        gate
    }
}

/// `member`'s gate, `rect`, moving with `row` and `frame` where given.
fn moving_gate(
    member: &str,
    rect: &Rect,
    row: Option<&str>,
    frame: Option<&str>,
    rows_at: &Ordered<String, i64>,
) -> Footprint {
    let offset = |v: Option<&str>| v.map_or(0, |v| i128::from(*rows_at.get(v).unwrap_or(&0)));
    let (up, across) = (offset(row), offset(frame));
    let x = frame.unwrap_or("$zero");
    let y = row.unwrap_or("$zero");
    let w = i128::from;
    Footprint {
        owner: format!("{member}'s gate"),
        layer: "diff".into(),
        net: String::new(),
        x0: Expr::new(x, w(rect.x0) - across),
        y0: Expr::new(y, w(rect.y0) - up),
        x1: Expr::new(x, w(rect.x1) - across),
        y1: Expr::new(y, w(rect.y1) - up),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// `shapes` as the techniques' crates read them.
fn spacing_shapes(shapes: &[Shape]) -> Vec<spacing::Shape<'_>> {
    shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect()
}

/// The record of the placed block's matched group whose members, by their
/// paths, are `members`, of `request`'s rows (`record_of`).
fn record_of<'r>(request: &'r Request, members: &[String]) -> Option<&'r MatchedGroup> {
    let named: BTreeSet<&str> = members.iter().map(String::as_str).collect();
    records(request).iter().find(|g| {
        g.members
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<_>>()
            == named
    })
}

/// The gates that `graph`'s statements of the same metal hold the
/// routing's metal over: each member's channels among the shapes drawn
/// before the routing, of the layout's own (`own_shapes`), or, of a
/// statement whose members name a placed block's group by their paths,
/// from the rows' records of it; refused for a statement without a unique
/// name, written wrongly, of no matched group, or of a member whose
/// fingers aren't all drawn before the routing.
fn stated_gates(
    request: &Request,
    graph: &Graph,
    own_shapes: &[Shape],
    mosfets: &[(String, Mosfet)],
    placing: &GatePlaces<'_>,
) -> Result<Vec<Gate>, Error> {
    let statements = &graph.same_metals;
    let names: Vec<&str> = statements.iter().map(|m| m.name.as_str()).collect();
    let shapes = spacing_shapes(own_shapes);
    let groups = placed_groups(request);
    let mut gates = Vec::new();
    for m in statements {
        if m.name.is_empty()
            || m.name.starts_with('$')
            || names.iter().filter(|n| **n == m.name).count() > 1
        {
            return Err(Error::Refused(format!(
                "same_metal {}: statements of the same metal need unique, nonempty names \
                 without a $ prefix",
                ledare_literals::quoted(&m.name)
            )));
        }
        let coverage = coverage_word(&m.coverage);
        let statement = SameMetal {
            members: m.members.clone(),
            coverage: if coverage == "equal" {
                statements::Coverage::Equal
            } else {
                statements::Coverage::Nothing
            },
        };
        let stated = Stated::SameMetal(statement.clone());
        let paths = m.members.iter().any(|member| by_path(member));
        let wrong = statements::stated_problem(&stated).or_else(|| {
            matched_statement_problem(
                &request.circuit.module,
                &request.circuit.name,
                request.placed.frozen,
                &stated,
                &groups,
                request.circuit.cut,
            )
        });
        if let Some(wrong) = wrong {
            return Err(Error::Refused(format!("same_metal {}: {wrong}", m.name)));
        }
        if paths {
            // A placed block's group, its gates where the rows put them,
            // which the rows' placement refused unless each member has
            // all its fingers.
            let record = record_of(request, &m.members).expect("a recorded group, checked above");
            for held in &record.held {
                for rect in &held.channels {
                    gates.push(placing.placed(
                        &m.name,
                        coverage,
                        held,
                        rect,
                        std::slice::from_ref(&m.name),
                    ));
                }
            }
            continue;
        }
        let held = statements::gates(&shapes, &statement, fingers_of(request), mosfets);
        let count = |member: &str| {
            let (_, mosfet) = mosfets
                .iter()
                .find(|(n, _)| n == member)
                .expect("a member that is a MOSFET");
            i64::from(mosfet.fingers) * i64::from(mosfet.multiplier)
        };
        let short: Vec<String> = held
            .iter()
            .filter(|(member, channels)| channels.len() as i64 != count(member))
            .map(|(member, channels)| {
                format!(
                    "{member} has {} of its {} fingers",
                    channels.len(),
                    count(member)
                )
            })
            .collect();
        if !short.is_empty() {
            return Err(Error::Refused(format!(
                "same_metal {}: {} drawn before the routing, whose gates it would keep its \
                 metal off",
                m.name,
                short.join("; ")
            )));
        }
        for (member, channels) in &held {
            for rect in channels {
                gates.push(placing.own(&m.name, coverage, member, rect));
            }
        }
    }
    Ok(gates)
}

/// The rows that no solve holds, one for each statement of coverage "none"
/// of `gates` over one of whose gates a shape drawn before the routing
/// stands, on a conductor that it counts (`counts_over_gate`, of every
/// net), where it moves with the gate (`Moves::invariant`), so that it
/// stands there wherever the solve places the rows: no routing can keep it
/// off, as the statement measures the finished cell's whole coverage,
/// every drawing's metal, a placed block's own among it
/// (`invariant_covered`). Each is a conflict of the solve's, as a statement
/// of equal coverage's shares that nothing can bring together are
/// (`shares_held`), naming the shape and the first gate that it stands
/// over, and, for a client to place, the statement and the row of cells'
/// bound of a placed block's gate (`Gate.places`). One that moves with
/// other rows or frames than the gate's may stand clear of it where the
/// rows finally stand, which the drawing checks (`check_kept_off`).
fn invariant_covered(gates: &[Gate], before: &Before<'_>) -> Vec<WideRow> {
    let mut rows: Vec<WideRow> = Vec::new();
    let mut found: BTreeSet<&str> = BTreeSet::new();
    for gate in gates.iter().filter(|g| g.coverage == "none") {
        if found.contains(gate.statement.as_str()) {
            continue;
        }
        let Some(s) = before.shapes.iter().find(|s| {
            counts_over_gate(&s.layer, &s.net, None)
                && s.rect.overlaps(&gate.channel)
                && before.moves.invariant(s, &gate.at)
        }) else {
            continue;
        };
        found.insert(&gate.statement);
        let mut names = gate.places.clone();
        if !names.contains(&gate.statement) {
            names.push(gate.statement.clone());
        }
        rows.push(WideRow::new(
            Vec::new(),
            BigInt::one(),
            None,
            format!(
                "{}: a shape ({}, {}) at {}, drawn before the routing, stands over {} wherever \
                 the rows stand: the statement keeps all metal off the gates, every drawing's, a \
                 placed block's own among it",
                gate.statement,
                s.layer,
                s.net,
                s.rect,
                gate_named(gate)
            ),
            names,
        ));
    }
    rows
}

/// The area that `parts`, each within a gate's channel, cover together,
/// as the crate `geometry` measures it, in 128 bits; refused past them, in
/// words that `what` begins, a value derived from the request that the
/// lowering doesn't take (decisions/routing.md, "The lowering's
/// requests and its results, ... are messages ..."). The crate `geometry`
/// gives none exactly where the area passes them.
fn union_held(parts: &[Rect], what: &str) -> Result<BigInt, Error> {
    match geometry::union_area(parts) {
        Some(area) => Ok(BigInt::from(area)),
        None => Err(Error::Refused(format!(
            "{what}, past the 128 bits in which the rules measure an area"
        ))),
    }
}

/// What `intent_gates` finds of the members held for no unrelated
/// conductors (`Found`): each member's gate area, the area of it under the
/// conductors of other nets that are drawn before the routing and move
/// with it, the members of a placed block's group that falls short of
/// MP.10 before the routing (`zero`), and each member as the drawing checks
/// it (`held`).
struct Found {
    area: Ordered<String, BigInt>,
    fixed: Ordered<String, BigInt>,
    zero: BTreeSet<String>,
    held: Vec<Held>,
    placed: Ordered<String, (String, Vec<String>)>,
}

/// The area of `gates` that `shapes` counted by `counts` cover, each
/// channel's union, of the shapes that count over each gate before the
/// routing where `moves` is given (`Gate::counts_before`), else of every
/// shape (`under`); refused past the rules' 128 bits, in words that `what`
/// begins.
fn under(
    gates: &[&Gate],
    shapes: &[Shape],
    counts: &dyn Fn(&Shape) -> bool,
    moves: Option<&Moves<'_>>,
    what: &str,
) -> Result<BigInt, Error> {
    let mut total = BigInt::zero();
    for g in gates {
        let c = &g.channel;
        let parts: Vec<Rect> = shapes
            .iter()
            .filter(|s| counts(s) && moves.is_none_or(|m| g.counts_before(s, m)))
            .filter_map(|s| statements::clipped(&s.rect, c))
            .collect();
        total += union_held(
            &parts,
            &format!(
                "{what}: {}'s gate at {c}: its area under other nets' conductors",
                g.member
            ),
        )?;
    }
    Ok(total)
}

/// `gates` with the gates of the groups that ask for no unrelated
/// conductors: the layout's own among `own_shapes`, of `fingers`, those
/// that its rows and subcells drew, a placed block's from the rows' records; and what `Found` holds of their members.
/// A member's share before the routing is the area of its gates under the
/// conductors of other nets than its own, by the predicate that the
/// drawing's check and `finish` read (`counts_over_gate`), that are drawn
/// before the routing and count over its gates (`Gate::counts_before`):
/// over a placed block's, those that stand there wherever the rows stand,
/// its own metal among them; over the layout's own, those that stand there
/// where the pass places the rows, as before the records. A placed
/// block's group of which any member's share passes MP.10's 1 % gets no
/// budget at all, for any member, so that the parent's routing never adds
/// to a group that already falls short; a group of the layout's own keeps
/// its budget per member.
fn intent_gates(
    intent: &IntentGroups,
    own_shapes: &[Shape],
    fingers: &[(Rect, String)],
    mosfets: &[(String, Mosfet)],
    before: &Before<'_>,
    placing: &GatePlaces<'_>,
    gates: &mut Vec<Gate>,
) -> Result<Found, Error> {
    let shapes = spacing_shapes(own_shapes);
    let mut found = Found {
        area: Ordered::new(),
        fixed: Ordered::new(),
        zero: BTreeSet::new(),
        held: Vec::new(),
        placed: Ordered::new(),
    };
    for (name, members) in &intent.groups {
        let record = intent.placed.get(name);
        let mut of: Vec<(String, Vec<Gate>)> = Vec::new();
        match record {
            Some(record) => {
                for held in &record.held {
                    let found_gates = held
                        .channels
                        .iter()
                        .map(|rect| placing.placed(name, "none", held, rect, &[]))
                        .collect();
                    of.push((held.member.clone(), found_gates));
                }
            }
            None => {
                let statement = SameMetal {
                    members: members.clone(),
                    coverage: statements::Coverage::Nothing,
                };
                for (member, channels) in statements::gates(&shapes, &statement, fingers, mosfets) {
                    let found_gates = channels
                        .iter()
                        .map(|rect| placing.own(name, "none", &member, rect))
                        .collect();
                    of.push((member, found_gates));
                }
            }
        }
        let mut group: Vec<Held> = Vec::new();
        for (member, member_gates) in &of {
            let mut area = BigInt::zero();
            for g in member_gates {
                let c = &g.channel;
                area += BigInt::from(i128::from(c.x1) - i128::from(c.x0))
                    * BigInt::from(i128::from(c.y1) - i128::from(c.y0));
            }
            let nets = entry(&intent.own, member);
            let counts = |s: &Shape| counts_over_gate(&s.layer, &s.net, Some(nets));
            let refs: Vec<&Gate> = member_gates.iter().collect();
            let fixed = under(&refs, before.shapes, &counts, Some(&before.moves), name)?;
            found.area.insert(member.clone(), area.clone());
            found.fixed.insert(member.clone(), fixed.clone());
            if let Some(g) = member_gates.first().filter(|g| g.placed.is_some()) {
                found
                    .placed
                    .insert(member.clone(), (placed_in(g), g.places.clone()));
            }
            group.push(Held {
                group: name.clone(),
                member: member.clone(),
                own: nets.clone(),
                gates: member_gates.clone(),
                area,
                fixed,
                ceiling: Ceiling::OnePercent,
            });
            gates.extend(member_gates.iter().cloned());
        }
        // A placed block's group that falls short before the parent
        // routes: no member's share may grow.
        let short = group.iter().any(|h| &h.fixed * 100 > h.area);
        if record.is_some() && short {
            for h in &mut group {
                h.ceiling = Ceiling::Inherited;
                found.zero.insert(h.member.clone());
            }
        }
        found.held.extend(group);
    }
    Ok(found)
}

/// `gates` by band (`Band`), the gates of one statement, of one extent in y
/// and of one row and frame, each from left to right. A gate's bottom and
/// top move with one row (`gate_at`).
fn bands(gates: &[Gate]) -> Ordered<Band, Vec<Gate>> {
    let mut bands: Ordered<Band, Vec<Gate>> = Ordered::new();
    for gate in gates {
        let a = &gate.at;
        assert!(a.y0.variable == a.y1.variable, "{a:?}");
        let key = Band {
            statement: gate.statement.clone(),
            row: a.y0.variable.clone(),
            y0: a.y0.offset,
            y1: a.y1.offset,
            frame: a.x0.variable.clone(),
        };
        bands.setdefault(key, Vec::new).push(gate.clone());
    }
    let keys: Vec<Band> = bands.iter().map(|(k, _)| k.clone()).collect();
    for key in keys {
        bands
            .get_mut(&key)
            .expect("a band, made above")
            .sort_by(|g, h| (g.at.x0.offset, &g.member).cmp(&(h.at.x0.offset, &h.member)));
    }
    bands
}

/// A choice of the same metal's, before it is stated: its options, its
/// reason and the routing object that it keeps off a gate.
type Pending = (Vec<Vec<Wide>>, String, String);

/// A choice of the same metal's, before its routing object: its options,
/// each differences that hold together, and its reason.
type Choice = (Vec<Vec<Wide>>, String);

/// A gate that a shape crossing its band can cover (`Span`): the gate, its
/// edges along the axis on which the shape stands, from its frame or row,
/// and how far across that axis the shape covers it, wherever it stands
/// along the axis.
#[derive(Clone, Debug)]
struct Span {
    gate: Gate,
    low: Expr,
    high: Expr,
    across: i128,
}

/// A shape of a fixed extent that crosses a band of a statement of equal
/// coverage, the band, the axis along which the solve places it, and each
/// gate that it can cover.
#[derive(Clone, Debug)]
struct CrossingShape {
    f: Footprint,
    band: Vec<Gate>,
    axis: char,
    spans: Vec<Span>,
}

/// `high >= low` as a difference `b >= a + distance`: a, b and the
/// distance.
fn before<'e>(low: &'e Expr, high: &'e Expr) -> (&'e str, &'e str, i128) {
    (&low.variable, &high.variable, low.offset - high.offset)
}

/// `high >= low`, with `reason`, a difference of a choice's option, which
/// names `owner`, the routing object that it keeps off.
fn difference(low: &Expr, high: &Expr, reason: &str, owner: &str) -> Wide {
    let (a, b, distance) = before(low, high);
    Wide::new(a, b, distance, reason, &[owner])
}

/// Whether the differences prove `high >= low`.
fn holds<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    low: &Expr,
    high: &Expr,
) -> Result<bool, Error> {
    let (a, b, distance) = before(low, high);
    constraints.holds(a, b, distance)
}

/// The choices that keep `f`, a footprint on a conductor that the matching
/// test reads, off the gates of each of `bands` that the differences don't
/// keep it off already: beside a band's gates or between two where it
/// fits, below or above them, or on one side of each gate; or, under a
/// statement of equal coverage, its crossing of the band (`crossing`,
/// `crossed`). Each difference of a choice over a placed block's
/// gates names, besides `f`'s owner, the row of cells' bound, and of a
/// statement by paths the statement (`Gate.places`), which a client
/// places.
fn footprint_kept<S: Solver + Clone>(
    keeping: &mut Keeping<'_, S>,
    f: &Footprint,
    bands: &Ordered<Band, Vec<Gate>>,
    given: &Given<'_>,
    crossing: &mut Ordered<String, Vec<CrossingShape>>,
    crossed: &mut BTreeSet<Crossing>,
) -> Result<Vec<Pending>, Error> {
    let what = format!("{} ({}, {})", f.object(), f.layer, f.net);
    let mut pending: Vec<Pending> = Vec::new();
    for (key, whole) in bands.iter() {
        let statement = whole[0].statement.as_str();
        let intent = given.intents.contains(statement);
        // Of a group's gates, those of the members whose own nets f's net
        // isn't one of, on a conductor that MP.10 counts, as the drawing's
        // check and `finish` count it (`counts_over_gate`); of a statement's,
        // on a conductor that the same metal reads.
        let band: Vec<Gate> = whole
            .iter()
            .filter(|g| {
                if intent {
                    counts_over_gate(&f.layer, &f.net, Some(entry(given.own, &g.member)))
                } else {
                    COVERING.contains(&f.layer.as_str())
                }
            })
            .cloned()
            .collect();
        if band.is_empty() {
            continue;
        }
        let mut places: Vec<String> = Vec::new();
        for g in &band {
            for p in &g.places {
                if !places.contains(p) {
                    places.push(p.clone());
                }
            }
        }
        let (first, last) = (&band[0].at, &band[band.len() - 1].at);
        let constraints = &mut *keeping.constraints;
        let mut apart = false;
        for (low, high) in [
            (&f.x1, &first.x0),
            (&last.x1, &f.x0),
            (&f.y1, &first.y0),
            (&first.y1, &f.y0),
        ] {
            if holds(constraints, low, high)? {
                apart = true;
                break;
            }
        }
        if apart {
            continue;
        }
        let across_y =
            holds(constraints, &f.y0, &first.y0)? && holds(constraints, &first.y1, &f.y1)?;
        let across_x =
            holds(constraints, &f.x0, &first.x0)? && holds(constraints, &last.x1, &f.x1)?;
        let wide = (f.x0.variable == f.x1.variable).then(|| f.x1.offset - f.x0.offset);
        let mut choices: Vec<Choice> = Vec::new();
        let listed = || {
            given
                .crossings
                .is_none_or(|c| c.contains(&crossing_of(f, key)))
        };
        if given.equal.contains(statement) && listed() {
            // Equal coverage: the solve sets where it crosses them, and with
            // it each member's share (`covered_equally`).
            if let Some(crosses) = crossing_shape(constraints, f, &band)? {
                crossed.insert(crossing_of(f, key));
                if !crosses.spans.is_empty() {
                    crossing
                        .setdefault(statement.to_string(), Vec::new)
                        .push(crosses);
                }
                continue;
            }
        }
        if across_y {
            choices.push(beside_gates(
                keeping, f, &what, statement, &band, intent, wide,
            )?);
        } else if across_x {
            choices.push(along_gates(keeping, f, &what, statement, &band, intent)?);
        } else {
            choices.extend(off_each_gate(keeping, f, &what, statement, &band, intent)?);
        }
        for (options, _) in &mut choices {
            for d in options.iter_mut().flatten() {
                d.names.extend(places.iter().cloned());
            }
        }
        pending.extend(
            choices
                .into_iter()
                .map(|(options, reason)| (options, reason, f.object().to_string())),
        );
    }
    Ok(pending)
}

/// The choice of `f`, which the differences hold across `band` in y, as a
/// column over its row: beside its gates, or between two of them where it
/// fits.
#[allow(clippy::too_many_arguments)]
fn beside_gates<S: Solver + Clone>(
    keeping: &mut Keeping<'_, S>,
    f: &Footprint,
    what: &str,
    statement: &str,
    band: &[Gate],
    intent: bool,
    wide: Option<i128>,
) -> Result<Choice, Error> {
    let (first, last) = (&band[0].at, &band[band.len() - 1].at);
    let mut options: Vec<Vec<Wide>> = vec![vec![keeping.kept_beyond(
        &f.x1,
        &first.x0,
        &format!("{what} left of {}", gate_named(&band[0])),
        &cover(&band[..1], 'y', intent),
        true,
        f.object(),
        'x',
        statement,
    )?]];
    let mut narrow = 0;
    for pair in band.windows(2) {
        let (g, h) = (&pair[0], &pair[1]);
        // As wide as the gap, and as deep as it may cross each gate beside
        // it.
        let room = BigInt::from(h.at.x0.offset - g.at.x1.offset)
            + keeping.depth(&cover(std::slice::from_ref(g), 'y', intent))
            + keeping.depth(&cover(std::slice::from_ref(h), 'y', intent));
        if wide.is_some_and(|wide| room < BigInt::from(wide)) {
            narrow += 1;
            continue;
        }
        let right = keeping.kept_beyond(
            &g.at.x1,
            &f.x0,
            &format!("{what} right of {}", gate_named(g)),
            &cover(std::slice::from_ref(g), 'y', intent),
            false,
            f.object(),
            'x',
            statement,
        )?;
        let left = keeping.kept_beyond(
            &f.x1,
            &h.at.x0,
            &format!("{what} left of {}", gate_named(h)),
            &cover(std::slice::from_ref(h), 'y', intent),
            true,
            f.object(),
            'x',
            statement,
        )?;
        options.push(vec![right, left]);
    }
    options.push(vec![keeping.kept_beyond(
        &last.x1,
        &f.x0,
        &format!("{what} right of {}", gate_named(&band[band.len() - 1])),
        &cover(&band[band.len() - 1..], 'y', intent),
        false,
        f.object(),
        'x',
        statement,
    )?]);
    let fits = if narrow > 0 {
        format!(", {narrow} of the gaps between them narrower than it")
    } else {
        String::new()
    };
    let c = &band[0].channel;
    Ok((
        options,
        format!(
            "{statement}: {what}, across the gates of {} from y = {} to {} um, beside them or \
             between two where it fits{fits}",
            listed_members(band),
            um(c.y0.into()),
            um(c.y1.into())
        ),
    ))
}

/// The choice of `f`, which the differences hold across `band` in x, as a
/// track along it: below its gates or above them.
fn along_gates<S: Solver + Clone>(
    keeping: &mut Keeping<'_, S>,
    f: &Footprint,
    what: &str,
    statement: &str,
    band: &[Gate],
    intent: bool,
) -> Result<Choice, Error> {
    let first = &band[0].at;
    let listed = listed_members(band);
    let below = keeping.kept_beyond(
        &f.y1,
        &first.y0,
        &format!("{what} below {listed}'s gates"),
        &cover(band, 'x', intent),
        true,
        f.object(),
        'y',
        statement,
    )?;
    let above = keeping.kept_beyond(
        &first.y1,
        &f.y0,
        &format!("{what} above {listed}'s gates"),
        &cover(band, 'x', intent),
        false,
        f.object(),
        'y',
        statement,
    )?;
    Ok((
        vec![vec![below], vec![above]],
        format!(
            "{statement}: {what}, along the gates of {listed} from x = {} to {} um, below or \
             above them",
            um(band[0].channel.x0.into()),
            um(band[band.len() - 1].channel.x1.into())
        ),
    ))
}

/// The choices of `f`, which the differences hold across `band` neither
/// way, of a side of each of its gates that they don't keep it off
/// already.
fn off_each_gate<S: Solver + Clone>(
    keeping: &mut Keeping<'_, S>,
    f: &Footprint,
    what: &str,
    statement: &str,
    band: &[Gate],
    intent: bool,
) -> Result<Vec<Choice>, Error> {
    let mut choices = Vec::new();
    for g in band {
        let c = &g.at;
        let sides: [(&Expr, &Expr, &str, char, bool); 4] = [
            (&f.x1, &c.x0, "left of", 'y', true),
            (&c.x1, &f.x0, "right of", 'y', false),
            (&f.y1, &c.y0, "below", 'x', true),
            (&c.y1, &f.y0, "above", 'x', false),
        ];
        let mut apart = false;
        for (low, high, ..) in &sides {
            if holds(keeping.constraints, low, high)? {
                apart = true;
                break;
            }
        }
        if apart {
            continue;
        }
        let mut options = Vec::new();
        for (low, high, word, along, into) in sides {
            options.push(vec![keeping.kept_beyond(
                low,
                high,
                &format!("{what} {word} {}", gate_named(g)),
                &cover(std::slice::from_ref(g), along, intent),
                into,
                f.object(),
                if along == 'y' { 'x' } else { 'y' },
                statement,
            )?]);
        }
        choices.push((
            options,
            format!(
                "{statement}: {what} off {}, on one of its sides",
                gate_named(g)
            ),
        ));
    }
    Ok(choices)
}

/// `pending`, the choices that keep the routing off the gates, stated:
/// each with the options that the others leave it, as the rows are placed,
/// replayed whole (`Constraints::freed`), for the room between the rows,
/// where the rows move; where one can't hold, each stated whole, as the
/// error asks for that room; and that one's conflict.
fn stated_choices<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    request: &Request,
    pending: &[Pending],
    big: i128,
) -> Result<Option<Explained>, Error> {
    let framed = request
        .placed
        .native_rows
        .as_ref()
        .is_some_and(|placed| !placed.frames.is_empty());
    let (pruned, explained) = propagated(constraints, pending, framed)?;
    let conflict = explained.as_ref();
    // Each choice with the options that the others leave it, as the rows
    // are placed; replayed whole (`Constraints::freed`), for the room
    // between the rows, where the rows move. Where one can't hold, each is
    // stated whole, as the error asks for that room.
    for (k, (options, reason, owner)) in pending.iter().enumerate() {
        let left = if conflict.is_some() {
            None
        } else {
            Some(pruned[k].as_slice())
        };
        let mut reason = reason.clone();
        if let Some(left) = left
            && left.len() < options.len()
        {
            let out = options.len() - left.len();
            reason += &format!(
                " ({out} of its {} places ruled out by the others as the rows stand)",
                options.len()
            );
        }
        constraints.one_of(
            &k.to_string(),
            Chooses::SameMetal,
            options,
            &reason,
            std::slice::from_ref(owner),
            big,
            left,
        )?;
    }
    Ok(explained)
}

/// A conflict that propagating the choices found (`explained`'s), each
/// row with its lower bound exact: a choice's option's difference, in grid
/// steps, less one, which `Constraints::one_of` holds in 64 bits, passes
/// them at their least; the row holds it within them until `held` takes
/// it.
#[derive(Clone, Debug)]
struct Explained {
    rows: Vec<(Row, i128)>,
    grid: i64,
    of: i64,
}

impl Explained {
    /// Its conflict, as far as its terms go, whose axes and edges
    /// `least_gaps::across_rows` reads.
    fn shown(&self) -> Conflict {
        self.conflict(self.rows.iter().map(|(row, _)| row.clone()).collect())
    }

    fn conflict(&self, rows: Vec<Row>) -> Conflict {
        Conflict {
            rows,
            grid: self.grid,
            factors: None,
            of: self.of,
            stopped: String::new(),
            off_grid: false,
            chooses: true,
            parts: Vec::new(),
            sites: None,
        }
    }

    /// Its conflict, each row's bound held within 64 bits, and why its
    /// message can't hold it where a row's bound passes them, the first in
    /// its order (messages.py's `_constraint_unheld`): a value derived from
    /// the request that the lowering doesn't take, refused where the
    /// program's failure would hold it (`passes::failed`), so that a caller
    /// that reads only the failure's crossings, as a room's search does,
    /// still reads them.
    fn held(self) -> (Conflict, Option<String>) {
        let unheld = self.rows.iter().find_map(|(row, lower)| {
            i64::try_from(*lower).is_err().then(|| {
                format!(
                    "{}: a bound of {lower} grid steps, past the 64 bits in which a conflict's \
                     message holds it",
                    row.reason
                )
            })
        });
        let rows = self.rows.iter().map(|(row, _)| row.clone()).collect();
        (self.conflict(rows), unheld)
    }
}

/// The options of each choice that the differences leave, by index, and
/// the conflict that propagation found, if any (`propagated`'s).
type Propagated = (Vec<Vec<usize>>, Option<Explained>);

/// The options of each of `pending`'s choices that the differences leave,
/// by index, and the conflict of a choice that they leave none, if one is:
/// an option is ruled out where the differences rule one of its
/// differences out (the greatest that they let its `b - a` be is less than
/// its distance), and a choice left one option takes it, whose differences
/// then rule out others', in rounds, as a unit propagates in a
/// satisfiability solver, until none changes. The conflict shows each
/// choice that it takes from, with each option's rows and what rules each
/// out, through the options that the choices before it were left; one that
/// relates nothing across the rows first, as frames stand (`framed`).
fn propagated<S: Solver + Clone>(
    constraints: &Constraints<S>,
    pending: &[Pending],
    framed: bool,
) -> Result<Propagated, Error> {
    if pending.is_empty() {
        return Ok((Vec::new(), None));
    }
    let mut rounds = Rounds::new(constraints, pending);
    let mut alive: Vec<Vec<usize>> = pending
        .iter()
        .map(|(options, _, _)| (0..options.len()).collect())
        .collect();
    loop {
        // The differences with the options taken so far, made once a round.
        let count = rounds.count;
        rounds.closure(count)?;
        let mut new: Vec<usize> = Vec::new();
        let mut stuck: Vec<usize> = Vec::new();
        for (k, (options, _, _)) in pending.iter().enumerate() {
            if rounds.taken.contains_key(&k) {
                continue;
            }
            for &i in &alive[k] {
                if ruled_out(&mut rounds, &options[i])? {
                    rounds.ruled.insert((k, i), count);
                }
            }
            alive[k].retain(|&i| !rounds.ruled.contains_key(&(k, i)));
            if alive[k].is_empty() {
                stuck.push(k);
            } else if alive[k].len() == 1 {
                new.push(k);
            }
        }
        if !stuck.is_empty() {
            // Of the choices that can't hold, the first whose conflict
            // relates nothing across the rows (`across_rows`), which no gap
            // between them changes, else the first.
            let mut found = Vec::new();
            for &k in &stuck {
                found.push(rounds.explained(Some(k), None)?);
            }
            let chosen = found
                .iter()
                .position(|c| !least_gaps::across_rows(&c.shown(), framed))
                .unwrap_or(0);
            return Ok((alive, Some(found.swap_remove(chosen))));
        }
        if new.is_empty() {
            return Ok((alive, None));
        }
        let chosen: Vec<(usize, usize)> = new.iter().map(|&k| (k, alive[k][0])).collect();
        rounds.take(&chosen);
        let count = rounds.count;
        let checked = rounds
            .closure(count)
            .and_then(|closure| closure.check_differences());
        match checked {
            Ok(()) => rounds.grow(),
            Err(Error::Constraint {
                conflict: Some(cycle),
                ..
            }) => return Ok((alive, Some(rounds.explained(None, Some(&cycle))?))),
            Err(Error::Constraint { conflict: None, .. }) => {
                // closure replays accepted constraints with the same grid
                // and pins, then adds differences: it cannot newly violate
                // a grid or equality invariant. check_differences creates
                // a Constraint only through Error::of(cycle), which attaches
                // that cycle (or refuses it as unwritable). Neither can give a
                // request this conflict-less Constraint.
                panic!("a cycle of differences without its conflict")
            }
            Err(error) => return Err(error),
        }
    }
}

/// The rounds in which `propagated` rules choices' options out and takes
/// the one option that a choice is left: what rules an option out in a
/// round is the differences and the options taken before it, which explain
/// each other in the order taken, never in a circle. A round asks the
/// longest paths of its closure that the round before asked, of
/// differences that only grow, so the rounds keep them (`paths`) and grow
/// them by the differences that each round's options add, rather than
/// finding them again in each round's closure.
struct Rounds<'a, S: Solver + Clone> {
    constraints: &'a Constraints<S>,
    pending: &'a [Pending],
    /// How many rounds have taken options.
    count: usize,
    /// The option that each choice took, and the round that it took it in.
    taken: Ordered<usize, (usize, usize)>,
    /// The round in which each option was ruled out, by choice and option.
    ruled: HashMap<(usize, usize), usize>,
    /// The choice whose option adds each difference, as the edges state it.
    by_edge: HashMap<(String, String, i128, String), usize>,
    closures: HashMap<usize, Constraints<S>>,
    /// The longest paths along the differences of the latest round's
    /// closure that the rounds asked for, from the first round that asked.
    paths: Option<Growing<String>>,
}

impl<'a, S: Solver + Clone> Rounds<'a, S> {
    fn new(constraints: &'a Constraints<S>, pending: &'a [Pending]) -> Self {
        Rounds {
            constraints,
            pending,
            count: 0,
            taken: Ordered::new(),
            ruled: HashMap::new(),
            by_edge: HashMap::new(),
            closures: HashMap::new(),
            paths: None,
        }
    }

    /// The greatest that the differences of this round's closure let `b -
    /// a` be (`most`), exact, as `Constraints::most` gives it: by the
    /// longest paths that the rounds keep, each found once and grown with
    /// the rounds (`grow`). A cycle of the closure's differences that adds
    /// up to more than nothing refuses, where a path is asked, as
    /// `Constraints::distance` refuses it.
    fn most(&mut self, a: &str, b: &str) -> Result<Option<i128>, Error> {
        let count = self.count;
        let need_paths = self.paths.is_none();
        let closure = self.closure(count)?;
        let (a, b, offset) = closure.apart(a, b);
        if a == b {
            return Ok(Some(-offset));
        }
        if need_paths {
            let grown = closure.growing()?;
            self.paths = Some(grown);
        } else {
            closure.check_differences()?;
        }
        let paths = self.paths.as_mut().expect("paths");
        Ok(paths
            .distance(&b, &a, constraints::anchored(&a))
            .map(|h| -h - offset))
    }

    /// The paths kept grown by the differences of this round's closure,
    /// which its check found without a cycle that adds up to more than
    /// nothing (`grow`), reusing the check's proved feasible potentials.
    fn grow(&mut self) {
        if let Some(paths) = &mut self.paths {
            self.closures[&self.count].grow_into(paths);
        }
    }

    /// Each of `chosen`'s choices takes its option, in this round, and the
    /// next round begins (`take`).
    fn take(&mut self, chosen: &[(usize, usize)]) {
        let grid = i128::from(self.constraints.grid);
        for &(k, option) in chosen {
            self.taken.insert(k, (option, self.count));
            for d in &self.pending[k].0[option] {
                let (a, b, units) = self.constraints.unpinned(&d.before, &d.after, d.distance);
                self.by_edge
                    .insert((a, b, units * grid, d.reason.clone()), k);
            }
        }
        self.count += 1;
    }

    /// The differences with the options taken in the rounds before `upto`
    /// (`closure`).
    fn closure(&mut self, upto: usize) -> Result<&mut Constraints<S>, Error> {
        if !self.closures.contains_key(&upto) {
            let mut found = self.constraints.freed(&[], None)?;
            for (&k, &(option, r)) in self.taken.iter() {
                if r < upto {
                    for d in &self.pending[k].0[option] {
                        found.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "")?;
                    }
                }
            }
            self.closures.insert(upto, found);
        }
        Ok(self.closures.get_mut(&upto).expect("a closure, made above"))
    }

    /// The conflict that propagating the choices found (`explained`): the
    /// choice `last`, which none of its options can hold, or a `cycle` of
    /// differences through options that choices took; with each choice that
    /// it takes from, its rows as `Constraints::one_of` states them, its
    /// binaries shown as the relations that they state, and for each option
    /// ruled out the longest path of differences that rules it out in the
    /// round that ruled it out.
    fn explained(
        &mut self,
        last: Option<usize>,
        cycle: Option<&Conflict>,
    ) -> Result<Explained, Error> {
        let grid = self.constraints.grid;
        let mut rows: Vec<(Row, i128)> = Vec::new();
        let mut shown: BTreeSet<usize> = BTreeSet::new();
        let mut todo: std::collections::VecDeque<usize> = last.into_iter().collect();
        if let Some(cycle) = cycle {
            for row in &cycle.rows {
                let after = row
                    .terms
                    .iter()
                    .find(|(_, k)| *k > 0)
                    .map_or("$zero", |(n, _)| n.as_str());
                let before = row
                    .terms
                    .iter()
                    .find(|(_, k)| *k < 0)
                    .map_or("$zero", |(n, _)| n.as_str());
                let key = (
                    before.to_string(),
                    after.to_string(),
                    i128::from(row.lower) * i128::from(grid),
                    row.reason.clone(),
                );
                match self.by_edge.get(&key) {
                    Some(&k) => todo.push_back(k),
                    None => rows.push((row.clone(), row.lower.into())),
                }
            }
        }
        while let Some(k) = todo.pop_front() {
            if !shown.insert(k) {
                continue;
            }
            let (options, reason, owner) = &self.pending[k];
            let binaries: Vec<String> = (0..options.len())
                .map(|i| format!("{CHOICE}{k}.{i}"))
                .collect();
            for (i, option) in options.iter().enumerate() {
                for d in option {
                    let (a, b, units) = self.constraints.unpinned(&d.before, &d.after, d.distance);
                    let terms = at_zero(&[(&b, 1), (&a, -1), (&binaries[i], -1)]);
                    let lower = units - 1;
                    // Held within 64 bits until `held` takes it, which
                    // refuses it past them, if `one_of` doesn't first.
                    let within = i64::try_from(lower).unwrap_or(i64::MIN);
                    rows.push((
                        Row {
                            terms,
                            lower: within,
                            upper: None,
                            reason: d.reason.clone(),
                            names: d.names.clone(),
                            unit: String::new(),
                            source: String::new(),
                            enforcement: None,
                        },
                        lower,
                    ));
                }
                let Some(&r) = self.ruled.get(&(k, i)) else {
                    continue;
                };
                let (a, b) = {
                    let closure = self.closure(r)?;
                    let mut found = None;
                    for d in option {
                        let high = closure.most(&d.before, &d.after)?;
                        if high.is_some_and(|high| high < d.distance) {
                            found = Some(d);
                            break;
                        }
                    }
                    let d = found.expect(
                        "an option's difference that rules it out, as in the round that ruled \
                         it out",
                    );
                    let (a, b, _) = self.constraints.unpinned(&d.before, &d.after, d.distance);
                    (a, b)
                };
                let path = self.closure(r)?.path(&b, &a)?;
                for edge in path {
                    let key = (
                        edge.before.clone(),
                        edge.after.clone(),
                        i128::from(edge.distance),
                        edge.reason.clone(),
                    );
                    if let Some(&j) = self.by_edge.get(&key) {
                        todo.push_back(j);
                        continue;
                    }
                    let terms = at_zero(&[(&edge.after, 1), (&edge.before, -1)]);
                    let lower = exact::floor_div(edge.distance, grid);
                    rows.push((
                        Row {
                            terms,
                            lower,
                            upper: None,
                            reason: edge.reason.clone(),
                            names: edge.names.clone(),
                            unit: String::new(),
                            source: edge.source.clone(),
                            enforcement: None,
                        },
                        lower.into(),
                    ));
                }
            }
            rows.push((
                Row {
                    terms: binaries.iter().map(|b| (b.clone(), 1)).collect(),
                    lower: 1,
                    upper: None,
                    reason: reason.clone(),
                    names: vec![owner.clone()],
                    unit: String::new(),
                    source: String::new(),
                    enforcement: None,
                },
                1,
            ));
        }
        let mut unique: Vec<(Row, i128)> = Vec::new();
        for row in rows {
            if !unique.contains(&row) {
                unique.push(row);
            }
        }
        Ok(Explained {
            rows: unique,
            grid,
            of: i64::try_from(self.constraints.edges.len()).expect("a count of 64 bits"),
        })
    }
}

/// Whether the differences of this round's closure rule `option` out: the
/// greatest that they let one of its differences' `b - a` be is less than
/// its distance.
fn ruled_out<S: Solver + Clone>(
    rounds: &mut Rounds<'_, S>,
    option: &[Wide],
) -> Result<bool, Error> {
    for d in option {
        let high = rounds.most(&d.before, &d.after)?;
        if high.is_some_and(|high| high < d.distance) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `terms` without the origin, which is 0.
fn at_zero(terms: &[(&String, i64)]) -> Vec<(String, i64)> {
    terms
        .iter()
        .filter(|(n, _)| n.as_str() != "$zero")
        .map(|(n, k)| ((*n).clone(), *k))
        .collect()
}

/// A gate as a constraint's reason names it.
fn gate_named(gate: &Gate) -> String {
    let c = &gate.channel;
    format!(
        "{}'s gate at x = {} to {} um{}",
        gate.member,
        um(c.x0.into()),
        um(c.x1.into()),
        placed_in(gate)
    )
}

/// Where a placed block's gate stands, as a reason says it, ", in XC of
/// row.cells": its cell and the bound of the row of cells that places it,
/// which a client places; "" of a gate of the layout's own.
fn placed_in(gate: &Gate) -> String {
    gate.placed
        .as_ref()
        .map_or_else(String::new, |(cell, bound)| {
            format!(", in {cell} of {bound}")
        })
}

/// The members whose gates `band` holds, in its order, as a reason lists
/// them: `M1`, `M1 and M2`, `M1, M0 and M2`.
fn listed_members(band: &[Gate]) -> String {
    let mut members: Vec<&str> = Vec::new();
    for g in band {
        if !members.contains(&g.member.as_str()) {
            members.push(&g.member);
        }
    }
    match members.split_last() {
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
        None => String::new(),
    }
}

/// How `f` crosses `band`, where the solve can place it for a statement of
/// equal coverage: a shape of a fixed width whose overlap with the gates in
/// y the differences fix, as a column across the band or one that ends at
/// a point in it, placed along x, from the gates' frame; or one of a fixed
/// height whose overlap with each gate in x they fix, as a track along the
/// band, placed along y, from their row. Its area over a
/// gate is then linear in where it stands along that axis, between the
/// points where its edges meet the gate's. None where neither holds, which
/// the statement keeps off the gates.
fn crossing_shape<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    f: &Footprint,
    band: &[Gate],
) -> Result<Option<CrossingShape>, Error> {
    let first = &band[0].at;
    if f.x0.variable == f.x1.variable {
        let (row, y0, y1) = (&first.y0.variable, first.y0.offset, first.y1.offset);
        let low = clamped(constraints, &f.y0, row, y0, y1)?;
        let high = clamped(constraints, &f.y1, row, y0, y1)?;
        if let (Some(low), Some(high)) = (low, high) {
            let spans = if high > low {
                band.iter()
                    .map(|g| Span {
                        gate: g.clone(),
                        low: g.at.x0.clone(),
                        high: g.at.x1.clone(),
                        across: high - low,
                    })
                    .collect()
            } else {
                Vec::new()
            };
            return Ok(Some(CrossingShape {
                f: f.clone(),
                band: band.to_vec(),
                axis: 'x',
                spans,
            }));
        }
    }
    if f.y0.variable == f.y1.variable {
        let mut spans: Vec<Span> = Vec::new();
        for g in band {
            let (frame, x0, x1) = (&g.at.x0.variable, g.at.x0.offset, g.at.x1.offset);
            let low = clamped(constraints, &f.x0, frame, x0, x1)?;
            let high = clamped(constraints, &f.x1, frame, x0, x1)?;
            let (Some(low), Some(high)) = (low, high) else {
                return Ok(None);
            };
            if high > low {
                spans.push(Span {
                    gate: g.clone(),
                    low: g.at.y0.clone(),
                    high: g.at.y1.clone(),
                    across: high - low,
                });
            }
        }
        return Ok(Some(CrossingShape {
            f: f.clone(),
            band: band.to_vec(),
            axis: 'y',
            spans,
        }));
    }
    Ok(None)
}

/// Where `edge` stands from `reference`, clamped to `low` and `high`, if
/// the differences fix it so: None where it can stand on either side of a
/// point between them.
fn clamped<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    edge: &Expr,
    reference: &str,
    low: i128,
    high: i128,
) -> Result<Option<i128>, Error> {
    let (least, most) = constraints.between(reference, &edge.variable)?;
    if most.is_some_and(|most| most + edge.offset <= low) {
        return Ok(Some(low));
    }
    if least.is_some_and(|least| least + edge.offset >= high) {
        return Ok(Some(high));
    }
    if let Some(least) = least
        && Some(least) == most
    {
        return Ok(Some((least + edge.offset).max(low).min(high)));
    }
    Ok(None)
}

/// `constraints` with each statement of equal coverage held over its
/// gates, by the shapes that cross them (`covered_equally`), the graph's
/// own and the sites' alternatives' (`sited`), each of these by the frozen
/// differences of its alternative's own (`probes`).
#[allow(clippy::too_many_arguments)]
fn equal_statements<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    gates: &[Gate],
    crossing: &Ordered<String, Vec<CrossingShape>>,
    sited: &mut Ordered<String, Vec<GuardedCrossing>>,
    probes: &mut [Constraints<S>],
    before: &Before<'_>,
    big: i128,
) -> Result<(), Error> {
    for (number, m) in graph.same_metals.iter().enumerate() {
        if coverage_word(&m.coverage) == "equal" {
            let of: Vec<Gate> = gates
                .iter()
                .filter(|g| g.statement == m.name)
                .cloned()
                .collect();
            covered_equally_guarded(
                constraints,
                number,
                &m.name,
                &m.members,
                &of,
                crossing.get(&m.name).map_or(&[], Vec::as_slice),
                sited.get(&m.name).map_or(&[], Vec::as_slice),
                probes,
                before,
                big,
            )?;
        }
    }
    Ok(())
}

/// What `covered_equally` states as it goes: its rows, their auxiliary
/// variables, those that others determine, and by conductor and member the
/// area of its gates covered wherever the shapes stand (`fixed`) and each
/// place's variable's coefficient in it (`moving`).
#[derive(Default)]
struct Shares {
    rows: Vec<WideRow>,
    auxiliary: Vec<String>,
    determined: Vec<Determined>,
    fixed: HashMap<(String, String), BigInt>,
    moving: HashMap<(String, String), Ordered<String, BigInt>>,
}

/// The area of `gates`, `member`'s, under `shapes` on `layer` that count
/// over them before the routing (`Gate::counts_before`): over a record's,
/// those that stand there wherever the rows stand; over the layout's own,
/// those that stand there where the pass places the rows. The union of
/// their parts over each channel, as statements.rs's `covered_area`
/// measures it, each channel's union held in the rules' 128 bits
/// (`union_held`) of statement `name`. A shape that moves with other rows
/// or frames than a record's gate may stand elsewhere where the rows
/// finally stand, which the drawing measures (`check_kept_off`).
fn covered_area(
    name: &str,
    member: &str,
    layer: &str,
    gates: &[&Gate],
    shapes: &[&Shape],
    moves: &Moves<'_>,
) -> Result<BigInt, Error> {
    let mut total = BigInt::zero();
    for gate in gates {
        let g = &gate.channel;
        let parts: Vec<Rect> = shapes
            .iter()
            .filter(|s| gate.counts_before(s, moves))
            .filter_map(|s| statements::clipped(&s.rect, g))
            .collect();
        total += union_held(
            &parts,
            &format!("{name}: {member}'s gate at {g}: its area under {layer}"),
        )?;
    }
    Ok(total)
}

/// `constraints` that hold the equal coverage of statement `name`, the
/// graph's `number`, which names its variables, over `members`' `gates`:
/// on each conductor that the matching test reads, the members' shares of
/// their gate area under metal within its tolerance of each other
/// (`statements::EQUAL_METAL`). A member's share is the area of its gates
/// under the shapes drawn before the routing that count over them
/// (`Gate::counts_before`), and under the shapes that cross a band of them,
/// `crossing`, which the
/// solve places along an axis (`crossing_shape`). Between the
/// points at which an edge of such a shape meets an edge of a gate, the
/// area that it covers of each member's gates is linear in where it
/// stands: which of the places between two such points it stands in is a
/// binary for each, one of which holds, and how far past the place's start
/// a variable of its own, from 0 to the place's width where it stands
/// there and 0 elsewhere. A row for each pair of members and conductor
/// holds their shares together. The rows and their variables are the
/// solve's alone (`Constraints::transient`), and where the shape stands
/// determines them. Each shape's area is counted alone: where two shapes
/// on one conductor overlap over a gate, the lowering's check after the
/// solve (`check_kept_off`) measures the union, as the matching test does.
///
/// A site's alternative's crossing (`sited`) is one more of the
/// statement's, in the same sum: where its binary is 1 it stands in one of
/// its places, from where its alternative's own differences let it
/// (`probes`), and its share of each member's gates counts; where it is 0
/// it stands in none and counts nothing. So the shares are those of the
/// alternatives that the solve takes, together, whichever site's.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn covered_equally<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    number: usize,
    name: &str,
    members: &[String],
    gates: &[Gate],
    crossing: &[CrossingShape],
    before: &Before<'_>,
    big: i128,
) -> Result<(), Error> {
    covered_equally_guarded(
        constraints,
        number,
        name,
        members,
        gates,
        crossing,
        &[],
        &mut [],
        before,
        big,
    )
}

/// `covered_equally` of a graph of sites (`covered_equally_guarded`), with
/// the sites' alternatives' crossings (`sited`), each by its alternative's
/// own frozen differences (`probes`).
#[allow(clippy::too_many_arguments)]
fn covered_equally_guarded<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    number: usize,
    name: &str,
    members: &[String],
    gates: &[Gate],
    crossing: &[CrossingShape],
    sited: &[GuardedCrossing],
    probes: &mut [Constraints<S>],
    before: &Before<'_>,
    big: i128,
) -> Result<(), Error> {
    let grid = constraints.grid;
    // Further than any coordinate of the solve's from another.
    let reach = -floor_div_wide(-big, grid.into()) * i128::from(grid);
    let mut channels: Ordered<String, Vec<Rect>> = Ordered::new();
    let mut of: Ordered<String, Vec<&Gate>> = Ordered::new();
    for m in members {
        channels.setdefault(m.clone(), Vec::new);
        of.setdefault(m.clone(), Vec::new);
    }
    for gate in gates {
        channels
            .get_mut(gate.member.as_str())
            .expect("a gate of a member")
            .push(gate.channel);
        of.get_mut(gate.member.as_str())
            .expect("a gate of a member")
            .push(gate);
    }
    let square = BigInt::from(grid) * BigInt::from(grid);
    // Each member's gate area, in grid units squared.
    let mut area: Ordered<String, BigInt> = Ordered::new();
    for (m, found) in channels.iter() {
        let mut total = BigInt::zero();
        for c in found {
            total += BigInt::from(i128::from(c.x1) - i128::from(c.x0))
                * BigInt::from(i128::from(c.y1) - i128::from(c.y0));
        }
        area.insert(m.clone(), total.div_floor(&square));
    }
    let mut st = Shares::default();
    // By conductor and member: the area of its gates covered wherever the
    // shapes stand, and each place's variable's coefficient in it.
    for layer in COVERING {
        let on: Vec<&Shape> = before.shapes.iter().filter(|s| s.layer == layer).collect();
        for (m, found) in of.iter() {
            st.fixed.insert(
                (layer.to_string(), m.clone()),
                covered_area(name, m, layer, found, &on, &before.moves)?.div_floor(&square),
            );
        }
    }
    for (k, crossed) in crossing.iter().enumerate() {
        crossing_stated(
            constraints,
            None,
            None,
            number,
            name,
            members,
            k,
            crossed,
            reach,
            &mut st,
        )?;
    }
    for (j, g) in sited.iter().enumerate() {
        crossing_stated(
            constraints,
            Some(&mut probes[g.context]),
            Some((&g.guard, &g.site)),
            number,
            name,
            members,
            crossing.len() + j,
            &g.crossed,
            reach,
            &mut st,
        )?;
    }
    shares_held(name, members, &area, grid, &mut st)?;
    // Of a statement by paths, every row names the row of cells' bound and
    // the statement too, which a client places (`Gate.places`): its shares
    // that nothing can bring together, and the places and the shares that
    // the crossings take.
    let mut places: Vec<&String> = Vec::new();
    for g in gates {
        for p in &g.places {
            if !places.contains(&p) {
                places.push(p);
            }
        }
    }
    for row in &mut st.rows {
        for p in &places {
            if !row.names.contains(p) {
                row.names.push((*p).clone());
            }
        }
    }
    let rows = kept_rows(std::mem::take(&mut st.rows))?;
    constraints.transient(rows, &st.auxiliary, &st.determined);
    Ok(())
}

/// The `k`th shape that crosses the gates of statement `name`, the graph's
/// `number`, as rows of the solve: the places where it may stand, one of
/// which it stands in, and where it stands from its frame or row, each
/// member's covered area linear in them. Refused first where it may stand
/// across a gate's edge off the grid at a place of the solve's
/// (`crossed_on_grid`).
///
/// A site's alternative's crossing (`guard`, its binary and its site) is
/// bounded by its alternative's own frozen differences (`probe`), which
/// alone relate its coordinates to the graph's; it stands in one of its
/// places exactly where its binary is 1, and where it stands from its
/// frame or row is held only there; what it covers where it stands at its
/// least counts on its binary rather than among what is covered
/// wherever the shapes stand.
#[allow(clippy::too_many_arguments)]
fn crossing_stated<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    probe: Option<&mut Constraints<S>>,
    guard: Option<(&str, &str)>,
    number: usize,
    name: &str,
    members: &[String],
    k: usize,
    crossed: &CrossingShape,
    reach: i128,
    st: &mut Shares,
) -> Result<(), Error> {
    let f = &crossed.f;
    let grid = constraints.grid;
    let (at, reference, off0, off1, across) = crossing_axis(f, &crossed.band, crossed.axis);
    let (first, last, points) = crossing_points(
        probe.unwrap_or(&mut *constraints),
        &at,
        &reference,
        off0,
        off1,
        &crossed.spans,
        reach,
    )?;
    let (binary, site) = match guard {
        Some((binary, site)) => (Some(binary), Some(site)),
        None => (None, None),
    };
    crossed_on_grid(
        constraints,
        name,
        crossed,
        &at,
        &reference,
        off0,
        off1,
        first,
        last,
    )?;
    let covered =
        |point: i128, member: &str| covered_at(point, member, &crossed.spans, off0, off1, grid);
    let what = format!("{name}: {} ({}, {})", f.object(), f.layer, f.net);
    let where_ = |point: i128| where_at(point, crossed.axis, &reference);
    for member in members {
        let least = covered(first, member);
        match binary {
            None => {
                *st.fixed
                    .get_mut(&(f.layer.clone(), member.clone()))
                    .expect("a conductor's and member's area") += least;
            }
            Some(b) if !least.is_zero() => {
                *st.moving
                    .entry((f.layer.clone(), member.clone()))
                    .or_default()
                    .setdefault(b.to_string(), BigInt::zero) += least;
            }
            Some(_) => {}
        }
    }
    let mut owners = vec![f.object().to_string()];
    owners.extend(site.map(str::to_string));
    let place = Place {
        number,
        k,
        f,
        members,
        first,
        grid,
        what: &what,
        across: &across,
    };
    let (places, inside) = places_stated(&place, &points, &covered, &where_, st)?;
    if places.is_empty() {
        return Ok(());
    }
    let one = |n: &String| (n.clone(), BigInt::one());
    // In one place, or a site's alternative's exactly where it is drawn.
    let (mut taken, total) = (inside.iter().map(one).collect::<Vec<_>>(), BigInt::one());
    let total = match binary {
        Some(b) => {
            taken.push((b.to_string(), -BigInt::one()));
            BigInt::zero()
        }
        None => total,
    };
    if places.len() > 1 {
        // A choice of the solve's of where the shape stands, which its
        // pass's failure at a limit counts among the same metal's places.
        constraints.row_choices.push(Chooses::SameMetal);
        st.rows.push(WideRow::new(
            taken,
            total.clone(),
            Some(total),
            format!("{what}, {across}: in one of the places between where its edges meet theirs"),
            owners.clone(),
        ));
    } else {
        st.rows.push(WideRow::new(
            taken,
            total.clone(),
            Some(total),
            format!("{what}, {across}"),
            owners.clone(),
        ));
    }
    let mut terms: Vec<(String, BigInt)> = vec![
        (at.clone(), BigInt::one()),
        (reference.clone(), -BigInt::one()),
    ];
    terms.extend(places.iter().map(|p| (p.clone(), -BigInt::one())));
    for (j, c) in inside.iter().enumerate() {
        terms.push((
            c.clone(),
            BigInt::from(-(points[j] - first)).div_floor(&BigInt::from(grid)),
        ));
    }
    let off_grid = || {
        let pinned: Vec<String> = [&at, &reference]
            .into_iter()
            .filter_map(|n| {
                let v = *constraints.pinned.get(n.as_str())?;
                (exact::floor_mod(v, grid) != 0)
                    .then(|| format!("{n} pinned at {} um", um(v.into())))
            })
            .collect();
        format!(
            "{what}, {across}: {}, off the {grid} nm grid on which the solve places it",
            pinned.join(", ")
        )
    };
    let (linear, constant) = relative(constraints, &terms, BigInt::from(first), &off_grid)?;
    st.rows.push(
        WideRow::new(
            linear,
            constant.clone(),
            Some(constant),
            format!("{what}, {across}: where it stands, from {}", where_(first)),
            owners,
        )
        .guarded(binary),
    );
    st.auxiliary.extend(places.iter().cloned());
    st.auxiliary.extend(inside.iter().cloned());
    // Where the shape stands decides them, but at a point between two
    // places, where either covers as much; a site's, with its binary.
    let mut by: Vec<String> = [&at, &reference]
        .into_iter()
        .filter(|n| n.as_str() != "$zero" && !constraints.pinned.contains_key(n.as_str()))
        .cloned()
        .collect();
    by.extend(binary.map(str::to_string));
    st.determined
        .push((by, places.iter().chain(&inside).cloned().collect()));
    // So the drawing's check reads them (`Constraints::check`); a site's
    // crossing the draw pass reads of the graph that its choice makes.
    if binary.is_none() {
        constraints.placings.push(Placing {
            at,
            reference,
            first,
            points,
            inside,
            past: places,
        });
    }
    Ok(())
}

/// Where `f`, which crosses `band`, stands along `axis`: its variable,
/// the band's frame or row, its edges' offsets about its point, and where
/// it crosses, as a report says it.
fn crossing_axis(f: &Footprint, band: &[Gate], axis: char) -> (String, String, i128, i128, String) {
    let listed = listed_members(band);
    if axis == 'x' {
        let c = &band[0].channel;
        (
            f.x0.variable.clone(),
            band[0].at.x0.variable.clone(),
            f.x0.offset,
            f.x1.offset,
            format!(
                "over the gates of {listed} from y = {} to {} um",
                um(c.y0.into()),
                um(c.y1.into())
            ),
        )
    } else {
        (
            f.y0.variable.clone(),
            band[0].at.y0.variable.clone(),
            f.y0.offset,
            f.y1.offset,
            format!(
                "along the gates of {listed} from x = {} to {} um",
                um(band[0].channel.x0.into()),
                um(band[band.len() - 1].channel.x1.into())
            ),
        )
    }
}

/// The least and the most that the differences let `at` stand from
/// `reference`, and the points from the one to the other where an edge of
/// the shape meets an edge of a gate.
fn crossing_points<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    at: &str,
    reference: &str,
    off0: i128,
    off1: i128,
    spans: &[Span],
    reach: i128,
) -> Result<(i128, i128, Vec<i128>), Error> {
    let (low, high) = constraints.between(reference, at)?;
    let first = low.unwrap_or(-reach);
    let last = high.unwrap_or(reach);
    let mut between: BTreeSet<i128> = BTreeSet::new();
    for span in spans {
        let (g0, g1) = (span.low.offset, span.high.offset);
        for point in [g0 - off1, g0 - off0, g1 - off1, g1 - off0] {
            if first < point && point < last {
                between.insert(point);
            }
        }
    }
    let mut points = vec![first];
    points.extend(between);
    if last > first {
        points.push(last);
    }
    Ok((first, last, points))
}

/// Refuses an edge off the grid of a gate that `crossed`, of statement
/// `name`, `off0` to `off1` about its point, may stand across at a place
/// of the solve's, along the axis on which the solve places it, as the
/// keep-off refuses one (`on_grid`), in words that name the statement, the
/// shape, the gate and the edge, in the order of the gates and of each
/// one's edges along the axis. Its places are the points from `first` to
/// `last` at which the solve can stand `at` from `reference`, its frame or
/// row: whole grid steps from the difference of their pinned values, or
/// from 0 where neither is pinned, as a free variable stands on the grid.
/// It stands across an edge at a place `p` where `p + off0 < edge < p +
/// off1`, from `edge - off1 + 1` to `edge - off0 - 1` in whole nm. There
/// the area that it covers of the gate stands from the edge, so the edge's
/// place enters the area at a place's ends (`covered_at`) or bounds a
/// place, which off the grid round. An edge that it only touches at its
/// places, one that it never reaches and one across the axis, as a
/// column's gates' bottom and top, it doesn't cross: the solve places it
/// against none of them, as the keep-off's column across a band stands at
/// no depth of the solve's from the last.
#[allow(clippy::too_many_arguments)]
fn crossed_on_grid<S: Solver + Clone>(
    constraints: &Constraints<S>,
    name: &str,
    crossed: &CrossingShape,
    at: &str,
    reference: &str,
    off0: i128,
    off1: i128,
    first: i128,
    last: i128,
) -> Result<(), Error> {
    let f = &crossed.f;
    let grid = i128::from(constraints.grid);
    let pinned = |n: &str| constraints.pinned.get(n).map_or(0, |&v| i128::from(v));
    let phase = exact::floor_mod_wide(pinned(at) - pinned(reference), grid);
    for span in &crossed.spans {
        for edge in [&span.low, &span.high] {
            // The first place at or after the first point at which it
            // stands across the edge, within its range.
            let low = (edge.offset - off1 + 1).max(first);
            let high = (edge.offset - off0 - 1).min(last);
            let place = low + exact::floor_mod_wide(phase - low, grid);
            if place <= high {
                on_grid(
                    constraints,
                    edge,
                    crossed.axis,
                    &format!(
                        "{name}: {} ({}, {}) over {}",
                        f.object(),
                        f.layer,
                        f.net,
                        gate_named(&span.gate)
                    ),
                )?;
            }
        }
    }
    Ok(())
}

/// The area of `member`'s gates under a shape that crosses them, `off0` to
/// `off1` about its point, where it stands at `point` from the frame or
/// row, in grid units squared, rounded down. Where the shape's extent
/// about its point and its overlap across the axis stand on the grid, as
/// the gates' edges that it crosses do (`crossed_on_grid`), it is exact at
/// the places' ends: each length along the axis is then whole grid steps,
/// and each overlap across it too. The floor stays for a shape whose own
/// extent stands off the grid (a pad of a cut whose size a descriptor
/// gives off it), whose edges meet the gates' at points off it, and for an
/// overlap across the axis off it (a gate whose height stands off the
/// grid, under a column across its band), which no edge that the shape
/// crosses along the axis decides; the drawing's check measures the
/// shares exactly after the solve (`check_kept_off`).
fn covered_at(
    point: i128,
    member: &str,
    spans: &[Span],
    off0: i128,
    off1: i128,
    grid: i64,
) -> BigInt {
    let mut total = BigInt::zero();
    for span in spans {
        if span.gate.member == member {
            let (g0, g1) = (span.low.offset, span.high.offset);
            let length = ((point + off1).min(g1) - (point + off0).max(g0)).max(0);
            total += BigInt::from(length) * BigInt::from(span.across);
        }
    }
    total.div_floor(&(BigInt::from(grid) * BigInt::from(grid)))
}

/// `point` from the frame or row, as a report says it.
fn where_at(point: i128, axis: char, reference: &str) -> String {
    if reference == "$zero" {
        return format!("{axis} = {} um", um(point));
    }
    let sign = if point < 0 { '-' } else { '+' };
    format!("{reference} {sign} {} um", um(point.abs()))
}

/// What `places_stated` reads of the crossing that it states: the
/// statement's number, the crossing's, the shape, the members, the least
/// that the shape stands from its frame or row, the grid, and how a report
/// names the shape and where it crosses.
struct Place<'a> {
    number: usize,
    k: usize,
    f: &'a Footprint,
    members: &'a [String],
    first: i128,
    grid: i64,
    what: &'a str,
    across: &'a str,
}

/// The places between `points` where the `k`th crossing may stand, each how
/// far it stands past its start and a binary of its being there, each
/// member's covered area linear in them. A place's width counts whole grid
/// steps, its start stands at the grid step at or after it from the least
/// point (`crossing_stated`), and its slope is the change of the area
/// between its ends (`covered_at`) over its width, rounded down. The width
/// and the start are exact where the points stand whole grid steps from
/// the least, as they do where the range's ends are places of the solve's,
/// as the differences bound them, the shape's extent about its point
/// stands on the grid, and the gates' edges that it crosses stand on it
/// (`crossed_on_grid`); the slope where the areas are too. The floors stay
/// for a shape whose own extent stands off the grid, whose edges meet the
/// gates' at points off it, and for a side of the range that nothing
/// bounds, which stands at the solve's reach, whole grid steps from the
/// origin rather than from a frame or row pinned off the grid: there an
/// unbounded least is refused (`relative`), and an unbounded most floors
/// the last place's width, past every gate, where the area doesn't change.
/// Two points less than a grid step apart are a place of no whole step,
/// refused, as its slope would divide by none.
fn places_stated(
    place: &Place<'_>,
    points: &[i128],
    covered: &dyn Fn(i128, &str) -> BigInt,
    where_: &dyn Fn(i128) -> String,
    st: &mut Shares,
) -> Result<(Vec<String>, Vec<String>), Error> {
    let (what, across, owner) = (place.what, place.across, place.f.object());
    let mut places = Vec::new();
    let mut inside = Vec::new();
    for (j, pair) in points.windows(2).enumerate() {
        let (p, q) = (pair[0], pair[1]);
        let past = format!("$past.{}.{}.{j}", place.number, place.k);
        let chosen = format!("{BINARY}{}.{}.{j}", place.number, place.k);
        let width = floor_div_wide(q - p, place.grid.into());
        if width == 0 {
            return Err(Error::Refused(format!(
                "{what}, {across}: {} nm from {} to {}, where its edges meet a gate's, less than \
                 the {} nm grid on which the solve places it",
                q - p,
                where_(p),
                where_(q),
                place.grid
            )));
        }
        places.push(past.clone());
        inside.push(chosen.clone());
        st.rows.push(WideRow::new(
            vec![(past.clone(), BigInt::one())],
            BigInt::zero(),
            None,
            format!("{what}, {across}: how far it stands past {}", where_(p)),
            vec![owner.to_string()],
        ));
        st.rows.push(WideRow::new(
            vec![
                (chosen.clone(), BigInt::from(width)),
                (past.clone(), -BigInt::one()),
            ],
            BigInt::zero(),
            None,
            format!(
                "{what}, {across}: no further than {}, where it stands between the two",
                where_(q)
            ),
            vec![owner.to_string()],
        ));
        for member in place.members {
            let start_area = covered(p, member) - covered(place.first, member);
            let slope = (covered(q, member) - covered(p, member)).div_floor(&BigInt::from(width));
            let terms = st
                .moving
                .entry((place.f.layer.clone(), member.clone()))
                .or_default();
            if !slope.is_zero() {
                *terms.setdefault(past.clone(), BigInt::zero) += slope;
            }
            if !start_area.is_zero() {
                *terms.setdefault(chosen.clone(), BigInt::zero) += start_area;
            }
        }
    }
    Ok((places, inside))
}

/// The double nearest `value`, ties to the even, as Python's `float` of an
/// int gives it: the keep-off's words write an area in um2 as Python
/// writes `area / 1e6`, as they write the rest.
fn to_float(value: &BigInt) -> f64 {
    let magnitude = value.magnitude();
    let bits = magnitude.bits();
    let unsigned = if bits <= 53 {
        magnitude.to_u64().expect("53 bits") as f64
    } else {
        // Its top 54 bits, the last of which rounds, and whether any below
        // them are set.
        let shift = bits - 54;
        let top = (magnitude >> shift).to_u64().expect("54 bits");
        let sticky = magnitude.trailing_zeros().is_some_and(|z| z < shift);
        let (mut kept, half) = (top >> 1, top & 1 == 1);
        if half && (sticky || kept & 1 == 1) {
            kept += 1;
        }
        // Exact: 54 bits at most, times a power of 2.
        kept as f64 * 2f64.powi(i32::try_from(shift + 1).expect("an exponent"))
    };
    if value.sign() == Sign::Minus {
        -unsigned
    } else {
        unsigned
    }
}

/// The rows that hold the shares of statement `name`'s `members` of their
/// gate area under each conductor within the tolerance of each other, as
/// linear in where the crossings stand.
fn shares_held(
    name: &str,
    members: &[String],
    area: &Ordered<String, BigInt>,
    grid: i64,
    st: &mut Shares,
) -> Result<(), Error> {
    let parts = BigInt::from(EQUAL_METAL_PARTS);
    let tenth = BigInt::from(10_000);
    for layer in COVERING {
        for (x, i) in members.iter().enumerate() {
            for j in &members[x + 1..] {
                // Their shares within the tolerance: area[j] times i's
                // covered area less area[i] times j's, within it times both
                // areas, each factor over the areas' greatest common divisor.
                let (ai, aj) = (entry(area, i), entry(area, j));
                let common = ai.gcd(aj);
                if common.is_zero() {
                    return Err(Error::Refused(format!(
                        "{name}: {i}'s and {j}'s gates each less than a {grid} nm grid square in \
                         area, which the solve's shares count"
                    )));
                }
                let (fi, fj) = (aj.div_floor(&common), ai.div_floor(&common));
                let allowed = (ai * &fi * &parts).div_floor(&tenth);
                let fixed = |m: &String| &st.fixed[&(layer.to_string(), m.clone())];
                let constant = &fi * fixed(i) - &fj * fixed(j);
                let mut terms: Ordered<String, BigInt> = Ordered::new();
                for (member, factor) in [(i, fi.clone()), (j, -fj.clone())] {
                    if let Some(moving) = st.moving.get(&(layer.to_string(), member.clone())) {
                        for (place, slope) in moving.iter() {
                            *terms.setdefault(place.clone(), BigInt::zero) += &factor * slope;
                        }
                    }
                }
                let summed: Vec<(String, BigInt)> = terms
                    .iter()
                    .filter(|(_, c)| !c.is_zero())
                    .map(|(p, c)| (p.clone(), c.clone()))
                    .collect();
                let why = format!(
                    "{name}: {layer} over {i}'s and {j}'s gates, their shares of their gate area \
                     within {} % of each other",
                    format_g(EQUAL_METAL * 100.0)
                );
                if summed.is_empty() {
                    if constant.abs() > allowed {
                        let shares: Vec<String> = [i, j]
                            .into_iter()
                            .map(|m| {
                                // A member of no area has none covered
                                // either, and two of none are refused
                                // above, so no area here is 0.
                                let share = statements::quotient(fixed(m), entry(area, m)) * 100.0;
                                format!("{m}'s {} %", format_general(share, 3))
                            })
                            .collect();
                        st.rows.push(WideRow::new(
                            Vec::new(),
                            BigInt::one(),
                            None,
                            format!("{why}, wherever the routing stands: {}", shares.join(", ")),
                            Vec::new(),
                        ));
                    }
                    continue;
                }
                // Over the coefficients' greatest common divisor, which the
                // integer sum holds within the bounds rounded inwards.
                let divisor = summed.iter().fold(BigInt::zero(), |g, (_, c)| g.gcd(c));
                let lower = -(&allowed + &constant).div_floor(&divisor);
                let upper = (&allowed - &constant).div_floor(&divisor);
                let unit = format!(
                    "in {} um2, each $past a {grid} nm step",
                    format_g(to_float(&(&divisor * BigInt::from(grid) * BigInt::from(grid))) / 1e6)
                );
                let mut row = WideRow::new(
                    summed
                        .iter()
                        .map(|(place, c)| (place.clone(), c.div_floor(&divisor)))
                        .collect(),
                    lower,
                    Some(upper),
                    format!("{why}, as {fi} times {i}'s area under it less {fj} times {j}'s"),
                    Vec::new(),
                );
                row.unit = unit;
                st.rows.push(row);
            }
        }
    }
    Ok(())
}

/// `sum(terms) = constant`, `constant` in database units, as a row of the
/// solve states it: each variable once, the pinned ones and the origin
/// moved to the constant, which is in grid units. Refused, in the words
/// that `off_grid` gives, where the constant is off the grid, as what the
/// request places is.
fn relative<S: Solver + Clone>(
    constraints: &Constraints<S>,
    terms: &[(String, BigInt)],
    constant: BigInt,
    off_grid: &dyn Fn() -> String,
) -> Result<(Vec<(String, BigInt)>, BigInt), Error> {
    let mut constant = constant;
    let mut kept: Ordered<String, BigInt> = Ordered::new();
    for (n, k) in terms {
        if let Some(&at) = constraints.pinned.get(n) {
            constant -= k * BigInt::from(at);
        } else if n != "$zero" {
            *kept.setdefault(n.clone(), BigInt::zero) += k;
        }
    }
    let grid = BigInt::from(constraints.grid);
    if !constant.mod_floor(&grid).is_zero() {
        return Err(Error::Refused(off_grid()));
    }
    Ok((
        kept.iter()
            .filter(|(_, k)| !k.is_zero())
            .map(|(n, k)| (n.clone(), k.clone()))
            .collect(),
        constant.div_floor(&grid),
    ))
}

/// `keeping`'s constraints with each member's gates under the routing's
/// crossings, with what is drawn over them before it, within MP.10's 1 % of
/// their area.
fn budgets<S: Solver + Clone>(keeping: &mut Keeping<'_, S>) -> Result<(), Error> {
    let grid = BigInt::from(keeping.grid);
    let mut rows: Vec<WideRow> = Vec::new();
    for (member, crossed_here) in keeping.crossed_by.iter() {
        let (area, fixed) = (entry(&keeping.area, member), entry(&keeping.fixed, member));
        let mut terms: Vec<(String, BigInt)> = Vec::new();
        let mut constant = keeping.share(member).div_floor(&grid) * &grid;
        for c in crossed_here {
            let k = BigInt::from(c.sign * c.length);
            terms.push((c.name.clone(), k.clone()));
            terms.push((c.edge.variable.clone(), -k.clone()));
            constant += k * BigInt::from(c.edge.offset);
        }
        // On the grid: the share is, and each edge's term, its length times
        // where the edge stands, as `on_grid` refused every crossed edge
        // that stands off it.
        let (linear, bound) = relative(keeping.constraints, &terms, constant, &|| {
            unreachable!("{member}'s budget off the grid, of edges that `on_grid` held on it")
        })?;
        let divisor = if linear.is_empty() {
            BigInt::one()
        } else {
            linear
                .iter()
                .fold(BigInt::zero(), |g, (_, k)| g.gcd(&k.abs()))
        };
        let (placed, names) = keeping.placed.get(member).cloned().unwrap_or_default();
        let reason = if keeping.zero.contains(member) {
            format!(
                "no unrelated conductors over {member}'s gates{placed}: the routing's crossings \
                 of their edges cover none of their {} um2, as its block's own drawing leaves \
                 its group short of 1 % before the routing ({} um2 of them)",
                format_g(to_float(area) / 1e6),
                format_g(to_float(fixed) / 1e6)
            )
        } else {
            format!(
                "no unrelated conductors over {member}'s gates{placed}: the routing's crossings \
                 of their edges cover at most 1 % of their {} um2 with what is drawn there \
                 before it ({} um2)",
                format_g(to_float(area) / 1e6),
                format_g(to_float(fixed) / 1e6)
            )
        };
        let mut row = WideRow::new(
            linear
                .iter()
                .map(|(n, k)| (n.clone(), (-k).div_floor(&divisor)))
                .collect(),
            -bound.div_floor(&divisor),
            None,
            reason,
            names,
        );
        row.unit = format!("in {} um2", format_g(to_float(&(&divisor * &grid)) / 1e6));
        rows.push(row);
    }
    if !rows.is_empty() {
        let rows = kept_rows(rows)?;
        keeping.constraints.transient(rows, &[], &[]);
    }
    Ok(())
}

/// Refuse what the lowering draws over a gate that a statement of the same
/// metal keeps its metal off, a fill that it draws after its solve, at the
/// chosen coordinates, which the solve doesn't place; and shares of a
/// statement of equal coverage that the shapes drawn, with those drawn
/// before the routing, leave further apart than the matching test allows,
/// where shapes on one conductor overlap over a gate, which the solve
/// counts once for each (`covered_equally`), or a fill stands over one
/// (`check_kept_off`).
pub fn check_kept_off(
    gates: &[Gate],
    drawn: &[(String, Shape)],
    base_shapes: &[Shape],
) -> Result<(), Error> {
    for (owner, shape) in drawn {
        if !counts_over_gate(&shape.layer, &shape.net, None) {
            continue;
        }
        for gate in gates {
            if gate.coverage == "none" && shape.rect.overlaps(&gate.channel) {
                return Err(Error::Refused(format!(
                    "{}: {owner} ({}, {}) at {} stands over {}'s gate at {}, though the solve \
                     kept the routing off it: the lowering draws it after the solve, at the \
                     chosen coordinates",
                    gate.statement, shape.layer, shape.net, shape.rect, gate.member, gate.channel
                )));
            }
        }
    }
    // What is drawn before the routing and moves with other rows or frames
    // than a gate's, where the rows finally stand: what moves with the gate
    // `kept_off` refused already.
    for shape in base_shapes {
        if !counts_over_gate(&shape.layer, &shape.net, None) {
            continue;
        }
        for gate in gates {
            if gate.coverage == "none" && shape.rect.overlaps(&gate.channel) {
                return Err(Error::Refused(format!(
                    "{}: a shape ({}, {}) at {}, drawn before the routing, stands over {}'s gate \
                     at {} where the rows stand, which the statement keeps all metal off, every \
                     drawing's: it doesn't move with the gate's row and frame",
                    gate.statement, shape.layer, shape.net, shape.rect, gate.member, gate.channel
                )));
            }
        }
    }
    let mut found: Ordered<String, Ordered<String, Vec<Rect>>> = Ordered::new();
    for gate in gates {
        if gate.coverage == "equal" {
            found
                .setdefault(gate.statement.clone(), Ordered::new)
                .setdefault(gate.member.clone(), Vec::new)
                .push(gate.channel);
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut covering: Vec<&Shape> = base_shapes
        .iter()
        .filter(|s| COVERING.contains(&s.layer.as_str()))
        .collect();
    covering.extend(
        drawn
            .iter()
            .map(|(_, s)| s)
            .filter(|s| COVERING.contains(&s.layer.as_str())),
    );
    let covering: Vec<spacing::Shape<'_>> = covering
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    for (statement, channels) in found.iter() {
        // Each gate's area under each conductor, as the matching test's
        // shares measure it (`statements::unequal_shares`), in its order, held
        // in the 128 bits in which the rules measure it (`union_held`).
        for layer in COVERING {
            let on: Vec<&spacing::Shape<'_>> =
                covering.iter().filter(|s| s.layer == layer).collect();
            for (member, of) in channels.iter() {
                for g in of {
                    let parts: Vec<Rect> = on
                        .iter()
                        .filter_map(|s| statements::clipped(&s.rect, g))
                        .collect();
                    union_held(
                        &parts,
                        &format!("{statement}: {member}'s gate at {g}: its area under {layer}"),
                    )?;
                }
            }
        }
        let channels: Vec<(String, Vec<Rect>)> = channels
            .iter()
            .map(|(m, c)| (m.clone(), c.clone()))
            .collect();
        let wrong = statements::unequal_shares(&channels, &covering);
        if !wrong.is_empty() {
            return Err(Error::Refused(format!(
                "{statement}: {}, as drawn, though the solve placed the routing that crosses \
                 the gates for shares within it: shapes on one conductor overlap over a gate, \
                 whose area the solve counts once for each, or the lowering draws a fill over \
                 one after the solve",
                wrong.join("; ")
            )));
        }
    }
    Ok(())
}

/// Refuse a member held for no unrelated conductors whose gates, where
/// the drawing stands them, other nets' conductors cover more of than its
/// ceiling allows (`Held.ceiling`): the union over its gates of every shape
/// drawn, the routing's, its fills among them, and those drawn before it,
/// where the rows finally stand, that MP.10 counts (`counts_over_gate`),
/// as the matching test measures it (`check_held`). The solve holds the
/// routing's crossings, each counted alone, and the shapes drawn before
/// the routing that count over the gates (`Gate::counts_before`); this
/// holds what it doesn't place: a fill drawn after it, and a shape drawn
/// before the routing that moves with another row or frame than a placed
/// block's gates, which may stand elsewhere where the rows finally stand.
/// A placed block's group
/// that falls short before the routing is held to its inherited union, its
/// block's own metal, so that an unchanged shortfall passes and a worsened
/// one is refused.
pub fn check_held(
    held: &[Held],
    drawn: &[(String, Shape)],
    base_shapes: &[Shape],
) -> Result<(), Error> {
    for h in held {
        let counted: Vec<&Shape> = base_shapes
            .iter()
            .chain(drawn.iter().map(|(_, s)| s))
            .filter(|s| counts_over_gate(&s.layer, &s.net, Some(&h.own)))
            .collect();
        let mut union = BigInt::zero();
        for g in &h.gates {
            let parts: Vec<Rect> = counted
                .iter()
                .filter_map(|s| statements::clipped(&s.rect, &g.channel))
                .collect();
            union += union_held(
                &parts,
                &format!(
                    "{}: {}'s gate at {}: its area under other nets' conductors",
                    h.group, h.member, g.channel
                ),
            )?;
        }
        let one_percent = || &union * 100 <= h.area;
        let held_so = match h.ceiling {
            Ceiling::OnePercent => one_percent() || union <= h.fixed,
            Ceiling::Inherited => union <= h.fixed,
        };
        if held_so {
            continue;
        }
        let um2 = |v: &BigInt| format_g(to_float(v) / 1e6);
        let share = statements::quotient(&union, &h.area) * 100.0;
        let limit = match h.ceiling {
            Ceiling::OnePercent => "MP.10's 1 %".to_string(),
            Ceiling::Inherited => format!(
                "the {} um2 that its block's own drawing covers, as its group falls short \
                 before the routing, which the routing may not add to",
                um2(&h.fixed)
            ),
        };
        let placed = h.gates.first().map_or_else(String::new, placed_in);
        return Err(Error::Refused(format!(
            "{}: other nets' conductors cover {} um2 of {}'s {} um2 of gates{placed} as drawn, \
             {} %, past {limit}: what the solve doesn't hold stands over them, a shape drawn \
             before the routing that doesn't move with the gates' row and frame, where the rows \
             stand, or a fill that the lowering draws after the solve",
            h.group,
            um2(&union),
            h.member,
            um2(&h.area),
            format_general(share, 3),
        )));
    }
    Ok(())
}

#[cfg(test)]
#[path = "keep_off_tests.rs"]
mod tests;
