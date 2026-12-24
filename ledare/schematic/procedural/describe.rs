// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The declarations as text, a line for each port, part and intent, which
//! the fixtures' golden file holds.

use std::fmt::Write;

use circuit_rust_proto::ledare::port;
use declarations_rust_proto::ledare::procedural::{self as proto, declared_intent::Intent, part};
use schematic_words::{DeviceWord, word_of};

/// `place` as `line:column`, its callers' after `via`.
fn place(place: &buffa::MessageField<proto::Place, buffa::Inline<proto::Place>>) -> String {
    let Some(place) = place.as_option() else {
        return "nowhere".to_string();
    };
    let at = |span: &proto::Span| format!("{}:{}", span.line, span.column);
    let mut out = place
        .call
        .as_option()
        .map_or_else(|| "nowhere".to_string(), at);
    if !place.callers.is_empty() {
        let callers: Vec<String> = place.callers.iter().map(at).collect();
        let _ = write!(out, " via {}", callers.join(", "));
    }
    out
}

/// `names` as a list, `[a, b]`.
fn list(names: &[String]) -> String {
    format!("[{}]", names.join(", "))
}

/// A part's connections, `d=out g=in`, a connection left open marked so.
fn connections(connections: &[proto::Connection]) -> String {
    connections
        .iter()
        .map(|connection| {
            let open = if connection.open { " (open)" } else { "" };
            format!("{}={}{open}", connection.name, connection.net)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// A preset's fields: its members, and its `electrical` and `without` where
/// they are stated.
fn preset(preset: &proto::Preset) -> String {
    let mut out = format!("members={}", list(&preset.members));
    if let Some(electrical) = preset.electrical.as_option() {
        let _ = write!(out, " electrical={}", list(&electrical.names));
    }
    if !preset.without.is_empty() {
        let _ = write!(out, " without={}", list(&preset.without));
    }
    out
}

/// An intent's fields, after its word.
fn fields(intent: &Intent) -> String {
    match intent {
        Intent::PreciseMatch(p) | Intent::ModerateMatch(p) | Intent::MinimalMatch(p) => preset(p),
        Intent::Symmetric(pair) | Intent::Mirrored(pair) | Intent::DifferentialPair(pair) => {
            format!("a={} b={}", pair.a, pair.b)
        }
        Intent::ParasiticSymmetry(symmetry) => {
            let excluded: Vec<String> = symmetry
                .exclude_capacitances
                .iter()
                .map(|pair| format!("({}, {})", pair.a, pair.b))
                .collect();
            format!(
                "nets={} capacitance={} resistance={} exclude_capacitances={}",
                list(&symmetry.nets),
                symmetry.capacitance,
                symmetry.resistance,
                list(&excluded)
            )
        }
        Intent::AgingCritical(aging) => format!("device={}", aging.device),
        Intent::Sensitive(net)
        | Intent::Aggressor(net)
        | Intent::SpeedCritical(net)
        | Intent::ResistanceCritical(net) => format!("net={}", net.net),
        Intent::ForwardBiased(biased) => format!(
            "device={} terminal={} why={:?}",
            biased.device, biased.terminal, biased.why
        ),
        Intent::DummySwitch(dummy) => format!(
            "dummy={} switch={} node={} ratio={}/{}",
            dummy.dummy, dummy.switch, dummy.node, dummy.numerator, dummy.denominator
        ),
        Intent::Group(group) => format!("members={}", list(&group.members)),
    }
}

/// The declarations as text: the module and the script, then a line for
/// each port, part and intent, its fields in the proto's order and its place
/// as `line:column`, its callers' after `via`.
pub fn describe(declarations: &proto::Declarations) -> String {
    let mut out = format!(
        "module {} of {}\nports at {}\n",
        declarations.module,
        declarations.script,
        place(&declarations.ports_place)
    );
    for declared in &declarations.ports {
        let port = declared.port.as_option().cloned().unwrap_or_default();
        let direction = match port.direction.as_known() {
            Some(port::Direction::INPUT) => "input",
            Some(port::Direction::OUTPUT) => "output",
            Some(port::Direction::INOUT) => "inout",
            _ => "unspecified",
        };
        let role = match port.role.as_known() {
            Some(port::Role::SIGNAL) => "signal",
            Some(port::Role::SUPPLY) => "supply",
            Some(port::Role::GROUND) => "ground",
            Some(port::Role::BIAS) => "bias",
            Some(port::Role::CLOCK) => "clock",
            _ => "unspecified",
        };
        let _ = write!(out, "port {} {direction} {role}", port.name);
        if !port.complement.is_empty() {
            let _ = write!(out, " complement={}", port.complement);
        }
        if !port.group.is_empty() {
            let _ = write!(out, " group={}", port.group);
        }
        if declared.no_connect {
            out.push_str(" no_connect");
        }
        let _ = writeln!(out, " at {}", place(&declared.place));
    }
    for declared in &declarations.parts {
        let _ = write!(out, "part {}", declared.name);
        match &declared.part {
            Some(part::Part::Device(device)) => {
                let kind = device
                    .kind
                    .as_known()
                    .and_then(DeviceWord::of)
                    .map_or("unspecified", |word| word.word);
                let _ = write!(
                    out,
                    " {kind} {} {}",
                    device.device_class,
                    connections(&device.connections)
                );
                if let Some(width) = device.width_nm {
                    let _ = write!(out, " width_nm={width}");
                }
                let _ = write!(out, " length_nm={}", device.length_nm);
                if let Some(fingers) = device.fingers {
                    let _ = write!(out, " fingers={fingers}");
                }
                if let Some(multiplier) = device.multiplier {
                    let _ = write!(out, " multiplier={multiplier}");
                }
            }
            Some(part::Part::Instance(instance)) => {
                let _ = write!(
                    out,
                    " instance {} {}",
                    instance.child,
                    connections(&instance.connections)
                );
            }
            None => out.push_str(" nothing"),
        }
        let _ = writeln!(out, " at {}", place(&declared.place));
    }
    for declared in &declarations.intents {
        let text = match &declared.intent {
            Some(intent) => format!("{} {}", word_of(intent), fields(intent)),
            None => "nothing".to_string(),
        };
        let _ = writeln!(out, "intent {text} at {}", place(&declared.place));
    }
    out
}
