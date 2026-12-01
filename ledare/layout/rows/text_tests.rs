// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A value's code and repr, of any depth, written by a stack of their own,
//! on a thread of a small stack.

use super::*;

#[test]
fn a_values_code_and_repr_are_pythons() {
    let value = Value::Tuple(vec![
        Value::Str("a".to_owned()),
        Value::List(vec![
            Value::Int(1),
            Value::None,
            Value::Tuple(vec![Value::Bool(true)]),
        ]),
        Value::Tuple(Vec::new()),
    ]);
    assert_eq!(value.code(), "(\"a\", [1, None, (True,)], ())");
    assert_eq!(value.repr(), "('a', [1, None, (True,)], ())");
}

#[test]
fn a_deep_value_is_written_on_a_small_stack() {
    // 100,000 levels on a thread of 128 KiB: a walk once per level would
    // overflow its stack and end the process. The value is taken apart by
    // a loop too, as dropping its levels one inside another would recurse.
    let written = std::thread::Builder::new()
        .stack_size(128 * 1024)
        .spawn(|| {
            let mut value = Value::Str("up".to_owned());
            for _ in 0..100_000 {
                value = Value::List(vec![value]);
            }
            let (code, repr) = (value.code(), value.repr());
            let mut held = vec![value];
            while let Some(next) = held.pop() {
                if let Value::List(items) | Value::Tuple(items) = next {
                    held.extend(items);
                }
            }
            (code, repr)
        })
        .expect("a thread")
        .join()
        .expect("no overflow");
    let nested = |inner: &str| "[".repeat(100_000) + inner + &"]".repeat(100_000);
    assert_eq!(written.0, nested("\"up\""));
    assert_eq!(written.1, nested("'up'"));
}

#[test]
fn each_byte_is_written_once_at_any_depth() {
    // A list nested n deep holding a tuple of one and a tuple of two:
    // every byte of the code and the repr written once, so that four times
    // the depth writes four times as much, where joining each level's items
    // copied the text inside it again at each level.
    let nested = |n: usize| {
        let mut value = Value::Tuple(vec![
            Value::Tuple(vec![Value::Int(1)]),
            Value::Tuple(vec![Value::Str("a".to_owned()), Value::None]),
        ]);
        for _ in 0..n {
            value = Value::List(vec![value]);
        }
        value
    };
    let mut written = Vec::new();
    for n in [1000, 4000] {
        let value = nested(n);
        WRITTEN.with(|w| w.set(0));
        let (code, repr) = (value.code(), value.repr());
        let bytes = WRITTEN.with(std::cell::Cell::get);
        assert_eq!(bytes, code.len() + repr.len(), "each byte written once");
        assert!(code.ends_with(&("((1,), (\"a\", None))".to_owned() + &"]".repeat(n))));
        written.push(bytes);
        let mut held = vec![value];
        while let Some(next) = held.pop() {
            if let Value::List(items) | Value::Tuple(items) = next {
                held.extend(items);
            }
        }
    }
    assert!(written[0] > 0);
    assert!(
        written[1] <= 5 * written[0],
        "{} written of 4,000 against {} of 1,000",
        written[1],
        written[0]
    );
}

/// The writer that `written` replaced, recursive, each container joining
/// its items' text: the text it wrote, which `written` holds to.
fn joined(value: &Value, repr_of_str: bool) -> String {
    match value {
        Value::Tuple(items) => tuple(items.iter().map(|i| joined(i, repr_of_str)).collect()),
        Value::List(items) => list(items.iter().map(|i| joined(i, repr_of_str)).collect()),
        Value::Str(text) if repr_of_str => quoted(text),
        other => other.leaf_code(),
    }
}

#[test]
fn the_text_is_the_joining_writers() {
    // 2,000 seeded values of every leaf, tuples of none, one and more
    // items, and lists, up to six levels deep.
    let mut state: u64 = 1220;
    let mut next = |below: u64| {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (state >> 33) % below
    };
    fn grown(next: &mut dyn FnMut(u64) -> u64, depth: u32) -> Value {
        let pick = if depth == 0 { next(5) } else { next(8) };
        match pick {
            0 => Value::None,
            1 => Value::Bool(next(2) == 1),
            2 => Value::Int(next(2001) as i64 - 1000),
            3 => Value::Str(["a", "it's", "\"q\"", "", "\u{e9}\n"][next(5) as usize].to_owned()),
            4 => Value::Other {
                repr: "<x>".to_owned(),
                truthy: true,
                zero: false,
                one: false,
                int: None,
            },
            5 | 6 => Value::Tuple((0..next(4)).map(|_| grown(next, depth - 1)).collect()),
            _ => Value::List((0..next(4)).map(|_| grown(next, depth - 1)).collect()),
        }
    }
    for k in 0..2000 {
        let value = grown(&mut next, 6);
        assert_eq!(value.code(), joined(&value, false), "value {k}");
        assert_eq!(value.repr(), joined(&value, true), "value {k}");
    }
}

#[test]
fn is_word_accepts_alphanumeric_and_underscore() {
    for c in [
        'a', 'Z', '0', '9', '_', 'µ', '²', '٣', 'Ⅻ', '\u{345}', '\u{24b6}',
    ] {
        assert!(is_word(c), "expected word char: {c:?}");
    }
    for c in ['-', '.', ' ', '\t', '\n', '!', '/', '\u{2603}'] {
        assert!(!is_word(c), "expected non-word char: {c:?}");
    }
}
