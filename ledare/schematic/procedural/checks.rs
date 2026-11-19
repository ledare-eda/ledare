//! The module's checks, on what a run that completes recorded
//! (proposals/done/procedural_schematics.md, "Nets left open and the nets'
//! rule", "The checks and their errors"): its ports stated, each port and
//! intent that a word gave taken by `ports` or `intents`, the nets' rule,
//! and the names that its intents give. Each failure is reported at the
//! place of what fails, in the order of the text.

use std::collections::{BTreeMap, BTreeSet};

use declarations_rust_proto::ledare::procedural::declared_intent::Intent;

use crate::diagnostic::Diagnostic;
use crate::place::Place;
use crate::recorder::{Gave, Part, Recorder};

/// A pin on a net: its part, and the pin itself.
struct OnNet<'a> {
    part: &'a Part,
    pin: &'a str,
    open: bool,
}

impl OnNet<'_> {
    /// `b` of `C3`.
    fn named(&self) -> String {
        format!("`{}` of `{}`", self.pin, self.part.name)
    }
}

/// The pins `pins`, and the verb that agrees with them: "`b` of `R1` is",
/// "`b` of `R1` and `a` of `R2` are".
fn pins_are(pins: &[&OnNet]) -> String {
    let named: Vec<String> = pins.iter().map(|pin| pin.named()).collect();
    match named.split_last() {
        Some((last, [])) => format!("{last} is"),
        Some((last, rest)) => format!("{} and {last} are", rest.join(", ")),
        None => String::new(),
    }
}

/// The number of single-character edits that make `a` of `b`.
fn edits(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let substitution = previous[j] + usize::from(ca != *cb);
            current.push(substitution.min(previous[j + 1] + 1).min(current[j] + 1));
        }
        previous = current;
    }
    previous[b.len()]
}

/// The module's net nearest `net`: the fewest single-character edits from
/// it, the first by name of those, where it is two edits or fewer.
fn nearest<'a>(net: &str, nets: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    nets.filter(|other| *other != net)
        .map(|other| (edits(net, other), other))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, other)| other)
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
        Intent::Symmetric(pair) | Intent::Mirrored(pair) => (vec![&pair.a, &pair.b], Vec::new()),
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

/// Every failure of the module's checks on `recorder`, the script's text
/// being `text`, in the order of the text.
pub(crate) fn check(recorder: &Recorder, text: &str) -> Vec<Diagnostic> {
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
            Gave::Intent(word) => format!(
                "the `{word}` intent is in no `intents([...])`: an intent's word states nothing \
                 until `intents` takes its value"
            ),
        };
        fail(&given.place, message);
    }
    let port_names: BTreeSet<&str> = ports.iter().map(|port| port.port.name.as_str()).collect();
    // Each net with the pins on it, in the order of the pins' parts.
    let mut order: BTreeMap<&str, usize> = BTreeMap::new();
    let mut nets: Vec<(&str, Vec<OnNet>)> = Vec::new();
    for part in &recorder.parts {
        for pin in part.body.pins() {
            let index = *order.entry(pin.net.as_str()).or_insert_with(|| {
                nets.push((pin.net.as_str(), Vec::new()));
                nets.len() - 1
            });
            nets[index].1.push(OnNet {
                part,
                pin: &pin.pin,
                open: pin.open,
            });
        }
    }
    // The nets that a pin left open isn't on, which a mistyped name may
    // have meant.
    let connected: BTreeSet<&str> = nets
        .iter()
        .filter(|(_, pins)| pins.iter().all(|pin| !pin.open))
        .map(|(net, _)| *net)
        .chain(port_names.iter().copied())
        .collect();
    for (net, pins) in &nets {
        if let Some(open) = pins.iter().find(|pin| pin.open) {
            let others: Vec<&OnNet> = pins
                .iter()
                .filter(|pin| !std::ptr::eq(*pin, open))
                .collect();
            let stated = if *net == format!("{}.{}", open.part.name, open.pin) {
                "no_connect()".to_string()
            } else {
                format!("no_connect({net:?})")
            };
            let also = if port_names.contains(net) {
                "which is a port too".to_string()
            } else if !others.is_empty() {
                format!("which {} on too", pins_are(&others))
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
        } else if !port_names.contains(net) && pins.len() == 1 {
            let near = match nearest(net, connected.iter().copied()) {
                Some(near) => format!("; the nearest of the module's nets is `{near}`"),
                None => String::new(),
            };
            fail(
                &pins[0].part.place,
                format!(
                    "the net `{net}` is on one pin, {}, and a net that is no port is on two pins \
                     at least{near}. A pin left open is `no_connect()`.",
                    pins[0].named()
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
                    pins_are(&on)
                ),
            );
        } else if !port.no_connect && on.is_empty() {
            fail(
                &port.place,
                format!(
                    "the port `{name}` is on no pin: a port that nothing in the module connects \
                     is `no_connect = True`"
                ),
            );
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
            if !module_nets.contains(name) {
                fail(
                    &intent.place,
                    format!("`{word}` names `{name}`, which is no net of the module"),
                );
            }
        }
    }
    failures.sort_by_key(|(start, _)| *start);
    failures
        .into_iter()
        .map(|(_, diagnostic)| diagnostic)
        .collect()
}

#[cfg(test)]
#[path = "checks_tests.rs"]
mod tests;
