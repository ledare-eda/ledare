// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! References to a circuit's objects as a script's values, `net("tail")`
//! (proposals/explicit_references.md): the value, what a host's words of the
//! kinds make it by and its other words read it by, and the comparisons that
//! refuse a reference beside a string.
//!
//! A host gives the words of the kinds that its scripts take, each a
//! function of the host's own that calls [`reference_word`], and resolves
//! what they name where another word takes them.
//!
//! **A comparison of a reference with a string is an error.** Starlark
//! compares values of different types as unequal, so `contact.net in
//! ["vdd"]` would be False of every net, and a script would take the wrong
//! branch without a word. The crate asks a string whether it equals another
//! value, which the other value has no say in, so the run replaces the
//! script's `==`, `!=`, `in` and `not in` by functions of this module
//! ([`checked`]), each of which refuses the pair and otherwise does what the
//! operator does. A crate patched to ask the other value too was rejected: a
//! patch's label in the crates' lockfile breaks a project that uses Ledare as
//! a module (MODULE.bazel, `arborium_crates`), and a dict's lookup, which
//! can't fail, would still miss.

use std::collections::HashMap;
use std::fmt;
use std::hash::Hash;

use allocative::Allocative;
use reference_kinds::{Given, Kind, Reach, Reference, Wanted};
use starlark::collections::StarlarkHasher;
use starlark::environment::GlobalsBuilder;
use starlark::eval::Evaluator;
use starlark::starlark_module;
use starlark::starlark_simple_value;
use starlark::syntax::AstModule;
use starlark::values::dict::DictRef;
use starlark::values::list::ListRef;
use starlark::values::tuple::TupleRef;
use starlark::values::{
    Heap, NoSerialize, ProvidesStaticType, StarlarkPagablePanic, StarlarkValue, Value,
    starlark_value,
};

use crate::words::{Call, described, no_keywords};

/// A reference as a script's value: equal to another of its kind and
/// spelling, hashed so, and shown as its author writes it. Its `name` is the
/// spelling, a str.
#[derive(
    Debug, PartialEq, Eq, ProvidesStaticType, NoSerialize, StarlarkPagablePanic, Allocative,
)]
#[allocative(skip)]
pub struct ReferenceValue(
    /// The reference, of its kind's form.
    pub Reference,
);

starlark_simple_value!(ReferenceValue);

impl fmt::Display for ReferenceValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[starlark_value(type = "reference")]
impl<'v> StarlarkValue<'v> for ReferenceValue {
    fn equals(&self, other: Value<'v>) -> starlark::Result<bool> {
        Ok(ReferenceValue::from_value(other) == Some(self))
    }

    fn write_hash(&self, hasher: &mut StarlarkHasher) -> starlark::Result<()> {
        // With its kind, so that a net and a pin of one spelling are two
        // keys, and neither is the string's.
        self.0.hash(hasher);
        Ok(())
    }

    fn get_attr(&self, attribute: &str, heap: Heap<'v>) -> Option<Value<'v>> {
        (attribute == "name").then(|| heap.alloc(self.0.name.as_str()))
    }

    fn has_attr(&self, attribute: &str, _heap: Heap<'v>) -> bool {
        attribute == "name"
    }

    fn dir_attr(&self) -> Vec<String> {
        vec!["name".to_string()]
    }
}

/// The reference that a call of `kind`'s word gives: `name`, a str of the
/// kind's form, which may reach as far as `reach`, and no keyword. A host's
/// word of the kind is this alone.
pub fn reference_word<'v>(
    eval: &mut Evaluator<'v, '_, '_>,
    kind: Kind,
    reach: Reach,
    name: Value<'v>,
    kwargs: DictRef<'v>,
) -> starlark::Result<Value<'v>> {
    let call = Call::new(eval);
    let word = kind.word();
    no_keywords(&call, word, kwargs)?;
    let Some(spelling) = name.unpack_str() else {
        let hint = match ReferenceValue::from_value(name) {
            Some(given) if given.0.kind == kind => ", which needs no word around it",
            _ => "",
        };
        return Err(call.fail(format!(
            "`{word}` takes a name, a str, and is given {}{hint}",
            described(name)
        )));
    };
    kind.check(spelling, reach).map_err(|why| call.fail(why))?;
    Ok(eval.heap().alloc(ReferenceValue(Reference {
        kind,
        name: spelling.to_string(),
    })))
}

/// `value`, an argument that `wanted` describes, as the reference that it
/// is, or the call's failure that says what to write.
pub fn reference_of<'v>(
    call: &Call,
    value: Value<'v>,
    wanted: Wanted,
) -> starlark::Result<&'v Reference> {
    if let Some(ReferenceValue(reference)) = ReferenceValue::from_value(value) {
        wanted.check(reference).map_err(|why| call.fail(why))?;
        return Ok(reference);
    }
    let other = described(value);
    Err(call.fail(wanted.refusal(match value.unpack_str() {
        Some(name) => Given::Str(name),
        None => Given::Other(&other),
    })))
}

/// `value`, an argument that `wanted` describes each member of, as a list
/// of references, or the call's failure that says what to write.
pub fn references_of<'v>(
    call: &Call,
    value: Value<'v>,
    wanted: Wanted,
) -> starlark::Result<Vec<&'v Reference>> {
    let Some(list) = ListRef::from_value(value) else {
        let [kind, ..] = wanted.kinds else {
            unreachable!("an argument takes a kind")
        };
        return Err(call.fail(format!(
            "{} takes a list of {}, not {}",
            wanted.what,
            kind.plural(),
            described(value)
        )));
    };
    (list.content().iter())
        .map(|item| reference_of(call, *item, wanted))
        .collect()
}

/// The operators that [`checked`] replaces, each with the function of
/// [`functions`] that does it.
const OPERATORS: [(&str, &str); 4] = [
    ("==", "equal"),
    ("!=", "unequal"),
    ("in", "contained"),
    ("not in", "absent"),
];

/// The global that does `operator`, `operator ==`: no name that a script can
/// write or bind, nor one so near to a name that a script may misspell that
/// Starlark would suggest it, as it would `in` for `inp`.
fn global(operator: &str) -> String {
    format!("operator {operator}")
}

/// `ast` with each `==`, `!=`, `in` and `not in` made a call of the global of
/// the operator ([`global`]), which [`operators`] gives.
pub(crate) fn checked(mut ast: AstModule) -> AstModule {
    let names: HashMap<String, String> = OPERATORS
        .iter()
        .map(|(operator, _)| ((*operator).to_string(), global(operator)))
        .collect();
    ast.replace_binary_operators(&names);
    ast
}

/// Gives `builder` the function of each operator that [`checked`] replaces,
/// as its global.
pub(crate) fn operators(builder: &mut GlobalsBuilder) {
    let own = GlobalsBuilder::new().with(functions).build();
    builder.frozen_heap().add_reference(own.heap());
    for (operator, function) in OPERATORS {
        let (_, function) = (own.iter())
            .find(|(name, _)| *name == function)
            .expect("an operator has its function");
        builder.set(&global(operator), function);
    }
}

/// How deep in lists and tuples a comparison looks for a reference beside a
/// string.
const DEPTH: usize = 8;

/// A reference and a string that a comparison would hold against each
/// other, in `left` and `right` themselves or in the lists and tuples that
/// they are, member by member, `depth` lists deep at most, as a list may hold
/// itself. A list deeper than that is the operator's to compare.
fn mixed<'v>(left: Value<'v>, right: Value<'v>, depth: usize) -> Option<(&'v Reference, &'v str)> {
    fn pair<'v>(reference: Value<'v>, text: Value<'v>) -> Option<(&'v Reference, &'v str)> {
        Some((
            &ReferenceValue::from_value(reference)?.0,
            text.unpack_str()?,
        ))
    }
    pair(left, right).or_else(|| pair(right, left)).or_else(|| {
        // A value equals itself, whatever it holds.
        if depth == 0 || left.ptr_eq(right) {
            return None;
        }
        let (left, right) = match (ListRef::from_value(left), ListRef::from_value(right)) {
            (Some(left), Some(right)) => (left.content(), right.content()),
            _ => (
                TupleRef::from_value(left)?.content(),
                TupleRef::from_value(right)?.content(),
            ),
        };
        // Lists of different lengths are unequal whatever they hold.
        (left.len() == right.len())
            .then(|| {
                left.iter()
                    .zip(right)
                    .find_map(|(l, r)| mixed(*l, *r, depth - 1))
            })
            .flatten()
    })
}

/// The failure of the comparison that `eval` makes, of `reference` with
/// `text`.
fn never_equal(eval: &Evaluator, (reference, text): (&Reference, &str)) -> starlark::Error {
    let Reference { kind, .. } = reference;
    Call::new(eval).fail(format!(
        "`{reference}` is {}, which no str equals: compare it with a reference, `{}`, or its \
         `.name` with the str",
        kind.described(),
        kind.written(text)
    ))
}

fn equals<'v>(
    eval: &Evaluator<'v, '_, '_>,
    left: Value<'v>,
    right: Value<'v>,
) -> starlark::Result<bool> {
    match mixed(left, right, DEPTH) {
        Some(pair) => Err(never_equal(eval, pair)),
        None => left.equals(right),
    }
}

/// `item in container`, refused where `container` is a list, a tuple or a
/// dict that holds, as a member or a key, what `item` may not be compared
/// with: whether or not another of its members is `item`.
fn contains<'v>(
    eval: &Evaluator<'v, '_, '_>,
    item: Value<'v>,
    container: Value<'v>,
) -> starlark::Result<bool> {
    let found = if let Some(list) = ListRef::from_value(container) {
        list.content()
            .iter()
            .find_map(|other| mixed(item, *other, DEPTH))
    } else if let Some(tuple) = TupleRef::from_value(container) {
        (tuple.content().iter()).find_map(|other| mixed(item, *other, DEPTH))
    } else if let Some(dict) = DictRef::from_value(container) {
        dict.keys().find_map(|other| mixed(item, other, DEPTH))
    } else {
        None
    };
    match found {
        Some(pair) => Err(never_equal(eval, pair)),
        None => container.is_in(item),
    }
}

/// What the operators do, by the names of [`OPERATORS`].
#[starlark_module]
fn functions(builder: &mut GlobalsBuilder) {
    fn equal<'v>(
        #[starlark(require = pos)] left: Value<'v>,
        #[starlark(require = pos)] right: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<bool> {
        equals(eval, left, right)
    }

    fn unequal<'v>(
        #[starlark(require = pos)] left: Value<'v>,
        #[starlark(require = pos)] right: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<bool> {
        Ok(!equals(eval, left, right)?)
    }

    fn contained<'v>(
        #[starlark(require = pos)] item: Value<'v>,
        #[starlark(require = pos)] container: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<bool> {
        contains(eval, item, container)
    }

    fn absent<'v>(
        #[starlark(require = pos)] item: Value<'v>,
        #[starlark(require = pos)] container: Value<'v>,
        eval: &mut Evaluator<'v, '_, '_>,
    ) -> starlark::Result<bool> {
        Ok(!contains(eval, item, container)?)
    }
}

#[cfg(test)]
#[path = "references_tests.rs"]
mod tests;
