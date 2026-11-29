// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The types of formula positions: what a position takes, and what a formula
//! there evaluates to. The crate has those of every format, `Bool`, `Int` and
//! `Pins`, and the compound `List<T>`, `BoolOr<T>` and `T?`; a format states
//! the string types of its own signatures with [`formula_type!`].

use std::marker::PhantomData;

use crate::evaluate::{EdgePin, Value};
use crate::typing::Expect;

/// A formula type: what a position of it takes, and what a formula of it
/// evaluates to.
pub trait FormulaType {
    /// A value of the type in a variant: `i64` for an `Int`, `String`
    /// for a string type, `Option<_>` for a `T?`.
    type Value;
    /// Adds what the type takes to `expect`.
    fn expect(expect: &mut Expect);
    /// The type's name, as the signatures write it.
    fn name() -> String;
    /// `value` as a value of the type, if it is one.
    fn value(value: &Value) -> Option<Self::Value>;
}

/// What a position of type `T` takes.
pub fn expect<T: FormulaType>() -> Expect {
    let mut expect = Expect::default();
    T::expect(&mut expect);
    expect
}

/// The name of `T`.
pub fn name<T: FormulaType>() -> String {
    T::name()
}

/// Declares a formula type `$name`, named so: a position of it takes what
/// `|$e| $body` adds to an [`Expect`], and a value of it is `$value`, which
/// `|$v| $read` reads from a [`Value`](crate::Value).
#[macro_export]
macro_rules! formula_type {
    ($(#[$doc:meta])* $name:ident, $value:ty, |$v:ident| $read:expr, |$e:ident| $body:expr) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name {}
        impl $crate::types::FormulaType for $name {
            type Value = $value;
            fn expect($e: &mut $crate::Expect) {
                $body;
            }
            fn name() -> String {
                stringify!($name).to_string()
            }
            fn value($v: &$crate::Value) -> Option<$value> {
                $read
            }
        }
    };
}

formula_type!(
    /// `True` or `False`.
    Bool, bool, |v| match v { Value::Bool(b) => Some(*b), _ => None }, |e| e.bool = true);
formula_type!(
    /// An integer: a length in nm, or a count.
    Int, i64, |v| match v { Value::Int(i) => Some(*i), _ => None }, |e| e.int = true);
formula_type!(
    /// The parameters' pin placements, a `repeated ledare.EdgePin` field.
    Pins, Vec<EdgePin>, |v| match v { Value::Pins(pins) => Some(pins.clone()), _ => None }, |e| e.pins = true);

/// A list of a string type `T`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List<T>(PhantomData<fn() -> T>);

impl<T: FormulaType> FormulaType for List<T> {
    type Value = Vec<String>;
    fn expect(e: &mut Expect) {
        let mut item = Expect::default();
        T::expect(&mut item);
        e.list = item.str;
    }
    fn name() -> String {
        format!("List[{}]", T::name())
    }
    fn value(value: &Value) -> Option<Vec<String>> {
        match value {
            Value::List(values) => Some(values.clone()),
            _ => None,
        }
    }
}

/// `Bool` or `T`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoolOr<T>(PhantomData<fn() -> T>);

/// A value of a `Bool | T`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoolOrValue<V> {
    /// `True` or `False`.
    Bool(bool),
    /// A `T`.
    Value(V),
}

impl<T: FormulaType> FormulaType for BoolOr<T> {
    type Value = BoolOrValue<T::Value>;
    fn expect(e: &mut Expect) {
        e.bool = true;
        T::expect(e);
    }
    fn name() -> String {
        format!("Bool | {}", T::name())
    }
    fn value(value: &Value) -> Option<Self::Value> {
        match value {
            Value::Bool(b) => Some(BoolOrValue::Bool(*b)),
            other => T::value(other).map(BoolOrValue::Value),
        }
    }
}

/// `T?`: `T` or `None`.
impl<T: FormulaType> FormulaType for Option<T> {
    type Value = Option<T::Value>;
    fn expect(e: &mut Expect) {
        e.none = true;
        T::expect(e);
    }
    fn name() -> String {
        let name = T::name();
        if name.contains(' ') {
            format!("({name})?")
        } else {
            format!("{name}?")
        }
    }
    fn value(value: &Value) -> Option<Self::Value> {
        match value {
            Value::None => Some(None),
            other => T::value(other).map(Some),
        }
    }
}
