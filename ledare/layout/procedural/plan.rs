// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The plan of a script's subcells (stick_format.md, "Subcells";
//! procedural_layouts.md, "Subcells"; decisions/routing.md, "A subcell's
//! part is a cut of its block's circuit, ..."): the call tree, each
//! subcell's level and its part, a cut of the block's circuit, which the
//! host writes as Stick's front end writes a diagram's, under
//! `level_<k>/<subcell>/` (`part.binpb`, and an empty `call.<callee>` for each
//! subcell that it places), for the chain of each subcell and of the block.
//!
//! A subcell is a call of a function that the script's top level defines,
//! which a row of cells places: `cells("row", name)` of a function of no
//! parameters, `def name():`, named after the function, or `cells("row",
//! subcell(name, ...))` with arguments (cells.rs), named after the function
//! and its arguments (calls.rs), each call a cut of its own, whose part
//! records the call. The plan runs, from
//! `layout()` down the calls, each cut's function only up to its
//! `place_rows`, which records the rows that it takes and stops it
//! (rows.rs): each cut is read from its declarations, not from its metal,
//! as a parent's metal exists only once its subcells' cells do. A subcell
//! owns the devices of its rows, the instances of its rows of cells and
//! what the subcells that it places own; its ports are the nets of what it
//! owns, its own rows' devices and instances, its own rails and its
//! callees' ports, that something outside its cut has too, a device or an
//! instance that it doesn't own or a rail of a cut outside it, or that are
//! the block's ports. The tree is held to the rules of the crate `cuts`,
//! the plan's part of them (`Tree::check_planned`), in a script's words.
//!
//! A subcell's own run (`Inputs::of_subcell`) plans the tree again, as
//! each cut's function runs in milliseconds up to its rows, finds its cut
//! there, holds the part that it is given to the planned one, and once its
//! function has run whole checks the rest of the rules of its cut against
//! the planned tree ([`check_ran`]): its exports exactly its part's ports,
//! no `pins_at`, and a waiver of its own drawing alone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use buffa::Message;
use circuit_rust_proto::ledare::module::Body;
use circuit_rust_proto::ledare::{device, intent, match_group};
use part_rust_proto::ledare::stick::{Part, Units};
use procedural_host::{Defined, Diagnostic, MAX_STEPS, Place, line_and_column};
use rows::declarations::{CellRow, unit_count, unit_turn};
use rows::native::Native;
use statements::Stated;

use crate::calls::Called;
use crate::host::{Entry, Inputs, Mode, PROGRAM, evaluate_as, parameters_statements};
use crate::recorder::Recorder;

/// What a plan's run of one cut's function found of it, up to its
/// `place_rows`: the rows that it takes.
#[derive(Clone, Debug)]
struct Cut {
    /// Where its function's name stands in its `def`.
    at: Place,
    /// The devices of its rows of transistors, resistors and capacitors,
    /// each at its row's word, in the order of the rows, but those of its
    /// rows of capacitor units (`units`).
    devices: Vec<cuts::Item<Place>>,
    /// The capacitors of its rows of capacitor units, each with the units
    /// that they hold of it and whether they turn them a quarter, at the
    /// word of the first row that holds one, in the order of the rows.
    units: Vec<cuts::Units<Place>>,
    /// The instances of its rows of cells, each at its row's word.
    instances: Vec<cuts::Item<Place>>,
    /// The subcells that its rows of cells place, each by its cut's name at
    /// its row's word, with the row's turn of it.
    calls: Vec<cuts::Call<Place>>,
    /// Each subcell's call that its rows of cells place, by its cut's name.
    callees: BTreeMap<String, Called>,
    /// Its own call, a subcell's; None for the block's own layout.
    called: Option<Called>,
    /// Its rows of cells that place subcells among other cells, each the
    /// subcells' names at its row's word: a subcell there stands where the
    /// row's centring puts it, so its axis is none of the cut's.
    among: Vec<cuts::Among<Place>>,
    /// The nets of its rows of taps' rails.
    rails: BTreeSet<String>,
    /// The devices of its rows of transistors, which a statement of the
    /// same metal of its own may name.
    transistors: BTreeSet<String>,
    /// Whether the layout places one frame of rows (one unnamed frame of
    /// rows, or one named frame), rather than frames side by side: a layout
    /// of frames side by side has no one axis at its x = 0 (Stick's
    /// `parts::axis`).
    one_frame: bool,
    /// Whether a row of its own (of transistors, resistors, capacitor units
    /// or cells) has a `|`, an axis at its x = 0, in its one frame.
    axis: bool,
    /// Whether `top_to_bottom(...)` was called before `place_rows(...)` in
    /// its one frame with an explicit horizontal-reflection axis source
    /// (`axis = ...` or `mirror_y` passive row `images`; proposals/frame_fill.md,
    /// step 9).
    top_to_bottom: bool,
    /// Distinct `mirror_y` (`!across`) passive row pairs `(upper, lower)` from
    /// single-frame `place_rows(..., images = ...)`, each side its ordered
    /// `(left, right)` slots, which `parts_of` matches slot-by-slot against
    /// `circuit.pairs` to populate `Part.top_to_bottom_devices`.
    image_rows: Vec<(RowSlots, RowSlots)>,
    /// Own rows' `(left, right)` slots (transistors, resistors, capacitors,
    /// capacitor units, diodes, and non-subcell instances, with subcell slots
    /// blanked out), which `parts_of` checks against `circuit.pairs` to
    /// populate `Part.left_to_right_devices`.
    own_rows: Vec<RowSlots>,
    /// The capacitors that its own rows of capacitor units without an axis
    /// draw units of, which those rows picture as no pair's.
    unmirrored: BTreeSet<String>,
}

type RowSlots = (Vec<String>, Option<Vec<String>>);

/// What the plan found of a script's call tree in the variant: the tree, as
/// the crate `cuts` reads it, each cut's pins and statements empty, as a
/// cut's function states them after its rows; and each subcell's level and
/// part, in the order of the tree's subcells, the order of their
/// functions' `def`s, and of one function's calls the order in which the
/// walk from `layout()` down finds them.
pub(crate) struct Planned {
    tree: cuts::Tree<Place>,
    parts: Vec<(usize, Part)>,
    /// The devices of each layout's rows of transistors, the block's own
    /// layout's first, then each subcell's, in the order of the tree's.
    rowed: Vec<BTreeSet<String>>,
    /// The members of each of the circuit's matched groups, and whether it
    /// asks for the same metal, which a subcell's statement is resolved
    /// against (`cuts::same_metal_group`).
    groups: Vec<(BTreeSet<String>, bool)>,
}

/// What the plan of a script writes: each subcell of its call tree in the
/// variant, with its level and its part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Each subcell, a call, in the order of its function's `def`, and of
    /// one function's calls in the order in which the walk from `layout()`
    /// down finds them, its level, 1 where the block's own layout places it
    /// and k + 1 where a subcell of level k does, and its part, which
    /// records a call's function and arguments.
    pub subcells: Vec<(usize, Part)>,
}

impl Plan {
    /// The files that the plan writes into a directory, as Stick's front
    /// end writes a diagram's subcells' (`stick_declarations --subcells`),
    /// each by its path in it, and its bytes: each subcell's part,
    /// `level_<k>/<subcell>/part.binpb`, a binary `ledare.stick.Part`, and an
    /// empty `level_<k>/<subcell>/call.<callee>` for each subcell that it
    /// places, which stands at the level below. A variant whose layout
    /// places no subcell writes none.
    pub fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        for (level, part) in &self.subcells {
            let at = PathBuf::from(format!("level_{level}")).join(&part.name);
            files.push((at.join("part.binpb"), part.encode_to_vec()));
            for callee in &part.subcells {
                files.push((at.join(format!("call.{callee}")), Vec::new()));
            }
        }
        files
    }

    /// The parts of the subcells that the block's own layout places, level
    /// 1's, at the paths that [`Plan::files`] gives them,
    /// `level_1/<def>/part.binpb`, and nothing else: what the block's own
    /// steps read of its subcells beside their cells, apart from the rest,
    /// as Stick's declarations step copies a diagram's apart
    /// (stick/diagram.py, `called_parts`). A variant whose layout places no
    /// subcell writes none.
    pub fn parts(&self) -> Vec<(PathBuf, Vec<u8>)> {
        (self.subcells.iter())
            .filter(|(level, _)| *level == 1)
            .map(|(_, part)| {
                let at = PathBuf::from("level_1").join(&part.name);
                (at.join("part.binpb"), part.encode_to_vec())
            })
            .collect()
    }
}

/// The path of each subcell of `parts`, each a subcell's level and its part,
/// by its name: the names of the subcells that place it, from the block's
/// own layout down, and its own, joined by `/`, as the block's cell scopes
/// its drawing once it is flattened (`Shape.scope`), `outer/pair` for the
/// subcell `pair` that `outer` places.
pub(crate) fn subcell_paths(parts: &[(usize, Part)]) -> BTreeMap<String, String> {
    let mut by_level: Vec<&(usize, Part)> = parts.iter().collect();
    by_level.sort_by_key(|(level, _)| *level);
    let mut paths: BTreeMap<String, String> = BTreeMap::new();
    for (level, part) in by_level {
        if *level == 1 {
            paths.insert(part.name.clone(), part.name.clone());
        }
        let Some(path) = paths.get(&part.name).cloned() else {
            continue;
        };
        for callee in &part.subcells {
            paths.insert(callee.clone(), format!("{path}/{callee}"));
        }
    }
    paths
}

/// The drawing that owns the via that `entry` of a single cuts' `at` names,
/// of a script whose subcells stand at `paths`, and the via's name in it: a
/// subcell's path, all of `entry` before its last `/`, and the rest, as a
/// script's names hold no `/` (routing.rs, `new_name`); else the block's
/// own layout, `""`, and `entry` whole. Refused, as a stale parameter,
/// where the path names no subcell that the variant draws, as a variant
/// whose parameters change its call tree may draw none there.
pub(crate) fn owner_of<'a>(
    entry: &'a str,
    paths: &BTreeSet<&str>,
) -> Result<(String, &'a str), String> {
    let Some((path, via)) = entry.rsplit_once('/') else {
        return Ok((String::new(), entry));
    };
    if !paths.contains(path) {
        let drawn = if paths.is_empty() {
            "none".to_string()
        } else {
            paths.iter().copied().collect::<Vec<_>>().join(", ")
        };
        return Err(format!(
            "the parameters' single cuts name the via `{entry}`, of the subcell `{path}`, but \
             the variant draws no subcell there, its subcells' paths being {drawn}: a stale \
             entry, which names a via by its subcell's path, then `/`, as the sign-off shows \
             it; remove it from the variant's parameters, or name the subcell that draws the \
             via"
        ));
    }
    Ok((path.to_string(), via))
}

/// The parameters' statements, `stated`, as the drawing at `own` states them,
/// `""` the block's own layout's and a subcell's path its own, of a script
/// whose subcells stand at `paths`: each single cuts' statement of nets
/// whole in every drawing, as each holds its own cuts of those nets; one
/// that names vias (`at`) in the drawing of each via that it names alone,
/// by its name there ([`owner_of`]), and in no drawing that owns none of
/// them, so that each drawing's finish checks its own vias and a via that
/// none draws is refused where its entry points. Refused where an entry's
/// path names no subcell of `paths`.
pub(crate) fn own_statements(
    stated: Vec<(Stated, String)>,
    own: &str,
    paths: &BTreeSet<&str>,
) -> Result<Vec<(Stated, String)>, String> {
    let mut found = Vec::new();
    for (statement, field) in stated {
        let Stated::SingleCuts(cuts) = statement else {
            found.push((statement, field));
            continue;
        };
        if cuts.at.is_empty() {
            found.push((Stated::SingleCuts(cuts), field));
            continue;
        }
        let mut at = Vec::new();
        for entry in &cuts.at {
            let (owner, via) = owner_of(entry, paths)?;
            if owner == own {
                at.push(via.to_string());
            }
        }
        if at.is_empty() {
            continue;
        }
        at.sort();
        found.push((
            Stated::SingleCuts(statements::SingleCuts { at, ..cuts }),
            field,
        ));
    }
    Ok(found)
}

/// The parameters' statements, `stated`, that the run of `inputs` states:
/// those of its own drawing ([`own_statements`]), a subcell's, planned as
/// `planned`, or the block's own layout's, whose run plans the tree only
/// where an entry of `at` names a subcell's via, one with a `/`; refused,
/// at no place of the script's, where an entry's path names no subcell of
/// the variant's tree.
pub(crate) fn drawn_statements(
    inputs: &Inputs,
    stated: Vec<(Stated, String)>,
    planned: Option<&(Planned, usize)>,
) -> Result<Vec<(Stated, String)>, Vec<Diagnostic>> {
    let named = |slashed: bool| {
        stated.iter().any(|(statement, _)| {
            matches!(statement, Stated::SingleCuts(cuts)
                if cuts.at.iter().any(|entry| !slashed || entry.contains('/')))
        })
    };
    let (paths, own) = match planned {
        Some((planned, index)) => {
            if !named(false) {
                return Ok(stated);
            }
            let paths = subcell_paths(&planned.parts);
            let own = paths[&planned.parts[*index].1.name].clone();
            (paths, own)
        }
        None => {
            if !named(true) {
                return Ok(stated);
            }
            (subcell_paths(&planned_parts(inputs)?), String::new())
        }
    };
    let paths: BTreeSet<&str> = paths.values().map(String::as_str).collect();
    own_statements(stated, &own, &paths).map_err(|words| vec![Diagnostic::nowhere(words)])
}

/// The path of the subcell whose run is planned as `planned`, the names of
/// the subcells that place it from the block's own layout down and its own,
/// as the parameters' `at` names a subcell's via or head before its `/`.
pub(crate) fn own_path(planned: &(Planned, usize)) -> String {
    let (planned, index) = planned;
    subcell_paths(&planned.parts)[&planned.parts[*index].1.name].clone()
}

/// The subcells of the plan of the script of `inputs`, each its level and
/// its part.
fn planned_parts(inputs: &Inputs) -> Result<Vec<(usize, Part)>, Vec<Diagnostic>> {
    Ok(planned(inputs)?.parts)
}

/// The plan of the script of `inputs` in its variant ([`Plan`]), or why
/// the call tree fails: the error that stops a cut's function before its
/// rows, a call placed twice, a subcell placed by one that it places, or a
/// call of a function that it places a call of, a placing deeper
/// than the block's `subcell_depth`, or the rules of the crate `cuts` that
/// a plan holds, each at its place.
pub fn plan(inputs: &Inputs) -> Result<Plan, Vec<Diagnostic>> {
    Ok(Plan {
        subcells: planned(inputs)?.parts,
    })
}

/// The subcell of `part` in the plan of the script of `inputs`, as a
/// subcell's own run finds it: the planned tree and the subcell's index
/// among its subcells. Refused where the plan fails, where the plan has no
/// such subcell, or where its planned part isn't `part`, at no place of
/// the script's, as the plan wrote the part that the run is given.
pub(crate) fn planned_cut(
    inputs: &Inputs,
    part: &Part,
) -> Result<(Planned, usize), Vec<Diagnostic>> {
    let planned = planned(inputs)?;
    let Some(index) = planned.parts.iter().position(|(_, p)| p.name == part.name) else {
        return Err(vec![Diagnostic::nowhere(format!(
            "the script's plan has no subcell `{}`, whose part the run is given: a subcell's \
             part is the plan's, of the same script and variant",
            part.name
        ))]);
    };
    if &planned.parts[index].1 != part {
        return Err(vec![Diagnostic::nowhere(format!(
            "the part of the subcell `{}` that the run is given isn't the one that the script's \
             plan finds in the variant, a fault of Ledare's: a subcell's part is the plan's, of \
             the same script and variant",
            part.name
        ))]);
    }
    Ok((planned, index))
}

/// The rules of the crate `cuts` of the subcell `index` of `planned`'s
/// tree that hold once its function has run whole, recording `recorder`
/// (`Tree::check_ran`), in a script's words: its exports, each of its net
/// at its call, exactly its part's ports; no `pins_at`; each waiver of a
/// group that it draws whole itself; and each same metal of its own rows'
/// devices, of a group whole or of every member that it draws of a group
/// that other layouts draw too. That the block's own layout states such a
/// group whole at coverage "none" its run doesn't know, as the plan stops
/// the block's own layout at its rows: the block's `Layout.finish` holds
/// it, from the subcell's cell's record of its statement
/// (`Geometry.partial_same_metal`). Each refusal at its place.
pub(crate) fn check_ran(planned: &(Planned, usize), recorder: &Recorder) -> Vec<Diagnostic> {
    let (planned, index) = planned;
    let mut tree = planned.tree.clone();
    let cut = &mut tree.subcells[*index];
    cut.pins = (recorder.exports.iter())
        .map(|(net, at)| cuts::Item::new(net.clone(), at.clone()))
        .collect();
    let mut statements: Vec<cuts::Statement<Place>> = (recorder.pins_at_calls.iter())
        .map(|at| cuts::Statement::PinsAt(at.clone()))
        .chain(
            recorder
                .waivers
                .iter()
                .map(|(members, at)| cuts::Statement::Waiver {
                    members: members.clone(),
                    at: at.clone(),
                }),
        )
        .collect();
    // In the order of the cut's calls.
    statements.sort_by_key(|statement| match statement {
        cuts::Statement::PinsAt(at) | cuts::Statement::Waiver { at, .. } => at.call.start,
    });
    cut.statements = statements;
    let mut refused = tree.check_ran(*index, cuts::Words::Script);
    // Its statements of the same metal, by the rule that Stick's front end
    // holds a diagram's by (`cuts::same_metal_refused`), over the planned
    // cuts' rows of transistors: the subcell's own, and those of the block's
    // own layout and of the other subcells, the block's first, then the
    // subcells' in their order.
    let name = format!("the subcell `{}`", tree.subcells[*index].name);
    let names: Vec<String> = std::iter::once("the block's own layout".to_string())
        .chain(
            tree.subcells
                .iter()
                .map(|s| format!("the subcell `{}`", s.name)),
        )
        .collect();
    let mut others: BTreeMap<&str, &str> = BTreeMap::new();
    for (k, rows) in planned.rowed.iter().enumerate() {
        if k != index + 1 {
            for device in rows {
                others.entry(device.as_str()).or_insert(names[k].as_str());
            }
        }
    }
    let rowed = cuts::Rowed {
        name: &name,
        own: planned.rowed[index + 1]
            .iter()
            .map(String::as_str)
            .collect(),
        others,
        block: false,
        tree: true,
        groups: (planned.groups.iter())
            .map(|(members, same_metal)| cuts::MatchedGroup {
                members: members.iter().map(String::as_str).collect(),
                same_metal: *same_metal,
            })
            .collect(),
        block_none: None,
    };
    let same: Vec<cuts::SameMetal<Place>> = (recorder.same_metals.iter())
        .map(|(members, none, at)| cuts::SameMetal {
            members: members.clone(),
            none: *none,
            at: at.clone(),
        })
        .collect();
    let circuit = |device: &str| tree.devices.contains_key(device);
    refused.extend(cuts::same_metal_refused(
        &rowed,
        &same,
        circuit,
        cuts::Words::Script,
    ));
    refused
        .into_iter()
        .map(|refusal| Diagnostic::at(&refusal.at, refusal.message))
        .collect()
}

/// The plan of the script of `inputs`, the tree and each subcell's part
/// ([`Planned`]), or why it fails ([`plan`]).
fn planned(inputs: &Inputs) -> Result<Planned, Vec<Diagnostic>> {
    let stated = parameters_statements(inputs).map_err(|error| vec![error])?;
    let defined = procedural_host::defined(inputs.as_script());
    let block = cut_of(inputs, &stated, &defined, &Entry::Program)?;
    // From the block's own layout down the calls, each subcell's call run
    // once, a call placed twice, or one of a function that places it,
    // whatever its arguments, refused at the second placing.
    let mut cuts: BTreeMap<String, Cut> = BTreeMap::new();
    let mut found: Vec<String> = Vec::new();
    let mut first: BTreeMap<String, Place> = BTreeMap::new();
    let mut refused: Vec<Diagnostic> = Vec::new();
    let callees =
        |cut: &Cut, placers: Vec<Called>| -> Vec<(cuts::Call<Place>, Called, Vec<Called>)> {
            (cut.calls.iter().rev())
                .map(|c| (c.clone(), cut.callees[&c.subcell].clone(), placers.clone()))
                .collect()
        };
    let mut pending = callees(&block, Vec::new());
    while let Some((call, called, placers)) = pending.pop() {
        let name = &called.name;
        let function = &called.calling.function;
        let earlier = placers.iter().find(|p| p.calling.function == *function);
        if let (Some(placer), Some(earlier)) = (placers.last(), earlier) {
            let placed = if placer.name == *name {
                format!("the subcell `{name}` places itself")
            } else if earlier.name == *name {
                format!(
                    "the subcell `{name}` is placed by the subcell `{}`, which `{name}` \
                     places, itself or through the subcells that it places",
                    placer.name
                )
            } else if placer.name == earlier.name {
                format!(
                    "the subcell `{name}` is placed by the subcell `{}`, a call of the same \
                     function, `{function}`",
                    placer.name
                )
            } else {
                format!(
                    "the subcell `{name}` is placed by the subcell `{}`, which `{}`, a call of \
                     the same function, `{function}`, places, itself or through the subcells \
                     that it places",
                    placer.name, earlier.name
                )
            };
            let whatever = if earlier.name == *name {
                ""
            } else {
                ", and a function places no call of itself, whatever its arguments"
            };
            refused.push(Diagnostic::at(
                &call.at,
                format!(
                    "{placed}: a script's subcells are placed in a tree, from `layout()` down, \
                     as each is drawn before its placer{whatever}"
                ),
            ));
            continue;
        }
        if let Some(earlier) = first.get(name) {
            let line = line_and_column(inputs.text(), earlier.call.start).0;
            refused.push(Diagnostic::at(
                &call.at,
                format!(
                    "the subcell `{name}` is placed twice, first at line {line}: a subcell is \
                     placed once, alone in its row of cells, as its cut is one part of the \
                     block's circuit; a function is placed many times by calls of it with other \
                     arguments, `subcell({function}, ...)`, each a subcell of its own"
                ),
            ));
            continue;
        }
        first.insert(name.clone(), call.at.clone());
        let cut = cut_of(inputs, &stated, &defined, &Entry::Subcell(called.clone()))?;
        let mut deeper = placers.clone();
        deeper.push(called.clone());
        pending.extend(callees(&cut, deeper));
        cuts.insert(name.clone(), cut);
        found.push(name.clone());
    }
    if !refused.is_empty() {
        refused.sort_by_key(|d| d.range.as_ref().map(|r| r.start));
        return Err(refused);
    }
    // The subcells in the order of their functions' `def`s, as Stick's
    // front end holds a diagram's, and the calls of one function in the
    // order that the walk from `layout()` down finds them.
    let def_of = |name: &String| {
        let function = cuts[name]
            .called
            .as_ref()
            .map(|c| c.calling.function.as_str());
        defined
            .iter()
            .position(|d| Some(d.name.as_str()) == function)
    };
    found.sort_by_key(def_of);
    let order: Vec<&str> = found.iter().map(String::as_str).collect();
    let items = |calls: &[cuts::Call<Place>]| -> Vec<cuts::Item<Place>> {
        calls
            .iter()
            .map(|c| cuts::Item::new(c.subcell.clone(), c.at.clone()))
            .collect()
    };
    let calls = cuts::Calls {
        block: items(&block.calls),
        subcells: order
            .iter()
            .map(|name| cuts::Defined {
                name: name.to_string(),
                calls: items(&cuts[*name].calls),
            })
            .collect(),
    };
    let deep = calls.beyond_in(inputs.depth(), cuts::Words::Script);
    if !deep.is_empty() {
        return Err(deep
            .into_iter()
            .map(|refusal| Diagnostic::at(&refusal.at, refusal.message))
            .collect());
    }
    let levels = calls.levels();
    let circuit = Circuit::of(inputs);
    let parts = parts_of(&block, &cuts, &levels, &circuit);
    let ported = |name: &str| -> Vec<cuts::Port> {
        let part = &parts[name];
        let owned: BTreeSet<&str> = part
            .devices
            .iter()
            .chain(&part.instances)
            .map(String::as_str)
            .collect();
        let partial = counted(&part.units);
        let outside = rails_outside(name, &block, &cuts);
        part.ports
            .iter()
            .map(|net| cuts::Port {
                net: net.clone(),
                why: circuit
                    .outside(net, &owned, &partial, &outside)
                    .unwrap_or_default(),
            })
            .collect()
    };
    let drawing = |cut: &Cut| cuts::Drawing {
        at: cut.at.clone(),
        devices: cut.devices.clone(),
        units: cut.units.clone(),
        instances: cut.instances.clone(),
        calls: cut.calls.clone(),
    };
    let tree = cuts::Tree {
        has_subcells: !cuts.is_empty(),
        devices: circuit
            .devices
            .iter()
            .map(|(name, device)| (name.clone(), device.what.to_string()))
            .collect(),
        capacitors: (circuit.devices.iter())
            .filter_map(|(name, device)| Some((name.clone(), device.capacitor?)))
            .collect(),
        pairs: circuit.pairs.clone(),
        block: drawing(&block),
        subcells: order
            .iter()
            .map(|name| cuts::Cut {
                name: name.to_string(),
                drawing: drawing(&cuts[*name]),
                ports: ported(name),
                pins: Vec::new(),
                pass_throughs: Vec::new(),
                axis: parts[*name].axis,
                left_to_right_devices: parts[*name].left_to_right_devices.iter().cloned().collect(),
                top_to_bottom_devices: parts[*name].top_to_bottom_devices.iter().cloned().collect(),
                statements: Vec::new(),
            })
            .collect(),
    };
    // The rows of cells that place subcells among other cells, the block's
    // own layout's and each subcell's: a subcell there has no axis of its
    // own and draws no member of a pair (`Tree::among_refused`).
    let among: Vec<cuts::Among<Place>> = (block.among.iter())
        .chain(order.iter().flat_map(|name| &cuts[*name].among))
        .cloned()
        .collect();
    let refused: Vec<Diagnostic> = (tree.check_planned(cuts::Words::Script).into_iter())
        .chain(tree.among_refused(&among))
        .map(|refusal| Diagnostic::at(&refusal.at, refusal.message))
        .collect();
    if !refused.is_empty() {
        return Err(refused);
    }
    let rowed = std::iter::once(block.transistors.clone())
        .chain(order.iter().map(|name| cuts[*name].transistors.clone()))
        .collect();
    Ok(Planned {
        tree,
        rowed,
        groups: circuit.groups.clone(),
        parts: order
            .iter()
            .map(|name| (levels[*name].0, parts[*name].clone()))
            .collect(),
    })
}

/// What `entry` of the script of `inputs`, the block's own layout's program
/// or a subcell's call, `defined` the functions that its top level defines,
/// takes as its rows, run as a plan runs it, up to its `place_rows`,
/// `stated` the parameters' statements stated before it runs ([`Cut`]); or
/// the error that stops it before its rows, or that it places none.
fn cut_of(
    inputs: &Inputs,
    stated: &[(Stated, String)],
    defined: &[Defined],
    entry: &Entry,
) -> Result<Cut, Vec<Diagnostic>> {
    let recorder = evaluate_as(inputs, entry, Mode::Plan, stated.to_vec(), MAX_STEPS)
        .0
        .map_err(|error| vec![error])?;
    let (function, called) = match entry {
        Entry::Program => (PROGRAM, None),
        Entry::Subcell(called) => (called.calling.function.as_str(), Some(called.clone())),
    };
    let at = defined
        .iter()
        .find(|d| d.name == function)
        .map_or_else(|| Place::end(inputs.text()), |d| d.at.clone());
    if recorder.planned.is_none() {
        let (words, place) = match &called {
            None => (
                "the script places no rows: `place_rows([...])` is called once".to_string(),
                Place::end(inputs.text()),
            ),
            Some(called) => (
                format!(
                    "the subcell `{}` places no rows: its function, as `layout()` does, calls \
                     `place_rows([...])` once",
                    called.name
                ),
                at,
            ),
        };
        return Err(vec![Diagnostic::at(&place, words)]);
    }
    let one_frame = recorder.frames.iter().filter(|f| f.taken).count() <= 1;
    let row_slots = |idx: usize| -> RowSlots {
        match &recorder.rows[idx].row {
            Native::Capacitors(c) => (c.names.clone(), None),
            Native::CapacitorUnits(u) => (u.places.clone(), u.right.clone()),
            Native::Resistors(r) => (r.left.clone(), r.right.clone()),
            _ => (Vec::new(), None),
        }
    };
    let mut image_rows = Vec::new();
    let mut has_mirror_y_images = false;
    if one_frame {
        for &(upper, lower, across) in &recorder.images {
            if across {
                continue;
            }
            has_mirror_y_images = true;
            if upper == lower {
                continue;
            }
            image_rows.push((row_slots(upper), row_slots(lower)));
        }
    }
    let has_axis_source = recorder.top_to_bottom_axis.is_some() || has_mirror_y_images;
    let mut cut = Cut {
        at,
        devices: Vec::new(),
        units: Vec::new(),
        instances: Vec::new(),
        calls: Vec::new(),
        callees: BTreeMap::new(),
        called,
        among: Vec::new(),
        rails: BTreeSet::new(),
        transistors: BTreeSet::new(),
        one_frame,
        axis: false,
        top_to_bottom: one_frame && recorder.top_to_bottom.is_some() && has_axis_source,
        image_rows,
        own_rows: Vec::new(),
        unmirrored: BTreeSet::new(),
    };
    for row in recorder.rows.iter().filter(|row| row.taken) {
        let place = &row.place;
        let items = |names: Vec<String>| -> Vec<cuts::Item<Place>> {
            names
                .into_iter()
                .map(|name| cuts::Item::new(name, place.clone()))
                .collect()
        };
        match &row.row {
            Native::Cell(CellRow::Transistors(t)) => {
                cut.devices.extend(items(t.names().cloned().collect()));
                cut.transistors.extend(t.names().cloned());
                cut.axis |= t.right.is_some();
                cut.own_rows.push((t.left.clone(), t.right.clone()));
            }
            Native::Cell(CellRow::Taps(taps)) => {
                cut.rails.insert(taps.net.clone());
            }
            Native::Resistors(r) => {
                cut.devices.extend(items(r.names()));
                cut.axis |= r.right.is_some();
                cut.own_rows.push((r.left.clone(), r.right.clone()));
            }
            Native::Capacitors(c) => {
                cut.devices.extend(items(c.names.clone()));
                cut.own_rows.push((c.names.clone(), None));
            }
            Native::CapacitorUnits(u) => {
                for name in u.names() {
                    let count = i64::try_from(unit_count(u, &name)).unwrap_or(i64::MAX);
                    let quarter = unit_turn(u, &name).rem_euclid(180) == 90;
                    match cut.units.iter_mut().find(|held| held.name == name) {
                        Some(held) => held.count = held.count.saturating_add(count),
                        None => cut.units.push(cuts::Units {
                            name,
                            count,
                            quarter,
                            at: place.clone(),
                        }),
                    }
                }
                cut.axis |= u.right.is_some();
                cut.own_rows.push((u.places.clone(), u.right.clone()));
                if u.right.is_none() {
                    cut.unmirrored.extend(u.names());
                }
            }
            Native::Diodes(d) => {
                cut.devices.extend(items(d.names.clone()));
                cut.own_rows.push((d.names.clone(), None));
            }
            Native::Instances(cells) => {
                // Its cells, the subcells among them each a call of the
                // cut's, the rest the schematic's instances.
                let names = cells.names();
                for called in &row.subcells {
                    cut.calls.push(cuts::Call {
                        subcell: called.name.clone(),
                        at: place.clone(),
                        turn: (cells.turned.iter())
                            .find(|(name, _)| *name == called.name)
                            .map_or(0, |&(_, angle)| angle),
                    });
                    cut.callees.insert(called.name.clone(), called.clone());
                }
                if names.len() > 1 && !row.subcells.is_empty() {
                    cut.among.push(cuts::Among {
                        subcells: row.subcells.iter().map(|c| c.name.clone()).collect(),
                        at: place.clone(),
                    });
                }
                let is_subcell = |n: &str| row.subcells.iter().any(|c| c.name == n);
                let others: Vec<String> = names.into_iter().filter(|n| !is_subcell(n)).collect();
                let has_others = !others.is_empty();
                cut.instances.extend(items(others));
                cut.axis |= cells.right.is_some();
                if has_others {
                    let blank = |side: &[String]| -> Vec<String> {
                        side.iter()
                            .map(|n| {
                                if is_subcell(n) {
                                    String::new()
                                } else {
                                    n.clone()
                                }
                            })
                            .collect()
                    };
                    cut.own_rows
                        .push((blank(&cells.left), cells.right.as_deref().map(blank)));
                }
            }
            Native::Other(_) => {}
        }
    }
    // A layout of frames side by side has no one axis at its x = 0 (Stick's
    // `parts::axis`), whatever rows any of its frames holds.
    cut.axis &= cut.one_frame;
    Ok(cut)
}

/// What the plan reads of a device or an instance of the block's circuit.
struct Device {
    /// What it is, in words, as Stick's front end says it: "a MOSFET".
    what: &'static str,
    /// The nets of its terminals, or of an instance's connections.
    nets: BTreeSet<String>,
    /// Of a capacitor, its multiplier and whether it is square, which rows
    /// of capacitor units may draw in part.
    capacitor: Option<cuts::Capacitor>,
}

/// What the plan reads of the block's circuit: its devices and instances,
/// by name, its ports, its pairs and its matched groups.
struct Circuit {
    devices: BTreeMap<String, Device>,
    ports: BTreeSet<String>,
    /// The pairs of devices or instances, symmetric and mirrored, as
    /// declared, in their order.
    pairs: Vec<(String, String)>,
    /// The members of each matched group, and whether it asks for the same
    /// metal (`EQUAL_METAL_COVERAGE`), in their order.
    groups: Vec<(BTreeSet<String>, bool)>,
}

impl Circuit {
    /// The circuit of `inputs`' block, its top module.
    fn of(inputs: &Inputs) -> Circuit {
        let module = inputs.module();
        let mut devices = BTreeMap::new();
        let mut pairs = Vec::new();
        let mut groups = Vec::new();
        let equal = match_group::Geometry::EQUAL_METAL_COVERAGE as i32;
        if let Some(Body::Netlist(netlist)) = &module.body {
            for d in &netlist.devices {
                let (what, nets): (&'static str, Vec<&String>) = match &d.kind {
                    Some(device::Kind::Mosfet(m)) => ("a MOSFET", vec![&m.d, &m.g, &m.s, &m.b]),
                    Some(device::Kind::PdkResistor(r)) => ("a resistor", vec![&r.a, &r.b, &r.body]),
                    Some(device::Kind::PdkCapacitor(c)) => ("a capacitor", vec![&c.a, &c.b]),
                    Some(device::Kind::PdkDiode(x)) => ("a diode", vec![&x.a, &x.c]),
                    Some(
                        device::Kind::IdealResistor(_)
                        | device::Kind::IdealCapacitor(_)
                        | device::Kind::IdealInductor(_)
                        | device::Kind::VoltageSource(_)
                        | device::Kind::CurrentSource(_)
                        | device::Kind::Vcvs(_)
                        | device::Kind::Vccs(_)
                        | device::Kind::Switch(_),
                    )
                    | None => ("an ideal element", Vec::new()),
                };
                let capacitor = match &d.kind {
                    Some(device::Kind::PdkCapacitor(c)) => Some(cuts::Capacitor {
                        multiplier: i64::from(c.multiplier),
                        square: c.width_nm == c.length_nm,
                    }),
                    _ => None,
                };
                devices.insert(
                    d.name.clone(),
                    Device {
                        what,
                        nets: nets.into_iter().cloned().collect(),
                        capacitor,
                    },
                );
            }
            for instance in &netlist.instances {
                devices.insert(
                    instance.name.clone(),
                    Device {
                        what: "an instance of a block",
                        nets: instance.connections.iter().map(|c| c.net.clone()).collect(),
                        capacitor: None,
                    },
                );
            }
            for i in &netlist.intents {
                match &i.kind {
                    Some(intent::Kind::Symmetry(pair)) => {
                        pairs.push((pair.a.clone(), pair.b.clone()))
                    }
                    Some(intent::Kind::Mirrored(pair)) => {
                        pairs.push((pair.a.clone(), pair.b.clone()))
                    }
                    Some(intent::Kind::Match(group)) => groups.push((
                        group.members.iter().cloned().collect(),
                        group.geometry.iter().any(|g| g.to_i32() == equal),
                    )),
                    _ => {}
                }
            }
        }
        Circuit {
            devices,
            ports: module.ports.iter().map(|p| p.name.clone()).collect(),
            pairs,
            groups,
        }
    }

    /// What has `net` outside the cut of a subcell that owns `owned`, in
    /// words, as its refusal says why the net crosses the cut: that it is a
    /// port of the block; or the first device or instance by name that it
    /// doesn't own whole and that has `net`, a capacitor of which it draws
    /// some units and not all, of `partial`, among them, as the rest of it
    /// stands outside; or the cut outside it whose rail is of `net`, of
    /// `rails` ([`rails_outside`]); None where nothing does.
    fn outside(
        &self,
        net: &str,
        owned: &BTreeSet<&str>,
        partial: &BTreeMap<&str, i64>,
        rails: &BTreeMap<String, String>,
    ) -> Option<String> {
        if self.ports.contains(net) {
            return Some("it is a port of the block".to_string());
        }
        let device = (self.devices.iter()).find(|(name, device)| {
            (!owned.contains(name.as_str()) || partial.contains_key(name.as_str()))
                && device.nets.contains(net)
        });
        if let Some((name, device)) = device {
            let drawn = partial.get(name.as_str());
            let multiplier = device.capacitor.map(|c| c.multiplier);
            return Some(match (drawn, multiplier) {
                (Some(drawn), Some(multiplier)) => format!(
                    "{name:?}, of whose {multiplier} units it draws {drawn}, the rest standing \
                     outside it, joins it"
                ),
                _ => format!("{name:?}, which it doesn't own, joins it"),
            });
        }
        rails
            .get(net)
            .map(|layout| format!("a rail of {layout} is of it"))
    }
}

/// Each subcell's part, by its name, found from the deepest level up, so
/// that each subcell's callees' parts are found before its own, of the
/// block's own layout's cut, `block`, the subcells' cuts, `cuts`, at their
/// levels, `levels`, of `circuit`.
fn parts_of(
    block: &Cut,
    cuts: &BTreeMap<String, Cut>,
    levels: &BTreeMap<String, (usize, Place)>,
    circuit: &Circuit,
) -> BTreeMap<String, Part> {
    let mut order: Vec<&String> = cuts.keys().collect();
    order.sort_by_key(|name| std::cmp::Reverse(levels[*name].0));
    let mut parts: BTreeMap<String, Part> = BTreeMap::new();
    for name in order {
        let cut = &cuts[name];
        let mut devices: Vec<String> = (cut.devices.iter().map(|d| d.name.clone()))
            .chain(cut.units.iter().map(|u| u.name.clone()))
            .collect();
        let mut instances: Vec<String> = cut.instances.iter().map(|i| i.name.clone()).collect();
        let mut subcells: Vec<String> = cut.calls.iter().map(|c| c.subcell.clone()).collect();
        // The nets of what it owns: its own devices', instances' and
        // rails', and its callees' ports, which stand for all that a callee
        // has, as a net inside a callee alone crosses no cut of its own.
        let mut joined: BTreeSet<String> = cut.rails.clone();
        let own = (cut.devices.iter().map(|d| &d.name))
            .chain(cut.units.iter().map(|u| &u.name))
            .chain(cut.instances.iter().map(|i| &i.name));
        for name in own {
            if let Some(device) = circuit.devices.get(name) {
                joined.extend(device.nets.iter().cloned());
            }
        }
        let mut axis = cut.one_frame && cut.axis;
        // `Part.top_to_bottom` records only this subcell's own top-to-bottom
        // declaration (never inherited from a callee, and carrying no pair
        // credit by itself); `top_to_bottom_devices` holds only verified
        // `mirror_y` pairs from own `images` (matched slot-by-slot) plus
        // verified credits composed device-by-device from lone callees turned
        // 0 or 180; `left_to_right_devices` tracks vertical `|` pairs apart.
        let top_to_bottom = cut.one_frame && cut.top_to_bottom;
        let is_pair = |x: &str, y: &str| {
            x != y
                && circuit
                    .pairs
                    .iter()
                    .any(|(a, b)| (a == x && b == y) || (a == y && b == x))
        };
        let mut top_to_bottom_devices: BTreeSet<String> = BTreeSet::new();
        if cut.one_frame && cut.top_to_bottom {
            let mut record_slots = |ua: &[String], ub: &[String]| {
                if ua.len() != ub.len() {
                    return;
                }
                for (x, y) in ua.iter().zip(ub) {
                    if x != rows::declarations::EMPTY_PLACE
                        && y != rows::declarations::EMPTY_PLACE
                        && is_pair(x, y)
                    {
                        top_to_bottom_devices.insert(x.clone());
                        top_to_bottom_devices.insert(y.clone());
                    }
                }
            };
            for ((ul, ur), (ll, lr)) in &cut.image_rows {
                match (ur, lr) {
                    (None, None) => record_slots(ul, ll),
                    (Some(ra), Some(rb)) => {
                        record_slots(ul, ll);
                        record_slots(ra, rb);
                    }
                    _ => {}
                }
            }
        }
        let mut left_to_right_devices: BTreeSet<String> = BTreeSet::new();
        if cut.one_frame {
            for (a, b) in &circuit.pairs {
                if a == b {
                    continue;
                }
                let is_member = |name: &str| name == a.as_str() || name == b.as_str();
                let mut own_draws = false;
                let mut own_ok = true;
                for (left, right) in &cut.own_rows {
                    let row_has = left
                        .iter()
                        .chain(right.iter().flatten())
                        .any(|name| is_member(name));
                    if !row_has {
                        continue;
                    }
                    own_draws = true;
                    let Some(right) = right else {
                        own_ok = false;
                        break;
                    };
                    if left.len() != right.len() {
                        own_ok = false;
                        break;
                    }
                    for (x, y) in left.iter().zip(right.iter().rev()) {
                        if is_member(x) || is_member(y) {
                            let opposite = (x == a.as_str() && y == b.as_str())
                                || (x == b.as_str() && y == a.as_str());
                            if !opposite {
                                own_ok = false;
                                break;
                            }
                        }
                    }
                    if !own_ok {
                        break;
                    }
                }
                let mut callee_draws = false;
                let mut callees_ok = true;
                for call in &cut.calls {
                    let callee = &parts[&call.subcell];
                    let owns = callee
                        .devices
                        .iter()
                        .chain(&callee.instances)
                        .any(|d| is_member(d));
                    if !owns {
                        continue;
                    }
                    callee_draws = true;
                    let alone = !cut
                        .among
                        .iter()
                        .any(|am| am.subcells.contains(&call.subcell));
                    let credits = alone
                        && call.turn % 180 == 0
                        && callee.axis
                        && callee.left_to_right_devices.iter().any(|d| d == a)
                        && callee.left_to_right_devices.iter().any(|d| d == b);
                    if !credits {
                        callees_ok = false;
                        break;
                    }
                }
                if (own_draws || callee_draws) && own_ok && callees_ok {
                    left_to_right_devices.insert(a.clone());
                    left_to_right_devices.insert(b.clone());
                }
            }
        }
        for call in &cut.calls {
            let callee = &parts[&call.subcell];
            devices.extend(callee.devices.iter().cloned());
            instances.extend(callee.instances.iter().cloned());
            joined.extend(callee.ports.iter().cloned());
            // A callee with an axis, turned no quarter, stands on its row's,
            // alone in it: among other cells, the plan refuses it. A layout of
            // frames side by side has no one axis, so neither a row of its own
            // nor a callee gives it one (Stick's `parts::axis`). Verified
            // whole-owned top-to-bottom pair credits compose device-by-device
            // alike.
            let alone = !cut.among.iter().any(|a| a.subcells.contains(&call.subcell));
            axis |= cut.one_frame && callee.axis && call.turn % 180 == 0 && alone;
            if cut.one_frame && call.turn % 180 == 0 && alone {
                for d in &callee.top_to_bottom_devices {
                    if !callee.units.iter().any(|u| u.device == *d) {
                        top_to_bottom_devices.insert(d.clone());
                    }
                }
            }
        }
        for list in [&mut devices, &mut instances, &mut subcells] {
            list.sort();
            list.dedup();
        }
        let units = subtree_units(cut, &parts, circuit);
        top_to_bottom_devices.retain(|d| !units.iter().any(|u| u.device == *d));
        let pictured = pictured(cut, axis, &units, &parts, circuit);
        let owned: BTreeSet<&str> = devices
            .iter()
            .chain(&instances)
            .map(String::as_str)
            .collect();
        let partial = counted(&units);
        let outside = rails_outside(name, block, cuts);
        let ports = joined
            .into_iter()
            .filter(|net| circuit.outside(net, &owned, &partial, &outside).is_some())
            .collect();
        let part = Part {
            name: name.clone(),
            devices,
            instances,
            subcells,
            ports,
            axis,
            units,
            pictured,
            top_to_bottom,
            top_to_bottom_devices: top_to_bottom_devices.into_iter().collect(),
            left_to_right_devices: left_to_right_devices.into_iter().collect(),
            ..Default::default()
        };
        // Its call, which its own run calls again.
        let part = match &cut.called {
            Some(called) => called.recorded(part),
            None => part,
        };
        parts.insert(name.clone(), part);
    }
    parts
}

/// Of each capacitor that the subtree of `cut` draws in part, some of its
/// units and not all, of `circuit`, in rows of capacitor units, the units
/// that it draws, sorted by the capacitor (`Part.units`): its own rows' and
/// those that its callees' parts, `parts`, count, a callee that draws one
/// whole all of its units. A capacitor that it draws every unit of, or
/// more, has none, as it stands whole in the cut; the call tree holds a
/// capacitor's units to its multiplier (`cuts::Tree::check_planned`).
fn subtree_units(cut: &Cut, parts: &BTreeMap<String, Part>, circuit: &Circuit) -> Vec<Units> {
    let callees: Vec<&Part> = cut.calls.iter().map(|call| &parts[&call.subcell]).collect();
    // Each capacitor that its own rows of units or a callee's part counts.
    let mut counted: BTreeMap<&str, i64> = BTreeMap::new();
    for units in &cut.units {
        *counted.entry(units.name.as_str()).or_default() += units.count;
    }
    for callee in &callees {
        for units in &callee.units {
            *counted.entry(units.device.as_str()).or_default() += units.count;
        }
    }
    let mut found = Vec::new();
    for (device, mut count) in counted {
        let Some(capacitor) = circuit.devices.get(device).and_then(|d| d.capacitor) else {
            continue;
        };
        // A callee that draws it whole, all of its units.
        for callee in &callees {
            let whole = !callee.units.iter().any(|u| u.device == device)
                && callee.devices.iter().any(|d| d == device);
            if whole {
                count = count.saturating_add(capacitor.multiplier);
            }
        }
        if count < capacitor.multiplier {
            found.push(Units {
                device: device.to_string(),
                count,
                ..Default::default()
            });
        }
    }
    found
}

/// The members of each pair of `circuit`'s that the subtree of `cut`, of
/// `axis`, draws in part, some units of a member (`units`, its part's), and
/// pictures about its axis, both members, sorted (`Part.pictured`): its own
/// rows of capacitor units that draw a member each have an axis, and each
/// callee, of `parts`, whose subtree draws one pictures the pair, alone in
/// its row of cells and turned no quarter; at least one of the two draws a
/// member. The parent asks it of every drawing that draws units of a member
/// (rows/inputs.rs), and the call tree that each draws as many of each
/// member (`cuts::Tree::check_planned`).
fn pictured(
    cut: &Cut,
    axis: bool,
    units: &[Units],
    parts: &BTreeMap<String, Part>,
    circuit: &Circuit,
) -> Vec<String> {
    let mut found = BTreeSet::new();
    if !axis {
        return Vec::new();
    }
    for (a, b) in &circuit.pairs {
        let members = [a.as_str(), b.as_str()];
        // Drawn in part here, some units of a member and not all.
        if !units.iter().any(|u| members.contains(&u.device.as_str())) {
            continue;
        }
        let own = cut.units.iter().any(|u| members.contains(&u.name.as_str()));
        let own_pictures = !members.iter().any(|m| cut.unmirrored.contains(*m));
        let mut callees = 0;
        let mut callees_picture = true;
        for call in &cut.calls {
            let callee = &parts[&call.subcell];
            let draws = (callee.units.iter()).any(|u| members.contains(&u.device.as_str()))
                || (callee.devices.iter()).any(|d| members.contains(&d.as_str()));
            if !draws {
                continue;
            }
            callees += 1;
            let alone = !cut.among.iter().any(|a| a.subcells.contains(&call.subcell));
            let pictures = members
                .iter()
                .all(|m| callee.pictured.iter().any(|p| p == m));
            callees_picture &= pictures && alone && call.turn % 180 == 0;
        }
        if (own || callees > 0) && own_pictures && callees_picture {
            found.insert(a.clone());
            found.insert(b.clone());
        }
    }
    found.into_iter().collect()
}

/// `units`, a part's, by device.
fn counted(units: &[Units]) -> BTreeMap<&str, i64> {
    units.iter().map(|u| (u.device.as_str(), u.count)).collect()
}

/// The nets of the rails of the cuts outside the subcell `name`'s, those of
/// the block's own layout and of each subcell that neither it nor its
/// callees, at every level, are, each with the cut that has it first, in
/// words: the block's own layout first, then the subcells by name.
fn rails_outside(
    name: &str,
    block: &Cut,
    cuts: &BTreeMap<String, Cut>,
) -> BTreeMap<String, String> {
    // The subcell and its callees, at every level.
    let mut within: BTreeSet<&str> = BTreeSet::new();
    let mut pending = vec![name];
    while let Some(at) = pending.pop() {
        if within.insert(at) {
            let callees = cuts.get(at).map(|cut| &cut.calls[..]).unwrap_or(&[]);
            pending.extend(callees.iter().map(|c| c.subcell.as_str()));
        }
    }
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let layouts = std::iter::once(("the block's own layout".to_string(), block)).chain(
        cuts.iter()
            .filter(|(other, _)| !within.contains(other.as_str()))
            .map(|(other, cut)| (format!("the subcell `{other}`"), cut)),
    );
    for (layout, cut) in layouts {
        for net in &cut.rails {
            found.entry(net.clone()).or_insert_with(|| layout.clone());
        }
    }
    found
}

#[cfg(test)]
#[path = "plan_tests.rs"]
mod tests;
