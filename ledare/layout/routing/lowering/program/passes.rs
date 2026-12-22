// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The passes of a lowering, run by the program's entries
//! (decisions/routing.md, "The lowering is a pure function from
//! data to data, ..."). A first request (`first`), a drawing request
//! (`drawing`), a failed lowering's room (`room_of`) and the room that a
//! request needs (`needed_room`) each run their preamble, the checks of the
//! request that come before any pass (`current`, `unreserved`, the rules
//! built from the request's PDK descriptor, `stated_orders`,
//! `stated_alike`), and their passes (`assembly::lower`), whose events, and
//! each metric's, go to their trace (`traces::Recorder`), each metric held
//! to the limits that the program was given (`metric::Limits`): a first
//! request its single-cut pass, which finds the vias whose connections may be by
//! one cut and their choices (`choices_of`), and its decide pass, which
//! decides them or, where it leaves every row where it stands or nothing is
//! open, draws, through its draw pass; a drawing request its draw pass
//! alone, each draw pass drawing the decide pass's point, which it checks
//! against its rows, solving nothing; each drawing with its check of single
//! cuts (`drew_checked`) and
//! its choices' values, the orders' and the gaps' beside the rooms'
//! (`with_choices`), and each drawing and decision with the CP-SAT work of
//! its passes, which the recorder adds up as each begins (`Recorder::pass`,
//! `Recorder::work`), a drawing request's first request's, which its
//! decision carries, before its own; and a room its builds and the least
//! gaps at which they hold (`reported`, `lowest_room`). A failure on the
//! way is the program's result (`Failure`); a room's build goes on only
//! past a conflict of its constraints (`room_failed`), after which the
//! room's result is no room, or the room of the build that it falls back
//! to, and ends at any other failure, which is its result. An error that is
//! none of the lowering's failures is a bug's, a panic, after which the
//! program writes no result.

use std::collections::{BTreeSet, HashMap, HashSet};

pub use assembly::release_context;
use assembly::{Built, How};
use exact::Ordered;
use failures::{ConstraintFailure, Failure, InvalidKind, Lead, RefusedKind};
use graph_order::UNHELD;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node};
use ledare_literals::quoted;
use lowered_rows::{Object, Rows};
use metric::{Limits, Solver};
use open_orders::held_as_drawn;
use request::{BoundLine, Drawing, LineSource, MirrorSource, Placed, Request, RoomRequest};
use results::{
    Clusters, Crossing, CutChoice, DecidedBounds, Decision, Discovery, Drawn, Found, Objective,
    OrderTaken, Room, RuledOutPair, SideDecided, Work,
};
use shapes::Shape;
use tech::Tech;
use traces::{Events, Recorder, Untraced};
use work::Pass;

/// What an entry gives, which the program writes as its result: what a
/// request drew, its decision, a room, or no room.
#[derive(Clone, Debug)]
pub enum Lowered {
    Drawn(Box<Drawn>),
    Decision(Box<Decision>),
    Room(Box<Room>),
    NoRoom,
}

/// Why an entry gave nothing: it failed, which the program's result holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Stopped {
    Failed(Box<Failure>),
}

/// The lowering's refusal of a request, in its words (a `LayoutError`).
fn refused(text: String) -> Stopped {
    Stopped::Failed(Box::new(Failure::Refused {
        kind: RefusedKind::Request,
        text,
    }))
}

/// The failure of the rules' `error`: a `TechError`, which the result
/// holds; else a bug's.
fn rules_failed(error: tech::Error) -> Stopped {
    match error {
        tech::Error::Rules(text) => Stopped::Failed(Box::new(Failure::Invalid {
            kind: InvalidKind::TechError,
            text,
        })),
        // A length past 64 bits or a tap distance with no step (`Overflow`,
        // `NoStep`), a bug's; a grid of 0 (`NoGrid`) can't be, as `rules`
        // refuses the grid first.
        other => panic!("the rules' {other}"),
    }
}

/// What a lowering's `error` raises out of the entry, as the program's
/// result holds it: a refusal, an UnspecifiedGeometry, a ConstraintError
/// with the orders and the crossings that the lowering gave it, the
/// metric's other failures (an Unanchored, a BoxDependent, a work limit or
/// the budget run out, a fault), or the rules'. A work limit names `pass`,
/// the pass whose metric met it, which the entry knows and the metric
/// doesn't, and what the pass left open where its solve or its proof met
/// it (`assembly::Error::Limited`).
fn failed(error: assembly::Error, pass: Pass) -> Stopped {
    let failure = match error {
        assembly::Error::Layout(text) | assembly::Error::Budget(text) => Failure::Refused {
            kind: RefusedKind::Request,
            text,
        },
        assembly::Error::Geometry(text) => Failure::Refused {
            kind: RefusedKind::Geometry,
            text,
        },
        assembly::Error::Constraint {
            error:
                metric::Error::Constraint {
                    held,
                    reason,
                    conflict,
                },
            orders,
            crossings,
            unheld,
        } => {
            // What the failure's message can't hold, in the order in which it
            // takes its values, refused there (messages.py's
            // `_constraint_unheld`): a conflict's row's bound, then a
            // crossing's band, past 64 bits.
            match unheld.or_else(|| crossings.as_ref().and_then(results::band_unheld)) {
                Some(text) => Failure::Refused {
                    kind: RefusedKind::Request,
                    text,
                },
                None => Failure::Constraint(ConstraintFailure {
                    held,
                    conflict: conflict.map(|c| *c),
                    reason,
                    lead: Lead::Conflict,
                    notes: Vec::new(),
                    orders,
                    crossings,
                }),
            }
        }
        assembly::Error::Constraint { error, .. } | assembly::Error::Metric(error) => match error {
            metric::Error::Unanchored(names) => Failure::Unanchored(names),
            metric::Error::BoxDependent(names) => Failure::BoxDependent(names),
            metric::Error::WorkLimit(limited) | metric::Error::OutOfBudget(limited) => {
                Failure::WorkLimit {
                    pass,
                    limited: *limited,
                    open: None,
                }
            }
            metric::Error::Fault(text) => Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            },
            metric::Error::Refused(text) => Failure::Refused {
                kind: RefusedKind::Request,
                text,
            },
            metric::Error::Constraint { .. } => unreachable!("a ConstraintError, matched above"),
        },
        assembly::Error::Limited { limited, open } => Failure::WorkLimit {
            pass,
            limited: *limited,
            open: Some(*open),
        },
        assembly::Error::Unproven(unproven) => Failure::Unproven(*unproven),
        assembly::Error::Cell(text) => Failure::Invalid {
            kind: InvalidKind::CellError,
            text,
        },
        assembly::Error::Rules(error) => return rules_failed(error),
    };
    Stopped::Failed(Box::new(failure))
}

/// What a room's build gives of a lowering's `error`: a conflict of its
/// constraints, the one failure that more room could cure, which the build
/// goes on past (`Ok`: no room, or the room of what it falls back to); any
/// other ends the room's entry with it, at its kind and in its words, as
/// the program's result holds it (`failed`), a work limit the room's pass's,
/// whichever pass its build makes again: a refusal of the request, a
/// fault, a work limit, the rules' or a cell's, and geometry that the
/// build leaves undetermined, unanchored or decided by the box, none of
/// which more room cures, and past which a room would say nothing of it
/// (decisions/routing.md, "A room's search and its builds go on
/// only past a conflict of the constraints, ...").
fn room_failed(error: assembly::Error) -> Result<(), Stopped> {
    match error {
        assembly::Error::Constraint { .. } => Ok(()),
        error => Err(failed(error, Pass::Room)),
    }
}

/// The lowering's first request: refused where its pins and objects are of
/// the rows as they stood before a lowering placed them again (`current`),
/// or it names a node, a segment or an object as the lowering names its
/// own (`unreserved`); its rules built from its PDK descriptor (`rules`),
/// its graph with the orders that the layout states (`stated_orders`) and
/// the gaps that the statements hold equal (`stated_alike`); its single-cut
/// pass (`choices_of`), every via one cut and every gap free, completing
/// the graph's open orders, which finds the choices of the vias' cuts; and
/// its decide pass (`lower_decided`), each choice every way of its cuts,
/// each metric held to `limits`, its events going to `events`; what it
/// drew, with its choices' values (`with_choices`), or what it decided,
/// each with the CP-SAT work of its passes.
pub fn first(
    request: &Request,
    limits: Limits,
    events: &mut dyn Events,
) -> Result<Lowered, Stopped> {
    let objects = request.objects.clone().unwrap_or_default();
    current(request, &request.pins, &objects).map_err(refused)?;
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let alike = least_gaps::stated_alike(request.placed.native_rows.as_ref(), &request.stated)
        .map_err(refused)?;
    if !request.graph.sites.is_empty() {
        let parts = sited_parts(&request.parts, &request.graph);
        let recorder = Recorder::limited(metric::Native, limits, events).parted(&parts);
        return sites_first(request, &alike, &tech, &recorder);
    }
    let recorder = Recorder::limited(metric::Native, limits, events).parted(&request.parts);
    let (stated, used) = open_orders::stated_orders(request, &request.graph, &objects);
    recorder.pass(Pass::SingleCut);
    let found = choices_of(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &alike,
        &tech,
        &recorder,
    )
    .map_err(|error| failed(error, Pass::SingleCut))?;
    let drawn = match lower_decided(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        (&found.choices, &found.stated),
        &alike,
        &tech,
        &recorder,
    )? {
        Decided::Decided(decided) => {
            return Ok(Lowered::Decision(Box::new(decision(
                *decided,
                &found,
                recorder.work(),
            )?)));
        }
        Decided::Drawn(drawn) => drawn,
    };
    let drawn = Drawn {
        discovery: found.discovery().then(&drawn.discovery.passes),
        ..*drawn
    };
    let drawn = drew_checked(
        request,
        &stated,
        &request.pins,
        &drawn,
        &found.nodes,
        &found.targets,
        &found.stated,
        &tech,
    )?;
    let drawn = Drawn {
        orders_found: used,
        work: recorder.work(),
        ..drawn
    };
    let rows = request.placed.native_rows.as_ref();
    Ok(Lowered::Drawn(Box::new(with_choices(
        drawn,
        rows.zip(rows),
    )?)))
}

/// A first request whose graph has construction sites (`sites_first`;
/// proposals/done/lowering_construction_choices.md, §2): validates sites and
/// object shadowing, runs one unconditional base census (with fallback and
/// `site_nets` coverage), solves all orbits' alternatives jointly in one
/// `site_decide::decided` pass, materializes the winning plain graph and
/// resolved statements, and hands the projected decision directly to
/// `Lowered::Decision` or `draw_pass` (no second decide solve).
fn sites_first(
    request: &Request,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'_>,
) -> Result<Lowered, Stopped> {
    let checked = sites::checked(&request.graph).map_err(refused)?;
    checked
        .objects_checked(site_object_names(request, None))
        .map_err(refused)?;
    let base = site_base(request, &checked)?;
    let objects = base.objects.clone().unwrap_or_default();
    let (base_graph, _) = open_orders::stated_orders(&base, &base.graph, &objects);
    recorder.pass(Pass::SingleCut);
    let base_census = census(&base, &base_graph, Some(&checked), alike, tech, recorder)?;
    let every_base: Vec<CutChoice> = base_census
        .choices
        .iter()
        .map(CutChoice::every_way)
        .collect();
    recorder.pass(Pass::Decide);
    let given = assembly::site_decide::Given {
        request,
        sites: &checked,
        base: &base,
        graph: &base_graph,
        pins: &request.pins,
        objects: request.objects.as_ref(),
        every: &every_base,
        targets: &base_census.targets,
        alike,
        tech,
        room: None,
    };
    let projected = assembly::site_decide::decided(&given, recorder.clone())
        .map_err(|error| failed(error, Pass::Decide))?;
    let chosen_pairs: Vec<(String, String)> = projected
        .site_choices
        .iter()
        .map(|(s, a)| (s.clone(), a.clone()))
        .collect();
    let release = assembly::release_context(tech, &request.pins);
    let (plain_raw, plain_stated) = sites::materialized(
        &checked,
        &request.stated,
        &chosen_pairs,
        true,
        Some(&release),
    )
    .map_err(refused)?;
    let plain = Request {
        graph: plain_raw,
        stated: plain_stated,
        ..request.clone()
    };
    let plain_objects = plain.objects.clone().unwrap_or_default();
    let (plain_graph, used) = open_orders::stated_orders(&plain, &plain.graph, &plain_objects);
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &plain_graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let mut merged_choices: Vec<CutChoice> = base_census
        .choices
        .iter()
        .filter(|c| !projected.dropped_choices.contains(&c.name))
        .cloned()
        .collect();
    merged_choices.extend(projected.choices.iter().cloned());
    let mut merged_targets: Ordered<String, BTreeSet<String>> = Ordered::new();
    for (v, cuts) in base_census.targets.iter() {
        let kept: BTreeSet<String> = match projected.dropped_targets.get(v.as_str()) {
            Some(lost) => cuts.difference(lost).cloned().collect(),
            None => cuts.clone(),
        };
        if !kept.is_empty() {
            merged_targets.insert(v.clone(), kept);
        }
    }
    for (v, cuts) in projected.targets.iter() {
        merged_targets.insert(v.clone(), cuts.clone());
    }
    let mut merged_stated = base_census.stated.clone();
    merged_stated.extend(projected.stated.iter().cloned());
    let mut decided = *projected.decided;
    if !projected.coupled.is_empty() {
        assembly::site_decide::merge_coupled_choices(
            &mut merged_choices,
            &mut decided.chosen,
            &projected.coupled,
        );
    }
    // Trim any partially dropped cut layers (e.g. a stacked via whose lower
    // cut became a natural array while its upper cut stayed a named single-cut
    // or open choice) from every surviving choice's members and options.
    if !projected.dropped_targets.is_empty() {
        let mut dropped_names: HashSet<String> = HashSet::new();
        merged_choices.retain_mut(|c| {
            let mut changed = false;
            c.members.retain_mut(|(v, cuts)| {
                if let Some(lost) = projected.dropped_targets.get(v.as_str()) {
                    let before = cuts.len();
                    cuts.retain(|cut| !lost.contains(cut));
                    if cuts.len() != before {
                        changed = true;
                    }
                }
                !cuts.is_empty()
            });
            if c.members.is_empty() {
                dropped_names.insert(c.name.clone());
                return false;
            }
            if changed {
                let all_cuts: BTreeSet<String> = c
                    .members
                    .iter()
                    .flat_map(|(_, cuts)| cuts.iter().cloned())
                    .collect();
                for opt in &mut c.options {
                    let w = results::way(opt);
                    *opt = all_cuts.iter().map(|cut| (cut.clone(), w)).collect();
                }
            }
            true
        });
        if !dropped_names.is_empty() {
            let mut kept_chosen = Ordered::new();
            for (name, k) in decided.chosen.iter() {
                if !dropped_names.contains(name) {
                    kept_chosen.insert(name.clone(), *k);
                }
            }
            decided.chosen = kept_chosen;
        }
    }
    // Refresh each surviving choice's `free`, `axis`, and `line` on the
    // materialized `plain_graph` so base choices that gained site wires or
    // lost cut layers report the exact same `choices_not_preferred` and room
    // metadata as `choices_for` on the plain graph.
    if !merged_choices.is_empty() {
        let mut all_vias: Vec<String> = Vec::new();
        for c in &merged_choices {
            for (v, _) in &c.members {
                if !all_vias.contains(v) {
                    all_vias.push(v.clone());
                }
            }
        }
        let free = via_choices::coupled_groups(
            &plain_graph,
            &nodes,
            &via_choices::mirror_groups(&plain_graph, &all_vias),
        );
        for c in &mut merged_choices {
            let via = &c.members[0].0;
            if let Some(group) = free.get(via.as_str()) {
                c.free = group.clone();
            }
            if merged_stated.contains(via) {
                c.axis = via_choices::free_axis(&plain_graph, &nodes, &free, via);
            } else {
                let vias: Vec<String> = c.members.iter().map(|(v, _)| v.clone()).collect();
                let cuts: BTreeSet<String> = c
                    .members
                    .iter()
                    .flat_map(|(_, cs)| cs.iter().cloned())
                    .collect();
                let (axis, line) =
                    via_choices::choice_axes(tech, &plain_graph, &nodes, &plain.pins, &vias, &cuts)
                        .map_err(|e| failed(chose(e), Pass::Decide))?;
                c.axis = axis;
                c.line = line;
            }
        }
    }
    assembly::site_decide::canonicalize_merged_runs(&plain, &plain_graph, tech, &mut decided);
    let merged = Choices {
        nodes,
        targets: merged_targets,
        stated: merged_stated,
        choices: merged_choices,
        found: base_census.found,
    };
    if decided.gaps.is_some() {
        let mut out = decision(decided, &merged, recorder.work())?;
        out.site_choices = projected.site_choices;
        return Ok(Lowered::Decision(Box::new(out)));
    }
    let every: Vec<CutChoice> = merged.choices.iter().map(CutChoice::every_way).collect();
    let mut chosen_options: Ordered<String, i64> = Ordered::new();
    for (name, k) in decided.chosen.iter() {
        chosen_options.insert(name.clone(), i64::try_from(*k).expect("an option's place"));
    }
    let decide = DecidePass {
        request: &plain,
        graph: &plain_graph,
        pins: &plain.pins,
        objects: plain.objects.as_ref(),
        every: &every,
        alike,
        tech,
        given: false,
    };
    recorder.pass(Pass::Draw);
    let drawn = draw_pass(
        &plain,
        &plain_graph,
        &plain.pins,
        plain.objects.as_ref(),
        &chosen_options,
        &decided.orders,
        &decided.clusters,
        &decided.crossings,
        ruled_out(std::slice::from_ref(&decided.found)),
        (&decided.bounds, &decided.sides, &decided.point),
        (&every, &merged.stated),
        alike,
        tech,
        recorder,
    )
    .map_err(|error| failed(explained(error, &decide, recorder), Pass::Draw))?;
    let drawn = Drawn {
        discovery: merged
            .discovery()
            .then(std::slice::from_ref(&decided.found)),
        decided: Some(decided.levels),
        decided_points: decided_points(&plain_graph, &decided.point),
        ..drawn
    };
    let drawn = drew_checked(
        &plain,
        &plain_graph,
        &plain.pins,
        &drawn,
        &merged.nodes,
        &merged.targets,
        &merged.stated,
        tech,
    )?;
    let drawn = Drawn {
        orders_found: used,
        work: recorder.work(),
        ..drawn
    };
    let rows = plain.placed.native_rows.as_ref();
    let mut drawn = with_choices(drawn, rows.zip(rows))?;
    drawn.choices.sites = chosen_pairs;
    Ok(Lowered::Drawn(Box::new(drawn)))
}

/// The request of the graph without its sites (`site_base`): every site's
/// alternatives left out (`sites::materialized`), the correspondences whose
/// pairs only those would give, and any `bound_lines` mirror sources naming
/// pending site-only correspondences (which `site_decide` emits once the site
/// correspondences and their free centres / `about` pairs are assembled).
fn site_base(request: &Request, checked: &sites::Sites<'_>) -> Result<Request, Stopped> {
    let (mut base_raw, base_stated) =
        sites::materialized(checked, &request.stated, &[], false, None).map_err(refused)?;
    // Drop site-supplied correspondences whose pairs are currently empty only
    // because unchosen sites remain in `graph.sites` (leaving genuinely empty
    // non-site correspondences intact so `graph_rows::correspondences` still
    // refuses them).
    strip_pending_correspondences(&mut base_raw, checked);
    let base_bound_lines =
        filter_pending_bound_lines(&request.placed.bound_lines, &base_raw, checked);
    Ok(Request {
        graph: base_raw,
        stated: base_stated,
        placed: Placed {
            bound_lines: base_bound_lines,
            ..request.placed.clone()
        },
        ..request.clone()
    })
}

/// Remove `MirrorSource::Correspondence` entries from `bound_lines` whose
/// correspondence is pending site materialization in `base_raw` (either
/// stripped because all its pairs come from pending `graph.sites`, or a free
/// correspondence whose only base pairs are `across` while sites supply pairs).
/// `site_decide::made` emits those deferred equations once site correspondences
/// are assembled.
fn filter_pending_bound_lines(
    bound_lines: &[BoundLine],
    base_raw: &Graph,
    sites: &sites::Sites<'_>,
) -> Vec<BoundLine> {
    if bound_lines.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(bound_lines.len());
    for line in bound_lines {
        match &line.source {
            LineSource::Mirror { name, sources } => {
                let kept: Vec<MirrorSource> = sources
                    .iter()
                    .filter(|s| match s {
                        MirrorSource::Correspondence(corr_name) => {
                            !assembly::site_decide::is_pending_site_correspondence(
                                corr_name, line.axis, base_raw, sites,
                            )
                        }
                        _ => true,
                    })
                    .cloned()
                    .collect();
                if !kept.is_empty() {
                    out.push(BoundLine {
                        label: line.label.clone(),
                        axis: line.axis,
                        at_nm: line.at_nm,
                        source: LineSource::Mirror {
                            name: name.clone(),
                            sources: kept,
                        },
                    });
                }
            }
            _ => out.push(line.clone()),
        }
    }
    out
}

/// `parts` with each construction site of `graph` a member of every part
/// that holds an item that the site's alternatives name (a segment's end,
/// an access's pin or envelope, a via's `at` or `on`, a copper group's
/// member or a cover's owner or edge) or one of its slots, together with each alternative's own items (`sited_parts`;
/// proposals/done/lowering_construction_choices.md, §4): so that a site's rows,
/// by its binaries (`conflicts::point_of`) or by its items, are of the parts
/// of what it joins, which a conflict's narrowing keeps or drops whole, and
/// those of a part of none of its items are of no part of that level, which
/// the narrowing never drops. None where the request gives none.
fn sited_parts(parts: &conflicts::Parts, graph: &Graph) -> conflicts::Parts {
    let mut sited = parts.clone();
    for site in &graph.sites {
        let mut own: Vec<String> = Vec::new();
        let mut named: HashSet<&str> = site.slots.iter().map(String::as_str).collect();
        for a in &site.alternatives {
            own.extend(a.nodes.iter().map(|n| sites::node_name(n).to_string()));
            own.extend(a.segments.iter().map(|x| x.name.clone()));
            own.extend(a.accesses.iter().map(|x| x.name.clone()));
            own.extend(a.copper_groups.iter().map(|g| g.name.clone()));
            for x in &a.segments {
                named.extend([x.start.as_str(), x.end.as_str()]);
            }
            for x in &a.accesses {
                named.insert(&x.pin);
                named.extend(x.envelope.iter().map(String::as_str));
            }
            for g in &a.copper_groups {
                named.extend(g.members.iter().map(String::as_str));
                for c in &g.covers {
                    named.insert(&c.owner);
                    for edge in [&c.left, &c.right, &c.bottom, &c.top] {
                        if let Some(edge) = edge.as_option() {
                            named.insert(&edge.member);
                        }
                    }
                }
            }
            for n in &a.nodes {
                if let Some(Kind::Via(v)) = &n.kind {
                    named.extend(v.at.iter().map(String::as_str));
                    if let Some(on) = v.on.as_option() {
                        named.extend([on.first.as_str(), on.second.as_str()]);
                    }
                }
            }
        }
        for level in &mut sited.levels {
            for part in level.iter_mut() {
                if !part.members.iter().any(|m| named.contains(m.as_str())) {
                    continue;
                }
                for name in std::iter::once(&site.name).chain(&own) {
                    if !part.members.contains(name) {
                        part.members.push(name.clone());
                    }
                }
            }
        }
    }
    sited
}

/// A room's build of a graph of sites (`site_room_built`): the graph
/// without its sites (`site_base`), its census (`census`), and the decide
/// pass's model of its sites, every site and every admitted way of every
/// via's cuts open, built with `free`, the offsets that the room's solve
/// frees, free from the start (`site_decide::built`). None where a conflict
/// stopped it; any other failure is the entry's (`room_failed`).
fn site_room_built<'e>(
    request: &Request,
    checked: &sites::Sites<'_>,
    free: &[String],
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<assembly::site_decide::Built<Recorder<'e>>>, Stopped> {
    let base = site_base(request, checked)?;
    let objects = base.objects.clone().unwrap_or_default();
    let (base_graph, _) = open_orders::stated_orders(&base, &base.graph, &objects);
    let base_census = census_of(
        &base,
        &base_graph,
        Some(checked),
        alike,
        tech,
        recorder,
        true,
    )?;
    let every_base: Vec<CutChoice> = base_census
        .choices
        .iter()
        .map(CutChoice::every_way)
        .collect();
    let given = assembly::site_decide::Given {
        request,
        sites: checked,
        base: &base,
        graph: &base_graph,
        pins: &request.pins,
        objects: request.objects.as_ref(),
        every: &every_base,
        targets: &base_census.targets,
        alike,
        tech,
        room: Some(free),
    };
    match assembly::site_decide::built(&given, recorder.clone()) {
        Ok(built) => Ok(Some(built)),
        Err(error) => room_failed(error).map(|()| None),
    }
}

/// The least gaps of a room's build of a graph of sites (`site_room_built`),
/// with `hold` those that the layout pins held (`least_gaps::least_room`);
/// and where no gaps would do, the conflict that says so with why each
/// alternative of the one site that it implicates fails, as the decide
/// pass's says it (`site_diagnosis::explained`), on the rows that the room
/// solved, so that it holds whatever the gaps too. One whose explanation
/// can't be written is given without it.
fn site_least_room<'e>(
    built: &mut assembly::site_decide::Built<Recorder<'e>>,
    checked: &sites::Sites<'_>,
    native: &Rows,
    hold: bool,
    alike: &[Vec<usize>],
    recorder: &Recorder<'e>,
) -> Result<Option<Room>, Stopped> {
    let constraints = &mut built.constraints;
    let found = least_gaps::least_room(constraints, native, hold, alike, None);
    let Some(mut room) = found.map_err(room_stopped)? else {
        return Ok(None);
    };
    if let Some(conflict) = &mut room.conflict {
        let said = assembly::site_diagnosis::explained(
            conflict.clone(),
            constraints,
            checked,
            &built.tried,
            recorder,
        )
        .map_err(|error| failed(error, Pass::Room))?;
        if let metric::Error::Constraint {
            conflict: Some(said),
            ..
        } = metric::Error::of(said)
        {
            *conflict = *said;
        }
    }
    Ok(Some(room))
}

/// The offsets that a room's solve of `native` frees (`least_gaps::room_free`),
/// none where no gap parts its rows.
fn room_freed(native: Option<&Rows>) -> Result<Vec<String>, Stopped> {
    match native {
        Some(n) if !n.frames.is_empty() || n.rows.len() >= 2 => {
            least_gaps::room_free(n).map_err(room_stopped)
        }
        _ => Ok(Vec::new()),
    }
}

/// The room of a failed lowering of a graph of sites (`site_room_of`;
/// decisions/routing.md, "A room of a graph of sites keeps its sites and
/// their cuts open, ..."): none where the rows aren't native, are fewer
/// than two, or the conflict asks for none (`least_gaps::site_room_asked`);
/// else the least gaps at which the decide pass's model of its sites holds,
/// every site and every admitted way of every via's cuts open, built with
/// the room's offsets free (`site_room_built`), as `least_gaps::reported`
/// finds them: with the gaps that the layout pins held, where it lets some
/// widen and that fits, else with every gap free.
fn site_room_of(
    room: &RoomRequest,
    checked: &sites::Sites<'_>,
    tech: &Tech,
    limits: Limits,
    events: &mut dyn Events,
) -> Result<Lowered, Stopped> {
    let request = &room.request;
    let Some(native) = &request.placed.native_rows else {
        return Ok(Lowered::NoRoom);
    };
    let alike = least_gaps::stated_alike(Some(native), &request.stated).map_err(refused)?;
    let framed = !native.frames.is_empty();
    if native.rows.len() < 2 || !least_gaps::site_room_asked(&room.conflict, framed) {
        return Ok(Lowered::NoRoom);
    }
    let free = room_freed(Some(native))?;
    let parts = sited_parts(&request.parts, &request.graph);
    let recorder = Recorder::limited(metric::Native, limits, events).parted(&parts);
    let Some(mut built) = site_room_built(request, checked, &free, &alike, tech, &recorder)? else {
        return Ok(Lowered::NoRoom);
    };
    if built.constraints.pinned.is_empty() {
        return Ok(Lowered::NoRoom);
    }
    if !request.widen && native.any_free() {
        let mut constraints = built.constraints.duplicate();
        let held = least_gaps::least_room(&mut constraints, native, true, &alike, None)
            .map_err(room_stopped)?;
        if let Some(held) = held
            && held.widens()
        {
            return Ok(Lowered::Room(Box::new(held)));
        }
    }
    Ok(room_or_none(site_least_room(
        &mut built, checked, native, false, &alike, &recorder,
    )?))
}

/// Remove correspondences from a partial materialization (`complete == false`)
/// whose `pairs` are empty solely because their pairs come from unchosen sites
/// still present in `graph.sites`.
fn strip_pending_correspondences(graph: &mut Graph, sites: &sites::Sites<'_>) {
    if graph.sites.is_empty() {
        return;
    }
    let pending: HashSet<&str> = graph
        .sites
        .iter()
        .flat_map(|s| s.images.iter().map(|i| i.correspondence.as_str()))
        .chain(
            sites
                .graph
                .correspondences
                .iter()
                .filter(|c| {
                    c.pairs.iter().any(|p| {
                        sites.slot_site(&p.first).is_some() || sites.slot_site(&p.second).is_some()
                    })
                })
                .map(|c| c.name.as_str()),
        )
        .collect();
    graph
        .correspondences
        .retain(|c| !c.pairs.is_empty() || !pending.contains(c.name.as_str()));
}

/// The single-cut pass of a graph of sites (`census`): runs `choices_of` on
/// the base graph, falling back to every non-single-net via on a `Constraint`
/// failure, or on a node of the base graph that nothing anchors there, as a
/// site's alternatives alone may anchor it (a column's station that a rail's
/// end's construction joins to the rail's metal or to the strap's run), and
/// augments the targets with any base via on a net touched by a site
/// alternative (`site_nets`). A room's census (`room`) falls back on a
/// refusal of the request too, as its single-cut pass solves what a room's
/// build never does (a lone frame's span, `row_places::span_held`), and the
/// room's own build refuses what it must.
fn census(
    request: &Request,
    graph: &Graph,
    sites: Option<&sites::Sites<'_>>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'_>,
) -> Result<Choices, Stopped> {
    census_of(request, graph, sites, alike, tech, recorder, false)
}

/// `census`, or a room's (`room`).
fn census_of(
    request: &Request,
    graph: &Graph,
    sites: Option<&sites::Sites<'_>>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'_>,
    room: bool,
) -> Result<Choices, Stopped> {
    let stopped = |error| failed(error, Pass::SingleCut);
    let found = match choices_of(
        request,
        graph,
        &request.pins,
        request.objects.as_ref(),
        alike,
        tech,
        recorder,
    ) {
        Ok(found) => Some(found),
        Err(assembly::Error::Constraint { .. }) => None,
        Err(assembly::Error::Metric(metric::Error::Unanchored(_))) if sites.is_some() => None,
        Err(assembly::Error::Layout(_)) if room => None,
        Err(error) => return Err(stopped(error)),
    };
    let (mut targets, mut stated, first) = match found {
        Some(found) if sites.is_none() => return Ok(found),
        Some(found) => {
            let mut targets = found.targets.clone();
            for v in &found.stated {
                if let Some(c) = found
                    .choices
                    .iter()
                    .find(|c| c.members.iter().any(|(m, _)| m == v))
                {
                    targets.insert(v.clone(), c.members[0].1.clone());
                }
            }
            (targets, found.stated.clone(), found.found)
        }
        None => {
            let (targets, stated) =
                assembly::site_decide::fallback_targets(request, graph, tech, None)
                    .map_err(stopped)?;
            (targets, stated, Found::of(Pass::SingleCut))
        }
    };
    if let Some(sites) = sites {
        let nets =
            assembly::site_decide::site_nets(request, graph, sites, tech).map_err(stopped)?;
        let known: BTreeSet<String> = targets.iter().map(|(v, _)| v.clone()).collect();
        let (more, more_stated) =
            assembly::site_decide::fallback_targets(request, graph, tech, Some((&nets, &known)))
                .map_err(stopped)?;
        for (v, cuts) in more.iter() {
            targets.insert(v.clone(), cuts.clone());
        }
        stated.extend(more_stated);
    }
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    choices_for(
        request,
        graph,
        nodes,
        targets,
        stated,
        &request.pins,
        tech,
        first,
    )
    .map_err(stopped)
}

/// Build `Choices` from `targets` and `stated`, matching `choices_of`'s
/// mirror/coupled grouping and `one_cut` handling.
#[allow(clippy::too_many_arguments)]
fn choices_for(
    request: &Request,
    graph: &Graph,
    nodes: Ordered<String, Node>,
    targets: Ordered<String, BTreeSet<String>>,
    stated: BTreeSet<String>,
    pins: &Ordered<String, Shape>,
    tech: &Tech,
    found: Found,
) -> Result<Choices, assembly::Error> {
    let names: Vec<String> = targets.iter().map(|(v, _)| v.clone()).collect();
    let free =
        via_choices::coupled_groups(graph, &nodes, &via_choices::mirror_groups(graph, &names));
    let ones: Vec<CutChoice> = stated
        .iter()
        .filter_map(|v| {
            targets
                .get(v.as_str())
                .map(|cuts| via_choices::one_cut(v, cuts))
        })
        .collect();
    let mut kept: Ordered<String, BTreeSet<String>> = Ordered::new();
    for (v, cuts) in targets.iter() {
        if !stated.contains(v) {
            kept.insert(v.clone(), cuts.clone());
        }
    }
    let kept_names: Vec<String> = kept.iter().map(|(v, _)| v.clone()).collect();
    let groups = via_choices::coupled_groups(
        graph,
        &nodes,
        &via_choices::mirror_groups(graph, &kept_names),
    );
    let mut choices =
        via_choices::choices_of_cuts(request, graph, &nodes, &kept, &groups, pins, tech)
            .map_err(chose)?;
    choices.extend(ones);
    for c in &mut choices {
        let via = &c.members[0].0;
        c.free = free
            .get(via.as_str())
            .unwrap_or_else(|| panic!("via {via} has no free cut group"))
            .clone();
        if stated.contains(via) {
            c.axis = via_choices::free_axis(graph, &nodes, &free, via);
        }
    }
    Ok(Choices {
        nodes,
        targets: kept,
        stated,
        choices,
        found,
    })
}

/// What a request's decide pass lowers (`DecidePass`): its request, its
/// graph with the orders that the layout states, its pins and objects,
/// each choice every way of its cuts, the gaps held equal and its rules, by
/// which a failure that its proof lacks a pair ruled out finds the pair's
/// rows (`explained`); and whether the request gives the pairs ruled out,
/// in its decision's discovery, rather than this lowering's decide pass
/// (`given`).
struct DecidePass<'a> {
    request: &'a Request,
    graph: &'a Graph,
    pins: &'a Ordered<String, Shape>,
    objects: Option<&'a Ordered<String, Object>>,
    every: &'a [CutChoice],
    alike: &'a [Vec<usize>],
    tech: &'a Tech,
    given: bool,
}

/// `error`, where it is an Unproven whose first lack's pair the completion
/// ruled out, with the rows that rule out each of the pair's relations
/// (`Unproven.ruled_out`), as the decide pass's completion found them: the
/// decide pass of `decide` again, to its completion and no further
/// (`How.explain`), its trace and its work left out (`Recorder::apart`), so
/// that its rows are the decide pass's whichever pass's proof lacks the
/// pair, the draw pass's on rows placed again among them, and no lowering
/// that its proof holds finds them (decisions/routing.md, "Every layout
/// completes its orders in the lowering's solve, ..."). Refused where
/// their text can't be written (`assembly::said`). Where the completion
/// doesn't rule the pair out, a refusal of the request where its decision
/// gave the pair (`DecidePass.given`), a decision not of its first
/// request's, and else a fault of the lowering's; any other error as it
/// is.
fn explained<S: Solver + Clone>(
    error: assembly::Error,
    decide: &DecidePass<'_>,
    recorder: &Recorder<'_, S>,
) -> assembly::Error {
    let assembly::Error::Unproven(mut unproven) = error else {
        return error;
    };
    let Some(lack) = unproven.lacks.first().filter(|l| l.ruled_out).cloned() else {
        return assembly::Error::Unproven(unproven);
    };
    let mut untraced = Untraced;
    let apart = recorder.apart(&mut untraced);
    // The decide pass's own (`deciding`), and the pair.
    let how = How {
        choices: decide.every,
        free_gaps: true,
        alike: decide.alike,
        completing: true,
        explain: Some((&lack.first, &lack.second)),
        ..How::default()
    };
    let found = lowered(
        decide.request,
        decide.graph,
        decide.pins,
        decide.objects,
        &how,
        decide.tech,
        &apart,
    );
    match found {
        Ok(assembly::Lowered::Explained(Some(pair))) => match assembly::said(pair) {
            Ok(pair) => {
                unproven.ruled_out = Some(pair);
                assembly::Error::Unproven(unproven)
            }
            Err(error) => error,
        },
        Ok(assembly::Lowered::Explained(None)) if decide.given => assembly::Error::Layout(format!(
            "{}: the decision's discovery reports {} and {} ruled out, which the first \
                 request's decide pass doesn't rule out: a decision of another request's",
            decide.request.circuit.name,
            quoted(&lack.first),
            quoted(&lack.second)
        )),
        Ok(assembly::Lowered::Explained(None)) => {
            assembly::Error::Metric(metric::Error::Fault(format!(
                "{} and {}, which the proof takes as ruled out, as the decide pass's completion \
                 doesn't: a fault of the lowering's, not of the request",
                lack.first, lack.second
            )))
        }
        Ok(_) => unreachable!("a decide pass that explains ends at its completion"),
        Err(error) => error,
    }
}

/// What `lower_decided` gives: what the decide pass decided, where it
/// moves a row (`Decided`), or what the lowering drew (`Drawn`).
enum Decided {
    Decided(Box<assembly::Decided>),
    Drawn(Box<Drawn>),
}

/// `assembly::lower` in two passes: the decide pass, each of `choices`
/// every way (`every_way`), which decides them and what the discovery
/// finds; where it leaves every row where it stands, the draw pass on the
/// rows, each choice, order, finding and bound as decided (`draw_pass`),
/// with what
/// the decide pass found, its levels of the objective at its point
/// (`Drawn.decided`) and its point of each node (`Drawn.decided_points`),
/// which the draw pass draws, the vias that statements of single cuts name
/// (`single`) left out of the connections by one cut that it reports; else
/// what the decide pass decided, for the decision. Where nothing is open,
/// the decide pass draws, and reports no levels of its own. Each pass's
/// work is counted as its own (`Recorder::pass`). A failure is the entry's
/// (`failed`), a work limit of the pass that met it. Its recorder's solver
/// is any, as are those of the passes that it runs, so that a test can
/// answer in the native solver's place.
#[allow(clippy::too_many_arguments)]
fn lower_decided<'e, S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    (choices, single): (&[CutChoice], &BTreeSet<String>),
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e, S>,
) -> Result<Decided, Stopped> {
    let every: Vec<CutChoice> = choices.iter().map(CutChoice::every_way).collect();
    let decide = DecidePass {
        request,
        graph,
        pins,
        objects,
        every: &every,
        alike,
        tech,
        given: false,
    };
    recorder.pass(Pass::Decide);
    let found = match deciding(
        request, graph, pins, objects, &every, alike, true, false, tech, recorder,
    )
    .map_err(|error| failed(explained(error, &decide, recorder), Pass::Decide))?
    {
        assembly::Lowered::Decided(decided) => decided,
        assembly::Lowered::Drawn(drawn) => return Ok(Decided::Drawn(drawn)),
        assembly::Lowered::Dried(_)
        | assembly::Lowered::Built(_)
        | assembly::Lowered::Explained(_) => {
            unreachable!("a decide pass that draws nothing")
        }
    };
    if found.gaps.is_some() {
        return Ok(Decided::Decided(found));
    }
    let chosen: Ordered<String, i64> = {
        let mut chosen = Ordered::new();
        for (name, k) in found.chosen.iter() {
            chosen.insert(name.clone(), i64::try_from(*k).expect("an option's place"));
        }
        chosen
    };
    recorder.pass(Pass::Draw);
    let drawn = draw_pass(
        request,
        graph,
        pins,
        objects,
        &chosen,
        &found.orders,
        &found.clusters,
        &found.crossings,
        ruled_out(std::slice::from_ref(&found.found)),
        (&found.bounds, &found.sides, &found.point),
        (&every, single),
        alike,
        tech,
        recorder,
    )
    .map_err(|error| failed(explained(error, &decide, recorder), Pass::Draw))?;
    Ok(Decided::Drawn(Box::new(Drawn {
        discovery: Discovery::default().then(std::slice::from_ref(&found.found)),
        decided: Some(found.levels),
        decided_points: decided_points(graph, &found.point),
        ..drawn
    })))
}

/// Each node's point of `graph` in the decide pass's `point`, by the node's
/// name, sorted, as a drawing gives its own (`Drawn.points`,
/// `decided_points`): what the drawing draws, which it reports beside its
/// own (docs/proposals/done/lowering_objective.md, "The invariant"). A node that
/// no relation names, of no coordinate of the solve's, has none.
fn decided_points(graph: &Graph, point: &Ordered<String, i64>) -> Vec<(String, i64, i64)> {
    let mut found: Vec<(String, i64, i64)> = graph
        .nodes
        .iter()
        .filter_map(|n| {
            let name = proofs::name(n);
            let x = point.get(format!("{name}.x").as_str())?;
            let y = point.get(format!("{name}.y").as_str())?;
            Some((name.to_string(), *x, *y))
        })
        .collect();
    found.sort();
    found
}

/// The pairs whose every relation the differences ruled out in the last
/// of `passes` that completed the orders, the decide pass of a lowering
/// that decided (`ruled_out`); none where none did.
fn ruled_out(passes: &[Found]) -> &[RuledOutPair] {
    passes
        .iter()
        .rev()
        .find_map(|f| f.candidates.as_ref())
        .map_or(&[], |c| c.ruled_out.as_slice())
}

/// The draw pass of `lower_decided` and `drawing`: `assembly::lower` on
/// `request`'s rows, pinned, with each choice of `every` at its option that
/// the decide pass `chosen`, the `orders` that it took stated, what its
/// discovery found (`clusters`, `crossings`, and the pairs whose every
/// relation its differences ruled out, `ruled`, which the proof reads), the
/// bounds that it read before its solve, held as it read them (`bounds`:
/// the accesses' landings' and the rooms of the vias' end pads), and the
/// sides that it took, held as statements of them would hold them
/// (`sides`), so that it chooses none, and its `point`, which it checks
/// against every row of its model and draws, minimising nothing and
/// breaking no tie (`Constraints::check`); what it drew, with those orders, the
/// sides that the decide pass chose among two or more, and its objective's
/// levels, the vias
/// that statements of single cuts name (`single`) left out of its
/// connections by one cut.
#[allow(clippy::too_many_arguments)]
fn draw_pass<'e, S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    chosen: &Ordered<String, i64>,
    orders: &[graph_rust_proto::ledare::routing::SpatialOrder],
    clusters: &Clusters,
    crossings: &BTreeSet<Crossing>,
    ruled: &[RuledOutPair],
    (bounds, sides, point): (&DecidedBounds, &[SideDecided], &Ordered<String, i64>),
    (every, single): (&[CutChoice], &BTreeSet<String>),
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e, S>,
) -> Result<Drawn, assembly::Error> {
    let mut graph = graph.clone();
    graph.orders.extend(orders.iter().cloned());
    // A decide pass chooses every option; a drawing request's conversion
    // checks that its chosen map names each choice and an available option.
    let choices: Vec<CutChoice> = every
        .iter()
        .map(|c| {
            let k = *chosen
                .get(c.name.as_str())
                .unwrap_or_else(|| panic!("choice {} has no chosen option", c.name));
            let k = usize::try_from(k).expect("a chosen option's place");
            CutChoice {
                options: vec![c.options[k].clone()],
                ..c.clone()
            }
        })
        .collect();
    let how = How {
        clustered: Some(clusters),
        crossings: Some(crossings),
        choices: &choices,
        alike,
        drawing: true,
        ruled_out: Some(ruled),
        single_cuts: Some(single),
        bounds: Some(bounds),
        sides,
        point: Some(point),
        ..How::default()
    };
    match lowered(request, &graph, pins, objects, &how, tech, recorder)? {
        assembly::Lowered::Drawn(drawn) => {
            // A first pass completes pairs, but a drawing request can
            // supply an order of any number of items. The orders that it
            // took must be expressible as statements, as its report gives
            // them (`orders_taken`).
            for (i, order) in orders.iter().enumerate() {
                if order.items.len() != 2 {
                    return Err(assembly::Error::Layout(format!(
                        "chosen order {i}: needs two items, got {}",
                        order.items.len()
                    )));
                }
            }
            Ok(Drawn {
                orders: orders.to_vec(),
                ..*drawn
            })
        }
        assembly::Lowered::Dried(_)
        | assembly::Lowered::Built(_)
        | assembly::Lowered::Explained(_) => {
            unreachable!("a draw pass that draws")
        }
        // A bug's: a draw pass holds every choice at one option, no gap
        // free and no order open, so it leaves nothing to decide.
        assembly::Lowered::Decided(_) => panic!("a draw pass that decided"),
    }
}

/// What the decide pass `decided` and the single-cut pass `found` give the
/// drawing request (`Decision`), with the two passes' `work` and the decide
/// pass's levels of the objective at its point; refused where
/// a crossing's band passes the 64 bits in which the decision's message
/// holds it (`results::band_unheld`).
fn decision(decided: assembly::Decided, found: &Choices, work: Work) -> Result<Decision, Stopped> {
    if let Some(past) = results::band_unheld(&decided.crossings) {
        return Err(refused(past));
    }
    let mut chosen = Ordered::new();
    for (name, k) in decided.chosen.iter() {
        chosen.insert(name.clone(), i64::try_from(*k).expect("an option's place"));
    }
    // A solve's value, which the metric's 64 bits hold.
    let narrow = |offsets: &Ordered<String, i128>| -> Ordered<String, i64> {
        let mut found = Ordered::new();
        for (name, value) in offsets.iter() {
            found.insert(
                name.clone(),
                i64::try_from(*value).expect("a solve's value"),
            );
        }
        found
    };
    Ok(Decision {
        chosen,
        row_offsets: narrow(&decided.row_offsets),
        frame_offsets: narrow(&decided.frame_offsets),
        gaps: decided.gaps.expect("a decision's gaps"),
        orders: decided.orders,
        apart: decided.apart,
        clusters: decided.clusters,
        crossings: decided.crossings,
        choices: found.choices.clone(),
        targets: found.targets.clone(),
        stated: found.stated.clone(),
        discovery: found.discovery().then(std::slice::from_ref(&decided.found)),
        work,
        levels: decided.levels,
        bounds: decided.bounds,
        sides: decided.sides,
        point: decided.point,
        site_choices: Ordered::new(),
    })
}

/// The lowering's drawing request (`drawing`): the first request whole,
/// its decision, and the native rows that its caller placed at the
/// decision's gaps, with the shapes drawn so far as they stand there. Its
/// rules, built from the first request's PDK descriptor; its graph with the
/// orders that the layout states; the pins and the objects moved with the
/// rows (`row_places::moved_again`), refused where a row stands elsewhere
/// than the decision put it; a member of the decision's choices that names
/// no via of the graph refused (`members_checked`), as a room of the
/// decision's bounds is (`rooms_checked`) and a side of its sides
/// (`sides_checked`); and the draw pass alone on those rows (`draw_pass`),
/// every choice, order, finding, bound and side as decided, drawing the
/// decision's point, with each node's beside its own (`decided_points`),
/// a bound of an access of none of the graph's or of a row or a frame of
/// none of the rows' refused where the draw pass holds it
/// (`graph_rows::held_bounds`),
/// the pairs ruled out as the decision's discovery reports them of its last
/// pass, the decide pass (`ruled_out`), whose rows, of a pair that its
/// proof lacks, the first request's decide pass finds again (`explained`),
/// refused where that pass doesn't rule the pair out,
/// each metric held to `limits`, its events going to `events`; its connections by one cut checked against the
/// single-cut pass's as the first request's are (`drew_checked`); and what
/// it drew with the CP-SAT work of the first request's passes, which its
/// decision carries, and then of its own (`Work::of`), with the decide
/// pass's levels of the objective at its point that its decision carries
/// (`Drawn.decided`), and with its choices' values, its gaps' statements
/// the first request's rows' (`with_choices`).
pub fn drawing(
    request: &Drawing,
    limits: Limits,
    events: &mut dyn Events,
) -> Result<Lowered, Stopped> {
    let decision = &request.decision;
    let first_objects = request.first.objects.clone().unwrap_or_default();
    unreserved(&request.first.graph, &first_objects)
        .map_err(|text| refused(format!("{}: {text}", request.first.circuit.name)))?;
    // A graph of sites is drawn as the alternatives that the decision chose
    // make it, every value of the decision being of that graph's.
    let materialized: Request;
    let (given, tech) = if request.first.graph.sites.is_empty() {
        if let Some((site, _)) = decision.site_choices.iter().next() {
            return Err(refused(format!(
                "{}: the decision chooses an alternative of site {}, of a graph with no sites: \
                 a decision of another request's",
                request.first.circuit.name,
                quoted(site)
            )));
        }
        (&request.first, rules(&request.first)?)
    } else {
        let checked = sites::checked(&request.first.graph)
            .map_err(|text| refused(format!("{}: {text}", request.first.circuit.name)))?;
        checked
            .objects_checked(site_object_names(
                &request.first,
                Some(&request.native_rows),
            ))
            .map_err(|text| refused(format!("{}: {text}", request.first.circuit.name)))?;
        let tech = rules(&request.first)?;
        let release = assembly::release_context(&tech, &request.first.pins);
        let choices: Vec<(String, String)> = decision
            .site_choices
            .iter()
            .map(|(s, a)| (s.clone(), a.clone()))
            .collect();
        let (graph, stated) = sites::materialized(
            &checked,
            &request.first.stated,
            &choices,
            true,
            Some(&release),
        )
        .map_err(|text| refused(format!("{}: {text}", request.first.circuit.name)))?;
        materialized = Request {
            graph,
            stated,
            ..request.first.clone()
        };
        (&materialized, tech)
    };
    let objects = given.objects.clone().unwrap_or_default();
    let mut placed = given.clone();
    placed.placed.native_rows = Some(request.native_rows.clone());
    placed.placed.shapes = request.shapes.clone();
    placed.placed.extent = request.extent;
    let (stated, used) = open_orders::stated_orders(given, &given.graph, &objects);
    let first_rows = given
        .placed
        .native_rows
        .as_ref()
        .expect("a drawing request's first request's rows, which the decoding holds");
    let (moved_pins, moved_objects) = row_places::moved_again(
        first_rows,
        &request.native_rows,
        (&decision.row_offsets, &decision.frame_offsets),
        &given.pins,
        &objects,
        &given.circuit.name,
    )
    .map_err(|error| match error {
        row_places::Error::Metric(metric::Error::Refused(text)) => refused(text),
        row_places::Error::Metric(error) => failed(assembly::Error::Metric(error), Pass::Draw),
        row_places::Error::Rules(error) => rules_failed(error),
    })?;
    members_checked(&given.graph, &decision.choices, &given.circuit.name).map_err(refused)?;
    rooms_checked(&given.graph, &decision.bounds, &given.circuit.name).map_err(refused)?;
    sides_checked(&given.graph, &decision.sides, &given.circuit.name).map_err(refused)?;
    let every: Vec<CutChoice> = decision.choices.iter().map(CutChoice::every_way).collect();
    let alike = least_gaps::stated_alike(given.placed.native_rows.as_ref(), &given.stated)
        .map_err(refused)?;
    let recorder = Recorder::limited(metric::Native, limits, events).parted(&given.parts);
    recorder.pass(Pass::Draw);
    let drawn = draw_pass(
        &placed,
        &stated,
        &moved_pins,
        Some(&moved_objects),
        &decision.chosen,
        &decision.orders,
        &decision.clusters,
        &decision.crossings,
        ruled_out(&decision.discovery.passes),
        (&decision.bounds, &decision.sides, &decision.point),
        (&every, &decision.stated),
        &alike,
        &tech,
        &recorder,
    )
    .map_err(|error| {
        // The first request's decide pass, on its rows as it placed them,
        // where the proof lacks a pair that it ruled out.
        let decide = DecidePass {
            request: given,
            graph: &stated,
            pins: &given.pins,
            objects: given.objects.as_ref(),
            every: &every,
            alike: &alike,
            tech: &tech,
            given: true,
        };
        failed(explained(error, &decide, &recorder), Pass::Draw)
    })?;
    let mut nodes = Ordered::new();
    for n in &stated.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let drawn = drew_checked(
        &placed,
        &stated,
        &moved_pins,
        &drawn,
        &nodes,
        &decision.targets,
        &decision.stated,
        &tech,
    )?;
    let mut passes = decision.work.passes.clone();
    passes.extend(recorder.work().passes);
    // The rows between each passive row's bound of the first request's
    // rows, which the decide pass held, where the drawing stands them: its
    // own rows, placed again at the decision's gaps, hold every bound.
    let objective = Objective {
        rows_between: row_places::between_at(first_rows, &request.native_rows),
        ..drawn.objective.clone()
    };
    let mut drawn = Drawn {
        objective,
        orders_found: used,
        discovery: decision.discovery.clone(),
        decided: Some(decision.levels),
        decided_points: decided_points(&stated, &decision.point),
        work: Work::of(passes),
        ..drawn
    };
    drawn.choices.sites = decision
        .site_choices
        .iter()
        .map(|(s, a)| (s.clone(), a.clone()))
        .collect();
    Ok(Lowered::Drawn(Box::new(with_choices(
        drawn,
        Some((first_rows, &request.native_rows)),
    )?)))
}

/// `drawn`, what a request drew, its orders found and its discovery its
/// own, with the values of its choices that its passes report beside its
/// rooms (`results::Choices`): each order that it took (`orders_taken`);
/// and where it drew on native rows, the gaps where it stood them, the
/// second of `rows`, each with its statement as the first, its first
/// request's, gives it (`row_places::gaps_taken`), refused past the 64 bits
/// in which its message holds one.
fn with_choices(drawn: Drawn, rows: Option<(&Rows, &Rows)>) -> Result<Drawn, Stopped> {
    let (gaps, frame_gaps) = match rows {
        Some((first, drawn_on)) => {
            row_places::gaps_taken(first, drawn_on).map_err(|error| match error {
                row_places::Error::Metric(metric::Error::Refused(text)) => refused(text),
                row_places::Error::Metric(error) => {
                    failed(assembly::Error::Metric(error), Pass::Draw)
                }
                row_places::Error::Rules(error) => rules_failed(error),
            })?
        }
        None => (Vec::new(), Vec::new()),
    };
    let choices = results::Choices {
        orders: orders_taken(&drawn),
        gaps,
        frame_gaps,
        ..drawn.choices.clone()
    };
    Ok(Drawn { choices, ..drawn })
}

/// Each order that `drawn` took of those that the graph leaves open, as
/// `order` states it (`open_orders::ordered`), in its order (`OrderTaken`),
/// but one that has two items meet, which no statement says,
/// each of two items, as the draw pass holds them (`draw_pass`): open
/// where its pair, the set of its two items, is a pair of one of the
/// candidates of two or more relations of its discovery's last pass that
/// completed the orders, the decide pass's (`Candidates.pairs`), the
/// completion offering it relations to choose among; stated where a
/// statement of an order whose two objects its graph holds
/// (`orders_found`) gives it, its pair, its side and its layers alike
/// (`open_orders::same_side`), as the solve holds a stated order at that
/// side among the completion's relations or on its own.
fn orders_taken(drawn: &Drawn) -> Vec<OrderTaken> {
    let pair = |o: &graph_rust_proto::ledare::routing::SpatialOrder| -> BTreeSet<String> {
        o.items.iter().cloned().collect()
    };
    let pairs: BTreeSet<BTreeSet<String>> = drawn
        .discovery
        .passes
        .iter()
        .rev()
        .find_map(|f| f.candidates.as_ref())
        .map(|c| c.pairs.iter().flatten().map(pair).collect())
        .unwrap_or_default();
    let stated: Vec<_> = drawn
        .orders_found
        .iter()
        .map(open_orders::spatial)
        .collect();
    drawn
        .orders
        .iter()
        .filter(|taken| !taken.meets)
        .map(|taken| OrderTaken {
            order: open_orders::ordered(taken),
            open: pairs.contains(&pair(taken)),
            stated: stated.iter().any(|s| open_orders::same_side(s, taken)),
        })
        .collect()
}

/// `drawn`, a lowering of `graph` on `request` that drew, its connections
/// by one cut held to the single-cut pass's (`targets`) and those that
/// statements of single cuts name (`stated`), a fault of the lowering's own
/// where they aren't (`proofs::check_single_cuts`), any `placed.bound_lines`
/// independently verified against the finished drawing, final `native_rows`,
/// final `pins`, and materialized `graph` (`graph_rows::bound_lines::verify`),
/// with what statements of single and of two cuts and of sides name found
/// (`via_choices::drew`).
#[allow(clippy::too_many_arguments)]
fn drew_checked(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    drawn: &Drawn,
    nodes: &Ordered<String, Node>,
    targets: &Ordered<String, BTreeSet<String>>,
    stated: &BTreeSet<String>,
    tech: &Tech,
) -> Result<Drawn, Stopped> {
    proofs::check_single_cuts(request, tech, drawn, nodes, targets, stated).map_err(|text| {
        failed(
            assembly::Error::Metric(metric::Error::Fault(text)),
            Pass::Draw,
        )
    })?;
    if !request.placed.bound_lines.is_empty() {
        graph_rows::bound_lines::verify(
            &request.placed.bound_lines,
            graph,
            drawn,
            request.placed.native_rows.as_ref(),
            pins,
        )
        .map_err(|errors| {
            let detail: Vec<String> = errors.iter().map(ToString::to_string).collect();
            failed(
                assembly::Error::Metric(metric::Error::Fault(format!(
                    "{}: bound-line verification failed after drawing, a fault of the lowering: {}",
                    request.circuit.name,
                    detail.join("; ")
                ))),
                Pass::Draw,
            )
        })?;
    }
    // Each via's net, as its drawn shapes have it.
    let mut nets: HashMap<String, String> = HashMap::new();
    for (owner, shape) in &drawn.shapes {
        nets.entry(owner.clone())
            .or_insert_with(|| shape.net.clone());
    }
    let pads = via_choices::end_pad_vias(request, graph, nodes, &nets, tech)
        .map_err(|error| failed(chose(error), Pass::Draw))?;
    let vias: HashSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    Ok(via_choices::drew(
        tech,
        drawn,
        &vias,
        stated,
        &via_choices::named_vias(request, graph),
        &pads,
    ))
}

/// Refuse, for the cell `name`, a member of a decision's `choices` that
/// names no via of `graph`, before the draw pass reads it as one, by its
/// place among the graph's nodes and by its pads, which a name of no via
/// doesn't have: a choice that no first request of the graph makes, the
/// request's failure rather than a bug's. A member that names a via,
/// whatever its cuts, and a via of no member or of several, the draw pass
/// reads.
fn members_checked(graph: &Graph, choices: &[CutChoice], name: &str) -> Result<(), String> {
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    for c in choices {
        for (via, _) in &c.members {
            if !vias.contains(via.as_str()) {
                return Err(format!(
                    "{name}: the decision's choice {} has member {}, which names no via of the \
                     graph",
                    quoted(&c.name),
                    quoted(via)
                ));
            }
        }
    }
    Ok(())
}

/// Refuse a room of the end pads among the decision's `bounds` of a via
/// that `graph` lacks, for the cell `name` (`rooms_checked`): the draw
/// pass reads each via's rooms by its name, so that it would pass over such
/// a room without a word, a decision that no first request of the graph
/// makes, the request's failure.
fn rooms_checked(graph: &Graph, bounds: &DecidedBounds, name: &str) -> Result<(), String> {
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    for (via, _) in &bounds.rooms {
        if !vias.contains(via.as_str()) {
            return Err(format!(
                "{name}: the decision's bounds hold a room of {}, which names no via of the graph",
                quoted(via)
            ));
        }
    }
    Ok(())
}

/// Refuse a side among the decision's `sides` of a via that `graph` lacks,
/// for the cell `name` (`sides_checked`): the draw pass holds a side as it
/// holds a statement of one, which passes over a via that its graph lacks
/// as another lowering's, so that it would hold no such side without a
/// word, a decision that no first request of the graph makes, the
/// request's failure.
fn sides_checked(graph: &Graph, sides: &[SideDecided], name: &str) -> Result<(), String> {
    let vias: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(Kind::Via(via)) => Some(via.name.as_str()),
            _ => None,
        })
        .collect();
    for d in sides {
        if !vias.contains(d.side.via.as_str()) {
            return Err(format!(
                "{name}: the decision holds a side of {}, which names no via of the graph",
                quoted(&d.side.via)
            ));
        }
    }
    Ok(())
}

/// The room between the native rows that a failed lowering's conflict
/// needs: none where the rows aren't native; refused where its request
/// names what the lowering names its own (`unreserved`) or a gap that no
/// two adjacent rows are (`stated_alike`); and the constraints that the
/// room reads, built again without a solve (`room_made`), and the
/// least gaps at which they hold (`reported`), each metric held to
/// `limits`, each build's events and the room's solves' going to `events`.
/// None where a conflict of the constraints stopped their build, or where
/// they pin no row; any other failure of the build or of the room's solve
/// is the entry's.
pub fn room_of(
    room: &RoomRequest,
    limits: Limits,
    events: &mut dyn Events,
) -> Result<Lowered, Stopped> {
    let request = &room.request;
    let objects = request.objects.clone().unwrap_or_default();
    if !request.graph.sites.is_empty() {
        unreserved(&request.graph, &objects).map_err(refused)?;
        let tech = rules(request)?;
        let checked = sites::checked(&request.graph).map_err(refused)?;
        checked
            .objects_checked(site_object_names(request, None))
            .map_err(refused)?;
        return site_room_of(room, &checked, &tech, limits, events);
    }
    let Some(native) = &request.placed.native_rows else {
        return Ok(Lowered::NoRoom);
    };
    unreserved(&request.graph, &objects).map_err(refused)?;
    let tech = rules(request)?;
    let alike = least_gaps::stated_alike(Some(native), &request.stated).map_err(refused)?;
    let (stated, _) = open_orders::stated_orders(request, &request.graph, &objects);
    let recorder = Recorder::limited(metric::Native, limits, events).parted(&request.parts);
    let Some(built) = room_made(
        request,
        &stated,
        &request.pins,
        request.objects.as_ref(),
        &room.orders,
        &room.crossings,
        &alike,
        &tech,
        &recorder,
    )?
    else {
        return Ok(Lowered::NoRoom);
    };
    let primary = built.ordered.as_ref().unwrap_or(&built.base);
    let allow_offsets = !request.placed.bound_lines.is_empty();
    let reported = least_gaps::reported_for(
        &primary.made(&tech),
        native,
        &room.conflict,
        &alike,
        !request.widen,
        allow_offsets,
    );
    // When carried completed orders were included and no gap lets them hold,
    // check whether the authored base graph alone is already infeasible so
    // derived `completed:` orders never mask the authored statement (such as
    // `max_centre_distance`) that forced them during discovery.
    if let Ok(Some(ref r)) = reported
        && built.ordered.is_some()
        && r.gaps.is_none()
        && r.conflict.is_some()
        && r.undetermined.is_none()
    {
        match least_gaps::reported_for(
            &built.base.made(&tech),
            native,
            &room.conflict,
            &alike,
            !request.widen,
            allow_offsets,
        ) {
            Ok(Some(base_room)) if base_room.gaps.is_none() && base_room.conflict.is_some() => {
                return room_given(Ok(Some(base_room)));
            }
            Err(error) => return room_given(Err(error)),
            _ => {}
        }
    }
    room_given(reported)
}

/// The 1-option cut choices of vias whose `two_cuts` statement pins two cuts
/// along one axis (`stated_two_cut_choices`), computed statically without a
/// solve (`assembly::site_decide::fallback_targets`) and built through
/// `choices_for` so plain-graph room builds share the exact mirror/coupled
/// grouping of the real lowering while adding zero MILP branching.
fn stated_two_cut_choices(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<Vec<CutChoice>, Stopped> {
    if statements::stated_two_cut_vias(&request.stated).is_empty() {
        return Ok(Vec::new());
    }
    let (targets, stated) = assembly::site_decide::fallback_targets(request, graph, tech, None)
        .map_err(|e| failed(e, Pass::Room))?;
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let built = choices_for(
        request,
        graph,
        nodes,
        targets,
        stated,
        pins,
        tech,
        Found::of(Pass::Room),
    )
    .map_err(|e| failed(e, Pass::Room))?;
    Ok(built
        .choices
        .into_iter()
        .filter(|c| !built.stated.contains(&c.members[0].0) && c.options.len() == 1)
        .collect())
}

/// What `room_made` builds: the base single-cut room constraints (`base`),
/// and, where the failed lowering carried completed `orders` whose build did
/// not conflict, those same constraints with `orders` added (`ordered`).
struct RoomBuilt<'e> {
    base: Built<Recorder<'e>>,
    ordered: Option<Built<Recorder<'e>>>,
}

/// The constraints that the room of a failed lowering of `graph` reads,
/// built again without a solve: the single-cut pass's on the rows as given,
/// honoring explicitly stated two-cut vias (`stated_two_cut_choices`) and
/// with every gap free, as that pass makes them before its solve
/// (`single_room`), with `crossings`; and where the failed lowering carried
/// completed `orders` (which hold whatever the gaps), those same single-room
/// constraints with `orders` added to the graph (both single-frame and
/// framed), reusing the stated-order holdings discovered on `graph` so
/// completed `own` orders replace their `Stated::Ordered` originals cleanly,
/// falling back to the base single-room build where a conflict stopped them.
/// None where a conflict stopped the base build, or it pins no row. Any
/// other failure of a build, a refusal of the request among them, is the
/// entry's (`room_failed`).
#[allow(clippy::too_many_arguments)]
fn room_made<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    orders: &[graph_rust_proto::ledare::routing::SpatialOrder],
    crossings: &BTreeSet<Crossing>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<RoomBuilt<'e>>, Stopped> {
    let choices = stated_two_cut_choices(request, graph, pins, tech)?;
    let (holding, fell_back) = room_holding(
        request, graph, pins, objects, &choices, alike, crossings, tech, recorder,
    )?;
    let Some(found) = single_room_with(
        request, graph, pins, objects, &choices, &holding, alike, crossings, tech, recorder,
    )?
    else {
        return Ok(None);
    };
    if found.constraints.pinned.is_empty() {
        return Ok(None);
    }
    let mut ordered = None;
    if !orders.is_empty() {
        // Carried completed orders from the failed lowering hold whatever the
        // gaps (open_orders ran with every gap free before row_places::later).
        let mut stated = graph.clone();
        stated.orders.extend(orders.iter().cloned());
        let stated_holding: Vec<_> = if fell_back {
            let replaced = open_orders::held_orders(request, &stated, false);
            holding
                .iter()
                .filter(|o| !replaced.contains(o))
                .cloned()
                .collect()
        } else {
            holding
        };
        ordered = single_room_with(
            request,
            &stated,
            pins,
            objects,
            &choices,
            &stated_holding,
            alike,
            crossings,
            tech,
            recorder,
        )?;
    }
    Ok(Some(RoomBuilt {
        base: found,
        ordered,
    }))
}

/// The orders by which a single-cut room build holds the layout's stated
/// orders (`room_holding`): runs the completion discovery once (`finding`)
/// to get `held_as_drawn(&found.held)`, or falls back to
/// `open_orders::held_orders(request, graph, true)` where a conflict stops
/// the completion itself (returning `true` as the second element).
#[allow(clippy::too_many_arguments)]
fn room_holding<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    choices: &[CutChoice],
    alike: &[Vec<usize>],
    crossings: &BTreeSet<Crossing>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<(Vec<graph_rust_proto::ledare::routing::SpatialOrder>, bool), Stopped> {
    let how = How {
        build_only: true,
        dry: true,
        choices,
        crossings: Some(crossings),
        free_gaps: true,
        alike,
        completing: true,
        ..How::default()
    };
    match lowered(request, graph, pins, objects, &how, tech, recorder) {
        Ok(assembly::Lowered::Built(found)) => Ok((held_as_drawn(&found.held), false)),
        Ok(
            assembly::Lowered::Dried(_)
            | assembly::Lowered::Decided(_)
            | assembly::Lowered::Drawn(_)
            | assembly::Lowered::Explained(_),
        ) => {
            unreachable!("a single-cut pass that builds only drew")
        }
        Err(error) => {
            room_failed(error)?;
            Ok((open_orders::held_orders(request, graph, true), true))
        }
    }
}

/// Builds the single-cut room constraints with `holding` stated before
/// completion (which it does not reach). None where a conflict stopped
/// them; any other failure is the entry's (`room_failed`).
#[allow(clippy::too_many_arguments)]
fn single_room_with<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    choices: &[CutChoice],
    holding: &[graph_rust_proto::ledare::routing::SpatialOrder],
    alike: &[Vec<usize>],
    crossings: &BTreeSet<Crossing>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<Built<Recorder<'e>>>, Stopped> {
    let how = How {
        build_only: true,
        dry: true,
        choices,
        crossings: Some(crossings),
        free_gaps: true,
        alike,
        completing: true,
        holding: Some(holding),
        ..How::default()
    };
    match lowered(request, graph, pins, objects, &how, tech, recorder) {
        Ok(assembly::Lowered::Built(built)) => Ok(Some(*built)),
        Ok(
            assembly::Lowered::Dried(_)
            | assembly::Lowered::Decided(_)
            | assembly::Lowered::Drawn(_)
            | assembly::Lowered::Explained(_),
        ) => {
            unreachable!("a single-cut pass that builds only drew")
        }
        Err(error) => room_failed(error).map(|()| None),
    }
}

/// The single-cut pass's constraints, which the room that a failed lowering
/// reports reads, built again, with `choices` (explicitly stated two-cut
/// vias) and `crossings`, the shapes that the failed lowering's discovery
/// found to cross a matched band.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn single_room<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    choices: &[CutChoice],
    alike: &[Vec<usize>],
    crossings: &BTreeSet<Crossing>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<Built<Recorder<'e>>>, Stopped> {
    let (holding, _) = room_holding(
        request, graph, pins, objects, choices, alike, crossings, tech, recorder,
    )?;
    single_room_with(
        request, graph, pins, objects, choices, &holding, alike, crossings, tech, recorder,
    )
}

/// The least gaps between the native rows of `request` at which the
/// constraints that lowering its graph there would state hold
/// (`needed_room`): its rules (`rules`), the gaps that the statements
/// hold equal (`stated_alike`), the constraints built as the decide pass's
/// discovery finds the crossings (`built`, `discovery_crossings`), and
/// the least gaps at which they hold with the gaps that the layout pins
/// held (`lowest_room`), each metric held to `limits`, each pass's events
/// and the room's solves' going to `events`; none where the rows aren't
/// native, which it builds the constraints for all the same, or a conflict
/// stopped their build; any other failure of the build or of the room's
/// solve is the entry's.
pub fn needed_room(
    request: &Request,
    limits: Limits,
    events: &mut dyn Events,
) -> Result<Lowered, Stopped> {
    let native = request.placed.native_rows.as_ref();
    let tech = rules(request)?;
    if !request.graph.sites.is_empty() {
        let objects = request.objects.clone().unwrap_or_default();
        unreserved(&request.graph, &objects).map_err(refused)?;
        let checked = sites::checked(&request.graph).map_err(refused)?;
        checked
            .objects_checked(site_object_names(request, None))
            .map_err(refused)?;
        // As a graph without sites' room, but of the decide pass's model of
        // its sites, every site and every admitted way of every via's cuts
        // open, its offsets free from the start (`site_room_built`), the
        // gaps that the layout pins held (`least_gaps::least_room`).
        let alike = least_gaps::stated_alike(native, &request.stated).map_err(refused)?;
        let free = room_freed(native)?;
        let parts = sited_parts(&request.parts, &request.graph);
        let recorder = Recorder::limited(metric::Native, limits, events).parted(&parts);
        let built = site_room_built(request, &checked, &free, &alike, &tech, &recorder)?;
        let (Some(native), Some(mut built)) = (native, built) else {
            return Ok(Lowered::NoRoom);
        };
        return Ok(room_or_none(site_least_room(
            &mut built, &checked, native, true, &alike, &recorder,
        )?));
    }
    let alike = least_gaps::stated_alike(native, &request.stated).map_err(refused)?;
    let recorder = Recorder::limited(metric::Native, limits, events).parted(&request.parts);
    let made = built(
        request,
        &request.graph,
        &request.pins,
        request.objects.as_ref(),
        &alike,
        None,
        &tech,
        &recorder,
    )?;
    let (Some(native), Some(made)) = (native, made) else {
        return Ok(Lowered::NoRoom);
    };
    room_given(least_gaps::lowest_room(
        &made.made(&tech),
        native,
        true,
        &alike,
    ))
}

/// The rules that `request` reads: a `Tech` of its own, built from its PDK
/// descriptor, never its caller's; the rules' failure where the descriptor
/// has none, or gives a grid that isn't positive, before anything reads
/// them.
fn rules(request: &Request) -> Result<Tech, Stopped> {
    let tech = Tech::new(request.rules.clone()).map_err(rules_failed)?;
    if tech.grid() <= 0 {
        return Err(rules_failed(tech::Error::Rules(format!(
            "{}'s descriptor gives a grid of {} nm, which isn't positive",
            tech.name(),
            tech.grid()
        ))));
    }
    Ok(tech)
}

/// One lowering of `graph` on `request` (`assembly::lower`) as `how` asks,
/// its Constraints' solves and its events recorded by `recorder`.
fn lowered<'e, S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    how: &How<'_>,
    tech: &Tech,
    recorder: &Recorder<'e, S>,
) -> Result<assembly::Lowered<Recorder<'e, S>>, assembly::Error> {
    assembly::lower(
        request,
        graph,
        pins,
        objects,
        how,
        tech,
        recorder.clone(),
        &|event| recorder.event(event),
    )
}

/// The single-cut pass: `assembly::lower` with every via one cut and every
/// gap free (`dry`), completing the graph's open orders, which gives what it
/// would draw (`Dried`), with no proof of it.
fn single_cut<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<assembly::Lowered<Recorder<'e>>, assembly::Error> {
    let how = How {
        dry: true,
        free_gaps: true,
        alike,
        completing: true,
        ..How::default()
    };
    lowered(request, graph, pins, objects, &how, tech, recorder)
}

/// The single-cut pass's choices of a lowering's solve: the graph's nodes
/// by name; the vias whose cut a connection has alone, with those cuts, but
/// at the vias that statements of single cuts name (`stated`); the choices
/// of those vias' cuts; and what the pass found in its discovery problem.
struct Choices {
    nodes: Ordered<String, Node>,
    targets: Ordered<String, BTreeSet<String>>,
    stated: BTreeSet<String>,
    choices: Vec<CutChoice>,
    found: Found,
}

impl Choices {
    /// What the single-cut pass found: each choice's vias, sorted, once, in
    /// the order found, and its own finding.
    fn discovery(&self) -> Discovery {
        let mut groups: Vec<Vec<String>> = Vec::new();
        for c in &self.choices {
            let mut vias: Vec<String> = c.members.iter().map(|(v, _)| v.clone()).collect();
            vias.sort();
            if !groups.contains(&vias) {
                groups.push(vias);
            }
        }
        Discovery {
            groups,
            passes: Vec::new(),
        }
        .then(std::slice::from_ref(&self.found))
    }
}

/// The vias' choices' failure, as a lowering's (`LayoutError`, `TechError`).
fn chose(error: via_choices::Error) -> assembly::Error {
    match error {
        via_choices::Error::Layout(text) => assembly::Error::Layout(text),
        via_choices::Error::Rules(error) => assembly::Error::Rules(error),
    }
}

/// The single-cut pass, every via one cut and every gap free, which decides
/// and proves nothing: the vias whose cut a connection has alone by the
/// rooms (`room_targets`), each group of them, images or a crossing's
/// (`mirror_groups`, `coupled_groups`), a choice of its cuts
/// (`choices_of_cuts`), and each that the block states one cut at
/// (`stated_vias`) one of one cut (`one_cut`), each with its group without
/// statements. It completes the orders that the graph leaves open that it
/// needn't choose, in the first request and in the crossings' discovery
/// alike, so that both solve it to the same points.
fn choices_of<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Choices, assembly::Error> {
    let (first, found) = match single_cut(request, graph, pins, objects, alike, tech, recorder)? {
        assembly::Lowered::Dried(dried) => *dried,
        assembly::Lowered::Built(_)
        | assembly::Lowered::Decided(_)
        | assembly::Lowered::Drawn(_)
        | assembly::Lowered::Explained(_) => {
            unreachable!("a dry lowering that builds no constraints only")
        }
    };
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(proofs::name(n).to_string(), n.clone());
    }
    let targets =
        via_choices::room_targets(tech, graph, &nodes, pins, &first, request).map_err(chose)?;
    let names: Vec<String> = targets.iter().map(|(v, _)| v.clone()).collect();
    let stated = via_choices::stated_vias(request, graph, &first, &nodes, &names).map_err(chose)?;
    choices_for(request, graph, nodes, targets, stated, pins, tech, found)
}

/// The decide pass: `assembly::lower` with each choice's every way
/// (`every`), each via's pads bounded by all its rooms, and every gap free,
/// completing the graph's open orders where `completing`; with
/// `build_only`, it gives its constraints once they are made.
#[allow(clippy::too_many_arguments)]
fn deciding<'e, S: Solver + Clone>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    every: &[CutChoice],
    alike: &[Vec<usize>],
    completing: bool,
    build_only: bool,
    tech: &Tech,
    recorder: &Recorder<'e, S>,
) -> Result<assembly::Lowered<Recorder<'e, S>>, assembly::Error> {
    let how = How {
        build_only,
        choices: every,
        free_gaps: true,
        alike,
        completing,
        ..How::default()
    };
    lowered(request, graph, pins, objects, &how, tech, recorder)
}

/// What a room's search of the crossings (`discovery_crossings`) gives of
/// a lowering's `error`: a ConstraintError's crossings, none where it
/// failed before its discovery; any other error ends the room's entry with
/// it, as a room's build's does (`room_failed`).
fn crossings_failed(error: assembly::Error) -> Result<Option<BTreeSet<Crossing>>, Stopped> {
    match error {
        assembly::Error::Constraint { crossings, .. } => Ok(crossings),
        error => Err(failed(error, Pass::Room)),
    }
}

/// The shapes that cross a matched band under equal coverage as the
/// lowering of `graph` finds them in its discovery problem: the decide
/// pass's, of the single-cut pass's choices, each with every way of its
/// cuts, built rather than solved; where a conflict stops the single-cut
/// pass, as it found them. None where a conflict stopped it before its
/// discovery; any other failure is the entry's (`crossings_failed`). The
/// single-cut pass completes the graph's open orders, as the first
/// request's does (`choices_of`): it solves, and its realization reads its
/// points, so that without the completion it could stand them elsewhere and
/// meet a failure that the first request never meets, which would end the
/// entry with no fault of the request's (decisions/routing.md, "A
/// room's search and its builds go on only past a conflict of the
/// constraints, ...").
#[allow(clippy::too_many_arguments)]
fn discovery_crossings<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<BTreeSet<Crossing>>, Stopped> {
    let found = match choices_of(request, graph, pins, objects, alike, tech, recorder) {
        Ok(found) => found,
        Err(error) => return crossings_failed(error),
    };
    let every: Vec<CutChoice> = found.choices.iter().map(CutChoice::every_way).collect();
    match deciding(
        request, graph, pins, objects, &every, alike, false, true, tech, recorder,
    ) {
        Ok(assembly::Lowered::Built(built)) => Ok(Some(built.crossed)),
        Ok(
            assembly::Lowered::Dried(_)
            | assembly::Lowered::Decided(_)
            | assembly::Lowered::Drawn(_)
            | assembly::Lowered::Explained(_),
        ) => {
            unreachable!("a decide pass that builds only drew")
        }
        Err(error) => crossings_failed(error),
    }
}

/// What `assembly::lower`'s `build_only` makes on `request`, on the rows
/// as placed, honoring `choices` (explicitly stated two-cut vias), with
/// `crossings`; None where a conflict stopped it; any other failure is the
/// entry's (`room_failed`).
#[allow(clippy::too_many_arguments)]
fn build<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    choices: &[CutChoice],
    alike: &[Vec<usize>],
    crossings: &BTreeSet<Crossing>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<Built<Recorder<'e>>>, Stopped> {
    let how = How {
        build_only: true,
        choices,
        crossings: Some(crossings),
        free_gaps: true,
        alike,
        ..How::default()
    };
    match lowered(request, graph, pins, objects, &how, tech, recorder) {
        Ok(assembly::Lowered::Built(built)) => Ok(Some(*built)),
        Ok(
            assembly::Lowered::Dried(_)
            | assembly::Lowered::Decided(_)
            | assembly::Lowered::Drawn(_)
            | assembly::Lowered::Explained(_),
        ) => {
            unreachable!("a lowering that builds only drew")
        }
        Err(error) => room_failed(error).map(|()| None),
    }
}

/// The constraints that lowering `graph` on `request` would state on the
/// rows as placed, honoring explicitly stated two-cut vias, for the room
/// that they need, the crossings as a failed lowering found them
/// (`crossings`), else as the decide pass's discovery finds them, each set
/// of `alike` held equal; None where a conflict stopped them.
#[allow(clippy::too_many_arguments)]
fn built<'e>(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: Option<&Ordered<String, Object>>,
    alike: &[Vec<usize>],
    crossings: Option<&BTreeSet<Crossing>>,
    tech: &Tech,
    recorder: &Recorder<'e>,
) -> Result<Option<Built<Recorder<'e>>>, Stopped> {
    let found;
    let crossings = match crossings {
        Some(crossings) => crossings,
        None => match discovery_crossings(request, graph, pins, objects, alike, tech, recorder)? {
            Some(crossings) => {
                found = crossings;
                &found
            }
            None => return Ok(None),
        },
    };
    let choices = stated_two_cut_choices(request, graph, pins, tech)?;
    build(
        request, graph, pins, objects, &choices, alike, crossings, tech, recorder,
    )
}

/// The room's failure, out of its entry, as the program's result holds it.
fn room_stopped(error: least_gaps::Failed) -> Stopped {
    match error {
        least_gaps::Failed::Layout(text) => refused(text),
        least_gaps::Failed::Metric(error) => failed(assembly::Error::from(error), Pass::Room),
        least_gaps::Failed::Rules(error) => rules_failed(error),
    }
}

/// The room's answer as the entry gives it: the room, or none.
fn room_given(found: Result<Option<Room>, least_gaps::Failed>) -> Result<Lowered, Stopped> {
    Ok(room_or_none(found.map_err(room_stopped)?))
}

fn room_or_none(found: Option<Room>) -> Lowered {
    found.map_or(Lowered::NoRoom, |room| Lowered::Room(Box::new(room)))
}

/// Refuse pins and objects of the layout's native rows as they stood before
/// a lowering placed them again, wider: what was drawn on them would stand
/// where the rows aren't. The first by the pins, then the objects.
fn current(
    request: &Request,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
) -> Result<(), String> {
    let Some(native) = &request.placed.native_rows else {
        return Ok(());
    };
    let stale_pin = pins
        .iter()
        .find(|(n, shape)| native.pins.get(n.as_str()).is_some_and(|s| s != *shape))
        .map(|(n, _)| n);
    let stale_object = || {
        objects
            .iter()
            .find(|(n, o)| {
                native
                    .objects
                    .get(n.as_str())
                    .is_some_and(|own| own.rect != o.rect)
            })
            .map(|(n, _)| n)
    };
    match stale_pin.or_else(stale_object) {
        Some(stale) => Err(format!(
            "{}: {stale} is where a native row stood before a lowering placed the rows again, \
             wider: take the pins and objects from layout.native_rows, as the rows stand now",
            request.circuit.name
        )),
        None => Ok(()),
    }
}

/// Every placed object name carried by `request` (its top-level `objects`,
/// its `placed.native_rows` objects, and optionally a drawing request's
/// re-placed `native_rows` objects) for site/slot shadowing checks.
fn site_object_names<'a>(
    request: &'a Request,
    extra_rows: Option<&'a Rows>,
) -> impl Iterator<Item = &'a str> {
    request
        .objects
        .iter()
        .flat_map(|os| os.iter().map(|(n, _)| n.as_str()))
        .chain(
            request
                .placed
                .native_rows
                .iter()
                .flat_map(|r| r.objects.iter().map(|(n, _)| n.as_str())),
        )
        .chain(
            extra_rows
                .into_iter()
                .flat_map(|r| r.objects.iter().map(|(n, _)| n.as_str())),
        )
}

/// Refuse a node, a segment or an object named `UNHELD`, the lowering's own
/// name for the shapes drawn before the routing that no object holds: the
/// owners of shapes, of lacks and of the cuts that an array holds apart are
/// names, one namespace with it. The nodes first, then the segments, then
/// the objects.
fn unreserved(graph: &Graph, objects: &Ordered<String, Object>) -> Result<(), String> {
    let reserved = |kind: &str| {
        format!(
            "{kind} {}: the name is the lowering's own, for the shapes drawn before the routing \
             that no object holds; name it otherwise",
            quoted(UNHELD)
        )
    };
    let alternatives = graph.sites.iter().flat_map(|s| &s.alternatives);
    if graph
        .nodes
        .iter()
        .chain(alternatives.clone().flat_map(|a| &a.nodes))
        .any(|n| proofs::name(n) == UNHELD)
    {
        return Err(reserved("node"));
    }
    if graph
        .segments
        .iter()
        .chain(alternatives.flat_map(|a| &a.segments))
        .any(|s| s.name == UNHELD)
    {
        return Err(reserved("segment"));
    }
    if graph.sites.iter().any(|s| s.name == UNHELD) {
        return Err(reserved("site"));
    }
    if graph
        .sites
        .iter()
        .flat_map(|s| &s.slots)
        .any(|slot| slot == UNHELD)
    {
        return Err(reserved("slot"));
    }
    if objects.iter().any(|(n, _)| n == UNHELD) {
        return Err(reserved("object"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "passes_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "sites_tests.rs"]
mod sites_tests;

#[cfg(test)]
#[path = "nonrectangular_site_tests.rs"]
mod nonrectangular_site_tests;
