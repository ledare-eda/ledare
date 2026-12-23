// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The `connect(...)` policy and `optional_sites` that a block's author writes on
//! a port, checked by site name before placement for both front ends.

use std::collections::BTreeSet;

#[cfg(test)]
#[path = "authored_policy_tests.rs"]
mod tests;

/// Authored requirement form for a `connect(...)` declaration checked statically
/// before placement by both Stick and procedural front ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AuthoredConnectKind {
    AllOf(Vec<String>),
    AnyOf(Vec<String>),
    AllSites,
}

/// One active `connect(...)` declaration on a port with its frontend source tag.
#[derive(Clone, Debug)]
pub struct AuthoredConnect<S> {
    pub kind: AuthoredConnectKind,
    pub source: S,
    pub display: String,
    pub location: String,
}

/// Inputs for validating the authored `connect(...)` policy and `optional_sites`
/// on one declared block port before placement.
#[derive(Clone, Debug)]
pub struct AuthoredPortPolicyInput<'a, S> {
    pub port: &'a str,
    pub port_source: S,
    /// `None` for a single unnamed site (`expose(port("a"), access)`), or
    /// `Some((site_keys_in_authored_order, optional_site_keys))` for
    /// `expose(port("vdd"), sites = {...}, optional_sites = [...])`.
    pub named_sites: Option<(&'a [String], &'a [String])>,
    pub connects: &'a [AuthoredConnect<S>],
}

/// Validates `sites` and `optional_sites` on an explicit private subcell port
/// before placement.
///
/// Enforces:
/// - Non-empty `sites`.
/// - Every entry of `optional_sites` is distinct and names a declared site key.
/// - At least one site remains in the default selection (cannot mark all sites
///   optional).
///
/// Private subcell ports do not author `connect(...)` policies; `optional_sites`
/// controls bulk `contacts(row, net)` selection at this private cut alone.
pub fn check_private_port_optional_sites<S: Copy>(
    port: &str,
    port_source: S,
    sites: &[String],
    optional_sites: &[String],
) -> Vec<(S, String)> {
    let mut errors = Vec::new();
    if sites.is_empty() {
        errors.push((
            port_source,
            format!("port `{port}` must declare at least one site in `sites`"),
        ));
        return errors;
    }
    let known: BTreeSet<&str> = sites.iter().map(String::as_str).collect();
    let available_list: String = sites
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut opt_set: BTreeSet<&str> = BTreeSet::new();
    let mut structural_error = false;
    for opt in optional_sites {
        if !known.contains(opt.as_str()) {
            errors.push((
                port_source,
                format!(
                    "port `{port}` `optional_sites` names unknown site {opt:?} (available sites: \
                     {available_list})"
                ),
            ));
            structural_error = true;
        } else if !opt_set.insert(opt.as_str()) {
            errors.push((
                port_source,
                format!("port `{port}` `optional_sites` lists {opt:?} more than once"),
            ));
            structural_error = true;
        }
    }
    if !structural_error && opt_set.len() == known.len() {
        errors.push((
            port_source,
            format!(
                "port `{port}` marks every site as optional ({available_list}): at least one site \
                 must remain in the default selection"
            ),
        ));
    }
    errors
}

/// Validates authored `connect(...)` requirements and `optional_sites` for one
/// block port by site name before placement.
///
/// Enforces:
/// - Single unnamed site allows 0 `connect`s or a single `all_sites = True`.
/// - Non-empty `sites`; `optional_sites` known and not covering all sites.
/// - `all_sites = True` stands alone and cannot be combined with `optional_sites`.
/// - `all_of`/`any_of` non-empty, known, and disjoint from `optional_sites`.
/// - Multi-site port requires at least one active `connect` (omission diagnostic
///   shows both `all_sites = True` / `all_of` and `any_of` over remaining
///   non-optional sites without auto-selecting).
/// - Union of active `connect`s and `optional_sites` covers every active site
///   (actionable omission diagnostic lists existing active declarations
///   alongside uncovered sites).
/// - Static redundancy check by site name: expands `all_of`/`all_sites` into
///   singletons and keeps each `any_of` as one choice; rejects equal choices or
///   any choice subsuming another in full while allowing overlapping
///   non-contained choices such as `(a, b)` + `(b, c)`.
pub fn check_authored_port_policy<S: Copy>(
    input: &AuthoredPortPolicyInput<'_, S>,
) -> Vec<(S, String)> {
    let mut errors = Vec::new();
    let port = input.port;
    let Some((sites, optional_sites)) = input.named_sites else {
        // Single unnamed site.
        let mut seen_all_sites = false;
        for c in input.connects {
            match &c.kind {
                AuthoredConnectKind::AllSites => {
                    if seen_all_sites {
                        errors.push((
                            c.source,
                            format!(
                                "duplicate `connect(port({port:?}), all_sites = True)` on port `{port}`"
                            ),
                        ));
                    }
                    seen_all_sites = true;
                }
                AuthoredConnectKind::AllOf(_) | AuthoredConnectKind::AnyOf(_) => {
                    errors.push((
                        c.source,
                        format!(
                            "port `{port}` has a single unnamed site and cannot use `all_of` or \
                             `any_of`: omit `connect` or write `connect(port({port:?}), all_sites = True)`"
                        ),
                    ));
                }
            }
        }
        return errors;
    };

    if sites.is_empty() {
        errors.push((
            input.port_source,
            format!("port `{port}` must declare at least one site in `sites`"),
        ));
        return errors;
    }

    let known: BTreeSet<&str> = sites.iter().map(String::as_str).collect();
    let available_list: String = sites
        .iter()
        .map(|s| format!("{s:?}"))
        .collect::<Vec<_>>()
        .join(", ");

    let mut opt_set: BTreeSet<&str> = BTreeSet::new();
    let mut structural_error = false;
    for opt in optional_sites {
        if !known.contains(opt.as_str()) {
            errors.push((
                input.port_source,
                format!(
                    "port `{port}` `optional_sites` names unknown site {opt:?} (available sites: \
                     {available_list})"
                ),
            ));
            structural_error = true;
        } else {
            opt_set.insert(opt.as_str());
        }
    }
    if !structural_error && opt_set.len() == known.len() {
        errors.push((
            input.port_source,
            format!(
                "port `{port}` marks every site as optional ({available_list}): at least one site \
                 must remain required"
            ),
        ));
        structural_error = true;
    }

    for c in input.connects {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                if !opt_set.is_empty() {
                    errors.push((
                        c.source,
                        format!(
                            "`connect(port({port:?}), all_sites = True)` includes every site and cannot \
                             be combined with `optional_sites` on port `{port}`"
                        ),
                    ));
                    structural_error = true;
                }
                if input.connects.len() > 1 {
                    errors.push((
                        c.source,
                        format!(
                            "`connect(port({port:?}), all_sites = True)` stands alone and cannot be \
                             combined with other `connect` declarations on port `{port}`"
                        ),
                    ));
                    structural_error = true;
                }
            }
            AuthoredConnectKind::AllOf(keys) | AuthoredConnectKind::AnyOf(keys) => {
                let kw = if matches!(c.kind, AuthoredConnectKind::AllOf(_)) {
                    "all_of"
                } else {
                    "any_of"
                };
                if keys.is_empty() {
                    errors.push((
                        c.source,
                        format!(
                            "`connect(port({port:?}), {kw} = [...])` must list at least one site name"
                        ),
                    ));
                    structural_error = true;
                    continue;
                }
                for k in keys {
                    if !known.contains(k.as_str()) {
                        errors.push((
                            c.source,
                            format!(
                                "`connect` on port `{port}` names unknown site {k:?} (available \
                                 sites: {available_list})"
                            ),
                        ));
                        structural_error = true;
                    } else if opt_set.contains(k.as_str()) {
                        errors.push((
                            c.source,
                            format!(
                                "`connect` on port `{port}` names optional site {k:?}: \
                                 `optional_sites` must be disjoint from connection requirements"
                            ),
                        ));
                        structural_error = true;
                    }
                }
            }
        }
    }

    if structural_error {
        return errors;
    }

    // Single named site: allowed with 0 connects (defaults to 1 connection).
    if sites.len() == 1 && input.connects.is_empty() {
        return errors;
    }

    // Multi-site port missing its entire policy.
    if sites.len() > 1 && input.connects.is_empty() {
        let remaining: Vec<&str> = sites
            .iter()
            .map(String::as_str)
            .filter(|s| !opt_set.contains(s))
            .collect();
        let rem_quoted: String = remaining
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let msg = if opt_set.is_empty() {
            format!(
                "multi-site port `{port}` requires at least one `connect` declaration in \
                 `requires_from_parent`: write `connect(port({port:?}), all_sites = True)` if every \
                 site must be fed, or `connect(port({port:?}), any_of = [{rem_quoted}])` if any one \
                 feed suffices"
            )
        } else {
            format!(
                "multi-site port `{port}` requires at least one `connect` declaration in \
                 `requires_from_parent` for its non-optional sites ({rem_quoted}): write \
                 `connect(port({port:?}), all_of = [{rem_quoted}])` (or drop `optional_sites` and use \
                 `all_sites = True`) if every required site must be fed, or \
                 `connect(port({port:?}), any_of = [{rem_quoted}])` if any one required feed suffices"
            )
        };
        errors.push((input.port_source, msg));
        return errors;
    }

    // Coverage check: union of active connects + optional_sites must cover all sites.
    let mut covered: BTreeSet<&str> = opt_set.clone();
    for c in input.connects {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                covered.extend(known.iter().copied());
            }
            AuthoredConnectKind::AllOf(keys) | AuthoredConnectKind::AnyOf(keys) => {
                for k in keys {
                    covered.insert(k.as_str());
                }
            }
        }
    }
    let uncovered: Vec<&str> = sites
        .iter()
        .map(String::as_str)
        .filter(|s| !covered.contains(s))
        .collect();
    if !uncovered.is_empty() {
        let count_words = if uncovered.len() == 1 {
            "one site".to_string()
        } else {
            format!("{} sites", uncovered.len())
        };
        let uncovered_plain = uncovered.join(", ");
        let uncovered_quoted = uncovered
            .iter()
            .map(|s| format!("{s:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        let existing_lines = input
            .connects
            .iter()
            .map(|c| format!("  existing: {}", c.display))
            .collect::<Vec<_>>()
            .join("\n");
        let example = if uncovered.len() == 1 {
            format!("connect(port({port:?}), all_of = [{uncovered_quoted}])")
        } else {
            format!("connect(port({port:?}), any_of = [{uncovered_quoted}])")
        };
        errors.push((
            input.port_source,
            format!(
                "{port} has {count_words} outside its connection requirements: {uncovered_plain}\n\
                 {existing_lines}\n  For a separate feed, add another connect on {port}. Both \
                 lines must hold.\n  Example: {example}\n  Extend the existing any_of only if one \
                 feed can serve the entire port.\n  For extra access that cannot replace a \
                 required feed, use optional_sites."
            ),
        ));
    }

    // Static redundancy check by site name before placement:
    // expand `all_of`/`all_sites` into singletons, keep each `any_of` as one choice.
    let mut choices: Vec<(BTreeSet<&str>, usize)> = Vec::new();
    for (idx, c) in input.connects.iter().enumerate() {
        match &c.kind {
            AuthoredConnectKind::AllSites => {
                for k in sites {
                    choices.push((BTreeSet::from([k.as_str()]), idx));
                }
            }
            AuthoredConnectKind::AllOf(keys) => {
                for k in keys {
                    choices.push((BTreeSet::from([k.as_str()]), idx));
                }
            }
            AuthoredConnectKind::AnyOf(keys) => {
                let set: BTreeSet<&str> = keys.iter().map(String::as_str).collect();
                choices.push((set, idx));
            }
        }
    }
    let fmt_choice = |set: &BTreeSet<&str>| -> String {
        let items: Vec<&str> = set.iter().copied().collect();
        format!("({})", items.join(", "))
    };
    let fmt_src = |c: &AuthoredConnect<S>| -> String {
        if c.location.is_empty() {
            format!("`{}`", c.display)
        } else {
            format!("`{}` ({})", c.display, c.location)
        }
    };
    let mut reported_pairs: BTreeSet<(usize, usize)> = BTreeSet::new();
    for i in 0..choices.len() {
        for j in (i + 1)..choices.len() {
            let (set_i, ci) = &choices[i];
            let (set_j, cj) = &choices[j];
            if set_i == set_j {
                if reported_pairs.insert((*ci, *cj)) {
                    let a = &input.connects[*ci];
                    let b = &input.connects[*cj];
                    errors.push((
                        b.source,
                        format!(
                            "redundant connection requirement on port `{port}`: {} repeats {} \
                             (both require {})",
                            fmt_src(b),
                            fmt_src(a),
                            fmt_choice(set_i)
                        ),
                    ));
                }
            } else if set_i.is_subset(set_j) {
                if reported_pairs.insert((*ci, *cj)) {
                    let stronger = &input.connects[*ci];
                    let weaker = &input.connects[*cj];
                    errors.push((
                        weaker.source,
                        format!(
                            "redundant connection requirement on port `{port}`: {} requiring {} \
                             already satisfies {} requiring {}; use `optional_sites` for extra \
                             access instead",
                            fmt_src(stronger),
                            fmt_choice(set_i),
                            fmt_src(weaker),
                            fmt_choice(set_j)
                        ),
                    ));
                }
            } else if set_j.is_subset(set_i) && reported_pairs.insert((*cj, *ci)) {
                let stronger = &input.connects[*cj];
                let weaker = &input.connects[*ci];
                errors.push((
                    weaker.source,
                    format!(
                        "redundant connection requirement on port `{port}`: {} requiring {} \
                         already satisfies {} requiring {}; use `optional_sites` for extra access \
                         instead",
                        fmt_src(stronger),
                        fmt_choice(set_j),
                        fmt_src(weaker),
                        fmt_choice(set_i)
                    ),
                ));
            }
        }
    }

    errors
}
