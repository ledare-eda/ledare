// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The module's checks, on what a run that completes recorded
//! (proposals/done/procedural_schematics.md, "Nets left open and the nets'
//! rule", "The checks and their errors"): its ports stated, each port and
//! intent that a word gave taken by `ports` or `intents`, the nets' rule,
//! and the names that its intents give. Each failure is reported at the
//! place of what fails, in the order of the text.

use std::collections::{BTreeMap, BTreeSet};

use circuit_references::connection;
use declarations_rust_proto::ledare::procedural::declared_intent::Intent;
use procedural_host::{Diagnostic, Place, nearest};
use schematic_geometry::symbol_proto::Symbol;

use crate::recorder::{Gave, Part, Recorder};
use crate::symbol;

/// A connection on a net: its part, and the connection itself.
struct OnNet<'a> {
    part: &'a Part,
    connection: &'a str,
    open: bool,
}

impl OnNet<'_> {
    /// `b` of `C3`.
    fn named(&self) -> String {
        format!("`{}` of `{}`", self.connection, self.part.name)
    }
}

/// The connections `connections`, and the verb that agrees with them: "`b` of `R1`
/// is", "`b` of `R1` and `a` of `R2` are".
fn connections_are(connections: &[&OnNet]) -> String {
    let named: Vec<String> = connections
        .iter()
        .map(|connection| connection.named())
        .collect();
    match named.split_last() {
        Some((last, [])) => format!("{last} is"),
        Some((last, rest)) => format!("{} and {last} are", rest.join(", ")),
        None => String::new(),
    }
}

/// The parts and the nets that `intent` names.
fn named(intent: &Intent) -> (Vec<&str>, Vec<&str>) {
    match intent {
        Intent::PreciseMatch(preset)
        | Intent::ModerateMatch(preset)
        | Intent::MinimalMatch(preset) => (
            preset.members.iter().map(String::as_str).collect(),
            Vec::new(),
        ),
        Intent::Group(group) => (
            group.members.iter().map(String::as_str).collect(),
            Vec::new(),
        ),
        Intent::Symmetric(pair) | Intent::Mirrored(pair) | Intent::DifferentialPair(pair) => {
            (vec![&pair.a, &pair.b], Vec::new())
        }
        Intent::ParasiticSymmetry(symmetry) => (
            Vec::new(),
            symmetry
                .nets
                .iter()
                .map(String::as_str)
                .chain(
                    symmetry
                        .exclude_capacitances
                        .iter()
                        .flat_map(|pair| [pair.a.as_str(), pair.b.as_str()]),
                )
                .collect(),
        ),
        Intent::AgingCritical(aging) => (vec![&aging.device], Vec::new()),
        Intent::ForwardBiased(biased) => (vec![&biased.device], Vec::new()),
        Intent::Sensitive(net)
        | Intent::Aggressor(net)
        | Intent::SpeedCritical(net)
        | Intent::ResistanceCritical(net) => (Vec::new(), vec![&net.net]),
        Intent::DummySwitch(dummy) => (vec![&dummy.dummy, &dummy.switch], vec![&dummy.node]),
    }
}

/// Checks `recorder`, the script's text being `text`, and builds the block's
/// validated [`Symbol`] (defaulting to a box when `symbol(...)` is omitted).
/// Returns every failure in the order of the text.
pub(crate) fn check(recorder: &Recorder, text: &str) -> Result<Symbol, Vec<Diagnostic>> {
    let mut failures: Vec<(usize, Diagnostic)> = Vec::new();
    let mut fail = |place: &Place, message: String| {
        failures.push((place.call.start, Diagnostic::at(place, message)));
    };
    let no_ports = Vec::new();
    let ports = match &recorder.ports {
        Some((ports, _)) => ports,
        None => {
            fail(
                &Place::end(text),
                "the script states no ports: `ports([...])` is called once".to_string(),
            );
            &no_ports
        }
    };
    for given in recorder.given.iter().filter(|given| !given.taken) {
        let message = match &given.gave {
            Gave::Port(name) => format!(
                "the port `{name}` is in no `ports([...])`: a port's word states nothing until \
                 `ports` takes its value"
            ),
            Gave::PortGroup(name) => format!(
                "the port group `{name}` is in no `ports([...])`: `port_group` states nothing \
                 until `ports` takes its value"
            ),
            Gave::Intent(word) => format!(
                "the `{word}` intent is in no `intents([...])`: an intent's word states nothing \
                 until `intents` takes its value"
            ),
            Gave::Symbol(word) => format!(
                "the `{word}` symbol is in no `symbol(...)`: a symbol's word states nothing \
                 until `symbol` takes its value"
            ),
            Gave::Pin => {
                "this `symbol_pin` is in no `drawn(pins = ...)`: `symbol_pin` states nothing until \
                          `drawn` takes its value"
                    .to_string()
            }
        };
        fail(&given.place, message);
    }
    let port_names: BTreeSet<&str> = ports.iter().map(|port| port.port.name.as_str()).collect();
    // Each net with the connections on it, in the order of the connections'
    // parts.
    let mut order: BTreeMap<&str, usize> = BTreeMap::new();
    let mut nets: Vec<(&str, Vec<OnNet>)> = Vec::new();
    for part in &recorder.parts {
        for connection in part.body.connections() {
            let index = *order.entry(connection.net.as_str()).or_insert_with(|| {
                nets.push((connection.net.as_str(), Vec::new()));
                nets.len() - 1
            });
            nets[index].1.push(OnNet {
                part,
                connection: &connection.name,
                open: connection.open,
            });
        }
    }
    // The nets that a connection left open isn't on, which a mistyped name may
    // have meant.
    let connected: BTreeSet<&str> = nets
        .iter()
        .filter(|(_, connections)| connections.iter().all(|connection| !connection.open))
        .map(|(net, _)| *net)
        .chain(port_names.iter().copied())
        .collect();
    for (net, connections) in &nets {
        if let Some(open) = connections.iter().find(|connection| connection.open) {
            let others: Vec<&OnNet> = connections
                .iter()
                .filter(|connection| !std::ptr::eq(*connection, open))
                .collect();
            let stated = if *net == connection(&open.part.name, open.connection) {
                "no_connect()".to_string()
            } else {
                format!("no_connect({net:?})")
            };
            let also = if port_names.contains(net) {
                "which is a port too".to_string()
            } else if !others.is_empty() {
                format!("which {} on too", connections_are(&others))
            } else {
                continue;
            };
            fail(
                &open.part.place,
                format!(
                    "`{stated}` leaves {} open on `{net}`, {also}: a net left open is a net of \
                     its own",
                    open.named()
                ),
            );
        } else if !port_names.contains(net) && connections.len() == 1 {
            let near = match nearest(net, connected.iter().copied()) {
                Some(near) => format!("; the nearest of the module's nets is `{near}`"),
                None => String::new(),
            };
            fail(
                &connections[0].part.place,
                format!(
                    "the net `{net}` joins one connection, {}, and a net that is no port joins two connections \
                     at least{near}. A connection left open is `no_connect()`.",
                    connections[0].named()
                ),
            );
        }
    }
    for port in ports {
        let name = port.port.name.as_str();
        let on: Vec<&OnNet> = order
            .get(name)
            .map(|index| nets[*index].1.iter().collect())
            .unwrap_or_default();
        if port.no_connect && !on.is_empty() {
            fail(
                &port.place,
                format!(
                    "the port `{name}` is `no_connect = True`, but {} on it",
                    connections_are(&on)
                ),
            );
        } else if !port.no_connect && on.is_empty() {
            fail(
                &port.place,
                format!(
                    "the port `{name}` joins no connection: a port that nothing in the module connects \
                     is `no_connect = True`"
                ),
            );
        }
    }
    // Names that differ only in case, which SPICE reads as one name: each
    // net where the text first states it, a port's word or a part's connection,
    // and each part, at the place of the later spelling in the order of the
    // text, by which the failures are reported too (a part placed in a
    // function stands at its call there, however late the function runs).
    let mut nets_stated: Vec<(&Place, &str, String)> = ports
        .iter()
        .map(|port| {
            let name = port.port.name.as_str();
            (&port.place, name, format!("the port `{name}`"))
        })
        .collect();
    for (net, connections) in &nets {
        if !port_names.contains(net) {
            let first = connections
                .iter()
                .min_by_key(|connection| connection.part.place.call.start)
                .expect("a net is on a connection");
            nets_stated.push((
                &first.part.place,
                net,
                format!("the net `{net}`, on {},", first.named()),
            ));
        }
    }
    // A net that begins with a name that the extraction gives a device
    // (decisions/schematics.md, "A manufacturable module's net doesn't
    // begin with a name that the extraction gives a device"), where the text
    // first states it.
    for (place, name, described) in &nets_stated {
        if let Some(why) = schematic_words::extracted_device_name(name) {
            fail(place, format!("{described} {why}; rename it"));
        }
    }
    // A net's name of a dot is a connection's, the first of the net's
    // connections in alphabetical order, as a drawing's is
    // (decisions/schematics.md, "A net's name is an identifier or the
    // connection that names it, ..."), where the text first states the net. A
    // port's name has no dot.
    for (net, connections) in &nets {
        let on = connections
            .iter()
            .map(|on| (on.part.name.as_str(), on.connection));
        if let Some(problem) = schematic_words::dotted_net_problem(net, on) {
            let first = connections
                .iter()
                .min_by_key(|connection| connection.part.place.call.start)
                .expect("a net is on a connection");
            fail(&first.part.place, problem);
        }
    }
    let parts_stated: Vec<(&Place, &str, String)> = recorder
        .parts
        .iter()
        .map(|part| {
            (
                &part.place,
                part.name.as_str(),
                format!("the part `{}`", part.name),
            )
        })
        .collect();
    for mut group in [nets_stated, parts_stated] {
        group.sort_by_key(|(place, _, _)| place.call.start);
        let mut first: BTreeMap<String, (&str, &str)> = BTreeMap::new();
        for (place, name, described) in &group {
            let (earlier, earlier_described) = *first
                .entry(name.to_ascii_lowercase())
                .or_insert((name, described.as_str()));
            if earlier != *name {
                fail(
                    place,
                    format!(
                        "{described} differs from {earlier_described} only in case, which SPICE \
                         does not distinguish: name them apart"
                    ),
                );
            }
        }
    }
    let parts: BTreeSet<&str> = recorder
        .parts
        .iter()
        .map(|part| part.name.as_str())
        .collect();
    let module_nets: BTreeSet<&str> = order
        .keys()
        .copied()
        .chain(port_names.iter().copied())
        .collect();
    let module_connections: Vec<(&str, &str, &str)> = nets
        .iter()
        .flat_map(|(net, connections)| {
            connections
                .iter()
                .map(move |on| (on.part.name.as_str(), on.connection, *net))
        })
        .collect();
    for intent in &recorder.intents {
        let word = intent.word;
        let (named_parts, named_nets) = named(&intent.intent);
        for name in named_parts {
            if !parts.contains(name) {
                fail(
                    &intent.place,
                    format!("`{word}` names `{name}`, which is no part of the module"),
                );
            }
        }
        for name in named_nets {
            if module_nets.contains(name) {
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
            fail(&intent.place, message);
        }
    }
    let built_symbol = match &recorder.ports {
        Some((ports, ports_place)) => {
            match symbol::build_symbol(recorder.symbol.as_ref(), ports, ports_place) {
                Ok(sym) => Some(sym),
                Err(sym_failures) => {
                    failures.extend(sym_failures);
                    None
                }
            }
        }
        None => None,
    };
    if !failures.is_empty() {
        failures.sort_by_key(|(start, _)| *start);
        return Err(failures
            .into_iter()
            .map(|(_, diagnostic)| diagnostic)
            .collect());
    }
    Ok(built_symbol.expect("ports present when checks pass"))
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
