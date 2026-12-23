// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the crate's tests share: the parameters of fixtures/*.txtpb, and a
//! run of a script with a word of the tests' own, `note`, which records the
//! repr of each value that it is given in the host's state, and with one
//! that the script's program alone may call, `mark`.

use std::cell::RefCell;
use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use reference_kinds::{Kind, Reach, Wanted};
use starlark::any::ProvidesStaticType;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::none::NoneType;

use crate::{
    Call, Diagnostic, Function, Host, Keywords, MAX_STEPS, Script, bool_of, evaluate,
    evaluate_calling, function_of, known_keywords, program_words, reference_word, references_of,
    str_of, strs,
};

/// The name that the tests' scripts are given.
pub(crate) const NAME: &str = "test.star";

/// The bytes of the runfile that the environment variable `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).unwrap_or_else(|_| panic!("{variable} is set"));
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is in the runfiles"));
    std::fs::read(file).expect("a runfile")
}

/// The parameters that the environment variable `variable` names:
/// `PARAMETERS`, fixtures/parameters.txtpb, or `UNREADABLE`,
/// fixtures/unreadable.txtpb.
pub(crate) fn parameters_of(variable: &str) -> DynamicMessage {
    let pool = DescriptorPool::decode(&runfile("PROCEDURAL_HOST_TEST_DESCRIPTORS"))
        .expect("a descriptor set");
    let mut message = DynamicMessage::new_by_name(
        Arc::new(pool),
        "ledare.procedural_host_test.HostTestParameters",
    )
    .expect("the tests' message");
    message
        .merge(&runfile(variable))
        .expect("the tests' parameters");
    message
}

/// The tests' parameters, fixtures/parameters.txtpb.
pub(crate) fn parameters() -> DynamicMessage {
    parameters_of("PARAMETERS")
}

/// The tests' host's state: what `note` recorded.
#[derive(Default, ProvidesStaticType)]
pub(crate) struct Notes(pub RefCell<Vec<String>>);

/// The tests' host's words: `note(value)`, which records `value`'s repr;
/// `takes(known, **kwargs)`, which refuses each keyword but those of the
/// list of strs `known`, as a word of a host's refuses them; and
/// `truth(value)` and `names(value)`, which record a bool and a list of
/// strs as `bool_of` and `strs` read them; `net` and `pin`, two kinds'
/// words, and `wired(nets)`, which records a list of nets; `top_level()`, whether the
/// script's top level runs ([`Host::at_top_level`]); and `what(value)`,
/// which records what `value` is as a function ([`function_of`]).
#[starlark_module]
pub(crate) fn test_words(builder: &mut GlobalsBuilder) {
    fn takes<'v>(
        #[starlark(require = pos)] known: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        let known: Vec<&str> = ListRef::from_value(known)
            .expect("a list")
            .content()
            .iter()
            .map(|item| str_of(&call, "known", *item, "a keyword, a str"))
            .collect::<starlark::Result<_>>()?;
        known_keywords(&call, "takes", &Keywords::new(kwargs), &known)?;
        Ok(NoneType)
    }

    fn note<'v>(
        #[starlark(require = pos)] value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let notes = Host::of(eval).state::<Notes>();
        notes.0.borrow_mut().push(value.to_repr());
        Ok(NoneType)
    }

    fn truth<'v>(
        #[starlark(require = pos)] value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        let truth = bool_of(&call, "value", value)?;
        Host::of(eval)
            .state::<Notes>()
            .0
            .borrow_mut()
            .push(truth.to_string());
        Ok(NoneType)
    }

    fn names<'v>(
        #[starlark(require = pos)] value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        let names = strs(&call, "value", value, "a list of names, each a str")?;
        Host::of(eval)
            .state::<Notes>()
            .0
            .borrow_mut()
            .push(names.join(" "));
        Ok(NoneType)
    }

    /// The kinds' words that the tests' scripts write references by.
    fn net<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::Net, Reach::Local, name, kwargs)
    }

    fn term<'v>(
        #[starlark(require = pos)] name: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        reference_word(eval, Kind::Terminal, Reach::Local, name, kwargs)
    }

    /// Records the names of a list of nets.
    fn wired<'v>(
        #[starlark(require = pos)] nets: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let call = Call::new(eval);
        let wanted = Wanted {
            what: "`nets`",
            kinds: &[Kind::Net],
            reach: Reach::Local,
        };
        let names: Vec<&str> = references_of(&call, nets, wanted)?
            .iter()
            .map(|net| net.name.as_str())
            .collect();
        let notes = Host::of(eval).state::<Notes>();
        notes.0.borrow_mut().push(names.join(" "));
        Ok(NoneType)
    }

    fn top_level(eval: &mut Evaluator<'_, '_, '_>) -> starlark::Result<bool> {
        Ok(Host::of(eval).at_top_level())
    }

    /// Records what `value` is as a function ([`function_of`]): `own` and
    /// its name, where its name stands and its parameters, `word` and its
    /// name, `lambda`, `other` and its name, or `none`.
    fn what<'v>(
        #[starlark(require = pos)] value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let what = match function_of(eval, value) {
            Function::Own(defined) => format!(
                "own {} at {:?} of {:?}",
                defined.name, defined.at.call, defined.parameters
            ),
            Function::Word(name) => format!("word {name}"),
            Function::Lambda => "lambda".to_string(),
            Function::Other(name) => format!("other {name}"),
            Function::None => "none".to_string(),
        };
        Host::of(eval).state::<Notes>().0.borrow_mut().push(what);
        Ok(NoneType)
    }
}

/// The tests' word that the script's program alone may call: `mark(value)`,
/// which records "mark" and `value`'s repr.
#[starlark_module]
fn marking_words(builder: &mut GlobalsBuilder) {
    fn mark<'v>(
        #[starlark(require = pos)] value: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<NoneType> {
        let notes = Host::of(eval).state::<Notes>();
        notes
            .0
            .borrow_mut()
            .push(format!("mark {}", value.to_repr()));
        Ok(NoneType)
    }
}

/// The tests' words of a script whose program the host calls: `test_words`,
/// and `mark`, which the program alone may call ([`program_words`]).
fn program_test_words(builder: &mut GlobalsBuilder) {
    test_words(builder);
    program_words(builder, marking_words, |word| {
        format!("`{word}` is called at the top level")
    });
}

/// What `notes` noted, a line each, or else `outcome`'s error rendered at
/// its place in `text`.
fn shown(text: &str, notes: Notes, outcome: Result<(), Diagnostic>) -> String {
    match outcome {
        Ok(()) => notes
            .0
            .into_inner()
            .iter()
            .map(|note| format!("{note}\n"))
            .collect(),
        Err(diagnostic) => diagnostic.render(NAME, text),
    }
}

/// What `text` gives with `parameters` and at most `max_steps` steps: what
/// it noted, a line each, or its error rendered at its place; and the
/// steps that it took.
pub(crate) fn run(text: &str, parameters: DynamicMessage, max_steps: u64) -> (String, u64) {
    let script = Script::new(NAME, text.to_string(), parameters);
    let notes = Notes::default();
    let (outcome, steps) = evaluate(&script, test_words, &notes, max_steps);
    (shown(text, notes, outcome), steps)
}

/// What `text` gives with the tests' parameters and at most `max_steps`
/// steps once its top level has run and its function `entry` has been
/// called ([`evaluate_calling`]), `mark` its program's alone; and the steps
/// that it took.
pub(crate) fn call(text: &str, entry: &str, max_steps: u64) -> (String, u64) {
    let script = Script::new(NAME, text.to_string(), parameters());
    let notes = Notes::default();
    let (outcome, steps) = evaluate_calling(&script, program_test_words, &notes, entry, max_steps);
    (shown(text, notes, outcome), steps)
}

/// What `text` gives with the tests' parameters once its top level has
/// run and the function of `calling` has been called with its arguments
/// ([`evaluate_call`]), `mark` its program's alone.
///
/// [`evaluate_call`]: crate::evaluate_call
pub(crate) fn called_with(text: &str, calling: &crate::Calling) -> String {
    let script = Script::new(NAME, text.to_string(), parameters());
    let notes = Notes::default();
    let (outcome, _) =
        crate::evaluate_call(&script, program_test_words, &notes, calling, MAX_STEPS);
    shown(text, notes, outcome)
}

/// What `text` gives with the tests' parameters once its top level has
/// run and its function `entry` has been called.
pub(crate) fn called(text: &str, entry: &str) -> String {
    call(text, entry, MAX_STEPS).0
}

/// What `text` gives with the tests' parameters.
pub(crate) fn outcome(text: &str) -> String {
    run(text, parameters(), MAX_STEPS).0
}

/// The first line of what `text` gives: an error's place and message.
pub(crate) fn error(text: &str) -> String {
    outcome(text).lines().next().unwrap_or_default().to_string()
}
