// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the redundant cuts' findings ask of the layouts' statements of
//! single cuts, decided once for every finding of a report (`advise`): for
//! each source layout, the cell that every placement of it places, each net
//! with its mirror image under the schematic's symmetry, and every statement
//! of single cuts that the layout's drawings record on those nets
//! (decisions/signoff.md, "The redundant cuts hold every connection to two
//! cuts ...").
//!
//! A statement of a net whole reaches one drawing of a stick diagram, the
//! layout's own or a subcell's, and every drawing of a procedural layout,
//! whose parameters state a net whole in each (procedural/plan.rs,
//! `own_statements`). Where any single cut that no via drew stands on a net
//! there, on any cut layer and at any placement, the net is stated whole
//! there, and so is its mirror image, as `Layout.state` refuses a net whole
//! whose image keeps two cuts or is stated by its vias; a net whose image is
//! stated whole already is stated whole too, rather than by its vias. Such a
//! statement covers the nets' vias, which then state nothing of their own:
//! each statement that names one is edited, a stick diagram's join's
//! `cuts = "one"` dropped, a procedural layout's parameters' entry taken out
//! of every net that the reach states whole and their vias, reckoned against
//! them all at once, and dropped where it names no via then, as
//! `single_cuts` refuses a net stated both whole and at its vias. Every
//! other via that drew a single cut is stated alone, each via of a source
//! layout in one edit across every finding: at its join, or by its entry in
//! the parameters' `at`, its drawing's path, `/` and its name. What can't be
//! decided so, a statement's via whose net the cell records no cut of, is a
//! note of the conflict and its rule, which prescribes nothing. What the
//! cell doesn't record, statements of two cuts, a diagram's symmetry
//! statements, mirror images of vias and `cuts` that a join inherits, the
//! judge states as rules beside these edits (answers_reading.rs,
//! `unstated_advice`), and the layout's own checks hold.

use std::collections::{BTreeMap, BTreeSet};

use crate::{Finding, Via};

/// A source layout, the cell that each of its placements places: whether a
/// procedural layout drew it (cell.proto's `Geometry.procedural`), each net
/// of it whose mirror image under the schematic's symmetry is another net,
/// with that image, and its drawings' statements of single cuts as the cell
/// records them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Source {
    pub procedural: bool,
    pub images: BTreeMap<String, String>,
    pub statements: Vec<Recorded>,
}

/// A drawing's statement of single cuts as the cell records it
/// (`Geometry.single_cuts`, `SubcellScope.single_cuts`): the drawing, a
/// subcell's path or "" for the layout's own, its nets, its reason, and the
/// vias that it names (`at`), each with its net where the drawing records
/// its cut (`named_cuts`), None where it doesn't; and of those, the rows'
/// heads that it names by their pins, whose cuts the drawing records as a
/// head's (`NamedCut.head`). A procedural layout's drawing records each
/// parameters' entry that names a via of its own with the entry's nets
/// whole and its own vias alone, by their names there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Recorded {
    pub subcell: String,
    pub nets: Vec<String>,
    pub why: String,
    pub at: Vec<(String, Option<String>)>,
    pub heads: Vec<String>,
}

/// An edit of a source layout's statements that the findings ask for
/// (report.proto's `CutEdit`), of the layout's cell, the drawing that it
/// states, a stick diagram's subcell's path, "" of the layout's own and of
/// a procedural layout's parameters, which state every drawing, and
/// whether a procedural layout drew it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Whole(Whole),
    Alone(Alone),
    Conflict(Conflict),
}

/// Nets to state whole (`WholeNets`): the nets, sorted; of them, those
/// stated as their mirror images' images, each with its image, which a cut
/// that no via drew asks for, or which is stated whole already; the items
/// of the findings whose cuts that no via drew ask for it; of a stick
/// diagram, the vias of those nets whose joins' `cuts = "one"` it drops,
/// and the heads of those nets, by their pins, whose gate joins'
/// `head_cuts = "one"` it drops; of a procedural layout, its parameters'
/// entries that name vias or heads of those nets, each with what to take
/// out of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Whole {
    pub cell: String,
    pub subcell: String,
    pub procedural: bool,
    pub nets: Vec<String>,
    pub mirrored: Vec<(String, String)>,
    pub items: Vec<String>,
    pub dropped: Vec<String>,
    pub dropped_heads: Vec<String>,
    pub entries: Vec<EntryEdit>,
}

/// A procedural layout's parameters' entry that names vias of nets stated
/// whole (`EntryEdit`), as the drawings' records give it back: its nets,
/// sorted, its reason, its `at` entries, sorted, each a subcell's path, `/`
/// and the via's name, or the name alone of the layout's own drawing; and
/// what to take out of each entry of those nets and that reason, the nets
/// stated whole and their vias, an entry that names no via then dropped.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryEdit {
    pub nets: Vec<String>,
    pub why: String,
    pub at: Vec<String>,
    pub remove_nets: Vec<String>,
    pub remove_at: Vec<String>,
}

/// A finding's vias to state alone (`AloneVias`), each by its own drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Alone {
    pub cell: String,
    pub subcell: String,
    pub procedural: bool,
    pub vias: Vec<Via>,
}

/// What the advice can't decide (`CutConflict`): the nets, and the
/// conflict and its rule in words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conflict {
    pub cell: String,
    pub subcell: String,
    pub procedural: bool,
    pub nets: Vec<String>,
    pub words: String,
}

/// Where a statement of a net whole reaches: the source layout's cell, and
/// a stick diagram's drawing, "" of a procedural layout's, which reaches
/// all of its drawings.
type Reach = (String, String);

/// A via that a statement names, by its name or its `at` entry, with its
/// net where the cell records its cut.
type Named = (String, Option<String>);

/// The rule that a statement of a net whole and one of its vias break.
const BOTH: &str = "`single_cuts` refuses a net stated both whole and at its vias";

/// The edits that `findings` ask of the statements of `sources`, by cell,
/// decided of each source layout, net and mirror image across every
/// finding, every cut layer's and every placement's, and each finding's
/// in its order: the vias that it states alone, then each statement of
/// nets whole that covers its cuts, with the conflicts beside it.
pub fn advise(findings: &mut [Finding], sources: &BTreeMap<String, Source>) {
    let empty = Source::default();
    let source = |cell: &str| sources.get(cell).unwrap_or(&empty);
    let reach = |cell: &str, subcell: &str| -> Reach {
        let subcell = if source(cell).procedural { "" } else { subcell };
        (cell.to_string(), subcell.to_string())
    };
    // Each reach's nets with a cut that no via drew, each with the items of
    // the findings that hold one; and its nets with a via that drew one.
    let mut unnamed: BTreeMap<Reach, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    let mut drawn: BTreeMap<Reach, BTreeSet<String>> = BTreeMap::new();
    for f in findings.iter() {
        for u in &f.unnamed {
            let items = unnamed
                .entry(reach(&u.cell, &u.subcell))
                .or_default()
                .entry(u.net.clone())
                .or_default();
            if !items.contains(&f.item) {
                items.push(f.item.clone());
            }
        }
        for v in &f.vias {
            drawn
                .entry(reach(&v.cell, &v.subcell))
                .or_default()
                .insert(v.net.clone());
        }
    }
    // The nets that each reach states whole already.
    let stated = |(cell, subcell): &Reach| -> BTreeSet<String> {
        source(cell)
            .statements
            .iter()
            .filter(|s| s.at.is_empty() && s.subcell == *subcell)
            .flat_map(|s| s.nets.iter().cloned())
            .collect()
    };
    // Each reach's nets to state whole: those with a cut that no via drew,
    // those whose image is stated whole, and the images of both.
    let mut whole: BTreeMap<Reach, BTreeSet<String>> = BTreeMap::new();
    let reaches: BTreeSet<&Reach> = unnamed.keys().chain(drawn.keys()).collect();
    for r in reaches {
        let images = &source(&r.0).images;
        let already = stated(r);
        let mut nets: BTreeSet<String> = unnamed
            .get(r)
            .map(|n| n.keys().cloned().collect())
            .unwrap_or_default();
        for net in drawn.get(r).into_iter().flatten() {
            if images.get(net).is_some_and(|image| already.contains(image)) {
                nets.insert(net.clone());
            }
        }
        let seeds: Vec<String> = nets.iter().cloned().collect();
        for net in seeds {
            if let Some(image) = images.get(&net) {
                nets.insert(image.clone());
            }
        }
        if !nets.is_empty() {
            whole.insert(r.clone(), nets);
        }
    }
    // Each reach's statements of nets whole, a net and its image one, by
    // the group's first net, with the conflicts that it meets.
    let mut groups: BTreeMap<(Reach, String), Vec<Edit>> = BTreeMap::new();
    let mut group_of: BTreeMap<(Reach, String), String> = BTreeMap::new();
    for (r, nets) in &whole {
        let src = source(&r.0);
        let already = stated(r);
        let direct = unnamed.get(r);
        for net in nets {
            if group_of.contains_key(&(r.clone(), net.clone())) {
                continue;
            }
            let mut group: BTreeSet<String> = BTreeSet::from([net.clone()]);
            if let Some(image) = src.images.get(net).filter(|i| nets.contains(*i)) {
                group.insert(image.clone());
            }
            let first = group.iter().next().cloned().unwrap_or_default();
            for n in &group {
                group_of.insert((r.clone(), n.clone()), first.clone());
            }
            let edits = whole_edits(r, src, &group, nets, &already, direct);
            groups.insert((r.clone(), first), edits);
        }
    }
    // Each reach's vias that no statement of a net whole covers, across
    // every finding, each via of the source layout once, by its drawing and
    // its name, whatever placements and cut layers it drew single cuts at:
    // one edit that states them alone, which every finding with one of them
    // gives, so that no via is named twice.
    let mut alone: BTreeMap<Reach, Vec<Via>> = BTreeMap::new();
    for v in findings.iter().flat_map(|f| f.vias.iter()) {
        let r = reach(&v.cell, &v.subcell);
        if whole.get(&r).is_some_and(|nets| nets.contains(&v.net)) {
            continue;
        }
        let vias = alone.entry(r).or_default();
        if !vias
            .iter()
            .any(|w| w.subcell == v.subcell && w.name == v.name)
        {
            vias.push(v.clone());
        }
    }
    let alone: BTreeMap<Reach, Edit> = alone
        .into_iter()
        .map(|((cell, subcell), vias)| {
            let edit = Edit::Alone(Alone {
                procedural: source(&cell).procedural,
                cell: cell.clone(),
                subcell: subcell.clone(),
                vias,
            });
            ((cell, subcell), edit)
        })
        .collect();
    for f in findings.iter_mut() {
        let mut edits: Vec<Edit> = Vec::new();
        // The edits that state its vias alone, in the order of their
        // reaches: each that holds one of its own vias, no statement of a net
        // whole covering it, and no other.
        let mut met: Vec<Reach> = Vec::new();
        for v in &f.vias {
            let r = reach(&v.cell, &v.subcell);
            if met.contains(&r) || whole.get(&r).is_some_and(|nets| nets.contains(&v.net)) {
                continue;
            }
            if let Some(edit) = alone.get(&r) {
                edits.push(edit.clone());
                met.push(r);
            }
        }
        // The statements of nets whole that cover its cuts, in their order.
        let cuts = f
            .vias
            .iter()
            .map(|v| (&v.cell, &v.subcell, &v.net))
            .chain(f.unnamed.iter().map(|u| (&u.cell, &u.subcell, &u.net)));
        let mut met: Vec<(Reach, String)> = Vec::new();
        for (cell, subcell, net) in cuts {
            let r = reach(cell, subcell);
            let Some(first) = group_of.get(&(r.clone(), net.clone())) else {
                continue;
            };
            let key = (r, first.clone());
            if met.contains(&key) {
                continue;
            }
            if let Some(found) = groups.get(&key) {
                edits.extend(found.iter().cloned());
            }
            met.push(key);
        }
        f.edits = edits;
    }
}

/// The edits of reach `r` of `src` that state the nets of `group` whole,
/// those of them stated whole already left out: the statement, which the
/// cuts that no via drew on them ask for, by the items of `direct`, and
/// what it changes of the statements that name their vias; and a conflict
/// for each statement whose via the cell records no cut of, beside a net
/// that the reach states whole and one that it doesn't. What a procedural
/// layout's entry loses is reckoned against every net of the reach stated
/// whole (`whole`), not the group's alone, so that the edits of two groups
/// of one entry give it the same edit, which leaves it right whichever is
/// made first.
fn whole_edits(
    r: &Reach,
    src: &Source,
    group: &BTreeSet<String>,
    whole: &BTreeSet<String>,
    already: &BTreeSet<String>,
    direct: Option<&BTreeMap<String, Vec<String>>>,
) -> Vec<Edit> {
    let (cell, subcell) = r;
    let nets: Vec<String> = group
        .iter()
        .filter(|n| !already.contains(*n))
        .cloned()
        .collect();
    let has_unnamed = |n: &String| direct.is_some_and(|d| d.contains_key(n));
    // Each net stated for its image's sake, with that image.
    let mirrored: Vec<(String, String)> = nets
        .iter()
        .filter(|n| !has_unnamed(n))
        .filter_map(|n| src.images.get(n).map(|image| (n.clone(), image.clone())))
        .collect();
    let mut items: Vec<String> = group
        .iter()
        .filter_map(|n| direct.and_then(|d| d.get(n)))
        .flatten()
        .cloned()
        .collect();
    items.sort();
    items.dedup();
    let mut conflicts: Vec<Edit> = Vec::new();
    let mut conflict = |nets: &[String], words: String| {
        conflicts.push(Edit::Conflict(Conflict {
            cell: cell.clone(),
            subcell: subcell.clone(),
            procedural: src.procedural,
            nets: nets.to_vec(),
            words,
        }));
    };
    let mut dropped: Vec<String> = Vec::new();
    let mut dropped_heads: Vec<String> = Vec::new();
    let mut entries: Vec<EntryEdit> = Vec::new();
    // Whether a statement's via goes, its net stated whole in the reach:
    // None where the cell records no cut of it and the statement states a
    // net not whole too, so that which of them it holds can't be told.
    let held = |via_net: &Option<String>, nets: &[String]| -> Option<bool> {
        match via_net {
            Some(n) => Some(whole.contains(n)),
            None if nets.iter().all(|n| whole.contains(n)) => Some(true),
            None => None,
        }
    };
    if src.procedural {
        // The parameters' entries that name vias, as the drawings' records
        // give them back: by nets and reason, each drawing's vias by their
        // entries in `at`.
        let mut by_key: BTreeMap<(Vec<String>, String), Vec<Named>> = BTreeMap::new();
        for s in src.statements.iter().filter(|s| !s.at.is_empty()) {
            let mut nets = s.nets.clone();
            nets.sort();
            let at = by_key.entry((nets, s.why.clone())).or_default();
            for (via, net) in &s.at {
                let entry = if s.subcell.is_empty() {
                    via.clone()
                } else {
                    format!("{}/{via}", s.subcell)
                };
                if !at.iter().any(|(e, _)| *e == entry) {
                    at.push((entry, net.clone()));
                }
            }
        }
        for ((entry_nets, why), mut at) in by_key {
            at.sort();
            let touched = entry_nets.iter().any(|n| group.contains(n))
                || at
                    .iter()
                    .any(|(_, n)| n.as_ref().is_some_and(|n| group.contains(n)));
            if !touched {
                continue;
            }
            let unknown: Vec<&String> = at
                .iter()
                .filter(|(_, n)| held(n, &entry_nets).is_none())
                .map(|(e, _)| e)
                .collect();
            if !unknown.is_empty() {
                conflict(
                    &entry_nets,
                    format!(
                        "the parameters' `single_cuts` entry with `nets` {} names {} in `at`, \
                         whose net the cell records no cut of, so whether it stays can't be \
                         told: take out of the entry the nets stated whole and every via of \
                         theirs, as {BOTH}",
                        quoted(&entry_nets),
                        quoted(&unknown.into_iter().cloned().collect::<Vec<_>>())
                    ),
                );
                continue;
            }
            entries.push(EntryEdit {
                remove_nets: entry_nets
                    .iter()
                    .filter(|n| whole.contains(*n))
                    .cloned()
                    .collect(),
                remove_at: at
                    .iter()
                    .filter(|(_, n)| held(n, &entry_nets) == Some(true))
                    .map(|(e, _)| e.clone())
                    .collect(),
                at: at.into_iter().map(|(e, _)| e).collect(),
                nets: entry_nets,
                why,
            });
        }
    } else {
        for s in src
            .statements
            .iter()
            .filter(|s| !s.at.is_empty() && s.subcell == *subcell)
        {
            // The group's own: a via of one of its nets, or, of no recorded
            // net, a statement of its nets, the others' left to their own
            // groups' edits.
            let touches = s.nets.iter().any(|n| group.contains(n));
            for (via, net) in &s.at {
                let own = net.as_ref().map_or(touches, |n| group.contains(n));
                match held(net, &s.nets) {
                    // A head's `head_cuts` on its gate joins, a via's
                    // `cuts` on its join.
                    Some(true) if own && s.heads.contains(via) => dropped_heads.push(via.clone()),
                    Some(true) if own => dropped.push(via.clone()),
                    Some(_) => {}
                    None if touches => conflict(
                        &s.nets,
                        format!(
                            "the statement of single cuts at `{via}`, of {}, names a via whose \
                             net the cell records no cut of, so whether its `cuts = \"one\"`, on \
                             its join or on the wire, rail or strap that it inherits them from, \
                             goes can't be told: drop it where its via is of a net stated whole, \
                             as {BOTH}",
                            quoted(&s.nets)
                        ),
                    ),
                    None => {}
                }
            }
        }
        dropped.sort();
        dropped.dedup();
        dropped_heads.sort();
        dropped_heads.dedup();
    }
    let mut edits = Vec::new();
    if !nets.is_empty() {
        edits.push(Edit::Whole(Whole {
            cell: cell.clone(),
            subcell: subcell.clone(),
            procedural: src.procedural,
            nets,
            mirrored,
            items,
            dropped,
            dropped_heads,
            entries,
        }));
    }
    edits.extend(conflicts);
    edits
}

/// `items`, each in backquotes, joined as a list says them.
fn quoted(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("`{i}`")).collect();
    match quoted.as_slice() {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
#[path = "advice_tests.rs"]
mod tests;
