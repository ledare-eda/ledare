// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The wires: each segment's relations, pads at its ends and footprint; the
//! straight runs, each one footprint as long as its pads' area needs, with
//! its wire's far ends past its free ends (`run_footprints`); and what each
//! footprint is joined to of the metal that it may overlap (`joins`).

use std::collections::{BTreeSet, HashMap};

use constraints::Constraints;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rows::{OverhangEnd, landing_layer};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::Segment;
use metric::Solver;
use placing::{Expr, Footprint, Wide};
use proofs::{direction, um};
use reading::Read;
use routing_ir::horizontal;
use shapes::Shape;
use tech::Tech;
use via_rows::OptionRows;

use super::pad_sets::Pads;
use super::{Error, add, names, of};

/// Why each point at the end of a wire of a stated width is as wide as it
/// is, where nothing else says (`read.widened_by`).
pub(super) fn ends_widened(read: &mut Read) {
    if read.stated.is_empty() {
        return;
    }
    for n in &read.graph.nodes {
        let name = proofs::name(n);
        if matches!(n.kind, Some(Kind::Pin(_))) || read.widened_by.contains_key(name) {
            continue;
        }
        let point = of(&read.alias, name);
        let widest = read
            .graph
            .segments
            .iter()
            .filter(|s| {
                read.stated.contains(&s.name)
                    && (of(&read.alias, &s.start) == point || of(&read.alias, &s.end) == point)
            })
            .map(|s| s.width)
            .max();
        if let Some(widest) = widest {
            let why = format!(
                "at the end of a wire {} um wide by {}",
                um(widest.into()),
                widths::named(&read.graph.widths, of(&read.nets, name))
            );
            read.widened_by.insert(name.to_string(), why);
        }
    }
}

/// Each segment's relations, along and across, its length in the
/// objective, its pads at its ends (`pad_sets.caps`) and its footprint.
pub(super) fn segment_footprints<S: Solver + Clone>(
    read: &Read,
    pad_sets: &mut Pads,
    constraints: &mut Constraints<S>,
    footprints: &mut Vec<Footprint>,
) -> Result<(), Error> {
    let tech = read.tech;
    for s in &read.graph.segments {
        let wide = placing::wide(tech, s.width, &s.layer)?;
        let half = floor_div_wide(wide, 2);
        let (along, across) = if horizontal(s) {
            ("x", "y")
        } else {
            ("y", "x")
        };
        let towards = direction(s);
        constraints.equal(
            &format!("{}.{across}", s.start),
            &format!("{}.{across}", s.end),
            &format!("{}: {towards} alignment", s.name),
            &names(&[&s.name]),
            "",
        )?;
        let (before, after) = if matches!(towards, "right" | "up") {
            (&s.start, &s.end)
        } else {
            (&s.end, &s.start)
        };
        constraints.add(
            &format!("{before}.{along}"),
            &format!("{after}.{along}"),
            tech.grid().into(),
            &format!("{}: positive {towards} length", s.name),
            &names(&[&s.name]),
            "",
        )?;
        // A wire to a boundary is as long as the edge makes it, and a wire
        // to a reaching end as long as its counterparts make it.
        let held = |n: &str| read.boundaries.contains_key(n) || read.reaching.contains_key(n);
        if !held(&s.start) && !held(&s.end) {
            for (endpoint, coefficient) in [(after, 1), (before, -1)] {
                let variable = format!("{endpoint}.{along}");
                let was = constraints
                    .objective
                    .get(variable.as_str())
                    .copied()
                    .unwrap_or(0);
                constraints.objective.insert(variable, was + coefficient);
            }
        }
        let net = of(&read.nets, &s.start);
        let edge = |v: i128| i64::try_from(v).expect("a wire's half of 64 bits");
        let square = Rect::checked(edge(-half), edge(-half), edge(half), edge(half))
            .unwrap_or_else(|e| panic!("{e}"));
        for end in [&s.start, &s.end] {
            let cap = Shape::new(&s.layer, square, net);
            pad_sets.push(end, cap.clone(), false);
            if let Some(Kind::Via(via)) = &of(&read.nodes, end).kind
                && let Some(at) = &via.at
            {
                pad_sets.push(at, cap, false);
            }
        }
        let joins = BTreeSet::from([
            of(&read.alias, &s.start).clone(),
            of(&read.alias, &s.end).clone(),
        ]);
        let (x0, y0, x1, y1) = if horizontal(s) {
            (
                Expr::new(&format!("{before}.x"), -half),
                Expr::new(&format!("{}.y", s.start), -half),
                Expr::new(&format!("{after}.x"), half),
                Expr::new(&format!("{}.y", s.start), half),
            )
        } else {
            (
                Expr::new(&format!("{}.x", s.start), -half),
                Expr::new(&format!("{before}.y"), -half),
                Expr::new(&format!("{}.x", s.start), half),
                Expr::new(&format!("{after}.y"), half),
            )
        };
        footprints.push(Footprint {
            owner: s.name.clone(),
            layer: s.layer.clone(),
            net: net.clone(),
            x0,
            y0,
            x1,
            y1,
            joins,
            of: Vec::new(),
        });
    }
    Ok(())
}

/// What a run's least length depends on: its layer, whether it runs along
/// x, its width, and the rectangles on its layer of the pads before and
/// after it.
pub(super) type RunKey = (String, bool, i128, Vec<Rect>, Vec<Rect>);

/// How long `run` must be between the pads `before` and `after` it
/// (`graph_rows::least_length`), held in `least_lengths` by what it
/// depends on.
fn run_length(
    tech: &Tech,
    least_lengths: &mut HashMap<RunKey, i128>,
    run: &Segment,
    before: &[Shape],
    after: &[Shape],
    wide: i128,
) -> Result<i128, Error> {
    let on = |pads: &[Shape]| -> Vec<Rect> {
        pads.iter()
            .filter(|s| s.layer == run.layer)
            .map(|s| s.rect)
            .collect()
    };
    let key = (
        run.layer.clone(),
        horizontal(run),
        wide,
        on(before),
        on(after),
    );
    if let Some(&found) = least_lengths.get(&key) {
        return Ok(found);
    }
    let found = graph_rows::least_length(tech, run, before, after, wide)?;
    least_lengths.insert(key, found);
    Ok(found)
}

/// What the straight runs give the assembly (`Runs`): the footprints with
/// each run's segments as one, each segment's own, the wires' far ends past
/// the runs' free ends (`OverhangEnd`), in the runs' order, and the runs
/// whose least length waits on their copper groups (`Waived`).
pub(super) struct Runs {
    pub(super) physical: Vec<Footprint>,
    pub(super) local_segments: Ordered<String, Footprint>,
    pub(super) overhangs: Vec<OverhangEnd>,
    pub(super) waived: Vec<Waived>,
    /// Straight runs that carry an independent minimum-area guarantee
    /// (`run_least` or native metal meeting the layer's area): excludes
    /// `area_waived` runs.
    pub(super) area_backed: BTreeSet<usize>,
}

/// A straight run of which a copper group's `area_waived` names a segment
/// (`Waived`): by its place among the reading's runs, held a grid step long
/// between its far ends, `from` and `to`, until its groups grant it the
/// area of their other metal (`copper_groups`), or else as long as its own
/// pads' area needs (`run_least`); and whether its wire stands past either
/// end's point (`overhung`).
pub(super) struct Waived {
    pub(super) run: usize,
    pub(super) from: String,
    pub(super) to: String,
    pub(super) overhung: (bool, bool),
}

/// The points that a straight run's segments run between, before and
/// after it along it, the run's first segment's start and its last's end,
/// as a run's segments run right or up; and the axis along it.
fn run_ends(run: &[Segment]) -> (&str, &str, &'static str) {
    let (first, last) = (&run[0], &run[run.len() - 1]);
    let along = if horizontal(first) { "x" } else { "y" };
    if matches!(direction(first), "right" | "up") {
        (&first.start, &last.end, along)
    } else {
        (&last.end, &first.start, along)
    }
}

/// The names of a straight run's segments, in their order along it, and
/// the reason by which the solve holds it as long as its area needs.
fn run_named(run: &[Segment]) -> (Vec<String>, String) {
    let names: Vec<String> = run.iter().map(|s| s.name.clone()).collect();
    let area = format!("run of {}: minimum area", names.join(", "));
    (names, area)
}

/// Hold `run` as long between `from` and `to`, its far ends' variables
/// along it, as the area of its metal with its ends' pads needs
/// (`run_least`), by option where the solve chooses its pads
/// (`site_picks`), which that option holds, and at least the least of
/// them, which any does: between its ends' points as `run_length` finds
/// it, or, where its wire may stand past either (`overhung`, its low end
/// and its high end), between its far ends as
/// `graph_rows::least_overhung_length` does.
#[allow(clippy::too_many_arguments)]
pub(super) fn run_least<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    least_lengths: &mut HashMap<RunKey, i128>,
    run: &[Segment],
    (from, to): (&str, &str),
    overhung: (bool, bool),
) -> Result<(), Error> {
    let tech = read.tech;
    let first = &run[0];
    let wide = placing::wide(tech, first.width, &first.layer)?;
    let (before, after, _) = run_ends(run);
    let (run_names, area) = run_named(run);
    let mut length = |before: &[Shape], after: &[Shape]| -> Result<i128, Error> {
        if overhung.0 || overhung.1 {
            Ok(graph_rows::least_overhung_length(
                tech, first, before, after, wide, overhung,
            )?)
        } else {
            run_length(tech, least_lengths, first, before, after, wide)
        }
    };
    let ending = pad_sets.choices_at(&[before, after]);
    let least_run = if !ending.is_empty() {
        let picks = via_rows::site_picks(&ending, &area, true)?;
        let mut lengths = Vec::new();
        for p in &picks {
            lengths.push(length(
                &pad_sets.caps_of(before, p),
                &pad_sets.caps_of(after, p),
            )?);
        }
        let mut least: Option<i128> = None;
        for p in via_rows::free_picks(&ending, &area)? {
            let found = length(&pad_sets.caps_of(before, &p), &pad_sets.caps_of(after, &p))?;
            least = Some(least.map_or(found, |l| l.min(found)));
        }
        let run_refs: Vec<&str> = run_names.iter().map(String::as_str).collect();
        for (pick, length) in picks.iter().zip(lengths) {
            option_rows
                .of(pick)
                .push(Wide::new(from, to, length, &area, &run_refs));
        }
        // Every group gives a free pick at least, so `least` is set.
        least.expect("a free pick")
    } else {
        length(of(&pad_sets.caps, before), of(&pad_sets.caps, after))?
    };
    constraints.add(from, to, least_run, &area, &run_names, "")?;
    Ok(())
}

/// The wire's far end past `node`, the point of a free end of the straight
/// run that `segment` ends on `along`, its `high` end where set, as the
/// solve's variable of its own (`overhang_end`; graph.proto's
/// `Segment.start_overhang`, `end_overhang`): past the point at least as far
/// as the pads at it reach past the wire's half width along it
/// (`graph_rows::pad_reach`), by option where the solve chooses their cuts
/// (`site_picks`), which that option holds, and the least of them, which
/// any does, so that the wire adds no metal past the pads until the area
/// asks it; at most that and what the layer's minimum area asks of the wire
/// alone (`graph_rows::most_overhang`) past the point; each a difference
/// that names the run's segments; and in the wire length twice, so that the
/// solve stands the run's own ends apart before it stands its wire past
/// them and keeps it at the pads' reach where nothing asks it past; and
/// among the ties after the nodes'.
#[allow(clippy::too_many_arguments)]
fn overhang_end<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    option_rows: &mut OptionRows,
    run_names: &[String],
    segment: &Segment,
    node: &str,
    along: &'static str,
    high: bool,
    wide: i128,
) -> Result<OverhangEnd, Error> {
    let tech = read.tech;
    let variable = format!(
        "$overhang.{}.{}",
        segment.name,
        if high { "high" } else { "low" }
    );
    let point = format!("{node}.{along}");
    // The far end at least `by` past the point, as a difference.
    let past = |by: i128, reason: &str| -> Wide {
        let names: Vec<&str> = run_names.iter().map(String::as_str).collect();
        if high {
            Wide::new(&point, &variable, by, reason, &names)
        } else {
            Wide::new(&variable, &point, by, reason, &names)
        }
    };
    let way = if high { "beyond" } else { "before" };
    let reaching = format!(
        "{}: its wire's far end {way} {node} along {along} as far as its pads there reach",
        segment.name
    );
    let reach =
        |pads: &[Shape]| graph_rows::pad_reach(pads, &segment.layer, along == "x", high, wide);
    let choices = pad_sets.choices_at(&[node]);
    let most_reach = if choices.is_empty() {
        let found = reach(of(&pad_sets.caps, node));
        add(constraints, &past(found, &reaching))?;
        found
    } else {
        let mut most = 0;
        for pick in via_rows::site_picks(&choices, &reaching, true)? {
            let found = reach(&pad_sets.caps_of(node, &pick));
            most = most.max(found);
            option_rows.of(&pick).push(past(found, &reaching));
        }
        let mut least: Option<i128> = None;
        for pick in via_rows::free_picks(&choices, &reaching)? {
            let found = reach(&pad_sets.caps_of(node, &pick));
            least = Some(least.map_or(found, |l| l.min(found)));
        }
        // Every group gives a free pick at least, so `least` is set.
        add(constraints, &past(least.expect("a free pick"), &reaching))?;
        most
    };
    let most = most_reach + graph_rows::most_overhang(tech, &segment.layer, wide)?;
    let mut farthest = past(
        -most,
        &format!(
            "{}: its wire's far end at most {} um {way} {node} along {along}, past its pads as \
             far as {}'s minimum area asks of its wire alone",
            segment.name,
            um(most),
            segment.layer
        ),
    );
    std::mem::swap(&mut farthest.before, &mut farthest.after);
    add(constraints, &farthest)?;
    let (low, up) = if high {
        (point.as_str(), variable.as_str())
    } else {
        (variable.as_str(), point.as_str())
    };
    for (variable, coefficient) in [(up, 2), (low, -2)] {
        let was = constraints.objective.get(variable).copied().unwrap_or(0);
        constraints
            .objective
            .insert(variable.to_string(), was + coefficient);
    }
    constraints.ties.push(variable.clone());
    Ok(OverhangEnd {
        variable,
        segment: segment.name.clone(),
        node: node.to_string(),
        layer: segment.layer.clone(),
        net: of(&read.nets, node).clone(),
        axis: along,
        high,
        wide,
    })
}

/// `footprints` with each straight run's segments as one footprint, each
/// run as long as its pads' area needs, by option where the solve chooses
/// its pads (`run_least`); each segment's own footprint; the wires' far
/// ends past the runs' free ends that the graph allows them past
/// (`overhang_end`), the run's first segment's own footprint from its far
/// end at its low end, its last's to its far end at its high end, and the
/// run's least length between its far ends; and the runs that a copper
/// group's `area_waived` names a segment of, held a grid step long until
/// their groups are read (`Runs`).
pub(super) fn run_footprints<S: Solver + Clone>(
    read: &Read,
    pad_sets: &Pads,
    constraints: &mut Constraints<S>,
    footprints: &[Footprint],
    option_rows: &mut OptionRows,
) -> Result<Runs, Error> {
    let tech = read.tech;
    // Area belongs to a continuous straight run, not each authored
    // subdivision. Keep local footprints for order/export references; use
    // the union for physical separation and emission.
    let segment_names: BTreeSet<&str> = read
        .graph
        .segments
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    let mut local_segments: Ordered<String, Footprint> = Ordered::new();
    for f in footprints
        .iter()
        .filter(|f| segment_names.contains(f.owner.as_str()))
    {
        local_segments.insert(f.owner.clone(), f.clone());
    }
    // The segments whose runs take their area from their copper groups.
    let waiving: BTreeSet<&str> = read
        .graph
        .copper_groups
        .iter()
        .flat_map(|g| g.area_waived.iter().map(String::as_str))
        .collect();
    // The least lengths of runs, by what they depend on: most runs end at
    // pads like others'.
    let mut least_lengths: HashMap<RunKey, i128> = HashMap::new();
    let mut physical: Vec<Footprint> = footprints
        .iter()
        .filter(|f| !local_segments.contains_key(f.owner.as_str()))
        .cloned()
        .collect();
    let mut overhangs: Vec<OverhangEnd> = Vec::new();
    let mut waived: Vec<Waived> = Vec::new();
    let mut area_backed: BTreeSet<usize> = BTreeSet::new();
    for (index, run) in read.runs.iter().enumerate() {
        let (first, last) = (&run[0], &run[run.len() - 1]);
        let wide = placing::wide(tech, first.width, &first.layer)?;
        let half = floor_div_wide(wide, 2);
        let (before, after, along) = run_ends(run);
        let towards = direction(first);
        let (run_names, area) = run_named(run);
        let native = run.iter().any(|s| {
            [&s.start, &s.end].iter().any(|n| {
                read.native_area
                    .contains(&(of(&read.alias, n).clone(), first.layer.clone()))
            })
        });
        // The wire's far ends, past the run's free ends where the graph
        // allows it (the reading's `overhangs_checked`), else the ends'
        // points.
        let mut from = format!("{before}.{along}");
        let mut to = format!("{after}.{along}");
        if first.start_overhang {
            let end = overhang_end(
                read,
                pad_sets,
                constraints,
                option_rows,
                &run_names,
                first,
                before,
                along,
                false,
                wide,
            )?;
            let head = local_segments
                .get_mut(first.name.as_str())
                .expect("a segment's footprint");
            if along == "x" {
                head.x0 = Expr::new(&end.variable, -half);
            } else {
                head.y0 = Expr::new(&end.variable, -half);
            }
            from.clone_from(&end.variable);
            overhangs.push(end);
        }
        if last.end_overhang {
            let end = overhang_end(
                read,
                pad_sets,
                constraints,
                option_rows,
                &run_names,
                last,
                after,
                along,
                true,
                wide,
            )?;
            let tail = local_segments
                .get_mut(last.name.as_str())
                .expect("a segment's footprint");
            if along == "x" {
                tail.x1 = Expr::new(&end.variable, half);
            } else {
                tail.y1 = Expr::new(&end.variable, half);
            }
            to.clone_from(&end.variable);
            overhangs.push(end);
        }
        let overhung = (first.start_overhang, last.end_overhang);
        if native {
            constraints.add(&from, &to, tech.grid().into(), &area, &run_names, "")?;
            area_backed.insert(index);
        } else if run.iter().any(|s| waiving.contains(s.name.as_str())) {
            // A grid step long until its copper groups are read, which
            // grant it their other metal's area or hold it as its own pads
            // need (`copper_groups`).
            constraints.add(&from, &to, tech.grid().into(), &area, &run_names, "")?;
            waived.push(Waived {
                run: index,
                from: from.clone(),
                to: to.clone(),
                overhung,
            });
        } else {
            run_least(
                read,
                pad_sets,
                constraints,
                option_rows,
                &mut least_lengths,
                run,
                (&from, &to),
                overhung,
            )?;
            area_backed.insert(index);
        }
        let head = of(&local_segments, &first.name);
        let tail = of(&local_segments, &last.name);
        let mut joins = BTreeSet::new();
        for s in run {
            joins.insert(of(&read.alias, &s.start).clone());
            joins.insert(of(&read.alias, &s.end).clone());
        }
        physical.push(Footprint {
            x0: if towards == "left" {
                &tail.x0
            } else {
                &head.x0
            }
            .clone(),
            x1: if towards == "right" {
                &tail.x1
            } else {
                &head.x1
            }
            .clone(),
            y0: if towards == "down" {
                &tail.y0
            } else {
                &head.y0
            }
            .clone(),
            y1: if towards == "up" { &tail.y1 } else { &head.y1 }.clone(),
            joins,
            ..head.clone()
        });
    }
    Ok(Runs {
        physical,
        local_segments,
        overhangs,
        waived,
        area_backed,
    })
}

/// What each of `footprints` is joined to of the metal that it may
/// overlap: a landing's pad on its track's layer (`landing_layer`), the
/// track's run, and a run's ends, the run; and the landings refused that
/// the rules keep from their tracks' cuts (`unstacked`).
pub(super) fn joins(read: &Read, footprints: &mut [Footprint]) -> Result<(), Error> {
    // A landing's pad on its track's layer is the track's metal: joined to
    // the track's run, to its ends, and, through the run, to the other pads
    // on it, wherever along the track the landing stands.
    let mut owned: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in footprints.iter().enumerate() {
        owned.entry(f.owner.as_str()).or_default().push(i);
    }
    let mut joined: Vec<(usize, String)> = Vec::new();
    for (name, track) in read.tracks.iter() {
        let Some(run) = &track.run else {
            continue;
        };
        for &i in owned.get(run[0].name.as_str()).into_iter().flatten() {
            joined.push((i, of(&read.alias, name).clone()));
        }
    }
    for (i, joint) in joined {
        footprints[i].joins.insert(joint);
    }
    // End pads joined by one selected straight conductor are parts of that
    // conductor, even if their minimum-area metal overlaps. The runs that
    // each point ends a segment of, by the run's layer.
    let mut ending: HashMap<(&str, &str), BTreeSet<String>> = HashMap::new();
    for run in &read.runs {
        for s in run {
            for end in [&s.start, &s.end] {
                ending
                    .entry((run[0].layer.as_str(), end.as_str()))
                    .or_default()
                    .insert(format!("$run:{}", run[0].name));
            }
        }
    }
    for f in footprints.iter_mut() {
        let mut joins: BTreeSet<String> = ending
            .get(&(f.layer.as_str(), f.owner.as_str()))
            .cloned()
            .unwrap_or_default();
        if let Some(landing) = read.landings.get(f.owner.as_str())
            && let Some(on) = landing.on.as_option()
            && landing_layer(landing) == Some(f.layer.as_str())
        {
            let track = of(&read.tracks, &landing.name);
            joins.insert(of(&read.alias, &on.first).clone());
            joins.insert(of(&read.alias, &on.second).clone());
            if let Some(run) = &track.run {
                joins.insert(format!("$run:{}", run[0].name));
            }
        }
        if !joins.is_empty() {
            // Joined, the footprint is of no fill's objects (`of`).
            f.joins.extend(joins);
            f.of = Vec::new();
        }
    }
    graph_rows::unstacked(
        read.tech,
        &read.landings,
        &read.tracks,
        footprints,
        &read.alias,
    )?;
    Ok(())
}
