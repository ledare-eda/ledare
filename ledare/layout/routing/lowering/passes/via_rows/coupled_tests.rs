// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the couplings add to the objective, against the choices that the
//! groups taken make: at each pick of the alternatives and of the ways, the
//! terms of `coupled_rows` add up to what each merged choice counts less what
//! its base choices do.

use super::*;
use crate::tests::choice;
use exact::Ordered;
use metric::Row;

const WAYS: [Option<&str>; 3] = [Some("x"), Some("y"), None];

/// `choice` of one via of `cuts` with the axis that its wires all run along.
fn along_axis(name: &str, cuts: &[&str], axis: Option<&str>) -> CutChoice {
    CutChoice {
        axis: axis.map(str::to_string),
        line: Some("x".into()),
        ..choice(name, &[name], &WAYS, cuts)
    }
}

/// The group of the alternative `$alt.<private>` of `orbit`, which couples its
/// own choice `private` with `bases`.
fn group(
    orbit: usize,
    private: &CutChoice,
    bases: &[&CutChoice],
    axis: Option<&str>,
) -> CoupledGroup {
    let choices = bases.iter().copied().chain([private]);
    let members: Vec<_> = choices.flat_map(|c| c.members.clone()).collect();
    CoupledGroup {
        orbit,
        guard: format!("$alt.{}", private.name),
        priv_choice: Some(private.name.clone()),
        base_choices: bases.iter().map(|b| b.name.clone()).collect(),
        combined: CutChoice {
            members,
            ..along_axis(&bases[0].name, &["via1", "via2"], axis)
        },
    }
}

/// Whether `r` holds at `point`, None where it reads a variable that `point`
/// hasn't.
fn holds(r: &Row, point: &HashMap<String, i64>) -> Option<bool> {
    if let Some((guard, _)) = &r.enforcement
        && *point.get(guard)? == 0
    {
        return Some(true);
    }
    let mut sum = 0;
    for (n, k) in &r.terms {
        sum += k * point.get(n)?;
    }
    Some(sum >= r.lower && r.upper.is_none_or(|upper| sum <= upper))
}

/// `coupled_rows` of `groups` at every pick of at most one alternative of each
/// orbit and of a way of each of `bases` that its rows let be, against each
/// merged choice's levels; how many picks there are.
fn counted(bases: &[&CutChoice], privates: &[&CutChoice], groups: &[CoupledGroup]) -> usize {
    let choices: Vec<CutChoice> = bases.iter().chain(privates).map(|c| (*c).clone()).collect();
    let mut st = Choosing::default();
    for c in &choices {
        let mut kept = crate::Kept::new();
        for k in 0..c.options.len() {
            kept.insert(k, (format!("$binary.cuts.{}.{k}", c.name), Vec::new()));
        }
        st.out.insert(c.name.clone(), kept);
    }
    let mut of_private = Ordered::new();
    for g in groups {
        let private = g.priv_choice.clone().expect("its own choice");
        of_private.insert(private, g.guard.clone());
    }
    let guards = Guards {
        choices: Some(&of_private),
        coupled: groups,
        ..Default::default()
    };
    coupled_rows(&choices, &guards, &mut st).expect("the couplings");
    let mut via_order: HashMap<&str, usize> = HashMap::new();
    for (v, _) in choices.iter().flat_map(|c| &c.members) {
        let next = via_order.len();
        via_order.insert(v, next);
    }

    let orbits: BTreeSet<usize> = groups.iter().map(|g| g.orbit).collect();
    let taken: Vec<Vec<Option<&CoupledGroup>>> = orbits
        .iter()
        .map(|o| {
            let of = groups.iter().filter(|g| g.orbit == *o);
            [None].into_iter().chain(of.map(Some)).collect()
        })
        .collect();
    let ways: Vec<Vec<usize>> = bases.iter().map(|_| (0..WAYS.len()).collect()).collect();
    let mut picks = 0;
    for taken in product(&taken) {
        let taken: Vec<&CoupledGroup> = taken.into_iter().flatten().collect();
        'ways: for ways in product(&ways) {
            let mut point: HashMap<String, i64> = HashMap::new();
            for (b, way) in bases.iter().zip(&ways) {
                for k in 0..WAYS.len() {
                    let binary = format!("$binary.cuts.{}.{k}", b.name);
                    point.insert(binary, i64::from(k == *way));
                }
            }
            for g in groups {
                let on = taken.iter().any(|t| t.guard == g.guard);
                point.insert(g.guard.clone(), i64::from(on));
                // Its own choice's way is the first of its bases'.
                let first = bases.iter().position(|b| b.name == g.base_choices[0]);
                let way = ways[first.expect("a base choice")];
                let private = g.priv_choice.as_deref().expect("its own choice");
                for k in 0..WAYS.len() {
                    let binary = format!("$binary.cuts.{private}.{k}");
                    point.insert(binary, i64::from(on && k == way));
                }
            }
            for z in &st.binaries {
                // Its rows leave each binary of the couplings' own one value.
                let of_z = |r: &&Row| r.terms.iter().any(|(n, _)| n == z);
                let fits: Vec<i64> = [0, 1]
                    .into_iter()
                    .filter(|v| {
                        point.insert(z.clone(), *v);
                        let mut rows = st.rows.iter().filter(of_z);
                        rows.all(|r| holds(r, &point).unwrap_or(true))
                    })
                    .collect();
                assert_eq!(fits.len(), 1, "{z} at {point:?}");
                point.insert(z.clone(), fits[0]);
            }
            for r in &st.rows {
                // Two bases of a group taken at two ways.
                if holds(r, &point) == Some(false) {
                    continue 'ways;
                }
            }
            picks += 1;
            let mut expected = RoomLevels::default();
            for together in components(&taken) {
                let merged = merge_coupled_component(&together, &via_order);
                let first = bases
                    .iter()
                    .position(|b| merged.members.iter().any(|(v, _)| *v == b.name));
                let way = ways[first.expect("a base choice")];
                let mut add = |c: &CutChoice, sign: i64| {
                    let levels = option_levels(c, way);
                    expected.singles += sign * levels.singles;
                    expected.line_ends += sign * levels.line_ends.unwrap_or(0);
                    expected.not_preferred += sign * i64::from(levels.not_preferred);
                };
                add(&merged, 1);
                for b in bases {
                    if merged.members.iter().any(|(v, _)| *v == b.name) {
                        add(b, -1);
                    }
                }
            }
            let sum = |terms: &Ordered<String, i64>| -> i64 {
                terms.iter().map(|(n, k)| k * point[n]).sum()
            };
            let found = RoomLevels {
                singles: sum(&st.singles),
                line_ends: sum(&st.lines),
                not_preferred: sum(&st.preference),
            };
            assert_eq!(found, expected, "at {point:?}");
        }
    }
    picks
}

#[test]
fn the_couplings_count_what_the_groups_taken_make_together() {
    let b = along_axis("b", &["via1", "via2"], Some("x"));
    let c = along_axis("c", &["via1"], None);
    let own: Vec<CutChoice> = (0..5)
        .map(|i| {
            let cuts: &[&str] = if i % 2 == 0 {
                &["via1"]
            } else {
                &["via1", "via2"]
            };
            along_axis(&format!("p{i}"), cuts, None)
        })
        .collect();
    let privates: Vec<&CutChoice> = own.iter().collect();
    // Every group on the base choice b alone, whose deltas are counted once
    // for all: three orbits of 2, 2 and 1 alternatives, whose wires run along
    // x, along y or both ways. 3 x 3 x 2 picks of the alternatives, at each
    // of b's three ways.
    let shared: Vec<CoupledGroup> = [
        (0, Some("x")),
        (0, Some("y")),
        (1, Some("x")),
        (1, None),
        (2, Some("x")),
    ]
    .into_iter()
    .zip(&privates)
    .map(|((orbit, axis), p)| group(orbit, p, &[&b], axis))
    .collect();
    assert_eq!(counted(&[&b], &privates, &shared), 3 * 3 * 2 * 3);
    // One group on b and c, which it holds at one way, so that the deltas are
    // counted state by state: of 9 ways of the two, the 3 alike where it is
    // taken.
    let apart = [
        group(0, privates[0], &[&b], Some("x")),
        group(1, privates[1], &[&b, &c], Some("x")),
        group(1, privates[2], &[&c], None),
    ];
    assert_eq!(counted(&[&b, &c], &privates[..3], &apart), 2 * (9 + 3 + 9));
}
