// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rules that hold a block's call tree of subcells together, over a
//! neutral summary of each cut, which each front end that cuts a block's
//! layout fills: Stick's front end from a diagram's parse
//! (frontend/parts.rs), and a procedural layout's host from its script's
//! declarations (stick_format.md, "Subcells"; decisions/routing.md, "The
//! rules that hold a call tree of subcells together are one crate's, ...").
//!
//! A subcell is a part of its block's layout drawn apart, which a row of
//! cells of its caller places: the block's own layout calls the subcells of
//! level 1, and a subcell of level k those of level k + 1, each called once.
//! It has no schematic of its own: its cut is of the block's circuit. It owns
//! the devices that its own rows draw, the instances that its own rows of
//! cells place, and what the subcells that it calls own, at every level
//! ([`Tree::owns`]). Its ports are the nets that cross its cut, which each
//! front end finds by its own reading of the cut and gives the summary as it
//! found them ([`Port`]): Stick's from the metal on either side of it, a
//! script's from its declarations.
//!
//! The crate holds two summaries:
//!
//! - [`Calls`], the call tree whatever the variant, each call at its place,
//!   with the levels ([`Calls::levels`]) and the calls deeper than the
//!   block's `subcell_depth` ([`Calls::beyond`]);
//! - [`Tree`], the call tree in one variant, with each layout's summary
//!   ([`Drawing`], and [`Cut`] for a subcell), which [`Tree::check`] holds
//!   together.
//!
//! Every refusal ([`Refusal`]) stands at the place of what it is about, which
//! the summary's items carry as `S`, the front end's own kind of place: a
//! range of the diagram's text for Stick's front end, a place in the script
//! for the host. The rules read no front end's syntax tree, nor anything but
//! the summary, and say what they refuse in the words of the front end that
//! asks ([`Words`]): a diagram's `pass_through`, a script's `export`.
//!
//! A procedural layout's host fills the summary from its plan of each cut
//! (proposals/done/stick_hierarchy.md, Phase 3, "The form";
//! procedural_layouts.md, "Subcells"), each item at the call in the script
//! that declares it, as each field's documentation says. A subcell there is a
//! call of a top-level `def` of the script that a `cells` call is given, the
//! function itself, of no parameters, named after it, or bound to its
//! arguments by `subcell`, named after the function and its arguments,
//! `slice(1)`, each call a cut of its own, which the rules take by its name
//! as a diagram's `def`. The host tells its function from a host word by the
//! binding's provenance, a `def` in the script's own text, or by the
//! callable's kind, never by a module name alone, as a host word's name stays
//! bound in the module. The plan runs
//! each cut's function only up to its `place_rows`, so a cut's exports, its
//! pins, and its statements after its rows, its `pins_at` and its waivers,
//! aren't known when it checks the tree: it checks the tree but those
//! ([`Tree::check_planned`]), and the host checks each cut's exports and
//! statements once the cut's function has run whole, against the planned
//! ownership ([`Tree::check_ran`]). The two together are [`Tree::check`]'s
//! rules, in its order.

use std::collections::{BTreeMap, BTreeSet};

#[cfg(test)]
#[path = "cuts_tests.rs"]
mod tests;

/// A name and its place: a device's, an instance's or a net's, where a row
/// or a statement writes it, or a subcell's, at its call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item<S> {
    /// The name.
    pub name: String,
    /// Where it is written.
    pub at: S,
}

impl<S> Item<S> {
    /// `name` at `at`.
    pub fn new(name: impl Into<String>, at: S) -> Item<S> {
        Item {
            name: name.into(),
            at,
        }
    }
}

/// A refusal of the rules, at the place of what it is about, in words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal<S> {
    /// Where it stands.
    pub at: S,
    /// What fails.
    pub message: String,
}

impl<S> Refusal<S> {
    fn new(at: S, message: String) -> Refusal<S> {
        Refusal { at, message }
    }
}

/// The front end whose words a refusal speaks, where the two front ends'
/// words differ: what a subcell's call is, what makes its pins, and what a
/// layout of the call tree is called.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Words {
    /// A stick diagram's, Stick's front end's: a subcell called as
    /// `cells(name())`, its pins its wires', rails', columns' and straps',
    /// and its rows' cells' pins passed by `pass_through`; each layout a
    /// diagram.
    Diagram,
    /// A procedural layout's, the host's: a subcell placed as
    /// `cells("row", name)` or `cells("row", subcell(name, ...))`, its pins
    /// its `export`s, a cell's pin among
    /// them; each layout a function's, `layout()` the block's own.
    Script,
}

// ---- The call tree, whatever the variant ----

/// A block's call tree whatever the variant: each call that its layouts
/// write, the block's own and each subcell's, whether or not a variant draws
/// it, as a subcell's level is the same in every variant that draws it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Calls<S> {
    /// The calls that the block's own layout writes, each the subcell's name
    /// at its call, in the order written.
    pub block: Vec<Item<S>>,
    /// Each subcell that the block's layout defines, in the order defined,
    /// with the calls that its own layout writes.
    pub subcells: Vec<Defined<S>>,
}

/// A subcell as defined, with the calls that its own layout writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defined<S> {
    /// Its name.
    pub name: String,
    /// The calls of its layout, each the subcell's name at its call, in the
    /// order written.
    pub calls: Vec<Item<S>>,
}

impl<S: Clone> Calls<S> {
    /// The subcell `name` as defined, the first so named.
    fn subcell(&self, name: &str) -> Option<&Defined<S>> {
        self.subcells.iter().find(|s| s.name == name)
    }

    /// Each subcell that the call tree reaches, by its name, with its level
    /// and its call: 1 where the block's own layout calls it, k + 1 where a
    /// subcell of level k does. As each subcell is called once and no cycle
    /// of calls stands, which the front ends hold, the calls are a tree, and
    /// a subcell's level is the same in every variant that draws it. A
    /// subcell that nothing calls isn't here.
    pub fn levels(&self) -> BTreeMap<String, (usize, S)> {
        let mut found: BTreeMap<String, (usize, S)> = BTreeMap::new();
        let mut pending: Vec<(&Item<S>, usize)> = self.block.iter().map(|call| (call, 1)).collect();
        while let Some((call, level)) = pending.pop() {
            if found.contains_key(&call.name) {
                continue;
            }
            found.insert(call.name.clone(), (level, call.at.clone()));
            if let Some(subcell) = self.subcell(&call.name) {
                pending.extend(subcell.calls.iter().map(|callee| (callee, level + 1)));
            }
        }
        found
    }
}

impl<S: Clone + Ord> Calls<S> {
    /// Each call whose subcell would stand at a level beyond `depth`, the
    /// block's `subcell_depth`, which bounds the levels of its subcells that
    /// its build draws (`ledare_block`): a refusal at the call, naming the
    /// subcell, its caller and the depth that its block needs, in every
    /// variant, as its level is the same in each ([`Calls::levels`]), in the
    /// order of their places, in a diagram's words.
    pub fn beyond(&self, depth: usize) -> Vec<Refusal<S>> {
        self.beyond_in(depth, Words::Diagram)
    }

    /// [`Calls::beyond`], in the words of the front end `words`: a
    /// diagram's call of the subcell, `name()`, or a script's placing of it
    /// by `cells`.
    pub fn beyond_in(&self, depth: usize, words: Words) -> Vec<Refusal<S>> {
        let levels = self.levels();
        let deepest = levels.values().map(|(level, _)| *level).max().unwrap_or(0);
        let mut found: Vec<Refusal<S>> = Vec::new();
        for subcell in &self.subcells {
            for callee in &subcell.calls {
                let Some(&(level, _)) = levels.get(&callee.name) else {
                    continue;
                };
                if level > depth {
                    let called = match words {
                        Words::Diagram => format!(
                            "`{}()` is called from the subcell `{}`",
                            callee.name, subcell.name
                        ),
                        Words::Script => format!(
                            "the subcell `{}` is placed by the subcell `{}`",
                            callee.name, subcell.name
                        ),
                    };
                    found.push(Refusal::new(
                        callee.at.clone(),
                        format!(
                            "{called}, at level {level} of the block's subcells, but the \
                             block's `subcell_depth` is {depth}, the levels that its build \
                             draws: nesting {deepest} levels deep needs \
                             `subcell_depth = {deepest}` on the block (`ledare_block`)"
                        ),
                    ));
                }
            }
        }
        found.sort_by(|a, b| a.at.cmp(&b.at));
        found
    }
}

// ---- The call tree in one variant ----

/// A block's call tree in one variant: what the rules read of its circuit,
/// the block's own layout, and the cut of each subcell that the variant
/// draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tree<S> {
    /// Whether the block's layout is cut into subcells, in any variant: then
    /// its call tree draws each device and places each instance of its
    /// circuit, where a layout without subcells leaves that count to
    /// `Layout.finish`. Stick's front end says so where the file defines a
    /// subcell, whether or not this variant calls it.
    pub has_subcells: bool,
    /// The devices and instances of the block's circuit, by name, each with
    /// what it is, in words, as "a MOSFET" or "an instance of a block".
    pub devices: BTreeMap<String, String>,
    /// The capacitors of the block's circuit that rows of capacitor units
    /// may draw, by name, each with what the rules read of it: those that
    /// several layouts draw in part are held to it ([`Capacitor`]), a
    /// diagram's and a script's alike.
    pub capacitors: BTreeMap<String, Capacitor>,
    /// The circuit's pairs of devices or instances, symmetric and mirrored,
    /// each as declared, in the order declared: the schematic's, which no
    /// cut owns, as a pair split between two cuts is no one cut's.
    pub pairs: Vec<(String, String)>,
    /// The block's own layout. Its [`Drawing::at`] is its whole: a
    /// diagram's `layout(...)`, a script's `def layout():`.
    pub block: Drawing<S>,
    /// Each subcell of the call tree in the variant, those that the block's
    /// own layout calls there and those that they call, at every level, in
    /// the order defined.
    pub subcells: Vec<Cut<S>>,
}

/// What one layout of a call tree draws itself in a variant, the block's own
/// or a subcell's, but its callees' drawings, each at the row that draws it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drawing<S> {
    /// Where the layout is written, at which a refusal about the whole of it
    /// stands: the block's own layout's whole, or a subcell's name where it
    /// is defined, a diagram's `def` or a script's.
    pub at: S,
    /// The devices that its own rows draw whole, of transistors and
    /// passives, each at its row, in the order of its rows: every one but
    /// those of its rows of capacitor units (`units`).
    pub devices: Vec<Item<S>>,
    /// The capacitors that its own rows of capacitor units draw, each with
    /// the units that they hold of it, at the first row that holds one, in
    /// the order of its rows: a capacitor may stand in part in several
    /// layouts, each its own count of its units (docs/procedural_layouts.md,
    /// "Subcells").
    pub units: Vec<Units<S>>,
    /// The instances that its own rows of cells place, each at its row, in
    /// the order of its rows.
    pub instances: Vec<Item<S>>,
    /// The subcells that it calls, each at the row of cells that places it,
    /// in the order of its rows.
    pub calls: Vec<Call<S>>,
}

/// A capacitor that a layout's own rows of capacitor units draw
/// ([`Drawing::units`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Units<S> {
    /// The capacitor.
    pub name: String,
    /// The units of it that the layout's rows hold, every row's together.
    pub count: i64,
    /// Whether its rows turn its units a quarter, in the layout's own
    /// frame, as the first row that holds one turns them: the rows'
    /// placement holds a layout's rows of a capacitor that isn't square to
    /// one turn.
    pub quarter: bool,
    /// The first row that holds one.
    pub at: S,
}

/// What the rules read of a capacitor of the block's circuit
/// ([`Tree::capacitors`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacitor {
    /// Its multiplier, its units in all.
    pub multiplier: i64,
    /// Whether its width is its length, so that a unit turned a quarter is
    /// of its size as LVS compares it.
    pub square: bool,
}

/// A row of cells that places a subcell: its call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call<S> {
    /// The subcell's name: a diagram's `def`'s, a script's call's cut's,
    /// its function's with its arguments where it has some.
    pub subcell: String,
    /// The row of cells, where a diagram's `cells(name())` or a script's
    /// `cells("row", name)` or `cells("row", subcell(name, ...))` stands.
    pub at: S,
    /// The row's turn of the subcell, in degrees, 0, 90, 180 or 270: 0
    /// where the row doesn't turn it.
    pub turn: i64,
}

/// A row of cells that places subcells among other cells, subcells or the
/// circuit's instances, which a script's row may (procedural_layouts.md,
/// "Subcells"; [`Tree::among_refused`]): a diagram's front end places a
/// subcell alone in its row, and gives none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Among<S> {
    /// The subcells that it places, each by its name.
    pub subcells: Vec<String>,
    /// The row of cells, where a script's `cells("row", [...])` stands.
    pub at: S,
}

/// A subcell's cut of its block's circuit in a variant, and what the rules
/// read of its layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cut<S> {
    /// Its name, a diagram's `def`'s or a script's top-level function's.
    pub name: String,
    /// What it draws itself, its [`Drawing::at`] its name where defined.
    pub drawing: Drawing<S>,
    /// The nets that cross its cut, sorted, each with what joins it on the
    /// other side, as its front end found them: Stick's from what it owns
    /// and the metal of the drawings outside it, a script's from its
    /// declarations, the nets of what it owns that something outside it also
    /// has, a device, an instance or a rail of another cut, or that are the
    /// block's ports.
    pub ports: Vec<Port>,
    /// The pins that its layout makes, each of its net, at the wire, column,
    /// rail or strap that a diagram pins, or a script's `export`, in the
    /// order of its layout: a script's exports are its pins.
    pub pins: Vec<Item<S>>,
    /// The ports that a diagram's `pass_through` passes, its rows' cells'
    /// pins, each at its statement; a script has none, as it exports a
    /// cell's pin instead.
    pub pass_throughs: Vec<Item<S>>,
    /// Whether it has a real axis, at its x = 0, which its rows align on, as
    /// its front end found it: a diagram's one frame with a row whose
    /// pattern has a `|`, or a row of cells that calls a subcell with one and
    /// turns it no quarter; a script's from its declarations alike.
    pub axis: bool,
    /// Owned devices and instances pictured left to right about vertical `|`
    /// (`Part.left_to_right_devices`): pairs mirrored across `|` in single-frame
    /// own rows, plus credits composed from lone callees turned 0 or 180. A
    /// whole pair owned by this subcell is accepted only when both members
    /// stand here (with [`Cut::axis`]) or both stand in
    /// [`Cut::top_to_bottom_devices`].
    pub left_to_right_devices: BTreeSet<String>,
    /// Owned devices and instances verified to be pictured top to bottom
    /// (`Part.top_to_bottom_devices`): pairs from checked `mirror_y`
    /// correspondences or passive row `images`, plus verified credits
    /// composed device-by-device from lone callees turned 0 or 180. A pair
    /// owned by this subcell without left-to-right credit is accepted only
    /// when both of its members stand here.
    pub top_to_bottom_devices: BTreeSet<String>,
    /// Its statements that the rules read, in the order of its layout.
    pub statements: Vec<Statement<S>>,
}

/// A net that crosses a cut.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// The net.
    pub net: String,
    /// What joins it on the other side of the cut, in words, which a refusal
    /// gives as its reason: "it is a port of the block", "\"M3\", which it
    /// doesn't own, joins it", "the block's own layout draws metal of it".
    pub why: String,
}

/// A subcell's statement that the rules read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Statement<S> {
    /// A `pins_at`, at its call.
    PinsAt(S),
    /// A waiver of a matched group, `allow_unrelated_conductors`: its
    /// members, as written, at its call.
    Waiver {
        /// The group's members: devices of the block's circuit, or a placed
        /// block's devices by their paths, `XC/M1`, whose group the placed
        /// block draws whole, which the subcell waives where it places the
        /// block, as its front end checks.
        members: Vec<String>,
        /// The call.
        at: S,
    },
}

impl<S> Cut<S> {
    /// The nets of the pins that it gives its caller, its pins' and its
    /// pass-throughs', which the row of cells that calls it takes as its
    /// contacts.
    pub fn exports(&self) -> BTreeSet<&str> {
        self.pins
            .iter()
            .chain(&self.pass_throughs)
            .map(|pin| pin.name.as_str())
            .collect()
    }
}

impl<S> Tree<S> {
    /// What the subcell `index` of [`Tree::subcells`] owns: the devices and
    /// instances that its own rows draw, a capacitor of which they draw some
    /// units among them, and those that the subcells that it calls own, at
    /// every level.
    pub fn owns(&self, index: usize) -> BTreeSet<&str> {
        let mut found = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut pending = vec![index];
        while let Some(k) = pending.pop() {
            if !seen.insert(k) {
                continue;
            }
            let drawing = &self.subcells[k].drawing;
            found.extend(
                drawing
                    .devices
                    .iter()
                    .chain(&drawing.instances)
                    .map(|item| item.name.as_str())
                    .chain(drawing.units.iter().map(|u| u.name.as_str())),
            );
            pending.extend(
                drawing
                    .calls
                    .iter()
                    .filter_map(|call| self.subcells.iter().position(|s| s.name == call.subcell)),
            );
        }
        found
    }

    /// The first of the circuit's pairs that `owned` owns both of.
    fn pair_in(&self, owned: &BTreeSet<&str>) -> Option<&(String, String)> {
        self.pairs
            .iter()
            .find(|(a, b)| owned.contains(a.as_str()) && owned.contains(b.as_str()))
    }

    /// Whether the subtree of subcell `index` draws `device` in part (some
    /// units of a capacitor, and fewer than its multiplier, in rows of
    /// capacitor units).
    fn subtree_in_part(&self, index: usize, device: &str) -> bool {
        let Some(capacitor) = self.capacitors.get(device) else {
            return false;
        };
        let mut count: i64 = 0;
        let mut seen = BTreeSet::new();
        let mut pending = vec![index];
        while let Some(k) = pending.pop() {
            if !seen.insert(k) {
                continue;
            }
            let drawing = &self.subcells[k].drawing;
            if drawing.devices.iter().any(|d| d.name == device) {
                return false;
            }
            for u in &drawing.units {
                if u.name == device {
                    count = count.saturating_add(u.count);
                }
            }
            pending.extend(
                drawing
                    .calls
                    .iter()
                    .filter_map(|call| self.subcells.iter().position(|s| s.name == call.subcell)),
            );
        }
        count > 0 && count < capacitor.multiplier
    }
}

/// Which of the tree's rules a check holds: all of them, as a diagram's front
/// end holds them at once; those that a script's plan can, every rule but a
/// cut's exports and its statements, which its function states after its
/// rows; or those of one cut, by its index among [`Tree::subcells`], once
/// its function has run whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    Whole,
    Planned,
    Ran(usize),
}

impl Scope {
    /// Whether it holds the rules of the whole tree and of each cut's
    /// ownership, which the plan knows.
    fn planned(self) -> bool {
        matches!(self, Scope::Whole | Scope::Planned)
    }

    /// Whether it holds the exports and the statements of the subcell
    /// `index`, which its function states after its rows.
    fn ran(self, index: usize) -> bool {
        match self {
            Scope::Whole => true,
            Scope::Planned => false,
            Scope::Ran(ran) => ran == index,
        }
    }
}

impl<S: Clone> Tree<S> {
    /// The rules that hold the call tree together in the variant
    /// (stick_format.md, "Subcells", "The call tree is checked whole"), each
    /// refusal at its place, in the order of the rules, in a diagram's words
    /// ([`Words::Diagram`]):
    ///
    /// - the block's layout and its subcells draw each device, and place
    ///   each instance, of the block's circuit in exactly one layout: one
    ///   that two draw is refused at the second's row, and, in a layout with
    ///   subcells ([`Tree::has_subcells`]), one that none draws at the
    ///   block's layout (proposals/done/stick_hierarchy.md, "What a subcell is
    ///   drawn and checked against"). A layout without subcells leaves that
    ///   to `Layout.finish`, which counts the devices that the cell draws.
    ///   But a capacitor that rows of capacitor units draw may stand in part
    ///   in several layouts ([`Drawing::units`]), and is refused where a
    ///   row of its own draws it in one of them;
    /// - a capacitor drawn in part in rows of units, by several layouts or
    ///   by a subcell alone short of its multiplier, has, between the
    ///   layouts that draw it so, as many units as its multiplier, and of
    ///   one that isn't square, every layout's units stand turned a quarter
    ///   in the block's frame, or none, each layout's turn composed with its
    ///   placements' ([`Tree::capacitors`]);
    /// - no pair of the schematic's, symmetric or mirrored, is split between
    ///   two layouts, which the rows' placement, checking each layout's rows
    ///   alone, wouldn't see, a subcell and one that it calls among them, as
    ///   each is solved apart: a member drawn in part by several is split;
    /// - a subcell is named as no device or instance of the block's circuit,
    ///   as its row places it as an instance of its name, which the
    ///   placement, the drawing and the flatten would take for the
    ///   circuit's;
    /// - a subcell pins, or passes through, each net that crosses its cut,
    ///   and pins no other, as no parent would join it, at every level: a
    ///   subcell that a subcell calls is its placer's to join, as one that
    ///   the block calls is the block's;
    /// - a subcell that draws a pair, itself or through the subcells that it
    ///   calls, has a real vertical axis ([`Cut::axis`]) or both members of
    ///   that pair verified in [`Cut::top_to_bottom_devices`], composed level
    ///   by level, as the rows' check of its pairs is silent without one;
    /// - a subcell states no `pins_at`, as its pins are its placer's to
    ///   join, at no edge of the block's, and it waives, by
    ///   `allow_unrelated_conductors`, only a matched group that it draws
    ///   whole itself, every unit of every member in its own rows: a group
    ///   that several layouts draw, a member's units among them, a subcell and one
    ///   that it calls among them, is the block's own layout's to waive, as
    ///   the block's cell is where matching measures it, but a placed
    ///   block's group, named by its members' paths, which the block draws
    ///   whole ([`Statement::Waiver`]);
    /// - no row of cells, the block's or a subcell's, turns a quarter a
    ///   subcell that draws a pair, itself or through the subcells that it
    ///   calls, never.
    ///
    /// [`Tree::check_planned`] and [`Tree::check_ran`] are its rules in
    /// two parts, for a front end that knows a cut's exports and statements
    /// only once the cut's function has run.
    pub fn check(&self) -> Vec<Refusal<S>> {
        self.rules(Words::Diagram, Scope::Whole)
    }

    /// The rules of [`Tree::check`] but each cut's exports and statements,
    /// in their order, in the words of `words`: what a front end that runs
    /// each cut's function only up to its rows, as a script's plan does,
    /// knows of the tree, its [`Cut::pins`] and [`Cut::statements`] read by
    /// none of them.
    pub fn check_planned(&self, words: Words) -> Vec<Refusal<S>> {
        self.rules(words, Scope::Planned)
    }

    /// The rules of [`Tree::check`] of the exports and the statements of
    /// the subcell `index` of [`Tree::subcells`] alone, in their order, in
    /// the words of `words`, once its function has run whole, against the
    /// ownership that the tree's other items plan: each net that crosses its
    /// cut pinned or passed through, no other pinned, no `pins_at`, and a
    /// waiver of its own drawing alone. With [`Tree::check_planned`], every
    /// rule of [`Tree::check`].
    pub fn check_ran(&self, index: usize, words: Words) -> Vec<Refusal<S>> {
        self.rules(words, Scope::Ran(index))
    }

    /// The rules that `scope` holds, in [`Tree::check`]'s order, in the
    /// words of `words`.
    fn rules(&self, words: Words, scope: Scope) -> Vec<Refusal<S>> {
        let mut found = Vec::new();
        // What each front end calls a layout of the call tree.
        let layout = match words {
            Words::Diagram => "diagram",
            Words::Script => "layout",
        };
        // Each layout's name, the block's own layout first.
        let names: Vec<String> = std::iter::once("the block's own layout".to_string())
            .chain(
                self.subcells
                    .iter()
                    .map(|s| format!("the subcell `{}`", s.name)),
            )
            .collect();
        let drawings: Vec<&Drawing<S>> = std::iter::once(&self.block)
            .chain(self.subcells.iter().map(|s| &s.drawing))
            .collect();
        // Whether the layout `k` draws `name` in rows of capacitor units.
        let in_units = |k: usize, name: &str| drawings[k].units.iter().any(|u| u.name == name);
        // Each device and instance, the layout that draws it first and its
        // row; each layout that draws it, in the layouts' order, as a
        // capacitor that rows of capacitor units draw may stand in part in
        // several; and where each layout draws it first.
        let mut owner: BTreeMap<&str, (usize, &S)> = BTreeMap::new();
        let mut drawers: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        let mut rows: BTreeMap<(&str, usize), &S> = BTreeMap::new();
        for (k, drawing) in drawings.iter().enumerate() {
            let items = (drawing.devices.iter())
                .map(|i| ("draws", i.name.as_str(), &i.at, false))
                .chain(
                    (drawing.units.iter())
                        .map(|u| ("draws units of", u.name.as_str(), &u.at, true)),
                )
                .chain(
                    (drawing.instances.iter()).map(|i| ("places", i.name.as_str(), &i.at, false)),
                );
            for (what, name, at, units) in items {
                let drawn = drawers.entry(name).or_default();
                if !drawn.contains(&k) {
                    drawn.push(k);
                }
                rows.entry((name, k)).or_insert(at);
                match owner.get(name) {
                    Some(&(first, _)) if first != k => {
                        if !scope.planned() || (units && in_units(first, name)) {
                            continue;
                        }
                        let message = if units || in_units(first, name) {
                            let (whole, part) = if units { (first, k) } else { (k, first) };
                            format!(
                                "{name:?} is drawn by a row of its own in {}, and {} draws units \
                                 of it in rows of capacitor units: a capacitor that a row of its \
                                 own draws is whole, in one {layout}, and only one that rows of \
                                 capacitor units alone draw stands in part in several, each some \
                                 of its units",
                                names[whole], names[part]
                            )
                        } else {
                            format!(
                                "{name:?} is drawn by {} too: the block's layout and its subcells \
                                 draw each device and place each instance once between them, and \
                                 {} {what} it here",
                                names[first], names[k]
                            )
                        };
                        found.push(Refusal::new(at.clone(), message));
                    }
                    Some(_) => {}
                    None => {
                        owner.insert(name, (k, at));
                    }
                }
            }
        }
        if self.has_subcells && scope.planned() {
            for name in self.devices.keys() {
                if !owner.contains_key(name.as_str()) {
                    let whole = match words {
                        Words::Diagram => "a diagram with subcells",
                        Words::Script => "a script with subcells",
                    };
                    let own = match words {
                        Words::Diagram => "the block's own layout",
                        Words::Script => "`layout()`",
                    };
                    found.push(Refusal::new(
                        self.block.at.clone(),
                        format!(
                            "{name:?} is drawn by no {layout}: {whole} draws each device and \
                             places each instance of its block's circuit exactly once, in {own} \
                             or in a subcell that it calls"
                        ),
                    ));
                }
            }
        }
        if scope.planned() {
            found.extend(self.units_refused(&drawings, &names, layout));
        }
        let mut split_pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
        for (a, b) in self.pairs.iter().filter(|_| scope.planned()) {
            // Every layout that draws a member, whole or some of its
            // units, in the layouts' order.
            let mut layouts: Vec<usize> = [a, b]
                .iter()
                .filter_map(|member| drawers.get(member.as_str()))
                .flatten()
                .copied()
                .collect();
            layouts.sort_unstable();
            layouts.dedup();
            let (Some(&x), Some(&y)) = (layouts.first(), layouts.get(1)) else {
                continue;
            };
            // A pair whose members rows of capacitor units alone draw, in
            // every layout that draws either, stands in tiles: each layout
            // draws as many units of one member as of the other, and the
            // rows' pairs check holds each to picture the pair about its
            // axis (rows/inputs.rs). Any other, a pair of devices or of
            // instances that a layout draws or places whole among them,
            // stays in one layout.
            let whole = |k: usize| {
                (drawings[k].devices.iter())
                    .chain(&drawings[k].instances)
                    .any(|d| d.name == a.as_str() || d.name == b.as_str())
            };
            if !layouts.iter().any(|&k| whole(k)) {
                let count = |k: usize, member: &str| -> i64 {
                    (drawings[k].units.iter())
                        .filter(|u| u.name == member)
                        .map(|u| u.count)
                        .sum()
                };
                for &k in &layouts {
                    let (m, n) = (count(k, a), count(k, b));
                    if m == n {
                        continue;
                    }
                    let at = rows
                        .get(&(a.as_str(), k))
                        .or_else(|| rows.get(&(b.as_str(), k)))
                        .copied()
                        .expect("a layout of a member draws it at a row");
                    found.push(Refusal::new(
                        at.clone(),
                        format!(
                            "{} draws {m} {} of {a:?} and {n} of {b:?}, a pair of the schematic's \
                             that several {layout}s draw: each {layout} that draws units of a \
                             pair's member draws as many of the other, its mirrored rows of \
                             units and its tiles picturing the pair about its axis",
                            names[k],
                            if m == 1 { "unit" } else { "units" }
                        ),
                    ));
                }
                continue;
            }
            split_pairs.insert((a.as_str(), b.as_str()));
            // At the row of the later layout's.
            let at = rows
                .get(&(b.as_str(), y))
                .or_else(|| rows.get(&(a.as_str(), y)))
                .copied()
                .expect("a layout of a member draws it at a row");
            found.push(Refusal::new(
                at.clone(),
                format!(
                    "the pair {a:?} and {b:?} is split between {} and {}: a pair stands in one \
                     {layout}, about its axis, as no statement holds a point of one solve \
                     against one of another",
                    names[x], names[y]
                ),
            ));
        }
        for (index, cut) in self.subcells.iter().enumerate() {
            // Its layout's number, after the block's own layout's.
            let k = index + 1;
            let at = &cut.drawing.at;
            if scope.planned()
                && let Some(what) = self.devices.get(&cut.name)
            {
                found.push(Refusal::new(
                    at.clone(),
                    format!(
                        "the subcell `{0}` is named after {1} in the block's circuit, `{0}`: the \
                         row that calls it places it as an instance of its name, which the \
                         placement, the drawing and the flatten would take for the circuit's, so \
                         name the subcell otherwise",
                        cut.name, what
                    ),
                ));
            }
            if scope.ran(index) {
                found.extend(self.exports_refused(cut, words));
            }
            if scope.planned() {
                let owned = self.owns(index);
                let l2r_covers = |a: &str, b: &str| {
                    cut.axis
                        && cut.left_to_right_devices.contains(a)
                        && cut.left_to_right_devices.contains(b)
                };
                let t2b_covers = |a: &str, b: &str| {
                    cut.top_to_bottom_devices.contains(a) && cut.top_to_bottom_devices.contains(b)
                };
                if let Some((a, b)) = self.pairs.iter().find(|(a, b)| {
                    if split_pairs.contains(&(a.as_str(), b.as_str()))
                        || !owned.contains(a.as_str())
                        || !owned.contains(b.as_str())
                    {
                        return false;
                    }
                    if self.subtree_in_part(index, a) || self.subtree_in_part(index, b) {
                        !cut.axis
                    } else {
                        !l2r_covers(a, b) && !t2b_covers(a, b)
                    }
                }) {
                    // Drawn by a subcell that it calls, at some level, rather
                    // than by its own rows.
                    let through = owner
                        .get(a.as_str())
                        .map(|&(o, _)| o)
                        .filter(|&o| o != k)
                        .map(|o| format!(", which {} draws,", names[o]))
                        .unwrap_or_else(|| ",".to_string());
                    let calls = match words {
                        Words::Diagram => " or a row of cells that calls a subcell with one",
                        Words::Script => " or a row of cells that places a subcell with one",
                    };
                    let top_to_bottom = match words {
                        Words::Diagram => {
                            "or a whole-frame `mirror_y` (without `within`) pairing their rows \
                             and contacts top to bottom"
                        }
                        Words::Script => {
                            "or passive rows paired top to bottom with `top_to_bottom(...)` \
                             before single-frame `place_rows(..., images = ...)`"
                        }
                    };
                    let message = if !cut.axis {
                        format!(
                            "the subcell `{}` draws the pair {a:?} and {b:?}{through} but has no \
                             axis: a subcell that draws a pair has a real vertical axis at its x = \
                             0, in its one frame, through a row whose pattern has a `|`{}, \
                             {top_to_bottom}",
                            cut.name,
                            if through == "," { "" } else { calls }
                        )
                    } else {
                        format!(
                            "the subcell `{}` draws the pair {a:?} and {b:?}{through} but its \
                             vertical axis (`|`) does not mirror them as images: mirror {a:?} and \
                             {b:?} across `|` in a row of its own{}, {top_to_bottom}",
                            cut.name,
                            if through == "," {
                                ""
                            } else {
                                " (or in a callee)"
                            }
                        )
                    };
                    found.push(Refusal::new(at.clone(), message));
                }
            }
            if scope.ran(index) {
                found.extend(self.statements_refused(cut, k, &drawers, &names, words));
            }
        }
        // A subcell turned a quarter, in a row of cells of the block's own
        // layout or of a subcell's, stands as a turned child block does, its
        // passives' turns composed with its own by its placer
        // (layout/subcells.py), but one that draws a pair of the
        // schematic's, itself or through the subcells that it calls, as it
        // owns what they own, is refused for good, as the turn would lay its
        // vertical axis across the row's or its horizontal axis upright
        // (proposals/done/stick_hierarchy.md, "Symmetry across a cut";
        // proposals/done/frame_fill.md, step 9).
        let calls = drawings
            .iter()
            .flat_map(|drawing| &drawing.calls)
            .filter(|_| scope.planned());
        for call in calls {
            if call.turn != 90 && call.turn != 270 {
                continue;
            }
            let paired = self.subcells.iter().enumerate().any(|(index, s)| {
                s.name == call.subcell && self.pair_in(&self.owns(index)).is_some()
            });
            if paired {
                found.push(Refusal::new(
                    call.at.clone(),
                    format!(
                        "the subcell `{}` is turned {}, but draws a pair of the schematic's about \
                         its axis: a quarter turn would lay its vertical axis across the row's or \
                         its horizontal axis upright, where the block's pairs and its fill are \
                         mirrored about those axes, so turn it 180, or not at all",
                        call.subcell, call.turn
                    ),
                ));
            }
        }
        found
    }

    /// Each subcell of `rows`, rows of cells that place subcells among other
    /// cells, that stands alone in its row, each refused at its row, in a
    /// script's words, the only front end that gives such rows: one with an
    /// axis of its own ([`Cut::axis`]), as the row's centring among other
    /// cells would move it off the row's; and one that draws a member of a
    /// pair of the schematic's, itself or through the subcells that it
    /// places, as its place against the block's axis, on which the pair's
    /// symmetry rests, is its row's to keep, which the centring would decide
    /// silently (a pair split between two cuts, which the plan refuses
    /// too, among them). Any other stands among a row's cells as a placed
    /// block's cell does. The rows' placement holds the same rule of the
    /// subcells that it is given (rows/instances.rs, `Subcell::alone`).
    pub fn among_refused(&self, rows: &[Among<S>]) -> Vec<Refusal<S>> {
        let mut found = Vec::new();
        for row in rows {
            for name in &row.subcells {
                let Some(index) = self.subcells.iter().position(|s| s.name == *name) else {
                    continue;
                };
                let owns = self.owns(index);
                let member = (self.pairs.iter())
                    .find(|(a, b)| owns.contains(a.as_str()) || owns.contains(b.as_str()));
                let why = match (self.subcells[index].axis, member) {
                    (true, _) => "has an axis of its own, at its x = 0, which the row's centring \
                                  among other cells would move off the row's"
                        .to_string(),
                    (false, Some((a, b))) => {
                        let drawn = if owns.contains(a.as_str()) { a } else { b };
                        format!(
                            "draws {drawn:?}, a member of the pair {a:?} and {b:?} of the \
                             schematic's, whose place against the block's axis, on which the \
                             pair's symmetry rests, the row keeps, where the centring among \
                             other cells would decide it silently"
                        )
                    }
                    (false, None) => continue,
                };
                found.push(Refusal::new(
                    row.at.clone(),
                    format!(
                        "the subcell `{name}` stands among other cells of its row of cells, but \
                         {why}: a subcell with an axis, or one that draws a member of a pair, \
                         stands alone in its row, its call the row's whole pattern"
                    ),
                ));
            }
        }
        found
    }

    /// The turn of each of `drawings`, the block's own layout's first, then
    /// each subcell's, in its block's frame, in degrees, 0 to 270: each
    /// subcell's row's turn of it composed with its placer's, from the
    /// block's own layout down; a mirror turns no quarter.
    fn turns(&self, drawings: &[&Drawing<S>]) -> Vec<i64> {
        let mut turns = vec![0; drawings.len()];
        let mut pending = vec![0];
        let mut seen = BTreeSet::new();
        while let Some(k) = pending.pop() {
            if !seen.insert(k) {
                continue;
            }
            for call in &drawings[k].calls {
                if let Some(j) = self.subcells.iter().position(|s| s.name == call.subcell) {
                    turns[j + 1] = (turns[k] + call.turn).rem_euclid(360);
                    pending.push(j + 1);
                }
            }
        }
        turns
    }

    /// What the rules refuse of the capacitors that `drawings`, the block's
    /// own layout's first, then each subcell's, named `names`, draw in part
    /// in rows of capacitor units, several layouts some units each or a
    /// subcell alone fewer than all, each refusal in the words of a front
    /// end that calls a layout `layout`, in the capacitors' order:
    ///
    /// - their units, every layout's count together, other than the
    ///   capacitor's multiplier, at the block's own layout, naming each
    ///   layout's count, as no one layout's rows see the others';
    /// - of a capacitor that isn't square, units that stand turned a
    ///   quarter in one layout and not in another, each layout's rows' turn
    ///   composed with its placements' (a quarter and three quarters
    ///   agree), at the row of the later layout, as LVS compares one width
    ///   and one length for all of a capacitor's units.
    ///
    /// A capacitor that one layout alone draws so, the block's own or a
    /// subcell's every unit of it or more, is its rows' placement's to
    /// count, as a layout without subcells's is.
    fn units_refused(
        &self,
        drawings: &[&Drawing<S>],
        names: &[String],
        layout: &str,
    ) -> Vec<Refusal<S>> {
        let mut found = Vec::new();
        let turns = self.turns(drawings);
        for (name, capacitor) in &self.capacitors {
            let drawn: Vec<(usize, &Units<S>)> = (drawings.iter().enumerate())
                .filter_map(|(k, d)| d.units.iter().find(|u| u.name == *name).map(|u| (k, u)))
                .collect();
            let sum: i64 = drawn.iter().map(|(_, u)| u.count).sum();
            // In part where several layouts draw it, or a subcell alone
            // draws fewer units than its multiplier.
            let alone = match drawn.as_slice() {
                [(k, _)] => *k == 0 || sum >= capacitor.multiplier,
                _ => false,
            };
            if drawn.is_empty() || alone {
                continue;
            }
            if sum != capacitor.multiplier {
                let counts: Vec<String> = (drawn.iter())
                    .map(|&(k, u)| format!("{} in {}", u.count, names[k]))
                    .collect();
                found.push(Refusal::new(
                    self.block.at.clone(),
                    format!(
                        "{name:?} has {} {} in the schematic, but the {layout}s that draw it in \
                         rows of capacitor units draw {sum} between them, {}: a capacitor drawn \
                         in part draws as many units in all as its multiplier",
                        capacitor.multiplier,
                        if capacitor.multiplier == 1 {
                            "unit"
                        } else {
                            "units"
                        },
                        counts.join(", ")
                    ),
                ));
            }
            if capacitor.square {
                continue;
            }
            // Whether each layout's units stand turned a quarter in the
            // block's frame.
            let standing = |&(k, u): &(usize, &Units<S>)| u.quarter != (turns[k] % 180 == 90);
            let Some(first) = drawn.first() else { continue };
            if let Some(other) = drawn.iter().find(|d| standing(d) != standing(first)) {
                let (quarter, upright) = if standing(first) {
                    (first.0, other.0)
                } else {
                    (other.0, first.0)
                };
                found.push(Refusal::new(
                    other.1.at.clone(),
                    format!(
                        "{name:?} isn't square, but its units in {} stand turned a quarter in the \
                         block's frame and those in {} don't, each {layout}'s rows' turn \
                         composed with the turns of the rows of cells that place it: turn them \
                         alike, a quarter and three quarters alike, as LVS compares one width \
                         and one length for all of a capacitor's units",
                        names[quarter], names[upright]
                    ),
                ));
            }
        }
        found
    }

    /// What the rules refuse of `cut`'s exports, in the words of `words`:
    /// each net that crosses its cut and that it neither pins nor passes
    /// through, at the subcell, then each pin of a net that crosses none, at
    /// the pin.
    fn exports_refused(&self, cut: &Cut<S>, words: Words) -> Vec<Refusal<S>> {
        let mut found = Vec::new();
        let at = &cut.drawing.at;
        let exports = cut.exports();
        for port in &cut.ports {
            if exports.contains(port.net.as_str()) {
                continue;
            }
            let neither = match words {
                Words::Diagram => {
                    "the subcell pins it, or passes it through (`pass_through`), and it does \
                     neither"
                }
                Words::Script => "the subcell exports it (`export`), and it doesn't",
            };
            found.push(Refusal::new(
                at.clone(),
                format!(
                    "{:?} crosses the cut of the subcell `{}`, as {}: {neither}",
                    port.net, cut.name, port.why
                ),
            ));
        }
        for pin in &cut.pins {
            if cut.ports.iter().any(|port| port.net == pin.name) {
                continue;
            }
            let message = match words {
                Words::Diagram => format!(
                    "this pin is of {net:?}, which crosses no cut of the subcell `{}`: nothing on \
                     the other side joins {net:?}, no device that it doesn't own, no metal of the \
                     rest of the block's drawing and no port of the block, so no parent would \
                     join the pin",
                    cut.name,
                    net = pin.name
                ),
                Words::Script => format!(
                    "this export is of {net:?}, which crosses no cut of the subcell `{}`: nothing \
                     outside it has {net:?}, no device or instance that it doesn't own, no rail \
                     of the rest of the block's layout and no port of the block, so no parent \
                     would join its pin",
                    cut.name,
                    net = pin.name
                ),
            };
            found.push(Refusal::new(pin.at.clone(), message));
        }
        found
    }

    /// What the rules refuse of `cut`'s statements, the layout numbered `k`
    /// of the tree's, after the block's own layout's, of which `drawers`
    /// holds the layouts that draw each device, whole or some of its units,
    /// and `names` each layout's name, in the words of `words`: a `pins_at`,
    /// and a waiver of a group that it doesn't draw whole itself, every unit
    /// of every member, each at its call.
    fn statements_refused(
        &self,
        cut: &Cut<S>,
        k: usize,
        drawers: &BTreeMap<&str, Vec<usize>>,
        names: &[String],
        words: Words,
    ) -> Vec<Refusal<S>> {
        let (layout, layouts) = match words {
            Words::Diagram => ("diagram", "diagrams"),
            Words::Script => ("layout", "layouts"),
        };
        let mut found = Vec::new();
        for statement in &cut.statements {
            match statement {
                Statement::PinsAt(at) => found.push(Refusal::new(
                    at.clone(),
                    format!(
                        "`pins_at` in the subcell `{}`: a subcell's pins are its placer's to \
                         join, at no edge of the block's, and the block's own layout places the \
                         block's pins",
                        cut.name
                    ),
                )),
                // A placed block's group, which the block draws whole, is
                // the subcell's to waive where it places the block.
                Statement::Waiver { members, .. }
                    if members.iter().any(|member| member.contains('/')) => {}
                Statement::Waiver { members, at } => {
                    let mut members = members.clone();
                    members.sort();
                    // A member that another layout draws, whole or some of
                    // its units, a subcell that this one calls among them,
                    // whose drawing its waiver doesn't cover.
                    let other = members
                        .iter()
                        .find(|d| drawers.get(d.as_str()).map(Vec::as_slice) != Some(&[k]));
                    if let Some(other) = other {
                        let by = (drawers.get(other.as_str()).into_iter().flatten())
                            .find(|&&o| o != k)
                            .map_or(format!("no {layout}"), |&o| names[o].clone());
                        found.push(Refusal::new(
                            at.clone(),
                            format!(
                                "`allow_unrelated_conductors` in the subcell `{}` waives a \
                                 matched group whose {other:?} {by} draws: a group that several \
                                 {layouts} draw is waived by the block's own layout alone, as \
                                 matching measures it on the block's cell, and a subcell's \
                                 waiver covers its own drawing",
                                cut.name
                            ),
                        ));
                    }
                }
            }
        }
        found
    }
}

// ---- A layout's statements of the same metal ----

/// A matched group as [`same_metal_group`] reads it: its members, and
/// whether it asks for the same metal over their gates
/// (`EQUAL_METAL_COVERAGE`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchedGroup<'a> {
    pub members: BTreeSet<&'a str>,
    pub same_metal: bool,
}

/// Which matched group a statement of the same metal means
/// ([`same_metal_group`]), or why it means none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Meant<'g, 'a> {
    /// A group whose members are exactly the statement's and that asks for
    /// the same metal: the statement names it whole.
    Whole,
    /// Part of each of these groups, each larger than the statement's
    /// members and asking for the same metal, in their members' order: a
    /// subcell's statement at "none", where others draw the rest, which
    /// the call tree resolves to one of them by what the subcell draws and
    /// what the block states ([`part_refused`]).
    Part(Vec<&'g BTreeSet<&'a str>>),
    /// A group of exactly the statement's members that doesn't ask for the
    /// same metal, and no larger one that a subcell's "none" may name part
    /// of.
    NotAsking(&'g BTreeSet<&'a str>),
    /// Part of this group, which asks for the same metal, at "equal" in a
    /// subcell: shares compared across separate solves can't be held.
    PartEqual(&'g BTreeSet<&'a str>),
    /// Part of this group, which doesn't ask for the same metal, in a
    /// subcell.
    PartNotAsking(&'g BTreeSet<&'a str>),
    /// Part of this group in a block's own layout, or a leaf's, which names
    /// a group whole.
    PartOutsideCut(&'g BTreeSet<&'a str>),
    /// No group has them all.
    NoGroup,
}

/// Which of `groups` a statement of the same metal over `members` means,
/// stated in a subcell's drawing, a cut of the block's circuit, where `cut`,
/// at coverage "none" where `none`: the one resolution that each front end,
/// `Layout.state` and the routing lowering make, each in its own words
/// (decisions/routing.md, "A statement of the same metal over a matched
/// group's gates, ..."). In its order:
///
/// 1. a group of exactly its members that asks for the same metal: whole,
///    at either coverage, in any drawing, whatever other groups hold them;
/// 2. of a cut's at "none", the larger groups that ask for it, each a group
///    that the subcell may draw part of, which the call tree resolves;
/// 3. a group of exactly its members that doesn't ask for it;
/// 4. a larger group: refused as part of one, at "equal" or of a group that
///    doesn't ask for it in a cut, and in any other drawing, which names a
///    group whole; one that asks for it first;
/// 5. none.
///
/// Groups are compared by their members' sets, and those of a kind are taken
/// in their members' order, never in `groups`' order.
pub fn same_metal_group<'g, 'a>(
    members: &BTreeSet<&str>,
    groups: &'g [MatchedGroup<'a>],
    cut: bool,
    none: bool,
) -> Meant<'g, 'a> {
    let exact: Vec<&MatchedGroup> = groups.iter().filter(|g| &g.members == members).collect();
    if exact.iter().any(|g| g.same_metal) {
        return Meant::Whole;
    }
    let mut larger: Vec<&MatchedGroup> = (groups.iter())
        .filter(|g| !members.is_empty() && members.is_subset(&g.members) && &g.members != members)
        .collect();
    larger.sort_by(|a, b| (!a.same_metal, &a.members).cmp(&(!b.same_metal, &b.members)));
    larger.dedup_by(|a, b| a.members == b.members && a.same_metal == b.same_metal);
    let asking: Vec<&BTreeSet<&str>> = (larger.iter())
        .filter(|g| g.same_metal)
        .map(|g| &g.members)
        .collect();
    if cut && none && !asking.is_empty() {
        return Meant::Part(asking);
    }
    let mut exact: Vec<&BTreeSet<&str>> = exact.iter().map(|g| &g.members).collect();
    exact.sort();
    if let Some(group) = exact.first() {
        return Meant::NotAsking(group);
    }
    match (larger.first(), cut) {
        (None, _) => Meant::NoGroup,
        (Some(group), false) => Meant::PartOutsideCut(&group.members),
        (Some(group), true) if group.same_metal => Meant::PartEqual(&group.members),
        (Some(group), true) => Meant::PartNotAsking(&group.members),
    }
}

/// The groups of `part` ([`Meant::Part`]) that a subcell's statement over
/// `members` may mean, where the subcell's own rows draw `own`: those of
/// which it names every member that its rows draw, and of which another
/// drawing draws a member, in `part`'s order. The block's own layout must
/// state one of them whole at "none" ([`part_refused`]; `Layout.finish`,
/// from the subcell's cell's record of them, `Geometry.partial_same_metal`).
pub fn eligible_groups<'p, 'a>(
    members: &BTreeSet<&str>,
    part: &[&'p BTreeSet<&'a str>],
    own: &BTreeSet<&str>,
) -> Vec<&'p BTreeSet<&'a str>> {
    (part.iter())
        .copied()
        .filter(|g| {
            let drawn: BTreeSet<&str> = g.intersection(own).copied().collect();
            &drawn == members && !g.is_subset(own)
        })
        .collect()
}

/// Why a subcell's statement over `members`, part of each group of `part`
/// ([`Meant::Part`]), can't stand in the call tree: the subcell, named
/// `name`, draws `own` in its own rows, and the block's own layout states
/// `block_none` at coverage "none", None where unknown; in the words of
/// `words`; None if it can. It means a group of which it names every member
/// that its rows draw and leaves out one that another drawing draws
/// ([`eligible_groups`]); of several such, any that the block states whole
/// at "none", where the block's statements are known: the subcell's routing
/// is kept off the members that it names whichever of them is meant. Every
/// candidate is held alike, whatever the groups' order. `members` are
/// devices of `own`, which the caller checks.
pub fn part_refused(
    name: &str,
    members: &BTreeSet<&str>,
    part: &[&BTreeSet<&str>],
    own: &BTreeSet<&str>,
    block_none: Option<&[BTreeSet<&str>]>,
) -> Option<String> {
    let eligible = eligible_groups(members, part, own);
    let joined = |g: &BTreeSet<&str>| g.iter().copied().collect::<Vec<_>>().join("/");
    let Some(first) = eligible.first() else {
        let group = part.first().expect("a group of a part");
        let unnamed: Vec<String> = (group.iter())
            .filter(|m| own.contains(*m) && !members.contains(*m))
            .map(|m| format!("{m:?}"))
            .collect();
        // `members` are its own rows' devices, which the caller checked, so
        // a group that leaves out none that it draws is one that it doesn't
        // draw whole, and eligible.
        return Some(format!(
            "`same_metal` in {name} names part of the matched group {}, but not {}, which its \
             own rows draw too: a subcell's statement over part of a group names every member \
             that it draws, and a group that it draws whole, whole",
            joined(group),
            unnamed.join(" and ")
        ));
    };
    match block_none {
        Some(block) if !eligible.iter().any(|g| block.contains(g)) => Some(format!(
            "`same_metal` in {name} names part of the matched group {}, which the block's own \
             layout doesn't state at coverage \"none\": a subcell's statement holds its own \
             routing off the members that it draws, and the block's own layout states the group \
             whole at \"none\", which holds the block's routing and checks the whole group's \
             coverage",
            joined(first)
        )),
        _ => None,
    }
}

/// A statement of the same metal over a matched group's gates,
/// `same_metal`, of one layout of a call tree: its members, as written, at
/// its call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SameMetal<S> {
    /// The group's members: devices of the block's circuit, or a placed
    /// block's devices by their paths, `XC/M1`, which the check of the
    /// blocks that a layout places reads.
    pub members: Vec<String>,
    /// Whether its coverage is "none".
    pub none: bool,
    /// The call.
    pub at: S,
}

/// The layout of a call tree whose statements of the same metal
/// [`same_metal_refused`] holds, and what it reads of the others': each
/// front end gives its own reading of its rows, a diagram's of its variant,
/// a script's of its plan.
#[derive(Clone, Debug)]
pub struct Rowed<'a> {
    /// The layout's name in a refusal: "the block's own layout", "the
    /// subcell `core`".
    pub name: &'a str,
    /// The devices in its own rows of transistors.
    pub own: BTreeSet<&'a str>,
    /// Each device that another layout of the call tree draws in a row of
    /// transistors, by the name of the first such layout, the block's own
    /// layout first, then the subcells in their order.
    pub others: BTreeMap<&'a str, &'a str>,
    /// Whether it is the block's own layout, which may name a device that
    /// any layout of its call tree draws, as its cell holds every one's
    /// gates.
    pub block: bool,
    /// Whether the block's layout is cut into subcells.
    pub tree: bool,
    /// The circuit's matched groups, which [`same_metal_group`] resolves a
    /// statement against, a subcell's that names part of one among them.
    pub groups: Vec<MatchedGroup<'a>>,
    /// The members of each statement of the same metal at coverage "none"
    /// of the block's own layout, which a subcell's statement over part of
    /// a group needs of the whole group; None where the front end doesn't
    /// know them, as of a derived source resolved alone, or of a script's
    /// subcell, whose run stops the block's own layout at its rows, where
    /// the block's `Layout.finish` holds it (`Geometry.partial_same_metal`).
    pub block_none: Option<Vec<BTreeSet<&'a str>>>,
}

/// The devices of the block's circuit, of which `circuit` says whether a
/// name is one, that `statements`, the statements of the same metal of the
/// layout `rowed`, name outside the rows of transistors that it may name,
/// each a refusal at the statement, in the order of the statements and of
/// their members, in the words of `words` (stick_format.md, "Same metal";
/// decisions/routing.md, "A statement of the same metal over a matched
/// group's gates, ..."):
///
/// - the block's own layout may name a device that a row of transistors of
///   any layout of the call tree draws, its own or a subcell's at any level,
///   as the subcells' devices are the block's, on its nets, and its cell,
///   where `Layout.finish` checks the statement, holds them all;
/// - a subcell names only devices of its own rows, so a group that another
///   layout draws, one that it places among them, is the block's own
///   layout's to state whole;
/// - a subcell may name part of a group that other layouts draw too, every
///   member that its own rows draw and only those, where the block's own
///   layout states the whole group at coverage "none" (`block_none`, where
///   known): the subcell's statement holds its own routing off the members
///   that it draws, and the block's holds the block's routing and checks
///   the whole group's coverage. That it is at "none" is the statement's
///   own check's (`statements::block_same_metal_problem`).
///
/// A name that is no device of the circuit, a placed block's member by its
/// path among them, is the statement's own check's, and the check of the
/// blocks that the layout places.
pub fn same_metal_refused<S: Clone>(
    rowed: &Rowed,
    statements: &[SameMetal<S>],
    circuit: impl Fn(&str) -> bool,
    words: Words,
) -> Vec<Refusal<S>> {
    let (layout, layouts) = match words {
        Words::Diagram => ("diagram", "diagrams"),
        Words::Script => ("layout", "layouts"),
    };
    let name = rowed.name;
    let mut found = Vec::new();
    for statement in statements {
        let before = found.len();
        for device in statement.members.iter().filter(|d| circuit(d)) {
            if rowed.own.contains(device.as_str()) {
                continue;
            }
            let message = match rowed.others.get(device.as_str()) {
                Some(_) if rowed.block => continue,
                Some(other) => format!(
                    "`same_metal` in {name} names {device:?}, which {other} draws: a subcell \
                     states the same metal of the members of a group that its own rows draw, \
                     and a group that other {layouts} draw too is the block's own layout's to \
                     state whole, as its cell holds every {layout}'s gates"
                ),
                None if rowed.block && rowed.tree => format!(
                    "{device:?} is in no row of transistors of the block's own layout or of \
                     its subcells"
                ),
                None => format!("{device:?} is in no row of transistors of the {layout}"),
            };
            found.push(Refusal::new(statement.at.clone(), message));
        }
        if rowed.block || found.len() > before {
            continue;
        }
        // A subcell's statement over part of a group that other layouts
        // draw too, which the resolution that the statement's own check
        // makes means ([`same_metal_group`]); its other meanings are that
        // check's to refuse.
        let members: BTreeSet<&str> = statement.members.iter().map(String::as_str).collect();
        if let Meant::Part(part) = same_metal_group(&members, &rowed.groups, true, statement.none)
            && let Some(message) = part_refused(
                name,
                &members,
                &part,
                &rowed.own,
                rowed.block_none.as_deref(),
            )
        {
            found.push(Refusal::new(statement.at.clone(), message));
        }
    }
    found
}
