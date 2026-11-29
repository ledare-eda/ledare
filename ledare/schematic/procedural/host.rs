// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schematic's run of a script: its inputs, and its state that its
//! words read and record into, which the run, every host's
//! (`procedural_host`), holds as the host's own
//! (proposals/done/procedural_schematics.md, "The interpreter").

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::Arc;

use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::{Package, Port};
use declarations_rust_proto::ledare::procedural as proto;
use procedural_host::{Diagnostic, Host, MAX_STEPS, Script};
use schematic_geometry::symbol_proto::Symbol;
use starlark::any::ProvidesStaticType;

use crate::checks;
use crate::recorder::Recorder;
use crate::words;

/// What a script is evaluated with: its name and text, the variant's
/// parameters, and the circuit of each child that the block's BUILD names.
pub struct Inputs {
    script: Script,
    module: String,
    children: BTreeMap<String, Arc<Vec<Port>>>,
}

/// Whether `name` is a module's name: a letter, then letters, digits and
/// `_` (decisions/schematics.md, "Module names start with a letter").
fn is_module_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

impl Inputs {
    /// The inputs of the script `text`, which `script` names, the path that
    /// its places and errors give (`blocks/cdac/cdac.schi.star`), whose file's
    /// name without `.schi.star` names the module; `parameters`, the variant's
    /// parameters, decoded by the descriptor set of the block's protos; and
    /// `children`, each child's circuit from its schematic by its field.
    /// Fails where `script`'s stem is no module's name, or a child's package
    /// lacks its top module.
    pub fn new(
        script: &str,
        text: String,
        parameters: DynamicMessage,
        children: &BTreeMap<String, Package>,
    ) -> Result<Inputs, String> {
        let file = script.rsplit('/').next().unwrap_or(script);
        let Some(module) = file.strip_suffix(".schi.star") else {
            return Err(format!("{script}: a script's name ends in `.schi.star`"));
        };
        if !is_module_name(module) {
            return Err(format!(
                "{script}: `{module}` is no module's name: a letter, then letters, digits and `_`"
            ));
        }
        let children = children
            .iter()
            .map(|(field, package)| {
                let top = package
                    .modules
                    .iter()
                    .find(|module| module.name == package.top)
                    .ok_or_else(|| {
                        format!(
                            "the child `{field}`'s package has no module {:?}, its top",
                            package.top
                        )
                    })?;
                Ok((field.clone(), Arc::new(top.ports.clone())))
            })
            .collect::<Result<_, String>>()?;
        Ok(Inputs {
            script: Script::new(script, text, parameters),
            module: module.to_string(),
            children,
        })
    }

    /// The path that the script's places and errors give.
    pub fn script(&self) -> &str {
        self.script.path()
    }

    /// The script's text.
    pub fn text(&self) -> &str {
        self.script.text()
    }
}

/// The schematic's state during a run, the host's own, which the run's
/// [`Host`] holds: the inputs, and what the words recorded.
#[derive(ProvidesStaticType)]
pub(crate) struct Schematic<'a> {
    pub inputs: &'a Inputs,
    pub recorder: RefCell<Recorder>,
}

impl<'a> Schematic<'a> {
    /// The schematic of the run that `host` runs.
    pub fn of<'b>(host: &'b Host<'a>) -> &'b Schematic<'a> {
        host.state::<Schematic<'a>>()
    }

    /// The ports of the child of `field`, if the block's BUILD names one.
    pub fn child(&self, field: &str) -> Option<&Arc<Vec<Port>>> {
        self.inputs.children.get(field)
    }

    /// The fields whose children the block's BUILD names, in order.
    pub fn child_fields(&self) -> impl Iterator<Item = &str> {
        self.inputs.children.keys().map(String::as_str)
    }
}

/// Evaluates the script of `inputs` with the schematic's words and at most
/// `max_steps` steps, and gives what its calls recorded, or the error that
/// stopped it; and the steps that it took.
pub(crate) fn evaluate(inputs: &Inputs, max_steps: u64) -> (Result<Recorder, Diagnostic>, u64) {
    let schematic = Schematic {
        inputs,
        recorder: RefCell::new(Recorder::default()),
    };
    let (outcome, steps) =
        procedural_host::evaluate(&inputs.script, words::host_words, &schematic, max_steps);
    (outcome.map(|()| schematic.recorder.into_inner()), steps)
}

/// The declarations and validated block [`Symbol`] of the script of `inputs`,
/// or its errors: the one that stopped its run, or every failure of the
/// module's checks (including symbol validation) after a run that completes,
/// in the order of the text.
///
/// When the script omits `symbol(...)`, the returned symbol is
/// `schematic_geometry::default_box` built from its declared ports. The symbol
/// is never stored in `Declarations`: appending or editing `symbol(...)`
/// without shifting earlier statements leaves `Declarations` byte-identical,
/// while shifting earlier lines changes only their recorded `place` spans and
/// leaves the finished `Package` and `NetImages` byte-identical.
pub fn declare_with_symbol(
    inputs: &Inputs,
) -> Result<(proto::Declarations, Symbol), Vec<Diagnostic>> {
    let recorder = evaluate(inputs, MAX_STEPS).0.map_err(|error| vec![error])?;
    let symbol = checks::check(&recorder, inputs.text())?;
    let declarations = recorder.into_declarations(&inputs.module, inputs.script(), inputs.text());
    Ok((declarations, symbol))
}

/// The declarations of the script of `inputs`, or its errors: the one that
/// stopped its run, or every failure of the module's checks after a run that
/// completes, in the order of the text.
pub fn declare(inputs: &Inputs) -> Result<proto::Declarations, Vec<Diagnostic>> {
    declare_with_symbol(inputs).map(|(declarations, _)| declarations)
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
