// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Module-level helpers and intent checks for a variant of a `.schi` file:
//! verifying that every part and net named by a present intent belongs to the
//! module, with a `when` hint when a named part is absent in this variant.

use std::collections::{BTreeMap, BTreeSet};

use formulas::Diagnostic;

use crate::document::*;
use crate::variant::Present;

/// Each part's connections, each with its net, in the order of its kind's
/// connections or its child's ports, in the order of the parts that exist.
pub(crate) type Connections = Vec<Vec<(String, String)>>;

/// `when` as written, `dummies and not wide`.
pub(crate) fn written_when(when: &When) -> String {
    formulas::print::text(&when.node())
}

/// `items` as a reader reads a list of them: "`a`", "`a` and `b`", "`a`,
/// `b` and `c`".
pub(crate) fn listed<S: AsRef<str>>(items: &[S]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("`{}`", item.as_ref()))
        .collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The line, from 1, and the column, from 1 in characters, of the byte
/// `offset` of `text`.
pub(crate) fn line_and_column(text: &str, offset: usize) -> (u32, u32) {
    let offset = offset.min(text.len());
    let line_start = text[..offset].rfind('\n').map_or(0, |i| i + 1);
    let line = text[..offset].matches('\n').count() + 1;
    let column = text[line_start..offset].chars().count() + 1;
    (line as u32, column as u32)
}

/// The parts and the nets that `intent` names.
fn named(intent: &IntentKind) -> (Vec<&str>, Vec<&str>) {
    fn names(names: &Names) -> Vec<&str> {
        names.iter().map(|name| name.value.as_str()).collect()
    }
    match intent {
        IntentKind::Preset { members, .. }
        | IntentKind::PresetMatch { members, .. }
        | IntentKind::Group { members, .. } => (names(members), Vec::new()),
        IntentKind::Pair { a, b, .. } => (vec![&a.value, &b.value], Vec::new()),
        IntentKind::ParasiticSymmetry {
            nets,
            exclude_capacitances,
            ..
        } => (
            Vec::new(),
            names(nets)
                .into_iter()
                .chain(
                    exclude_capacitances
                        .iter()
                        .flat_map(|(a, b)| [a.value.as_str(), b.value.as_str()]),
                )
                .collect(),
        ),
        IntentKind::AgingCritical { device } => (vec![&device.value], Vec::new()),
        IntentKind::ForwardBiased { junction, .. } => (vec![&junction.part], Vec::new()),
        IntentKind::Net { net, .. } => (Vec::new(), vec![&net.value]),
        IntentKind::DummySwitch {
            dummy,
            switch,
            node,
            ..
        } => (vec![&dummy.value, &switch.value], vec![&node.value]),
    }
}

/// The intent's word, as a refusal names it.
fn word(intent: &IntentKind) -> &'static str {
    match intent {
        IntentKind::Preset { word, .. } => word.word().word,
        IntentKind::PresetMatch { .. } => "preset_match",
        IntentKind::Pair { word, .. } => word.word().word,
        IntentKind::ParasiticSymmetry { .. } => schematic_words::PARASITIC_SYMMETRY.word,
        IntentKind::AgingCritical { .. } => schematic_words::AGING_CRITICAL.word,
        IntentKind::Net { word, .. } => word.word().word,
        IntentKind::ForwardBiased { .. } => schematic_words::FORWARD_BIASED.word,
        IntentKind::DummySwitch { .. } => schematic_words::DUMMY_SWITCH.word,
        IntentKind::Group { word, .. } => word.word,
    }
}

/// Checks that every part and net named by a present intent belongs to the
/// module, with a `when` hint when a named part is absent in this variant.
pub(crate) fn check_intents(
    schematic: &Schematic,
    present: &Present,
    connections: &Connections,
    absent: &BTreeMap<&str, &When>,
) -> Vec<Diagnostic> {
    let mut failures = Vec::new();
    let ports: BTreeSet<&str> = schematic
        .flat_ports()
        .map(|port| port.name.value.as_str())
        .collect();
    let connected: BTreeSet<&str> = connections
        .iter()
        .flat_map(|part_connections| part_connections.iter().map(|(_, net)| net.as_str()))
        .chain(ports)
        .collect();
    let parts: BTreeSet<&str> = present
        .parts
        .iter()
        .map(|part| part.name.value.as_str())
        .collect();
    // Each part's connection with its net, the parts in `connections`' order.
    let module_connections: Vec<(&str, &str, &str)> = present
        .parts
        .iter()
        .zip(connections)
        .flat_map(|(part, part_connections)| {
            part_connections.iter().map(move |(connection, net)| {
                (part.name.value.as_str(), connection.as_str(), net.as_str())
            })
        })
        .collect();
    for intent in &present.intents {
        let word = word(&intent.kind);
        let (named_parts, named_nets) = named(&intent.kind);
        for name in named_parts {
            if let Some(when) = absent.get(name) {
                failures.push(Diagnostic::new(
                    intent.range,
                    format!(
                        "`{word}` names `{name}`, which doesn't exist in this variant, as its \
                         `when`, `{}`, fails: give the intent that `when` too",
                        written_when(when)
                    ),
                ));
            } else if !parts.contains(name) {
                failures.push(Diagnostic::new(
                    intent.range,
                    format!("`{word}` names `{name}`, which is no part of the module"),
                ));
            }
        }
        for name in named_nets {
            if connected.contains(name) {
                continue;
            }
            // A net is asked for by its one name: another connection on it is
            // refused with the name to write.
            let message = match schematic_words::connection_on_net(
                name,
                module_connections.iter().copied(),
            ) {
                Some(net) => format!(
                    "`{word}` names `{name}`, which {}",
                    schematic_words::on_the_net(net)
                ),
                None => format!("`{word}` names `{name}`, which is no net of the module"),
            };
            failures.push(Diagnostic::new(intent.range, message));
        }
    }
    failures
}
