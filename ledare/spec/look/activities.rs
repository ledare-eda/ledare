// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! An activity's query (proposals/done/looks.md, step 7; "A query of what the
//! block simulates"): what sign-off simulated of an activity of the block's
//! spec, out of the block's electromigration pool, read through what the
//! pool's first round publishes of its entries (`ElectromigrationEntries`,
//! ledare/signoff/electromigration/entries.proto), so that the look runs no
//! planner of a PDK's (decisions/pdks_and_tools.md, "Ledare's non-test code
//! names no PDK or PDK package, ...").
//!
//! - **Its calls are the activity's conditions in the pool**, those of the
//!   block's use: its MOSFET corner, its passive corner and its supply, at
//!   the one temperature of the use's lifetime. A call's id is the activity
//!   and its condition's place among them, `positive_at_0_8_of_supply/5`,
//!   which an edit that adds a condition moves. Its condition as written is
//!   the use's, and as simulated its stored entry's, whose passive corner
//!   differs where the entry stands for several conditions that differ only
//!   in it ([`chosen_activities`]).
//! - **`where` chooses among them** as among a test's calls: each condition
//!   of each of its branches, the products that its sum adds, resolved as
//!   the runner resolves them, agrees with a call on each axis that the
//!   branch names, and one that agrees with none is refused, by the query's
//!   name. It is matched against the use's conditions as written, and so
//!   resolved without the cap that a PDK's sign-off voltage limits put on a
//!   test's supplies, which the use's conditions don't take. The look's
//!   check can't prove it, as the conditions are the pool's own outputs:
//!   the tables and `<name>_plan` hold it, each where it reads them.
//! - **A term inside the block is what the stored entry publishes of its
//!   path** ([`published`]): of `v(net("DUT/X1/mid"))`, the testbench's net that
//!   the metered copy gives it; of `i(term("DUT/M1.d"))`, the 0 V source that
//!   meters the terminal, whose current is into it. The StrongARM's
//!   `DUT/M1.d` is both a net and M1's drain, which the term's word tells
//!   apart. A net on the testbench's ground, which no vector holds, is 0 V.

use entries_rust_proto::ledare::ElectromigrationEntries;
use entries_rust_proto::ledare::electromigration_entries::{self as published, mean, path};
use pdk_rust_proto::ledare::Pdk;
use reference_kinds::Kind;
use spec_fixtures::conditions::{Condition, resolve};
use spec_format::axes::TestAxes;
use spec_format::model::{Look, Query, query};
use spec_format::{At, CURRENT, Expanded, Formulas, VOLTAGE};

use crate::calls::shown;
use crate::round::{Round, analysis};
use crate::terms::Term;
use crate::{Fault, agrees, branches, listed};

/// A call of an activity's that a query exports: the activity at one
/// condition of the block's use, as the electromigration pool plans it.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityCall {
    /// `<activity>/<index>`.
    pub id: String,
    pub activity: String,
    /// Its condition's place among those at which the pool plans the
    /// activity, in the use's order.
    pub index: usize,
    /// The stored entry that simulates it, `bench/<k>`, as the pool's plan
    /// names its invocation.
    pub stored: String,
    /// Its condition, as the use states it.
    pub written: Condition,
    /// The condition that its stored entry simulated, which differs from
    /// `written` in its passive corner where the entry stands for several
    /// conditions that differ only in it.
    pub simulated: Condition,
}

/// An activity's query and the calls that it exports.
#[derive(Clone, Debug)]
pub struct ChosenActivity<'l> {
    pub query: &'l Query,
    /// The activity, as the spec keys it.
    pub activity: &'l str,
    pub calls: Vec<ActivityCall>,
}

/// `condition`, as the pool publishes it, as a call's: its own axes, and
/// none of the block's own, which the use's conditions don't have.
fn condition_of(condition: &published::Condition) -> Condition {
    Condition {
        corner: condition.corner.clone(),
        passive_corner: condition.passive_corner.clone(),
        temperature_c: condition.temperature_c,
        supply_scale: condition.supply_scale,
        ..Condition::default()
    }
}

/// The stored entry `id` of `entries`, none where they publish none.
pub fn stored<'e>(entries: &'e ElectromigrationEntries, id: &str) -> Option<&'e published::Stored> {
    entries.stored.iter().find(|found| found.id == id)
}

/// The calls that each of `look`'s queries of an activity exports, of what
/// the electromigration pool published of its entries, `entries`, the
/// conditions of `where` resolved on `pdk`; and every fault of them: an
/// activity that the pool plans at no condition, a stored entry that it
/// doesn't publish, and a condition of a branch of `where` that agrees with
/// no call on the axes that the branch names. A query that faults is given
/// no calls.
pub fn chosen_activities<'l>(
    look: &'l Look,
    entries: &ElectromigrationEntries,
    pdk: &Pdk,
) -> (Vec<ChosenActivity<'l>>, Vec<Fault>) {
    let (own, _) = Formulas::new(&look.formulas);
    // The use's conditions are written as its requirements state them, and
    // no PDK's cap on a test's supplies changes them.
    let mut uncapped = pdk.clone();
    uncapped.signoff = Default::default();
    let mut chosen = Vec::new();
    let mut faults = Vec::new();
    for asked in &look.queries {
        let Some(query::Source::Activity(named)) = &asked.source else {
            continue;
        };
        let place = At::of(&asked.place);
        let fault = |why: String| (place, format!("query {}: {why}", asked.name));
        let Some(activity) = entries
            .activities
            .iter()
            .find(|found| found.name == named.name)
        else {
            faults.push(fault(format!(
                "the electromigration pool plans activity {} at no condition, as the block's use can't be held to its PDK's limits, which its electromigration report says",
                named.name
            )));
            continue;
        };
        let mut calls = Vec::new();
        let mut broken = false;
        for (index, at) in activity.conditions.iter().enumerate() {
            let (Some(written), Some(entry)) =
                (at.condition.as_option(), stored(entries, &at.stored))
            else {
                faults.push(fault(format!(
                    "the electromigration pool publishes no stored entry {} of activity {}'s condition {index}",
                    at.stored, activity.name
                )));
                broken = true;
                break;
            };
            let simulated = entry
                .condition
                .as_option()
                .map_or_else(|| condition_of(written), condition_of);
            calls.push(ActivityCall {
                id: format!("{}/{index}", activity.name),
                activity: activity.name.clone(),
                index,
                stored: at.stored.clone(),
                written: condition_of(written),
                simulated,
            });
        }
        if broken {
            continue;
        }
        let Some(written) = asked.r#where.as_option() else {
            chosen.push(ChosenActivity {
                query: asked,
                activity: &named.name,
                calls,
            });
            continue;
        };
        let at = written.axes.first().and_then(|axis| At::of(&axis.place));
        // A where that doesn't expand, or that names an axis of the block's
        // own, which the use's conditions don't state, the format's check
        // refuses.
        let Ok(expanded) = own.conditions(&written.axes, &written.added) else {
            continue;
        };
        let (kept, messages) = where_chosen(asked, &activity.name, &calls, &expanded, &uncapped);
        if messages.is_empty() {
            chosen.push(ChosenActivity {
                query: asked,
                activity: &named.name,
                calls: calls
                    .into_iter()
                    .zip(kept)
                    .filter_map(|(call, kept)| kept.then_some(call))
                    .collect(),
            });
        }
        faults.extend(messages.into_iter().map(|message| (at, message)));
    }
    (chosen, faults)
}

/// Of `calls`, an activity's, whether `asked`'s `where`, `expanded`, chooses
/// each, and each refusal of a condition of a branch of it that agrees with
/// none on the axes that the branch names, each branch resolved alone on
/// `pdk`, as a test's query's `where` is (`crate::selected`).
fn where_chosen(
    asked: &Query,
    activity: &str,
    calls: &[ActivityCall],
    expanded: &Expanded,
    pdk: &Pdk,
) -> (Vec<bool>, Vec<String>) {
    let mut kept = vec![false; calls.len()];
    let mut messages: Vec<String> = Vec::new();
    for branch in branches(expanded) {
        let branch = Expanded::product(&branch);
        let named = TestAxes::of(&branch);
        let choices = match resolve(&branch, pdk) {
            Ok(choices) => choices,
            Err(why) => {
                messages.push(format!("query {}'s where: {why}", asked.name));
                break;
            }
        };
        for choice in &choices {
            let mut matched = false;
            for (at, call) in calls.iter().enumerate() {
                if agrees(&call.written, choice, &named) {
                    kept[at] = true;
                    matched = true;
                }
            }
            if matched {
                continue;
            }
            let message = format!(
                "query {}'s where chooses {}, at which activity {activity} has no call: its calls are at its block's use's conditions, {}, and a condition of where's that matches no call is refused, so that a look can't come back empty by a misspelling",
                asked.name,
                crate::shown(choice, &named),
                used(calls, &named)
            );
            if !messages.contains(&message) {
                messages.push(message);
            }
        }
    }
    (kept, messages)
}

/// The values of `calls`' conditions on each axis that `named` names, each
/// once in their order, as a refusal of a `where` says them: `corners ff, ss
/// and tt`, `temperature 125 degC`.
fn used(calls: &[ActivityCall], named: &TestAxes) -> String {
    let mut parts = Vec::new();
    for axis in &named.axes {
        let mut values: Vec<String> = Vec::new();
        for call in calls {
            let condition = &call.written;
            let value = match axis.as_str() {
                "corner" => condition.corner.clone(),
                "passive_corner" => condition.passive_corner.clone(),
                "temperature" => format!("{} degC", condition.temperature_c),
                "supply" => condition.supply_scale.to_string(),
                _ => continue,
            };
            if !values.contains(&value) {
                values.push(value);
            }
        }
        let (one, many) = match axis.as_str() {
            "corner" => ("corner", "corners"),
            "passive_corner" => ("passive corner", "passive corners"),
            "temperature" => ("temperature", "temperatures"),
            "supply" => ("supply", "supplies"),
            _ => continue,
        };
        let word = if values.len() == 1 { one } else { many };
        let of = if axis == "supply" {
            " of the nominal"
        } else {
            ""
        };
        parts.push(format!("{word} {}{of}", listed(&values)));
    }
    parts.join("; ")
}

/// What a stored entry publishes of a path inside the block: the voltage of
/// a net of its metered testbench, of a net's path or of a device's
/// terminal's or an instance's port's, the net that it is on, or the current
/// of a 0 V source of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Published<'e> {
    /// The testbench's net, `DUT.X1.mid`, or the net that a port of the
    /// block is on, which may be the testbench's ground.
    Net(&'e str),
    /// The meter of a device's terminal, `VMETERED<k>_<terminal>`, whose
    /// current is into the terminal.
    Source(&'e str),
    /// Of an extraction, the meters of a device's terminal, one of each unit of
    /// the device, whose currents' sum is into the terminal.
    Sources(&'e [String]),
    /// Of an extraction, the testbench's nets whose voltages' mean is that at a
    /// device's terminal or at an instance's port, each with its weight.
    Mean(&'e [mean::Term]),
}

/// What `entry` publishes of `term`, a path inside the block: of the voltage
/// of a net, the net of its path; of that at a pin, the net that it is on (proposals/done/names_and_terminals.md, "In a look"); of `i`, the
/// meter of the terminal of its path; none where it publishes neither, as of a
/// net that no device of the block connects, a body or a pin that its walk
/// refuses.
pub fn published<'e>(entry: &'e published::Stored, term: &Term) -> Option<Published<'e>> {
    entry.paths.iter().find_map(|found| {
        if found.path != term.name {
            return None;
        }
        match (&found.vector, term.word) {
            (Some(path::Vector::Net(net)), VOLTAGE) if term.kind == Kind::Net => {
                Some(Published::Net(net.as_str()))
            }
            (Some(path::Vector::Reading(net)), VOLTAGE) if term.kind.is_connection() => {
                Some(Published::Net(net.as_str()))
            }
            (Some(path::Vector::Source(source)), CURRENT) => {
                Some(Published::Source(source.as_str()))
            }
            (Some(path::Vector::Sources(found)), CURRENT) => {
                Some(Published::Sources(&found.sources))
            }
            (Some(path::Vector::Mean(found)), VOLTAGE) if term.kind.is_connection() => {
                Some(Published::Mean(&found.terms))
            }
            _ => None,
        }
    })
}

/// Why `entry` publishes nothing of `term`, as the tables refuse it.
pub fn unpublished(entry: &published::Stored, term: &Term) -> String {
    let kind = if term.word == CURRENT {
        "the current into each metered device's terminal, the device by its path and the terminal as a reference is written, as i(term(\"DUT/M1.d\")) (every device for a laid-out block, or PDK resistors alone for a layout-less target's circuit-only pool; query the test's measure with simulate for unmetered devices)"
    } else if term.kind.is_connection() {
        "the voltage at each terminal of each device of the block but a body, as v(term(\"DUT/M1.g\")), and at each port of each instance inside it that is on a net, as v(port(\"DUT/X1.out\")), each the net that it is on"
    } else {
        "a net that the block's devices connect, by the path of the module that holds it, as v(net(\"DUT/X1/mid\")), where a port of an instance inside the block is the net that it is on"
    };
    format!(
        "activity {}'s stored entry {} publishes no {}: of a path inside the block, the electromigration pool publishes {kind}",
        entry.activity,
        entry.id,
        term.column()
    )
}

/// `<name>_plan`'s listing of `chosen`'s queries of activities, of `round`,
/// the electromigration pool's first planning round: each call with its id,
/// its condition as written and as simulated, its stored entry and the
/// calls of its query that share it, and its stored entry's simulations of
/// the first stage, their analyses, its transient's with the time that it is
/// read from; and first how much of the extracted wiring the pool simulates,
/// where its `entries` say that a `pex` reduced it.
pub fn listing(
    chosen: &[ChosenActivity],
    entries: &ElectromigrationEntries,
    round: &Round,
) -> String {
    let mut out = String::new();
    if let Some(wiring) = crate::activities_wiring(entries) {
        out.push_str(&format!(
            "the electromigration pool's extracted netlist: {wiring}\n"
        ));
    }
    for asked in chosen {
        out.push_str(&format!(
            "query {}: activity {}, the electromigration pool of the {}, {} call{}\n",
            asked.query.name,
            asked.activity,
            if entries.extracted {
                "extracted netlist"
            } else {
                "schematic-level circuit"
            },
            asked.calls.len(),
            if asked.calls.len() == 1 { "" } else { "s" }
        ));
        for call in &asked.calls {
            out.push_str(&format!("  call {}\n", call.id));
            out.push_str(&format!("    as written: {}\n", shown(&call.written)));
            out.push_str(&format!("    as simulated: {}\n", shown(&call.simulated)));
            let sharing: Vec<&str> = asked
                .calls
                .iter()
                .filter(|other| other.stored == call.stored && other.id != call.id)
                .map(|other| other.id.as_str())
                .collect();
            let shared = if sharing.is_empty() {
                String::new()
            } else {
                format!(
                    ", which {} share{}",
                    listed(&sharing),
                    if sharing.len() == 1 { "s" } else { "" }
                )
            };
            out.push_str(&format!("    stored entry: {}{shared}\n", call.stored));
            let Some(simulations) = round.of_call(&call.stored) else {
                out.push_str("    not planned in this round\n");
                continue;
            };
            out.push_str(&format!(
                "    stage 0: {} simulation{}\n",
                simulations.len(),
                if simulations.len() == 1 { "" } else { "s" }
            ));
            for (place, (simulation, _)) in simulations.iter().enumerate() {
                let analyses: Vec<String> = simulation.analyses.iter().map(analysis).collect();
                out.push_str(&format!(
                    "      simulation {place}: {}\n",
                    analyses.join(", then ")
                ));
            }
        }
    }
    out
}
