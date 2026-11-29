// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The layout's statements, as a script states them
//! (proposals/done/procedural_layouts.md, "Statements"): Stick's words, which
//! write what Stick's expansion writes, a spacing's, a width's and a same
//! metal's graph item named by its text and the layout's statement beside
//! it, `spacing`, `width`, `same_metal`, `least_spaces`, `no_end_pads`,
//! `clear`, `shield`, `allow_unrelated_conductors`, `abut`, `pins_at`,
//! `leave_open` and `cut_choices`; and
//! Python's statements of a choice that the graph leaves open, `order` and
//! `side`. A via's room for two cuts, `cuts`, is stated where a routing
//! word makes the via ([`state_cuts`]).
//!
//! Each statement is checked at its word's call as `Layout.state` checks it:
//! by its own check, in `stated_problem`'s words, as a statement's
//! constructor refuses it; then against the layout as it stands there, the
//! circuit, the rules, the rows placed or not, nothing drawn before them,
//! the statements before it and no lowering (`statements::stating`), but
//! for the checks against all of them, of the images of a net's single
//! cuts and relaxations, which the host makes after the run, as a script
//! may state a net's image after it ([`crate::checks`]). A same metal or a
//! waiver that names a placed block's group by its members' paths names a
//! block that the rows of cells place, as Stick's front end holds a
//! diagram's ([`placed_paths`]), checked once the rows are placed.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use buffa::MessageField;
use cell_rust_proto::ledare::OpenLayers;

use graph_rust_proto::ledare::routing::{Graph, SameMetal, Spacing, Width, same_metal};
use parameters_rust_proto::ledare::EdgePin;
use procedural_host::{
    Call, Diagnostic, Keywords, MessageValue, Place, Reading, described, known_keywords, listed,
    nearest, no_keywords, str_of, strs,
};
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::UnpackTuple;
use statements::{Coverage, Relaxed, Stated, Value as Written, Written as Statement};
use units_rust_proto::ledare::{Length, length};

use crate::handles::thing_of;
use crate::host::{Inputs, Layout, stating};
use crate::recorder::{AtVias, Goes, PathsStated, Recorder, Stating};
use crate::things::{Axis, Kind, Routing, Thing, origin};
use crate::words::{int_of, layout_call};

/// `items` as a statement holds them, a tuple of strs.
fn tuple(items: &[String]) -> Written {
    Written::tuple(items)
}

/// A str as a statement holds it.
fn text(item: &str) -> Written {
    Written::Str(item.into())
}

/// Whether `statement` is one that the rows draw by: a `least_spaces` of
/// the rows' poly or diffusion figures, which is stated before them.
fn draws_rows(statement: &Stated) -> bool {
    match statement {
        Stated::Relaxation(r) => {
            r.kind == Relaxed::LeastSpaces && r.layers.iter().any(|l| l == "poly" || l == "diff")
        }
        _ => false,
    }
}

/// States `statement` at the call: refused by its own check, in its words,
/// or by the layout's, in `Layout.state`'s; recorded, where it isn't stated
/// already, to go as `goes` says, or else where it goes by its kind. Gives
/// its record.
pub(crate) fn state(
    call: &Call,
    statement: &Statement,
    goes: Option<Goes>,
) -> starlark::Result<Stated> {
    let record = statements::typed(statement).map_err(|words| call.fail(words))?;
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    let rows = recorder.placed.as_ref().map(|p| p.checked.clone());
    let before = recorder.statements.clone();
    let count = before.len();
    let stated = stating(
        layout.inputs,
        rows.as_deref(),
        before,
        vec![record.clone()],
        false,
    )
    .map_err(|words| call.fail(words))?;
    if stated.len() > count {
        let goes = goes.unwrap_or(if draws_rows(&record) {
            Goes::Rows
        } else {
            Goes::Layout
        });
        recorder.statements = stated;
        recorder.origins.push(Stating {
            place: Some(call.place.clone()),
            field: None,
            goes,
        });
    }
    Ok(record)
}

/// States the two cuts of each via of `vias` that a word made with
/// `cuts`, a statement of two cuts at the via along its axis, each checked
/// as `Layout.state` checks it, which the `Expanded` writes as one statement
/// of each axis, at its vias in the order of their calls.
pub(crate) fn state_cuts(call: &Call, vias: &[std::sync::Arc<Thing>]) -> starlark::Result<()> {
    for via in vias {
        let Kind::Via(v) = &via.kind else {
            continue;
        };
        let Some(along) = v.cuts else {
            continue;
        };
        let statement = Statement::TwoCuts {
            at: tuple(std::slice::from_ref(&via.name)),
            along: text(along.word()),
        };
        state(
            call,
            &statement,
            Some(Goes::Cuts {
                via: via.name.clone(),
                along,
            }),
        )?;
    }
    Ok(())
}

/// The blocks whose matched group `devices` name by their members' paths
/// ("XC/M1", "X1/X3/M1", `statements::by_path`), each by its instance in
/// the layout's own cell, the path's first, sorted, each once, as Stick's
/// front end reads them (parts.rs, `unplaced_paths`).
fn path_blocks(devices: &[String]) -> Vec<String> {
    let blocks: BTreeSet<&str> = devices
        .iter()
        .filter(|d| statements::by_path(d))
        .filter_map(|d| d.split_once('/').map(|(block, _)| block))
        .collect();
    blocks.into_iter().map(String::from).collect()
}

/// The instances that the rows of cells of `recorder`, a run of the script
/// of `inputs`, place: those of each row of cells that `place_rows` took,
/// and of each subcell among a row's cells, those that the subcell owns, its
/// own rows of cells' and its callees', at every level, as its part holds them,
/// as Stick's front end reads a diagram's (parts.rs, `placed`): a subcell is
/// transparent, and a block that it places stands at its own path in the
/// cell of the layout that places the subcell.
fn placed_instances(recorder: &Recorder, inputs: &Inputs) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for row in recorder.rows.iter().filter(|row| row.taken) {
        let rows::native::Native::Instances(cells) = &row.row else {
            continue;
        };
        for cell in cells.names() {
            match row.subcells.iter().find(|s| s.name == cell) {
                Some(subcell) => found.extend(
                    inputs
                        .subcell(&subcell.name)
                        .and_then(|s| s.part.as_option())
                        .map(|part| part.instances.clone())
                        .unwrap_or_default(),
                ),
                None => {
                    found.insert(cell);
                }
            }
        }
    }
    found
}

/// Why `word`'s statement, which names a group of each of `blocks` by its
/// members' paths, can't be stated of the layout whose rows, placed, are
/// `recorder`'s, of a run of the script of `inputs`: a block that its rows of
/// cells don't place, nor the subcells that they place, at any level, as
/// Stick's front end refuses a diagram's (parts.rs, `unplaced_paths`), in a
/// subcell's run naming the subcell, as there. A statement covers its own
/// drawing, so it names a group of a block that its drawing places, as one
/// that named another's would hold a group that its routing may never reach.
/// None if it can be stated.
pub(crate) fn unplaced(
    word: &str,
    blocks: &[String],
    recorder: &Recorder,
    inputs: &Inputs,
) -> Option<String> {
    let placed = placed_instances(recorder, inputs);
    let block = blocks.iter().find(|b| !placed.contains(*b))?;
    Some(match inputs.part() {
        Some(part) => format!(
            "`{word}` in the subcell `{}` names a group of {block:?}, which it doesn't place: a \
             statement covers its own drawing, and names a group of a block that its rows of \
             cells place, or those of a subcell that it places",
            part.name
        ),
        None if !inputs.subcells().is_empty() => format!(
            "`{word}` names a group of {block:?}, which the script's rows of cells don't place, \
             nor its subcells: a statement covers its own drawing, and names a group of a block \
             that its rows of cells place, or those of a subcell that it places"
        ),
        None => format!(
            "`{word}` names a group of {block:?}, which the script's rows of cells don't place: \
             a statement covers its own drawing, and names a group of a block that its rows of \
             cells place"
        ),
    })
}

/// Holds the blocks whose group `devices`, of a call of `word`, name by
/// their members' paths to those that the script's rows of cells place
/// ([`unplaced`]): refused at the call where `place_rows` has placed the
/// rows; else recorded with the call's place, which the checks after the
/// run refuse it at ([`crate::checks`]), as the rows' instances are known
/// only once `place_rows` takes them.
fn placed_paths(call: &Call, word: &'static str, devices: &[String]) -> starlark::Result<()> {
    let blocks = path_blocks(devices);
    if blocks.is_empty() {
        return Ok(());
    }
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    if recorder.placed.is_some() {
        return match unplaced(word, &blocks, &recorder, layout.inputs) {
            Some(words) => Err(call.fail(words)),
            None => Ok(()),
        };
    }
    recorder.paths.push(PathsStated {
        word,
        blocks,
        place: call.place.clone(),
    });
    Ok(())
}

/// The nets, devices or layers of the argument `argument`, a list of strs,
/// which `wanted` says.
fn names(call: &Call, argument: &str, value: Value, wanted: &str) -> starlark::Result<Vec<String>> {
    strs(call, argument, value, wanted)
}

/// The keyword `keyword` of a call of `word`, which the word requires.
fn required<'v>(
    call: &Call,
    word: &str,
    keywords: &Keywords<'v>,
    keyword: &str,
) -> starlark::Result<Value<'v>> {
    keywords
        .get(keyword)
        .ok_or_else(|| call.fail(format!("`{word}` takes `{keyword} = `, which is left out")))
}

/// The reason of the keyword `why`, which the word requires.
fn why<'v>(call: &Call, word: &str, keywords: &Keywords<'v>) -> starlark::Result<&'v str> {
    let value = required(call, word, keywords, "why")?;
    str_of(
        call,
        "why",
        value,
        "the reason, a str, which the sign-off table names",
    )
}

/// Records the graph's item of a spacing, a width or a same metal, which
/// `item` writes, named by `record`'s text, with its provenance; refused
/// where its text is a name that a call took.
fn named_item(
    call: &Call,
    record: &Stated,
    item: impl FnOnce(&str, &mut crate::things::Routing),
) -> starlark::Result<()> {
    let name = record.to_string();
    let layout = Layout::of(call.host);
    let mut recorder = layout.recorder.borrow_mut();
    if let Some(place) = recorder.routing.named(&name) {
        return Err(call.fail(format!(
            "the statement {name} is stated twice, first at line {}",
            call.line(place)
        )));
    }
    recorder
        .routing
        .names
        .insert(name.clone(), call.place.clone());
    item(&name, &mut recorder.routing);
    Ok(())
}

/// The name of the thing of the argument `argument`, a node, a segment or a
/// rows' object, which a statement of a choice names, as an order names
/// them (`routing::ORDERED`).
fn item_of(call: &Call, argument: &str, value: Value) -> starlark::Result<String> {
    let wanted = "a node, a segment or a rows' object, a row's bound, a tap row's rail or a \
                  pin's support, of the routing";
    match thing_of(value) {
        Some(thing) if crate::routing::ORDERED.contains(&thing.word()) => Ok(thing.name.clone()),
        Some(thing) => Err(call.fail(format!(
            "`{argument}` is the {} `{}`: {wanted}",
            thing.word(),
            thing.name
        ))),
        None => Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value)))),
    }
}

/// What `no_end_pads`' `at` holds, as a refusal says it.
const AT: &str = "a list of vias, whose end pads it releases";

/// The names of the vias of `no_end_pads`' `at`, `value`, a list of one via
/// or more, sorted, each once, as Stick's expansion writes the vias of the
/// joins that its `at` names (expansion/written.rs, `no_end_pads_at`). A
/// via is named by its handle, a `via` or a `land`, an access's `landing`
/// or a collector's `taps` and `spine`: what the statement names is the
/// graph's via, which the handle is, where Stick's `at` names a join,
/// whose vias only its expansion knows. An empty list is refused, as it
/// would release nothing, where leaving `at` out releases every via.
fn vias_at(call: &Call, value: Value) -> starlark::Result<Vec<String>> {
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`at` is {}: {AT}", described(value))));
    };
    if list.content().is_empty() {
        return Err(call.fail(
            "`at` names no via, which releases nothing: name the vias whose end pads it \
             releases, or leave `at` out for every via",
        ));
    }
    let mut vias = Vec::new();
    for item in list.content() {
        match thing_of(*item) {
            Some(thing) if thing.word() == "via" => vias.push(thing.name.clone()),
            Some(thing) => {
                return Err(call.fail(format!(
                    "`at` holds the {} `{}`: {AT}",
                    thing.word(),
                    thing.name
                )));
            }
            None => return Err(call.fail(format!("`at` holds {}: {AT}", described(*item)))),
        }
    }
    vias.sort();
    vias.dedup();
    Ok(vias)
}

/// The statement of no end pads of `nets` on `layers` at the vias `at`,
/// for `why`.
fn at_statement(nets: &[String], layers: &[String], why: &str, at: &[String]) -> Statement {
    Statement::Relaxation {
        kind: Relaxed::NoEndPads,
        nets: tuple(nets),
        layers: tuple(layers),
        why: text(why),
        at: tuple(at),
    }
}

/// Each thing of `routing`'s graph, by its index, with the nets of the
/// terminals that it is joined to: through segments, a via's node, an
/// access's terminal, landing and escape, and a collector's contacts and
/// members, with a landing on the collector's track or between two vias.
pub(crate) fn thing_nets(routing: &Routing) -> Vec<BTreeSet<String>> {
    let things = &routing.things;
    let mut parent: Vec<usize> = (0..things.len()).collect();
    fn root(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    let mut join = |a: usize, b: usize| {
        let (ra, rb) = (root(&mut parent, a), root(&mut parent, b));
        parent[ra.max(rb)] = ra.min(rb);
    };
    for thing in things.iter().filter(|t| routing.holds(t)) {
        let joined: Vec<&Arc<Thing>> = match &thing.kind {
            Kind::Segment(s) => vec![&s.start, &s.end],
            Kind::Via(v) => {
                v.at.iter()
                    .chain(v.on.iter().flat_map(|on| on.things()))
                    .collect()
            }
            Kind::Access(a) => vec![&a.terminal, &a.landing, &a.escape],
            Kind::Collector(c) => c.contacts.iter().chain(&c.members).collect(),
            _ => Vec::new(),
        };
        for other in joined {
            join(thing.index, other.index);
        }
    }
    let mut nets: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    for thing in things {
        if let Kind::Terminal(t) = &thing.kind {
            let r = root(&mut parent, thing.index);
            nets.entry(r).or_default().insert(t.net.clone());
        }
    }
    (0..things.len())
        .map(|i| {
            let r = root(&mut parent, i);
            nets.get(&r).cloned().unwrap_or_default()
        })
        .collect()
}

/// Each via of `routing`'s graph, by name, with the nets of the terminals
/// that it is joined to ([`thing_nets`]).
fn via_nets(routing: &Routing) -> BTreeMap<String, BTreeSet<String>> {
    let nets = thing_nets(routing);
    routing
        .things
        .iter()
        .filter(|t| matches!(t.kind, Kind::Via(_)))
        .map(|t| (t.name.clone(), nets[t.index].clone()))
        .collect()
}

/// Each via of `vias`, with its group's name (via_choices.rs,
/// `mirror_groups`, the lowering's): the vias that a correspondence of
/// `graph` pairs, through others too, a pair of two vias each, a group
/// named by its least via.
fn mirror_groups(graph: &Graph, vias: &BTreeSet<String>) -> BTreeMap<String, String> {
    let mut group: BTreeMap<String, String> = vias.iter().map(|v| (v.clone(), v.clone())).collect();
    loop {
        let mut changed = false;
        for pair in graph.correspondences.iter().flat_map(|c| &c.pairs) {
            let (Some(a), Some(b)) = (group.get(&pair.first), group.get(&pair.second)) else {
                continue;
            };
            if a != b {
                let low = a.min(b).clone();
                let high = a.max(b).clone();
                for g in group.values_mut() {
                    if *g == high {
                        *g = low.clone();
                    }
                }
                changed = true;
            }
        }
        if !changed {
            return group;
        }
    }
}

/// The metals on which `statements`' `no_end_pads` release the end pads of
/// the via `via`, of net `net`, from `bottom` to `top` among `metals`, the
/// PDK's: each metal of its stack that one of them covers, by its nets,
/// its layers and its vias, those without `at` too (via_choices.rs,
/// `released_metals`).
fn released(
    statements: &[Stated],
    metals: &[String],
    (via, net, bottom, top): (&str, &str, &str, &str),
) -> Vec<String> {
    let at = |m: &str| metals.iter().position(|x| x == m);
    let (Some(low), Some(high)) = (at(bottom), at(top)) else {
        return Vec::new();
    };
    metals[low.min(high)..=low.max(high)]
        .iter()
        .filter(|metal| {
            statements.iter().any(|s| match s {
                Stated::Relaxation(r) => {
                    r.kind == Relaxed::NoEndPads
                        && (r.nets.is_empty() || r.nets.iter().any(|n| n == net))
                        && (r.layers.is_empty() || r.layers.contains(metal))
                        && (r.at.is_empty() || r.at.iter().any(|v| v == via))
                }
                _ => false,
            })
        })
        .cloned()
        .collect()
}

/// The nets of `vias`, each the one net that it is joined to by
/// `nets_of`, sorted, each once; or why one has none, or two.
fn nets_at(
    nets_of: &BTreeMap<String, BTreeSet<String>>,
    vias: &[String],
) -> Result<Vec<String>, String> {
    let mut nets: BTreeSet<String> = BTreeSet::new();
    for via in vias {
        let found = nets_of.get(via).cloned().unwrap_or_default();
        let mut each = found.iter();
        match (each.next(), each.next()) {
            (Some(net), None) => {
                nets.insert(net.clone());
            }
            (None, _) => {
                return Err(format!(
                    "the via `{via}` is joined to no terminal of the rows, so it has no net \
                     whose end pads the statement could release"
                ));
            }
            (Some(_), Some(_)) => {
                return Err(format!(
                    "the via `{via}` is joined to the nets {}, which short",
                    listed(&found.iter().map(String::as_str).collect::<Vec<_>>())
                ));
            }
        }
    }
    Ok(nets.into_iter().collect())
}

/// States each `no_end_pads` whose `at` lists vias (`Recorder::at_vias`),
/// once the script has run, of the nets that its vias are joined to,
/// sorted, each once, as Stick's front end names the nets of its joins.
/// The statements from the first of them on are checked again in the order
/// of their calls, each as `Layout.state` checks it against those before
/// it, so that a statement is refused where a diagram's would be, the
/// later of two that cover one line. Refused at its call: a via that is
/// joined to no terminal, or to two nets; a statement that the layout's
/// check refuses; and, as the lowering would refuse them only after its
/// solve (via_choices.rs, `end_pad_vias`), as G13 pads mirror images
/// alike or not at all, a via that an `at` lists whose image, by the
/// graph's correspondences of vias, none lists, and a group of images
/// whose end pads the statements release on unalike metals.
pub(crate) fn state_at_vias(inputs: &Inputs, recorder: &mut Recorder) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    let pending = std::mem::take(&mut recorder.at_vias);
    if pending.is_empty() {
        return failures;
    }
    let nets_of = via_nets(&recorder.routing);
    let rows = recorder.placed.as_ref().map(|p| p.checked.clone());
    // Each of them, with its record, where its nets and its own check hold.
    let mut deferred: Vec<(usize, Stated, Stating)> = Vec::new();
    for at in &pending {
        let record = nets_at(&nets_of, &at.vias).and_then(|nets| {
            statements::typed(&at_statement(&nets, &at.layers, &at.why, &at.vias))
        });
        match record {
            Ok(record) => deferred.push((
                at.position,
                record,
                Stating {
                    place: Some(at.place.clone()),
                    field: None,
                    goes: Goes::Layout,
                },
            )),
            Err(words) => failures.push(Diagnostic::at(&at.place, words)),
        }
    }
    // Every statement in the order of the calls, those before the first
    // of them as they were stated, the rest checked again.
    let first = deferred
        .iter()
        .map(|(k, _, _)| *k)
        .min()
        .unwrap_or(recorder.statements.len());
    let stated = std::mem::take(&mut recorder.statements);
    let origins = std::mem::take(&mut recorder.origins);
    let mut deferred = deferred.into_iter().peekable();
    let mut order: Vec<(Stated, Stating)> = Vec::new();
    for (k, item) in stated.into_iter().zip(origins).enumerate() {
        while let Some((_, record, stating)) = deferred.next_if(|(p, _, _)| *p == k) {
            order.push((record, stating));
        }
        order.push(item);
    }
    order.extend(deferred.map(|(_, record, stating)| (record, stating)));
    for (k, (record, stating)) in order.into_iter().enumerate() {
        if k < first {
            recorder.statements.push(record);
            recorder.origins.push(stating);
            continue;
        }
        let before = recorder.statements.clone();
        let count = before.len();
        match stating_check(inputs, rows.as_deref(), before, record) {
            Err(words) => failures.push(match &stating.place {
                Some(place) => Diagnostic::at(place, words),
                None => Diagnostic::nowhere(words),
            }),
            Ok(mut all) if all.len() > count => {
                recorder
                    .statements
                    .push(all.pop().expect("the statement stated"));
                recorder.origins.push(stating);
            }
            Ok(_) => {}
        }
    }
    failures.extend(images_released(inputs, recorder, &nets_of));
    failures
}

/// `stating` of `record` after `before`, but the images' check, which the
/// checks after the run make.
fn stating_check(
    inputs: &Inputs,
    rows: Option<&[statements::Row]>,
    before: Vec<Stated>,
    record: Stated,
) -> Result<Vec<Stated>, String> {
    stating(inputs, rows, before, vec![record], false)
}

/// The refusals of the mirror groups of the vias that `recorder`'s
/// statements of no end pads list (`state_at_vias`): a listed via whose
/// group's other vias none lists, at the first statement that lists it;
/// and a group whose vias the statements release on unalike metals, at
/// the first statement that lists one of them.
fn images_released(
    inputs: &Inputs,
    recorder: &Recorder,
    nets_of: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    let mut listed_by: BTreeMap<String, Place> = BTreeMap::new();
    for (statement, stating) in recorder.statements.iter().zip(&recorder.origins) {
        if let (Stated::Relaxation(r), Some(place)) = (statement, &stating.place)
            && r.kind == Relaxed::NoEndPads
        {
            for via in &r.at {
                listed_by
                    .entry(via.clone())
                    .or_insert_with(|| place.clone());
            }
        }
    }
    if listed_by.is_empty() {
        return failures;
    }
    let vias: BTreeMap<String, (String, String)> = recorder
        .routing
        .things
        .iter()
        .filter(|t| recorder.routing.holds(t))
        .filter_map(|t| match &t.kind {
            Kind::Via(v) => Some((t.name.clone(), (v.bottom.clone(), v.top.clone()))),
            _ => None,
        })
        .collect();
    let groups = mirror_groups(&recorder.routing.graph, &vias.keys().cloned().collect());
    let members = |group: &str| -> Vec<&String> {
        groups
            .iter()
            .filter(|(_, g)| *g == group)
            .map(|(v, _)| v)
            .collect()
    };
    for (via, place) in &listed_by {
        let Some(group) = groups.get(via) else {
            continue;
        };
        let missing: Vec<&str> = members(group)
            .into_iter()
            .filter(|w| !listed_by.contains_key(*w))
            .map(String::as_str)
            .collect();
        if !missing.is_empty() {
            failures.push(Diagnostic::at(
                place,
                format!(
                    "`at` lists `{via}` but no `no_end_pads` lists its image {}: list it too, \
                     as G13 pads mirror images alike or not at all",
                    listed(&missing)
                ),
            ));
        }
    }
    if !failures.is_empty() {
        return failures;
    }
    let metals = &inputs.tech().pdk().layout.metals;
    let mut checked: BTreeSet<&String> = BTreeSet::new();
    for (via, place) in &listed_by {
        let Some(group) = groups.get(via) else {
            continue;
        };
        if !checked.insert(group) {
            continue;
        }
        let each: Vec<(&String, Vec<String>)> = members(group)
            .into_iter()
            .map(|member| {
                let net = nets_of
                    .get(member)
                    .and_then(|n| n.iter().next())
                    .map_or("", String::as_str);
                let (bottom, top) = &vias[member];
                let item = (member.as_str(), net, bottom.as_str(), top.as_str());
                (member, released(&recorder.statements, metals, item))
            })
            .collect();
        if each.iter().all(|(_, r)| *r == each[0].1) {
            continue;
        }
        let said: Vec<String> = each
            .iter()
            .map(|(member, r)| {
                if r.is_empty() {
                    format!("`{member}` on none")
                } else {
                    format!("`{member}` on {}", r.join(" and "))
                }
            })
            .collect();
        failures.push(Diagnostic::at(
            place,
            format!(
                "the statements of no end pads release the end pads of mirror images \
                 unalike, {}: release them on the same metals, as G13 pads mirror images \
                 alike or not at all",
                said.join(", ")
            ),
        ));
    }
    failures
}

/// The relation of an order, or of a pad's side, as Python's statements
/// write it.
const RELATIONS: &str = "\"left of\", \"right of\", \"below\" or \"above\"";

/// The layout's statements.
#[starlark_module]
pub(crate) fn statement_words(builder: &mut GlobalsBuilder) {
    /// Wires of the nets `a` stand at least `times` each metal's least
    /// space from those of the nets `b`, from m2 up.
    fn spacing<'v>(
        #[starlark(require = pos)] a: Value<'v>,
        #[starlark(require = pos)] b: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "spacing")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "spacing", &keywords, &["times"])?;
        let a = names(&call, "a", a, "a list of nets, each a str")?;
        let b = names(&call, "b", b, "a list of nets, each a str")?;
        let times = int_of(
            &call,
            "times",
            required(&call, "spacing", &keywords, "times")?,
            "a whole number of times each metal's least space, an int",
        )?;
        let statement = Statement::Spaced {
            a: tuple(&a),
            b: tuple(&b),
            times: Written::Int(times),
        };
        let record = state(&call, &statement, None)?;
        named_item(&call, &record, |name, routing| {
            routing.graph.spacings.push(Spacing {
                name: name.to_string(),
                a,
                b,
                times,
                label: name.to_string(),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.spacings.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// The segments of the nets `nets` are `value` nm wide, on the metals
    /// from m2 up that `layers` names, or on every one; `value` None states
    /// nothing.
    fn width<'v>(
        #[starlark(require = pos)] nets: Value<'v>,
        #[starlark(require = pos)] value: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "width")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "width", &keywords, &["layers"])?;
        let nets = names(&call, "nets", nets, "a list of nets, each a str")?;
        if value.is_none() {
            return Ok(Value::new_none());
        }
        let nm = int_of(
            &call,
            "value",
            value,
            "the width, an int of nm, or None for none in the variant",
        )?;
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(given) => {
                let layers = names(&call, "layers", given, "a list of metals, each a str")?;
                if layers.is_empty() {
                    return Err(call.fail(
                        "`layers` names no metal: name a metal, or metals, from m2 up, or leave \
                         it out for every one",
                    ));
                }
                layers
            }
        };
        let statement = Statement::Widened {
            nets: tuple(&nets),
            nm: Written::Int(nm),
            layers: tuple(&layers),
        };
        let record = state(&call, &statement, None)?;
        named_item(&call, &record, |name, routing| {
            routing.graph.widths.push(Width {
                name: name.to_string(),
                nets,
                nm,
                layers,
                label: name.to_string(),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.widths.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// The same metal over the gates of the matched devices `devices`, no
    /// metal over them (`coverage = "none"`) or the same share of each one's
    /// gates under each metal (`"equal"`): the layout's own devices by
    /// their names, or a placed block's group by its members' paths,
    /// "XC/M1", of a block that the rows of cells place ([`placed_paths`]).
    fn same_metal<'v>(
        #[starlark(require = pos)] devices: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "same_metal")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "same_metal", &keywords, &["coverage"])?;
        let devices = names(&call, "devices", devices, "a list of devices, each a str")?;
        let coverage = required(&call, "same_metal", &keywords, "coverage")?;
        let coverage = str_of(&call, "coverage", coverage, "\"none\" or \"equal\"")?;
        let statement = Statement::SameMetal {
            members: tuple(&devices),
            coverage: text(coverage),
        };
        let record = state(&call, &statement, None)?;
        placed_paths(&call, "same_metal", &devices)?;
        let Stated::SameMetal(stated) = &record else {
            return Err(call.fail("a same metal's record is of another kind, a fault of Ledare's"));
        };
        // A subcell states the same metal of its own rows' devices alone,
        // which its cut's check holds once its function has run (plan.rs).
        Layout::of(call.host)
            .recorder
            .borrow_mut()
            .same_metals
            .push((
                devices.clone(),
                stated.coverage == Coverage::Nothing,
                call.place.clone(),
            ));
        let coverage = match stated.coverage {
            Coverage::Nothing => same_metal::Coverage::NONE,
            Coverage::Equal => same_metal::Coverage::EQUAL,
        };
        named_item(&call, &record, |name, routing| {
            routing.graph.same_metals.push(SameMetal {
                name: name.to_string(),
                members: devices,
                coverage: buffa::EnumValue::from(coverage),
                ..Default::default()
            });
            let what = format!("the statement {name}");
            routing.same_metals.push(origin(name, &call.place, &what));
        })?;
        Ok(Value::new_none())
    }

    /// Two nets' metal on the layers `layers` may stand at the PDK's least
    /// space, for `why`; with `nets`, only where one of the two is of
    /// them. `"poly"` or `"diff"`, with no nets and no metal, keeps the
    /// rows' own figures at the least, and is stated before `place_rows`.
    fn least_spaces<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "least_spaces")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "least_spaces", &keywords, &["nets", "layers", "why"])?;
        let nets = match keywords.given("nets") {
            None => Vec::new(),
            Some(value) => names(&call, "nets", value, "a list of nets, each a str")?,
        };
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(value) => names(&call, "layers", value, "a list of layers, each a str")?,
        };
        let why = why(&call, "least_spaces", &keywords)?;
        let rows_figure = layers.iter().find(|l| *l == "poly" || *l == "diff");
        if let Some(figure) = rows_figure {
            let layout = Layout::of(call.host);
            let placed = layout
                .recorder
                .borrow()
                .placed
                .as_ref()
                .map(|p| p.place.clone());
            if let Some(placed) = placed {
                return Err(call.fail(format!(
                    "`least_spaces` of `{figure}` keeps the rows' figures at the least, but the \
                     rows were placed at line {}: state it before `place_rows`",
                    call.line(&placed)
                )));
            }
        }
        let statement = Statement::Relaxation {
            kind: Relaxed::LeastSpaces,
            nets: tuple(&nets),
            layers: tuple(&layers),
            why: text(why),
            // A NoEndPads's vias; no other kind names any.
            at: tuple(&[]),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The routing's vias of the nets `nets` keep no end pads on the metals
    /// `layers`, for `why`: every net, or every metal, where either is
    /// left out. With `at`, a list of vias, in place of `nets`, only those
    /// vias' pads, on their nets, which the host finds once the script has
    /// run ([`state_at_vias`]), as Stick's front end takes the nets of the
    /// joins that its `at` names.
    fn no_end_pads<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "no_end_pads")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(
            &call,
            "no_end_pads",
            &keywords,
            &["nets", "layers", "at", "why"],
        )?;
        let nets = match keywords.given("nets") {
            None => Vec::new(),
            Some(value) => names(&call, "nets", value, "a list of nets, each a str")?,
        };
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(value) => names(&call, "layers", value, "a list of metals, each a str")?,
        };
        // An `at` given None is refused, not taken as left out, which
        // would release every via.
        let at = match keywords.get("at") {
            None => None,
            Some(value) => Some(vias_at(&call, value)?),
        };
        if at.is_some() && keywords.get("nets").is_some() {
            return Err(call.fail(
                "`no_end_pads` takes `nets` or `at`, not both: the vias that `at` lists are \
                 of their own nets, which the statement names",
            ));
        }
        let why = why(&call, "no_end_pads", &keywords)?;
        let Some(at) = at else {
            let statement = Statement::Relaxation {
                kind: Relaxed::NoEndPads,
                nets: tuple(&nets),
                layers: tuple(&layers),
                why: text(why),
                at: tuple(&[]),
            };
            state(&call, &statement, None)?;
            return Ok(Value::new_none());
        };
        // Its own check now, with no nets yet; the layout's once the vias'
        // nets are known.
        let statement = at_statement(&[], &layers, why, &at);
        statements::typed(&statement).map_err(|words| call.fail(words))?;
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        let position = recorder.statements.len();
        recorder.at_vias.push(AtVias {
            vias: at,
            layers,
            why: why.to_string(),
            place: call.place.clone(),
            position,
        });
        Ok(Value::new_none())
    }

    /// No wire or column passes over the row `first`, or over every row
    /// from `first` to `last` of `place_rows`' list, but those of the nets
    /// that their own transistors and rails are on.
    fn clear<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "clear")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "clear", &keywords, &["last"])?;
        let first = str_of(&call, "first", first, "a row's name, a str")?.to_string();
        let last = match keywords.given("last") {
            None => first.clone(),
            Some(value) => {
                str_of(&call, "last", value, "a row's name, a str, or None")?.to_string()
            }
        };
        let layout = Layout::of(call.host);
        let names = layout.recorder.borrow().placed.as_ref().map(|p| {
            p.checked
                .iter()
                .map(|r| r.name.clone())
                .collect::<Vec<String>>()
        });
        let rows = match names {
            // Before the rows, the layout's check refuses it.
            None if first == last => vec![first],
            None => vec![first, last],
            Some(names) => {
                let at = |name: &str, argument: &str| match names.iter().position(|n| n == name) {
                    Some(at) => Ok(at),
                    None => {
                        let hint = nearest(name, names.iter().map(String::as_str))
                            .map_or_else(String::new, |near| format!(": the nearest is `{near}`"));
                        Err(call.fail(format!(
                            "`{argument}` is {name:?}, which is no row of `place_rows`' list{hint}"
                        )))
                    }
                };
                let (a, b) = (at(&first, "first")?, at(&last, "last")?);
                names[a.min(b)..=a.max(b)].to_vec()
            }
        };
        state(&call, &Statement::Cleared { rows: tuple(&rows) }, None)?;
        Ok(Value::new_none())
    }

    /// Along each column of `net` on m3 or above, the nearest metal on each
    /// side that isn't `net`'s is of the supply or ground `by`.
    fn shield<'v>(
        #[starlark(require = pos)] net: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "shield")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "shield", &keywords, &["by"])?;
        let net = str_of(&call, "net", net, "a net's name, a str")?;
        let by = required(&call, "shield", &keywords, "by")?;
        let by = str_of(&call, "by", by, "a supply's or ground's net, a str")?;
        let statement = Statement::Shielded {
            net: text(net),
            by: text(by),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The lowering doesn't keep other nets' routing off the gates of the
    /// matched group `devices`, all its members, for `why`: the layout's
    /// own devices by their names, or a placed block's group by its
    /// members' paths, "XC/M1", of a block that the rows of cells place
    /// ([`placed_paths`]).
    fn allow_unrelated_conductors<'v>(
        #[starlark(require = pos)] devices: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "allow_unrelated_conductors")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "allow_unrelated_conductors", &keywords, &["why"])?;
        let devices = names(&call, "devices", devices, "a list of devices, each a str")?;
        let why = why(&call, "allow_unrelated_conductors", &keywords)?;
        let statement = Statement::AllowUnrelatedConductors {
            members: tuple(&devices),
            why: text(why),
        };
        state(&call, &statement, None)?;
        placed_paths(&call, "allow_unrelated_conductors", &devices)?;
        // A subcell's waiver covers its own drawing, which its cut's check
        // holds once its function has run (plan.rs).
        Layout::of(call.host)
            .recorder
            .borrow_mut()
            .waivers
            .push((devices, call.place.clone()));
        Ok(Value::new_none())
    }

    /// The cell abuts its neighbours on the edges `edges`, "top",
    /// "bottom", "left" or "right" (`Layout.abut`).
    fn abut<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "abut")?;
        no_keywords(&call, "abut", kwargs)?;
        if args.items.is_empty() {
            return Err(call
                .fail("`abut` names an edge or more, \"top\", \"bottom\", \"left\" or \"right\""));
        }
        let wanted = "\"top\", \"bottom\", \"left\" or \"right\", an edge of the cell";
        let mut edges = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("edge {}", i + 1);
            let edge = str_of(&call, &argument, *value, wanted)?;
            if !["top", "bottom", "left", "right"].contains(&edge) {
                return Err(call.fail(format!("`{argument}` is {}: {wanted}", value.to_repr())));
            }
            edges.push(edge.to_string());
        }
        let layout = Layout::of(call.host);
        let mut recorder = layout.recorder.borrow_mut();
        for edge in edges {
            if !recorder.abut.contains(&edge) {
                recorder.abut.push(edge);
            }
        }
        Ok(Value::new_none())
    }

    /// The ports' pins stand where `pins` says along their edges, each a
    /// `ledare.EdgePin` of the parameters, `p().pins` (`Layout.pins_at`):
    /// each a port's of the module that declares an edge, placed once over
    /// every call, on the grid, as `Layout.pins_at` checks it
    /// (`statements::pin_problem`, `pin_grid_problem`).
    fn pins_at<'v>(
        #[starlark(require = pos)] pins: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "pins_at")?;
        no_keywords(&call, "pins_at", kwargs)?;
        // A subcell states none, which its cut's check refuses at the call
        // once its function has run (plan.rs), as its pins are its placer's
        // to join, its part's ports, at no edge of the block's.
        let layout = Layout::of(call.host);
        layout
            .recorder
            .borrow_mut()
            .pins_at_calls
            .push(call.place.clone());
        if layout.subcell {
            return Ok(Value::new_none());
        }
        let wanted = "a list of the parameters' pins, as `p()` reads a repeated `ledare.EdgePin` \
                      field";
        let Some(list) = ListRef::from_value(pins) else {
            return Err(call.fail(format!("`pins` is {}: {wanted}", described(pins))));
        };
        // Each pin checked as `Layout.pins_at` checks it, against those of
        // the calls before and those before it in this one.
        let inputs = layout.inputs;
        let mut placed: Vec<String> = (layout.recorder.borrow().pins_at.iter())
            .map(|pin| pin.port.clone())
            .collect();
        let mut found = Vec::new();
        for item in list.content() {
            let pin = MessageValue::from_value(*item)
                .filter(|m| m.0.full_name == "ledare.EdgePin")
                .ok_or_else(|| call.fail(format!("`pins` holds {}: {wanted}", described(*item))))?;
            let port = match pin.0.fields.get("port") {
                Some(Reading::Str(port)) => port.clone(),
                _ => String::new(),
            };
            let at = match pin.0.fields.get("at") {
                Some(Reading::Int(at)) => Some(*at),
                _ => None,
            };
            let block = &inputs.package().top;
            let refused =
                statements::pin_problem(inputs.module(), block, &port, &placed, at.is_some())
                    .or_else(|| {
                        at.and_then(|at| {
                            statements::pin_grid_problem(&port, at, inputs.tech().grid())
                        })
                    });
            if let Some(words) = refused {
                return Err(call.fail(words));
            }
            let Some(at) = at else {
                return Err(call.fail("a pin's place passed its check unread, a fault of Ledare's"));
            };
            placed.push(port.clone());
            found.push(EdgePin {
                port,
                at: MessageField::some(Length {
                    value: Some(length::Value::Nm(at)),
                    ..Default::default()
                }),
                ..Default::default()
            });
        }
        layout.recorder.borrow_mut().pins_at.extend(found);
        Ok(Value::new_none())
    }

    /// The cell leaves the layers `layers` open for what places it, for
    /// `why`, as a stick diagram's `leave_open` states it: its own fill
    /// draws no squares and no mark over its box on them, so that a parent
    /// may route and fill over it there (`Layout.leave_open`). Refused as
    /// Stick's front end refuses a diagram's: a call that names no layer,
    /// a layer that the PDK doesn't draw, one left open twice, by one call
    /// or two, and a reason left out or blank.
    fn leave_open<'v>(
        #[starlark(args)] args: UnpackTuple<Value<'v>>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "leave_open")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "leave_open", &keywords, &["why"])?;
        if args.items.is_empty() {
            return Err(call.fail(
                "`leave_open` names no layer: name a layer or more that the PDK draws, each a str",
            ));
        }
        let why = why(&call, "leave_open", &keywords)?;
        if why.trim().is_empty() {
            return Err(call.fail(
                "a blank `why`: say why the layers stay open, which a reader of the script reads",
            ));
        }
        let layout = Layout::of(call.host);
        let tech = layout.inputs.tech();
        let mut recorder = layout.recorder.borrow_mut();
        let mut layers: Vec<String> = Vec::new();
        for (i, value) in args.items.iter().enumerate() {
            let argument = format!("layer {}", i + 1);
            let layer = str_of(&call, &argument, *value, "a layer's name, a str")?;
            if !tech.has(layer) {
                return Err(call.fail(format!("{} draws no {layer:?}", tech.name())));
            }
            if layers.iter().any(|l| l == layer) {
                return Err(call.fail(format!(
                    "{layer:?} is left open twice: name each layer once, in one `leave_open`"
                )));
            }
            let before = recorder
                .open_layers
                .iter()
                .find(|(opened, _)| opened.layers.iter().any(|l| l == layer));
            if let Some((_, place)) = before {
                return Err(call.fail(format!(
                    "{layer:?} is left open twice, first at line {}: name each layer once, in \
                     one `leave_open`",
                    call.line(place)
                )));
            }
            layers.push(layer.to_string());
        }
        let opened = OpenLayers {
            layers,
            why: why.to_string(),
            ..Default::default()
        };
        recorder.open_layers.push((opened, call.place.clone()));
        Ok(Value::new_none())
    }

    /// A smaller solve of the vias' cuts, in which each group of vias
    /// chooses between one cut and two along the wires' axis only:
    /// `"heuristic"`, as a stick diagram states it.
    fn cut_choices<'v>(
        #[starlark(require = pos)] mode: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "cut_choices")?;
        no_keywords(&call, "cut_choices", kwargs)?;
        let wanted = "\"heuristic\", the smaller solve, as a stick diagram states it";
        let mode = str_of(&call, "mode", mode, wanted)?;
        if mode == "auto" {
            return Err(call.fail(
                "`mode` is \"auto\", the lowering's default, which a script states by stating \
                 none: `cut_choices` takes \"heuristic\", as a stick diagram's does",
            ));
        }
        if mode != "heuristic" {
            return Err(call.fail(format!("`mode` is {mode:?}: {wanted}")));
        }
        let statement = Statement::CutChoices { mode: text(mode) };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The value of an order that the graph leaves open: the things
    /// `first` and `second`, nodes, segments or rows' objects, `first`
    /// `relation` `second` on `layers`, or on every layer.
    fn order<'v>(
        #[starlark(require = pos)] first: Value<'v>,
        #[starlark(require = pos)] second: Value<'v>,
        #[starlark(require = pos)] relation: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "order")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "order", &keywords, &["layers"])?;
        let first = item_of(&call, "first", first)?;
        let second = item_of(&call, "second", second)?;
        let relation = str_of(&call, "relation", relation, RELATIONS)?;
        let layers = match keywords.given("layers") {
            None => Vec::new(),
            Some(value) => names(&call, "layers", value, "a list of layers, each a str")?,
        };
        let statement = Statement::Ordered {
            first: text(&first),
            second: text(&second),
            relation: text(relation),
            layers: tuple(&layers),
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }

    /// The side of a shape of `other`, a node, a segment, a rows' object or
    /// "existing geometry", that the pads of the via `via` on `layer` stand
    /// on, `via` `relation` `other`: of its shape at place `shape` among
    /// them, where it holds several there.
    fn side<'v>(
        #[starlark(require = pos)] via: Value<'v>,
        #[starlark(require = pos)] other: Value<'v>,
        #[starlark(require = pos)] relation: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = layout_call(eval, "side")?;
        let keywords = Keywords::new(kwargs);
        known_keywords(&call, "side", &keywords, &["layer", "shape"])?;
        let via = match thing_of(via) {
            Some(thing) if thing.word() == "via" => thing.name.clone(),
            Some(thing) => {
                return Err(call.fail(format!(
                    "`via` is the {} `{}`: a via, whose pads stand on a side",
                    thing.word(),
                    thing.name
                )));
            }
            None => {
                return Err(call.fail(format!(
                    "`via` is {}: a via, whose pads stand on a side",
                    described(via)
                )));
            }
        };
        let other = match other.unpack_str() {
            Some("existing geometry") => "existing geometry".to_string(),
            Some(word) => {
                return Err(call.fail(format!(
                    "`other` is {word:?}: a node, a segment or a rows' object, or \"existing \
                     geometry\", the shapes that no object holds"
                )));
            }
            None => item_of(&call, "other", other)?,
        };
        let relation = str_of(&call, "relation", relation, RELATIONS)?;
        let layer = required(&call, "side", &keywords, "layer")?;
        let layer = str_of(&call, "layer", layer, "the pads' layer, a str")?;
        let shape = match keywords.given("shape") {
            None => None,
            Some(value) => Some(Written::Int(int_of(
                &call,
                "shape",
                value,
                "the shape's place among the item's, an int from 0, or None",
            )?)),
        };
        let statement = Statement::Sided {
            via: text(&via),
            other: text(&other),
            relation: text(relation),
            layer: text(layer),
            shape,
        };
        state(&call, &statement, None)?;
        Ok(Value::new_none())
    }
}

/// The axes of the statements of two cuts that `origins` record, each with
/// its vias in the order of their calls, the axes in the order of their
/// first vias.
pub(crate) fn two_cuts(origins: &[Stating]) -> Vec<(Axis, Vec<String>)> {
    let mut found: Vec<(Axis, Vec<String>)> = Vec::new();
    for stating in origins {
        let Goes::Cuts { via, along } = &stating.goes else {
            continue;
        };
        match found.iter_mut().find(|(axis, _)| axis == along) {
            Some((_, vias)) => vias.push(via.clone()),
            None => found.push((*along, vec![via.clone()])),
        }
    }
    found
}

#[cfg(test)]
#[path = "stating_tests.rs"]
mod tests;
