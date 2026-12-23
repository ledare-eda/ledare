// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The finish of a schematic script, the crate `procedural_finish`: the
//! circuit from a script's declarations, which the host wrote, the PDK's
//! descriptor and the children's circuits, on the circuit's library
//! (`circuit`) and the PDK's classes (`pdk_classes`)
//! (proposals/done/procedural_schematics.md, "Step 7 in detail"). Each part is
//! made by its class, with the class's checks of its size and the grid,
//! and placed; each preset expanded into its intents; the module named by
//! its content's hash; the package canonical and validated. Not the host's
//! crate: the host's program would link the finish, and rerun at each edit
//! of it, and the finish's would carry the interpreter.
//!
//! - [`parts`]: a declared device made by its class.
//! - [`intents`]: a declared intent expanded, with its source.
//! - [`netlist`]: the module under construction, its checks, its name and
//!   its package, as schematic.py's `Netlist` builds one.
//! - [`finish`]: the declarations replayed on them, in their order.
//!
//! An error of a part or an intent stands at the place of the declaration
//! that made it, and the module's, the nets' rule's and validation's, at no
//! place, each rendered as the host renders its own (`file_format::render`).

#![deny(missing_docs)]

pub mod intents;
pub mod netlist;
pub mod parts;

use std::collections::BTreeMap;
use std::fmt;
use std::ops::Range;

use circuit_rust_proto::ledare::Package;
use declarations_rust_proto::ledare::procedural::{
    Connection, Declarations, InstanceBinding, OpenPort, Place, PortBinding, SchematicBindings,
    Span, part,
};
use pdk_classes::Pdk;

use crate::intents::Sourced;
use crate::netlist::{Connected, Netlist};

/// What the finish made of declarations: the package, canonical and
/// validated, whose top is the module; the span-free, label-free
/// [`SchematicBindings`] of the elaborated module; and each intent as expanded,
/// with its source, in the order expanded, which the canonical form merges and
/// sorts in the package.
#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    /// The package, the module's and its children's modules.
    pub package: Package,
    /// Span-free, label-free schematic bindings (ports, group order, and
    /// instance-to-child-field + open-connection bindings).
    pub bindings: SchematicBindings,
    /// Each intent as expanded, with its source.
    pub sources: Vec<Sourced>,
}

/// Why the finish made no circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The script's errors, rendered at their places, or at none, as the
    /// host renders its own, each ending in a newline: what a script's
    /// author fixes.
    Script(String),
    /// Declarations that aren't the host's, or children that aren't the
    /// build's: an instance of a child that the finish isn't given, a part
    /// or an intent of no kind, a dummy switch's ratio over 0, or a package
    /// on which the library fails as no package of the finish's making
    /// does. Its words say which.
    Caller(String),
}

impl fmt::Display for Failed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failed::Script(words) | Failed::Caller(words) => f.write_str(words),
        }
    }
}

impl std::error::Error for Failed {}

/// The circuit that `declarations` state, the host's of the script `text`,
/// on `pdk`, each instance placing the package of its child's field of
/// `children`, as the Python finish's `finish` made it. Each part is made
/// by its class and placed, in the declarations' order; then each intent
/// expanded, in its order; then the module built, named after the
/// declarations' `module`.
///
/// Fails with [`Failed::Script`] at the part's place for a class or a size
/// that `pdk` refuses or a part that can't be placed, at the intent's for
/// an intent that its words refuse, and at no place for the module's ports
/// and nets and what validation refuses; and with [`Failed::Caller`] as
/// that says.
pub fn finish(
    declarations: &Declarations,
    text: &str,
    pdk: &Pdk,
    children: &BTreeMap<String, Package>,
) -> Result<Finished, Failed> {
    let path = &declarations.script;
    let mut netlist = Netlist::default();
    for stated in &declarations.parts {
        let at = |words: String| Failed::Script(rendered(path, text, &stated.place, &words));
        let placed = |refused: netlist::Refused| match refused {
            netlist::Refused::Script(words) => at(words),
            netlist::Refused::Caller(words) => Failed::Caller(words),
        };
        let name = &stated.name;
        match &stated.part {
            Some(part::Part::Device(device)) => {
                let kind = parts::make(pdk, device).map_err(|refused| match refused {
                    parts::Refused::Pdk(error) => at(error.to_string()),
                    parts::Refused::Caller(words) => Failed::Caller(words),
                })?;
                netlist
                    .place_device(name, kind, &connections(name, &device.connections))
                    .map_err(placed)?;
            }
            Some(part::Part::Instance(instance)) => {
                let Some(child) = children.get(&instance.child) else {
                    return Err(Failed::Caller(format!(
                        "{name} places the child `{}`, which the finish isn't given: it is given \
                         {}",
                        instance.child,
                        given(children)
                    )));
                };
                netlist
                    .place_instance(name, child, &connections(name, &instance.connections))
                    .map_err(placed)?;
            }
            None => {
                return Err(Failed::Caller(format!(
                    "{name} is no device or instance; the declarations aren't the host's"
                )));
            }
        }
    }
    let mut sources = Vec::new();
    for stated in &declarations.intents {
        let expanded = intents::expand(stated).map_err(|refused| match refused {
            intents::Refused::Script(words) => {
                Failed::Script(rendered(path, text, &stated.place, &words))
            }
            intents::Refused::Caller(words) => Failed::Caller(words),
        })?;
        netlist.add_intents(&expanded);
        sources.extend(expanded);
    }
    let package = netlist
        .build(&declarations.module, &declarations.ports)
        .map_err(|refused| match refused {
            netlist::Refused::Script(words) => Failed::Script(format!("{path}: {words}\n")),
            netlist::Refused::Caller(words) => Failed::Caller(words),
        })?;
    let bindings = schematic_bindings(declarations, &package.top);
    Ok(Finished {
        package,
        bindings,
        sources,
    })
}

/// Builds deterministic, span-free, label-free [`SchematicBindings`] from
/// validated `declarations` and the elaborated top `module` name.
pub fn schematic_bindings(declarations: &Declarations, module: &str) -> SchematicBindings {
    let mut ports = Vec::with_capacity(declarations.ports.len());
    let mut port_group_order = Vec::new();
    let mut last_group: Option<&str> = None;
    for declared in &declarations.ports {
        let port = &declared.port;
        if !port.group.is_empty() && last_group != Some(port.group.as_str()) {
            port_group_order.push(port.group.clone());
            last_group = Some(port.group.as_str());
        } else if port.group.is_empty() {
            last_group = None;
        }
        ports.push(PortBinding {
            name: port.name.clone(),
            no_connect: declared.no_connect,
            group: port.group.clone(),
            ..Default::default()
        });
    }

    let mut instances = Vec::new();
    for stated in &declarations.parts {
        let Some(part::Part::Instance(instance)) = &stated.part else {
            continue;
        };
        let mut open_ports = Vec::new();
        for (connection_name, connected) in connections(&stated.name, &instance.connections) {
            if let Connected::Open(given) = connected {
                let net = if given.is_empty() {
                    circuit_references::connection(&stated.name, &connection_name)
                } else {
                    given
                };
                open_ports.push(OpenPort {
                    port: connection_name,
                    net,
                    ..Default::default()
                });
            }
        }
        instances.push(InstanceBinding {
            name: stated.name.clone(),
            child_field: instance.child.clone(),
            open_ports,
            ..Default::default()
        });
    }
    instances.sort_by(|a, b| a.name.cmp(&b.name));

    SchematicBindings {
        module: module.to_string(),
        ports,
        port_group_order,
        instances,
        ..Default::default()
    }
}

/// The fields of `children`, sorted and joined, or `no child`.
fn given(children: &BTreeMap<String, Package>) -> String {
    if children.is_empty() {
        return "no child".to_string();
    }
    children.keys().cloned().collect::<Vec<_>>().join(", ")
}

/// Each connection of the part `name` on its net, or left open: by its part and
/// connection, `no_connect()`, where its net is the one that the host names so,
/// `XL.b`, and else by the name that `no_connect` gave it. A connection given
/// twice is on its last net, as a dict's key is.
fn connections(name: &str, connections: &[Connection]) -> BTreeMap<String, Connected> {
    connections
        .iter()
        .map(|connection| {
            let connected = if !connection.open {
                Connected::Net(connection.net.clone())
            } else if connection.net == circuit_references::connection(name, &connection.name) {
                Connected::Open(String::new())
            } else {
                Connected::Open(connection.net.clone())
            };
            (connection.name.clone(), connected)
        })
        .collect()
}

/// `message` at `place` in the script `text`, which `path` names, as the
/// host renders an error: at its call, and then each caller with `called
/// here`, the innermost first, each by `file_format::render`; or `path:` and
/// the message where `place` has no call. The one reader of a place's
/// lines and columns, and of the text, in the finish.
fn rendered(path: &str, text: &str, place: &Place, message: &str) -> String {
    let Some(call) = place.call.as_option() else {
        return format!("{path}: {message}\n");
    };
    let mut out = file_format::render(path, text, range(text, call), message);
    for caller in &place.callers {
        out.push_str(&file_format::render(
            path,
            text,
            range(text, caller),
            "called here",
        ));
    }
    out
}

/// The bytes of `text` that `span` covers: lines and columns from 1,
/// columns in characters, the end past its last character, as the host
/// writes a span. A line past the text's last is its end, and a column
/// past its line's end is that end, so that a span of declarations that
/// aren't the host's renders at the text's nearest place.
fn range(text: &str, span: &Span) -> Range<usize> {
    let start = offset(text, span.line, span.column);
    let end = offset(text, span.end_line, span.end_column);
    start..end.max(start)
}

/// The byte of `text` at `line` and `column`, from 1, the column in
/// characters; line 0 and column 0 are the first.
fn offset(text: &str, line: u32, column: u32) -> usize {
    let mut start = 0;
    for _ in 1..line {
        match text[start..].find('\n') {
            Some(newline) => start += newline + 1,
            None => return text.len(),
        }
    }
    let end = text[start..]
        .find('\n')
        .map_or(text.len(), |newline| start + newline);
    let skipped = usize::try_from(column.saturating_sub(1)).unwrap_or(usize::MAX);
    text[start..end]
        .char_indices()
        .nth(skipped)
        .map_or(end, |(index, _)| start + index)
}

#[cfg(test)]
#[path = "finish_tests.rs"]
mod tests;
