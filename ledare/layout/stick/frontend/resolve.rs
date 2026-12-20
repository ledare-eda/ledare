// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `resolve`: a document in one variant, its references resolved to the
//! definitions that exist there and its formulas to their values, checked
//! against the variant's schematic and PDK (stick_format.md, "Each variant
//! checks"), as a [`Variant`].
//!
//! It works in two passes and then checks. The first finds every definition
//! of a thing and whether it exists, and gives each that exists its [`Id`],
//! so that a reference finds its thing wherever the text defines it. The
//! second builds the `Variant`, resolving each reference and taking each
//! formula's value, and checks what it reads against the schematic: nets,
//! devices, patterns, and the counted references. The checks of
//! [`crate::checks`] and [`crate::symmetry`] read the `Variant` that it
//! builds. A subcell's layout is built and checked so too, in its own
//! scope, with its own switches, against its part (`crate::parts`), as a
//! `Variant` of its own in [`Variant::subcells`].

use std::collections::{BTreeMap, BTreeSet};

use formulas::{Diagnostic, Values};
use rows::declarations;
use rows::text::Value;

use crate::checks;
use crate::document::kinds::{self, Kind, RefKind};
use crate::document::types::{self, BoolOrValue, FormulaType};
use crate::document::{self as doc, Document, Labelled, Ref, Span, Spanned};
use crate::evaluate::Switches;
use crate::facts::{DeviceKind, Facts};
use crate::parts;
use crate::symmetry;
use crate::variant::*;

/// The document in the variant of `switches` and `values`, the block's own
/// layout and each subcell's of its call tree there, which
/// [`crate::switches`] and [`crate::evaluate`] give for one variant, its
/// parameters and its PDK, and whose schematic and PDK `facts` hold. Or
/// every check that it fails there, each a diagnostic at its place.
///
/// Each subcell of the call tree in the variant is built in its own scope,
/// its part found from the whole call tree's drawings there
/// ([`parts::Part::of`]), and its layout checked with the part's ports as
/// the ports ([`Facts::of_part`]), the subcells that it calls before it, so
/// that the row of cells that calls one takes its exports as its contacts,
/// in a subcell's layout as in the block's; and the call tree is checked
/// whole (`parts::check_tree`), and which diagram draws the devices that
/// each `same_metal` names (`parts::unrowed_same_metal`). A subcell whose call a `when` drops isn't
/// drawn there, nor are those that it calls, and nothing of them is
/// checked.
///
/// A diagnostic doesn't know the variant's name, which the caller gives it:
/// its `variants` are empty.
pub fn resolve(
    document: &Document,
    switches: &Switches,
    values: &Values,
    facts: &Facts,
) -> Result<Variant, Vec<Diagnostic>> {
    let mut exports: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut subcell_interfaces: BTreeMap<String, checks::SubcellInterfaceInfo> = BTreeMap::new();
    let mut diagnostics = Vec::new();
    let tree = parts_of(document, switches, values, facts);
    let mut finalized_parts: Vec<parts::Part> = tree.found.iter().map(|f| f.part.clone()).collect();
    let mut checked_variants: BTreeMap<usize, Variant> = BTreeMap::new();
    for &k in &tree.order {
        let found = &tree.found[k];
        let subcell = &document.subcells[found.index];
        let callees = called(&finalized_parts, &finalized_parts[k].subcells);
        let variant = if found.refused.is_empty() {
            let (mut variant, refused) = checked(
                &subcell.layout,
                switches.subcell(found.index),
                values,
                &facts.of_part(&finalized_parts[k].ports),
                &exports,
                &subcell_interfaces,
                Some(&finalized_parts[k]),
                &callees,
            );
            diagnostics.extend(refused);
            diagnostics.extend(symmetry::subcell_capacitor_pairs(&variant));
            let callee_refs: Vec<&parts::Part> = callees.iter().collect();
            finalized_parts[k].top_to_bottom_devices =
                parts::checked_top_to_bottom_devices(&variant, &callee_refs, facts);
            variant.part = Some(finalized_parts[k].clone());
            variant
        } else {
            diagnostics.extend(found.refused.iter().cloned());
            let mut built = found.built.clone();
            built.part = Some(finalized_parts[k].clone());
            built.callees = callees;
            built
        };
        exports.insert(subcell.name.value.clone(), variant.exports());
        subcell_interfaces.insert(
            subcell.name.value.clone(),
            checks::SubcellInterfaceInfo::from_variant(&variant),
        );
        checked_variants.insert(k, variant);
    }
    let subcells: Vec<Subcell> = tree
        .found
        .into_iter()
        .zip(finalized_parts.clone())
        .enumerate()
        .map(|(k, (found, part))| Subcell {
            name: document.subcells[found.index].name.value.clone(),
            variant: checked_variants.remove(&k).unwrap_or(found.built),
            level: found.level,
            part,
        })
        .collect();
    let level_1: Vec<String> = (subcells.iter())
        .filter(|s| s.level == 1)
        .map(|s| s.name.clone())
        .collect();
    let block_callees = called(&finalized_parts, &level_1);
    let (mut variant, found) = checked(
        &document.layout,
        switches.block(),
        values,
        facts,
        &exports,
        &subcell_interfaces,
        None,
        &block_callees,
    );
    diagnostics.extend(found);
    diagnostics.extend(parts::unrowed_same_metal(&variant, &subcells, facts));
    if diagnostics.is_empty() {
        diagnostics.extend(parts::check_tree(document, &variant, &subcells, facts));
    }
    if diagnostics.is_empty() {
        diagnostics.extend(checks::ports_pinned(&variant, facts, document.layout.range));
    }
    variant.subcells = subcells;
    if diagnostics.is_empty() {
        return Ok(variant);
    }
    Err(sorted(diagnostics))
}

/// Of `parts`, those of the subcells `names`, sorted by name.
fn called(parts: &[parts::Part], names: &[String]) -> Vec<parts::Part> {
    let mut found: Vec<parts::Part> = (parts.iter())
        .filter(|p| names.contains(&p.name))
        .cloned()
        .collect();
    found.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// A subcell of the call tree in a variant, built in its own scope, and its
/// part.
struct Found {
    /// Its index in [`Document::subcells`].
    index: usize,
    /// Its level: 1 where the block's own layout calls it, k + 1 where a
    /// subcell of level k does.
    level: usize,
    /// Its part.
    part: parts::Part,
    /// Its layout, built without the checks.
    built: Variant,
    /// What building it refuses.
    refused: Vec<Diagnostic>,
}

/// The subcells of a call tree in a variant ([`parts_of`]).
struct Tree {
    /// Each, in the order of the text.
    found: Vec<Found>,
    /// Their positions in `found`, each subcell after those that it calls,
    /// so that its callees' exports are known where it is checked.
    order: Vec<usize>,
}

/// Each subcell of `document`'s call tree in the variant of `switches` and
/// `values` ([`parts::active`]), built in its own scope, with its level and
/// its part, found from the whole call tree's drawings there: the block's
/// own layout's, built too, and those of the subcells outside its cut carry
/// the nets that cross it on the other side ([`parts::metal_outside`]), and
/// the parts of the subcells that it calls, found first, what it owns
/// through them and their pins.
fn parts_of(document: &Document, switches: &Switches, values: &Values, facts: &Facts) -> Tree {
    let none = BTreeMap::new();
    let active = parts::active(document, switches);
    let scopes: Vec<(usize, Variant, Vec<Diagnostic>)> = document
        .subcells
        .iter()
        .enumerate()
        .filter(|(_, subcell)| active.contains(&subcell.name.value))
        .map(|(index, subcell)| {
            let (variant, refused) = built(
                &subcell.layout,
                switches.subcell(index),
                values,
                facts,
                &none,
            );
            (index, variant, refused)
        })
        .collect();
    if scopes.is_empty() {
        return Tree {
            found: Vec::new(),
            order: Vec::new(),
        };
    }
    // The block's own layout's metal, which the contacts that it takes on
    // its rows of cells don't change, nor a subcell's.
    let (block, _) = built(&document.layout, switches.block(), values, facts, &none);
    let drawings: Vec<(&str, &Variant)> = scopes
        .iter()
        .map(|(index, variant, _)| (document.subcells[*index].name.value.as_str(), variant))
        .collect();
    let position: BTreeMap<&str, usize> = drawings
        .iter()
        .enumerate()
        .map(|(k, (name, _))| (*name, k))
        .collect();
    let calls: Vec<Vec<usize>> = drawings
        .iter()
        .map(|(_, variant)| {
            parts::callees(variant)
                .iter()
                .filter_map(|callee| position.get(callee.as_str()).copied())
                .collect()
        })
        .collect();
    // The order in which each subcell comes after those that it calls: a
    // walk from the block's own layout's calls, which reading holds to a
    // tree.
    let mut seen: Vec<bool> = vec![false; drawings.len()];
    let mut order: Vec<usize> = Vec::with_capacity(drawings.len());
    let roots: Vec<usize> = parts::callees(&block)
        .iter()
        .filter_map(|callee| position.get(callee.as_str()).copied())
        .collect();
    let mut pending: Vec<(usize, bool)> = roots.iter().rev().map(|&k| (k, false)).collect();
    while let Some((k, done)) = pending.pop() {
        if done {
            order.push(k);
            continue;
        }
        if seen[k] {
            continue;
        }
        seen[k] = true;
        pending.push((k, true));
        pending.extend(calls[k].iter().rev().map(|&c| (c, false)));
    }
    // A subcell that no walk reached, which a call tree that reads can't
    // hold, keeps its place, so that what fails says so.
    for (k, _) in seen.iter().enumerate().filter(|(_, seen)| !**seen) {
        order.push(k);
    }
    // Each subcell's level, the file's, which the block's depth bounds
    // ([`parts::levels`], the crate `cuts`' map, as `parts::beyond` reads
    // it), the same in every variant that draws it; 1 for one that no call
    // reaches, which reading refuses.
    let file = parts::levels(document);
    let levels: Vec<usize> = drawings
        .iter()
        .map(|(name, _)| file.get(*name).map_or(1, |&(level, _)| level))
        .collect();
    // Each part after its callees', and the drawings inside its cut, itself
    // and its callees' at every level, whose metal is its own.
    let mut parts: Vec<Option<parts::Part>> = vec![None; drawings.len()];
    let mut inside: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); drawings.len()];
    for &k in &order {
        let (name, variant) = drawings[k];
        let mut within: BTreeSet<&str> = BTreeSet::from([name]);
        for &c in &calls[k] {
            within.extend(inside[c].iter().copied());
        }
        let callees: Vec<&parts::Part> =
            calls[k].iter().filter_map(|&c| parts[c].as_ref()).collect();
        let metal = parts::metal_outside(&within, &block, &drawings);
        let part = parts::Part::of(name, variant, &callees, facts, &metal);
        parts[k] = Some(part);
        inside[k] = within;
    }
    let found = scopes
        .into_iter()
        .zip(parts)
        .zip(levels)
        .map(|(((index, built, refused), part), level)| Found {
            index,
            level,
            part: part.unwrap_or_default(),
            built,
            refused,
        })
        .collect();
    Tree { found, order }
}

/// What a derived source is a scope of (stick_format.md, "Subcells";
/// [`crate::print::derived`]), which [`resolve_derived`] resolves it as.
#[derive(Clone, Copy, Debug)]
pub enum Scope<'a> {
    /// The block's own layout, which calls the subcells whose parts these
    /// are, each defined in another file, read by [`crate::read_derived`]:
    /// a row of cells that calls one takes its part's ports as its
    /// contacts, which are its pins (`parts::check_tree`). A row that
    /// exists in the variant and calls a subcell of no part given is
    /// refused.
    Block(&'a [parts::Part]),
    /// The subcell whose part this is, and the parts of the subcells that it
    /// calls, the level below its own, as the block's own layout takes
    /// those of level 1: its boundary, the nets that cross its cut, is the
    /// part's, which the whole file's front end found from the whole call
    /// tree, and which its derived source alone can't.
    Subcell(&'a parts::Part, &'a [parts::Part]),
}

/// A refusal of each row of cells of `variant` that calls a subcell whose
/// part isn't among those that `exports` hold the pins of, though its row
/// exists in the variant: a derived source's callees are given apart.
fn ungiven(variant: &Variant, exports: &BTreeMap<String, Vec<String>>) -> Vec<Diagnostic> {
    let mut found = Vec::new();
    for thing in &variant.things {
        if let Def::Cells(Cells {
            subcell: Some(name),
            ..
        }) = &thing.def
            && !exports.contains_key(name)
        {
            found.push(Diagnostic::new(
                thing.range,
                format!(
                    "this row of cells calls the subcell `{name}`, whose part isn't given, though \
                     its row exists in the variant"
                ),
            ));
        }
    }
    found
}

/// The derived source `document` of the scope `scope` in the variant of
/// `switches` and `values`, of the block whose schematic and PDK `facts`
/// hold, resolved as the whole file's [`resolve`] resolves that scope: a
/// subcell's against its part's ports, and each scope's rows of cells with
/// their callees' pins. Or every check that it fails there, each a
/// diagnostic at its place in the derived source. A subcell's derived
/// source that draws other devices or instances than its part owns, its
/// callees' among them, or other units of a capacitor that it draws in
/// part, or pictures other pairs so, or calls other subcells, or has
/// another axis, or pins other nets than its part's ports, is refused too,
/// as the two would be different cuts.
pub fn resolve_derived(
    document: &Document,
    switches: &Switches,
    values: &Values,
    facts: &Facts,
    scope: Scope,
) -> Result<Variant, Vec<Diagnostic>> {
    let pins = |callees: &[parts::Part]| -> BTreeMap<String, Vec<String>> {
        callees
            .iter()
            .map(|part| (part.name.clone(), part.ports.clone()))
            .collect()
    };
    let (variant, diagnostics) = match scope {
        Scope::Block(callees) => {
            let exports = pins(callees);
            let no_subcell_ifaces = BTreeMap::new();
            let (variant, mut diagnostics) = checked(
                &document.layout,
                switches.block(),
                values,
                facts,
                &exports,
                &no_subcell_ifaces,
                None,
                callees,
            );
            diagnostics.extend(ungiven(&variant, &exports));
            // Its `same_metal`'s devices: its own rows' or its callees'; and
            // the blocks whose groups its statements name by path: those
            // that it places, itself or through its callees.
            diagnostics.extend(parts::unrowed_same_metal_derived(
                &variant, None, callees, facts,
            ));
            let called: Vec<&parts::Part> = callees.iter().collect();
            diagnostics.extend(parts::unplaced_paths(
                "the block's own layout",
                &variant,
                &parts::placed(&variant, &called),
            ));
            if diagnostics.is_empty() {
                diagnostics.extend(checks::ports_pinned(&variant, facts, document.layout.range));
            }
            (variant, diagnostics)
        }
        Scope::Subcell(part, callees) => {
            let exports = pins(callees);
            let no_subcell_ifaces = BTreeMap::new();
            let (variant, mut diagnostics) = checked(
                &document.layout,
                switches.block(),
                values,
                &facts.of_part(&part.ports),
                &exports,
                &no_subcell_ifaces,
                Some(part),
                callees,
            );
            diagnostics.extend(ungiven(&variant, &exports));
            diagnostics.extend(symmetry::subcell_capacitor_pairs(&variant));
            // Its `same_metal`'s devices: its own rows' alone; and the
            // blocks whose groups its statements name by path: those that
            // it places, itself or through its callees.
            diagnostics.extend(parts::unrowed_same_metal_derived(
                &variant,
                Some(&part.name),
                callees,
                facts,
            ));
            diagnostics.extend(parts::unplaced_paths(
                &format!("the subcell `{}`", part.name),
                &variant,
                &part.instances,
            ));
            if diagnostics.is_empty() {
                // What it owns and its axis, and the units that it draws of
                // each capacitor drawn in part and the pairs that it
                // pictures so, which its drawing and its callees' parts
                // alone give.
                let callees: Vec<&parts::Part> = callees.iter().collect();
                let drawn =
                    parts::Part::of(&part.name, &variant, &callees, facts, &BTreeMap::new());
                let owned = |p: &parts::Part| {
                    (
                        p.devices.clone(),
                        p.instances.clone(),
                        p.subcells.clone(),
                        p.axis,
                        p.units.clone(),
                        p.pictured.clone(),
                        p.top_to_bottom,
                        p.top_to_bottom_devices.clone(),
                        p.left_to_right_devices.clone(),
                    )
                };
                if owned(&drawn) != owned(part) {
                    diagnostics.push(Diagnostic::new(
                        document.layout.range,
                        format!(
                            "the derived source of the subcell `{}` draws another part than \
                             the file's: {:?}, where the file's front end found {:?}",
                            part.name,
                            owned(&drawn),
                            owned(part)
                        ),
                    ));
                }
                // Its pins are its part's ports, as the file's front end
                // holds them (`parts::check_tree`).
                let pins = variant.exports();
                if pins != part.ports {
                    diagnostics.push(Diagnostic::new(
                        document.layout.range,
                        format!(
                            "the derived source of the subcell `{}` pins {pins:?}, where its \
                             part's ports, the nets that cross its cut, are {:?}",
                            part.name, part.ports
                        ),
                    ));
                }
            }
            (variant, diagnostics)
        }
    };
    if diagnostics.is_empty() {
        return Ok(variant);
    }
    Err(sorted(diagnostics))
}

/// The nets of each of `document`'s subcells' pins in the variant of
/// `switches` and `values`, by its name, as `resolve` gives them to the rows
/// of cells that call them: each subcell of the call tree there built in
/// its own scope and against its part's ports, after those that it calls,
/// whose pins its rows of cells take, whatever its checks say.
pub(crate) fn exports(
    document: &Document,
    switches: &Switches,
    values: &Values,
    facts: &Facts,
) -> BTreeMap<String, Vec<String>> {
    let tree = parts_of(document, switches, values, facts);
    let mut exports = BTreeMap::new();
    for &k in &tree.order {
        let found = &tree.found[k];
        let subcell = &document.subcells[found.index];
        let (variant, _) = built(
            &subcell.layout,
            switches.subcell(found.index),
            values,
            &facts.of_part(&found.part.ports),
            &exports,
        );
        exports.insert(subcell.name.value.clone(), variant.exports());
    }
    exports
}

/// The variant of `layout`, of one scope, built and checked, and what its
/// building and its checks refuse: `exports` are the nets of each
/// subcell's pins, by its name, which the rows of cells that call it take as
/// their contacts.
#[allow(clippy::too_many_arguments)]
fn checked(
    layout: &doc::Layout,
    switches: &formulas::Switches,
    values: &Values,
    facts: &Facts,
    exports: &BTreeMap<String, Vec<String>>,
    subcell_interfaces: &BTreeMap<String, checks::SubcellInterfaceInfo>,
    part: Option<&parts::Part>,
    callees: &[parts::Part],
) -> (Variant, Vec<Diagnostic>) {
    let (mut variant, mut diagnostics) = built(layout, switches, values, facts, exports);
    variant.part = part.cloned();
    variant.callees = callees.to_vec();
    variant.callees.sort_by(|a, b| a.name.cmp(&b.name));
    if diagnostics.is_empty() {
        // The symmetry statements are judged first, so that the checks read
        // their images: `clear` places a wire's free end where its image
        // puts it.
        let checked = symmetry::check(&variant, facts);
        diagnostics.extend(checked.diagnostics);
        variant.unpaired = checked.unpaired;
        let frames = variant.frames.clone();
        for (frame, judged) in frames.into_iter().zip(checked.judged) {
            if let Def::Frame(frame) = &mut variant.things[frame.index()].def {
                for (symmetry, judged) in frame.symmetry.iter_mut().zip(judged) {
                    symmetry.judged = judged;
                }
            }
        }
        diagnostics.extend(checks::check_with_subcells(
            &variant,
            facts,
            subcell_interfaces,
        ));
        diagnostics.extend(symmetry::unit_images(&variant));
        diagnostics.extend(symmetry::resistor_images(&variant));
    }
    if diagnostics.is_empty() {
        variant.bound = checks::bound(&variant, facts);
    }
    (variant, diagnostics)
}

/// The document's entries that exist in the variant of `switches` and
/// `values`, built into a [`Variant`] without the checks that read it, the
/// symmetry statements' and the written order's (`checks` and `symmetry`),
/// so with no unpaired points, judgements or bound pairs. Or what building
/// it refuses: what doesn't exist, or is counted otherwise than once. The
/// track edits judge a merge on it (`edit`), on a document that an earlier
/// edit of their sequence may have left asymmetric.
///
/// `exports` are the nets of each subcell's pins, by its name, as
/// [`exports`] gives them, which a row of cells that calls it takes as its
/// contacts.
pub(crate) fn build(
    layout: &doc::Layout,
    switches: &formulas::Switches,
    values: &Values,
    facts: &Facts,
    exports: &BTreeMap<String, Vec<String>>,
) -> Result<Variant, Vec<Diagnostic>> {
    let (variant, diagnostics) = built(layout, switches, values, facts, exports);
    if diagnostics.is_empty() {
        Ok(variant)
    } else {
        Err(sorted(diagnostics))
    }
}

/// The variant built, and what building it refuses.
fn built(
    layout: &doc::Layout,
    switches: &formulas::Switches,
    values: &Values,
    facts: &Facts,
    exports: &BTreeMap<String, Vec<String>>,
) -> (Variant, Vec<Diagnostic>) {
    let mut builder = Builder {
        switches,
        exports,
        values,
        facts,
        slots: Vec::new(),
        by_range: BTreeMap::new(),
        labels: BTreeMap::new(),
        joins: BTreeMap::new(),
        things: Vec::new(),
        rings: Vec::new(),
        bodies: BTreeMap::new(),
        placed: BTreeMap::new(),
        placing: None,
        strap_pins: BTreeSet::new(),
        frame_exists: true,
        diagnostics: Vec::new(),
    };
    builder.collect(layout);
    let variant = builder.build(layout);
    (variant, std::mem::take(&mut builder.diagnostics))
}

/// `diagnostics` in the order of the text, each once.
fn sorted(mut diagnostics: Vec<Diagnostic>) -> Vec<Diagnostic> {
    diagnostics.sort_by(|a, b| {
        (a.range.start, a.range.end, &a.message).cmp(&(b.range.start, b.range.end, &b.message))
    });
    diagnostics.dedup();
    diagnostics
}

/// A definition of a thing, whether it exists or not.
struct Slot {
    kind: Kind,
    label: Option<Spanned<String>>,
    /// Its `Id`, where it exists.
    id: Option<Id>,
}

/// A thing that exists, as the passes build it: its label, its range, its
/// frame, and its definition once the second pass reaches it.
type Pending = (Option<String>, Span, Option<usize>, Option<Def>);

struct Builder<'a> {
    switches: &'a formulas::Switches,
    /// The nets of each subcell's pins, by its name.
    exports: &'a BTreeMap<String, Vec<String>>,
    values: &'a Values,
    facts: &'a Facts,
    slots: Vec<Slot>,
    /// Each definition's slot, by its range.
    by_range: BTreeMap<Span, usize>,
    /// Each label's definitions' slots, in the order of the text.
    labels: BTreeMap<String, Vec<usize>>,
    /// The labels of joins that make no thing, a join on contacts or gate
    /// straps or a strap's landing on a rail, which `no_end_pads`' `at`
    /// names: each definition's place, whether it exists and its net, in
    /// the order of the text.
    joins: BTreeMap<String, Vec<(Span, bool, String)>>,
    /// The things that exist, by `Id`: their label, range and frame, and
    /// their definition once the second pass builds it.
    things: Vec<Pending>,
    /// The rings of the frame being built: each bottom rail, the top that it
    /// names, and where.
    rings: Vec<(Id, Id, Span)>,
    /// The passive rows' bodies of the frame being built, each with what
    /// its row is: "a row of resistors'" or "a row of a diode's".
    bodies: BTreeMap<Id, &'static str>,
    /// The instances that the rows of cells built so far place, each with
    /// its row's pattern's place.
    placed: BTreeMap<String, Span>,
    /// The subcell that the row of cells being built places, which its
    /// `mirrored` and `turned` name as they would its instances.
    placing: Option<String>,
    /// The nets that a strap built so far pins, which a `pass_through`
    /// passes none of.
    strap_pins: BTreeSet<String>,
    /// Whether the frame that the first pass is in exists: one that
    /// doesn't takes every entry of its lists with it.
    frame_exists: bool,
    diagnostics: Vec<Diagnostic>,
}

/// The joins of an item, one or in brackets.
fn joins<J>(item: &doc::Item<J>) -> &[J] {
    match item {
        doc::Item::One(join) => std::slice::from_ref(join),
        doc::Item::Group(group) => &group.joins,
    }
}

impl<'a> Builder<'a> {
    fn fail(&mut self, range: Span, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(range, message));
    }

    /// Whether `entry` exists: its own `when` holds, and the frame that
    /// holds it exists.
    fn exists(&self, entry: &doc::Entry) -> bool {
        self.frame_exists && self.switches.exists(entry.when.as_ref()) == Some(true)
    }

    // ---- The first pass: each definition, and whether it exists ----

    /// Records a definition of `kind` at `range`, with `label`, which
    /// exists where `exists` holds, in frame `frame`.
    fn slot(
        &mut self,
        kind: Kind,
        label: &Option<Spanned<String>>,
        range: Span,
        exists: bool,
        frame: Option<usize>,
    ) {
        let id = exists.then(|| {
            let id = Id(self.things.len() as u32);
            self.things
                .push((label.as_ref().map(|l| l.value.clone()), range, frame, None));
            id
        });
        let index = self.slots.len();
        self.slots.push(Slot {
            kind,
            label: label.clone(),
            id,
        });
        self.by_range.insert(range, index);
        if let Some(label) = label {
            self.labels
                .entry(label.value.clone())
                .or_default()
                .push(index);
        }
    }

    fn collect(&mut self, layout: &doc::Layout) {
        // The rails' labels, which a strap's `via` may name.
        let rails: BTreeSet<&str> = layout
            .frames
            .iter()
            .flat_map(|frame| &frame.thing.rows)
            .filter_map(|entry| match entry {
                doc::RowsEntry::Rail(rail) => rail.label.as_ref(),
                doc::RowsEntry::Resistors(row) => row.thing.body.label.as_ref(),
                doc::RowsEntry::Diodes(row) => row.thing.body.label.as_ref(),
                _ => None,
            })
            .map(|label| label.value.as_str())
            .collect();
        // A frame's index is its place among the frames that exist, as
        // `Variant::frames` holds them.
        let mut index = 0;
        for frame in &layout.frames {
            self.frame_exists = true;
            self.frame_exists = self.exists(&frame.thing.entry);
            self.slot(
                Kind::Frame,
                &frame.label,
                frame.range,
                self.frame_exists,
                Some(index),
            );
            let f = &frame.thing;
            for entry in &f.columns {
                if let doc::ColumnsEntry::Column(column) = entry {
                    let exists = self.exists(&column.thing.entry);
                    self.slot(
                        Kind::Column,
                        &column.label,
                        column.range,
                        exists,
                        Some(index),
                    );
                }
            }
            for entry in &f.rows {
                match entry {
                    doc::RowsEntry::Row(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(Kind::Row, &row.label, row.range, exists, Some(index));
                        for track in row.thing.above.iter().chain(&row.thing.below) {
                            self.collect_track(track, exists, index);
                        }
                    }
                    doc::RowsEntry::Resistors(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(Kind::Resistors, &row.label, row.range, exists, Some(index));
                        let body = &row.thing.body;
                        let body_exists = exists && self.exists(&body.thing.entry);
                        self.slot(
                            Kind::Rail,
                            &body.label,
                            body.range,
                            body_exists,
                            Some(index),
                        );
                        self.collect_rail_vias(&body.thing, body_exists, Some(index));
                    }
                    doc::RowsEntry::Capacitors(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(Kind::Capacitors, &row.label, row.range, exists, Some(index));
                    }
                    doc::RowsEntry::CapacitorUnits(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(
                            Kind::CapacitorUnits,
                            &row.label,
                            row.range,
                            exists,
                            Some(index),
                        );
                    }
                    doc::RowsEntry::Diodes(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(Kind::Diodes, &row.label, row.range, exists, Some(index));
                        let body = &row.thing.body;
                        let body_exists = exists && self.exists(&body.thing.entry);
                        self.slot(
                            Kind::Rail,
                            &body.label,
                            body.range,
                            body_exists,
                            Some(index),
                        );
                        self.collect_rail_vias(&body.thing, body_exists, Some(index));
                    }
                    doc::RowsEntry::Cells(row) => {
                        let exists = self.exists(&row.thing.entry);
                        self.slot(Kind::Cells, &row.label, row.range, exists, Some(index));
                        for track in row.thing.above.iter().chain(&row.thing.below) {
                            self.collect_track(track, exists, index);
                        }
                    }
                    doc::RowsEntry::Rail(rail) => {
                        let exists = self.exists(&rail.thing.entry);
                        self.slot(Kind::Rail, &rail.label, rail.range, exists, Some(index));
                        self.collect_rail_vias(&rail.thing, exists, Some(index));
                    }
                    doc::RowsEntry::Track(track) => {
                        self.collect_track(track, self.frame_exists, index)
                    }
                }
            }
            for strap in &f.straps {
                let exists = self.frame_exists && self.exists(&strap.entry);
                if strap.label.is_some() {
                    self.slot(Kind::Strap, &strap.label, strap.range, exists, Some(index));
                }
                self.collect_strap_vias(strap, Some(index), &rails);
            }
            for symmetry in &f.symmetry {
                if symmetry.label.is_some() {
                    let exists = self.frame_exists && self.exists(&symmetry.entry);
                    self.slot(
                        Kind::Mirror,
                        &symmetry.label,
                        symmetry.range,
                        exists,
                        Some(index),
                    );
                }
            }
            if self.frame_exists {
                index += 1;
            }
        }
        self.frame_exists = true;
        for strap in &layout.straps {
            if strap.label.is_some() {
                let exists = self.exists(&strap.entry);
                self.slot(Kind::Strap, &strap.label, strap.range, exists, None);
            }
            self.collect_strap_vias(strap, None, &rails);
        }
        // At most one of a label's definitions exists in a variant, across both
        // things (columns, wires, vias, ...) and labelled joins.
        let names: BTreeSet<String> = self
            .joins
            .keys()
            .chain(self.labels.keys())
            .cloned()
            .collect();
        for name in names {
            let mut existing: Vec<Span> = Vec::new();
            if let Some(joins) = self.joins.get(&name) {
                existing.extend(joins.iter().filter(|j| j.1).map(|j| j.0));
            }
            if let Some(slots) = self.labels.get(&name) {
                existing.extend(
                    slots
                        .iter()
                        .map(|&s| &self.slots[s])
                        .filter(|s| s.id.is_some())
                        .map(|s| s.label.as_ref().map_or(Span::default(), |l| l.range)),
                );
            }
            if existing.len() > 1 {
                existing.sort_by_key(|r| (r.start, r.end));
                for range in existing.iter().skip(1) {
                    self.diagnostics.push(Diagnostic::new(
                        *range,
                        format!(
                            "`{name}` has {} definitions that exist in this variant, where at \
                             most one of a label's may",
                            existing.len()
                        ),
                    ));
                }
            }
        }
    }

    fn collect_track(&mut self, track: &Labelled<doc::Track>, within: bool, frame: usize) {
        let exists = within && self.exists(&track.thing.entry);
        self.slot(Kind::Track, &track.label, track.range, exists, Some(frame));
        for wire in &track.thing.wires {
            let wire_exists = exists && self.exists(&wire.thing.entry);
            self.slot(
                Kind::Wire,
                &wire.label,
                wire.range,
                wire_exists,
                Some(frame),
            );
            for item in &wire.thing.joins {
                for join in joins(item) {
                    match join {
                        doc::Join::Via(via) => {
                            self.slot(Kind::Via, &via.label, via.range, wire_exists, Some(frame));
                        }
                        doc::Join::Contacts(c) => {
                            self.labelled_join(&c.label, c.range, wire_exists, &c.net.value);
                        }
                        doc::Join::Gate(g) => {
                            self.labelled_join(&g.label, g.range, wire_exists, &g.net.value);
                        }
                        doc::Join::Column(_) | doc::Join::End(_) => {}
                    }
                }
            }
        }
    }

    fn collect_rail_vias(&mut self, rail: &doc::Rail, exists: bool, frame: Option<usize>) {
        for join in &rail.joins {
            if let doc::RailJoin::Via(via) = join {
                self.slot(Kind::Via, &via.label, via.range, exists, frame);
            }
        }
    }

    /// A strap's vias of columns; a `via` of a rail, one of `rails`, is the
    /// strap's landing on it, no thing of its own, whose label, as a join's
    /// on contacts or gate straps, only `no_end_pads`' `at` names.
    fn collect_strap_vias(
        &mut self,
        strap: &doc::Strap,
        frame: Option<usize>,
        rails: &BTreeSet<&str>,
    ) {
        let exists = self.exists(&strap.entry);
        let net = strap.net.value.as_str();
        for item in &strap.joins {
            for join in joins(item) {
                match join {
                    doc::StrapJoin::Via(via) if rails.contains(via.thing.column.name.as_str()) => {
                        self.labelled_join(&via.label, via.range, exists, net);
                    }
                    doc::StrapJoin::Via(via) => {
                        self.slot(Kind::Via, &via.label, via.range, exists, frame);
                    }
                    doc::StrapJoin::Contacts(c) => {
                        self.labelled_join(&c.label, c.range, exists, &c.net.value);
                    }
                    doc::StrapJoin::Gate(g) => {
                        self.labelled_join(&g.label, g.range, exists, &g.net.value);
                    }
                    doc::StrapJoin::Name(_) => {}
                }
            }
        }
    }

    /// Whether `name` labels a join that makes no thing, a strap's landing
    /// on a rail among them, that exists in this variant: a label may name
    /// a landing in one variant and a via in another, which `left_of`,
    /// `above` and `most_gap` take there.
    fn landing_here(&self, name: &str) -> bool {
        self.joins
            .get(name)
            .is_some_and(|joins| joins.iter().any(|&(_, exists, _)| exists))
    }

    /// Records a join's `label` that makes no thing, a join on contacts or
    /// gate straps or a strap's landing on a rail, at `range`, on `net`.
    fn labelled_join(
        &mut self,
        label: &Option<Spanned<String>>,
        range: Span,
        exists: bool,
        net: &str,
    ) {
        if let Some(label) = label {
            self.joins.entry(label.value.clone()).or_default().push((
                range,
                exists,
                net.to_string(),
            ));
        }
    }

    // ---- The second pass: the variant ----

    /// The `Id` of the definition at `range`, which exists.
    fn defined(&self, range: Span) -> Id {
        self.slots[self.by_range[&range]]
            .id
            .expect("a definition that the second pass reaches exists")
    }

    fn define(&mut self, id: Id, def: Def) {
        self.things[id.index()].3 = Some(def);
    }

    /// A new via thing, for a join that writes a column's bare name.
    fn bare_via(&mut self, range: Span, frame: Option<usize>, via: Via) -> Id {
        let id = Id(self.things.len() as u32);
        self.things.push((None, range, frame, Some(Def::Via(via))));
        id
    }

    /// The thing that `reference` names, which exists; a diagnostic where
    /// none of its definitions exists.
    fn reference<K: RefKind>(&mut self, reference: &Ref<K>) -> Option<Id> {
        let slots = self
            .labels
            .get(&reference.name)
            .cloned()
            .unwrap_or_default();
        if let Some(id) = slots.iter().find_map(|&s| self.slots[s].id) {
            return Some(id);
        }
        let kind = slots
            .first()
            .map_or("thing", |&s| self.slots[s].kind.word());
        self.fail(
            reference.range,
            format!(
                "`{}` names a {kind} that doesn't exist in this variant",
                reference.name
            ),
        );
        None
    }

    /// The join that `reference`, of `no_end_pads`' `at`, names, which
    /// exists: a via's thing, or a join that makes none by its place; a
    /// diagnostic where none of its definitions exists.
    fn released(&mut self, reference: &Ref<kinds::Released>) -> Option<Released> {
        if let Some(joins) = self.joins.get(&reference.name) {
            if let Some((range, _, net)) = joins.iter().find(|j| j.1) {
                return Some(Released::Join {
                    range: *range,
                    net: net.clone(),
                });
            }
            if let Some(id) = self
                .labels
                .get(&reference.name)
                .and_then(|slots| slots.iter().find_map(|&s| self.slots[s].id))
            {
                return Some(Released::Via(id));
            }
            self.fail(
                reference.range,
                format!(
                    "`{}` names a join that doesn't exist in this variant",
                    reference.name
                ),
            );
            return None;
        }
        self.reference(reference).map(Released::Via)
    }

    /// The net of the join that `released` names: a via's, its column's.
    fn released_net(&self, released: &Released) -> String {
        match released {
            Released::Join { net, .. } => net.clone(),
            Released::Via(id) => match &self.things[id.index()].3 {
                Some(Def::Via(via)) => match &self.things[via.column.index()].3 {
                    Some(Def::Column(column)) => column.net.clone(),
                    _ => String::new(),
                },
                _ => String::new(),
            },
        }
    }

    /// The kind of the thing `id`, from its slot.
    fn kind_of(&self, id: Id) -> Kind {
        self.slots
            .iter()
            .find(|s| s.id == Some(id))
            .map_or(Kind::Via, |s| s.kind)
    }

    /// The value of a formula of an entry that exists.
    fn value<T: FormulaType>(&mut self, formula: &doc::Formula<T>) -> Option<T::Value> {
        let value = self.values.get(formula).map(|e| e.value);
        if value.is_none() {
            self.fail(
                formula.node.range,
                "this formula has no value in this variant: its values aren't the variant's",
            );
        }
        value
    }

    /// The value of a keyword that may be left out: `None` where it is left
    /// out or `None`, and its default holds.
    fn keyword<T: FormulaType>(
        &mut self,
        formula: &Option<doc::Formula<Option<T>>>,
    ) -> Option<T::Value> {
        formula.as_ref().and_then(|f| self.value(f)).flatten()
    }

    fn net(&mut self, net: &Spanned<String>) -> String {
        self.net_value(&net.value, net.range);
        net.value.clone()
    }

    /// Checks that `net` is a net of the schematic, refusing any other in
    /// the drawing's words, "<module> has no net '<net>'"
    /// ([`Facts::net_problem`]).
    fn net_value(&mut self, net: &str, range: Span) -> bool {
        let Some(wrong) = self.facts.net_problem(net) else {
            return true;
        };
        self.fail(range, wrong);
        false
    }

    fn nets(&mut self, nets: Vec<String>, range: Span) -> Vec<String> {
        for net in &nets {
            self.net_value(net, range);
        }
        nets
    }

    fn devices(&mut self, devices: Vec<String>, range: Span) -> Vec<String> {
        for device in &devices {
            if let Some(subcell) = &self.placing {
                if device != subcell {
                    let message = format!(
                        "{device:?} isn't the subcell that this row of cells places, \
                         `{subcell}`, which it names alone"
                    );
                    self.fail(range, message);
                }
            } else if !self.facts.devices.contains_key(device) {
                self.fail(range, format!("{device:?} is no device of the schematic"));
            }
        }
        devices
    }

    /// The members of a statement of a matched group, `same_metal`'s or
    /// `allow_unrelated_conductors`': the schematic's own devices, or a
    /// placed block's by their paths ("XC/M1", "X1/X3/M1"), each from an
    /// instance of the schematic's, which the statement's checks hold to one
    /// of the groups of the blocks that the schematic places
    /// (`Checker::group`).
    fn members(&mut self, devices: Vec<String>, range: Span) -> Vec<String> {
        let (paths, own): (Vec<String>, Vec<String>) =
            devices.iter().cloned().partition(|d| d.contains('/'));
        self.devices(own, range);
        for path in &paths {
            let instance = path.split('/').next().unwrap_or_default();
            let placed = self
                .facts
                .devices
                .get(instance)
                .is_some_and(|d| d.kind == DeviceKind::Instance);
            if !placed {
                self.fail(
                    range,
                    format!(
                        "{path:?} names a device of no block of the schematic's: a path names a \
                         placed block's device from one of the schematic's instances, as \
                         \"XC/M1\""
                    ),
                );
            }
        }
        devices
    }

    fn cuts(&mut self, formula: &Option<doc::Formula<Option<types::Cuts>>>) -> Option<Cuts> {
        self.keyword(formula).and_then(|c| Cuts::new(&c))
    }

    fn edges(
        &mut self,
        formula: &Option<doc::Formula<Option<impl FormulaType<Value = Vec<String>>>>>,
    ) -> Vec<Edge> {
        self.keyword(formula)
            .unwrap_or_default()
            .iter()
            .filter_map(|e| Edge::new(e))
            .collect()
    }

    fn layer(
        &mut self,
        formula: &Option<doc::Formula<Option<types::Layer>>>,
        default: &str,
    ) -> String {
        self.keyword(formula).unwrap_or_else(|| default.to_string())
    }

    fn pin<T, K: RefKind>(&mut self, pin: &Option<doc::Pin<types::BoolOr<T>, K>>) -> Option<Pin>
    where
        T: FormulaType<Value = String>,
    {
        match pin.as_ref()? {
            doc::Pin::Formula(formula) => match self.value(formula)?? {
                BoolOrValue::Bool(true) => Some(Pin::Whole),
                BoolOrValue::Bool(false) => None,
                BoolOrValue::Value(edge) => Edge::new(&edge).map(Pin::Edge),
            },
            doc::Pin::Between { a, b, .. } => {
                let a = self.reference(a);
                let b = self.reference(b);
                Some(Pin::Between(a?, b?))
            }
        }
    }

    /// A row's or a passive row's pattern, checked against the schematic
    /// (stick_format.md, "Each variant checks", "Schematic"): its words are
    /// devices of `kind`. The rest is the rows' placement's to check, as it
    /// checks `place_rows`' rows ("Intents, and where each statement is
    /// checked"), which its crate does here: a row's pattern as `row` reads
    /// it, its marks and its halves; a row of resistors' as `resistors`
    /// does, its axis and its halves; a row of capacitors' one capacitor,
    /// as `capacitors` does; a row of a diode's one diode, as `diodes`
    /// does; and a row of cells' instances, its axis and
    /// its halves, as `instances` does. Where the rows' crate refuses a
    /// pattern, the pattern holds the words left and right of its first
    /// `|`, without the marks, for the checks that read it after. `kind` is
    /// the row's devices': no row is of `DeviceKind::Other`, an ideal
    /// element, which a row of capacitors' words stand for, as every row
    /// that names one refuses it.
    fn pattern(&mut self, formula: &doc::Formula<types::Pattern>, kind: DeviceKind) -> Pattern {
        let range = formula.node.range;
        let text = self.value(formula).unwrap_or_default();
        let marks: &[&str] = if kind == DeviceKind::Mosfet {
            &declarations::MARKS
        } else {
            &[]
        };
        let row = match kind {
            DeviceKind::Mosfet => "a row's",
            DeviceKind::Resistor => "a row of resistors'",
            DeviceKind::Instance => "a row of cells'",
            DeviceKind::Diode => "a row of a diode's",
            DeviceKind::Capacitor | DeviceKind::Other => "a row of capacitors'",
        };
        let words = rows::text::split(&text);
        for &word in &words {
            if word == "|" || marks.contains(&word) {
                continue;
            }
            match self.facts.devices.get(word) {
                None => self.fail(
                    range,
                    format!("{word:?} in {row} pattern {text:?} is no device of the schematic"),
                ),
                Some(device) if device.kind != kind => self.fail(
                    range,
                    format!(
                        "{word:?} in {row} pattern {text:?} is {}, where the row's devices are {}",
                        device.kind.what(),
                        match kind {
                            DeviceKind::Mosfet => "MOSFETs",
                            DeviceKind::Resistor => "resistors",
                            DeviceKind::Instance => "instances of blocks",
                            DeviceKind::Diode => "one diode",
                            DeviceKind::Capacitor | DeviceKind::Other => "one capacitor",
                        }
                    ),
                ),
                Some(_) => {}
            }
        }
        let parsed = match kind {
            DeviceKind::Mosfet => declarations::parse_row(&text).map(|p| (p.left, p.right)),
            DeviceKind::Resistor => declarations::resistors(&text, None, &Value::from("down"))
                .and_then(|(left, right)| {
                    declarations::resistor_sides(&left, right.as_deref())?;
                    Ok((left, right))
                }),
            DeviceKind::Instance => declarations::instances(&text).and_then(|(left, right)| {
                declarations::check_instances(&declarations::Instances {
                    left: left.clone(),
                    right: right.clone(),
                    name: Value::None,
                    mirrored: Vec::new(),
                    turned: Vec::new(),
                    source: None,
                })?;
                Ok((left, right))
            }),
            DeviceKind::Diode => declarations::diodes(&text).map(|names| (names, None)),
            DeviceKind::Capacitor | DeviceKind::Other => declarations::capacitor_words(&text)
                .and_then(|names| {
                    declarations::one_capacitor(&names)?;
                    Ok((names, None))
                }),
        };
        let (left, right) = parsed.unwrap_or_else(|wrong| {
            self.fail(range, format!("{row} pattern {text:?}: {wrong}"));
            let mut sides = words.split(|&word| word == "|").map(|side| {
                side.iter()
                    .filter(|word| !marks.contains(word))
                    .map(|word| word.to_string())
                    .collect::<Vec<_>>()
            });
            (sides.next().unwrap_or_default(), sides.next())
        });
        Pattern { text, left, right }
    }

    /// The value of a keyword that may be left out, `default` where it is
    /// left out or `None`, written or computed (stick_format.md,
    /// "Signatures"), checked by the rows' crate as the rows' placement
    /// checks it: a diagnostic at the keyword's place where `check` refuses
    /// it.
    fn checked(
        &mut self,
        formula: &Option<doc::Formula<Option<types::Int>>>,
        default: Option<i64>,
        check: fn(&Value) -> Result<(), declarations::Wrong>,
    ) -> Option<i64> {
        let value = self.keyword(formula).or(default);
        if let (Some(formula), Err(wrong)) = (formula, check(&Value::from(value))) {
            self.fail(formula.node.range, wrong.to_string());
        }
        value
    }

    /// The units or instances that a row, `word`, turns, devices of the
    /// schematic, in the order written, a name written twice refused, with its turn and where
    /// it is written: a list's names a half turn, 180, each, and a dict's
    /// each its own, which is one of [`declarations::TURNS`]. That they are
    /// the row's own, and the turns that its kind takes, the rows' crate
    /// checks where the row is read.
    /// A row of resistors' turns, `turned`, of its `pattern`, as the rows'
    /// crate checks them, refused at `range`, its `turned`: each name the
    /// row's, once, and a mirrored row's pairs both turned a quarter or
    /// neither, as each lies as its image does.
    fn resistor_turns(&mut self, pattern: &Pattern, turned: &Turned, range: Span) {
        let turns = match declarations::resistors_turns(turned) {
            Ok(turns) => turns,
            Err(wrong) => {
                self.fail(range, format!("`resistors`' `turned` {wrong}"));
                return;
            }
        };
        let names: Vec<String> = pattern.devices().cloned().collect();
        if let Err(wrong) = declarations::resistors_flipped(&names, &turns.flipped) {
            self.fail(
                range,
                format!("a row of resistors' pattern {:?}: {wrong}", pattern.text),
            );
            return;
        }
        let row = declarations::Resistors {
            left: pattern.left.clone(),
            right: pattern.right.clone(),
            name: Value::None,
            tap: Value::from("down"),
            flipped: Value::None,
            flipped_names: turns.flipped,
            turned: turns.turned,
            source: None,
        };
        if let Err(wrong) = declarations::check_turned_resistors(&row) {
            self.fail(range, format!("`resistors`' `turned` {wrong}"));
        }
    }

    /// A row of capacitor units' pattern, checked against the schematic:
    /// each place a capacitor of the schematic or `-`, an empty place, with
    /// `|` at most once for an axis, as `capacitor_units` reads it (the
    /// rows' crate's `unit_places`): halves of as many places, an empty
    /// place mirroring an empty place, no marks. Where the rows' crate
    /// refuses it, the places left and right of its first `|`, for the
    /// checks that read it after. Its places keep their `-`, which names no
    /// device.
    fn unit_pattern(&mut self, formula: &doc::Formula<types::Pattern>) -> Pattern {
        let range = formula.node.range;
        let text = self.value(formula).unwrap_or_default();
        let row = "a row of capacitor units'";
        let words = rows::text::split(&text);
        for &word in &words {
            if word == "|" || word == declarations::EMPTY_PLACE {
                continue;
            }
            match self.facts.devices.get(word) {
                None => self.fail(
                    range,
                    format!("{word:?} in {row} pattern {text:?} is no device of the schematic"),
                ),
                Some(device) if device.kind != DeviceKind::Capacitor => self.fail(
                    range,
                    format!(
                        "{word:?} in {row} pattern {text:?} is {}, where the row's units are \
                         capacitors'",
                        device.kind.what()
                    ),
                ),
                Some(_) => {}
            }
        }
        let (left, right) = declarations::unit_places(&text).unwrap_or_else(|wrong| {
            self.fail(range, format!("{row} pattern {text:?}: {wrong}"));
            let mut sides = words
                .split(|&word| word == "|")
                .map(|side| side.iter().map(|word| word.to_string()).collect::<Vec<_>>());
            (sides.next().unwrap_or_default(), sides.next())
        });
        Pattern { text, left, right }
    }

    /// A row of capacitor units: its pattern ([`Builder::unit_pattern`]),
    /// the side that its legs leave from, its capacitors' turns, each angle
    /// checked at its place and the row's turns whole at its `turned`, in
    /// the rows' crate's words (`check_capacitor_units`), and the nets of
    /// its pads and of its feet, which a row holds apart: a net is joined at
    /// the pads over the top plates or at the feet of the legs, not both,
    /// as the two are routed differently and may stand at one x
    /// (stick_format.md, "Passive rows").
    fn capacitor_units(&mut self, r: &doc::CapacitorUnits) -> CapacitorUnits {
        let pattern = self.unit_pattern(&r.pattern);
        let legs = match self.value(&r.legs).as_deref() {
            Some("up") => Side::Up,
            _ => Side::Down,
        };
        let turned: Turned = self
            .turns(&r.turned, "capacitor_units")
            .into_iter()
            .map(|(name, angle, _)| (name, angle))
            .collect();
        if let Some(written) = &r.turned
            && declarations::unit_sides(&pattern.left, pattern.right.as_deref()).is_ok()
        {
            let row = declarations::CapacitorUnits {
                places: pattern.left.clone(),
                right: pattern.right.clone(),
                name: Value::None,
                legs: Value::from(match legs {
                    Side::Up => "up",
                    Side::Down => "down",
                }),
                turned: turned.clone(),
                source: None,
            };
            if let Err(wrong) = declarations::check_capacitor_units(&row) {
                self.fail(
                    written.range(),
                    format!("`capacitor_units`' `turned` {wrong}"),
                );
            }
        }
        let mut pads: BTreeSet<String> = BTreeSet::new();
        let mut feet: BTreeSet<String> = BTreeSet::new();
        for device in pattern.devices() {
            let Some(d) = self.facts.devices.get(device.as_str()) else {
                continue;
            };
            if d.kind != DeviceKind::Capacitor {
                continue;
            }
            pads.extend(d.net("a").map(String::from));
            feet.extend(d.net("b").map(String::from));
        }
        for net in pads.intersection(&feet) {
            self.fail(
                r.range,
                format!(
                    "{net:?} is the net of pads and of feet in this row of capacitor units: a \
                     row's terminals of a net are its units' pads over their top plates, a, or \
                     their legs' feet, b, not both, as the two are joined apart, the pads by \
                     straps and the feet by a wire in the channel on the legs' side, and may \
                     stand at one x; draw the units that join it otherwise in a row of their own"
                ),
            );
        }
        CapacitorUnits {
            pattern,
            legs,
            turned,
            pads: pads.into_iter().collect(),
            feet: feet.into_iter().collect(),
        }
    }

    fn turns(&mut self, turned: &Option<doc::Turned>, word: &str) -> Vec<(String, i64, Span)> {
        let mut found: Vec<(String, i64, Span)> = Vec::new();
        match turned {
            None => {}
            Some(doc::Turned::Halves(formula)) => {
                let range = formula.node.range;
                let names = self.value(formula).flatten().unwrap_or_default();
                for name in self.devices(names, range) {
                    // Only a computed list gets here with a name twice:
                    // reading refuses a literal one's at the repeat.
                    if found.iter().any(|(n, _, _)| *n == name) {
                        self.fail(
                            range,
                            format!(
                                "`{word}`' `turned` names {name:?} twice: it turns each name once"
                            ),
                        );
                        continue;
                    }
                    found.push((name, 180, range));
                }
            }
            Some(doc::Turned::Angles { turns, .. }) => {
                for (name, angle) in turns {
                    self.devices(vec![name.value.clone()], name.range);
                    let range = angle.node.range;
                    let Some(angle) = self.value(angle) else {
                        continue;
                    };
                    if let Err(wrong) = declarations::check_turn(&name.value, angle) {
                        self.fail(range, format!("`{word}`' `turned` {wrong}"));
                        continue;
                    }
                    found.push((name.value.clone(), angle, range));
                }
            }
        }
        found
    }

    /// A row of cells, `id`, in frame `index`: its pattern's words
    /// instances of the schematic, each placed by no row of cells before
    /// it; its own tracks; and the instances that it mirrors and turns,
    /// its own, each once, as the rows' crate checks them
    /// (`instances_mirrored`, `instances_turned`), a turn's angle at its
    /// place.
    fn cells(&mut self, r: &doc::Cells, id: Id, index: usize) -> Cells {
        let formula = match &r.of {
            doc::CellsOf::Pattern(formula) => formula,
            doc::CellsOf::Subcell(name) => return self.subcell_row(r, name, id, index),
        };
        let pattern = self.pattern(formula, DeviceKind::Instance);
        let range = formula.node.range;
        for name in pattern.devices() {
            if !matches!(
                self.facts.devices.get(name.as_str()),
                Some(d) if d.kind == DeviceKind::Instance
            ) {
                continue;
            }
            if let Some(&first) = self.placed.get(name) {
                if first != range {
                    self.fail(
                        range,
                        format!(
                            "{name:?} stands in a row of cells before this one: a row of cells \
                             places each instance, and an instance stands in one row"
                        ),
                    );
                }
            } else {
                self.placed.insert(name.clone(), range);
            }
        }
        let above = r
            .above
            .iter()
            .filter_map(|t| self.track(t, index, Some((id, Side::Up))))
            .collect();
        let below = r
            .below
            .iter()
            .filter_map(|t| self.track(t, index, Some((id, Side::Down))))
            .collect();
        let names: Vec<String> = pattern.devices().cloned().collect();
        let mut mirrored: Vec<String> = Vec::new();
        if let Some(formula) = &r.mirrored {
            let range = formula.node.range;
            let written = self.value(formula).flatten().unwrap_or_default();
            for name in self.devices(written, range) {
                // Only a computed list gets here with a name twice:
                // reading refuses a literal one's at the repeat.
                if mirrored.contains(&name) {
                    self.fail(
                        range,
                        format!(
                            "`cells`' `mirrored` names {name:?} twice: it mirrors each name once"
                        ),
                    );
                    continue;
                }
                mirrored.push(name);
            }
            if let Err(wrong) = declarations::instances_mirrored(&names, &mirrored) {
                self.fail(
                    range,
                    format!("a row of cells' pattern {:?}: {wrong}", pattern.text),
                );
            }
        }
        let turned: Turned = self
            .turns(&r.turned, "cells")
            .into_iter()
            .map(|(name, angle, _)| (name, angle))
            .collect();
        if let (Some(written), Err(wrong)) =
            (&r.turned, declarations::instances_turned(&names, &turned))
        {
            self.fail(
                written.range(),
                format!("a row of cells' pattern {:?}: {wrong}", pattern.text),
            );
        }
        Cells {
            pattern,
            subcell: None,
            exports: Vec::new(),
            above,
            below,
            mirrored,
            turned,
        }
    }

    /// A row of cells, `id`, in frame `index`, that places the subcell
    /// `name` alone: its own tracks, and its `mirrored` and `turned`, which
    /// name the subcell, each once.
    fn subcell_row(
        &mut self,
        r: &doc::Cells,
        name: &Spanned<String>,
        id: Id,
        index: usize,
    ) -> Cells {
        let above = r
            .above
            .iter()
            .filter_map(|t| self.track(t, index, Some((id, Side::Up))))
            .collect();
        let below = r
            .below
            .iter()
            .filter_map(|t| self.track(t, index, Some((id, Side::Down))))
            .collect();
        self.placing = Some(name.value.clone());
        let mut mirrored: Vec<String> = Vec::new();
        if let Some(formula) = &r.mirrored {
            let range = formula.node.range;
            let written = self.value(formula).flatten().unwrap_or_default();
            for name in self.devices(written, range) {
                // Only a computed list gets here with a name twice:
                // reading refuses a literal one's at the repeat.
                if mirrored.contains(&name) {
                    self.fail(
                        range,
                        format!(
                            "`cells`' `mirrored` names {name:?} twice: it mirrors each name once"
                        ),
                    );
                    continue;
                }
                mirrored.push(name);
            }
        }
        let turned: Turned = self
            .turns(&r.turned, "cells")
            .into_iter()
            .map(|(name, angle, _)| (name, angle))
            .collect();
        self.placing = None;
        Cells {
            pattern: Pattern {
                text: String::new(),
                left: Vec::new(),
                right: None,
            },
            subcell: Some(name.value.clone()),
            exports: self.exports.get(&name.value).cloned().unwrap_or_default(),
            above,
            below,
            mirrored,
            turned,
        }
    }

    fn build(&mut self, layout: &doc::Layout) -> Variant {
        let mut frames = Vec::new();
        for frame in &layout.frames {
            if !self.exists(&frame.thing.entry) {
                continue;
            }
            let index = frames.len();
            let id = self.defined(frame.range);
            let built = self.frame(&frame.thing, index);
            self.define(id, Def::Frame(built));
            frames.push(id);
        }
        let mut straps = Vec::new();
        for s in &layout.straps {
            if let Some(built) = self.strap(s, None) {
                let strap_index = straps.len();
                if s.label.is_some() {
                    let id = self.defined(s.range);
                    self.define(
                        id,
                        Def::Strap(StrapRef {
                            frame: None,
                            index: strap_index,
                        }),
                    );
                }
                straps.push(built);
            }
        }
        let align = self.keyword(&layout.align).and_then(|a| Edge::new(&a));
        let interface = layout.interface.as_ref().map(|iface| self.interface(iface));
        let statements = layout
            .statements
            .iter()
            .filter_map(|s| self.statement(s))
            .collect();
        let things = std::mem::take(&mut self.things)
            .into_iter()
            .map(|(label, range, frame, def)| Thing {
                label,
                range,
                frame,
                // A thing whose definition the second pass didn't reach is
                // one whose reference failed, which is a diagnostic.
                def: def.unwrap_or(Def::Frame(Frame {
                    columns: Vec::new(),
                    rows: Vec::new(),
                    straps: Vec::new(),
                    symmetry: Vec::new(),
                })),
            })
            .collect();
        Variant {
            things,
            interface,
            frames,
            align,
            straps,
            statements,
            unpaired: Vec::new(),
            bound: Vec::new(),
            subcells: Vec::new(),
            part: None,
            callees: Vec::new(),
        }
    }

    fn interface(&mut self, iface: &doc::Interface) -> Interface {
        let mut ports = Vec::new();
        for entry in &iface.ports {
            if !self.exists(entry.entry()) {
                continue;
            }
            match entry {
                doc::PortEntry::Port(port) => {
                    let body = match &port.body {
                        doc::PortBody::Single(access) => {
                            let Some(resolved) = self.access_expr(access) else {
                                continue;
                            };
                            PortBody::Single(resolved)
                        }
                        doc::PortBody::Sites {
                            sites,
                            sites_range,
                            optional_sites,
                            ..
                        } => {
                            let opt_set: BTreeSet<&str> =
                                optional_sites.iter().map(|s| s.value.as_str()).collect();
                            let mut resolved_sites = Vec::with_capacity(sites.len());
                            for (key, access) in sites {
                                let Some(resolved) = self.access_expr(access) else {
                                    continue;
                                };
                                resolved_sites.push(SiteDecl {
                                    key: key.value.clone(),
                                    access: resolved,
                                    optional: opt_set.contains(key.value.as_str()),
                                    key_range: key.range,
                                });
                            }
                            PortBody::Sites {
                                sites: resolved_sites,
                                optional_sites: optional_sites
                                    .iter()
                                    .map(|s| s.value.clone())
                                    .collect(),
                                range: *sites_range,
                            }
                        }
                    };
                    ports.push(PortDecl {
                        name: port.name.value.clone(),
                        body,
                        range: port.range,
                    });
                }
                doc::PortEntry::Forward(fwd) => {
                    let Some(dev) = self.facts.devices.get(&fwd.instance) else {
                        self.fail(
                            fwd.pin.range,
                            format!(
                                "`forward({:?})` names unknown instance {:?}: not a block \
                                 instance of the schematic",
                                fwd.pin.value, fwd.instance
                            ),
                        );
                        continue;
                    };
                    if dev.kind != DeviceKind::Instance {
                        self.fail(
                            fwd.pin.range,
                            format!(
                                "`forward({:?})` names {:?}, which is {}, not a block instance",
                                fwd.pin.value,
                                fwd.instance,
                                dev.kind.what()
                            ),
                        );
                        continue;
                    }
                    let Some(net) = dev.net(&fwd.child_port) else {
                        self.fail(
                            fwd.pin.range,
                            format!(
                                "`forward({:?})` names unknown or unconnected port {:?} on \
                                 instance {:?}",
                                fwd.pin.value, fwd.child_port, fwd.instance
                            ),
                        );
                        continue;
                    };
                    ports.push(PortDecl {
                        name: net.to_string(),
                        body: PortBody::Forward {
                            instance: fwd.instance.clone(),
                            child_port: fwd.child_port.clone(),
                            from_group: None,
                        },
                        range: fwd.range,
                    });
                }
                doc::PortEntry::ForwardGroup(fg) => {
                    let Some(dev) = self.facts.devices.get(&fg.instance.value) else {
                        self.fail(
                            fg.instance.range,
                            format!(
                                "`forward_group({:?}, {:?})` names unknown instance {:?}: not a \
                                 block instance of the schematic",
                                fg.instance.value, fg.group.value, fg.instance.value
                            ),
                        );
                        continue;
                    };
                    if dev.kind != DeviceKind::Instance {
                        self.fail(
                            fg.instance.range,
                            format!(
                                "`forward_group({:?}, {:?})` names {:?}, which is {}, not a block \
                                 instance",
                                fg.instance.value,
                                fg.group.value,
                                fg.instance.value,
                                dev.kind.what()
                            ),
                        );
                        continue;
                    }
                    let members = match self
                        .facts
                        .instance_port_group(&fg.instance.value, &fg.group.value)
                    {
                        Ok(members) => members,
                        Err(err) => {
                            self.fail(
                                fg.group.range,
                                format!(
                                    "`forward_group({:?}, {:?})`: {err}",
                                    fg.instance.value, fg.group.value
                                ),
                            );
                            continue;
                        }
                    };
                    let member_names: Vec<&str> =
                        members.iter().map(|m| m.port.name.as_str()).collect();
                    let mut bad_without = false;
                    for excl in &fg.without {
                        if !member_names.contains(&excl.value.as_str()) {
                            self.fail(
                                excl.range,
                                format!(
                                    "`forward_group({:?}, {:?})`'s `without` names {:?}, which is \
                                     not a member of group {:?} (members: {})",
                                    fg.instance.value,
                                    fg.group.value,
                                    excl.value,
                                    fg.group.value,
                                    member_names
                                        .iter()
                                        .map(|m| format!("{m:?}"))
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                ),
                            );
                            bad_without = true;
                        }
                    }
                    if bad_without {
                        continue;
                    }
                    let excluded: BTreeSet<&str> =
                        fg.without.iter().map(|s| s.value.as_str()).collect();
                    for member in members {
                        let child_port = member.port.name.as_str();
                        if excluded.contains(child_port) {
                            continue;
                        }
                        let Some(net) = member.net.as_deref().or_else(|| dev.net(child_port))
                        else {
                            self.fail(
                                fg.range,
                                format!(
                                    "`forward_group({:?}, {:?})` cannot forward unconnected \
                                     member `{}.{child_port}`: exclude it with \
                                     `without = [{child_port:?}]`",
                                    fg.instance.value, fg.group.value, fg.instance.value
                                ),
                            );
                            continue;
                        };
                        ports.push(PortDecl {
                            name: net.to_string(),
                            body: PortBody::Forward {
                                instance: fg.instance.value.clone(),
                                child_port: child_port.to_string(),
                                from_group: Some(fg.group.value.clone()),
                            },
                            range: fg.range,
                        });
                    }
                }
            }
        }
        let mut landmarks = Vec::new();
        for (name, line) in &iface.landmarks {
            if let Some(resolved) = self.line_expr(line) {
                landmarks.push(LandmarkDecl {
                    name: name.value.clone(),
                    line: resolved,
                    name_range: name.range,
                });
            }
        }
        let mut guarantees = Vec::new();
        for g in &iface.guarantees {
            if !self.exists(&g.entry) {
                continue;
            }
            match &g.kind {
                doc::GuaranteeKind::Abut { edges } => {
                    let mut resolved = Vec::new();
                    for edge in edges {
                        if let Some(word) = self.value(edge)
                            && let Some(e) = Edge::new(&word)
                        {
                            resolved.push(e);
                        }
                    }
                    if !resolved.is_empty() {
                        guarantees.push(GuaranteeDecl {
                            kind: GuaranteeKind::Abut { edges: resolved },
                            range: g.range,
                        });
                    }
                }
                doc::GuaranteeKind::LineAt(spec) => {
                    if let Some(resolved) = self.line_at_spec(spec) {
                        guarantees.push(GuaranteeDecl {
                            kind: GuaranteeKind::LineAt(resolved),
                            range: g.range,
                        });
                    }
                }
                doc::GuaranteeKind::Continuable {
                    port,
                    site,
                    along,
                    to,
                } => {
                    let along_resolved = match along {
                        Some(access) => match self.access_expr(access) {
                            Some(expr) => Some(Box::new(expr)),
                            None => continue,
                        },
                        None => None,
                    };
                    let to_resolved = self.keyword(to).and_then(|word| Edge::new(&word));
                    guarantees.push(GuaranteeDecl {
                        kind: GuaranteeKind::Continuable {
                            port: port.value.clone(),
                            site: site.as_ref().map(|s| s.value.clone()),
                            along: along_resolved,
                            to: to_resolved,
                        },
                        range: g.range,
                    });
                }
                doc::GuaranteeKind::Reaches {
                    port,
                    to,
                    site,
                    along,
                } => {
                    let Some(raw_edges) = self.value(to) else {
                        continue;
                    };
                    if raw_edges.is_empty() {
                        self.fail(
                            to.node.range,
                            format!(
                                "`reaches({:?})`'s `to` must name at least one outline edge: \
                                 \"left\", \"right\", \"top\", or \"bottom\"",
                                port.value
                            ),
                        );
                        continue;
                    }
                    let mut resolved_edges = Vec::with_capacity(raw_edges.len());
                    let mut dup_edge = false;
                    for word in &raw_edges {
                        if let Some(e) = Edge::new(word) {
                            if resolved_edges.contains(&e) {
                                self.fail(
                                    to.node.range,
                                    format!(
                                        "`reaches({:?})`'s `to` names edge {word:?} more than once",
                                        port.value
                                    ),
                                );
                                dup_edge = true;
                            } else {
                                resolved_edges.push(e);
                            }
                        }
                    }
                    if dup_edge || resolved_edges.is_empty() {
                        continue;
                    }
                    let along_resolved = match along {
                        Some(access) => match self.access_expr(access) {
                            Some(expr) => Some(Box::new(expr)),
                            None => continue,
                        },
                        None => None,
                    };
                    guarantees.push(GuaranteeDecl {
                        kind: GuaranteeKind::Reaches {
                            port: port.value.clone(),
                            to: resolved_edges,
                            site: site.as_ref().map(|s| s.value.clone()),
                            along: along_resolved,
                            from_group: None,
                        },
                        range: g.range,
                    });
                }
                doc::GuaranteeKind::ReachesGroup { group, to } => {
                    if self.facts.cut {
                        self.fail(
                            g.range,
                            format!(
                                "`reaches_group({:?})` cannot be used in a private subcell: \
                                 private subcells have no local schematic port groups; declare \
                                 `reaches(...)` individually instead",
                                group.value
                            ),
                        );
                        continue;
                    }
                    let Some(raw_edges) = self.value(to) else {
                        continue;
                    };
                    if raw_edges.is_empty() {
                        self.fail(
                            to.node.range,
                            format!(
                                "`reaches_group({:?})`'s `to` must name at least one outline \
                                 edge: \"left\", \"right\", \"top\", or \"bottom\"",
                                group.value
                            ),
                        );
                        continue;
                    }
                    let mut resolved_edges = Vec::with_capacity(raw_edges.len());
                    let mut dup_edge = false;
                    for word in &raw_edges {
                        if let Some(e) = Edge::new(word) {
                            if resolved_edges.contains(&e) {
                                self.fail(
                                    to.node.range,
                                    format!(
                                        "`reaches_group({:?})`'s `to` names edge {word:?} more \
                                         than once",
                                        group.value
                                    ),
                                );
                                dup_edge = true;
                            } else {
                                resolved_edges.push(e);
                            }
                        }
                    }
                    if dup_edge || resolved_edges.is_empty() {
                        continue;
                    }
                    let members = match self.facts.port_group(&group.value) {
                        Ok(members) => members,
                        Err(err) => {
                            self.fail(
                                group.range,
                                format!("`reaches_group({:?})`: {err}", group.value),
                            );
                            continue;
                        }
                    };
                    for member in members {
                        guarantees.push(GuaranteeDecl {
                            kind: GuaranteeKind::Reaches {
                                port: member.name.clone(),
                                to: resolved_edges.clone(),
                                site: None,
                                along: None,
                                from_group: Some(group.value.clone()),
                            },
                            range: g.range,
                        });
                    }
                }
            }
        }
        let mut requires_from_parent = Vec::new();
        for c in &iface.requires_from_parent {
            if !self.exists(&c.entry) {
                continue;
            }
            let kind = match &c.kind {
                doc::ConnectKind::AllOf { sites, .. } => {
                    ConnectKind::AllOf(sites.iter().map(|s| s.value.clone()).collect())
                }
                doc::ConnectKind::AnyOf { sites, .. } => {
                    ConnectKind::AnyOf(sites.iter().map(|s| s.value.clone()).collect())
                }
                doc::ConnectKind::AllSites { .. } => ConnectKind::AllSites,
            };
            requires_from_parent.push(ConnectDecl {
                port: c.port.value.clone(),
                kind,
                range: c.range,
            });
        }
        Interface {
            ports,
            landmarks,
            guarantees,
            requires_from_parent,
            range: iface.range,
        }
    }

    fn access_expr(&mut self, expr: &doc::AccessExpr) -> Option<AccessExpr> {
        match expr {
            doc::AccessExpr::Run(r) => {
                let id = self.reference(r)?;
                Some(AccessExpr::Run { id, range: r.range })
            }
            doc::AccessExpr::EdgePart { run, edge, range } => {
                let id = self.reference(run)?;
                let word = self.value(edge)?;
                let e = Edge::new(&word)?;
                Some(AccessExpr::EdgePart {
                    run: id,
                    edge: e,
                    range: *range,
                })
            }
            doc::AccessExpr::RunAtEnd { run, edge, range } => {
                let id = self.reference(run)?;
                let word = self.value(edge)?;
                let e = Edge::new(&word)?;
                Some(AccessExpr::RunAtEnd {
                    run: id,
                    edge: e,
                    range: *range,
                })
            }
            doc::AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                let id = self.reference(run)?;
                let first = self.join_endpoint(first)?;
                let last = self.join_endpoint(last)?;
                Some(AccessExpr::BetweenJoins {
                    run: id,
                    first: Box::new(first),
                    last: Box::new(last),
                    range: *range,
                })
            }
            doc::AccessExpr::Site { pin, range } => Some(AccessExpr::Site {
                pin: pin.clone(),
                range: *range,
            }),
            doc::AccessExpr::ContactSet(set) => {
                Some(AccessExpr::ContactSet(self.contact_set(set)?))
            }
            doc::AccessExpr::Union { items, range } => {
                let mut flat = Vec::new();
                let mut ok = true;
                for item in items {
                    match self.access_expr(item) {
                        Some(AccessExpr::Union { items: inner, .. }) => flat.extend(inner),
                        Some(other) => flat.push(other),
                        None => ok = false,
                    }
                }
                ok.then_some(AccessExpr::Union {
                    items: flat,
                    range: *range,
                })
            }
        }
    }

    fn join_endpoint(&mut self, end: &doc::JoinEndpoint) -> Option<JoinEndpoint> {
        match end {
            doc::JoinEndpoint::Label(r) => {
                if let Some(joins) = self.joins.get(&r.name) {
                    let active: Vec<Span> = joins.iter().filter(|j| j.1).map(|j| j.0).collect();
                    match active.as_slice() {
                        [def_range] => {
                            return Some(JoinEndpoint::JoinLabel {
                                name: r.name.clone(),
                                def_range: *def_range,
                                range: r.range,
                            });
                        }
                        [] => {
                            if let Some(id) = self
                                .labels
                                .get(&r.name)
                                .and_then(|slots| slots.iter().find_map(|&s| self.slots[s].id))
                            {
                                return Some(JoinEndpoint::Thing(id, r.range));
                            }
                            self.fail(
                                r.range,
                                format!(
                                    "`{}` names a join that doesn't exist in this variant",
                                    r.name
                                ),
                            );
                            return None;
                        }
                        _ => {
                            self.fail(
                                r.range,
                                format!(
                                    "`{}` labels more than one active join in this variant",
                                    r.name
                                ),
                            );
                            return None;
                        }
                    }
                }
                let id = self.reference(r)?;
                Some(JoinEndpoint::Thing(id, r.range))
            }
            doc::JoinEndpoint::ContactSet(set) => {
                Some(JoinEndpoint::ContactSet(self.contact_set(set)?))
            }
            doc::JoinEndpoint::Gate {
                of,
                net,
                parts,
                range,
            } => {
                let of = match of {
                    doc::Of::Row(row) => self.reference(row).map(|band| Of { band, half: None }),
                    doc::Of::Half(half) => self.half(half),
                }?;
                let net = self.net(net);
                let parts = self.parts(parts)?;
                Some(JoinEndpoint::Gate {
                    of,
                    net,
                    parts,
                    range: *range,
                })
            }
        }
    }

    fn midline_source(&mut self, source: &doc::MidlineSource) -> Option<MidlineSource> {
        match source {
            doc::MidlineSource::Conductor(r) => {
                let id = self.reference(r)?;
                Some(MidlineSource::Conductor(id, r.range))
            }
            doc::MidlineSource::Site { pin, range } => Some(MidlineSource::Site {
                pin: pin.clone(),
                range: *range,
            }),
            doc::MidlineSource::ContactSet(set) => {
                Some(MidlineSource::ContactSet(self.contact_set(set)?))
            }
        }
    }

    fn line_expr(&mut self, expr: &doc::LineExpr) -> Option<LineExpr> {
        match expr {
            doc::LineExpr::Axis { mirror, range } => {
                let id = self.reference(mirror)?;
                Some(LineExpr::Axis {
                    mirror: id,
                    range: *range,
                })
            }
            doc::LineExpr::Midline {
                first,
                second,
                range,
            } => {
                let first = self.midline_source(first)?;
                let second = match second {
                    Some(sec) => Some(Box::new(self.midline_source(sec)?)),
                    None => None,
                };
                Some(LineExpr::Midline {
                    first: Box::new(first),
                    second,
                    range: *range,
                })
            }
            doc::LineExpr::Landmark { name, range } => Some(LineExpr::Landmark {
                name: name.value.clone(),
                range: *range,
            }),
            doc::LineExpr::LandmarkOf {
                target,
                name,
                range,
            } => {
                let target = match target {
                    doc::LandmarkTarget::Instance(s) => {
                        LandmarkTarget::Instance(s.value.clone(), s.range)
                    }
                    doc::LandmarkTarget::Row(r) => {
                        let id = self.reference(r)?;
                        LandmarkTarget::Row(id, r.range)
                    }
                };
                Some(LineExpr::LandmarkOf {
                    target,
                    name: name.value.clone(),
                    range: *range,
                })
            }
        }
    }

    fn line_at_spec(&mut self, spec: &doc::LineAtSpec) -> Option<LineAtSpec> {
        let value = self.value(&spec.value)??;
        let line = self.line_expr(&spec.line)?;
        Some(LineAtSpec {
            line,
            coord: spec.coord,
            value,
            range: spec.range,
        })
    }

    fn frame(&mut self, frame: &doc::Frame, index: usize) -> Frame {
        let mut rows = Vec::new();
        for entry in &frame.rows {
            match entry {
                doc::RowsEntry::Row(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let r = &row.thing;
                    let pattern = self.pattern(&r.pattern, DeviceKind::Mosfet);
                    let above = r
                        .above
                        .iter()
                        .filter_map(|t| self.track(t, index, Some((id, Side::Up))))
                        .collect();
                    let below = r
                        .below
                        .iter()
                        .filter_map(|t| self.track(t, index, Some((id, Side::Down))))
                        .collect();
                    let sd = match self.value(&r.sd).as_deref() {
                        Some("down") => Side::Down,
                        _ => Side::Up,
                    };
                    let dummies = self
                        .checked(&r.dummies, Some(0), declarations::dummies)
                        .unwrap_or(0);
                    let butted = self.keyword(&r.butted).unwrap_or(false);
                    self.define(
                        id,
                        Def::Row(Row {
                            pattern,
                            above,
                            below,
                            sd,
                            dummies,
                            butted,
                        }),
                    );
                    rows.push(id);
                }
                doc::RowsEntry::Resistors(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let r = &row.thing;
                    let pattern = self.pattern(&r.pattern, DeviceKind::Resistor);
                    let tap = match self.value(&r.tap).as_deref() {
                        Some("up") => Side::Up,
                        _ => Side::Down,
                    };
                    // A row of resistors turns its units a half, which
                    // stands one upside down, its `flipped`, or a quarter,
                    // which lays one across, each angle checked at its place
                    // (`turns`); the rows' crate checks the row's turns
                    // whole, at its `turned`.
                    let turned: Turned = self
                        .turns(&r.turned, "resistors")
                        .into_iter()
                        .map(|(name, angle, _)| (name, angle))
                        .collect();
                    if let Some(written) = &r.turned {
                        self.resistor_turns(&pattern, &turned, written.range());
                    }
                    self.body_options(&r.body.thing, "a row of resistors'");
                    self.body_net(&pattern, &r.body.thing.net, DeviceKind::Resistor);
                    let body = self.rail(&r.body, Some(index));
                    if let Some(body) = body {
                        self.define(
                            id,
                            Def::Resistors(Resistors {
                                pattern,
                                body,
                                tap,
                                turned,
                            }),
                        );
                        self.bodies.insert(body, "a row of resistors'");
                        match tap {
                            Side::Up => {
                                rows.push(body);
                                rows.push(id);
                            }
                            Side::Down => {
                                rows.push(id);
                                rows.push(body);
                            }
                        }
                    } else {
                        rows.push(id);
                        let range = r.body.range;
                        self.fail(
                            range,
                            "a row of resistors' body doesn't exist in this variant, where its \
                             row does",
                        );
                    }
                }
                doc::RowsEntry::Diodes(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let r = &row.thing;
                    let pattern = self.pattern(&r.pattern, DeviceKind::Diode);
                    self.body_options(&r.body.thing, "a row of a diode's");
                    self.body_net(&pattern, &r.body.thing.net, DeviceKind::Diode);
                    let body = self.rail(&r.body, Some(index));
                    rows.push(id);
                    if let Some(body) = body {
                        self.define(id, Def::Diodes(Diodes { pattern, body }));
                        self.bodies.insert(body, "a row of a diode's");
                        rows.push(body);
                    } else {
                        let range = r.body.range;
                        self.fail(
                            range,
                            "a row of a diode's body doesn't exist in this variant, where its \
                             row does",
                        );
                    }
                }
                doc::RowsEntry::Capacitors(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let pattern = self.pattern(&row.thing.pattern, DeviceKind::Capacitor);
                    let contacts = match self.value(&row.thing.contacts).as_deref() {
                        Some("right") => Edge::Right,
                        _ => Edge::Left,
                    };
                    // Its capacitor's turn, each angle checked at its place
                    // (`turns`); the rows' crate checks that it turns its
                    // own capacitor, once, at its `turned`.
                    let turned: Turned = self
                        .turns(&row.thing.turned, "capacitors")
                        .into_iter()
                        .map(|(name, angle, _)| (name, angle))
                        .collect();
                    if let Some(written) = &row.thing.turned {
                        let row = declarations::Capacitors {
                            names: pattern.left.clone(),
                            name: Value::None,
                            contacts: Value::from(contacts.as_str()),
                            turned: turned.clone(),
                            source: None,
                        };
                        if let Err(wrong) = declarations::check_turned_capacitors(&row) {
                            self.fail(written.range(), format!("`capacitors`' `turned` {wrong}"));
                        }
                    }
                    self.define(
                        id,
                        Def::Capacitors(Capacitors {
                            pattern,
                            contacts,
                            turned,
                        }),
                    );
                    rows.push(id);
                }
                doc::RowsEntry::CapacitorUnits(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let units = self.capacitor_units(&row.thing);
                    self.define(id, Def::CapacitorUnits(units));
                    rows.push(id);
                }
                doc::RowsEntry::Cells(row) => {
                    if !self.exists(&row.thing.entry) {
                        continue;
                    }
                    let id = self.defined(row.range);
                    let cells = self.cells(&row.thing, id, index);
                    self.define(id, Def::Cells(cells));
                    rows.push(id);
                }
                doc::RowsEntry::Rail(rail) => {
                    if let Some(id) = self.rail(rail, Some(index)) {
                        rows.push(id);
                    }
                }
                doc::RowsEntry::Track(track) => {
                    if let Some(id) = self.track(track, index, None) {
                        rows.push(id);
                    }
                }
            }
        }
        let mut columns = Vec::new();
        for entry in &frame.columns {
            match entry {
                doc::ColumnsEntry::Column(column) => {
                    if !self.exists(&column.thing.entry) {
                        continue;
                    }
                    let id = self.defined(column.range);
                    let mut built = self.column(&column.thing);
                    built.unordered = self.unordered(&column.thing.unordered, &rows);
                    self.define(id, Def::Column(built));
                    columns.push(ColumnsEntry::Column(id));
                }
                doc::ColumnsEntry::LeftEnd(ends) | doc::ColumnsEntry::RightEnd(ends) => {
                    // An entry that doesn't exist takes no part in the
                    // order, and a band that doesn't exist counts for
                    // nothing.
                    if !self.exists(&ends.entry) {
                        continue;
                    }
                    let bands: Vec<Id> = ends
                        .bands
                        .iter()
                        .filter_map(|band| {
                            self.labels
                                .get(&band.name)
                                .and_then(|slots| slots.iter().find_map(|&s| self.slots[s].id))
                        })
                        .collect();
                    if bands.is_empty() {
                        continue;
                    }
                    columns.push(match entry {
                        doc::ColumnsEntry::LeftEnd(_) => ColumnsEntry::LeftEnd(bands),
                        _ => ColumnsEntry::RightEnd(bands),
                    });
                }
            }
        }
        self.ends(frame, &rows);
        let mut straps: Vec<Strap> = Vec::new();
        for s in &frame.straps {
            if let Some(built) = self.strap(s, Some(index)) {
                let strap_index = straps.len();
                if s.label.is_some() {
                    let id = self.defined(s.range);
                    self.define(
                        id,
                        Def::Strap(StrapRef {
                            frame: Some(index),
                            index: strap_index,
                        }),
                    );
                }
                straps.push(built);
            }
        }
        let nets = self.frame_nets(index, &straps);
        let mut symmetry = Vec::new();
        for s in &frame.symmetry {
            if let Some(built) = self.symmetry(s, &nets) {
                let sym_index = symmetry.len();
                if s.label.is_some() {
                    let id = self.defined(s.range);
                    self.define(
                        id,
                        Def::Mirror(MirrorRef {
                            frame: index,
                            index: sym_index,
                        }),
                    );
                }
                symmetry.push(built);
            }
        }
        Frame {
            columns,
            rows,
            straps,
            symmetry,
        }
    }

    /// The nets of frame `index`, whose things the second pass has built,
    /// and of its `straps`: those of its rows' devices' terminals, a row of
    /// cells' instances' connections among them, a subcell's row's exports,
    /// and of its rails, tracks' wires and columns.
    fn frame_nets(&self, index: usize, straps: &[Strap]) -> BTreeSet<String> {
        let mut nets: BTreeSet<String> = straps.iter().map(|s| s.net.clone()).collect();
        let devices = |pattern: &Pattern| -> Vec<String> {
            pattern
                .devices()
                .filter_map(|d| self.facts.devices.get(d.as_str()))
                .flat_map(|d| d.terminals.values().cloned())
                .collect()
        };
        for (_, _, frame, def) in &self.things {
            if *frame != Some(index) {
                continue;
            }
            match def {
                Some(Def::Row(Row { pattern, .. }))
                | Some(Def::Resistors(Resistors { pattern, .. }))
                | Some(Def::Capacitors(Capacitors { pattern, .. }))
                | Some(Def::CapacitorUnits(CapacitorUnits { pattern, .. }))
                | Some(Def::Diodes(Diodes { pattern, .. })) => nets.extend(devices(pattern)),
                Some(Def::Cells(cells)) => {
                    nets.extend(devices(&cells.pattern));
                    nets.extend(cells.exports.iter().cloned());
                }
                Some(Def::Rail(Rail { net, .. }))
                | Some(Def::Wire(Wire { net, .. }))
                | Some(Def::Column(Column { net, .. })) => {
                    nets.insert(net.clone());
                }
                _ => {}
            }
        }
        nets
    }

    /// The counted references of a frame's ends: each band of the frame
    /// that exists named in exactly one `left_end` and one `right_end`, its
    /// `left_end` before its `right_end`, no band of another frame named,
    /// the names of an entry in the order of `rows`, and no two entries of
    /// one kind neighbours, of those that exist and name a band that
    /// exists.
    fn ends(&mut self, frame: &doc::Frame, rows: &[Id]) {
        let order: BTreeMap<Id, usize> = rows.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        let mut lefts: BTreeMap<Id, (usize, Span)> = BTreeMap::new();
        let mut rights: BTreeMap<Id, (usize, Span)> = BTreeMap::new();
        // The bands that an entry names which doesn't exist in the variant,
        // by whether it is a `left_end`.
        let mut dropped: BTreeSet<(bool, String)> = BTreeSet::new();
        // The kind of the last entry that names a band that exists, and
        // whether a column that exists stands between it and the next.
        let mut previous: Option<bool> = None;
        for (position, entry) in frame.columns.iter().enumerate() {
            let (ends, left) = match entry {
                doc::ColumnsEntry::Column(column) => {
                    if self.exists(&column.thing.entry) {
                        previous = None;
                    }
                    continue;
                }
                doc::ColumnsEntry::LeftEnd(ends) => (ends, true),
                doc::ColumnsEntry::RightEnd(ends) => (ends, false),
            };
            // An entry that doesn't exist in the variant is as if it weren't
            // written: it counts for no band, and stands between no two
            // entries.
            if !self.exists(&ends.entry) {
                dropped.extend(ends.bands.iter().map(|b| (left, b.name.clone())));
                continue;
            }
            let word = if left { "left_end" } else { "right_end" };
            let mut named = Vec::new();
            for band in &ends.bands {
                let Some(id) = self
                    .labels
                    .get(&band.name)
                    .and_then(|slots| slots.iter().find_map(|&s| self.slots[s].id))
                else {
                    // A band that doesn't exist counts for nothing.
                    continue;
                };
                let Some(&at) = order.get(&id) else {
                    self.fail(
                        band.range,
                        format!(
                            "`{}` is a band of another frame than this `{word}`'s",
                            band.name
                        ),
                    );
                    continue;
                };
                named.push((at, band));
                let counted = if left { &mut lefts } else { &mut rights };
                if counted.insert(id, (position, band.range)).is_some() {
                    self.fail(
                        band.range,
                        format!(
                            "`{}` is named in two `{word}` entries, where a band is named in \
                             exactly one",
                            band.name
                        ),
                    );
                }
            }
            if named.windows(2).any(|w| w[0].0 > w[1].0) {
                self.fail(
                    ends.range,
                    format!("this `{word}` doesn't name its bands in the order of `rows`"),
                );
            }
            if named.is_empty() {
                continue;
            }
            if previous == Some(left) {
                self.fail(
                    ends.range,
                    format!(
                        "two `{word}` entries are neighbours, where one would say what both \
                         say"
                    ),
                );
            }
            previous = Some(left);
        }
        for &id in rows {
            let (label, range, ..) = &self.things[id.index()];
            if matches!(self.kind_of(id), Kind::Track) {
                continue;
            }
            let label = label.clone().unwrap_or_default();
            let range = *range;
            match (lefts.get(&id), rights.get(&id)) {
                (Some(&(l, _)), Some(&(r, at))) if r < l => self.fail(
                    at,
                    format!("`{label}`'s `right_end` stands before its `left_end`"),
                ),
                (Some(_), Some(_)) => {}
                (l, _) => {
                    let word = if l.is_none() { "left_end" } else { "right_end" };
                    let message = if dropped.contains(&(l.is_none(), label.clone())) {
                        format!(
                            "`{label}` is named in no `{word}` of its frame that exists in this \
                             variant, where a band is in one in each variant: its `when` drops \
                             each `{word}` that names it here, so nothing places its end"
                        )
                    } else {
                        format!(
                            "`{label}` is named in no `{word}` of its frame, where a band is in one"
                        )
                    };
                    self.fail(range, message);
                }
            }
        }
        // Rings: a rail tops at most one ring, of its own net, above the
        // rail that names it, in one frame.
        let rings = std::mem::take(&mut self.rings);
        let bodies = std::mem::take(&mut self.bodies);
        let mut tops: BTreeMap<Id, Span> = BTreeMap::new();
        for (bottom, top, range) in rings {
            let name = self.things[top.index()].0.clone().unwrap_or_default();
            if let Some(row) = bodies.get(&top) {
                self.fail(
                    range,
                    format!(
                        "`{name}` is {row} body, its own tap, which tops no ring: a ring's \
                         rails are rows of taps"
                    ),
                );
            }
            if tops.insert(top, range).is_some() {
                self.fail(
                    range,
                    format!("`{name}` tops two rings, where a rail tops at most one"),
                );
            }
            match (order.get(&top), order.get(&bottom)) {
                (Some(t), Some(b)) if t < b => {}
                (Some(_), Some(_)) => self.fail(
                    range,
                    format!("`{name}` isn't above the rail whose ring it tops"),
                ),
                _ => self.fail(
                    range,
                    format!("`{name}` is a rail of another frame than the ring's bottom"),
                ),
            }
            let net = |builder: &Self, id: Id| match &builder.things[id.index()].3 {
                Some(Def::Rail(rail)) => Some(rail.net.clone()),
                _ => None,
            };
            if let (Some(a), Some(b)) = (net(self, top), net(self, bottom))
                && a != b
            {
                self.fail(
                    range,
                    format!("`{name}` is on {a:?}, where the ring's bottom is on {b:?}: a ring is of one net"),
                );
            }
        }
    }

    /// That a row of resistors' or of a diode's body, `row`'s, states none
    /// of a tap row's own options (stick_format.md, "Passive rows"): it is
    /// the row's own tap, which the row draws, and takes joins, `cuts`, `to`
    /// and `pin` as any rail does, but no `contact_rows` or `width`, which
    /// the row's tap has none of, nor `ring`, as a ring's rails are rows of
    /// taps.
    fn body_options(&mut self, body: &doc::Rail, row: &str) {
        let written = |builder: &mut Self, formula: &Option<doc::Formula<Option<types::Int>>>| {
            let range = formula.as_ref().map(|f| f.node.range)?;
            builder.keyword(formula).map(|_| range)
        };
        for (word, range) in [
            ("contact_rows", written(self, &body.contact_rows)),
            ("width", written(self, &body.width)),
            ("ring", body.ring.as_ref().map(|ring| ring.range)),
        ] {
            if let Some(range) = range {
                self.fail(
                    range,
                    format!(
                        "{row} body is the row's own tap, which takes no `{word}`: it takes \
                         joins, `cuts`, `to` and `pin` as any rail does"
                    ),
                );
            }
        }
    }

    /// That a row of resistors' or of a diode's body, of devices of `kind`,
    /// is on its devices' body net, on which the row draws its tap whatever
    /// the rail says, so that what the diagram joins to the rail is on the
    /// tap's net: the resistors' body, and the diode's terminal that its
    /// class's junction puts in the substrate or the well ([`Facts::body`]);
    /// resistors of two bodies in one row are the rows' placement's to
    /// refuse, and a diode of a class that the PDK doesn't draw too.
    fn body_net(&mut self, pattern: &Pattern, net: &Spanned<String>, kind: DeviceKind) {
        let facts = self.facts;
        let bodies: BTreeSet<&str> = pattern
            .devices()
            .filter_map(|name| {
                let device = facts.devices.get(name).filter(|d| d.kind == kind)?;
                device.net(facts.body(name)?)
            })
            .collect();
        let [body] = bodies.into_iter().collect::<Vec<_>>()[..] else {
            return;
        };
        if body != net.value {
            let (row, devices) = if kind == DeviceKind::Diode {
                (
                    "a row of a diode's",
                    "diode's terminal in the substrate or the well",
                )
            } else {
                ("a row of resistors'", "resistors' body")
            };
            let message = format!(
                "{row} body is the row's own tap, which it draws on its {devices}, {body:?}, as \
                 the schematic gives it: write the rail on {body:?}, not {:?}",
                net.value
            );
            self.fail(net.range, message);
        }
    }

    fn column(&mut self, column: &doc::Column) -> Column {
        let net = self.net(&column.net);
        let over = column.over.as_ref().and_then(|set| self.contact_set(set));
        let layer = self.layer(&column.layer, "m3");
        let width = self.keyword(&column.width);
        let to = self.edges(&column.to);
        let pin = self.pin(&column.pin);
        Column {
            net,
            over,
            layer,
            width,
            unordered: Vec::new(),
            to,
            pin,
        }
    }

    /// A column's `unordered`, of a frame whose bands are `rows`: each band
    /// that exists, in the order written; a band that doesn't exist counts
    /// for nothing, as in a `left_end`, and one of another frame is refused.
    fn unordered(&mut self, bands: &[Ref<kinds::Band>], rows: &[Id]) -> Vec<Id> {
        let mut found = Vec::new();
        for band in bands {
            let Some(id) = self
                .labels
                .get(&band.name)
                .and_then(|slots| slots.iter().find_map(|&s| self.slots[s].id))
            else {
                continue;
            };
            if !rows.contains(&id) {
                self.fail(
                    band.range,
                    format!(
                        "`{}` is a band of another frame than this column's: a column is \
                         unordered against the bands of its own frame, which `columns` orders \
                         it against",
                        band.name
                    ),
                );
                continue;
            }
            found.push(id);
        }
        found
    }

    fn rail(&mut self, rail: &Labelled<doc::Rail>, frame: Option<usize>) -> Option<Id> {
        let r = &rail.thing;
        let id = self.slots[self.by_range[&rail.range]].id?;
        let net = self.net(&r.net);
        let cuts = self.cuts(&r.cuts);
        let mut joins = Vec::new();
        for join in &r.joins {
            match join {
                doc::RailJoin::Column(column) => {
                    if let Some(column) = self.reference(column) {
                        let via = self.bare_via(
                            column_range(join),
                            frame,
                            Via {
                                column,
                                of: Some(id),
                                cuts,
                            },
                        );
                        joins.push(RailJoin::Via(via));
                    }
                }
                doc::RailJoin::Via(via) => {
                    if let Some(v) = self.via(via, Some(id), cuts) {
                        joins.push(RailJoin::Via(v));
                    }
                }
                doc::RailJoin::Contacts(contacts) => {
                    let of = match &contacts.of {
                        doc::Of::Row(row) => {
                            self.reference(row).map(|band| Of { band, half: None })
                        }
                        doc::Of::Half(half) => self.half(half),
                    };
                    let net = self.net(&contacts.net);
                    let cuts = self.cuts(&contacts.cuts);
                    if let Some(of) = of {
                        joins.push(RailJoin::Contacts(Contacts {
                            of,
                            net,
                            cuts,
                            parts: Vec::new(),
                            pins: None,
                            continues: false,
                            range: contacts.range,
                        }));
                    }
                }
                doc::RailJoin::Gate(gate) => {
                    if let Some(gate) = self.gate(gate) {
                        joins.push(RailJoin::Gate(gate));
                    }
                }
            }
        }
        let contact_rows = self
            .checked(&r.contact_rows, Some(1), declarations::contact_rows)
            .unwrap_or(1);
        let width = self.checked(&r.width, None, declarations::rail_width);
        let ring = r.ring.as_ref().and_then(|ring| {
            let top = self.reference(ring)?;
            self.rings.push((id, top, ring.range));
            Some(top)
        });
        let to = self.edges(&r.to);
        let pin = self.pin(&r.pin);
        self.define(
            id,
            Def::Rail(Rail {
                net,
                joins,
                contact_rows,
                width,
                ring,
                to,
                pin,
            }),
        );
        Some(id)
    }

    fn track(
        &mut self,
        track: &Labelled<doc::Track>,
        frame: usize,
        row: Option<(Id, Side)>,
    ) -> Option<Id> {
        let id = self.slots[self.by_range[&track.range]].id?;
        let mut wires = Vec::new();
        for wire in &track.thing.wires {
            let Some(wire_id) = self.slots[self.by_range[&wire.range]].id else {
                continue;
            };
            let built = self.wire(&wire.thing, wire_id, id, frame);
            self.define(wire_id, Def::Wire(built));
            wires.push(wire_id);
        }
        self.define(id, Def::Track(Track { wires, row }));
        Some(id)
    }

    fn wire(&mut self, wire: &doc::Wire, id: Id, track: Id, frame: usize) -> Wire {
        let net = self.net(&wire.net);
        let cuts = self.cuts(&wire.cuts);
        let mut items = Vec::new();
        for item in &wire.joins {
            let mut built = Vec::new();
            for join in joins(item) {
                let join = match join {
                    doc::Join::Column(column) => {
                        let range = column.range;
                        self.reference(column).map(|column| {
                            Join::Via(self.bare_via(
                                range,
                                Some(frame),
                                Via {
                                    column,
                                    of: Some(id),
                                    cuts,
                                },
                            ))
                        })
                    }
                    doc::Join::Via(via) => self.via(via, Some(id), cuts).map(Join::Via),
                    doc::Join::Contacts(contacts) => self.contacts(contacts).map(Join::Contacts),
                    doc::Join::Gate(gate) => self.gate(gate).map(Join::Gate),
                    doc::Join::End(range) => Some(Join::End(*range)),
                };
                built.extend(join);
            }
            items.push(match item {
                doc::Item::One(_) => match built.pop() {
                    Some(join) => Item::One(join),
                    None => continue,
                },
                doc::Item::Group(_) => Item::Group(built),
            });
        }
        let layer = self.layer(&wire.layer, "m2");
        let to = self.edges(&wire.to);
        let pin = self.pin(&wire.pin);
        Wire {
            track,
            net,
            joins: items,
            layer,
            to,
            pin,
        }
    }

    fn via<K: RefKind>(
        &mut self,
        via: &Labelled<doc::Via<K>>,
        of: Option<Id>,
        outer: Option<Cuts>,
    ) -> Option<Id> {
        let id = self.defined(via.range);
        let column = self.reference(&via.thing.column)?;
        let cuts = self.cuts(&via.thing.cuts).or(outer);
        self.define(id, Def::Via(Via { column, of, cuts }));
        Some(id)
    }

    fn half(&mut self, half: &doc::Half) -> Option<Of> {
        let band = self.reference(&half.row)?;
        let side = match half.side {
            doc::Side::Left => Half::Left,
            doc::Side::Right => Half::Right,
        };
        Some(Of {
            band,
            half: Some(side),
        })
    }

    fn contacts_of(&mut self, of: &doc::ContactsOf) -> Option<Of> {
        match of {
            doc::ContactsOf::Whole(band) => {
                self.reference(band).map(|band| Of { band, half: None })
            }
            doc::ContactsOf::Half(half) => self.half(half),
        }
    }

    fn contacts(&mut self, contacts: &doc::Contacts) -> Option<Contacts> {
        let of = self.contacts_of(&contacts.of);
        let net = self.net(&contacts.net);
        let cuts = self.cuts(&contacts.cuts);
        let parts = self.parts(&contacts.parts);
        let continues = self.keyword(&contacts.continues).unwrap_or(false);
        Some(Contacts {
            of: of?,
            net,
            cuts,
            parts: parts?,
            pins: contacts.pins.clone(),
            continues,
            range: contacts.range,
        })
    }

    fn gate(&mut self, gate: &doc::Gate) -> Option<Gate> {
        let of = match &gate.of {
            doc::Of::Row(row) => self.reference(row).map(|band| Of { band, half: None }),
            doc::Of::Half(half) => self.half(half),
        };
        let net = self.net(&gate.net);
        let cuts = self.cuts(&gate.cuts);
        let head_cuts = self
            .keyword(&gate.head_cuts)
            .and_then(|c| HeadCuts::new(&c));
        let parts = self.parts(&gate.parts);
        Some(Gate {
            of: of?,
            net,
            cuts,
            head_cuts,
            parts: parts?,
            range: gate.range,
        })
    }

    /// The set, each part with its count, which is never 0: a part of no
    /// contacts is refused at its place.
    fn contact_set(&mut self, set: &doc::ContactSet) -> Option<ContactSet> {
        let of = self.contacts_of(&set.of);
        let net = self.net(&set.net);
        let parts = self.parts(&set.parts);
        Some(ContactSet {
            of: of?,
            net,
            parts: parts?,
            pins: set.pins.clone(),
            range: set.range,
        })
    }

    /// Parts of a set, each with its count, which is never 0: a part that
    /// takes nothing is refused at its place.
    fn parts(&mut self, written: &[doc::Part]) -> Option<Vec<Part>> {
        let mut parts = Vec::new();
        for part in written {
            let n = match &part.n {
                Some(n) => self.value(n)?,
                None => 1,
            };
            if n == 0 {
                self.fail(
                    part.range,
                    format!(
                        "`{}` takes nothing with `n` 0: it takes the `n` nearest the axis or \
                         farthest from it, or with `n` negative all but the `|n|` at the other \
                         end",
                        part.end.word()
                    ),
                );
                return None;
            }
            parts.push(Part {
                end: part.end,
                n,
                range: part.range,
            });
        }
        Some(parts)
    }

    fn strap(&mut self, strap: &doc::Strap, frame: Option<usize>) -> Option<Strap> {
        if !self.exists(&strap.entry) {
            return None;
        }
        let net = self.net(&strap.net);
        let cuts = self.cuts(&strap.cuts);
        let mut items = Vec::new();
        for item in &strap.joins {
            let mut built = Vec::new();
            for join in joins(item) {
                let join = match join {
                    doc::StrapJoin::Name(name) => {
                        let Some(id) = self.reference(name) else {
                            continue;
                        };
                        if self.kind_of(id) == Kind::Rail {
                            Some(StrapJoin::Rail(Landing {
                                rail: id,
                                cuts,
                                range: name.range,
                            }))
                        } else {
                            Some(StrapJoin::Via(self.bare_via(
                                name.range,
                                frame,
                                Via {
                                    column: id,
                                    of: None,
                                    cuts,
                                },
                            )))
                        }
                    }
                    // An unlabelled `via` of a rail, which the first pass
                    // doesn't collect: the strap's landing on it.
                    doc::StrapJoin::Via(via) if !self.by_range.contains_key(&via.range) => {
                        let Some(rail) = self.reference(&via.thing.column) else {
                            continue;
                        };
                        Some(StrapJoin::Rail(Landing {
                            rail,
                            cuts: self.cuts(&via.thing.cuts).or(cuts),
                            range: via.range,
                        }))
                    }
                    doc::StrapJoin::Via(via) => self.via(via, None, cuts).map(StrapJoin::Via),
                    doc::StrapJoin::Contacts(contacts) => {
                        self.contacts(contacts).map(StrapJoin::Contacts)
                    }
                    doc::StrapJoin::Gate(gate) => self.gate(gate).map(StrapJoin::Gate),
                };
                built.extend(join);
            }
            items.push(match item {
                doc::Item::One(_) => match built.pop() {
                    Some(join) => Item::One(join),
                    None => continue,
                },
                doc::Item::Group(_) => Item::Group(built),
            });
        }
        let layer = self.layer(&strap.layer, "m1");
        let layer_written = self.keyword(&strap.layer).is_some();
        let pin = match &strap.pin {
            None => None,
            Some(doc::Pin::Formula(formula)) => {
                (self.value(formula).flatten() == Some(true)).then_some(Pin::Whole)
            }
            Some(doc::Pin::Between { a, b, .. }) => {
                let (a, b) = (self.reference(a), self.reference(b));
                Some(Pin::Between(a?, b?))
            }
        };
        if pin.is_some() {
            self.strap_pins.insert(net.clone());
        }
        let width = self.keyword(&strap.width);
        Some(Strap {
            net,
            joins: items,
            layer,
            width,
            layer_written,
            pin,
            range: strap.range,
        })
    }

    /// A symmetry statement of the frame whose nets are `frame_nets`.
    fn symmetry(
        &mut self,
        symmetry: &doc::Symmetry,
        frame_nets: &BTreeSet<String>,
    ) -> Option<Symmetry> {
        if !self.exists(&symmetry.entry) {
            return None;
        }
        let (kind, nets, columns, within) = match &symmetry.kind {
            doc::SymmetryKind::MirrorX {
                nets,
                columns,
                within,
            } => (SymmetryKind::MirrorX, nets, Some(columns), within),
            doc::SymmetryKind::MirrorY {
                nets,
                columns,
                within,
                ..
            } => (SymmetryKind::MirrorY, nets, Some(columns), within),
            doc::SymmetryKind::HalfTurn {
                nets,
                columns,
                within,
                ..
            } => (SymmetryKind::HalfTurn, nets, Some(columns), within),
        };
        let nets = match nets {
            doc::Nets::Pairs(pairs) => pairs
                .iter()
                .map(|(a, b)| (self.net(a), self.net(b)))
                .collect(),
            doc::Nets::Schematic(range) => self.schematic_nets(frame_nets, *range),
        };
        let mut pairs = Vec::new();
        let mut named: BTreeMap<Id, Span> = BTreeMap::new();
        for (a, b) in columns.into_iter().flatten() {
            let (Some(x), Some(y)) = (self.reference(a), self.reference(b)) else {
                continue;
            };
            // A column in at most one pair of a statement.
            for (id, r) in [(x, a), (y, b)] {
                if x == y && r.range == b.range {
                    continue;
                }
                if named.insert(id, r.range).is_some() {
                    self.fail(
                        r.range,
                        format!(
                            "`{}` is in two pairs of this statement's `columns`, where a column \
                             is in at most one",
                            r.name
                        ),
                    );
                }
            }
            if kind == SymmetryKind::MirrorY && x == y {
                self.fail(
                    a.range,
                    format!(
                        "`{}` is paired with itself in this `mirror_y`'s `columns`: under \
                         `mirror_y` every unwritten column is already its own image, and holding \
                         a column on the frame's vertical axis is `mirror_x(columns = {{{}: {}}})`",
                        a.name, a.name, a.name
                    ),
                );
                continue;
            }
            pairs.push((x, y));
        }
        let within = match within {
            Some(w) => {
                let first = self.reference(&w.first);
                let last = self.reference(&w.last);
                Some((first?, last?))
            }
            None => None,
        };
        let axis_cells = match &symmetry.kind {
            doc::SymmetryKind::MirrorY { axis, .. } => {
                axis.as_ref().and_then(|row| self.reference(row))
            }
            _ => None,
        };
        let (about_track, about) = match &symmetry.kind {
            doc::SymmetryKind::MirrorY { about, .. } => {
                (about.as_ref().and_then(|t| self.reference(t)), None)
            }
            doc::SymmetryKind::HalfTurn { about, .. } => (
                None,
                about.as_ref().and_then(|a| {
                    let x = self.contact_set(&a.a);
                    let y = self.contact_set(&a.b);
                    Some((x?, y?))
                }),
            ),
            doc::SymmetryKind::MirrorX { .. } => (None, None),
        };
        Some(Symmetry {
            kind,
            nets,
            columns: pairs,
            within,
            about_track,
            axis_cells,
            about,
            range: symmetry.range,
            text: crate::print::symmetry_text(symmetry),
            judged: Judged::default(),
        })
    }

    /// `nets = schematic()` at `range`, of a frame whose nets are
    /// `frame_nets`: each net whose image under the schematic's pairs is
    /// another, with that image, where either of the two is a net of the
    /// frame, each pair once, the lesser net first, sorted. A net of the
    /// frame whose image stands elsewhere keeps its image, so its points
    /// are listed as a written pair's would be, rather than taken as their
    /// own images. Refused where it gives no pair, as it would say nothing.
    fn schematic_nets(
        &mut self,
        frame_nets: &BTreeSet<String>,
        range: Span,
    ) -> Vec<(String, String)> {
        let mut pairs: BTreeSet<(String, String)> = BTreeSet::new();
        for (net, image) in &self.facts.images {
            if net == image || !(frame_nets.contains(net) || frame_nets.contains(image)) {
                continue;
            }
            let pair = if net < image {
                (net.clone(), image.clone())
            } else {
                (image.clone(), net.clone())
            };
            pairs.insert(pair);
        }
        if pairs.is_empty() {
            self.fail(
                range,
                "`schematic()` gives no pair here: the schematic's pairs give no net of this \
                 statement's frame an image other than itself, so every net is its own partner \
                 and `nets` can be left out",
            );
        }
        pairs.into_iter().collect()
    }

    /// The ports that `pass_through` of `rows` passes, sorted: each port of
    /// the schematic that no wire, column, rail or strap of the variant pins and
    /// that an instance of `rows` joins.
    fn passed(&self, rows: &[Id]) -> Vec<String> {
        let mut pinned: BTreeSet<&str> = BTreeSet::new();
        for (_, _, _, def) in &self.things {
            let (net, pin) = match def {
                Some(Def::Wire(w)) => (&w.net, &w.pin),
                Some(Def::Column(c)) => (&c.net, &c.pin),
                Some(Def::Rail(r)) => (&r.net, &r.pin),
                _ => continue,
            };
            if pin.is_some() {
                pinned.insert(net);
            }
        }
        pinned.extend(self.strap_pins.iter().map(String::as_str));
        let mut joined: BTreeSet<&str> = BTreeSet::new();
        for &row in rows {
            if let Some(Def::Cells(cells)) = &self.things[row.index()].3 {
                joined.extend(cells.exports.iter().map(String::as_str));
                for name in cells.pattern.devices() {
                    if let Some(device) = self.facts.devices.get(name.as_str()) {
                        joined.extend(device.nets());
                    }
                }
            }
        }
        self.facts
            .ports
            .keys()
            .filter(|port| joined.contains(port.as_str()) && !pinned.contains(port.as_str()))
            .cloned()
            .collect()
    }

    fn statement(&mut self, statement: &doc::Statement) -> Option<Statement> {
        if !self.exists(&statement.entry) {
            return None;
        }
        use doc::StatementKind as K;
        let kind = match &statement.kind {
            K::Spacing { a, b, times } => {
                let a = self.value(a).unwrap_or_default();
                let a = self.nets(a, statement.range);
                let b = self.value(b).unwrap_or_default();
                let b = self.nets(b, statement.range);
                StatementKind::Spacing {
                    a,
                    b,
                    times: self.value(times).unwrap_or_default(),
                }
            }
            K::LeastSpaces { nets, layers } => {
                let nets = self.keyword(nets).unwrap_or_default();
                let nets = self.nets(nets, statement.range);
                StatementKind::LeastSpaces {
                    nets,
                    layers: self.keyword(layers).unwrap_or_default(),
                }
            }
            K::LeastWidths { nets, layers } => {
                let nets = self.keyword(nets).unwrap_or_default();
                let nets = self.nets(nets, statement.range);
                StatementKind::LeastWidths {
                    nets,
                    layers: self.keyword(layers).unwrap_or_default(),
                }
            }
            K::NoEndPads { nets, layers, at } => {
                let nets = self.keyword(nets).unwrap_or_default();
                let mut nets = self.nets(nets, statement.range);
                let mut released = Vec::new();
                for reference in at {
                    released.push(self.released(reference));
                }
                let at: Vec<Released> = released.into_iter().collect::<Option<_>>()?;
                // `at` gives the nets, as the vias of its joins are theirs,
                // which a `no_end_pads` of the routing's vias names too.
                if !at.is_empty() {
                    nets = at.iter().map(|r| self.released_net(r)).collect();
                    nets.sort();
                    nets.dedup();
                }
                StatementKind::NoEndPads {
                    nets,
                    layers: self.keyword(layers).unwrap_or_default(),
                    at,
                }
            }
            K::Clear { first, last } => {
                let first = self.reference(first);
                let last = match last {
                    Some(last) => self.reference(last),
                    None => first,
                };
                StatementKind::Clear {
                    first: first?,
                    last: last?,
                }
            }
            K::SameMetal { devices, coverage } => {
                let devices = self.value(devices).unwrap_or_default();
                let devices = self.members(devices, statement.range);
                let coverage = match self.value(coverage).as_deref() {
                    Some("equal") => Coverage::Equal,
                    _ => Coverage::None,
                };
                StatementKind::SameMetal { devices, coverage }
            }
            K::Width {
                nets,
                value,
                layers,
            } => {
                // `None` removes the statement.
                let value = self.value(value)??;
                let nets = self.value(nets).unwrap_or_default();
                let nets = self.nets(nets, statement.range);
                StatementKind::Width {
                    nets,
                    value,
                    layers: self.keyword(layers),
                }
            }
            K::Shield { net, by } => {
                let net = self.value(net).unwrap_or_default();
                let by = self.value(by).unwrap_or_default();
                self.net_value(&net, statement.range);
                self.net_value(&by, statement.range);
                StatementKind::Shield { net, by }
            }
            K::AllowUnrelatedConductors { devices } => {
                let devices = self.value(devices).unwrap_or_default();
                StatementKind::AllowUnrelatedConductors {
                    devices: self.members(devices, statement.range),
                }
            }
            K::Abut { edges } => StatementKind::Abut {
                edges: edges
                    .iter()
                    .filter_map(|e| self.value(e))
                    .filter_map(|e| Edge::new(&e))
                    .collect(),
            },
            K::PinsAt { pins } => StatementKind::PinsAt {
                pins: self.value(pins).unwrap_or_default(),
            },
            // It holds, as evaluate refuses one that fails.
            K::Require { .. } => return None,
            K::SingleCuts { nets } => {
                let nets = self.value(nets).unwrap_or_default();
                StatementKind::SingleCuts {
                    nets: self.nets(nets, statement.range),
                }
            }
            K::LeftOf { a, b, layers } | K::Above { a, b, layers } => {
                for r in [a, b] {
                    if self.landing_here(&r.name) {
                        let word = if matches!(statement.kind, K::LeftOf { .. }) {
                            "left_of"
                        } else {
                            "above"
                        };
                        self.fail(
                            r.range,
                            format!(
                                "`{}` is a strap's landing on a rail, which the rail's end \
                                 holds: `{word}` orders no landing",
                                r.name
                            ),
                        );
                        return None;
                    }
                }
                let x = self.reference(a);
                let y = self.reference(b);
                let layers = self.keyword(layers);
                let (a, b) = (x?, y?);
                if matches!(statement.kind, K::LeftOf { .. }) {
                    StatementKind::LeftOf { a, b, layers }
                } else {
                    StatementKind::Above { a, b, layers }
                }
            }
            K::LeftOfContacts {
                column,
                contacts,
                column_first,
            } => {
                let column = self.reference(column);
                let contacts = self.contact_set(contacts);
                StatementKind::LeftOfContacts {
                    column: column?,
                    contacts: contacts?,
                    column_first: *column_first,
                }
            }
            K::LeastGap { a, b, length } | K::ExactGap { a, b, length } => {
                let length = self.value(length)??;
                let x = self.reference(a);
                let y = self.reference(b);
                let (a, b) = (x?, y?);
                if matches!(statement.kind, K::LeastGap { .. }) {
                    StatementKind::LeastGap { a, b, length }
                } else {
                    StatementKind::ExactGap { a, b, length }
                }
            }
            K::MostGap { a, b, length } => {
                let length = self.value(length)??;
                for r in [a, b] {
                    if self.landing_here(&r.name) {
                        self.fail(
                            r.range,
                            format!(
                                "`{}` is a strap's landing on a rail, which the rail's end \
                                 holds: `most_gap` bounds a labelled via on the rail, \
                                 `v := via(column)` in its list",
                                r.name
                            ),
                        );
                        return None;
                    }
                }
                let x = self.reference(a);
                let y = self.reference(b);
                StatementKind::MostGap {
                    a: x?,
                    b: y?,
                    length,
                }
            }
            K::Meet { a, b } => {
                let a = self.contact_set(a);
                let b = self.contact_set(b);
                StatementKind::Meet { a: a?, b: b? }
            }
            K::LineUp { a, b } => {
                let a = self.contact_set(a);
                let b = self.contact_set(b);
                StatementKind::LineUp { a: a?, b: b? }
            }
            K::PassThrough { rows } => {
                let rows = rows
                    .iter()
                    .map(|r| self.reference(r))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .collect::<Option<Vec<Id>>>()?;
                let ports = self.passed(&rows);
                StatementKind::PassThrough { rows, ports }
            }
            K::ExcludeFill { rows } => {
                let rows = rows
                    .iter()
                    .map(|r| self.reference(r))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .collect::<Option<Vec<Id>>>()?;
                StatementKind::ExcludeFill { rows }
            }
            K::AlignAxes { items } => {
                let items = items
                    .iter()
                    .map(|item| self.reference(item))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .collect::<Option<Vec<Id>>>()?;
                StatementKind::AlignAxes { items }
            }
            K::AlignLines { lines } => {
                let resolved = lines
                    .iter()
                    .map(|line| self.line_expr(line))
                    .collect::<Vec<_>>()
                    .into_iter()
                    .collect::<Option<Vec<LineExpr>>>()?;
                StatementKind::AlignLines { lines: resolved }
            }
            K::LineAt(spec) => {
                let resolved = self.line_at_spec(spec)?;
                StatementKind::LineAt(resolved)
            }
        };
        Some(Statement {
            kind,
            why: statement.entry.why.as_ref().map(|w| w.value.clone()),
            range: statement.range,
            text: crate::print::statement_text(statement),
        })
    }
}

/// The range of a rail's join that names a column.
fn column_range(join: &doc::RailJoin) -> Span {
    match join {
        doc::RailJoin::Column(column) => column.range,
        doc::RailJoin::Via(via) => via.range,
        doc::RailJoin::Contacts(contacts) => contacts.range,
        doc::RailJoin::Gate(gate) => gate.range,
    }
}
