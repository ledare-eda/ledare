// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Why a graph of sites can't hold, alternative by alternative
//! (proposals/done/lowering_construction_choices.md, §4, "Failure explanation
//! across disjunctions"; decisions/routing.md, "A conflict of a graph of
//! sites says why each alternative of the one site that it implicates
//! fails, ..."). The joint solve's conflict, narrowed by the request's parts
//! and then by its rows, names the sites whose rows it holds
//! (`implicated`): of none, it is said as it is; of several orbits, it is
//! said with their sites named, no alternative tried, as their alternatives'
//! combinations would multiply; of one orbit, each of its alternatives is
//! tried alone (`tried`): one ruled out before the solve by why it was, and
//! any other on the rows that its parts' narrowing kept and the orbit's own
//! (`slice`), its sites' binaries resolved (`resolved`), under its share of
//! a narrowing's budget. A row that a binary's value contradicts outright
//! is that alternative's conflict, never a row of no terms for the solver;
//! a conflict of rows that no binary's value changed holds whichever
//! alternative the orbit takes, and is said alone; and where an alternative
//! holds on its slice, or its share of the budget runs out, the joint
//! conflict is said with its sites named.

use std::collections::{BTreeSet, HashMap, HashSet};

use conflicts::{AlternativeConflict, Conflict, Row, SiteConflict, site_of};
use constraints::Constraints;
use metric::{IntegerMetric, Solver};
use sites::Sites;

use crate::Error;

/// An orbit's alternative as the joint solve stated it (`Tried`): its
/// orbit, its name (its first site's alternative's), and why it was ruled
/// out before the solve, where it was.
pub struct Tried {
    pub orbit: usize,
    pub alternative: String,
    pub excluded: Option<String>,
}

/// `error`, the joint solve's, with why each alternative of the one orbit
/// that its conflict implicates fails alone (`diagnosed`; module docs):
/// unchanged where it holds no conflict, or one whose narrowing stopped, or
/// one of no site's rows. `constraints` are the joint solve's, `tried` each
/// orbit's alternative in the order that the orbits' alternatives were
/// assembled, `solver` the decide pass's, whose limits and parts each
/// alternative's metric takes. A fault of a solve is raised.
pub fn diagnosed<S: Solver + Clone>(
    error: Error,
    constraints: &Constraints<S>,
    sites: &Sites<'_>,
    tried: &[Tried],
    solver: &S,
) -> Result<Error, Error> {
    let Error::Constraint {
        error:
            metric::Error::Constraint {
                held: None,
                conflict: Some(conflict),
                ..
            },
        orders,
        crossings,
        unheld,
    } = error
    else {
        return Ok(error);
    };
    let said = explained(*conflict, constraints, sites, tried, solver)?;
    Ok(match metric::Error::of(said) {
        error @ metric::Error::Constraint { .. } => Error::Constraint {
            error,
            orders,
            crossings,
            unheld,
        },
        error => Error::from(error),
    })
}

/// The orbits whose sites `conflict`'s rows name (`implicated`), by their
/// places, ascending: a site's alternative's binary among a row's terms or
/// its enforcement literal (`conflicts::site_of`), or a site among the
/// routing objects that it names.
fn implicated(conflict: &Conflict, sites: &Sites<'_>) -> BTreeSet<usize> {
    let mut orbit_of: HashMap<&str, usize> = HashMap::new();
    for (o, orbit) in sites.orbits.iter().enumerate() {
        for &s in &orbit.sites {
            orbit_of.insert(sites.graph.sites[s].name.as_str(), o);
        }
    }
    let mut found = BTreeSet::new();
    for row in &conflict.rows {
        let named = row
            .terms
            .iter()
            .map(|(n, _)| n.as_str())
            .chain(row.enforcement.iter().map(|(n, _)| n.as_str()))
            .filter_map(site_of)
            .chain(row.names.iter().map(String::as_str));
        for name in named {
            if let Some(&o) = orbit_of.get(name) {
                found.insert(o);
            }
        }
    }
    found
}

/// The names of `orbits`' sites, in the graph's order.
fn site_names(sites: &Sites<'_>, orbits: &BTreeSet<usize>) -> Vec<String> {
    let mut places: Vec<usize> = orbits
        .iter()
        .flat_map(|&o| sites.orbits[o].sites.iter().copied())
        .collect();
    places.sort_unstable();
    places
        .into_iter()
        .map(|s| sites.graph.sites[s].name.clone())
        .collect()
}

/// `conflict`, of `constraints`, with its sites (`explained`; module docs):
/// the joint solve's, or a room's, which says what can't hold whatever the
/// gaps. As it is where its narrowing stopped.
pub fn explained<S: Solver + Clone>(
    conflict: Conflict,
    constraints: &Constraints<S>,
    sites: &Sites<'_>,
    tried: &[Tried],
    solver: &S,
) -> Result<Conflict, Error> {
    if !conflict.stopped.is_empty() {
        return Ok(conflict);
    }
    let orbits = implicated(&conflict, sites);
    let names = site_names(sites, &orbits);
    let joint = |conflict: Conflict| Conflict {
        sites: Some(Box::new(SiteConflict {
            site: String::new(),
            sites: names.clone(),
            alternatives: Vec::new(),
        })),
        ..conflict
    };
    let o = match orbits.iter().copied().collect::<Vec<_>>()[..] {
        [] => return Ok(conflict),
        [o] => o,
        _ => return Ok(joint(conflict)),
    };
    let (rows, binaries) = constraints.metric_rows();
    let own: HashSet<&str> = names.iter().map(String::as_str).collect();
    let slice = slice(&rows, &conflict, &own, solver);
    let orbit = &sites.orbits[o];
    let alternatives: Vec<&Tried> = tried.iter().filter(|t| t.orbit == o).collect();
    let live = alternatives.iter().filter(|t| t.excluded.is_none()).count();
    let limits = solver.limits();
    let share = limits.narrow.min(limits.budget) / live.max(1) as f64;
    let mut said = Vec::new();
    for (k, alternative) in alternatives.iter().enumerate() {
        if let Some(why) = &alternative.excluded {
            said.push(AlternativeConflict {
                alternative: alternative.alternative.clone(),
                excluded: why.clone(),
                conflict: None,
            });
            continue;
        }
        let values = taken(sites, o, k);
        let branch = match resolved(&slice, &values, constraints.grid, rows.len()) {
            Resolved::Contradicted(conflict) => {
                said.push(AlternativeConflict {
                    alternative: alternative.alternative.clone(),
                    excluded: String::new(),
                    conflict: Some(*conflict),
                });
                continue;
            }
            Resolved::Rows(branch) => branch,
        };
        let found = match narrowed(&branch.rows, &binaries, constraints.grid, share, solver)? {
            Some(found) => found,
            // It holds on its slice, or its share ran out: the joint
            // conflict, its sites named.
            None => return Ok(joint(conflict)),
        };
        if found
            .rows
            .iter()
            .all(|r| !branch.changed(r) && !names_own(r, &own))
        {
            // Rows that hold whichever alternative the orbit takes.
            return Ok(found);
        }
        said.push(AlternativeConflict {
            alternative: alternative.alternative.clone(),
            excluded: String::new(),
            conflict: Some(found),
        });
    }
    Ok(Conflict {
        sites: Some(Box::new(SiteConflict {
            site: sites.graph.sites[orbit.sites[0]].name.clone(),
            sites: names,
            alternatives: said,
        })),
        ..conflict
    })
}

/// The values of the binaries of orbit `o`'s sites where it takes its
/// alternative `k` (`taken`): of each of its sites, the alternative that
/// the orbit's `k` maps it onto 1, every other 0, its images' alike, as the
/// orbit's rows bind them (site_symmetry.rs's `orbits_bound`).
pub fn taken(sites: &Sites<'_>, o: usize, k: usize) -> HashMap<String, i64> {
    let orbit = &sites.orbits[o];
    let mut values = HashMap::new();
    for (j, &s) in orbit.sites.iter().enumerate() {
        let site = &sites.graph.sites[s];
        for x in 0..site.alternatives.len() {
            let taken = i64::from(x == orbit.alternatives[k][j]);
            values.insert(sites::binary(&site.name, x), taken);
        }
    }
    values
}

/// Whether `row` names one of the sites `own` (`names_own`): one of their
/// binaries among its terms or as its enforcement literal, or the site
/// among its routing objects.
fn names_own(row: &Row, own: &HashSet<&str>) -> bool {
    row.terms
        .iter()
        .map(|(n, _)| n.as_str())
        .chain(row.enforcement.iter().map(|(n, _)| n.as_str()))
        .filter_map(site_of)
        .chain(row.names.iter().map(String::as_str))
        .any(|name| own.contains(name))
}

/// The rows of `rows` that an orbit's alternatives are tried on (`slice`):
/// each that names one of the orbit's sites `own` (`names_own`), and each
/// other that the parts' narrowing of `conflict` kept: at each level that
/// it reached, of no part or of parts that it kept there, every one of them
/// (`Members::of_row`), as the native narrowing drops a row with any part
/// of it that it drops (cpsat.cc's `Narrow`); every row where it narrowed
/// by no part.
fn slice<S: Solver>(
    rows: &[Row],
    conflict: &Conflict,
    own: &HashSet<&str>,
    solver: &S,
) -> Vec<Row> {
    let Some(parts) = solver.parts().filter(|_| !conflict.parts.is_empty()) else {
        return rows.to_vec();
    };
    let members = parts.members();
    let kept: Vec<HashSet<&str>> = conflict
        .parts
        .iter()
        .map(|k| k.kept.iter().map(String::as_str).collect())
        .collect();
    rows.iter()
        .filter(|row| {
            names_own(row, own)
                || kept.iter().enumerate().all(|(level, kept)| {
                    let of = members[level].of_row(row);
                    of.iter()
                        .all(|&p| kept.contains(parts.levels[level][p].name.as_str()))
                })
        })
        .cloned()
        .collect()
}

/// An alternative's rows with its binaries resolved (`resolved`): the rows,
/// and the keys of those that a binary's value changed (`Branch::changed`);
/// or the one row whose terms its values leave none of and whose bounds
/// don't hold 0, the alternative's conflict.
enum Resolved {
    Rows(Branch),
    Contradicted(Box<Conflict>),
}

/// An alternative's rows (`Branch`), and the keys of those that a binary's
/// value changed: each row's reason and the variables of its terms
/// (`key`), so that a row of a conflict, which the narrowing may make of
/// two halves or without the origin, is found by them.
struct Branch {
    rows: Vec<Row>,
    changed: HashSet<(String, BTreeSet<String>)>,
}

impl Branch {
    /// Whether a binary's value changed a row of `row`'s key.
    fn changed(&self, row: &Row) -> bool {
        self.changed.contains(&key(row))
    }
}

/// A row's key: its reason and its terms' variables but the origin's.
fn key(row: &Row) -> (String, BTreeSet<String>) {
    (
        row.reason.clone(),
        row.terms
            .iter()
            .map(|(n, _)| n.clone())
            .filter(|n| n != "$zero")
            .collect(),
    )
}

/// `rows` with the binaries of `values` at their values (`resolved`): a row
/// whose enforcement literal they make false dropped, one whose literal
/// they make true held always; their terms taken into the bounds; a row
/// left with no term dropped where its bounds hold 0, and else the
/// alternative's conflict, as it was given, one row of the `of` of the
/// solve, so that no narrowing is asked of a row of no terms.
fn resolved(rows: &[Row], values: &HashMap<String, i64>, grid: i64, of: usize) -> Resolved {
    let mut branch = Branch {
        rows: Vec::with_capacity(rows.len()),
        changed: HashSet::new(),
    };
    for row in rows {
        let mut made = row.clone();
        let mut changed = false;
        if let Some((literal, negated)) = &row.enforcement
            && let Some(&value) = values.get(literal)
        {
            if value != i64::from(!negated) {
                continue;
            }
            made.enforcement = None;
            changed = true;
        }
        let mut fixed: i128 = 0;
        made.terms.retain(|(n, k)| match values.get(n) {
            Some(&value) => {
                fixed += i128::from(*k) * i128::from(value);
                changed = true;
                false
            }
            None => true,
        });
        if !changed {
            branch.rows.push(made);
            continue;
        }
        let lower = i128::from(made.lower) - fixed;
        let upper = made.upper.map(|u| i128::from(u) - fixed);
        if made.terms.is_empty() {
            let holds = lower <= 0 && upper.is_none_or(|u| u >= 0);
            if made.enforcement.is_none() && !holds {
                return Resolved::Contradicted(Box::new(Conflict {
                    rows: vec![row.clone()],
                    grid,
                    factors: None,
                    of: i64::try_from(of).expect("a count of 64 bits"),
                    stopped: String::new(),
                    off_grid: false,
                    chooses: true,
                    parts: Vec::new(),
                    sites: None,
                }));
            }
            if holds {
                continue;
            }
        }
        // A binary's term moves a bound by at most its coefficient, which
        // a row of 64 bits holds.
        made.lower = i64::try_from(lower).unwrap_or(if lower < 0 { i64::MIN } else { i64::MAX });
        made.upper =
            upper.map(|u| i64::try_from(u).unwrap_or(if u < 0 { i64::MIN } else { i64::MAX }));
        branch.changed.insert(key(&made));
        branch.rows.push(made);
    }
    Resolved::Rows(branch)
}

/// The conflict of an alternative's `rows` (`narrowed`): a metric of them
/// of `solver`'s, asked for a point and narrowed where it has none, its
/// budget `share` of the decide pass's, carried in as the budget's rest so
/// that its limits are the request's (`IntegerMetric::work`). None where it
/// finds a point, or its share runs out or it can't anchor one; a fault is
/// raised.
fn narrowed<S: Solver + Clone>(
    rows: &[Row],
    binaries: &BTreeSet<String>,
    grid: i64,
    share: f64,
    solver: &S,
) -> Result<Option<Conflict>, Error> {
    let names: Vec<String> = rows
        .iter()
        .flat_map(|r| {
            r.terms
                .iter()
                .map(|(n, _)| n.clone())
                .chain(r.enforcement.iter().map(|(n, _)| n.clone()))
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let choices: BTreeSet<String> = names
        .iter()
        .filter(|n| binaries.contains(*n))
        .cloned()
        .collect();
    let mut metric = IntegerMetric::new(
        &names,
        rows.to_vec(),
        grid,
        choices,
        Vec::new(),
        solver.clone(),
    );
    metric.work = (metric.limits.budget - share).max(0.0);
    metric.traced();
    match metric.solve(
        &[("$zero".to_string(), 1)],
        None,
        &[],
        false,
        true,
        &[],
        None,
    ) {
        Ok(_) => Ok(None),
        // A narrowing that its share stopped found no conflict of the
        // alternative's own, each of its rows needed: its share ran out.
        Err(metric::Error::Constraint {
            conflict: Some(conflict),
            ..
        }) if conflict.stopped.is_empty() => Ok(Some(*conflict)),
        Err(metric::Error::Fault(text)) => Err(Error::Metric(metric::Error::Fault(text))),
        Err(_) => Ok(None),
    }
}

#[cfg(test)]
#[path = "site_diagnosis_tests.rs"]
mod tests;
