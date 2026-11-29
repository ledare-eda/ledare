// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that a script's program alone may call, which a host calls
//! once the script's top level has run (`evaluate_calling`): each refused
//! at the top level at its call, before its arguments bind, so that the
//! refusal, not an argument's, is what a call there reports. While the top
//! level runs, the run binds each, as the module's own name, to its
//! `ProgramWord`, which refuses it; once it has run, to the word itself,
//! which the program calls in its call's own frame, as any word, so that
//! the depth of the script's calls that name a word is bounded as without
//! them. A value that the top level took of a word (`r = row`, a default
//! argument, a comprehension there) keeps the guard, which in the program
//! forwards to the word two frames deeper, so a chain of calls meets the
//! bound two calls sooner, and which isn't equal to the word. The names
//! stay the module's after the rebinding (`Module::names`): a lookup of
//! the script's own functions, as of a subcell's, tells them from the
//! host's words by the binding's source or the callable's kind, not by the
//! name alone.

use std::fmt;

use allocative::Allocative;
use starlark::any::ProvidesStaticType;
use starlark::environment::GlobalsBuilder;
use starlark::eval::{Arguments, Evaluator};
use starlark::starlark_simple_value;
use starlark::values::{FrozenValue, NoSerialize, StarlarkValue, Value, ValueLike, starlark_value};

use crate::run::Host;
use crate::words::Call;

/// A word that the script's program alone may call: `function`, the word
/// itself, under its name `word`, and the words that refuse it at the top
/// level, of its name.
#[derive(Clone, Debug, ProvidesStaticType, NoSerialize, Allocative)]
pub(crate) struct ProgramWord {
    word: String,
    #[allocative(skip)]
    function: FrozenValue,
    #[allocative(skip)]
    refusal: fn(&str) -> String,
}

impl fmt::Display for ProgramWord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.function)
    }
}

starlark_simple_value!(ProgramWord);

impl ProgramWord {
    /// The word that the program alone may call that `value` is, if it is
    /// one.
    pub(crate) fn of(value: FrozenValue) -> Option<ProgramWord> {
        value.to_value().downcast_ref::<ProgramWord>().cloned()
    }

    /// The word itself.
    pub(crate) fn word<'v>(&self) -> Value<'v> {
        self.function.to_value()
    }

    /// The word's name.
    pub(crate) fn name(&self) -> &str {
        &self.word
    }
}

#[starlark_value(type = "function")]
impl<'v> StarlarkValue<'v> for ProgramWord {
    /// Refuses the call where the top level runs, at the call, before its
    /// arguments bind; else, where the program calls a value that the top
    /// level took of the name (`r = row`), calls the word with them, which
    /// binds and refuses them as it would, the call's place and callers the
    /// same, as the word's own call stands at no place of the script's,
    /// though in two frames more.
    fn invoke(
        &self,
        _me: Value<'v>,
        args: &Arguments<'v, '_>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        if Host::of(eval).at_top_level() {
            let call = Call::new(eval);
            return Err(call.fail((self.refusal)(&self.word)));
        }
        let positional: Vec<Value<'v>> = args.positions(eval.heap())?.collect();
        let named = args.names_map()?;
        let named: Vec<(&str, Value<'v>)> = named
            .iter()
            .map(|(name, value)| (name.as_str(), *value))
            .collect();
        eval.eval_function(self.function.to_value(), &positional, &named)
    }
}

/// Gives `builder` each of `words`' words as one that the script's program
/// alone may call ([`crate::evaluate_calling`]): at the script's top level,
/// its call is refused in the words that `refusal` gives of its name,
/// before its arguments bind, at its place; in the program, or in a
/// function that it calls, it is called as itself, in its call's frame.
pub fn program_words(
    builder: &mut GlobalsBuilder,
    words: fn(&mut GlobalsBuilder),
    refusal: fn(&str) -> String,
) {
    let own = GlobalsBuilder::new().with(words).build();
    builder.frozen_heap().add_reference(own.heap());
    for (word, function) in own.iter() {
        builder.set(
            word,
            ProgramWord {
                word: word.to_string(),
                function,
                refusal,
            },
        );
    }
}

#[cfg(test)]
#[path = "program_tests.rs"]
mod tests;
