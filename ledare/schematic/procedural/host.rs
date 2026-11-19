//! The run of a script: its inputs, the interpreter's dialect, words and
//! bounds, and the host's state that the words read and record into
//! (proposals/procedural_schematics.md, "The interpreter", "The bounds").

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use buffa_descriptor::reflect::DynamicMessage;
use circuit_rust_proto::ledare::{Package, Port};
use declarations_rust_proto::ledare::procedural as proto;
use starlark::ErrorKind;
use starlark::any::ProvidesStaticType;
use starlark::environment::{Globals, GlobalsBuilder, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect, DialectTypes};

use crate::checks;
use crate::diagnostic::Diagnostic;
use crate::place::Place;
use crate::reading::{MessageReading, read_parameters};
use crate::recorder::Recorder;
use crate::words;

/// The depth of a script's calls: the evaluator's stack holds the module's
/// frame and a frame for each call that hasn't returned, so a script's calls
/// nest one fewer deep. The crate's default (`DEFAULT_STACK_SIZE`), set so
/// that an upgrade that changed the default would change no script's
/// outcome.
const STACK_SIZE: usize = 50;

/// The steps that a script takes at most: a step is a call or a turn of a
/// loop, a comprehension's included.
pub(crate) const MAX_STEPS: u64 = 1_000_000;

/// What a script is evaluated with: its name and text, the variant's
/// parameters, and the circuit of each child that the block's BUILD names.
pub struct Inputs {
    script: String,
    module: String,
    text: String,
    parameters: DynamicMessage,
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
    /// its places and errors give (`blocks/cdac/cdac.star`), whose file's
    /// name without `.star` names the module; `parameters`, the variant's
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
        let Some(module) = file.strip_suffix(".star") else {
            return Err(format!("{script}: a script's name ends in `.star`"));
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
            script: script.to_string(),
            module: module.to_string(),
            text,
            parameters,
            children,
        })
    }

    /// The path that the script's places and errors give.
    pub fn script(&self) -> &str {
        &self.script
    }

    /// The script's text.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Why a word refused its call, in the host's words, as the crate carries
/// it; the host's own diagnostic, which it records beside, is what the run
/// reports.
#[derive(Debug)]
struct Refused(String);

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Refused {}

/// The host's state during a run, which the evaluator's `extra` holds: the
/// inputs, the parameters as `p()` read them, what the words recorded, and
/// the failure of a word's call.
#[derive(ProvidesStaticType)]
pub(crate) struct Host<'a> {
    pub inputs: &'a Inputs,
    parameters: RefCell<Option<Arc<MessageReading>>>,
    pub recorder: RefCell<Recorder>,
    failure: RefCell<Option<Diagnostic>>,
}

impl<'a> Host<'a> {
    fn new(inputs: &'a Inputs) -> Host<'a> {
        Host {
            inputs,
            parameters: RefCell::new(None),
            recorder: RefCell::new(Recorder::default()),
            failure: RefCell::new(None),
        }
    }

    /// The host of the run that `eval` evaluates.
    pub fn of<'b, 'e>(eval: &Evaluator<'_, 'b, 'e>) -> &'b Host<'e> {
        eval.extra
            .and_then(|extra| extra.downcast_ref::<Host<'e>>())
            .expect("the evaluator holds the host")
    }

    /// Fails the call at `place` with `message`: records it as the run's
    /// failure, and gives the error that stops the run.
    pub fn fail(&self, place: &Place, message: impl Into<String>) -> starlark::Error {
        let diagnostic = Diagnostic::at(place, message);
        let error = starlark::Error::new_native(Refused(diagnostic.message.clone()));
        self.failure.borrow_mut().get_or_insert(diagnostic);
        error
    }

    /// The parameters as `p()` reads them, read whole at its first call,
    /// which fails at `place` where they don't read.
    pub fn parameters(&self, place: &Place) -> starlark::Result<Arc<MessageReading>> {
        if let Some(reading) = self.parameters.borrow().as_ref() {
            return Ok(reading.clone());
        }
        let reading =
            Arc::new(read_parameters(&self.inputs.parameters).map_err(|e| self.fail(place, e))?);
        *self.parameters.borrow_mut() = Some(reading.clone());
        Ok(reading)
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

/// A script's dialect: the standard's `def` and `lambda`, statements at the
/// top level, and no `load`, type annotations or f-strings.
fn dialect() -> Dialect {
    Dialect {
        enable_top_level_stmt: true,
        enable_load: false,
        enable_types: DialectTypes::Disable,
        enable_f_strings: false,
        ..Dialect::Standard
    }
}

/// Starlark's specified functions, none of the crate's extensions, and the
/// host's words, the intents' as `intent.<name>`.
fn globals() -> Globals {
    GlobalsBuilder::standard()
        .with(words::words)
        .with_namespace("intent", words::intents)
        .build()
}

/// The diagnostic of an error that the crate raised: its words, without its
/// diagnostic, at its place; a call stack too deep in the host's words.
fn crate_error(error: &starlark::Error) -> Diagnostic {
    let message = match error.kind() {
        ErrorKind::StackOverflow(_) => format!(
            "the script's calls nest deeper than {}, the host's bound",
            STACK_SIZE - 1
        ),
        _ => error.without_diagnostic().to_string(),
    };
    match Place::of_error(error) {
        Some(place) => Diagnostic::at(&place, message),
        None => Diagnostic::nowhere(message),
    }
}

/// The error of a script that takes more steps than the bound, which the
/// crate raises at no place.
fn steps_error() -> Diagnostic {
    Diagnostic::nowhere(format!(
        "the script takes more than {MAX_STEPS} steps, the host's bound: a step is a call or a \
         turn of a loop"
    ))
}

/// Evaluates the script of `inputs` with at most `max_steps` steps, and
/// gives what its calls recorded, or the error that stopped it; and the
/// steps that it took.
pub(crate) fn evaluate(inputs: &Inputs, max_steps: u64) -> (Result<Recorder, Diagnostic>, u64) {
    let ast = match AstModule::parse(&inputs.script, inputs.text.clone(), &dialect()) {
        Ok(ast) => ast,
        Err(error) => return (Err(crate_error(&error)), 0),
    };
    let globals = globals();
    let host = Host::new(inputs);
    let (outcome, steps) = Module::with_temp_heap(|module| {
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(&host);
        eval.set_max_callstack_size(STACK_SIZE)
            .expect("a new evaluator's stack size is unset");
        eval.set_max_tick_count(max_steps)
            .expect("a new evaluator's tick count is unset");
        let outcome = eval.eval_module(ast, &globals).map(|_| ());
        (outcome, eval.get_total_tick_count())
    });
    let outcome = match outcome {
        Ok(()) => Ok(host.recorder.into_inner()),
        // The step bound's error is of a type private to the crate, and
        // replaces the run's own: the evaluator's count tells it.
        Err(_) if steps > max_steps => Err(steps_error()),
        Err(error) => Err(host
            .failure
            .into_inner()
            .unwrap_or_else(|| crate_error(&error))),
    };
    (outcome, steps)
}

/// The declarations of the script of `inputs`, or its errors: the one that
/// stopped its run, or every failure of the module's checks after a run that
/// completes, in the order of the text.
pub fn declare(inputs: &Inputs) -> Result<proto::Declarations, Vec<Diagnostic>> {
    let recorder = evaluate(inputs, MAX_STEPS).0.map_err(|error| vec![error])?;
    let failures = checks::check(&recorder, &inputs.text);
    if !failures.is_empty() {
        return Err(failures);
    }
    Ok(recorder.into_declarations(&inputs.module, &inputs.script, &inputs.text))
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
