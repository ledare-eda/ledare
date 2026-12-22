// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The sites' binaries and what binds them (proposals/done/lowering_construction
//! _choices.md, "Conditional encoding: ..."): each site's alternatives' binaries
//! (`sites::binary`), exactly one of them 1 (`one_of_each`); the sites that
//! images join, an orbit, chosen together, each orbit's alternative one
//! binary of its first site's that every other site's alternative in it
//! equals, an alternative that maps onto no orbit's alternative (a
//! self-mirrored site's that its image swaps) 0 (`orbits_bound`); two
//! binaries' conjunction, for what two alternatives of two orbits hold
//! together (`both`); and the binaries' terms of the objective, the
//! alternatives' tiers, and their ties, each site's first alternative where
//! the rest tie (`tiers`). The correspondences' pairs of the alternatives'
//! nodes are each orbit's alternative's own rows, which its model states as
//! drawing it would (`site_locals`).

use constraints::{Constraints, row};
use exact::Ordered;
use metric::Solver;
use sites::Sites;

use crate::Error;

/// Exactly one alternative of each site, its binary 1 (`one_of_each`).
pub fn one_of_each<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    sites: &Sites<'_>,
) -> Result<(), Error> {
    for site in &sites.graph.sites {
        let terms: Vec<(String, i128)> = (0..site.alternatives.len())
            .map(|k| (sites::binary(&site.name, k), 1))
            .collect();
        constraints.add_row(row(
            terms,
            1,
            Some(1),
            &format!("site {}: one of its alternatives", site.name),
            std::slice::from_ref(&site.name),
            "",
            "",
        )?);
    }
    Ok(())
}

/// The orbits' sites chosen together (`orbits_bound`): of each orbit, each
/// of its alternatives the same of each of its sites, every other site's
/// binary equal to its first's; an alternative of a site that no orbit's
/// alternative takes, 0.
pub fn orbits_bound<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    sites: &Sites<'_>,
) -> Result<(), Error> {
    for orbit in &sites.orbits {
        for (j, &s) in orbit.sites.iter().enumerate() {
            let site = &sites.graph.sites[s];
            let taken: Vec<usize> = orbit.alternatives.iter().map(|a| a[j]).collect();
            for (k, alternative) in site.alternatives.iter().enumerate() {
                if !taken.contains(&k) {
                    constraints.add_row(row(
                        vec![(sites::binary(&site.name, k), 1)],
                        0,
                        Some(0),
                        &format!(
                            "site {}: its alternative {} maps onto none of its images' alike",
                            site.name, alternative.name
                        ),
                        std::slice::from_ref(&site.name),
                        "",
                        "",
                    )?);
                }
            }
            if j == 0 {
                continue;
            }
            let first = &sites.graph.sites[orbit.sites[0]];
            for a in &orbit.alternatives {
                constraints.add_row(row(
                    vec![
                        (sites::binary(&first.name, a[0]), 1),
                        (sites::binary(&site.name, a[j]), -1),
                    ],
                    0,
                    Some(0),
                    &format!(
                        "sites {} and {}: images, of alternatives {} and {}",
                        first.name,
                        site.name,
                        first.alternatives[a[0]].name,
                        site.alternatives[a[j]].name
                    ),
                    &[first.name.clone(), site.name.clone()],
                    "",
                    "",
                )?);
            }
        }
    }
    Ok(())
}

/// The binaries of the solve's own of the sites', which no site's binary
/// is, as a site's name never starts with `$` (`OWN`).
pub const OWN: &str = "$site.$";

/// The binary that is 1 exactly where `a` and `b` both are (`both`), one
/// for each two, by `made`, which keeps them: `ab <= a`, `ab <= b`,
/// `ab >= a + b - 1`; `a` itself where they are one.
pub fn both<S: Solver + Clone>(
    constraints: &mut Constraints<S>,
    made: &mut Ordered<(String, String), String>,
    a: &str,
    b: &str,
    names: &[String],
) -> Result<String, Error> {
    if a == b {
        return Ok(a.to_string());
    }
    let key = if a < b {
        (a.to_string(), b.to_string())
    } else {
        (b.to_string(), a.to_string())
    };
    if let Some(found) = made.get(&key) {
        return Ok(found.clone());
    }
    let ab = format!("{OWN}both.{}", made.len());
    let why = format!("{ab}, where {a} and {b} both are");
    for one in [a, b] {
        constraints.add_row(row(
            vec![(one.to_string(), 1), (ab.clone(), -1)],
            0,
            None,
            &why,
            names,
            "",
            "",
        )?);
    }
    constraints.add_row(row(
        vec![(ab.clone(), 1), (a.to_string(), -1), (b.to_string(), -1)],
        -1,
        None,
        &why,
        names,
        "",
        "",
    )?);
    made.insert(key, ab.clone());
    Ok(ab)
}

/// The sites' alternatives' tiers as terms of the objective's last level
/// (`tiers`), on their binaries, below every other term of it: the cuts'
/// preference, scaled past the tiers' greatest sum, so that a tier decides
/// only where every level and the cuts' preference tie; and the ties of the
/// sites' binaries, each site's first alternative where the rest tie.
pub fn tiers(
    sites: &Sites<'_>,
    preference: &Ordered<String, i64>,
) -> (Ordered<String, i64>, Vec<String>) {
    let most: i64 = sites
        .graph
        .sites
        .iter()
        .map(|s| {
            s.alternatives
                .iter()
                .map(|a| i64::from(a.preference_tier.max(0)))
                .max()
                .unwrap_or(0)
        })
        .sum();
    let scale = most + 1;
    let mut found: Ordered<String, i64> = Ordered::new();
    for (name, k) in preference.iter() {
        found.insert(
            name.clone(),
            k.checked_mul(scale).expect("a preference's term"),
        );
    }
    let mut ties = Vec::new();
    for site in &sites.graph.sites {
        let binaries: Vec<String> = (0..site.alternatives.len())
            .map(|k| sites::binary(&site.name, k))
            .collect();
        for (b, a) in binaries.iter().zip(&site.alternatives) {
            let tier = i64::from(a.preference_tier.max(0));
            if tier > 0 {
                *found.setdefault(b.clone(), || 0) += tier;
            }
        }
        ties.extend(binaries[1..].iter().rev().cloned());
    }
    (found, ties)
}
