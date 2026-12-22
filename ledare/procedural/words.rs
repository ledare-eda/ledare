// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The words that every host gives, `p` and `value_in`, as
//! `#[starlark_module]` functions, and what a host's words share to read
//! their calls: the call and its place, and the refusals of an argument in
//! the host's words (proposals/done/procedural_schematics.md, "The words").
//! A word takes what it takes by position by position alone and the rest by
//! keyword alone, as its `**kwargs`, which every word takes, one that takes
//! no keyword too; and each argument as a `Value` whose type it checks
//! itself. So every refusal of an argument, an unknown keyword's included,
//! is in the host's words, and the crate words a call's arity alone.

use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::values::Value;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;

use crate::place::{Place, line_and_column};
use crate::references::ReferenceValue;
use crate::run::Host;
use crate::values::{MessageValue, QuantityValue};

/// A word's call: the host, and where the call stands.
pub struct Call<'h, 'e> {
    /// The run's host.
    pub host: &'h Host<'e>,
    /// Where the call stands.
    pub place: Place,
}

impl<'h, 'e> Call<'h, 'e> {
    /// The call that `eval` is making, of the word that runs.
    pub fn new(eval: &Evaluator<'_, 'h, 'e>) -> Call<'h, 'e> {
        Call {
            host: Host::of(eval),
            place: Place::of_call(&eval.call_stack()),
        }
    }

    /// Fails the call with `message`.
    pub fn fail(&self, message: impl Into<String>) -> starlark::Error {
        self.host.fail(&self.place, message)
    }

    /// The line, from 1, of `place`.
    pub fn line(&self, place: &Place) -> u32 {
        line_and_column(self.host.text(), place.call.start).0
    }
}

/// `items` as a reader reads a list of them: "`a`", "`a` and `b`", "`a`,
/// `b` and `c`".
pub fn listed<S: AsRef<str>>(items: &[S]) -> String {
    let quoted: Vec<String> = items
        .iter()
        .map(|item| format!("`{}`", item.as_ref()))
        .collect();
    match quoted.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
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

/// Of `names`, the one nearest `name` that isn't it, as a refusal names it:
/// the fewest single-character edits from it, the first by name of those,
/// where it is two edits or fewer. The schematic's host names a net so, the
/// layout's a row or a rows' pin.
pub fn nearest<'a>(name: &str, names: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    names
        .filter(|other| *other != name)
        .map(|other| (edits(name, other), other))
        .filter(|(distance, _)| *distance <= 2)
        .min()
        .map(|(_, other)| other)
}

/// `value` as an error names it: None, a reference by its kind, `a net`, or
/// its type with its article, `a str`, `an int`.
pub fn described(value: Value) -> String {
    if value.is_none() {
        return "None".to_string();
    }
    if let Some(ReferenceValue(reference)) = ReferenceValue::from_value(value) {
        return reference.kind.described().to_string();
    }
    let kind = match value.get_type() {
        "string" => "str",
        other => other,
    };
    let article = if kind.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    };
    format!("{article} {kind}")
}

/// `value`, the argument `argument`, as a str, or the call's failure that
/// says it is `wanted`.
pub fn str_of<'v>(
    call: &Call,
    argument: &str,
    value: Value<'v>,
    wanted: &str,
) -> starlark::Result<&'v str> {
    value
        .unpack_str()
        .ok_or_else(|| call.fail(format!("`{argument}` is {}: {wanted}", described(value))))
}

/// `value`, the argument `argument`, as a bool, or the call's failure that
/// says it is True or False.
pub fn bool_of(call: &Call, argument: &str, value: Value) -> starlark::Result<bool> {
    value.unpack_bool().ok_or_else(|| {
        call.fail(format!(
            "`{argument}` is {}: True or False",
            described(value)
        ))
    })
}

/// `value`, the argument `argument`, as a list of strs, or the call's
/// failure that says it is `wanted`: where it is no list, or holds what is
/// no str.
pub fn strs(
    call: &Call,
    argument: &str,
    value: Value,
    wanted: &str,
) -> starlark::Result<Vec<String>> {
    let Some(list) = ListRef::from_value(value) else {
        return Err(call.fail(format!("`{argument}` is {}: {wanted}", described(value))));
    };
    list.content()
        .iter()
        .map(|item| {
            item.unpack_str().map(str::to_string).ok_or_else(|| {
                call.fail(format!("`{argument}` holds {}: {wanted}", described(*item)))
            })
        })
        .collect()
}

/// A call's keywords, in the order of the call.
pub struct Keywords<'v> {
    given: Vec<(String, Value<'v>)>,
}

impl<'v> Keywords<'v> {
    /// The keywords of a word's `**kwargs`.
    pub fn new(kwargs: DictRef<'v>) -> Keywords<'v> {
        Keywords {
            given: kwargs
                .iter()
                .map(|(key, value)| (key.unpack_str().unwrap_or_default().to_string(), value))
                .collect(),
        }
    }

    /// The first keyword that isn't `known`.
    pub fn unknown(&self, known: &[&str]) -> Option<&str> {
        self.given
            .iter()
            .map(|(key, _)| key.as_str())
            .find(|key| !known.contains(key))
    }

    /// The value of `keyword`, if the call gives it.
    pub fn get(&self, keyword: &str) -> Option<Value<'v>> {
        self.given
            .iter()
            .find(|(key, _)| key == keyword)
            .map(|(_, value)| *value)
    }

    /// The value of `keyword`, unless it is absent or None.
    pub fn given(&self, keyword: &str) -> Option<Value<'v>> {
        self.get(keyword).filter(|value| !value.is_none())
    }
}

/// Refuses a keyword of a call of `word` that isn't `known`: "`p` takes no
/// `x`: it takes no keywords", "its keyword is `why`", or "its keywords
/// are `edge` and `no_connect`".
pub fn known_keywords(
    call: &Call,
    word: &str,
    keywords: &Keywords,
    known: &[&str],
) -> starlark::Result<()> {
    match keywords.unknown(known) {
        Some(unknown) => {
            let which = match known {
                [] => "it takes no keywords".to_string(),
                [one] => format!("its keyword is `{one}`"),
                _ => format!("its keywords are {}", listed(known)),
            };
            Err(call.fail(format!("`{word}` takes no `{unknown}`: {which}")))
        }
        None => Ok(()),
    }
}

/// Refuses the keywords of a call of `word`, which takes none.
pub fn no_keywords(call: &Call, word: &str, kwargs: DictRef) -> starlark::Result<()> {
    known_keywords(call, word, &Keywords::new(kwargs), &[])
}

/// The words that every host gives: `p`, the block's parameters, and
/// `value_in`, a quantity of them in a unit.
#[starlark_module]
pub(crate) fn words(builder: &mut GlobalsBuilder) {
    /// The block's parameters message.
    fn p<'v>(
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "p", kwargs)?;
        let reading = call.host.parameters(&call.place)?;
        Ok(eval.heap().alloc(MessageValue(reading)))
    }

    /// A quantity of `p()` in `unit`, as a float.
    fn value_in<'v>(
        #[starlark(require = pos)] quantity: Value<'v>,
        #[starlark(require = pos)] unit: Value<'v>,
        #[starlark(kwargs)] kwargs: DictRef<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<Value<'v>> {
        let call = Call::new(eval);
        no_keywords(&call, "value_in", kwargs)?;
        let Some(reading) = QuantityValue::from_value(quantity) else {
            return Err(call.fail(format!(
                "`quantity` is {}: a quantity, as `p()` reads a `ledare.Quantity`",
                described(quantity)
            )));
        };
        let unit = str_of(&call, "unit", unit, "a unit, a str")?;
        let quantity = quantity_rust_proto::ledare::Quantity {
            value: reading.0.value,
            unit: reading.0.unit.clone(),
            ..Default::default()
        };
        let value = quantity::value_in(&quantity, unit)
            .map_err(|error| call.fail(format!("`value_in`: {error}")))?;
        Ok(eval.heap().alloc(value))
    }
}

#[cfg(test)]
#[path = "words_tests.rs"]
mod tests;
