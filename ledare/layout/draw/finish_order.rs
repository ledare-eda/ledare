// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `Layout.finish`'s order of checks and records, as data
//! (proposals/done/layout_in_rust.md, step 5): each check (`CHECKS`) with the
//! facts that it runs on, which the caller gives when the check is reached,
//! in the order that `finish` read them, each condition's facts in turn,
//! stopping at the first that doesn't hold; the problems that the checks
//! find, kept in their order; connectivity's checks, which run only where
//! none was found before them; the refusal's text where any was found, in
//! `finish`'s words; else each record (`RECORDS`), the cell's last steps.
//! A step that fails, as Python's raises, stops the rest, leaving the steps
//! before it done.

use std::fmt;

/// A fact about the layout and its rules on which a check runs, read when
/// the check is reached, as `finish` read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fact {
    /// A rule caps the area of one merged piece of the fill exclusion layer.
    FillExclusionLimit,
    /// The block states junctions forward-biased that the cell owns.
    ForwardBiased,
    /// The PDK gives a marker over forward-biased diffusion.
    LatchupMark,
    /// The PDK gives a second ring's figures.
    SecondRing,
    /// The cell or a child draws the marker.
    DrawsMark,
    /// The PDK relaxes least-width lines (G13).
    Relaxed,
    /// The PDK holds markers that need an intervening tie.
    Intervening,
    /// A capacitor's plate may not straddle another's.
    NoStraddle,
    /// A rule caps the top plate over a capacitor's merged bottom plate.
    SharedPlate,
    /// A layer's decks hold its wide plates' stubs.
    WideStubs,
    /// The PDK declares MOSFET marker layers (`LayoutRules.mos_markers`).
    MosMarkers,
    /// The layout draws a block, not a subcell's own drawing.
    Block,
    /// The cell abuts its neighbours.
    Abutting,
    /// The layout has native rows.
    NativeRows,
    /// The layout states techniques.
    Stated,
    /// It states spacings.
    Spaced,
    /// It states widths.
    Widened,
    /// It states the same metal over matched devices.
    SameMetal,
    /// The schematic states dummy switches that the cell owns.
    Switches,
}

impl Fact {
    /// The fact's name, as the caller's method that gives it is named,
    /// `has_` before it.
    pub fn name(self) -> &'static str {
        match self {
            Fact::FillExclusionLimit => "fill_exclusion_limit",
            Fact::ForwardBiased => "forward_biased",
            Fact::LatchupMark => "latchup_mark",
            Fact::SecondRing => "second_ring",
            Fact::DrawsMark => "draws_mark",
            Fact::Relaxed => "relaxed",
            Fact::Intervening => "intervening",
            Fact::NoStraddle => "no_straddle",
            Fact::SharedPlate => "shared_plate",
            Fact::WideStubs => "wide_stubs",
            Fact::MosMarkers => "mos_markers",
            Fact::Block => "block",
            Fact::Abutting => "abutting",
            Fact::NativeRows => "native_rows",
            Fact::Stated => "stated",
            Fact::Spaced => "spaced",
            Fact::Widened => "widened",
            Fact::SameMetal => "same_metal",
            Fact::Switches => "switches",
        }
    }
}

/// When a check runs: always; where each of some facts holds, read in
/// turn, the first that doesn't stopping the rest; or where no check before
/// it found a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Always,
    All(&'static [Fact]),
    NoProblems,
}

/// One step of `Layout.finish`, a check or a record, by the name of the
/// caller's method that runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step(pub &'static str);

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// `finish`'s checks, in its order, each with when it runs.
pub const CHECKS: &[(Step, When)] = &[
    // What the subcells that the cell places own, which the checks read.
    (Step("owned"), When::Always),
    // The hierarchy's cells, each module's one, shared within it.
    (Step("cells"), When::Always),
    // The fill exclusions over the stated areas, and their problems.
    (Step("excluded_areas"), When::Always),
    (Step("crowded"), When::Always),
    (
        Step("fill_exclusion_limit"),
        When::All(&[Fact::FillExclusionLimit]),
    ),
    // The junctions that the block states forward-biased.
    (
        Step("unringed_junctions"),
        When::All(&[Fact::ForwardBiased]),
    ),
    (
        Step("latchup_marks"),
        When::All(&[Fact::ForwardBiased, Fact::LatchupMark]),
    ),
    (
        Step("second_rings"),
        When::All(&[Fact::ForwardBiased, Fact::SecondRing]),
    ),
    (
        Step("near_taps"),
        When::All(&[Fact::SecondRing, Fact::LatchupMark, Fact::DrawsMark]),
    ),
    // A cut is one drawing's: the step refuses the cell where two coincide.
    (Step("coincident_cuts"), When::Always),
    (Step("relax"), When::All(&[Fact::Relaxed])),
    (Step("ports_pinned"), When::Always),
    (Step("instances_placed"), When::Always),
    (Step("fingers"), When::Always),
    (Step("pins_on_metal"), When::Always),
    (Step("off_grid"), When::Always),
    (Step("unexcluded"), When::Always),
    (Step("blocks_fill"), When::Always),
    (Step("intervening"), When::All(&[Fact::Intervening])),
    (Step("plates"), When::All(&[Fact::NoStraddle])),
    // The top plate over each merged bottom plate, the cell's and its
    // placed cells' at any depth, against the PDK's cap.
    (Step("shared_plates"), When::All(&[Fact::SharedPlate])),
    (Step("wide_stubs"), When::All(&[Fact::WideStubs])),
    (Step("mos_markers"), When::All(&[Fact::MosMarkers])),
    (Step("unfound_names"), When::Always),
    (Step("unreached"), When::All(&[Fact::Block])),
    (Step("short_of_edges"), When::Always),
    (Step("misplaced"), When::All(&[Fact::Block])),
    (Step("abutment"), When::All(&[Fact::Abutting])),
    (Step("rows_techniques"), When::All(&[Fact::NativeRows])),
    (
        Step("stated_techniques"),
        When::All(&[Fact::NativeRows, Fact::Stated]),
    ),
    (Step("spaced"), When::All(&[Fact::Spaced])),
    (Step("widened"), When::All(&[Fact::Widened])),
    (Step("covered"), When::All(&[Fact::SameMetal])),
    (Step("unstated_partials"), When::Always),
    (Step("dummy_switches"), When::All(&[Fact::Switches])),
    // The shapes' connectivity, which also gives each n-well its net.
    (Step("connectivity"), When::NoProblems),
    // The least area of each piece of the routing's merged metal, once the
    // pieces are one net's each and no corner of one net meets another.
    (Step("areas"), When::NoProblems),
];

/// `finish`'s records, in its order, each run once every check has passed:
/// what the cell records of the layout, the subcells flattened into it,
/// its n-wells' nets, and the cell finished.
pub const RECORDS: &[Step] = &[
    Step("named_dummies"),
    Step("turned"),
    Step("units"),
    Step("single_cuts"),
    Step("guard_rings"),
    Step("tap_rows"),
    Step("transistor_rows"),
    Step("least_widths"),
    Step("no_matched_enclosures"),
    Step("allow_unrelated_conductors"),
    Step("partial_same_metal"),
    Step("gaps_alike"),
    Step("no_end_pads"),
    Step("least_rows"),
    Step("named_cuts"),
    Step("abutting"),
    Step("flatten"),
    Step("well_nets"),
    Step("freeze"),
];

/// `finish`'s steps, as the caller runs them.
pub trait Finish {
    type Error;
    /// Whether `fact` holds, read now.
    fn holds(&mut self, fact: Fact) -> Result<bool, Self::Error>;
    /// Runs `step`, giving the problems that it found, in their order.
    fn run(&mut self, step: Step) -> Result<Vec<String>, Self::Error>;
    /// What has been drawn, for people (`Layout.describe`).
    fn description(&mut self) -> Result<String, Self::Error>;
    /// The layout refused, with `text`.
    fn refuse(&mut self, text: String) -> Self::Error;
}

/// The refusal's text of the layout `name` for `problems`, with the rows'
/// `description` where there is one, in `finish`'s words: the name, a
/// colon, each problem on a line of its own after two spaces, then, after a
/// blank line, "Rows:" and the description.
pub fn refusal(name: &str, problems: &[String], description: &str) -> String {
    let mut text = format!("{name}:\n  {}", problems.join("\n  "));
    if !description.is_empty() {
        text.push_str("\n\nRows:\n");
        text.push_str(description);
    }
    text
}

/// Runs `Layout.finish` of the layout `name` (`Layout.schematic.name`):
/// each check of `CHECKS` in its order where it runs, its problems kept in
/// their order; the refusal (`refusal`) where any was found; else each
/// record of `RECORDS`. A fact or a step that fails stops the rest.
pub fn finish<F: Finish>(name: &str, steps: &mut F) -> Result<(), F::Error> {
    let mut problems: Vec<String> = Vec::new();
    for &(step, when) in CHECKS {
        let runs = match when {
            When::Always => true,
            When::NoProblems => problems.is_empty(),
            When::All(facts) => {
                let mut all = true;
                for &fact in facts {
                    if !steps.holds(fact)? {
                        all = false;
                        break;
                    }
                }
                all
            }
        };
        if runs {
            problems.extend(steps.run(step)?);
        }
    }
    if !problems.is_empty() {
        let description = steps.description()?;
        return Err(steps.refuse(refusal(name, &problems, &description)));
    }
    for &step in RECORDS {
        steps.run(step)?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "finish_order_tests.rs"]
mod tests;
