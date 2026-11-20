//! The run of a script, as every host runs one: the interpreter's dialect
//! and bounds, its globals, and the run's state that the words read and
//! record into, which the evaluator's `extra` holds with the host's own
//! (proposals/done/procedural_schematics.md, "The interpreter", "The bounds").

use std::cell::RefCell;
use std::fmt;
use std::sync::Arc;

use buffa_descriptor::reflect::DynamicMessage;
use starlark::ErrorKind;
use starlark::any::{AnyLifetime, ProvidesStaticType};
use starlark::environment::{Globals, GlobalsBuilder, Module};
use starlark::eval::Evaluator;
use starlark::syntax::{AstModule, Dialect, DialectTypes};

use crate::diagnostic::Diagnostic;
use crate::place::Place;
use crate::reading::{MessageReading, read_parameters};
use crate::words;

/// The depth of a script's calls: the evaluator's stack holds the module's
/// frame and a frame for each call that hasn't returned, so a script's calls
/// nest one fewer deep. The crate's default (`DEFAULT_STACK_SIZE`), set so
/// that an upgrade that changed the default would change no script's
/// outcome.
const STACK_SIZE: usize = 50;

/// The steps that a script takes at most: a step is a call or a turn of a
/// loop, a comprehension's included.
pub const MAX_STEPS: u64 = 1_000_000;

/// What every host evaluates a script with: its name and text, and the
/// variant's parameters, which `p()` reads.
pub struct Script {
    path: String,
    text: String,
    parameters: DynamicMessage,
}

impl Script {
    /// The script `text`, which `path` names, the path that its places and
    /// errors give (`blocks/cdac/cdac.schi.star`), with `parameters`, the
    /// variant's parameters, decoded by the descriptor set of the block's
    /// protos.
    pub fn new(path: &str, text: String, parameters: DynamicMessage) -> Script {
        Script {
            path: path.to_string(),
            text,
            parameters,
        }
    }

    /// The path that the script's places and errors give.
    pub fn path(&self) -> &str {
        &self.path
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

/// The run's state, which the evaluator's `extra` holds: the script, the
/// parameters as `p()` read them, the failure of a word's call, and the
/// host's own state, which its words read and record into
/// ([`Host::state`]).
#[derive(ProvidesStaticType)]
pub struct Host<'a> {
    script: &'a Script,
    state: &'a dyn AnyLifetime<'a>,
    parameters: RefCell<Option<Arc<MessageReading>>>,
    failure: RefCell<Option<Diagnostic>>,
}

impl<'a> Host<'a> {
    fn new(script: &'a Script, state: &'a dyn AnyLifetime<'a>) -> Host<'a> {
        Host {
            script,
            state,
            parameters: RefCell::new(None),
            failure: RefCell::new(None),
        }
    }

    /// The host of the run that `eval` evaluates.
    pub fn of<'b>(eval: &Evaluator<'_, 'b, 'a>) -> &'b Host<'a> {
        eval.extra
            .and_then(|extra| extra.downcast_ref::<Host<'a>>())
            .expect("the evaluator holds the host")
    }

    /// The script's text.
    pub fn text(&self) -> &str {
        self.script.text()
    }

    /// The host's own state, of the type that it gave [`evaluate`].
    pub fn state<S: ProvidesStaticType<'a> + 'a>(&self) -> &S {
        self.state
            .downcast_ref::<S>()
            .expect("the run holds the host's state")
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
            Arc::new(read_parameters(&self.script.parameters).map_err(|e| self.fail(place, e))?);
        *self.parameters.borrow_mut() = Some(reading.clone());
        Ok(reading)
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

/// Starlark's specified functions, none of the crate's extensions, the
/// words that every host gives (`p` and `value_in`), and the host's own,
/// `host_words`.
pub fn globals(host_words: fn(&mut GlobalsBuilder)) -> Globals {
    GlobalsBuilder::standard()
        .with(words::words)
        .with(host_words)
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
pub fn steps_error() -> Diagnostic {
    Diagnostic::nowhere(format!(
        "the script takes more than {MAX_STEPS} steps, the host's bound: a step is a call or a \
         turn of a loop"
    ))
}

/// Evaluates `script` with the host's words `host_words` beside every
/// host's, and with at most `max_steps` steps, its words reading and
/// recording into `state`, the host's own ([`Host::state`]); gives the error
/// that stopped it, if one did, and the steps that it took.
pub fn evaluate<'a>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    max_steps: u64,
) -> (Result<(), Diagnostic>, u64) {
    let ast = match AstModule::parse(&script.path, script.text.clone(), &dialect()) {
        Ok(ast) => ast,
        Err(error) => return (Err(crate_error(&error)), 0),
    };
    let globals = globals(host_words);
    let host = Host::new(script, state);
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
        Ok(()) => Ok(()),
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

#[cfg(test)]
#[path = "run_tests.rs"]
mod tests;
