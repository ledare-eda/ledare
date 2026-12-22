// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The vias' rooms in the solve (decisions/routing.md, "The
//! lowering makes room for a second cut at every via that would make a
//! ..."): each option's pads and footprints (`choice_footprints`,
//! `chosen_footprints`, `two_cuts`, `within_two`), the bounds at the sites
//! where the options of several choices meet (`edge_bounds`,
//! `pin_windows`, `site_picks`, `free_groups`, `free_picks`), and the
//! choices as rows of the solve, with the objective's terms (`OptionRows`,
//! `choose_cuts`; "The lowering's objective is lexicographic: ..."), each
//! option's levels of one definition that the solve's terms and a
//! drawing's report share (`option_levels`, `levels_at`). Its
//! mappings keep their order of insertion (`exact::Ordered`), and a pick of
//! the choices' options keeps its choices' order, so that the solve's rows
//! and ties and the refusals' words depend on no hash's order
//! (decisions.md, "Results are reproducible, ..."). Each refusal is the
//! first that it meets, in the lowering's own words. Its arithmetic is
//! exact: a difference or a row is refused past the 64 bits of the
//! Constraints and the metric where they take it (`constraints::row`,
//! `Constraints::add`), and a length past those of the rules before they
//! take it, a restriction of the input (decisions/routing.md, "The
//! lowering's requests and its results ... are messages ...").

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use constraints::Constraints;
use devices::primitives;
use exact::{Ordered, floor_div_wide};
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Via};
use metric::{Determined, Row, Solver};
use num_bigint::BigUint;
use placing::{Expr, Footprint, Region, Wide, at};
use results::{CutChoice, Way, way};
use shapes::Shape;
use sides::NearPair;
use tech::Tech;

/// Why the vias' rooms can't be stated: the lowering's refusal
/// (`LayoutError`); an UnspecifiedGeometry, native metal that rules out
/// what the routing leaves open; the relations' own failure (a
/// ConstraintError, the differences' cycle that a distance checks first);
/// or the rules' (`TechError`).
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    Layout(String),
    Geometry(String),
    Budget(String),
    Constraint(metric::Error),
    Rules(tech::Error),
}

impl From<metric::Error> for Error {
    fn from(error: metric::Error) -> Error {
        match error {
            // A refusal of the request, a LayoutError.
            metric::Error::Refused(text) => Error::Layout(text),
            error => Error::Constraint(error),
        }
    }
}

impl From<tech::Error> for Error {
    fn from(error: tech::Error) -> Error {
        Error::Rules(error)
    }
}

impl From<devices::Error> for Error {
    fn from(error: devices::Error) -> Error {
        match error {
            devices::Error::Tech(error) => Error::Rules(error),
            // The devices' other errors, a bug's here: no array's inset or
            // count of cuts meets one on the rules.
            other => panic!("{other}"),
        }
    }
}

/// A pick of the options of some choices, each choice by name with its
/// option's index, in the order of its choices.
pub type Pick = Vec<(String, usize)>;

/// `pick`'s option of the choice `name`, None where it names none.
fn picked(pick: &Pick, name: &str) -> Option<usize> {
    pick.iter().find(|(n, _)| n == name).map(|&(_, k)| k)
}

/// A way of a choice's cuts as the refusals name it: two along x or y, or
/// one cut.
fn way_word(way: Way) -> &'static str {
    match way {
        Way::X => "x",
        Way::Y => "y",
        Way::One => "one cut",
    }
}

/// `difference` stated (`Constraints::add`), refused where the Constraints
/// would hold it past their 64 bits.
fn add<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    difference: &Wide,
) -> Result<(), Error> {
    constraints.add(
        &difference.before,
        &difference.after,
        difference.distance,
        &difference.reason,
        &difference.names,
        "",
    )?;
    Ok(())
}

/// The footprints of a via whose cuts the solve chooses, from its pads by
/// option (`options`, each the via's shapes about its point), or from the
/// rooms of their end pads by option (`end_rooms`), as `kind` names them,
/// "pad" or "room" (`choice_footprints`): on each layer whose shapes the
/// options draw alike, those shapes; on each other, the box of the option's
/// shapes there, each of whose edges where the options differ is a variable
/// of the solve of its own (`$<kind>.<via>.<layer>.<edge>`), the edge
/// rounded out to the grid. With those variables, and each option's differences, which
/// hold its edges where its shapes stand. Panics where an option draws
/// nothing on a layer that the first draws, as no via's options do.
pub fn choice_footprints(
    via: &str,
    net: &str,
    options: &[Vec<Shape>],
    joint: &str,
    grid: i64,
    kind: &str,
) -> (Vec<Footprint>, Vec<String>, Vec<Vec<Wide>>) {
    let mut fps = Vec::new();
    let mut variables = Vec::new();
    let mut rows: Vec<Vec<Wide>> = vec![Vec::new(); options.len()];
    let joins = BTreeSet::from([joint.to_string()]);
    let mut layers: Vec<&str> = Vec::new();
    for s in &options[0] {
        if !layers.contains(&s.layer.as_str()) {
            layers.push(&s.layer);
        }
    }
    let grid = i128::from(grid);
    for layer in layers {
        let rects: Vec<Vec<Rect>> = options
            .iter()
            .map(|o| {
                o.iter()
                    .filter(|s| s.layer == layer)
                    .map(|s| s.rect)
                    .collect()
            })
            .collect();
        if rects.iter().all(|r| *r == rects[0]) {
            fps.extend(
                options[0]
                    .iter()
                    .filter(|s| s.layer == layer)
                    .map(|s| at(via, via, s, joins.clone())),
            );
            continue;
        }
        let boxes: Vec<Rect> = rects
            .iter()
            .map(|r| Rect::bounding(r.iter().copied()).expect("an option's shapes on the layer"))
            .collect();
        let mut exprs: Vec<Expr> = Vec::new();
        for edge in ["x0", "y0", "x1", "y1"] {
            let point = format!("{via}.{}", &edge[..1]);
            // Out to the grid: a low edge down, a high edge up.
            let offsets: Vec<i128> = boxes
                .iter()
                .map(|b| {
                    let value = i128::from(match edge {
                        "x0" => b.x0,
                        "y0" => b.y0,
                        "x1" => b.x1,
                        _ => b.y1,
                    });
                    let steps = if edge.ends_with('0') {
                        floor_div_wide(value, grid)
                    } else {
                        -floor_div_wide(-value, grid)
                    };
                    steps * grid
                })
                .collect();
            if offsets.iter().all(|&o| o == offsets[0]) {
                exprs.push(Expr::new(&point, offsets[0]));
                continue;
            }
            let variable = format!("${kind}.{via}.{layer}.{edge}");
            variables.push(variable.clone());
            exprs.push(Expr::new(&variable, 0));
            let why = if kind == "room" {
                format!("{via}: its end pads' room on {layer} by its cuts")
            } else {
                format!("{via}: its {layer} by its cuts")
            };
            for (k, &o) in offsets.iter().enumerate() {
                rows[k].push(Wide::new(&point, &variable, o, &why, &[via]));
                rows[k].push(Wide::new(&variable, &point, -o, &why, &[via]));
            }
        }
        let [x0, y0, x1, y1]: [Expr; 4] = exprs.try_into().expect("four edges");
        fps.push(Footprint {
            owner: via.into(),
            layer: layer.into(),
            net: net.into(),
            x0,
            y0,
            x1,
            y1,
            joins: joins.clone(),
            of: Vec::new(),
        });
    }
    (fps, variables, rows)
}

/// The differences that hold wherever any option of `rows` (each option's
/// differences) holds (`edge_bounds`): of each pair that every option
/// bounds, the least of their distances, and none of a pair that some
/// option leaves free; in the order in which the pairs first come.
pub fn edge_bounds(rows: &[Vec<Wide>]) -> Vec<Wide> {
    let mut least: Ordered<(String, String), Wide> = Ordered::new();
    for option in rows {
        for d in option {
            let pair = (d.before.clone(), d.after.clone());
            match least.get(&pair) {
                Some(found) if d.distance >= found.distance => {}
                _ => least.insert(pair, d.clone()),
            }
        }
    }
    let shared: Vec<BTreeSet<(&str, &str)>> = rows
        .iter()
        .map(|option| {
            option
                .iter()
                .map(|d| (d.before.as_str(), d.after.as_str()))
                .collect()
        })
        .collect();
    least
        .iter()
        .filter(|((a, b), _)| shared.iter().all(|s| s.contains(&(a.as_str(), b.as_str()))))
        .map(|(_, d)| d.clone())
        .collect()
}

/// The choices whose vias' pads stand at a pin (`landings`).
pub type Landings<'l> = &'l dyn Fn(&str) -> Vec<CutChoice>;

/// A pin's window's differences as a pick of the options of what lands on
/// it draws it (`window_of`): the pin, its terminal and the pick; or the
/// refusal that drawing it meets.
pub type WindowOf<'w> = &'w dyn Fn(&str, &Shape, &Pick) -> Result<Vec<Wide>, Error>;

/// Each pin's window (`window_of`), by option of each choice of what lands
/// on it (`landings`), where the solve chooses its cuts, but jointly where
/// several land on a rail, which centres them all (`site_picks`)
/// (`pin_windows`). A window that an option's pads don't fit rules it out;
/// the least of the windows holds always, read by the groups that the
/// choices' vias form without statements, each alone (`free_groups`), but
/// jointly at a rail that several centre (`free_picks`). A LayoutError for
/// a terminal that nothing reaches on its layer, or a site whose bounds
/// couple too many ways.
#[allow(clippy::too_many_arguments)]
pub fn pin_windows<S: Solver + Clone>(
    terminals: &Ordered<String, Shape>,
    landings: Landings,
    caps: &Ordered<String, Vec<Shape>>,
    exported: &BTreeSet<String>,
    rails: &BTreeSet<String>,
    window_of: WindowOf,
    option_rows: &mut OptionRows,
    constraints: &mut Constraints<S>,
) -> Result<(), Error> {
    for (name, terminal) in terminals.iter() {
        let landing = landings(name);
        // `caps` holds every node's pads, a pin's among them.
        let pads = caps.get(name.as_str()).expect("a node's pads");
        if !exported.contains(name) && !pads.iter().any(|s| s.layer == terminal.layer) {
            return Err(Error::Layout(format!(
                "{name}: terminal has no incident segment or via on its layer"
            )));
        }
        if landing.is_empty() {
            for difference in window_of(name, terminal, &Vec::new())? {
                add(constraints, &difference)?;
            }
            continue;
        }
        let alone = landing.len() < 2 || !rails.contains(name);
        let groups: Vec<Vec<Pick>> = if alone {
            landing
                .iter()
                .map(|c| {
                    (0..c.options.len())
                        .map(|k| vec![(c.name.clone(), k)])
                        .collect()
                })
                .collect()
        } else {
            vec![site_picks(&landing, name, true)?]
        };
        for picks in &groups {
            for pick in picks {
                let differences = window_of(name, terminal, pick)?;
                option_rows.of(pick).extend(differences.iter().cloned());
                // A window that the option's pads don't fit rules it out.
                let mut bounds: Ordered<(&str, &str), i128> = Ordered::new();
                for d in &differences {
                    bounds.insert((d.before.as_str(), d.after.as_str()), d.distance);
                }
                let contradicts = bounds
                    .iter()
                    .any(|(&(a, b), &d)| bounds.get(&(b, a)).is_some_and(|&back| d + back > 0));
                if contradicts {
                    let taken: Vec<&str> = landing
                        .iter()
                        .filter_map(|c| picked(pick, &c.name).map(|k| way_word(way(&c.options[k]))))
                        .collect();
                    option_rows.drop(
                        pick,
                        &format!(
                            "{name}'s native pin window holds no pad of {}",
                            taken.join(", ")
                        ),
                    );
                }
            }
        }
        let mut groups: Vec<Vec<Pick>> = free_groups(&landing, name)?
            .into_iter()
            .map(|(_, picks)| picks)
            .collect();
        if rails.contains(name) && groups.len() > 1 {
            groups = vec![free_picks(&landing, name)?];
        }
        for picks in &groups {
            let free: Vec<Vec<Wide>> = picks
                .iter()
                .map(|p| window_of(name, terminal, p))
                .collect::<Result<_, _>>()?;
            for difference in edge_bounds(&free) {
                add(constraints, &difference)?;
            }
        }
    }
    Ok(())
}

/// The most combinations of the options of the choices that meet at a site
/// that a bound which couples them reads (`site_picks`): 3 x 3 at a run's
/// two ends, which most sites need at most; more is refused, as a model
/// that grows as 3 to the power of the choices would run into the work
/// limit unseen.
pub const JOINT: u32 = 81;

/// Each combination of `ways`, in order, the last varying fastest.
fn product<T: Clone>(ways: &[Vec<T>]) -> Vec<Vec<T>> {
    let mut found: Vec<Vec<T>> = vec![Vec::new()];
    for options in ways {
        found = found
            .iter()
            .flat_map(|before| {
                options.iter().map(move |o| {
                    let mut next = before.clone();
                    next.push(o.clone());
                    next
                })
            })
            .collect();
    }
    found
}

/// The product of `counts`, exact: a count past 64 bits is refused as more
/// than `JOINT` all the same, and said whole.
fn count_of(counts: impl Iterator<Item = usize>) -> BigUint {
    counts.fold(BigUint::from(1u32), |total, n| total * BigUint::from(n))
}

/// The picks by which a bound at `site` that couples `choices`, the choices
/// whose vias' pads meet there, reads their pads (`site_picks`): each
/// combination of their options, or with `kept` of those that their
/// statements and the kind's mode keep. A LayoutError where more than
/// `JOINT` combinations couple, naming each choice's vias and the ways that
/// the bound reads, with the remedy.
pub fn site_picks(choices: &[CutChoice], site: &str, kept: bool) -> Result<Vec<Pick>, Error> {
    let ways: Vec<Vec<usize>> = choices
        .iter()
        .map(|c| {
            (0..c.options.len())
                .filter(|&k| !kept || !c.left_out.contains(&way(&c.options[k])))
                .collect()
        })
        .collect();
    let count = count_of(ways.iter().map(Vec::len));
    if count > BigUint::from(JOINT) {
        let each: Vec<String> = choices
            .iter()
            .zip(&ways)
            .map(|(c, w)| {
                let vias: Vec<&str> = c.members.iter().map(|(v, _)| v.as_str()).collect();
                let taken: Vec<&str> = w.iter().map(|&k| way_word(way(&c.options[k]))).collect();
                format!("{} ({})", vias.join(", "), taken.join(", "))
            })
            .collect();
        let remedy = if kept {
            "state the rooms of some of their vias (two_cuts, single_cuts), which keep one way \
             each"
        } else {
            "the bound reads every way of each, whatever is stated, so draw fewer vias' pads \
             here, of fewer choices"
        };
        return Err(Error::Layout(format!(
            "{site}: the pads of {} choices' vias meet here, whose bound couples {count} \
             combinations of their ways, more than {JOINT}: {}; {remedy}",
            choices.len(),
            each.join("; ")
        )));
    }
    Ok(product(&ways)
        .into_iter()
        .map(|ks| choices.iter().map(|c| c.name.clone()).zip(ks).collect())
        .collect())
}

/// A group of choices that their vias form without statements, with its
/// picks.
pub type Group = (Vec<CutChoice>, Vec<Pick>);

/// The groups that the vias of `choices` form without statements
/// (`CutChoice.free`), each with its choices and its picks, by which what
/// the lowering reads before the solve at `site` reads their pads
/// (`free_groups`): the group's choices at one way alike, every way that
/// they all have; where the choices share no way, each combination of
/// theirs (`site_picks`).
pub fn free_groups(choices: &[CutChoice], site: &str) -> Result<Vec<Group>, Error> {
    let mut groups: Ordered<String, Vec<CutChoice>> = Ordered::new();
    for c in choices {
        let key = if c.free.is_empty() { &c.name } else { &c.free };
        groups.setdefault(key.clone(), Vec::new).push(c.clone());
    }
    let mut found = Vec::new();
    for (_, members) in groups.iter() {
        let ways: Vec<Vec<Way>> = members
            .iter()
            .map(|c| c.options.iter().map(|o| way(o)).collect())
            .collect();
        let common: Vec<Way> = Way::ALL
            .into_iter()
            .filter(|w| ways.iter().all(|own| own.contains(w)))
            .collect();
        let picks: Vec<Pick> = if common.is_empty() {
            site_picks(members, site, false)?
        } else {
            common
                .iter()
                .map(|w| {
                    members
                        .iter()
                        .zip(&ways)
                        .map(|(c, own)| {
                            (
                                c.name.clone(),
                                own.iter().position(|x| x == w).expect("a common way"),
                            )
                        })
                        .collect()
                })
                .collect()
        };
        found.push((members.clone(), picks));
    }
    Ok(found)
}

/// Each combination of the picks of the groups that the vias of `choices`
/// form without statements (`free_groups`), by which a bound before the
/// solve at `site` that couples the groups reads their pads (`free_picks`):
/// a LayoutError past `JOINT`, naming each group's vias and the ways read,
/// which statements don't narrow.
pub fn free_picks(choices: &[CutChoice], site: &str) -> Result<Vec<Pick>, Error> {
    let groups = free_groups(choices, site)?;
    let count = count_of(groups.iter().map(|(_, picks)| picks.len()));
    if count > BigUint::from(JOINT) {
        let each: Vec<String> = groups
            .iter()
            .map(|(members, picks)| {
                let first = &members[0];
                let ways: BTreeSet<usize> = picks
                    .iter()
                    .map(|p| picked(p, &first.name).expect("the group's first choice"))
                    .collect();
                let vias: Vec<&str> = members
                    .iter()
                    .flat_map(|c| c.members.iter().map(|(v, _)| v.as_str()))
                    .collect();
                let taken: Vec<&str> = ways
                    .iter()
                    .map(|&k| way_word(way(&first.options[k])))
                    .collect();
                format!("{} ({})", vias.join(", "), taken.join(", "))
            })
            .collect();
        return Err(Error::Layout(format!(
            "{site}: the pads of {} groups' vias meet here, whose bound before the solve \
             couples {count} combinations of their ways, more than {JOINT}: {}; the bound \
             reads every way of each group, whatever is stated, so draw fewer vias' pads here, \
             of fewer groups",
            groups.len(),
            each.join("; ")
        )));
    }
    let picks: Vec<Vec<Pick>> = groups.into_iter().map(|(_, picks)| picks).collect();
    Ok(product(&picks)
        .into_iter()
        .map(|combination| {
            // The picks' entries in turn, a later entry of a choice
            // replacing an earlier one at its place, so that the choices
            // keep the order in which they first come.
            let mut merged: Pick = Vec::new();
            for pick in combination {
                for (name, k) in pick {
                    match merged.iter_mut().find(|(n, _)| *n == name) {
                        Some(entry) => entry.1 = k,
                        None => merged.push((name, k)),
                    }
                }
            }
            merged
        })
        .collect())
}

/// An optional nonrectangular site-rectangle or access-lane choice introduced
/// when a cut-choice pick (`pick`, and optional site-alternative `guard`) is
/// selected (for example, a matched-device two-cut enclosure square or a
/// nonrectangular access escape-lane choice on a cut-choice via).
#[derive(Clone, Debug)]
pub struct GuardedSiteChoice {
    pub pick: Pick,
    pub guard: Option<String>,
    pub name: String,
    pub options: Vec<Vec<Wide>>,
    pub reason: String,
    pub names: Vec<String>,
}

/// The rows that the choices of vias' cuts hold where their options are
/// taken, which `choose_cuts` states (`OptionRows`): each option's
/// differences, by choice (`by`); each joint option's, a pick of several
/// choices' options whose pads meet at a site, which hold where each takes
/// its option (`joint`); the options, and the picks, that native metal
/// rules out, each with what rules it out; and optional nonrectangular site
/// containment choices guarded by the cut-choice option that introduces them.
#[derive(Clone, Debug, Default)]
pub struct OptionRows {
    pub by: Ordered<String, Vec<Vec<Wide>>>,
    pub joint: Vec<(Pick, Vec<Wide>)>,
    pub dropped: Ordered<String, Ordered<usize, String>>,
    pub barred: Vec<(Pick, String)>,
    pub site_choices: Vec<GuardedSiteChoice>,
}

impl OptionRows {
    /// The rows of `pick`: its option's, of one choice, else a joint
    /// option's, new (`of`). Panics where `by` doesn't hold the choice or
    /// its option: it holds every choice's options.
    pub fn of(&mut self, pick: &Pick) -> &mut Vec<Wide> {
        if let [(name, k)] = pick.as_slice() {
            return &mut self.by.get_mut(name.as_str()).expect("a choice's options")[*k];
        }
        self.joint.push((pick.clone(), Vec::new()));
        &mut self.joint.last_mut().expect("the joint option").1
    }

    /// `pick` ruled out by native metal, `why` (`drop`).
    pub fn drop(&mut self, pick: &Pick, why: &str) {
        if let [(name, k)] = pick.as_slice() {
            self.dropped
                .setdefault(name.clone(), Ordered::new)
                .insert(*k, why.to_string());
        } else {
            self.barred.push((pick.clone(), why.to_string()));
        }
    }
}

/// The options that a choice keeps, by index, each with its binary and the
/// differences that it states.
pub type Kept = Ordered<usize, (String, Vec<Wide>)>;

/// A row of the metric, its terms, bounds and words, refused where a value
/// of it passes the 64 bits in which the metric holds it, where it is made
/// (`constraints::row`).
fn row(
    terms: Vec<(String, i128)>,
    lower: i128,
    upper: Option<i128>,
    reason: &str,
    names: &[String],
) -> Result<Row, Error> {
    Ok(constraints::row(
        terms, lower, upper, reason, names, "", "",
    )?)
}

/// The rows of `option_rows`' joint options, by the binaries of the options
/// that each choice keeps (`out`): each difference of a pick held where
/// each of its choices takes its option, relaxed by `units_big` for each
/// that doesn't, a choice that keeps one option taking it; none for a pick
/// of an option that the solve never takes; and each pick that native metal
/// rules out barred, an UnspecifiedGeometry where every choice of it keeps
/// its option alone.
#[cfg(test)]
fn joint_rows<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    option_rows: &OptionRows,
    out: &Ordered<String, Kept>,
    units_big: i128,
) -> Result<Vec<Row>, Error> {
    joint_rows_guarded(constraints, option_rows, out, units_big, &Guards::default())
}

/// `joint_rows` of a graph's sites (`joint_rows_guarded`): a pick of a
/// choice that a site's alternative holds held only where that alternative
/// is taken, and one that native metal bars of choices of one option each
/// ruling the alternative out rather than failing.
fn joint_rows_guarded<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    option_rows: &OptionRows,
    out: &Ordered<String, Kept>,
    units_big: i128,
    guards: &Guards<'_>,
) -> Result<Vec<Row>, Error> {
    // The guard of a pick: the first of its choices' that a site's
    // alternative holds, whose rows hold only where it is 1.
    let guard_of =
        |pick: &Pick| -> Option<&str> { pick.iter().find_map(|(name, _)| guards.choice(name)) };
    let deciding = |pick: &Pick| -> Option<Vec<String>> {
        let mut found = Vec::new();
        for (name, k) in pick {
            let options = out.get(name.as_str());
            let option = options.and_then(|o| o.get(k))?;
            if options.is_some_and(|o| o.len() > 1) {
                found.push(option.0.clone());
            }
        }
        Some(found)
    };
    let mut rows = Vec::new();
    let emit_joint = |constraints: &mut Constraints<S>,
                      pick: &Pick,
                      differences: &[Wide],
                      guard: Option<&str>,
                      rows: &mut Vec<Row>|
     -> Result<(), Error> {
        let Some(found) = deciding(pick) else {
            return Ok(());
        };
        if found.is_empty() {
            for difference in differences {
                match guard {
                    None => add(constraints, difference)?,
                    Some(g) => rows.push(guarded_difference(constraints, difference, g)?),
                }
            }
            return Ok(());
        }
        let n = i128::try_from(found.len()).expect("a count");
        for d in differences {
            let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
            if a != b {
                let mut terms = vec![(b, 1), (a, -1)];
                terms.extend(found.iter().map(|z| (z.clone(), -units_big)));
                rows.push(guarded(
                    row(terms, units - n * units_big, None, &d.reason, &d.names)?,
                    guard,
                ));
            } else if units > 0 {
                let terms = found.iter().map(|z| (z.clone(), -1)).collect();
                rows.push(guarded(
                    row(terms, 1 - n, None, &d.reason, &d.names)?,
                    guard,
                ));
            }
        }
        Ok(())
    };
    let emit_barred =
        |pick: &Pick, why: &str, guard: Option<&str>, rows: &mut Vec<Row>| -> Result<(), Error> {
            match deciding(pick) {
                Some(found) if found.is_empty() => {
                    let names: Vec<&str> = pick.iter().map(|(n, _)| n.as_str()).collect();
                    let why = format!("{}: {why}", names.join(", "));
                    match guard {
                        None => return Err(Error::Geometry(why)),
                        // The site's alternative that holds the pick can't be
                        // taken.
                        Some(g) => rows.push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &[])?),
                    }
                }
                Some(found) => {
                    let n = i128::try_from(found.len()).expect("a count");
                    let terms = found.iter().map(|z| (z.clone(), -1)).collect();
                    rows.push(guarded(row(terms, 1 - n, None, why, &[])?, guard));
                }
                None => {}
            }
            Ok(())
        };
    for (pick, differences) in &option_rows.joint {
        emit_joint(constraints, pick, differences, guard_of(pick), &mut rows)?;
    }
    for (g, pick, differences) in guards.guarded_joint {
        emit_joint(constraints, pick, differences, Some(g.as_str()), &mut rows)?;
    }
    for (pick, why) in &option_rows.barred {
        emit_barred(pick, why, guard_of(pick), &mut rows)?;
    }
    for (g, pick, why) in guards.guarded_barred {
        emit_barred(pick, why, Some(g.as_str()), &mut rows)?;
    }
    Ok(rows)
}

/// `made`, held only where `guard`, a site's alternative's binary, is 1
/// (`guarded`; proposals/done/lowering_construction_choices.md, "Conditional
/// encoding: ..."), or always where there is none.
fn guarded(made: Row, guard: Option<&str>) -> Row {
    match guard {
        Some(g) => made.with_enforcement(g.to_string(), false),
        None => made,
    }
}

/// `d`, `d.after >= d.before + d.distance`, as one row of the solve held
/// where `guard` is 1 (`guarded_difference`), its variables as the edges
/// state them and its distance in grid steps; a difference that the
/// pinned variables decide, a row of no terms, which holds only where the
/// guard is 0 where it fails.
fn guarded_difference<S: Solver + Clone>(
    constraints: &Constraints<S>,
    d: &Wide,
    guard: &str,
) -> Result<Row, Error> {
    let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
    let same = a == b;
    let terms = if same {
        Vec::new()
    } else {
        vec![(b, 1), (a, -1)]
    };
    let lower = if same && units <= 0 { 0 } else { units };
    Ok(guarded(
        row(terms, lower, None, &d.reason, &d.names)?,
        Some(guard),
    ))
}

/// Conditional coupling between a site alternative (`guard`) and one or more
/// unconditional base cut choices (`base_choices`) that `coupled_groups` or
/// `mirror_groups` merged when that alternative is materialized (`CoupledGroup`).
/// Keeps base choices unconditional while enforcing matching cut ways when
/// `guard == 1` and charging the exact objective delta of `combined` over
/// `base_choices`.
#[derive(Clone, Debug)]
pub struct CoupledGroup {
    pub orbit: usize,
    pub guard: String,
    pub priv_choice: Option<String>,
    pub base_choices: Vec<String>,
    pub combined: CutChoice,
}

/// Merge a non-empty connected set of co-active `CoupledGroup`s into a single
/// `CutChoice` (`merge_coupled_component`), shared between `coupled_rows`
/// objective accounting and `site_decide::merge_coupled_choices` projection.
/// `via_order` maps via names to their graph order so `name`, `members`, and
/// `line` match plain `via_choices::choices_of_cuts` / `line_axis` (which reads
/// the group's earliest via in graph order).
pub fn merge_coupled_component(
    groups: &[&CoupledGroup],
    via_order: &HashMap<&str, usize>,
) -> CutChoice {
    let order_of = |v: &str| via_order.get(v).copied().unwrap_or(usize::MAX);
    let earliest = groups
        .iter()
        .min_by_key(|cg| {
            cg.combined
                .members
                .iter()
                .map(|(v, _)| order_of(v))
                .min()
                .unwrap_or(usize::MAX)
        })
        .expect("a non-empty coupled component");
    let first = &earliest.combined;
    let mut members: Vec<(String, BTreeSet<String>)> = Vec::new();
    for cg in groups {
        for (v, cuts) in &cg.combined.members {
            if let Some((_, existing)) = members.iter_mut().find(|(mv, _)| mv == v) {
                existing.retain(|c| cuts.contains(c));
            } else {
                members.push((v.clone(), cuts.clone()));
            }
        }
    }
    members.retain(|(_, cuts)| !cuts.is_empty());
    members.sort_by_key(|(v, _)| order_of(v));
    let all_cuts: BTreeSet<String> = members
        .iter()
        .flat_map(|(_, cuts)| cuts.iter().cloned())
        .collect();
    let mut allowed: Vec<Way> = first.options.iter().map(|o| way(o)).collect();
    for cg in groups {
        let here: BTreeSet<Way> = cg.combined.options.iter().map(|o| way(o)).collect();
        allowed.retain(|w| here.contains(w));
    }
    let options: Vec<Vec<(String, Way)>> = allowed
        .into_iter()
        .map(|w| all_cuts.iter().map(|cut| (cut.clone(), w)).collect())
        .collect();
    let mut axis = first.axis.clone();
    for cg in groups {
        if axis != cg.combined.axis {
            axis = None;
        }
    }
    // Plain `via_choices::line_axis` derives the group's line axis solely from
    // its first via in graph order, so keep `earliest`'s `line` intact rather
    // than clearing it when later members disagree.
    let line = first.line.clone();
    let name = members
        .first()
        .map(|(v, _)| v.clone())
        .unwrap_or_else(|| first.name.clone());
    let free = name.clone();
    CutChoice {
        name,
        members,
        options,
        axis,
        line,
        left_out: BTreeSet::new(),
        free,
    }
}

/// The binaries of the sites' alternatives that hold some of the choices
/// of vias' cuts and of the pads' sides (`Guards`;
/// proposals/done/lowering_construction_choices.md, "Simplified `SingleCut` +
/// `CutChoice`"): a site-owned via's choice by its name, taken exactly
/// where its alternative is (`sum_k c[v, k] == b[S, alt]`), its rows held
/// only there; and a near pair, by its place, whose pad or shape is a
/// site's alternative's, its rows held only where that binary (or the
/// binary of two alternatives together) is 1. None of a graph without
/// sites, whose choices are taken always.
#[derive(Clone, Copy, Debug, Default)]
pub struct Guards<'g> {
    pub choices: Option<&'g Ordered<String, String>>,
    pub near: &'g [Option<String>],
    /// Explicitly accepted single-cut vias (`single_cuts` statements), whose
    /// connections by one cut `levels_at` does not count into `singles`.
    pub single: Option<&'g BTreeSet<String>>,
    /// Guarded option-row additions keyed only by base cut choices:
    /// `(guard, pick, differences)`.
    pub guarded_joint: &'g [(String, Pick, Vec<Wide>)],
    /// Guarded option-row exclusions keyed only by base cut choices:
    /// `(guard, pick, why)`.
    pub guarded_barred: &'g [(String, Pick, String)],
    /// Conditional couplings between a site alternative and unconditional base
    /// cut choices (`CoupledGroup`).
    pub coupled: &'g [CoupledGroup],
    /// Number of live alternatives per symmetry orbit, used to omit impossible
    /// `none` states when every live alternative of an orbit touches a coupled
    /// component.
    pub orbit_live: Option<&'g HashMap<usize, usize>>,
}

impl Guards<'_> {
    fn choice(&self, name: &str) -> Option<&str> {
        self.choices.and_then(|c| c.get(name)).map(String::as_str)
    }
}

/// The open choices of vias' cuts as the solve decides them: its levels
/// before the wires' length, the fewest single cuts and the pads' line
/// ends; its preference after the extent; the binaries' ties, the cuts'
/// alone; each choice's options that may hold, by index, each with its
/// binary and the differences that it states, which the caller states as
/// decided; the solve's rows of its own and their binaries, which the
/// caller drops then, by the ids that the Constraints gave them (`ids`,
/// `Constraints::release`); and of each pad of `near` that takes a side, by
/// its index, its sides' binaries, by the side's index.
#[derive(Clone, Debug)]
pub struct Decision {
    pub levels: Vec<(String, Ordered<String, i64>)>,
    pub preference: Ordered<String, i64>,
    pub ties: Vec<String>,
    pub options: Ordered<String, Kept>,
    pub rows: Vec<Row>,
    pub ids: Vec<usize>,
    pub binaries: Vec<String>,
    pub sides: Vec<(usize, Vec<(usize, String)>)>,
}

/// What `choose_cuts` states of its choices, as it goes.
#[derive(Default)]
struct Choosing {
    rows: Vec<Row>,
    binaries: Vec<String>,
    determined: Vec<Determined>,
    ties: Vec<String>,
    side_binaries: Vec<(usize, Vec<(usize, String)>)>,
    singles: Ordered<String, i64>,
    lines: Ordered<String, i64>,
    preference: Ordered<String, i64>,
    out: Ordered<String, Kept>,
    guard_pref_free: HashSet<(String, String)>,
}

/// Add `delta` to `map[name]`, accumulating rather than overwriting when
/// several fixed single-option choices share an alternative guard binary.
fn add_term(map: &mut Ordered<String, i64>, name: &str, delta: i64) {
    if delta == 0 {
        return;
    }
    let next = map.get(name).copied().unwrap_or(0) + delta;
    map.insert(name.to_string(), next);
}

/// Drop zero-valued entries from an objective map while preserving insertion
/// order.
fn nonzero(map: Ordered<String, i64>) -> Ordered<String, i64> {
    let mut out = Ordered::new();
    for (k, v) in map.iter() {
        if *v != 0 {
            out.insert(k.clone(), *v);
        }
    }
    out
}

/// The `free` deduplication key of `c`, matching `levels_at`.
fn free_key(c: &CutChoice) -> &str {
    if c.free.is_empty() { &c.name } else { &c.free }
}

/// Whether every member of `c` is an explicitly accepted single-cut via.
fn is_single_exempt(c: &CutChoice, single: Option<&BTreeSet<String>>) -> bool {
    single.is_some_and(|s| !c.members.is_empty() && c.members.iter().all(|(v, _)| s.contains(v)))
}

/// A node's name (`Node.name`).
fn node_name(node: &graph_rust_proto::ledare::routing::Node) -> &str {
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => panic!("a node of no kind"),
    }
}

/// The open choices of `choices` as rows of the solve (`choose_cuts`): a
/// binary for each option of a choice that the placed geometry doesn't rule
/// out, exactly one of them 1, an UnspecifiedGeometry naming what rules
/// each out where it rules them all out; each difference of the options' as
/// one row, an option without it relaxed by `big`, and the joint options'
/// rows; the pads' edges (`edges`, by via) fixed once the via's point and
/// binaries are; and for each pad of `near` whose taken way brings it near
/// another shape, a side of the shape that it stands on, of those that the
/// discovery problem left it, but where a statement holds the side
/// (`near_stated`). A choice of one
/// option states its differences. The fewest single cuts first, then the
/// pads' line ends, then, after the extent, the fewest rooms other than two
/// cuts along the axis that a group's wires all run along; then, in the
/// graph's order, each choice's first option that the terms before allow.
#[allow(clippy::too_many_arguments)]
pub fn choose_cuts<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    choices: &[CutChoice],
    option_rows: &OptionRows,
    edges: &Ordered<String, Vec<String>>,
    near: &[NearPair],
    big: i128,
) -> Result<Decision, Error> {
    choose_cuts_guarded(
        constraints,
        graph,
        choices,
        option_rows,
        edges,
        near,
        big,
        &Guards::default(),
    )
}

/// `choose_cuts` of a graph's sites (`choose_cuts_guarded`): each choice
/// that `guards` holds taken exactly where its site's alternative is, one of
/// its options' binaries 1 there and none elsewhere, every row of its own
/// held only there (an enforcement literal, not a relaxation by `big`,
/// which the pins of an alternative's coordinates at 0 where it isn't taken
/// would outrun), its options' terms of the objective counted there alone,
/// a choice of one option's on the alternative's binary, and a choice whose
/// every option native metal rules out ruling the alternative out rather
/// than failing; and each near pair that `guards` holds, its sides' rows
/// held only where its binary is 1. With no guards it is `choose_cuts`.
#[allow(clippy::too_many_arguments)]
pub fn choose_cuts_guarded<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    graph: &Graph,
    choices: &[CutChoice],
    option_rows: &OptionRows,
    edges: &Ordered<String, Vec<String>>,
    near: &[NearPair],
    big: i128,
    guards: &Guards<'_>,
) -> Result<Decision, Error> {
    let grid = i128::from(constraints.grid);
    let order: std::collections::HashMap<&str, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (node_name(n), i))
        .collect();
    let units_big = -floor_div_wide(-big, grid);
    let mut st = Choosing::default();
    let mut sorted: Vec<&CutChoice> = choices.iter().collect();
    sorted.sort_by_key(|c| {
        let mut at: Vec<usize> = c
            .members
            .iter()
            .map(|(v, _)| *order.get(v.as_str()).expect("a via of the graph"))
            .collect();
        at.sort();
        at
    });
    let coupled_priv: HashSet<&str> = guards
        .coupled
        .iter()
        .filter_map(|cg| cg.priv_choice.as_deref())
        .collect();
    // Pre-scan choices reduced to one kept option whose `not_preferred` is true
    // so multi-option choices sharing the same `free` group under the same
    // guard (or base) do not double-charge `not_preferred`.
    let none = Ordered::new();
    let mut forced_free: HashSet<(Option<String>, String)> = HashSet::new();
    for c in &sorted {
        if coupled_priv.contains(c.name.as_str()) {
            continue;
        }
        let dropped = option_rows.dropped.get(c.name.as_str()).unwrap_or(&none);
        let keep: Vec<usize> = (0..c.options.len())
            .filter(|k| !dropped.contains_key(k) && !c.left_out.contains(&way(&c.options[*k])))
            .collect();
        if let [k] = keep.as_slice()
            && option_levels(c, *k).not_preferred
        {
            forced_free.insert((
                guards.choice(&c.name).map(str::to_string),
                free_key(c).to_string(),
            ));
        }
    }
    for c in sorted {
        let guard = guards.choice(&c.name);
        choice_stated(
            constraints,
            c,
            option_rows,
            edges,
            units_big,
            guard,
            guards.single,
            coupled_priv.contains(c.name.as_str()),
            &forced_free,
            &mut st,
        )?;
    }
    if !guards.coupled.is_empty() {
        coupled_rows(choices, guards, &mut st)?;
    }
    let joint = joint_rows_guarded(constraints, option_rows, &st.out, units_big, guards)?;
    st.rows.extend(joint);
    for sc in &option_rows.site_choices {
        let mut triggers: Vec<String> = Vec::new();
        let mut reachable = true;
        for (choice_name, opt_k) in &sc.pick {
            let Some(kept) = st.out.get(choice_name.as_str()) else {
                reachable = false;
                break;
            };
            let Some((opt_binary, _)) = kept.get(opt_k) else {
                reachable = false;
                break;
            };
            if kept.len() > 1 {
                if !triggers.iter().any(|t| t == opt_binary) {
                    triggers.push(opt_binary.clone());
                }
            } else if let Some(g) = guards.choice(choice_name)
                && !triggers.iter().any(|t| t == g)
            {
                triggers.push(g.to_string());
            }
        }
        if !reachable {
            continue;
        }
        if let Some(g) = sc.guard.as_deref()
            && !triggers.iter().any(|t| t == g)
        {
            triggers.push(g.to_string());
        }
        let mut rect_bins: Vec<String> = Vec::with_capacity(sc.options.len());
        for (j, diffs) in sc.options.iter().enumerate() {
            let bin = format!("$binary.{}.{j}", sc.name);
            st.binaries.push(bin.clone());
            for d in diffs {
                st.rows.push(guarded_difference(constraints, d, &bin)?);
            }
            rect_bins.push(bin);
        }
        let mut terms: Vec<(String, i128)> = rect_bins.into_iter().map(|b| (b, 1)).collect();
        let n = i128::try_from(triggers.len()).expect("a trigger count");
        for t in triggers {
            terms.push((t, -1));
        }
        st.rows
            .push(row(terms, 1 - n, None, &sc.reason, &sc.names)?);
    }
    let mut group_of: std::collections::HashMap<&str, &CutChoice> =
        std::collections::HashMap::new();
    for c in choices {
        for (v, _) in &c.members {
            group_of.insert(v, c);
        }
    }
    for (i, pair) in near.iter().enumerate() {
        // Each near pair's via is a choice's: `near_sides` reads only the
        // choices' pads.
        let c = group_of
            .get(pair.via.as_str())
            .expect("a near pair's choice");
        // A near pair's own guard, else its via's choice's.
        let guard = guards
            .near
            .get(i)
            .and_then(Option::as_deref)
            .or_else(|| guards.choice(&c.name));
        near_stated(i, pair, c, units_big, grid, guard, &mut st)?;
    }
    let ids = if st.rows.is_empty() {
        Vec::new()
    } else {
        constraints.transient(st.rows.clone(), &st.binaries, &st.determined)
    };
    let singles = nonzero(st.singles);
    let lines = nonzero(st.lines);
    let preference = nonzero(st.preference);
    let levels = [
        ("the fewest single cuts", singles),
        ("the pads' line ends", lines),
    ]
    .into_iter()
    .filter(|(_, terms)| !terms.is_empty())
    .map(|(name, terms)| (name.to_string(), terms))
    .collect();
    Ok(Decision {
        levels,
        preference,
        ties: st.ties,
        options: st.out,
        rows: st.rows,
        ids,
        binaries: st.binaries,
        sides: st.side_binaries,
    })
}

/// `c` as rows of the solve: its options that the placed geometry leaves,
/// a binary each, one of them 1, each difference of theirs one row, its
/// objective's terms and ties, and its pads' edges determined by its vias'
/// points and its binaries; a choice of one option states its differences;
/// an UnspecifiedGeometry where the geometry rules out every option.
#[allow(clippy::too_many_arguments)]
fn choice_stated<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    c: &CutChoice,
    option_rows: &OptionRows,
    edges: &Ordered<String, Vec<String>>,
    units_big: i128,
    guard: Option<&str>,
    single: Option<&BTreeSet<String>>,
    coupled: bool,
    forced_free: &HashSet<(Option<String>, String)>,
    st: &mut Choosing,
) -> Result<(), Error> {
    let none = Ordered::new();
    let dropped = option_rows.dropped.get(c.name.as_str()).unwrap_or(&none);
    let mut keep: Vec<usize> = (0..c.options.len())
        .filter(|k| !dropped.contains_key(k) && !c.left_out.contains(&way(&c.options[*k])))
        .collect();
    if keep.is_empty() {
        // An error, never an option without the bounds that rule it out
        // (decisions/routing.md, "The lowering's objective is
        // lexicographic: ..."); a site's alternative that holds the choice
        // ruled out instead, its rows, held only where it is taken, kept
        // for the solve to read.
        let whys: Vec<&str> = dropped
            .iter()
            .filter(|(k, _)| !c.left_out.contains(&way(&c.options[**k])))
            .map(|(_, why)| why.as_str())
            .collect();
        let why = format!(
            "{}: native metal rules out every room for its cuts: {}",
            c.name,
            whys.join("; ")
        );
        let Some(g) = guard else {
            return Err(Error::Geometry(why));
        };
        let names: Vec<String> = c.members.iter().map(|(v, _)| v.clone()).collect();
        st.rows
            .push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &names)?);
        keep = (0..c.options.len())
            .filter(|k| !c.left_out.contains(&way(&c.options[*k])))
            .take(1)
            .collect();
        if keep.is_empty() {
            keep.push(0);
        }
    }
    // `by` holds every option of every choice.
    let by = option_rows
        .by
        .get(c.name.as_str())
        .expect("a choice's options");
    let mut options: Kept = Ordered::new();
    for &k in &keep {
        options.insert(k, (format!("$binary.cuts.{}.{k}", c.name), by[k].clone()));
    }
    if let [k] = keep.as_slice() {
        let (binary, differences) = options.get(k).expect("the option").clone();
        for difference in &differences {
            match guard {
                None => add(constraints, difference)?,
                Some(g) => st
                    .rows
                    .push(guarded_difference(constraints, difference, g)?),
            }
        }
        if let Some(g) = guard
            && !coupled
        {
            // Its option's terms, counted where its alternative is taken.
            option_terms(c, &[*k], &[g.to_string()], guard, single, forced_free, st);
        }
        options.insert(*k, (binary, Vec::new()));
        st.out.insert(c.name.clone(), options);
        return Ok(());
    }
    let mine: Vec<String> = keep
        .iter()
        .map(|k| options.get(k).expect("the option").0.clone())
        .collect();
    st.binaries.extend(mine.iter().cloned());
    let names: Vec<String> = c.members.iter().map(|(v, _)| v.clone()).collect();
    // One way of its cuts, or of a site's alternative's via exactly where
    // the alternative is taken.
    let mut one: Vec<(String, i128)> = mine.iter().map(|b| (b.clone(), 1)).collect();
    let total = match guard {
        Some(g) => {
            one.push((g.to_string(), -1));
            0
        }
        None => 1,
    };
    st.rows.push(row(
        one,
        total,
        Some(total),
        &format!("{}: one way of its cuts", c.name),
        &names,
    )?);
    let mut by_pair: Ordered<(String, String), Ordered<usize, i128>> = Ordered::new();
    let mut said: Ordered<(String, String), (String, Vec<String>)> = Ordered::new();
    for &k in &keep {
        for d in &options.get(&k).expect("the option").1 {
            let (a, b, units) = constraints.unpinned(&d.before, &d.after, d.distance);
            if a == b {
                continue;
            }
            let pair = (a, b);
            let found = by_pair.setdefault(pair.clone(), Ordered::new);
            let most = found.get(&k).copied().unwrap_or(units).max(units);
            found.insert(k, most);
            said.setdefault(pair, || (d.reason.clone(), d.names.clone()));
        }
    }
    for ((a, b), units_by) in by_pair.iter() {
        let mut terms: Vec<(String, i128)> = vec![(b.clone(), 1), (a.clone(), -1)];
        for (k, binary) in keep.iter().zip(&mine) {
            let units = units_by.get(k).copied().unwrap_or(-units_big);
            if units != 0 {
                terms.push((binary.clone(), -units));
            }
        }
        let (why, of) = said.get(&(a.clone(), b.clone())).expect("its words");
        st.rows.push(guarded(row(terms, 0, None, why, of)?, guard));
    }
    if !coupled {
        option_terms(c, &keep, &mine, guard, single, forced_free, st);
    }
    // The graph's order takes the first option that the terms allow, each
    // later one's binary as low as it can be, from the last.
    st.ties.extend(mine[1..].iter().rev().cloned());
    let mut by = mine[1..].to_vec();
    by.extend(guard.map(str::to_string));
    st.determined.push((by, vec![mine[0].clone()]));
    for (v, _) in &c.members {
        if let Some(pads) = edges.get(v.as_str())
            && !pads.is_empty()
        {
            let mut by: Vec<String> = vec![format!("{v}.x"), format!("{v}.y")];
            by.extend(mine.iter().cloned());
            st.determined.push((by, pads.clone()));
        }
    }
    st.out.insert(c.name.clone(), options);
    Ok(())
}

/// `pair`, the `i`th pad that its way brings near another shape, of a via
/// of `c`, as rows of the solve: a side of the shape that it stands on, a
/// binary each of those that the differences where it was found leave it
/// (`NearPair::open`, `sides::opened`), one exactly where a way that brings
/// it near is taken; nothing where a statement of a side holds its key
/// (`NearPair::stated`), which holds it in place of the choice. Each side's
/// row is relaxed by as little as those differences allow, so that no bound
/// that joins the solve later, as a statement's, changes which sides the
/// pad may take or the rows that it takes them by.
fn near_stated(
    i: usize,
    pair: &NearPair,
    c: &CutChoice,
    units_big: i128,
    grid: i128,
    guard: Option<&str>,
    st: &mut Choosing,
) -> Result<(), Error> {
    if pair.stated {
        return Ok(());
    }
    // `choose_cuts` states every choice first, so `c` is stated.
    let options = st.out.get(c.name.as_str()).expect("a stated choice");
    let single = options.len() == 1;
    let taking: Vec<String> = options
        .iter()
        .filter(|(k, _)| pair.ways.contains(&way(&c.options[**k])))
        .map(|(_, (b, _))| b.clone())
        .collect();
    if taking.is_empty() {
        return Ok(());
    }
    let mut sides: Vec<(usize, String)> = Vec::new();
    let mut side_rows: Vec<Row> = Vec::new();
    for open in &pair.open {
        // `sides::opened` keeps no side that holds wherever the rows let it.
        let slack = match open.least {
            None => units_big,
            Some(low) => units_big.min(open.units - floor_div_wide(low, grid)),
        };
        let d = &pair.sides[open.side];
        let side = format!("$binary.side.{i}.{}", open.side);
        sides.push((open.side, side.clone()));
        side_rows.push(guarded(
            row(
                vec![
                    (open.after.clone(), 1),
                    (open.before.clone(), -1),
                    (side, -slack),
                ],
                open.units - slack,
                None,
                &d.reason,
                &d.names,
            )?,
            guard,
        ));
    }
    st.rows.extend(side_rows);
    // One side where the way is taken, none where it isn't: none left where
    // the differences rule every side out, so that the way can't be taken.
    let total = if single { 1 } else { 0 };
    let mut terms: Vec<(String, i128)> = sides.iter().map(|(_, s)| (s.clone(), 1)).collect();
    if !single {
        terms.extend(taking.iter().map(|b| (b.clone(), -1)));
    }
    st.rows.push(guarded(
        row(
            terms,
            total,
            Some(total),
            &pair.why,
            std::slice::from_ref(&pair.via),
        )?,
        guard,
    ));
    if !sides.is_empty() {
        // Their ties are broken after the gaps' (`assembly::decide`), and
        // the decision carries the side taken (`assembly::sides_decided`).
        st.binaries.extend(sides.iter().map(|(_, s)| s.clone()));
        st.side_binaries.push((i, sides));
    }
    Ok(())
}

/// An axis as a choice's way along it.
fn along(axis: &Option<String>) -> Option<Way> {
    match axis.as_deref() {
        Some("x") => Some(Way::X),
        Some("y") => Some(Way::Y),
        _ => None,
    }
}

/// What one option of a choice counts of the objective's levels of the
/// vias' rooms (`OptionLevels`, decisions/routing.md, "The
/// lowering's objective is lexicographic: ..."): the cuts that it keeps
/// single, each a connection by one cut; where its room of two stands
/// across the line that its cuts stand on, the ends of the short lines that
/// it makes, one at each cut, each one that asks for an end pad, None where
/// it stands along the line, is one cut or the PDK asks for no end pads
/// there; and whether it isn't the choice's preferred option, two cuts
/// along the axis that the group's wires all run along, where they run
/// along one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OptionLevels {
    pub singles: i64,
    pub line_ends: Option<i64>,
    pub not_preferred: bool,
}

/// What `c`'s option `k` counts of the objective's levels of the vias'
/// rooms (`option_levels`): one definition, of which the solve's terms
/// (`option_terms`) and a drawing's report (`levels_at`) are, so that they
/// can't differ.
pub fn option_levels(c: &CutChoice, k: usize) -> OptionLevels {
    let taken = way(&c.options[k]);
    let kept: usize = c
        .members
        .iter()
        .map(|(_, cuts)| {
            c.options[k]
                .iter()
                .filter(|(cut, way)| cuts.contains(cut) && *way == Way::One)
                .count()
        })
        .sum();
    let line_ends = along(&c.line)
        .filter(|&line| taken != Way::One && taken != line)
        .map(|_| {
            let ends: usize = c.members.iter().map(|(_, cuts)| cuts.len()).sum();
            i64::try_from(ends).expect("a count")
        });
    OptionLevels {
        singles: i64::try_from(kept).expect("a count"),
        line_ends,
        not_preferred: c.axis.is_some() && Some(taken) != along(&c.axis),
    }
}

/// Conditional cut-way coupling and exact objective deltas for mixed
/// base/private and base-merge cut groups (`coupled_rows`).
fn coupled_rows(
    choices: &[CutChoice],
    guards: &Guards<'_>,
    st: &mut Choosing,
) -> Result<(), Error> {
    #[derive(Clone)]
    enum WaySlot {
        Var(String),
        Always,
        Guard(String),
    }
    let by_name: HashMap<&str, &CutChoice> = choices.iter().map(|c| (c.name.as_str(), c)).collect();
    let way_slot = |st: &Choosing, choice_name: &str, w: Way| -> Option<WaySlot> {
        let c = by_name.get(choice_name)?;
        let options = st.out.get(choice_name)?;
        let (_, (bin, _)) = options.iter().find(|(k, _)| way(&c.options[**k]) == w)?;
        if options.len() == 1 {
            match guards.choice(choice_name) {
                None => Some(WaySlot::Always),
                Some(g) => Some(WaySlot::Guard(g.to_string())),
            }
        } else {
            Some(WaySlot::Var(bin.clone()))
        }
    };
    let enforce_le = |a: Option<WaySlot>,
                      b: Option<WaySlot>,
                      guard: Option<&str>,
                      why: &str,
                      names: &[String],
                      st: &mut Choosing|
     -> Result<(), Error> {
        match (a, b) {
            (None, _) | (_, Some(WaySlot::Always)) => Ok(()),
            (Some(WaySlot::Var(va) | WaySlot::Guard(va)), None) => {
                st.rows
                    .push(guarded(row(vec![(va, 1)], 0, Some(0), why, names)?, guard));
                Ok(())
            }
            (
                Some(WaySlot::Var(va) | WaySlot::Guard(va)),
                Some(WaySlot::Var(vb) | WaySlot::Guard(vb)),
            ) => {
                if va != vb {
                    st.rows.push(guarded(
                        row(vec![(vb, 1), (va, -1)], 0, None, why, names)?,
                        guard,
                    ));
                }
                Ok(())
            }
            (Some(WaySlot::Always), _) => Ok(()),
        }
    };
    let mut aux_id = 0usize;
    let and_two = |st: &mut Choosing,
                   aux_id: &mut usize,
                   a: &str,
                   b: &str,
                   why: &str,
                   names: &[String]|
     -> Result<String, Error> {
        if a == b {
            return Ok(a.to_string());
        }
        let z = format!("$binary.coupled.{}", *aux_id);
        *aux_id += 1;
        st.binaries.push(z.clone());
        st.rows.push(row(
            vec![(a.to_string(), 1), (z.clone(), -1)],
            0,
            None,
            why,
            names,
        )?);
        st.rows.push(row(
            vec![(b.to_string(), 1), (z.clone(), -1)],
            0,
            None,
            why,
            names,
        )?);
        st.rows.push(row(
            vec![(z.clone(), 1), (a.to_string(), -1), (b.to_string(), -1)],
            -1,
            None,
            why,
            names,
        )?);
        st.determined
            .push((vec![a.to_string(), b.to_string()], vec![z.clone()]));
        Ok(z)
    };
    let and_many = |st: &mut Choosing,
                    aux_id: &mut usize,
                    lits: &[String],
                    why: &str,
                    names: &[String]|
     -> Result<String, Error> {
        if lits.len() == 1 {
            return Ok(lits[0].clone());
        }
        let z = format!("$binary.coupled.{}", *aux_id);
        *aux_id += 1;
        st.binaries.push(z.clone());
        for lit in lits {
            st.rows.push(row(
                vec![(lit.clone(), 1), (z.clone(), -1)],
                0,
                None,
                why,
                names,
            )?);
        }
        let mut lower_terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
        lower_terms.push((z.clone(), 1));
        for lit in lits {
            lower_terms.push((lit.clone(), -1));
        }
        let k = i128::try_from(lits.len()).expect("a count");
        st.rows.push(row(lower_terms, 1 - k, None, why, names)?);
        st.determined.push((lits.to_vec(), vec![z.clone()]));
        Ok(z)
    };
    // 1. Cut-way equality constraints per `CoupledGroup` (transitive across
    //    overlapping groups).
    for cg in guards.coupled {
        let g = cg.guard.as_str();
        let names: Vec<String> = cg.combined.members.iter().map(|(v, _)| v.clone()).collect();
        let why = format!("{}: coupled cuts of site alternative", cg.combined.name);
        let allowed: BTreeSet<Way> = cg.combined.options.iter().map(|o| way(o)).collect();
        if let Some(priv_name) = &cg.priv_choice {
            for base_name in &cg.base_choices {
                let base_guard = guards.choice(base_name);
                for w in Way::ALL {
                    let p = way_slot(st, priv_name, w);
                    let b = way_slot(st, base_name, w);
                    enforce_le(p, b, base_guard, &why, &names, st)?;
                }
            }
        } else if let Some(base0) = cg.base_choices.first() {
            for w in Way::ALL {
                let s0 = way_slot(st, base0, w);
                if !allowed.contains(&w) {
                    match &s0 {
                        None => {}
                        Some(WaySlot::Always) => {
                            st.rows
                                .push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &names)?);
                        }
                        Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => {
                            st.rows.push(guarded(
                                row(vec![(b0.clone(), 1)], 0, Some(0), &why, &names)?,
                                Some(g),
                            ));
                        }
                    }
                    continue;
                }
                for base_j in &cg.base_choices[1..] {
                    let sj = way_slot(st, base_j, w);
                    match (&s0, &sj) {
                        (None, None) | (Some(WaySlot::Always), Some(WaySlot::Always)) => {}
                        (Some(WaySlot::Always), None) | (None, Some(WaySlot::Always)) => {
                            st.rows
                                .push(row(vec![(g.to_string(), 1)], 0, Some(0), &why, &names)?);
                        }
                        (Some(WaySlot::Var(b) | WaySlot::Guard(b)), None)
                        | (None, Some(WaySlot::Var(b) | WaySlot::Guard(b))) => {
                            st.rows.push(guarded(
                                row(vec![(b.clone(), 1)], 0, Some(0), &why, &names)?,
                                Some(g),
                            ));
                        }
                        (Some(WaySlot::Var(b) | WaySlot::Guard(b)), Some(WaySlot::Always))
                        | (Some(WaySlot::Always), Some(WaySlot::Var(b) | WaySlot::Guard(b))) => {
                            st.rows.push(guarded(
                                row(vec![(b.clone(), 1)], 1, Some(1), &why, &names)?,
                                Some(g),
                            ));
                        }
                        (
                            Some(WaySlot::Var(b0) | WaySlot::Guard(b0)),
                            Some(WaySlot::Var(bj) | WaySlot::Guard(bj)),
                        ) => {
                            if b0 != bj {
                                st.rows.push(guarded(
                                    row(
                                        vec![(b0.clone(), 1), (bj.clone(), -1)],
                                        0,
                                        Some(0),
                                        &why,
                                        &names,
                                    )?,
                                    Some(g),
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    // 2. Objective deltas partitioned into connected components by shared
    //    `base_choices`: single-orbit components are mutually exclusive, while
    //    multi-orbit components use exact active-state indicators so shared
    //    base choices are never subtracted twice.
    let components_of = |items: &[&CoupledGroup]| -> Vec<Vec<usize>> {
        let mut seen = vec![false; items.len()];
        let mut comps = Vec::new();
        for start in 0..items.len() {
            if seen[start] {
                continue;
            }
            seen[start] = true;
            let mut stack = vec![start];
            let mut members = Vec::new();
            while let Some(u) = stack.pop() {
                members.push(u);
                for v in 0..items.len() {
                    if seen[v] {
                        continue;
                    }
                    if items[u]
                        .base_choices
                        .iter()
                        .any(|b| items[v].base_choices.contains(b))
                    {
                        seen[v] = true;
                        stack.push(v);
                    }
                }
            }
            members.sort_unstable();
            comps.push(members);
        }
        comps
    };
    let delta_of = |merged: &CutChoice, base_names: &[&str], w: Way| -> Option<(i64, i64, i64)> {
        let k_c = merged.options.iter().position(|o| way(o) == w)?;
        let comb_lvl = option_levels(merged, k_c);
        let comb_singles = if is_single_exempt(merged, guards.single) {
            0
        } else {
            comb_lvl.singles
        };
        let comb_lines = comb_lvl.line_ends.unwrap_or(0);
        let comb_pref = i64::from(comb_lvl.not_preferred);
        let mut base_singles = 0i64;
        let mut base_lines = 0i64;
        let mut base_pref_keys: BTreeSet<&str> = BTreeSet::new();
        for &base_name in base_names {
            let Some(bc) = by_name.get(base_name) else {
                continue;
            };
            let Some(k_b) = bc.options.iter().position(|o| way(o) == w) else {
                continue;
            };
            let bl = option_levels(bc, k_b);
            if !is_single_exempt(bc, guards.single) {
                base_singles += bl.singles;
            }
            base_lines += bl.line_ends.unwrap_or(0);
            if bl.not_preferred {
                base_pref_keys.insert(free_key(bc));
            }
        }
        let d_singles = comb_singles - base_singles;
        let d_lines = comb_lines - base_lines;
        let d_pref = comb_pref - i64::try_from(base_pref_keys.len()).expect("a count");
        if d_singles == 0 && d_lines == 0 && d_pref == 0 {
            None
        } else {
            Some((d_singles, d_lines, d_pref))
        }
    };
    let all_refs: Vec<&CoupledGroup> = guards.coupled.iter().collect();
    let mut via_order: HashMap<&str, usize> = HashMap::new();
    for c in choices {
        for (v, _) in &c.members {
            let next = via_order.len();
            via_order.entry(v.as_str()).or_insert(next);
        }
    }
    let or_many = |st: &mut Choosing,
                   aux_id: &mut usize,
                   lits: &[String],
                   why: &str,
                   names: &[String]|
     -> Result<Option<String>, Error> {
        match lits {
            [] => Ok(None),
            [one] => Ok(Some(one.clone())),
            _ => {
                let z = format!("$binary.coupled.{}", *aux_id);
                *aux_id += 1;
                st.binaries.push(z.clone());
                for lit in lits {
                    st.rows.push(row(
                        vec![(z.clone(), 1), (lit.clone(), -1)],
                        0,
                        None,
                        why,
                        names,
                    )?);
                }
                let mut sum_terms: Vec<(String, i128)> = Vec::with_capacity(lits.len() + 1);
                for lit in lits {
                    sum_terms.push((lit.clone(), 1));
                }
                sum_terms.push((z.clone(), -1));
                st.rows.push(row(sum_terms, 0, None, why, names)?);
                st.determined.push((lits.to_vec(), vec![z.clone()]));
                Ok(Some(z))
            }
        }
    };
    let mut and_cache: HashMap<(String, String), String> = HashMap::new();
    let mut and_two_cached = |st: &mut Choosing,
                              aux_id: &mut usize,
                              a: &str,
                              b: &str,
                              why: &str,
                              names: &[String]|
     -> Result<String, Error> {
        if a == b {
            return Ok(a.to_string());
        }
        let key = if a <= b {
            (a.to_string(), b.to_string())
        } else {
            (b.to_string(), a.to_string())
        };
        if let Some(existing) = and_cache.get(&key) {
            return Ok(existing.clone());
        }
        let z = and_two(st, aux_id, a, b, why, names)?;
        and_cache.insert(key, z.clone());
        Ok(z)
    };
    for comp in components_of(&all_refs) {
        let orbits: Vec<usize> = comp
            .iter()
            .map(|&i| all_refs[i].orbit)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if orbits.len() <= 1 {
            for i in comp {
                let cg = all_refs[i];
                let g = cg.guard.as_str();
                let names: Vec<String> =
                    cg.combined.members.iter().map(|(v, _)| v.clone()).collect();
                let why = format!("{}: coupled cuts of site alternative", cg.combined.name);
                let base_names: Vec<&str> = cg.base_choices.iter().map(String::as_str).collect();
                for opt_c in &cg.combined.options {
                    let w = way(opt_c);
                    let Some((d_singles, d_lines, d_pref)) = delta_of(&cg.combined, &base_names, w)
                    else {
                        continue;
                    };
                    let target_bin = if let Some(priv_name) = &cg.priv_choice {
                        match way_slot(st, priv_name, w) {
                            Some(WaySlot::Var(b) | WaySlot::Guard(b)) => Some(b),
                            _ => None,
                        }
                    } else if let Some(base0) = cg.base_choices.first() {
                        match way_slot(st, base0, w) {
                            Some(WaySlot::Always) => Some(g.to_string()),
                            Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => {
                                Some(and_two_cached(st, &mut aux_id, g, &b0, &why, &names)?)
                            }
                            None => None,
                        }
                    } else {
                        None
                    };
                    if let Some(bin) = target_bin {
                        add_term(&mut st.singles, &bin, d_singles);
                        add_term(&mut st.lines, &bin, d_lines);
                        add_term(&mut st.preference, &bin, d_pref);
                    }
                }
            }
            continue;
        }
        let comp_names: Vec<String> = comp
            .iter()
            .flat_map(|&i| all_refs[i].combined.members.iter().map(|(v, _)| v.clone()))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let comp_why = format!(
            "{}: coupled cuts across orbits",
            all_refs[comp[0]].combined.name
        );
        // Linear O(|comp|) encoding when every `CoupledGroup` in `comp` couples
        // the exact same set of base choices, agrees on `combined.line`, has
        // distinct guards, clean private cut counts, and uniform single-cut
        // exemption (covers all single-base-choice groups and all collector-
        // track `access.envelope` groups with arbitrarily many orbits, avoiding
        // any exponential Cartesian product).
        fn canonical_bases<'a>(
            cg: &'a CoupledGroup,
            via_order: &HashMap<&str, usize>,
        ) -> Vec<&'a str> {
            let mut bs: Vec<&'a str> = cg
                .base_choices
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            bs.sort_by_key(|b| via_order.get(*b).copied().unwrap_or(usize::MAX));
            bs
        }
        let first_bases = canonical_bases(all_refs[comp[0]], &via_order);
        let first_line = &all_refs[comp[0]].combined.line;
        let same_bases = !first_bases.is_empty()
            && comp
                .iter()
                .all(|&i| canonical_bases(all_refs[i], &via_order) == first_bases);
        let all_same_line = comp
            .iter()
            .all(|&i| &all_refs[i].combined.line == first_line);
        let distinct_guards = comp
            .iter()
            .map(|&i| all_refs[i].guard.as_str())
            .collect::<BTreeSet<_>>()
            .len()
            == comp.len();
        let mut base_via_cuts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for &b in &first_bases {
            if let Some(bc) = by_name.get(b) {
                for (v, cuts) in &bc.members {
                    base_via_cuts
                        .entry(v.as_str())
                        .or_default()
                        .extend(cuts.iter().map(String::as_str));
                }
            }
        }
        let base_cuts: i64 = base_via_cuts
            .values()
            .map(|cs| i64::try_from(cs.len()).expect("a count"))
            .sum();
        let priv_cuts_of = |cg: &CoupledGroup| -> i64 {
            cg.priv_choice
                .as_deref()
                .and_then(|p| by_name.get(p))
                .map(|pc| {
                    pc.members
                        .iter()
                        .map(|(_, cs)| i64::try_from(cs.len()).expect("a count"))
                        .sum()
                })
                .unwrap_or(0)
        };
        let clean_priv_counts = comp.iter().all(|&i| {
            let cg = all_refs[i];
            let total: i64 = cg
                .combined
                .members
                .iter()
                .map(|(_, cs)| i64::try_from(cs.len()).expect("a count"))
                .sum();
            total == base_cuts + priv_cuts_of(cg)
        });
        let any_base_exempt = first_bases.iter().any(|&b| {
            by_name
                .get(b)
                .is_some_and(|bc| is_single_exempt(bc, guards.single))
        });
        let exempt_count = comp
            .iter()
            .filter(|&&i| is_single_exempt(&all_refs[i].combined, guards.single))
            .count();
        let uniform_exempt = any_base_exempt || exempt_count == 0 || exempt_count == comp.len();
        if same_bases && all_same_line && distinct_guards && clean_priv_counts && uniform_exempt {
            let always_exempt = any_base_exempt || exempt_count == comp.len();
            let rep_base = first_bases[0];
            let all_guards: Vec<String> = comp.iter().map(|&i| all_refs[i].guard.clone()).collect();
            let Some(b_any) = or_many(st, &mut aux_id, &all_guards, &comp_why, &comp_names)? else {
                continue;
            };
            let has_x = comp
                .iter()
                .any(|&i| all_refs[i].combined.axis.as_deref() == Some("x"));
            let has_y = comp
                .iter()
                .any(|&i| all_refs[i].combined.axis.as_deref() == Some("y"));
            let not_x_guards: Vec<String> = comp
                .iter()
                .filter(|&&i| all_refs[i].combined.axis.as_deref() != Some("x"))
                .map(|&i| all_refs[i].guard.clone())
                .collect();
            let not_y_guards: Vec<String> = comp
                .iter()
                .filter(|&&i| all_refs[i].combined.axis.as_deref() != Some("y"))
                .map(|&i| all_refs[i].guard.clone())
                .collect();
            let any_not_x = if has_x {
                or_many(st, &mut aux_id, &not_x_guards, &comp_why, &comp_names)?
            } else {
                None
            };
            let any_not_y = if has_y {
                or_many(st, &mut aux_id, &not_y_guards, &comp_why, &comp_names)?
            } else {
                None
            };
            for w in [Way::X, Way::Y, Way::One] {
                if !comp
                    .iter()
                    .any(|&i| all_refs[i].combined.options.iter().any(|o| way(o) == w))
                {
                    continue;
                }
                let Some(w_slot) = way_slot(st, rep_base, w) else {
                    continue;
                };
                let mut base_singles = 0i64;
                let mut base_lines = 0i64;
                let mut base_pref_keys: BTreeSet<&str> = BTreeSet::new();
                for &base_name in &first_bases {
                    let Some(bc) = by_name.get(base_name) else {
                        continue;
                    };
                    let Some(k_b) = bc.options.iter().position(|o| way(o) == w) else {
                        continue;
                    };
                    let bl = option_levels(bc, k_b);
                    if !is_single_exempt(bc, guards.single) {
                        base_singles += bl.singles;
                    }
                    base_lines += bl.line_ends.unwrap_or(0);
                    if bl.not_preferred {
                        base_pref_keys.insert(free_key(bc));
                    }
                }
                let base_pref = i64::try_from(base_pref_keys.len()).expect("a count");
                let comb_line_hit =
                    along(first_line).is_some_and(|line| w != Way::One && w != line);
                let base_delta_singles = if w == Way::One {
                    if always_exempt {
                        -base_singles
                    } else {
                        base_cuts - base_singles
                    }
                } else {
                    0
                };
                let base_delta_lines = if comb_line_hit {
                    base_cuts - base_lines
                } else {
                    -base_lines
                };
                let mut base_delta_pref = -base_pref;
                let mut subtract_lits: Vec<&str> = Vec::new();
                if has_x && w != Way::X {
                    base_delta_pref += 1;
                    if let Some(ref b_nx) = any_not_x {
                        subtract_lits.push(b_nx.as_str());
                    }
                }
                if has_y && w != Way::Y {
                    base_delta_pref += 1;
                    if let Some(ref b_ny) = any_not_y {
                        subtract_lits.push(b_ny.as_str());
                    }
                }
                let mut and_way = |st: &mut Choosing, lit: &str| -> Result<String, Error> {
                    match &w_slot {
                        WaySlot::Always => Ok(lit.to_string()),
                        WaySlot::Var(b0) | WaySlot::Guard(b0) => {
                            and_two_cached(st, &mut aux_id, lit, b0, &comp_why, &comp_names)
                        }
                    }
                };
                if base_delta_singles != 0 || base_delta_lines != 0 || base_delta_pref != 0 {
                    let b_any_w = and_way(st, &b_any)?;
                    add_term(&mut st.singles, &b_any_w, base_delta_singles);
                    add_term(&mut st.lines, &b_any_w, base_delta_lines);
                    add_term(&mut st.preference, &b_any_w, base_delta_pref);
                }
                for b_sub in subtract_lits {
                    let b_sub_w = and_way(st, b_sub)?;
                    add_term(&mut st.preference, &b_sub_w, -1);
                }
                let add_priv_singles = w == Way::One && !always_exempt;
                let add_priv_lines = comb_line_hit;
                if add_priv_singles || add_priv_lines {
                    for &i in &comp {
                        let cg = all_refs[i];
                        let pc = priv_cuts_of(cg);
                        if pc == 0 {
                            continue;
                        }
                        let cg_bin = if let Some(priv_name) = &cg.priv_choice {
                            match way_slot(st, priv_name, w) {
                                Some(WaySlot::Var(b) | WaySlot::Guard(b)) => Some(b),
                                _ => None,
                            }
                        } else {
                            Some(and_way(st, &cg.guard)?)
                        };
                        if let Some(bin) = cg_bin {
                            if add_priv_singles {
                                add_term(&mut st.singles, &bin, pc);
                            }
                            if add_priv_lines {
                                add_term(&mut st.lines, &bin, pc);
                            }
                        }
                    }
                }
            }
            continue;
        }
        // General heterogeneous multi-orbit fallback: build per-orbit guard
        // options (omitting `none` whenever every live alternative of an orbit
        // touches the component) and bound the product size before allocation.
        const MAX_COUPLED_STATES: usize = 256;
        let mut orbit_opts: Vec<Vec<(Option<String>, String)>> = Vec::with_capacity(orbits.len());
        for &orb in &orbits {
            let mut orb_guards: Vec<String> = Vec::new();
            for &i in &comp {
                if all_refs[i].orbit == orb && !orb_guards.contains(&all_refs[i].guard) {
                    orb_guards.push(all_refs[i].guard.clone());
                }
            }
            let all_live_touch = guards
                .orbit_live
                .and_then(|m| m.get(&orb))
                .is_some_and(|&live_n| orb_guards.len() >= live_n);
            let mut opts: Vec<(Option<String>, String)> = Vec::new();
            if !all_live_touch {
                let u = format!("$binary.coupled.{aux_id}");
                aux_id += 1;
                st.binaries.push(u.clone());
                let mut terms: Vec<(String, i128)> = Vec::with_capacity(orb_guards.len() + 1);
                terms.push((u.clone(), 1));
                for g in &orb_guards {
                    terms.push((g.clone(), 1));
                }
                st.rows
                    .push(row(terms, 1, Some(1), &comp_why, &comp_names)?);
                st.determined.push((orb_guards.clone(), vec![u.clone()]));
                opts.push((None, u));
            }
            for g in orb_guards {
                opts.push((Some(g.clone()), g));
            }
            orbit_opts.push(opts);
        }
        let state_count: usize = orbit_opts
            .iter()
            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
            .unwrap_or(usize::MAX);
        if state_count > MAX_COUPLED_STATES {
            return Err(Error::Layout(format!(
                "{comp_why}: too many heterogeneous coupled orbit states ({state_count}) \
                 across {} orbits",
                orbits.len()
            )));
        }
        for state in product(&orbit_opts) {
            let active_guards: BTreeSet<&str> =
                state.iter().filter_map(|(og, _)| og.as_deref()).collect();
            if active_guards.is_empty() {
                continue;
            }
            let state_lits: Vec<String> = state.iter().map(|(_, lit)| lit.clone()).collect();
            let b_state = and_many(st, &mut aux_id, &state_lits, &comp_why, &comp_names)?;
            let active_cgs: Vec<&CoupledGroup> = comp
                .iter()
                .map(|&i| all_refs[i])
                .filter(|cg| active_guards.contains(cg.guard.as_str()))
                .collect();
            for ac_idx in components_of(&active_cgs) {
                let ac: Vec<&CoupledGroup> = ac_idx.iter().map(|&j| active_cgs[j]).collect();
                let merged = merge_coupled_component(&ac, &via_order);
                let mut ac_bases: Vec<&str> = Vec::new();
                for cg in &ac {
                    for b in &cg.base_choices {
                        if !ac_bases.contains(&b.as_str()) {
                            ac_bases.push(b.as_str());
                        }
                    }
                }
                let Some(&rep_base) = ac_bases.first() else {
                    continue;
                };
                let names: Vec<String> = merged.members.iter().map(|(v, _)| v.clone()).collect();
                let why = format!("{}: coupled cuts across orbits", merged.name);
                for opt_c in &merged.options {
                    let w = way(opt_c);
                    let Some((d_singles, d_lines, d_pref)) = delta_of(&merged, &ac_bases, w) else {
                        continue;
                    };
                    let target_bin = match way_slot(st, rep_base, w) {
                        Some(WaySlot::Always) => Some(b_state.clone()),
                        Some(WaySlot::Var(b0) | WaySlot::Guard(b0)) => Some(and_two_cached(
                            st,
                            &mut aux_id,
                            &b_state,
                            &b0,
                            &why,
                            &names,
                        )?),
                        None => None,
                    };
                    if let Some(bin) = target_bin {
                        add_term(&mut st.singles, &bin, d_singles);
                        add_term(&mut st.lines, &bin, d_lines);
                        add_term(&mut st.preference, &bin, d_pref);
                    }
                }
            }
        }
    }
    Ok(())
}

/// The objective's terms of `c`'s options that the placed geometry leaves
/// (`keep`, each with its binary), each option's levels (`option_levels`):
/// the cuts that each keeps single; the cuts of each room of two that
/// stands across the line that they stand on, each the end of a short line
/// that asks for an end pad; and each room other than two cuts along the
/// axis that the group's wires all run along.
#[allow(clippy::too_many_arguments)]
fn option_terms(
    c: &CutChoice,
    keep: &[usize],
    binaries: &[String],
    guard: Option<&str>,
    single: Option<&BTreeSet<String>>,
    forced_free: &HashSet<(Option<String>, String)>,
    st: &mut Choosing,
) {
    let count_singles = guard.is_none() || !is_single_exempt(c, single);
    let fk = free_key(c);
    for (&k, binary) in keep.iter().zip(binaries) {
        let levels = option_levels(c, k);
        if count_singles && levels.singles != 0 {
            add_term(&mut st.singles, binary, levels.singles);
        }
        if let Some(ends) = levels.line_ends {
            add_term(&mut st.lines, binary, ends);
        }
        if levels.not_preferred {
            match guard {
                None => add_term(&mut st.preference, binary, 1),
                Some(g) => {
                    if forced_free.contains(&(None, fk.to_string())) {
                        continue;
                    }
                    if keep.len() == 1 {
                        if st.guard_pref_free.insert((g.to_string(), fk.to_string())) {
                            add_term(&mut st.preference, binary, 1);
                        }
                    } else if !forced_free.contains(&(Some(g.to_string()), fk.to_string())) {
                        add_term(&mut st.preference, binary, 1);
                    }
                }
            }
        }
    }
}

/// The objective's levels of the vias' rooms at what a pass drew
/// (`RoomLevels`): the connections by one cut, the line ends and the
/// choices other than their preferred options, each a count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomLevels {
    pub singles: i64,
    pub line_ends: i64,
    pub not_preferred: i64,
}

/// The objective's levels of the vias' rooms of `choices` at the options
/// that `chosen` gives them, by name (`levels_at`): each choice's option's
/// (`option_levels`), added up, but the connections by one cut of a choice
/// of the vias that `single` names, the vias that statements of single
/// cuts name, each a choice of its own, whose connections by one cut the
/// block accepts, which the definition doesn't count; and the choices not
/// preferred counted once for each group that the vias form without
/// statements (`CutChoice.free`, the choice's own name where none is
/// given), as a group and its images count once, whether a statement of
/// single cuts splits it into choices of their own or not. Every choice
/// counts, a statement's too, its axis and its line the IR's, as the
/// definition counts a room whichever way it is given, where the solve's
/// terms leave out a choice that one option alone holds, a constant of the
/// solve.
pub fn levels_at(
    choices: &[CutChoice],
    chosen: &Ordered<String, usize>,
    single: &BTreeSet<String>,
) -> RoomLevels {
    let mut found = RoomLevels::default();
    let mut not_preferred: BTreeSet<&str> = BTreeSet::new();
    for c in choices {
        // The solve chooses an option of every choice that it is given.
        let k = *chosen
            .get(c.name.as_str())
            .unwrap_or_else(|| panic!("the chosen option of {}", c.name));
        let levels = option_levels(c, k);
        // Counts of the request's cuts and choices, far within 64 bits.
        if !c.members.iter().all(|(v, _)| single.contains(v)) {
            found.singles += levels.singles;
        }
        found.line_ends += levels.line_ends.unwrap_or(0);
        if levels.not_preferred {
            not_preferred.insert(if c.free.is_empty() { &c.name } else { &c.free });
        }
    }
    found.not_preferred = i64::try_from(not_preferred.len()).expect("a count");
    found
}

/// `footprints` with each via whose cuts the solve chose drawn as its
/// chosen option's shapes, about its point, each joined to what its
/// footprints on that layer were joined to (`chosen_footprints`).
pub fn chosen_footprints(
    footprints: &[Footprint],
    chosen_of: &Ordered<String, (CutChoice, BTreeSet<String>)>,
    chosen: &Ordered<String, usize>,
    option_pads: &Ordered<String, Vec<Vec<Shape>>>,
    alias: &Ordered<String, String>,
) -> Vec<Footprint> {
    let mut joined: Ordered<(String, String), BTreeSet<String>> = Ordered::new();
    for f in footprints {
        if chosen_of.contains_key(f.owner.as_str()) {
            joined
                .setdefault((f.owner.clone(), f.layer.clone()), BTreeSet::new)
                .extend(f.joins.iter().cloned());
        }
    }
    let mut out: Vec<Footprint> = footprints
        .iter()
        .filter(|f| !chosen_of.contains_key(f.owner.as_str()))
        .cloned()
        .collect();
    for (v, (c, _)) in chosen_of.iter() {
        // The solve chooses an option of every choice, and each via of a
        // choice has its pads by option.
        let k = *chosen.get(c.name.as_str()).expect("a chosen option");
        let pads = &option_pads.get(v.as_str()).expect("a via's pads by option")[k];
        for s in pads {
            let joins = joined
                .get(&(v.clone(), s.layer.clone()))
                .cloned()
                .unwrap_or_else(|| {
                    BTreeSet::from([alias.get(v.as_str()).expect("an alias").clone()])
                });
            out.push(at(v, v, s, joins));
        }
    }
    out
}

/// `cut`'s figures by conductor in `around`, by cut.
fn around_of<'a>(around: Option<&'a primitives::Around>, cut: &str) -> Option<&'a [(String, i64)]> {
    around?
        .iter()
        .find(|(c, _)| c == cut)
        .map(|(_, figures)| figures.as_slice())
}

/// How many of `cut`'s cuts fit in a row `length` long at `via`
/// (`primitives::cut_count`): refused where the length passes the 64 bits
/// in which the rules take it, before they take it.
fn cut_count(tech: &Tech, via: &Via, cut: &str, length: i128) -> Result<i128, Error> {
    let Ok(taken) = i64::try_from(length) else {
        return Err(Error::Layout(format!(
            "{}: a row of {cut} {length} nm long, past the 64 bits in which the rules take a \
             length",
            via.name
        )));
    };
    Ok(i128::from(primitives::cut_count(tech, cut, taken)?))
}

/// `regions` (`arrays`), by cut, with a region for two cuts side by side,
/// along the axis that `axes` gives, for each cut of `via`'s stack that it
/// names, whose region holds fewer: as wide as the two cuts, their space
/// and the inset that their pads hold them by (`array_inset`), the PDK's
/// figure for a matched device's first via where `around` gives it, about
/// the via's point (`two_cuts`). Each region exact, in i128, until the
/// rules take it; refused where it is empty.
pub fn two_cuts(
    tech: &Tech,
    via: &Via,
    regions: &Ordered<String, Region>,
    axes: &Ordered<String, Way>,
    around: Option<&primitives::Around>,
) -> Result<Ordered<String, Region>, Error> {
    let mut out: Ordered<String, Region> = regions.clone();
    let conductors = tech.conductors();
    let cuts = &tech.pdk().layout.cuts;
    let mut bottom = via.bottom.clone();
    for index in tech.stack(&via.bottom, &via.top)? {
        let cut = &cuts[index];
        let (low, high) = (bottom.clone(), cut.above.clone());
        bottom = cut.above.clone();
        let Some(&axis) = axes.get(cut.name.as_str()) else {
            continue;
        };
        let joined: Vec<&str> = [low.as_str(), high.as_str()]
            .into_iter()
            .filter(|l| conductors.contains(l))
            .collect();
        let inset = i128::from(primitives::array_inset(
            tech,
            &cut.name,
            &joined,
            around_of(around, &cut.name),
        )?);
        let (size, space) = (i128::from(cut.size_nm), i128::from(cut.space_nm));
        if let Some(region) = out.get(cut.name.as_str()) {
            let w = region.width() - 2 * inset;
            let h = region.height() - 2 * inset;
            if w >= size
                && h >= size
                && cut_count(tech, via, &cut.name, w)? * cut_count(tech, via, &cut.name, h)? >= 2
            {
                continue;
            }
        }
        let along = 2 * size + space + 2 * inset;
        let across = size + 2 * inset;
        // Refused where a space or an inset below 0 leaves the region empty,
        // as a descriptor that the request's decoding takes may give them.
        if along <= 0 || across <= 0 {
            return Err(Error::Layout(format!(
                "{}: two {} cuts side by side, {size} nm wide and {space} nm apart, and their \
                 pads' inset, {inset} nm, leave their region {along} by {across} nm, empty",
                via.name, cut.name
            )));
        }
        let (w, h) = if axis == Way::X {
            (along, across)
        } else {
            (across, along)
        };
        // Draw the cuts about the origin, snap their low edges as
        // primitives::cuts does, then add the pads' inset. Centering the
        // inset-inclusive span alone misses the snap on an odd grid.
        out.insert(
            cut.name.clone(),
            snapped_cut_region(tech, w - 2 * inset, h - 2 * inset).grown(inset),
        );
    }
    Ok(out)
}

/// The bound of cuts drawn about the origin: primitives::cuts snaps the
/// low edge down to the grid, then draws the requested span from there.
/// Keep that displacement before adding an enclosure; an ideal centred
/// bound can understate the negative side's reach by almost a grid step.
fn snapped_cut_region(tech: &Tech, w: i128, h: i128) -> Region {
    let ideal = Region::about(w, h);
    let grid = i128::from(tech.grid());
    let x0 = floor_div_wide(ideal.x0, grid) * grid;
    let y0 = floor_div_wide(ideal.y0, grid) * grid;
    Region {
        x0,
        y0,
        x1: x0 + w,
        y1: y0 + h,
    }
}

/// For a via at a matched resistor's terminal, whose metal encloses its cut
/// by the PDK's figure (`matched_vias`' `within`), the two cuts that `axes`
/// stands there, enclosed alike (`within_two`), each square exact, in
/// i128.
pub fn within_two(
    tech: &Tech,
    via: &Via,
    terminals: &Ordered<String, Shape>,
    axes: &Ordered<String, Way>,
    within: &mut Ordered<String, Vec<Region>>,
) -> Result<(), Error> {
    let Some(at) = &via.at else {
        return Ok(());
    };
    if !within.contains_key(at.as_str()) || !terminals.contains_key(at.as_str()) {
        return Ok(());
    }
    // A via's stack has a cut: the reading refuses a via whose layers
    // aren't ordered.
    let index = *tech.stack(&via.bottom, &via.top)?.first().expect("a cut");
    let cut = &tech.pdk().layout.cuts[index];
    let Some(&axis) = axes.get(cut.name.as_str()) else {
        return Ok(());
    };
    if terminals.get(at.as_str()).expect("the terminal").layer != via.bottom {
        return Ok(());
    }
    let least = tech.snap_up(tech.matched_enclosure(&via.bottom, &cut.name)?)?;
    if least == 0 {
        return Ok(());
    }
    let size = i128::from(cut.size_nm);
    let pitch = size + i128::from(cut.space_nm);
    let (w, h) = if axis == Way::X {
        (size + pitch, size)
    } else {
        (size, size + pitch)
    };
    let square = snapped_cut_region(tech, w, h).grown(least.into());
    within
        .get_mut(at.as_str())
        .expect("the pin's squares")
        .push(square);
    Ok(())
}

/// A wire that leaves a via on a metal (`Leaving`), as the IR states it
/// before the solve: the axis that it runs along, whether it leaves forward,
/// right or up, and its width, exact where a width states it and else its
/// layer's least; and the routing that it leads to on the metal, which may
/// stand at G13's far station wherever the solve sets it (`far`, `open`;
/// decisions/routing.md, "The lowering keeps the room of the end
/// pad ..."): the spans across the line of the metal that holds the line
/// there, about the via's point, the vias' pads and the lines that go on
/// along it; and whether metal of its own may reach any distance below and
/// above the line there (`open`), as a line that turns off it, or native
/// metal, does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaving {
    pub along: Way,
    pub forward: bool,
    pub width: i64,
    pub far: Vec<(i64, i64)>,
    pub open: (bool, bool),
}

/// How far past a cut the end-pad guideline's reading looks for the line
/// that goes on (`end_pads::REMOTE`).
const REMOTE: i64 = end_pads::REMOTE;

/// The most spans of the routing that a wire leads to that `end_room`
/// reads each subset of; past it, the metal may reach anywhere.
const SUBSETS: usize = 6;

/// A rectangle `along` and `across` `axis`.
fn rect_of(axis: Way, along: (i64, i64), across: (i64, i64)) -> Rect {
    if axis == Way::X {
        Rect::new(along.0, across.0, along.1, across.1)
    } else {
        Rect::new(across.0, along.0, across.1, along.1)
    }
}

/// A rectangle's span along `axis` and across it.
fn rect_spans(r: &Rect, axis: Way) -> ((i64, i64), (i64, i64)) {
    if axis == Way::X {
        ((r.x0, r.x1), (r.y0, r.y1))
    } else {
        ((r.y0, r.y1), (r.x0, r.x1))
    }
}

/// A span `width` wide about 0, its extra nanometer high, as a wire about
/// its point is drawn.
fn about(width: i64) -> (i64, i64) {
    (-width.div_euclid(2), width - width.div_euclid(2))
}

/// The room of the pads that G13 draws at `via`'s cuts on `layer`
/// (`end_room`), among the via's shapes about its point at one of its rooms
/// for its cuts (`pads`, its pads and cuts), with the wires that the IR
/// says leave it there and the routing that they lead to (`leaving`): the
/// box of its pads on the layer and of each pad that G13's reading
/// (`end_pads::candidates_at_cut`, which G13 calls too) asks at a cut of the
/// via's whose metal the PDK's end-pad guideline names, at every metal that
/// may stand at the reading's far station, 500 nm past the cut, on a side
/// where a wire leaves. The via's pads stand as they are, and each wire
/// from the via's point on, as drawn and as G13 widens it where it is the
/// least wide (`Tech::relaxed_width`), past the station; at the station,
/// each subset of the spans of the routing that the wires lead to, and
/// where that routing may reach off the line, a span from the line as far
/// as the reading pads, twice the cut's width from the lower of the cut's
/// centre and the drawn wire's edge: every metal through the cut's centre
/// at the station holds the line (a wire there holds the drawn wire, as
/// the lowering draws a wire past its ends by half its width, or the wider
/// wire that turns off at its end, or a via's pads about its point on the
/// line), so that no wider span of it is padded. The room is that box
/// grown on every side by as much as G13's width pass widens each edge of
/// a least-wide line of the layer toward the pad (`Tech::end_room_growth`),
/// before it reads the pads, so that a line of another net that it widens
/// toward the pad still leaves the pad its space; rounded out to the grid.
/// None where G13 asks for no pad, or the via has no pad on the layer. No
/// room for G13's relaxed enclosures, nor for its relaxed widths elsewhere
/// along the line, which are later stages; nor for metal of the net's that
/// no wire of the via leads to, as a loop of its routing that comes back to
/// the via's far station or to the station on its other side
/// (decisions/routing.md, "The lowering keeps the room of the end
/// pad ...").
pub fn end_room(
    tech: &Tech,
    via: &Via,
    pads: &[Shape],
    layer: &str,
    leaving: &[Leaving],
) -> Result<Option<Shape>, Error> {
    let on: Vec<&Shape> = pads.iter().filter(|s| s.layer == layer).collect();
    let Some(first) = on.first() else {
        return Ok(None);
    };
    let net = first.net.clone();
    let own: Vec<Rect> = on.iter().map(|s| s.rect).collect();
    let mut rects: Vec<Rect> = own.clone();
    let least = tech.width(layer)?;
    let relaxed = tech.relaxed_width(layer)?.unwrap_or(least);
    let grid = i128::from(tech.grid());
    let widening = widening(tech, layer)?;
    // Past every pad of the via's and its far stations.
    let reach_out = pads
        .iter()
        .flat_map(|s| [s.rect.x0, s.rect.y0, s.rect.x1, s.rect.y1])
        .map(i64::abs)
        .max()
        .unwrap_or(0)
        + 2 * REMOTE
        + 1000;
    // Each wire as drawn and as G13 widens it.
    let widths = |w: &Leaving, widened: bool| -> i64 {
        if widened && w.width == least {
            relaxed
        } else {
            w.width
        }
    };
    let wire = |w: &Leaving, widened: bool| -> Rect {
        let width = widths(w, widened);
        let (low, high) = about(width);
        let along = if w.forward {
            (low, reach_out)
        } else {
            (-reach_out, high)
        };
        rect_of(w.along, along, (low, high))
    };
    let mut padded = false;
    let cuts = &tech.pdk().layout.cuts;
    for index in tech.stack(&via.bottom, &via.top)? {
        let cut = &cuts[index];
        if tech.end_pad_reach(layer, &cut.name)?.is_none() {
            continue;
        }
        for c in pads.iter().filter(|s| s.layer == cut.name) {
            for widened in [false, true] {
                let mut base = own.clone();
                base.extend(leaving.iter().map(|w| wire(w, widened)));
                let mut configurations = vec![base.clone()];
                for axis in [Way::X, Way::Y] {
                    let ((low, high), (across_low, across_high)) = rect_spans(&c.rect, axis);
                    let center = (across_low + across_high).div_euclid(2);
                    let wide = 2 * (across_high - across_low);
                    for forward in [false, true] {
                        let side: Vec<&Leaving> = leaving
                            .iter()
                            .filter(|w| w.along == axis && w.forward == forward)
                            .collect();
                        if side.is_empty() {
                            continue;
                        }
                        let station = if forward { high + REMOTE } else { low - REMOTE };
                        let at = (station, station + 1);
                        // The drawn wire that the station's metal holds at
                        // least, the narrowest of the side's.
                        let held = side
                            .iter()
                            .map(|w| about(w.width))
                            .fold((i64::MIN, i64::MAX), |(l, h), (low, high)| {
                                (l.max(low), h.min(high))
                            });
                        let mut far: Vec<(i64, i64)> = Vec::new();
                        let (mut open_low, mut open_high) = (false, false);
                        for w in &side {
                            for &(l, h) in &w.far {
                                let span = (l.min(0), h.max(0));
                                if !far.contains(&span) {
                                    far.push(span);
                                }
                            }
                            open_low |= w.open.0;
                            open_high |= w.open.1;
                        }
                        if far.len() > SUBSETS {
                            (open_low, open_high) = (true, true);
                            far.clear();
                        }
                        for subset in 1..(1usize << far.len()) {
                            let mut config = base.clone();
                            for (k, &span) in far.iter().enumerate() {
                                if subset & (1 << k) != 0 {
                                    config.push(rect_of(axis, at, span));
                                }
                            }
                            configurations.push(config);
                        }
                        if open_high {
                            let from = held.0.min(center);
                            let mut config = base.clone();
                            config.push(rect_of(axis, at, (from, from + wide)));
                            configurations.push(config);
                        }
                        if open_low {
                            let to = held.1.max(center);
                            let mut config = base.clone();
                            config.push(rect_of(axis, at, (to - wide, to)));
                            configurations.push(config);
                        }
                    }
                }
                for config in &configurations {
                    for found in
                        end_pads::candidates_at_cut(tech, &cut.name, &c.rect, layer, config)?
                    {
                        padded = true;
                        let r = Region::of(&found.pad);
                        let grown = Region {
                            x0: r.x0 - widening,
                            y0: r.y0 - widening,
                            x1: r.x1 + widening,
                            y1: r.y1 + widening,
                        };
                        rects.push(held_rect(via, layer, &grown)?);
                    }
                }
            }
        }
    }
    if !padded {
        return Ok(None);
    }
    let bounds = Rect::bounding(rects).expect("the via's pads on the layer");
    let out = |value: i64, low: bool| -> i128 {
        let value = i128::from(value);
        if low {
            floor_div_wide(value, grid) * grid
        } else {
            -floor_div_wide(-value, grid) * grid
        }
    };
    let snapped = Region {
        x0: out(bounds.x0, true),
        y0: out(bounds.y0, true),
        x1: out(bounds.x1, false),
        y1: out(bounds.y1, false),
    };
    Ok(Some(Shape::new(
        layer,
        held_rect(via, layer, &snapped)?,
        &net,
    )))
}

/// How far a room of an end pad on `layer` reaches past the pad
/// (`Tech::end_room_growth`), as the rooms' arithmetic takes it.
pub fn widening(tech: &Tech, layer: &str) -> Result<i128, Error> {
    Ok(i128::from(tech.end_room_growth(layer)?))
}

/// `region`, a room of `via`'s end pads on `layer`, as a rectangle:
/// refused past the 64 bits in which a shape holds its rectangle, a
/// restriction of the input (decisions/routing.md, "The
/// lowering's requests and its results, ... are messages ...").
fn held_rect(via: &Via, layer: &str, region: &Region) -> Result<Rect, Error> {
    let edge = |value: i128| {
        i64::try_from(value).map_err(|_| {
            Error::Layout(format!(
                "{}: the room of its end pads on {layer}, an edge at {value} nm, past the 64 \
                 bits in which a shape holds its rectangle",
                via.name
            ))
        })
    };
    Ok(Rect::new(
        edge(region.x0)?,
        edge(region.y0)?,
        edge(region.x1)?,
        edge(region.y1)?,
    ))
}

#[cfg(test)]
#[path = "via_rows_tests.rs"]
mod tests;
