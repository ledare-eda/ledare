// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Deferred site-supplied correspondence bound lines for `site_decide`.

use std::collections::{BTreeSet, HashMap, HashSet};

use constraints::{Constraints, row};
use exact::Ordered;
use graph_rust_proto::ledare::routing::{Correspondence, Graph, Node};
use metric::Solver;
use reading::RowsHeld;
use request::{BoundLine, LineAxis, LineSource, MirrorSource, Request};
use sites::Sites;

use crate::Error;
use crate::site_locals::Local;
use crate::site_orders::Ordering;
use crate::site_symmetry::both;

/// Whether `corr_name` is a pending site-supplied correspondence on `axis`
/// that `site_base` deferred out of `base.placed.bound_lines` for `site_decide`
/// to emit once site correspondences are assembled: either stripped from
/// `base_graph` because all of its pairs come from pending `graph.sites`, or
/// still present in `base_graph` as a free-centre correspondence whose only
/// base pairs are `across` on `axis` while `sites` also supplies pairs for it.
pub fn is_pending_site_correspondence(
    corr_name: &str,
    axis: LineAxis,
    base_graph: &Graph,
    sites: &Sites<'_>,
) -> bool {
    let Some(orig) = sites
        .graph
        .correspondences
        .iter()
        .find(|c| c.name == corr_name)
    else {
        return false;
    };
    let Some(in_base) = base_graph
        .correspondences
        .iter()
        .find(|c| c.name == corr_name)
    else {
        return true;
    };
    if !graph_rows::bound_lines::correspondence_is_free(orig, axis) {
        return false;
    }
    let site_supplies = sites
        .graph
        .sites
        .iter()
        .any(|s| s.images.iter().any(|img| img.correspondence == corr_name))
        || orig
            .pairs
            .iter()
            .any(|p| sites.slot_site(&p.first).is_some() || sites.slot_site(&p.second).is_some());
    if !site_supplies {
        return false;
    }
    let base_nodes: HashMap<&str, &Node> = base_graph
        .nodes
        .iter()
        .map(|n| (proofs::name(n), n))
        .collect();
    let base_has_active = in_base.pairs.iter().any(|p| {
        !graph_rows::across(base_nodes.get(p.first.as_str()).copied(), axis.name())
            && !graph_rows::across(base_nodes.get(p.second.as_str()).copied(), axis.name())
    });
    !base_has_active
}

pub(super) struct DeferredCorrBound<'a> {
    pub(super) line: &'a BoundLine,
    pub(super) mirror_name: &'a str,
    pub(super) correspondence: &'a Correspondence,
}

pub(super) fn collect_deferred_bound_lines<'a>(
    request: &'a Request,
    base_graph: &Graph,
    sites: &'a Sites<'_>,
) -> Vec<DeferredCorrBound<'a>> {
    let site_corrs: HashMap<&str, &'a Correspondence> = sites
        .graph
        .correspondences
        .iter()
        .map(|c| (c.name.as_str(), c))
        .collect();
    let mut out = Vec::new();
    for line in &request.placed.bound_lines {
        let LineSource::Mirror { name, sources } = &line.source else {
            continue;
        };
        let mirror_name = if name.is_empty() {
            line.label.as_str()
        } else {
            name.as_str()
        };
        for source in sources {
            let MirrorSource::Correspondence(corr_name) = source else {
                continue;
            };
            if !is_pending_site_correspondence(corr_name, line.axis, base_graph, sites) {
                continue;
            }
            if let Some(&correspondence) = site_corrs.get(corr_name.as_str()) {
                out.push(DeferredCorrBound {
                    line,
                    mirror_name,
                    correspondence,
                });
            }
        }
    }
    out
}

pub(super) fn shared_centre_vars(
    deferred: &[DeferredCorrBound<'_>],
    sites: &Sites<'_>,
) -> HashSet<String> {
    let mut shared = HashSet::new();
    for item in deferred {
        let axis = item.line.axis;
        if graph_rows::bound_lines::correspondence_is_free(item.correspondence, axis) {
            shared.insert(format!(
                "$centre.{}.{}",
                item.correspondence.name,
                axis.name()
            ));
        }
    }
    let slot_orbit = |name: &str| -> Option<usize> {
        let s = sites.slot_site(name)?;
        sites.orbits.iter().position(|o| o.sites.contains(&s))
    };
    for c in &sites.graph.correspondences {
        let has_cross_orbit = c.pairs.iter().any(|p| {
            matches!(
                (slot_orbit(&p.first), slot_orbit(&p.second)),
                (Some(o1), Some(o2)) if o1 != o2
            )
        });
        if !has_cross_orbit {
            continue;
        }
        for axis in [LineAxis::X, LineAxis::Y] {
            if graph_rows::bound_lines::correspondence_is_free(c, axis) {
                shared.insert(format!("$centre.{}.{}", c.name, axis.name()));
            }
        }
    }
    shared
}

#[allow(clippy::too_many_arguments)]
pub(super) fn emit_deferred_bound_lines<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    deferred: &[DeferredCorrBound<'_>],
    sites: &Sites<'_>,
    read: &reading::Read<'_>,
    held_rows: &RowsHeld<'_>,
    locals: &[Local<S>],
    live: &[usize],
    ordering: &mut Ordering,
    grid: i64,
) -> Result<Vec<String>, Error> {
    if deferred.is_empty() {
        return Ok(Vec::new());
    }
    let map_err = |e: graph_rows::Error| match e {
        graph_rows::Error::Layout(text) => Error::Layout(text),
        graph_rows::Error::Geometry(text) => Error::Geometry(text),
        graph_rows::Error::Constraint(error) => Error::Constraint {
            error,
            orders: Vec::new(),
            crossings: None,
            unheld: None,
        },
        graph_rows::Error::Rules(error) => Error::Rules(error),
    };
    let slot_orbit = |name: &str| -> Option<usize> {
        let s = sites.slot_site(name)?;
        sites.orbits.iter().position(|o| o.sites.contains(&s))
    };
    let bound_node = |choice: &[(String, String)], name: &str| -> Option<String> {
        let Some(s) = sites.slot_site(name) else {
            return Some(name.to_string());
        };
        let site = &sites.graph.sites[s];
        let (_, alt_name) = choice.iter().find(|(sn, _)| sn == &site.name)?;
        let alt = site.alternatives.iter().find(|a| &a.name == alt_name)?;
        alt.bindings
            .iter()
            .find(|b| b.slot == name)
            .map(|b| b.node.clone())
    };
    let mut by_orbit: HashMap<usize, Vec<usize>> = HashMap::new();
    for &n in live {
        by_orbit.entry(locals[n].orbit).or_default().push(n);
    }
    let all_orbits_have_live =
        (0..sites.orbits.len()).all(|o| by_orbit.get(&o).is_some_and(|ls| !ls.is_empty()));

    let mut centre_vars = Vec::new();
    for item in deferred {
        let c = item.correspondence;
        let axis = item.line.axis;
        let is_free = graph_rows::bound_lines::correspondence_is_free(c, axis);
        graph_rows::bound_lines::constrain_deferred_correspondence(
            constraints,
            item.line,
            item.mirror_name,
            c,
            &read.terminals,
            &held_rows.pin_rows,
            &held_rows.pin_frames,
            &held_rows.rows_at,
            grid,
        )
        .map_err(map_err)?;

        let pair_qualifies = |a_node: Option<&Node>, b_node: Option<&Node>| -> bool {
            if !is_free {
                return true;
            }
            !graph_rows::across(a_node, axis.name()) && !graph_rows::across(b_node, axis.name())
        };

        let mut suppliers: Vec<String> = Vec::new();
        let mut supplier_sites: BTreeSet<String> = BTreeSet::new();

        for &n in live {
            let l = &locals[n];
            let choice_map: HashMap<&str, &str> = l
                .choice
                .iter()
                .map(|(s, a)| (s.as_str(), a.as_str()))
                .collect();
            let node_of = |name: &str| -> Option<&Node> {
                l.own_nodes.get(name).or_else(|| read.nodes.get(name))
            };
            let mut supplied = false;
            for (site_name, alt_name) in &l.choice {
                let s_idx = sites.place(site_name).expect("a site");
                let site = &sites.graph.sites[s_idx];
                for image in site
                    .images
                    .iter()
                    .filter(|img| img.correspondence == c.name)
                {
                    if !choice_map.contains_key(image.site.as_str()) {
                        continue;
                    }
                    let Some(mapped) = image
                        .alternatives
                        .iter()
                        .find(|m| m.alternative == *alt_name)
                    else {
                        continue;
                    };
                    if mapped
                        .nodes
                        .iter()
                        .any(|p| pair_qualifies(node_of(&p.first), node_of(&p.second)))
                    {
                        supplied = true;
                        break;
                    }
                }
                if supplied {
                    break;
                }
            }
            if !supplied {
                for p in &c.pairs {
                    let o1 = slot_orbit(&p.first);
                    let o2 = slot_orbit(&p.second);
                    let fits_here = match (o1, o2) {
                        (Some(a), Some(b)) => a == l.orbit && b == l.orbit,
                        (Some(a), None) | (None, Some(a)) => a == l.orbit,
                        (None, None) => false,
                    };
                    if !fits_here {
                        continue;
                    }
                    let (Some(n1), Some(n2)) = (
                        bound_node(&l.choice, &p.first),
                        bound_node(&l.choice, &p.second),
                    ) else {
                        continue;
                    };
                    if pair_qualifies(node_of(&n1), node_of(&n2)) {
                        supplied = true;
                        break;
                    }
                }
            }
            if supplied {
                if !suppliers.contains(&l.guard) {
                    suppliers.push(l.guard.clone());
                }
                supplier_sites.insert(l.choice[0].0.clone());
            }
        }

        for p in &c.pairs {
            let (Some(o1), Some(o2)) = (slot_orbit(&p.first), slot_orbit(&p.second)) else {
                continue;
            };
            if o1 == o2 {
                continue;
            }
            let (Some(l1s), Some(l2s)) = (by_orbit.get(&o1), by_orbit.get(&o2)) else {
                continue;
            };
            for &i1 in l1s {
                for &i2 in l2s {
                    let (l1, l2) = (&locals[i1], &locals[i2]);
                    let (Some(n1), Some(n2)) = (
                        bound_node(&l1.choice, &p.first),
                        bound_node(&l2.choice, &p.second),
                    ) else {
                        continue;
                    };
                    let node1 = l1.own_nodes.get(&n1).or_else(|| read.nodes.get(&n1));
                    let node2 = l2.own_nodes.get(&n2).or_else(|| read.nodes.get(&n2));
                    if !pair_qualifies(node1, node2) {
                        continue;
                    }
                    let names = vec![l1.choice[0].0.clone(), l2.choice[0].0.clone()];
                    let g = both(
                        constraints,
                        &mut ordering.boths,
                        &l1.guard,
                        &l2.guard,
                        &names,
                    )?;
                    if !suppliers.contains(&g) {
                        suppliers.push(g);
                    }
                    supplier_sites.insert(l1.choice[0].0.clone());
                    supplier_sites.insert(l2.choice[0].0.clone());
                }
            }
        }

        if suppliers.is_empty() {
            if all_orbits_have_live {
                return Err(Error::Layout(if is_free {
                    format!(
                        "{}: correspondence '{}' has no active pair along {}",
                        item.line.label,
                        c.name,
                        axis.name()
                    )
                } else {
                    format!(
                        "{}: correspondence '{}' has no site-supplied pair",
                        item.line.label, c.name
                    )
                }));
            }
        } else {
            let terms: Vec<(String, i128)> = suppliers.into_iter().map(|g| (g, 1)).collect();
            let site_names: Vec<String> = supplier_sites.into_iter().collect();
            constraints.add_row(row(
                terms,
                1,
                None,
                &format!(
                    "{}: correspondence '{}' requires an active site-supplied pair",
                    item.line.label, c.name
                ),
                &site_names,
                "",
                "",
            )?);
        }

        if is_free {
            centre_vars.push(format!("$centre.{}.{}", c.name, axis.name()));
        }
    }
    Ok(centre_vars)
}

pub(super) fn active_cross_centre_vars(
    sites: &Sites<'_>,
    site_choices: &Ordered<String, String>,
) -> Vec<String> {
    let mut active_cross_centres: Vec<String> = Vec::new();
    for c in &sites.graph.correspondences {
        let active_pair = c.pairs.iter().any(|p| {
            let Some(s1) = sites.slot_site(&p.first) else {
                return false;
            };
            let Some(s2) = sites.slot_site(&p.second) else {
                return false;
            };
            let o1 = sites.orbits.iter().position(|o| o.sites.contains(&s1));
            let o2 = sites.orbits.iter().position(|o| o.sites.contains(&s2));
            if o1.is_none() || o1 == o2 {
                return false;
            }
            let binds = |s: usize, slot: &str| {
                let site = &sites.graph.sites[s];
                site_choices.get(site.name.as_str()).is_some_and(|alt| {
                    site.alternatives
                        .iter()
                        .find(|a| a.name == *alt)
                        .is_some_and(|a| a.bindings.iter().any(|b| b.slot == slot))
                })
            };
            binds(s1, &p.first) && binds(s2, &p.second)
        });
        if active_pair {
            for axis in [LineAxis::X, LineAxis::Y] {
                if graph_rows::bound_lines::correspondence_is_free(c, axis) {
                    active_cross_centres.push(format!("$centre.{}.{}", c.name, axis.name()));
                }
            }
        }
    }
    active_cross_centres
}
