// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The tolerance and the holding of single values, as holding.py held
//! them, and the order in which the rule asks a quantity for its
//! arithmetic, which is holding.py's, operation by operation.

use std::cell::RefCell;
use std::rc::Rc;

use super::*;

// ngspice's vntol and the analyses' reltols (ledare/sim/tolerances.py).
const VNTOL: f64 = 1e-6;
const STATIC_RELTOL: f64 = 1e-6;
const TRANSIENT_RELTOL: f64 = 1e-3;

fn of(reltol: f64, absolute: f64, values: &[f64]) -> f64 {
    let Ok(within) = tolerance(&reltol, values, || Ok::<_, Infallible>(absolute));
    within
}

#[test]
fn each_value_adds_its_own() {
    assert_eq!(of(STATIC_RELTOL, VNTOL, &[1.8]), 1e-6 * 1.8 + VNTOL);
    assert!((of(STATIC_RELTOL, VNTOL, &[3.63, 0.0]) - 5.63e-6).abs() < 1e-12);
    assert!((of(TRANSIENT_RELTOL, VNTOL, &[1.95, 0.0]) - 1.952e-3).abs() < 1e-12);
    assert_eq!(of(STATIC_RELTOL, 0.0, &[-0.5]), 5e-7);
    assert_eq!(of(STATIC_RELTOL, VNTOL, &[]), 0.0);
}

#[test]
fn over_where_beyond_its_tolerance() {
    let Ok(within) = held(&0.5005, 0.5, &(0.5005 - 1e-3));
    assert_eq!((within.limit, within.over), (0.5, false));
    assert!((within.ratio - 1.001).abs() < 1e-12);
    let Ok(over) = held(&0.51, 0.5, &0.509);
    assert!(over.over);
}

#[test]
fn a_limit_of_nothing() {
    let Ok(over) = held(&0.2, 0.0, &0.1);
    assert_eq!(over.ratio, f64::INFINITY);
    let Ok(under) = held(&0.0, 0.0, &-1e-6);
    // +0.0, to the bit, as holding.py's `0.0`.
    assert_eq!(under.ratio.to_bits(), 0.0f64.to_bits());
    // A negative limit too, as holding.py's `limit > 0`.
    let Ok(negative) = held(&-0.2, -0.5, &-0.1);
    assert_eq!((negative.ratio, negative.over), (f64::INFINITY, true));
}

/// holding.py's `tolerance` before the crate, of floats, each operation as
/// x86 gives it, on whose NumPy holding.py's bits were found, its NaN of an
/// invalid operation, `0.0 * inf`, and of two NaNs among them, on every CPU
/// (`signoff_numpy`'s arithmetic): an arm64 CPU's own NaN is another.
fn old_tolerance(reltol: f64, absolute: f64, values: &[f64]) -> f64 {
    use signoff_numpy::{add, multiply};
    let mut total = 0.0;
    for value in values {
        total = add(total, value.abs());
    }
    add(
        multiply(reltol, total),
        multiply(values.len() as f64, absolute),
    )
}

/// holding.py's `held` before the crate, of floats, as x86 gives it
/// (`old_tolerance`): its limit, ratio and whether over.
fn old_held(value: f64, limit: f64, beyond: f64) -> (f64, f64, bool) {
    let over = beyond > limit;
    if limit > 0.0 {
        return (limit, signoff_numpy::divide(value, limit), over);
    }
    (limit, if over { f64::INFINITY } else { 0.0 }, over)
}

/// The crate's tolerance and holding of floats, to the bit, as holding.py's
/// before it, of values of every kind that a float is, signed zeros,
/// infinities, NaNs and the least subnormal among them, as the binding's
/// test held them (holding_test.py, which 16i-15a deleted).
#[test]
fn floats_to_the_bit_as_holding_py_gave_them() {
    const SPECIAL: [f64; 7] = [
        0.0,
        -0.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
        5e-324,
        1.8,
    ];
    // A linear congruential generator, seeded, as the test needs no crate.
    let mut state: u64 = 15;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        state >> 11
    };
    let value = |next: &mut dyn FnMut() -> u64| {
        if next().is_multiple_of(5) {
            SPECIAL[(next() % 7) as usize]
        } else {
            (next() % 10_000) as f64 / 1000.0 - 5.0
        }
    };
    // An invalid operation, `0.0 * inf`, is x86's NaN, the crate's and the
    // reference's alike, on every CPU.
    assert_eq!(
        of(0.0, 0.0, &[f64::INFINITY]).to_bits(),
        signoff_numpy::X86_INVALID
    );
    assert_eq!(
        old_tolerance(0.0, 0.0, &[f64::INFINITY]).to_bits(),
        signoff_numpy::X86_INVALID
    );
    let limits = [0.0, 0.5, -1.0, f64::NAN, -0.0];
    for _ in 0..3000 {
        let (v, beyond) = (value(&mut next), value(&mut next));
        let limit = limits[(next() % 5) as usize];
        let Ok(found) = held(&v, limit, &beyond);
        let (_, ratio, over) = old_held(v, limit, beyond);
        assert_eq!(
            (found.limit.to_bits(), found.ratio.to_bits(), found.over),
            (limit.to_bits(), ratio.to_bits(), over),
            "{v:?} {limit:?} {beyond:?}"
        );
        let reltol = [STATIC_RELTOL, TRANSIENT_RELTOL, 0.0][(next() % 3) as usize];
        let absolute = [VNTOL, 0.0][(next() % 2) as usize];
        let values: Vec<f64> = (0..next() % 4).map(|_| value(&mut next)).collect();
        assert_eq!(
            of(reltol, absolute, &values).to_bits(),
            old_tolerance(reltol, absolute, &values).to_bits(),
            "{reltol:?} {absolute:?} {values:?}"
        );
    }
}

/// A quantity that writes each operation that the rule asks of it, as
/// Python would evaluate holding.py's expressions.
#[derive(Clone, Debug, PartialEq)]
struct Traced {
    name: String,
    log: Rc<RefCell<Vec<String>>>,
}

impl Traced {
    fn new(name: &str, log: &Rc<RefCell<Vec<String>>>) -> Self {
        Traced {
            name: name.to_owned(),
            log: Rc::clone(log),
        }
    }

    fn made(&self, name: String) -> Result<Self, String> {
        self.log.borrow_mut().push(name.clone());
        if name.contains("bad") {
            return Err(name);
        }
        Ok(Traced::new(&name, &self.log))
    }
}

impl Quantity for Traced {
    type Truth = Traced;
    type Error = String;

    fn float(&self, value: f64) -> Result<Self, String> {
        self.made(format!("{value:?}"))
    }

    fn int(&self, n: usize) -> Result<Self, String> {
        self.made(format!("{n}"))
    }

    fn magnitude(&self) -> Result<Self, String> {
        self.made(format!("abs({})", self.name))
    }

    fn plus(&self, other: &Self) -> Result<Self, String> {
        self.made(format!("({} + {})", self.name, other.name))
    }

    fn times(&self, other: &Self) -> Result<Self, String> {
        self.made(format!("({} * {})", self.name, other.name))
    }

    fn divided_by(&self, other: &Self) -> Result<Self, String> {
        self.made(format!("({} / {})", self.name, other.name))
    }

    fn exceeds(&self, other: &Self) -> Result<Self, String> {
        self.made(format!("({} > {})", self.name, other.name))
    }

    fn holds(truth: &Self) -> Result<bool, String> {
        truth.log.borrow_mut().push(format!("bool{}", truth.name));
        Ok(truth.name.contains("> 0"))
    }
}

#[test]
fn the_tolerance_asks_in_holding_pys_order() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let reltol = Traced::new("reltol", &log);
    let values = [Traced::new("a", &log), Traced::new("b", &log)];
    let within = tolerance(&reltol, &values, || {
        log.borrow_mut().push("unit.absolute".to_owned());
        Ok(Traced::new("absolute", &log))
    })
    .unwrap();
    assert_eq!(
        within.name,
        "((reltol * ((0.0 + abs(a)) + abs(b))) + (2 * absolute))"
    );
    assert_eq!(
        log.borrow()[..],
        [
            "0.0",
            "abs(a)",
            "(0.0 + abs(a))",
            "abs(b)",
            "((0.0 + abs(a)) + abs(b))",
            "(reltol * ((0.0 + abs(a)) + abs(b)))",
            "2",
            "unit.absolute",
            "(2 * absolute)",
            "((reltol * ((0.0 + abs(a)) + abs(b))) + (2 * absolute))",
        ]
    );
}

/// A value's error stops the tolerance before the unit is read, as
/// holding.py's `abs` raised before it read `unit.absolute`.
#[test]
fn a_values_error_comes_before_the_units() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let reltol = Traced::new("reltol", &log);
    let values = [Traced::new("a", &log), Traced::new("bad", &log)];
    let refused = tolerance(&reltol, &values, || Err("unit".to_owned())).unwrap_err();
    assert_eq!(refused, "abs(bad)");
}

#[test]
fn held_asks_in_holding_pys_order() {
    let log = Rc::new(RefCell::new(Vec::new()));
    let limit = Traced::new("limit", &log);
    let found = held(
        &Traced::new("value", &log),
        limit,
        &Traced::new("beyond", &log),
    )
    .unwrap();
    assert_eq!(found.ratio.name, "(value / limit)");
    assert_eq!(found.over.name, "(beyond > limit)");
    assert_eq!(
        log.borrow()[..],
        [
            "(beyond > limit)",
            "0",
            "(limit > 0)",
            "bool(limit > 0)",
            "(value / limit)",
        ]
    );
}

/// A ratio of a value and a limit that overflowed to infinities, as the
/// voltage check's of readings of 1e308 V and -1e308 V against a limit of
/// 1e308 kV, is x86's NaN on every CPU, where arm64's has the sign bit clear
/// (commit 6873e8e68).
#[test]
fn a_ratio_of_infinities_is_x86s_nan() {
    let value = 1e308 - -1e308;
    let limit = 1e308 * 1e3;
    assert_eq!((value, limit), (f64::INFINITY, f64::INFINITY));
    let held = held(&value, limit, &value).unwrap();
    assert_eq!(held.ratio.to_bits(), signoff_numpy::X86_INVALID);
    assert!(!held.over);
}
