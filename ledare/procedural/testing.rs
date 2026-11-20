//! What the crate's tests share: the parameters of fixtures/*.txtpb, and a
//! run of a script with a word of the tests' own, `note`, which records the
//! repr of each value that it is given in the host's state.

use std::cell::RefCell;
use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use starlark::any::ProvidesStaticType;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::none::NoneType;

use crate::{
    Call, Host, Keywords, MAX_STEPS, Script, bool_of, evaluate, known_keywords, str_of, strs,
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
/// strs as `bool_of` and `strs` read them.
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
}

/// What `text` gives with `parameters` and at most `max_steps` steps: what
/// it noted, a line each, or its error rendered at its place; and the
/// steps that it took.
pub(crate) fn run(text: &str, parameters: DynamicMessage, max_steps: u64) -> (String, u64) {
    let script = Script::new(NAME, text.to_string(), parameters);
    let notes = Notes::default();
    let (outcome, steps) = evaluate(&script, test_words, &notes, max_steps);
    let shown = match outcome {
        Ok(()) => notes
            .0
            .into_inner()
            .iter()
            .map(|note| format!("{note}\n"))
            .collect(),
        Err(diagnostic) => diagnostic.render(NAME, text),
    };
    (shown, steps)
}

/// What `text` gives with the tests' parameters.
pub(crate) fn outcome(text: &str) -> String {
    run(text, parameters(), MAX_STEPS).0
}

/// The first line of what `text` gives: an error's place and message.
pub(crate) fn error(text: &str) -> String {
    outcome(text).lines().next().unwrap_or_default().to_string()
}
