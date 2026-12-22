// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The choices of vias' cuts that a site's alternative couples where it is
//! taken (`CoupledGroup`), as rows of the solve (`coupled_rows`): their cuts
//! run one way there, and the objective counts what the choice that they
//! make together counts, in place of the base choices' own. The projection
//! merges the groups taken into that choice the same way
//! (`merge_coupled_component`).

use std::collections::{BTreeMap, BTreeSet, HashMap};

use results::{CutChoice, Way, way};

use crate::{
    Choosing, Error, Guards, RoomLevels, add_term, along, free_key, guarded, is_single_exempt,
    option_levels, product, row,
};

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

/// The most states of the orbits of one component (`states_charged`).
const MAX_COUPLED_STATES: usize = 256;

/// What a row of the couplings says: why it holds, and the vias that it is
/// about.
struct Words {
    why: String,
    names: Vec<String>,
}

impl Words {
    /// `what` of the vias of `choice`.
    fn of(choice: &CutChoice, what: &str) -> Words {
        Words {
            why: format!("{}: {what}", choice.name),
            names: choice.members.iter().map(|(v, _)| v.clone()).collect(),
        }
    }
}

/// Where the solve takes one way of a choice's cuts: where a binary is 1, the
/// way's own, or its guard's of a choice that keeps that way alone; or always,
/// of such a choice that no guard holds.
#[derive(Clone)]
enum Taken {
    Where(String),
    Always,
}

/// What the groups of a component have in common (`Coupling::shared`).
struct Shared<'a> {
    bases: Vec<&'a str>,
    line: &'a Option<String>,
    /// The cuts of the base choices' vias.
    cuts: i64,
    /// Whether the statements of single cuts accept every connection by one
    /// cut that the merged choices make.
    exempt: bool,
}

/// One state of an orbit (`Coupling::orbit_states`): the binary of the
/// alternative that it takes, if any that couples; and the binary that is 1
/// in it.
type OrbitState = (Option<String>, String);

/// The cuts of `choice`'s vias.
fn cuts_of(choice: &CutChoice) -> i64 {
    choice
        .members
        .iter()
        .map(|(_, cuts)| i64::try_from(cuts.len()).expect("a count"))
        .sum()
}

/// `groups` in connected components by shared `base_choices`, each in the
/// order given.
fn components<'a>(groups: &[&'a CoupledGroup]) -> Vec<Vec<&'a CoupledGroup>> {
    let mut seen = vec![false; groups.len()];
    let mut found = Vec::new();
    for start in 0..groups.len() {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![start];
        let mut members = Vec::new();
        while let Some(u) = stack.pop() {
            members.push(u);
            for v in 0..groups.len() {
                let bases = &groups[v].base_choices;
                if !seen[v] && groups[u].base_choices.iter().any(|b| bases.contains(b)) {
                    seen[v] = true;
                    stack.push(v);
                }
            }
        }
        members.sort_unstable();
        found.push(members.into_iter().map(|i| groups[i]).collect());
    }
    found
}

/// Conditional cut-way coupling and exact objective deltas for mixed
/// base/private and base-merge cut groups (`coupled_rows`).
///
/// 1. Cut-way equality constraints per `CoupledGroup` (transitive across
///    overlapping groups).
/// 2. Objective deltas partitioned into connected components by shared
///    `base_choices`: single-orbit components are mutually exclusive, while
///    multi-orbit components use exact active-state indicators so shared
///    base choices are never subtracted twice.
pub(super) fn coupled_rows(
    choices: &[CutChoice],
    guards: &Guards<'_>,
    st: &mut Choosing,
) -> Result<(), Error> {
    let mut coupling = Coupling::of(choices, guards, st);
    for group in guards.coupled {
        coupling.ways_alike(group)?;
    }
    let groups: Vec<&CoupledGroup> = guards.coupled.iter().collect();
    for component in components(&groups) {
        coupling.component_charged(&component)?;
    }
    Ok(())
}

/// The couplings as `coupled_rows` states them, in `st`.
struct Coupling<'a> {
    guards: &'a Guards<'a>,
    choices: HashMap<&'a str, &'a CutChoice>,
    /// Each via's place in the order in which the choices first name it.
    via_order: HashMap<&'a str, usize>,
    st: &'a mut Choosing,
    /// How many binaries it has made, by which the next is named.
    made: usize,
    /// The binary made for each two that `both` was asked of.
    both: HashMap<(String, String), String>,
}

impl<'a> Coupling<'a> {
    fn of(choices: &'a [CutChoice], guards: &'a Guards<'a>, st: &'a mut Choosing) -> Coupling<'a> {
        let mut via_order: HashMap<&str, usize> = HashMap::new();
        for (v, _) in choices.iter().flat_map(|c| &c.members) {
            let next = via_order.len();
            via_order.entry(v.as_str()).or_insert(next);
        }
        Coupling {
            guards,
            choices: choices.iter().map(|c| (c.name.as_str(), c)).collect(),
            via_order,
            st,
            made: 0,
            both: HashMap::new(),
        }
    }

    // The rows and the binaries that the couplings are stated with.

    /// `terms`' sum at least `lower`, and at most `upper` if it is given, held
    /// where `guard` is 1, or always.
    fn held(
        &mut self,
        terms: Vec<(String, i128)>,
        (lower, upper): (i128, Option<i128>),
        guard: Option<&str>,
        words: &Words,
    ) -> Result<(), Error> {
        let made = row(terms, lower, upper, &words.why, &words.names)?;
        self.st.rows.push(guarded(made, guard));
        Ok(())
    }

    /// `binary` held at `value` where `guard` is 1, or always.
    fn fixed(
        &mut self,
        binary: &str,
        value: i128,
        guard: Option<&str>,
        words: &Words,
    ) -> Result<(), Error> {
        let terms = vec![(binary.to_string(), 1)];
        self.held(terms, (value, Some(value)), guard, words)
    }

    /// A binary of the couplings' own.
    fn binary(&mut self) -> String {
        let z = format!("$binary.coupled.{}", self.made);
        self.made += 1;
        self.st.binaries.push(z.clone());
        z
    }

    /// The binary that is 1 exactly where each of `lits` is.
    fn all_of(&mut self, lits: &[String], words: &Words) -> Result<String, Error> {
        if let [one] = lits {
            return Ok(one.clone());
        }
        let z = self.binary();
        for lit in lits {
            let terms = vec![(lit.clone(), 1), (z.clone(), -1)];
            self.held(terms, (0, None), None, words)?;
        }
        let mut terms: Vec<(String, i128)> = vec![(z.clone(), 1)];
        terms.extend(lits.iter().map(|lit| (lit.clone(), -1)));
        let k = i128::try_from(lits.len()).expect("a count");
        self.held(terms, (1 - k, None), None, words)?;
        self.st.determined.push((lits.to_vec(), vec![z.clone()]));
        Ok(z)
    }

    /// The binary that is 1 exactly where some of `lits` is, None of none.
    fn any_of(&mut self, lits: &[String], words: &Words) -> Result<Option<String>, Error> {
        if let [] | [_] = lits {
            return Ok(lits.first().cloned());
        }
        let z = self.binary();
        for lit in lits {
            let terms = vec![(z.clone(), 1), (lit.clone(), -1)];
            self.held(terms, (0, None), None, words)?;
        }
        let mut terms: Vec<(String, i128)> = lits.iter().map(|lit| (lit.clone(), 1)).collect();
        terms.push((z.clone(), -1));
        self.held(terms, (0, None), None, words)?;
        self.st.determined.push((lits.to_vec(), vec![z.clone()]));
        Ok(Some(z))
    }

    /// The binary that is 1 exactly where `a` and `b` both are, one for each
    /// two.
    fn both(&mut self, a: &str, b: &str, words: &Words) -> Result<String, Error> {
        if a == b {
            return Ok(a.to_string());
        }
        let (first, second) = if a <= b { (a, b) } else { (b, a) };
        let key = (first.to_string(), second.to_string());
        if let Some(existing) = self.both.get(&key) {
            return Ok(existing.clone());
        }
        let z = self.all_of(&[a.to_string(), b.to_string()], words)?;
        self.both.insert(key, z.clone());
        Ok(z)
    }

    /// The binary that is 1 exactly where `lit` is and the way is `taken`.
    fn and_taken(&mut self, lit: &str, taken: &Taken, words: &Words) -> Result<String, Error> {
        match taken {
            Taken::Always => Ok(lit.to_string()),
            Taken::Where(binary) => self.both(lit, binary, words),
        }
    }

    /// Where the solve takes the way `w` of the choice `name`; None where it
    /// never does.
    fn taken(&self, name: &str, w: Way) -> Option<Taken> {
        let c = self.choices.get(name)?;
        let options = self.st.out.get(name)?;
        let (_, (binary, _)) = options.iter().find(|(k, _)| way(&c.options[**k]) == w)?;
        Some(if options.len() > 1 {
            Taken::Where(binary.clone())
        } else {
            match self.guards.choice(name) {
                Some(g) => Taken::Where(g.to_string()),
                None => Taken::Always,
            }
        })
    }

    /// The binary that is 1 exactly where the solve takes the way `w` of
    /// `private`, a site's alternative's choice; None where there is none.
    fn private_taken(&self, private: &str, w: Way) -> Option<String> {
        match self.taken(private, w)? {
            Taken::Where(binary) => Some(binary),
            Taken::Always => None,
        }
    }

    // 1. The choices of a group at one way.

    /// `group`'s choices at one way of their cuts where its alternative is
    /// taken.
    fn ways_alike(&mut self, group: &CoupledGroup) -> Result<(), Error> {
        let words = Words::of(&group.combined, "coupled cuts of site alternative");
        if let Some(private) = &group.priv_choice {
            for base in &group.base_choices {
                for w in Way::ALL {
                    self.base_follows(private, base, w, &words)?;
                }
            }
            return Ok(());
        }
        let Some((first, others)) = group.base_choices.split_first() else {
            return Ok(());
        };
        let options = &group.combined.options;
        for w in Way::ALL {
            let first = self.taken(first, w);
            if !options.iter().any(|o| way(o) == w) {
                self.never(first, &group.guard, &words)?;
                continue;
            }
            for other in others {
                let other = self.taken(other, w);
                self.alike(first.clone(), other, &group.guard, &words)?;
            }
        }
        Ok(())
    }

    /// The way `w` of `base` taken where it is of `private`.
    fn base_follows(
        &mut self,
        private: &str,
        base: &str,
        w: Way,
        words: &Words,
    ) -> Result<(), Error> {
        let guards = self.guards;
        let guard = guards.choice(base);
        match (self.taken(private, w), self.taken(base, w)) {
            (Some(Taken::Where(a)), None) => self.fixed(&a, 0, guard, words),
            (Some(Taken::Where(a)), Some(Taken::Where(b))) if a != b => {
                self.held(vec![(b, 1), (a, -1)], (0, None), guard, words)
            }
            _ => Ok(()),
        }
    }

    /// The way that is `taken` not taken where `guard` is 1, or `guard` at 0
    /// where it always is.
    fn never(&mut self, taken: Option<Taken>, guard: &str, words: &Words) -> Result<(), Error> {
        match taken {
            None => Ok(()),
            Some(Taken::Always) => self.fixed(guard, 0, None, words),
            Some(Taken::Where(b)) => self.fixed(&b, 0, Some(guard), words),
        }
    }

    /// One way of two choices, taken where `a` and `b` say, taken of both or
    /// of neither where `guard` is 1.
    fn alike(
        &mut self,
        a: Option<Taken>,
        b: Option<Taken>,
        guard: &str,
        words: &Words,
    ) -> Result<(), Error> {
        match (a, b) {
            (None, other) | (other, None) => self.never(other, guard, words),
            (Some(Taken::Always), Some(Taken::Always)) => Ok(()),
            (Some(Taken::Where(b)), Some(Taken::Always))
            | (Some(Taken::Always), Some(Taken::Where(b))) => self.fixed(&b, 1, Some(guard), words),
            (Some(Taken::Where(a)), Some(Taken::Where(b))) => {
                if a == b {
                    return Ok(());
                }
                self.held(vec![(a, 1), (b, -1)], (0, Some(0)), Some(guard), words)
            }
        }
    }

    // 2. What the groups' merged choices count of the objective's levels in
    // place of the base choices.

    /// `levels` counted where `binary` is 1.
    fn charged(&mut self, binary: &str, levels: RoomLevels) {
        add_term(&mut self.st.singles, binary, levels.singles);
        add_term(&mut self.st.lines, binary, levels.line_ends);
        add_term(&mut self.st.preference, binary, levels.not_preferred);
    }

    /// What `bases` count of the levels at the way `w`, summed over the
    /// choices that have it: the connections by one cut but those accepted,
    /// and the line ends. A room other than the preferred is counted once for
    /// all the choices of one group of vias (`free_key`), however many they
    /// are.
    fn base_levels(&self, bases: &[&str], w: Way) -> RoomLevels {
        let mut found = RoomLevels::default();
        let mut not_preferred: BTreeSet<&str> = BTreeSet::new();
        for base in bases {
            let Some(c) = self.choices.get(base) else {
                continue;
            };
            let Some(k) = c.options.iter().position(|o| way(o) == w) else {
                continue;
            };
            let levels = option_levels(c, k);
            if !is_single_exempt(c, self.guards.single) {
                found.singles += levels.singles;
            }
            found.line_ends += levels.line_ends.unwrap_or(0);
            if levels.not_preferred {
                not_preferred.insert(free_key(c));
            }
        }
        found.not_preferred = i64::try_from(not_preferred.len()).expect("a count");
        found
    }

    /// By how much `merged` at the way `w` counts more of the levels than
    /// `bases` at it, None where by nothing or where it hasn't the way.
    fn delta(&self, merged: &CutChoice, bases: &[&str], w: Way) -> Option<RoomLevels> {
        let k = merged.options.iter().position(|o| way(o) == w)?;
        let levels = option_levels(merged, k);
        let singles = if is_single_exempt(merged, self.guards.single) {
            0
        } else {
            levels.singles
        };
        let base = self.base_levels(bases, w);
        let delta = RoomLevels {
            singles: singles - base.singles,
            line_ends: levels.line_ends.unwrap_or(0) - base.line_ends,
            not_preferred: i64::from(levels.not_preferred) - base.not_preferred,
        };
        (delta != RoomLevels::default()).then_some(delta)
    }

    /// Each way of `merged` counted in place of `bases`' (`delta`): where the
    /// solve takes it of `private`, or, where there is none, where `lit` is 1
    /// and the solve takes it of the first of `bases`, which the rest follow.
    fn ways_charged(
        &mut self,
        merged: &CutChoice,
        bases: &[&str],
        private: Option<&str>,
        lit: &str,
        words: &Words,
    ) -> Result<(), Error> {
        for option in &merged.options {
            let w = way(option);
            let Some(delta) = self.delta(merged, bases, w) else {
                continue;
            };
            let binary = match (private, bases.first()) {
                (Some(private), _) => self.private_taken(private, w),
                (None, Some(base)) => match self.taken(base, w) {
                    Some(taken) => Some(self.and_taken(lit, &taken, words)?),
                    None => None,
                },
                (None, None) => None,
            };
            if let Some(binary) = binary {
                self.charged(&binary, delta);
            }
        }
        Ok(())
    }

    /// The objective's deltas of one component of the groups (`components`).
    fn component_charged(&mut self, groups: &[&CoupledGroup]) -> Result<(), Error> {
        let orbits: BTreeSet<usize> = groups.iter().map(|g| g.orbit).collect();
        if orbits.len() <= 1 {
            for g in groups {
                let words = Words::of(&g.combined, "coupled cuts of site alternative");
                let bases: Vec<&str> = g.base_choices.iter().map(String::as_str).collect();
                self.ways_charged(
                    &g.combined,
                    &bases,
                    g.priv_choice.as_deref(),
                    &g.guard,
                    &words,
                )?;
            }
            return Ok(());
        }
        let vias = groups.iter().flat_map(|g| &g.combined.members);
        let names: BTreeSet<String> = vias.map(|(v, _)| v.clone()).collect();
        let words = Words {
            names: names.into_iter().collect(),
            ..Words::of(&groups[0].combined, "coupled cuts across orbits")
        };
        match self.shared(groups) {
            Some(shared) => self.shared_charged(groups, &shared, &words),
            None => self.states_charged(groups, &orbits, &words),
        }
    }

    /// `group`'s base choices, each once, in the order of their vias.
    fn canonical_bases<'g>(&self, group: &'g CoupledGroup) -> Vec<&'g str> {
        let bases: BTreeSet<&str> = group.base_choices.iter().map(String::as_str).collect();
        let mut bases: Vec<&str> = bases.into_iter().collect();
        bases.sort_by_key(|b| self.via_order.get(*b).copied().unwrap_or(usize::MAX));
        bases
    }

    /// The cuts of `group`'s private choice, none where it has none.
    fn private_cuts(&self, group: &CoupledGroup) -> i64 {
        let private = group.priv_choice.as_deref();
        private
            .and_then(|p| self.choices.get(p))
            .map_or(0, |c| cuts_of(c))
    }

    /// What `groups`, of several orbits, have in common where
    /// `shared_charged` can count them: when every `CoupledGroup` couples
    /// the exact same set of base choices, agrees on `combined.line`, has
    /// distinct guards, clean private cut counts, and uniform single-cut
    /// exemption (covers all single-base-choice groups and all collector-
    /// track `access.envelope` groups with arbitrarily many orbits, avoiding
    /// any exponential Cartesian product). None else.
    fn shared<'g>(&self, groups: &[&'g CoupledGroup]) -> Option<Shared<'g>> {
        let bases = self.canonical_bases(groups[0]);
        let line = &groups[0].combined.line;
        let mut via_cuts: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        let base_choices = bases.iter().filter_map(|b| self.choices.get(b));
        for (v, cuts) in base_choices.flat_map(|c| &c.members) {
            let found = via_cuts.entry(v.as_str()).or_default();
            found.extend(cuts.iter().map(String::as_str));
        }
        let cuts: i64 = via_cuts
            .values()
            .map(|cuts| i64::try_from(cuts.len()).expect("a count"))
            .sum();
        let alike = groups.iter().all(|g| {
            self.canonical_bases(g) == bases
                && g.combined.line == *line
                && cuts_of(&g.combined) == cuts + self.private_cuts(g)
        });
        let guards: BTreeSet<&str> = groups.iter().map(|g| g.guard.as_str()).collect();
        let single = self.guards.single;
        let base_exempt = bases.iter().any(|b| {
            let base = self.choices.get(b);
            base.is_some_and(|c| is_single_exempt(c, single))
        });
        let exempt = groups
            .iter()
            .filter(|g| is_single_exempt(&g.combined, single))
            .count();
        let all_exempt = base_exempt || exempt == groups.len();
        let found = !bases.is_empty()
            && alike
            && guards.len() == groups.len()
            && (all_exempt || exempt == 0);
        found.then_some(Shared {
            bases,
            line,
            cuts,
            exempt: all_exempt,
        })
    }

    /// Linear O(|groups|) encoding of the deltas of `groups`, which have
    /// `shared` in common: what the merged choice of any of them counts more
    /// than the base choices, once where any is taken, and each one's private
    /// cuts on its own.
    fn shared_charged(
        &mut self,
        groups: &[&CoupledGroup],
        shared: &Shared<'_>,
        words: &Words,
    ) -> Result<(), Error> {
        let guards_of = |but: Option<&str>| -> Vec<String> {
            let others = groups
                .iter()
                .filter(|g| but.is_none() || g.combined.axis.as_deref() != but);
            others.map(|g| g.guard.clone()).collect()
        };
        let Some(any) = self.any_of(&guards_of(None), words)? else {
            return Ok(());
        };
        let mut axes: Vec<(Way, Option<String>)> = Vec::new();
        for (along, axis) in [(Way::X, "x"), (Way::Y, "y")] {
            if groups
                .iter()
                .any(|g| g.combined.axis.as_deref() == Some(axis))
            {
                axes.push((along, self.any_of(&guards_of(Some(axis)), words)?));
            }
        }
        for w in Way::ALL {
            if groups
                .iter()
                .any(|g| g.combined.options.iter().any(|o| way(o) == w))
            {
                self.shared_way_charged(groups, shared, (&any, &axes), w, words)?;
            }
        }
        Ok(())
    }

    /// `shared_charged` at the way `w`: `any` is 1 where any of `groups` is
    /// taken, and `axes` are the axes that some of them prefer, each with the
    /// binary that is 1 where one that doesn't is taken. A merged choice whose
    /// wires run both ways prefers none, so a way off an axis counts only
    /// where every group taken prefers that axis.
    fn shared_way_charged(
        &mut self,
        groups: &[&CoupledGroup],
        shared: &Shared<'_>,
        (any, axes): (&str, &[(Way, Option<String>)]),
        w: Way,
        words: &Words,
    ) -> Result<(), Error> {
        let Some(taken) = self.taken(shared.bases[0], w) else {
            return Ok(());
        };
        let singles = w == Way::One && !shared.exempt;
        let line_ends = along(shared.line).is_some_and(|line| w != Way::One && w != line);
        // `cuts` cuts at the way `w`.
        let levels = |cuts: i64| RoomLevels {
            singles: if singles { cuts } else { 0 },
            line_ends: if line_ends { cuts } else { 0 },
            not_preferred: 0,
        };
        let base = self.base_levels(&shared.bases, w);
        let mut delta = levels(shared.cuts);
        if w == Way::One {
            delta.singles -= base.singles;
        }
        delta.line_ends -= base.line_ends;
        delta.not_preferred -= base.not_preferred;
        let mut others: Vec<&str> = Vec::new();
        for (axis, other) in axes {
            if w != *axis {
                delta.not_preferred += 1;
                others.extend(other.as_deref());
            }
        }
        if delta != RoomLevels::default() {
            let binary = self.and_taken(any, &taken, words)?;
            self.charged(&binary, delta);
        }
        for other in others {
            let binary = self.and_taken(other, &taken, words)?;
            let less = RoomLevels {
                not_preferred: -1,
                ..Default::default()
            };
            self.charged(&binary, less);
        }
        for g in groups {
            let private = g.priv_choice.as_deref();
            if let Some(binary) = private.and_then(|p| self.private_taken(p, w)) {
                self.charged(&binary, levels(self.private_cuts(g)));
            }
        }
        Ok(())
    }

    /// General heterogeneous multi-orbit fallback: the deltas of `groups`, of
    /// `orbits`, in each state of the orbits.
    fn states_charged(
        &mut self,
        groups: &[&CoupledGroup],
        orbits: &BTreeSet<usize>,
        words: &Words,
    ) -> Result<(), Error> {
        let mut options: Vec<Vec<OrbitState>> = Vec::with_capacity(orbits.len());
        for &orbit in orbits {
            options.push(self.orbit_states(groups, orbit, words)?);
        }
        // Bound the product size before allocation.
        let count: usize = options
            .iter()
            .try_fold(1usize, |acc, o| acc.checked_mul(o.len()))
            .unwrap_or(usize::MAX);
        if count > MAX_COUPLED_STATES {
            return Err(Error::Layout(format!(
                "{}: too many heterogeneous coupled orbit states ({count}) across {} orbits",
                words.why,
                orbits.len()
            )));
        }
        for state in product(&options) {
            let active: BTreeSet<&str> = state.iter().filter_map(|(g, _)| g.as_deref()).collect();
            if active.is_empty() {
                continue;
            }
            let lits: Vec<String> = state.iter().map(|(_, lit)| lit.clone()).collect();
            let lit = self.all_of(&lits, words)?;
            let taken: Vec<&CoupledGroup> = groups
                .iter()
                .copied()
                .filter(|g| active.contains(g.guard.as_str()))
                .collect();
            for together in components(&taken) {
                let merged = merge_coupled_component(&together, &self.via_order);
                let mut bases: Vec<&str> = Vec::new();
                for base in together.iter().flat_map(|g| &g.base_choices) {
                    if !bases.contains(&base.as_str()) {
                        bases.push(base);
                    }
                }
                let words = Words::of(&merged, "coupled cuts across orbits");
                self.ways_charged(&merged, &bases, None, &lit, &words)?;
            }
        }
        Ok(())
    }

    /// The states of `orbit`: each of its alternatives that couples some of
    /// `groups` taken, and none of them, omitting that whenever every live
    /// alternative of the orbit is one.
    fn orbit_states(
        &mut self,
        groups: &[&CoupledGroup],
        orbit: usize,
        words: &Words,
    ) -> Result<Vec<OrbitState>, Error> {
        let mut guards: Vec<String> = Vec::new();
        for g in groups {
            if g.orbit == orbit && !guards.contains(&g.guard) {
                guards.push(g.guard.clone());
            }
        }
        let live = self.guards.orbit_live.and_then(|live| live.get(&orbit));
        let mut states: Vec<OrbitState> = Vec::new();
        if live.is_none_or(|&live| guards.len() < live) {
            let none = self.binary();
            let mut terms: Vec<(String, i128)> = vec![(none.clone(), 1)];
            terms.extend(guards.iter().map(|g| (g.clone(), 1)));
            self.held(terms, (1, Some(1)), None, words)?;
            self.st
                .determined
                .push((guards.clone(), vec![none.clone()]));
            states.push((None, none));
        }
        states.extend(guards.into_iter().map(|g| (Some(g.clone()), g)));
        Ok(states)
    }
}

#[cfg(test)]
#[path = "coupled_tests.rs"]
mod tests;
