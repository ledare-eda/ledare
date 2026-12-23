// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The run of a script, as every host runs one: the interpreter's dialect
//! and bounds, its globals, and the run's state that the words read and
//! record into, which the evaluator's `extra` holds with the host's own
//! (proposals/done/procedural_schematics.md, "The interpreter", "The bounds").

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use buffa_descriptor::reflect::DynamicMessage;
use starlark::ErrorKind;
use starlark::any::{AnyLifetime, ProvidesStaticType};
use starlark::codemap::Span;
use starlark::environment::{Globals, GlobalsBuilder, Module};
use starlark::eval::Evaluator;
use starlark::syntax::ast::{AstNoPayload, AstStmt, DefP, ParameterP, Stmt};
use starlark::syntax::{AstModule, Dialect, DialectTypes};
use starlark::values::dict::DictRef;
use starlark::values::function::FUNCTION_TYPE;
use starlark::values::{Value, ValueLike};

use crate::calls::{Calling, Parameter};
use crate::diagnostic::Diagnostic;
use crate::place::Place;
use crate::program::ProgramWord;
use crate::reading::{MessageReading, read_parameters};
use crate::references::{Circuit, checked, operators};
use crate::words::{self, described};

/// The depth of a script's calls: the evaluator's stack holds the module's
/// frame and a frame for each call that hasn't returned, so a script's calls
/// nest one fewer deep. The crate's default (`DEFAULT_STACK_SIZE`), set so
/// that an upgrade that changed the default would change no script's
/// outcome.
const STACK_SIZE: usize = 50;

/// The steps that a script takes at most: a step is a call, a comparison that
/// the run makes a call of (`references::checked`), or a turn of a loop, a
/// comprehension's included.
pub const MAX_STEPS: u64 = 1_000_000;

/// What every host evaluates a script with: its name and text, the
/// variant's parameters, which `p()` reads, and what answers of the circuit
/// that its references are looked up in, where it reads one.
pub struct Script {
    path: String,
    text: String,
    parameters: DynamicMessage,
    circuit: Option<Circuit>,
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
            circuit: None,
        }
    }

    /// The script, whose words read `circuit`.
    pub fn reading(self, circuit: Circuit) -> Script {
        Script {
            circuit: Some(circuit),
            ..self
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

/// A function that the script's top level defines by a `def` of its own,
/// the one binding of its name in the module, as the script's text states
/// it: its name, the place of the name in the `def`, the text of its
/// parameters, None where it takes none, and the parameters themselves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Defined {
    /// Its name.
    pub name: String,
    /// The place of its name in its `def`.
    pub at: Place,
    /// The text of its parameters, `a, b = 1`, None where it takes none.
    pub parameters: Option<String>,
    /// Its parameters, in their order, which a call's arguments bind to
    /// (`calls::bind`).
    pub signature: Vec<Parameter>,
}

/// What a value that a word takes as a function is, as a host tells a
/// script's own function from the rest ([`function_of`]): by the value's
/// identity, never by its name alone, as each word that the program alone
/// may call stays bound in the module under its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Function {
    /// A function that the script's top level defines by a `def` of its
    /// own, which binds its name alone ([`Defined`]).
    Own(Defined),
    /// A word of the host's or a function of Starlark's, by its name.
    Word(String),
    /// A lambda.
    Lambda,
    /// Another function, by its name: one that a function defines within
    /// it, one that the top level defines where it binds the name
    /// otherwise too, or a bound method.
    Other(String),
    /// No function.
    None,
}

/// The run's state, which the evaluator's `extra` holds: the script, the
/// parameters as `p()` read them, the failure of a word's call, whether the
/// script's top level runs, the host's own state, which its words read and
/// record into ([`Host::state`]), and what tells the script's own
/// functions from the rest: the functions that its top level defines and
/// the globals ([`function_of`]).
#[derive(ProvidesStaticType)]
pub struct Host<'a> {
    script: &'a Script,
    state: &'a dyn AnyLifetime<'a>,
    parameters: RefCell<Option<Arc<MessageReading>>>,
    failure: RefCell<Option<Diagnostic>>,
    top_level: Cell<bool>,
    defined: Vec<Defined>,
    globals: Globals,
}

impl<'a> Host<'a> {
    fn new(
        script: &'a Script,
        state: &'a dyn AnyLifetime<'a>,
        defined: Vec<Defined>,
        globals: Globals,
    ) -> Host<'a> {
        Host {
            script,
            state,
            parameters: RefCell::new(None),
            failure: RefCell::new(None),
            top_level: Cell::new(true),
            defined,
            globals,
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

    /// What answers of the circuit that the script reads, where it reads
    /// one.
    pub(crate) fn circuit(&self) -> Option<Circuit> {
        self.script.circuit
    }

    /// The host's own state, of the type that it gave [`evaluate`].
    pub fn state<S: ProvidesStaticType<'a> + 'a>(&self) -> &S {
        self.state
            .downcast_ref::<S>()
            .expect("the run holds the host's state")
    }

    /// Whether the script's top level runs, rather than the function that
    /// the host calls once it has run ([`evaluate_calling`]): always, for a
    /// script that the host calls no function of ([`evaluate`]). A host
    /// refuses at the top level the words that only its program may call.
    pub fn at_top_level(&self) -> bool {
        self.top_level.get()
    }

    /// Fails the call at `place` with `message`: records it as the run's
    /// failure, and gives the error that stops the run.
    pub fn fail(&self, place: &Place, message: impl Into<String>) -> starlark::Error {
        self.refuse(Diagnostic::at(place, message))
    }

    /// Stops the run with `diagnostic`: records it as the run's failure,
    /// and gives the error that stops the run.
    fn refuse(&self, diagnostic: Diagnostic) -> starlark::Error {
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
    builder(host_words).build()
}

/// What [`globals`] builds, to which a run adds the functions that its
/// script's comparisons call ([`checked`]), which no script can name.
fn builder(host_words: fn(&mut GlobalsBuilder)) -> GlobalsBuilder {
    GlobalsBuilder::standard()
        .with(words::words)
        .with(host_words)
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
        "the script takes more than {MAX_STEPS} steps, the host's bound: a step is a call, a \
         comparison or a turn of a loop"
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
    run(script, host_words, state, None, max_steps)
}

/// Evaluates `script` as [`evaluate`] does, then calls its function
/// `entry`, the script's program, the module's own `def entry():` at its top
/// level, of no parameters, which returns None, within the same bound of
/// steps: its top level defines its functions and values, and its program
/// runs the words ([`Host::at_top_level`], [`program_words`]). `entry` may be
/// a private name, `_cut`, found whatever its visibility. Refuses, before the
/// top level runs, a script that defines no `entry`, one that binds it
/// otherwise than by that `def`, as a lambda or a function made by another,
/// and a `def` of parameters; and, once it has run, one that returns a value;
/// each saying what to write.
///
/// [`program_words`]: crate::program_words
pub fn evaluate_calling<'a>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    entry: &str,
    max_steps: u64,
) -> (Result<(), Diagnostic>, u64) {
    let entry = Entry {
        function: entry,
        arguments: None,
    };
    run(script, host_words, state, Some(entry), max_steps)
}

/// Evaluates `script` as [`evaluate_calling`] does, but calls the function
/// of `calling` with its arguments, as a host calls a function of the
/// script's own that the script gave it with arguments, as the layout's
/// host calls a subcell's (`calls::Calling`): the module's own `def` at its
/// top level, of any parameters, which Starlark binds the arguments to.
/// Refuses, before the top level runs, a script that defines no such
/// function or binds its name otherwise than by that `def`; and, once it has
/// run, one that returns a value.
pub fn evaluate_call<'a>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    calling: &Calling,
    max_steps: u64,
) -> (Result<(), Diagnostic>, u64) {
    let entry = Entry {
        function: &calling.function,
        arguments: Some(calling),
    };
    run(script, host_words, state, Some(entry), max_steps)
}

/// Evaluates `script` and calls `entry`, passing the returned Starlark value
/// to `on_return` so the host can accept or reject non-`None` return values
/// (such as a returned `interface(...)`).
pub fn evaluate_calling_with_return<'a, F>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    entry: &str,
    max_steps: u64,
    on_return: F,
) -> (Result<(), Diagnostic>, u64)
where
    F: for<'v> FnOnce(&Host<'a>, Value<'v>) -> Result<(), Diagnostic>,
{
    let entry = Entry {
        function: entry,
        arguments: None,
    };
    run_with_return(
        script,
        host_words,
        state,
        Some(entry),
        max_steps,
        Some(on_return),
    )
}

/// Evaluates `script` and calls `calling`, passing the returned Starlark value
/// to `on_return`.
pub fn evaluate_call_with_return<'a, F>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    calling: &Calling,
    max_steps: u64,
    on_return: F,
) -> (Result<(), Diagnostic>, u64)
where
    F: for<'v> FnOnce(&Host<'a>, Value<'v>) -> Result<(), Diagnostic>,
{
    let entry = Entry {
        function: &calling.function,
        arguments: Some(calling),
    };
    run_with_return(
        script,
        host_words,
        state,
        Some(entry),
        max_steps,
        Some(on_return),
    )
}

/// The function that a run calls once the script's top level has run: the
/// script's program, of no parameters, called with none; or a function
/// that a host calls with the arguments of a call ([`evaluate_call`]).
#[derive(Clone, Copy)]
struct Entry<'e> {
    function: &'e str,
    arguments: Option<&'e Calling>,
}

/// The bytes of the script that `span` covers.
fn bytes(span: Span) -> Range<usize> {
    span.begin().get() as usize..span.end().get() as usize
}

/// A binding of a name by the module's top level: a `def` of the top level
/// itself, its name's bytes and its parameters', None where it has none,
/// and the parameters; or any other, an assignment, a loop's variable or a
/// `def` within an `if` or a `for`, at its bytes.
enum Binding {
    Def {
        name: Range<usize>,
        parameters: Option<Range<usize>>,
        signature: Vec<Parameter>,
    },
    Other(Range<usize>),
}

/// The parameters of `def`, as its text states them.
fn signature_of(def: &DefP<AstNoPayload>) -> Vec<Parameter> {
    def.params
        .iter()
        .map(|parameter| match &parameter.node {
            ParameterP::Normal(name, _, default) => Parameter::Normal {
                name: name.node.ident.clone(),
                default: default.is_some(),
            },
            ParameterP::Slash => Parameter::Slash,
            ParameterP::NoArgs => Parameter::NoArgs,
            ParameterP::Args(name, _) => Parameter::Args(name.node.ident.clone()),
            ParameterP::KwArgs(name, _) => Parameter::KwArgs(name.node.ident.clone()),
        })
        .collect()
}

/// The bindings of names that `statement` makes in the module's scope, each
/// with its name, in the order of the text, `direct` where it is a
/// statement of the top level itself, not within an `if` or a `for` there;
/// a function's body binds names of its own.
fn bindings(statement: &AstStmt, direct: bool, found: &mut Vec<(String, Binding)>) {
    let other = |name: &str, span: Span, found: &mut Vec<(String, Binding)>| {
        found.push((name.to_string(), Binding::Other(bytes(span))));
    };
    match &statement.node {
        Stmt::Statements(statements) => {
            for statement in statements {
                bindings(statement, direct, found);
            }
        }
        Stmt::Def(def) => {
            let name = bytes(def.name.span);
            let binding = if direct {
                Binding::Def {
                    name,
                    parameters: match (def.params.first(), def.params.last()) {
                        (Some(first), Some(last)) => {
                            Some(bytes(first.span).start..bytes(last.span).end)
                        }
                        _ => None,
                    },
                    signature: signature_of(def),
                }
            } else {
                Binding::Other(name)
            };
            found.push((def.name.node.ident.clone(), binding));
        }
        Stmt::Assign(assign) => assign
            .lhs
            .node
            .visit_lvalue(|ident| other(&ident.node.ident, ident.span, found)),
        Stmt::AssignModify(lhs, _, _) => lhs
            .node
            .visit_lvalue(|ident| other(&ident.node.ident, ident.span, found)),
        Stmt::For(each) => {
            each.var
                .node
                .visit_lvalue(|ident| other(&ident.node.ident, ident.span, found));
            bindings(&each.body, false, found);
        }
        Stmt::If(_, body) => bindings(body, false, found),
        Stmt::IfElse(_, bodies) => {
            bindings(&bodies.0, false, found);
            bindings(&bodies.1, false, found);
        }
        _ => {}
    }
}

/// The functions that `found`, the bindings of a module's scope
/// (`bindings`), define by a `def` of the top level itself, each the one
/// binding of its name, in the order of the text.
fn defined_in(text: &str, found: &[(String, Binding)]) -> Vec<Defined> {
    found
        .iter()
        .filter(|(name, _)| found.iter().filter(|(other, _)| other == name).count() == 1)
        .filter_map(|(name, binding)| match binding {
            Binding::Def {
                name: at,
                parameters,
                signature,
            } => Some(Defined {
                name: name.clone(),
                at: Place {
                    call: at.clone(),
                    callers: Vec::new(),
                },
                parameters: parameters.clone().map(|range| text[range].to_string()),
                signature: signature.clone(),
            }),
            Binding::Other(_) => None,
        })
        .collect()
}

/// The functions that `script`'s top level defines by a `def` of its own,
/// each the one binding of its name in the module, in the order of the
/// text, as its program and the functions that a host calls alone are
/// ([`evaluate_calling`]); none where the script doesn't parse.
pub fn defined(script: &Script) -> Vec<Defined> {
    let Ok(ast) = AstModule::parse(&script.path, script.text.clone(), &dialect()) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    bindings(ast.statement(), true, &mut found);
    defined_in(&script.text, &found)
}

/// What `value`, which a word of the program that `eval` runs is given as a
/// function, is, by its identity ([`Function`]): a function that the
/// script's top level defines by a `def` of its own, as the run holds them
/// once the top level has run ([`evaluate_calling`]); a word of the host's
/// or a function of Starlark's, of the run's globals, a word that the
/// program alone may call by its guard or by the word itself; a lambda;
/// another function; or none. A run without a program holds no functions
/// of the script's own.
pub fn function_of<'v>(eval: &Evaluator<'v, '_, '_>, value: Value<'v>) -> Function {
    let host = Host::of(eval);
    // The script's own, by the values that the run took of their names.
    if let Some(own) = eval.module().extra_value().and_then(DictRef::from_value) {
        for (name, function) in own.iter() {
            if function.ptr_eq(value)
                && let Some(defined) = (name.unpack_str())
                    .and_then(|name| host.defined.iter().find(|d| d.name == name))
            {
                return Function::Own(defined.clone());
            }
        }
    }
    if let Some(word) = value.downcast_ref::<ProgramWord>() {
        return Function::Word(word.name().to_string());
    }
    for (name, global) in host.globals.iter() {
        let word = ProgramWord::of(global).map(|word| word.word());
        if global.to_value().ptr_eq(value) || word.is_some_and(|word| word.ptr_eq(value)) {
            return Function::Word(name.to_string());
        }
    }
    if value.get_type() != FUNCTION_TYPE {
        return Function::None;
    }
    // A function's display is its name after its module's, `test.star.f`,
    // a lambda's "lambda".
    let shown = value.to_str();
    match shown.rsplit('.').next().unwrap_or(&shown) {
        "lambda" => Function::Lambda,
        name => Function::Other(name.to_string()),
    }
}

/// `script`'s program `entry` as its text states it, before it runs, of
/// `found`, the bindings of its module's scope (`bindings`): refused where
/// the module binds no `entry`, binds it otherwise than by one `def` of its
/// top level, at the first such binding, or where that `def` takes
/// parameters, at its signature, but where the host calls it with the
/// arguments of a call ([`evaluate_call`]), which Starlark binds.
fn program_form(text: &str, found: &[(String, Binding)], entry: Entry) -> Result<(), Diagnostic> {
    let called = entry.arguments.is_some();
    let entry = entry.function;
    let form = if called {
        format!("`def {entry}(...):`, which the host calls with the arguments that it was given")
    } else {
        format!("`def {entry}():`, a function of no parameters, which the host calls")
    };
    let at = |call: Range<usize>, message: String| {
        Diagnostic::at(
            &Place {
                call,
                callers: Vec::new(),
            },
            message,
        )
    };
    let found: Vec<&Binding> = (found.iter())
        .filter(|(name, _)| name == entry)
        .map(|(_, binding)| binding)
        .collect();
    let program = found.iter().position(|b| matches!(b, Binding::Def { .. }));
    let elsewhere = found.iter().enumerate().find(|(i, _)| Some(*i) != program);
    match (program.map(|i| found[i]), elsewhere) {
        (None, None) => Err(Diagnostic::nowhere(format!(
            "the script defines no `{entry}`: its program is {form} once the top level, which \
             defines its functions and values, has run"
        ))),
        (_, Some((_, Binding::Other(span) | Binding::Def { name: span, .. }))) => Err(at(
            span.clone(),
            format!(
                "`{entry}` is bound here otherwise than by the module's own `def {entry}():` at \
                 its top level, as a lambda, a function that another makes or a second binding: \
                 the script's program is {form}"
            ),
        )),
        (
            Some(Binding::Def {
                name,
                parameters: Some(parameters),
                ..
            }),
            None,
        ) if !called => Err(at(
            name.start..parameters.end,
            format!(
                "`{entry}` takes parameters, `{entry}({})`: the host calls the script's program \
                 with none, as `def {entry}():`, and the script reads the variant's parameters \
                 by `p()`",
                &text[parameters.clone()]
            ),
        )),
        _ => Ok(()),
    }
}

/// Holds, in the module that `eval` evaluates, whose top level has run, the
/// values of `names`, the functions that its top level defines by a `def`
/// of its own ([`defined`]), as a dict of each by its name, the module's
/// extra value, by which [`function_of`] tells them: each read as the
/// module's own code reads it, whatever its visibility, as `call_entry`
/// reads the program.
fn own_functions(
    eval: &mut Evaluator,
    globals: &Globals,
    names: &[String],
) -> starlark::Result<()> {
    let items: Vec<String> = names
        .iter()
        .map(|name| format!("{name:?}: {name}"))
        .collect();
    let text = format!("{{{}}}", items.join(", "));
    let ast = AstModule::parse("<functions>", text, &dialect())?;
    let functions = eval.eval_module(ast, globals)?;
    eval.module().set_extra_value(functions);
    Ok(())
}

/// Calls `entry`, the script's program, of the module that `eval`
/// evaluates, whose top level has run and whose form `program_form` has
/// checked, with no arguments, or a function with the arguments of a call
/// ([`evaluate_call`]), its top level done: found by its name whatever its
/// visibility, as the module's top level reads it, and refused, at no place
/// of the script's, where it returns a value.
fn call_entry<'v, 'b, 'a, F>(
    eval: &mut Evaluator<'v, 'b, 'a>,
    globals: &Globals,
    host: &'b Host<'a>,
    entry: Entry,
    on_return: Option<F>,
) -> starlark::Result<()>
where
    F: for<'w> FnOnce(&Host<'a>, Value<'w>) -> Result<(), Diagnostic>,
{
    // `Module::get` sees the module's exported names alone, so the name is
    // read as the module's own code reads it.
    let name = AstModule::parse("<program>", entry.function.to_string(), &dialect())?;
    let function = eval.eval_module(name, globals)?;
    host.top_level.set(false);
    let mut positional: Vec<Value> = Vec::new();
    let mut named: Vec<(&str, Value)> = Vec::new();
    if let Some(calling) = entry.arguments {
        let refused = |argument: String, why: String| {
            host.refuse(Diagnostic::nowhere(format!(
                "the call `{}` can't be made in this run, by its {argument}: {why}",
                calling.repr()
            )))
        };
        for (k, value) in calling.positional.iter().enumerate() {
            let value = value.value(eval);
            positional.push(value.map_err(|why| refused(format!("argument {}", k + 1), why))?);
        }
        for (name, value) in &calling.named {
            let value = value.value(eval);
            named.push((
                name,
                value.map_err(|why| refused(format!("`{name}`"), why))?,
            ));
        }
    }
    let returned = eval.eval_function(function, &positional, &named)?;
    if let Some(handler) = on_return {
        return handler(host, returned).map_err(|diag| host.refuse(diag));
    }
    if !returned.is_none() {
        let call = match entry.arguments {
            None => format!("{}()", entry.function),
            Some(calling) => calling.repr(),
        };
        let what = match entry.arguments {
            None => "the script's program returns None",
            Some(_) => "a function that the host calls returns None",
        };
        return Err(host.refuse(Diagnostic::nowhere(format!(
            "`{call}` returns {}: {what}, as the host reads what its words recorded, not what it \
             returns",
            described(returned)
        ))));
    }
    Ok(())
}

/// Evaluates `script` as [`evaluate`] does, then calls its global `entry`,
/// where one is given, as [`evaluate_calling`] does.
fn run<'a>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    entry: Option<Entry>,
    max_steps: u64,
) -> (Result<(), Diagnostic>, u64) {
    type NoHandler<'a> = fn(&Host<'a>, Value<'_>) -> Result<(), Diagnostic>;
    run_with_return::<NoHandler<'a>>(script, host_words, state, entry, max_steps, None)
}

fn run_with_return<'a, F>(
    script: &'a Script,
    host_words: fn(&mut GlobalsBuilder),
    state: &'a dyn AnyLifetime<'a>,
    entry: Option<Entry>,
    max_steps: u64,
    on_return: Option<F>,
) -> (Result<(), Diagnostic>, u64)
where
    F: for<'v> FnOnce(&Host<'a>, Value<'v>) -> Result<(), Diagnostic>,
{
    let ast = match AstModule::parse(&script.path, script.text.clone(), &dialect()) {
        Ok(ast) => ast,
        Err(error) => return (Err(crate_error(&error)), 0),
    };
    let mut found = Vec::new();
    bindings(ast.statement(), true, &mut found);
    if let Some(entry) = entry
        && let Err(refused) = program_form(&script.text, &found, entry)
    {
        return (Err(refused), 0);
    }
    let bound: HashSet<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    let defined = defined_in(&script.text, &found);
    let globals = builder(host_words).with(operators).build();
    let ast = checked(ast);
    // The words that the program alone may call, which the script doesn't
    // bind itself, where it has a program.
    let program_words: Vec<(&str, ProgramWord)> = match entry {
        None => Vec::new(),
        Some(_) => (globals.iter())
            .filter(|(name, _)| !bound.contains(name))
            .filter_map(|(name, value)| Some((name, ProgramWord::of(value)?)))
            .collect(),
    };
    let own: Vec<String> = match entry {
        None => Vec::new(),
        Some(_) => defined.iter().map(|d| d.name.clone()).collect(),
    };
    let host = Host::new(script, state, defined, globals.clone());
    let (outcome, steps) = Module::with_temp_heap(|module| {
        for (name, word) in &program_words {
            module.set(name, module.heap().alloc(word.clone()));
        }
        let mut eval = Evaluator::new(&module);
        eval.extra = Some(&host);
        eval.set_max_callstack_size(STACK_SIZE)
            .expect("a new evaluator's stack size is unset");
        eval.set_max_tick_count(max_steps)
            .expect("a new evaluator's tick count is unset");
        let mut outcome = eval.eval_module(ast, &globals).map(|_| ());
        if let (Ok(()), Some(_)) = (&outcome, entry) {
            outcome = own_functions(&mut eval, &globals, &own);
        }
        if let (Ok(()), Some(entry)) = (&outcome, entry) {
            for (name, word) in &program_words {
                module.set(name, word.word());
            }
            outcome = call_entry(&mut eval, &globals, &host, entry, on_return);
        }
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
