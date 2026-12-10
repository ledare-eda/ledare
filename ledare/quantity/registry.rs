// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The registry of units, registry.txtpb, compiled in as registry.binpb
//! (proposals/done/units.md, "The registry"), read and checked when it is first
//! used: block code reads no file. A registry that fails its checks panics
//! there, and the crate's test reads it, so that an edit that breaks it fails
//! the test.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use buffa::Message;
use registry_rust_proto::ledare::registry as proto;
use registry_rust_proto::ledare::registry::level::Of;
use registry_rust_proto::ledare::registry::unit::Kind as ProtoKind;

use crate::expression::{Atom, Expr, Prefix};
use crate::rational::Rational;
use crate::unit::{Dimension, Factor, Kind, Linear, Unit};

static BYTES: &[u8] = include_bytes!(env!("REGISTRY"));

static REGISTRY: LazyLock<Registry> = LazyLock::new(|| {
    let message =
        proto::Registry::decode_from_slice(BYTES).expect("registry.binpb decodes as a Registry");
    Registry::new(&message).unwrap_or_else(|reason| panic!("registry.txtpb: {reason}"))
});

/// The registry that the crate compiles in.
pub fn registry() -> &'static Registry {
    &REGISTRY
}

/// A base dimension.
pub struct BaseDimension {
    /// Its normative unit's symbol.
    pub unit: String,
    pub degree: Rational,
    /// The symbol of its differences, where its unit alone is an absolute
    /// temperature: `K` for `degC`.
    pub difference: Option<String>,
}

/// What a symbol means.
pub enum Meaning {
    /// The normative unit of a base dimension, by its index.
    Base(usize),
    /// A normative unit of a product of base dimensions.
    Normative(Linear),
    /// A scale of a unit.
    Scale(Linear),
    /// The differences of a base dimension's absolute values.
    Difference(usize),
    /// A level: of a ratio of a unit to itself (None), or against a
    /// reference, the reference's factor included.
    Level(Option<Linear>),
}

pub struct Symbol {
    pub prefixes: bool,
    pub meaning: Meaning,
}

pub struct Registry {
    pub dimensions: Vec<BaseDimension>,
    symbols: HashMap<String, Symbol>,
    prefixes: Vec<Prefix>,
    /// The level of a ratio, `dB`, which is also the unit of a level's
    /// differences.
    pub ratio_level: String,
    /// The dimension of `Hz`: a level over it, or over its square root, is
    /// a density.
    pub density: Dimension,
    /// The dimensions that a unit names, each with its symbol: the base
    /// dimensions', a temperature's as its differences', and the normative
    /// units'.
    pub named: Vec<(Dimension, String)>,
    /// The units that write a dimension that no unit names, in their order,
    /// each a symbol without a prefix.
    pub composition: Vec<Composing>,
    /// The inverse of the matrix whose rows are the composing units'
    /// exponents of the base dimensions: a dimension's exponents times it
    /// are the composing units'.
    pub inverse: Vec<Vec<Rational>>,
}

/// A unit that composes a dimension that no unit names.
pub struct Composing {
    pub symbol: String,
    /// The named unit of its inverse dimension, `Hz` of `s`, in which a
    /// positive power of it is written, in the denominator.
    pub inverse: Option<String>,
}

/// Whether `symbol` is a symbol that a registry may hold: a run of ASCII
/// letters, or `%`, which the grammar reads whole.
fn spelled(symbol: &str) -> bool {
    symbol == "%" || (!symbol.is_empty() && symbol.chars().all(|c| c.is_ascii_alphabetic()))
}

impl Registry {
    /// The registry of `message`, checked: every symbol once, and none that
    /// a prefix and another symbol spell, or two pairs of them spell; each
    /// definition in the units before it; one normative unit of each
    /// dimension; no prefix on a scale, a level or an absolute temperature;
    /// one level of a ratio; levels of power degree 1/2 or 1; no spelling of
    /// `any`; a composition that is a basis of the base dimensions.
    pub fn new(message: &proto::Registry) -> Result<Registry, String> {
        let mut prefixes = Vec::new();
        for prefix in &message.prefixes {
            if !prefix.symbol.chars().all(|c| c.is_ascii_alphabetic()) || prefix.symbol.is_empty() {
                return Err(format!(
                    "prefix {:?}: a prefix is ASCII letters",
                    prefix.symbol
                ));
            }
            if prefixes.iter().any(|p: &Prefix| p.symbol == prefix.symbol) {
                return Err(format!("prefix {:?} is declared twice", prefix.symbol));
            }
            if prefix.exponent == 0 {
                return Err(format!("prefix {:?} has no exponent", prefix.symbol));
            }
            prefixes.push(Prefix {
                symbol: prefix.symbol.clone(),
                exponent: prefix.exponent,
            });
        }

        let declared: Vec<(&str, bool)> = message
            .dimensions
            .iter()
            .map(|d| (d.unit.as_str(), d.prefixes))
            .chain(
                message
                    .units
                    .iter()
                    .map(|u| (u.symbol.as_str(), u.prefixes)),
            )
            .collect();
        let mut symbols = HashSet::new();
        for (symbol, _) in &declared {
            if !spelled(symbol) {
                return Err(format!(
                    "symbol {symbol:?}: a symbol is ASCII letters, or %"
                ));
            }
            if *symbol == crate::ANY {
                return Err(format!("symbol {symbol:?} is the dimension option's word"));
            }
            if !symbols.insert(*symbol) {
                return Err(format!("symbol {symbol:?} is declared twice"));
            }
        }
        let mut spellings = HashMap::new();
        for prefix in &prefixes {
            for (symbol, _) in declared.iter().filter(|(_, prefixed)| *prefixed) {
                let spelling = format!("{}{symbol}", prefix.symbol);
                if spelling == crate::ANY {
                    return Err(format!(
                        "{:?} before {symbol:?} spells the dimension option's word",
                        prefix.symbol
                    ));
                }
                if symbols.contains(spelling.as_str()) {
                    return Err(format!(
                        "symbol {spelling:?} is also {:?} before {symbol:?}",
                        prefix.symbol
                    ));
                }
                if let Some(other) = spellings.insert(spelling.clone(), (&prefix.symbol, *symbol)) {
                    return Err(format!(
                        "{spelling:?} is both {:?} before {:?} and {:?} before {symbol:?}",
                        other.0, other.1, prefix.symbol
                    ));
                }
            }
        }

        let mut registry = Registry {
            dimensions: Vec::new(),
            symbols: HashMap::new(),
            prefixes,
            ratio_level: String::new(),
            density: Dimension::default(),
            named: Vec::new(),
            composition: Vec::new(),
            inverse: Vec::new(),
        };
        let mut names = HashSet::new();
        let mut normative = Vec::new();
        for (index, dimension) in message.dimensions.iter().enumerate() {
            if dimension.name.is_empty() || !names.insert(dimension.name.as_str()) {
                return Err(format!(
                    "dimension {:?}: a dimension has a name of its own",
                    dimension.name
                ));
            }
            let degree = Rational::parse(&dimension.power_degree).ok_or_else(|| {
                format!(
                    "dimension {:?}: power degree {:?} is no integer or fraction",
                    dimension.name, dimension.power_degree
                )
            })?;
            registry.dimensions.push(BaseDimension {
                unit: dimension.unit.clone(),
                degree,
                difference: None,
            });
            registry.symbols.insert(
                dimension.unit.clone(),
                Symbol {
                    prefixes: dimension.prefixes,
                    meaning: Meaning::Base(index),
                },
            );
            normative.push((Dimension::base(index), dimension.unit.clone()));
        }

        for unit in &message.units {
            let symbol = unit.symbol.as_str();
            let named = |reason: &str| format!("unit {symbol:?}: {reason}");
            let fail = |reason: &str| Err(named(reason));
            let meaning = match &unit.kind {
                Some(ProtoKind::Normative(definition)) => {
                    let linear = registry.definition(definition).map_err(|e| named(&e))?;
                    if linear.dimension.is_none() {
                        return fail("a normative unit of no dimension, which is 1's");
                    }
                    if let Some((_, other)) = normative.iter().find(|(d, _)| *d == linear.dimension)
                    {
                        return fail(&format!("its dimension's normative unit is {other:?}"));
                    }
                    normative.push((linear.dimension.clone(), symbol.to_string()));
                    Meaning::Normative(linear)
                }
                Some(ProtoKind::Scale(definition)) => {
                    if unit.prefixes {
                        return fail("a scale takes no prefix");
                    }
                    Meaning::Scale(registry.definition(definition).map_err(|e| named(&e))?)
                }
                Some(ProtoKind::Temperature(temperature)) => {
                    let Some(index) = registry
                        .dimensions
                        .iter()
                        .position(|d| d.unit == temperature.difference_of)
                    else {
                        return fail(&format!(
                            "{:?} is no base dimension's unit",
                            temperature.difference_of
                        ));
                    };
                    if registry.symbols[&temperature.difference_of].prefixes {
                        return fail(&format!(
                            "{:?}, an absolute temperature, takes no prefix",
                            temperature.difference_of
                        ));
                    }
                    let base = &mut registry.dimensions[index];
                    if base.difference.is_some() {
                        return fail(&format!(
                            "{:?} has another difference",
                            temperature.difference_of
                        ));
                    }
                    base.difference = Some(symbol.to_string());
                    Meaning::Difference(index)
                }
                Some(ProtoKind::Level(level)) => {
                    if unit.prefixes {
                        return fail("a level takes no prefix");
                    }
                    match &level.of {
                        Some(Of::Ratio(_)) => {
                            if !registry.ratio_level.is_empty() {
                                return fail(&format!(
                                    "{:?} is the level of a ratio",
                                    registry.ratio_level
                                ));
                            }
                            registry.ratio_level = symbol.to_string();
                            Meaning::Level(None)
                        }
                        Some(Of::Reference(reference)) => {
                            let factor = if level.factor == 0.0 {
                                1.0
                            } else {
                                level.factor
                            };
                            let linear = registry
                                .definition(&proto::Definition {
                                    factor,
                                    of: reference.clone(),
                                    ..Default::default()
                                })
                                .map_err(|e| named(&e))?;
                            let degree = linear.dimension.degree(&registry);
                            if crate::unit::multiplier(degree).is_none() {
                                return fail(&format!(
                                    "{reference:?} has power degree {}, where a level's \
                                     reference has 1/2 or 1",
                                    degree.map_or("past range".to_string(), |d| d.to_string())
                                ));
                            }
                            Meaning::Level(Some(linear))
                        }
                        None => return fail("a level has a reference or is of a ratio"),
                    }
                }
                None => return fail("a unit has a kind"),
            };
            registry.symbols.insert(
                symbol.to_string(),
                Symbol {
                    prefixes: unit.prefixes,
                    meaning,
                },
            );
        }

        if registry.ratio_level.is_empty() {
            return Err("no level of a ratio, which a level's differences are in".to_string());
        }
        registry.density = match registry.symbols.get("Hz").map(|s| &s.meaning) {
            Some(Meaning::Normative(linear)) => linear.dimension.clone(),
            _ => return Err("no normative unit Hz, over which a level is a density".to_string()),
        };
        for (index, base) in registry.dimensions.iter().enumerate() {
            let symbol = base.difference.as_ref().unwrap_or(&base.unit);
            normative[index].1 = symbol.clone();
        }
        registry.named = normative;
        registry.compose(&message.composition)?;
        Ok(registry)
    }

    /// The composition's units and the inverse of their exponents, checked:
    /// linear units of base dimensions alone, as many as the base
    /// dimensions, whose exponents are independent.
    fn compose(&mut self, symbols: &[String]) -> Result<(), String> {
        let n = self.dimensions.len();
        if symbols.len() != n {
            return Err(format!(
                "the composition has {} units, where there are {n} base dimensions",
                symbols.len()
            ));
        }
        let mut rows = Vec::new();
        for symbol in symbols {
            let fail = |reason: &str| format!("composition's {symbol:?}: {reason}");
            let unit = Unit::parse(symbol, self).map_err(|e| fail(&e.to_string()))?;
            let Kind::Linear(linear) = unit.kind else {
                return Err(fail("no linear unit"));
            };
            // A symbol, so that the composition writes a factor of it.
            if !matches!(&unit.expr, Expr::Atom(atom) if atom.prefix.is_none()) {
                return Err(fail("a composing unit is a symbol without a prefix"));
            }
            let row = linear
                .dimension
                .base_exponents(n)
                .ok_or_else(|| fail("a ratio, where a composing unit is of base dimensions"))?;
            let inverse = linear.dimension.pow(-Rational::ONE).and_then(|inverse| {
                self.named
                    .iter()
                    .find(|(d, _)| *d == inverse)
                    .map(|(_, s)| s.clone())
            });
            rows.push(row);
            self.composition.push(Composing {
                symbol: symbol.clone(),
                inverse,
            });
        }
        self.inverse = invert(rows).ok_or_else(|| {
            "the composition's units are no basis of the base dimensions".to_string()
        })?;
        Ok(())
    }

    /// The unit that `definition` defines: its factor times its expression
    /// of the units before it, which is linear.
    fn definition(&self, definition: &proto::Definition) -> Result<Linear, String> {
        if !(definition.factor.is_finite() && definition.factor > 0.0) {
            return Err(format!(
                "a factor is positive and finite, not {}",
                definition.factor
            ));
        }
        let unit = Unit::parse(&definition.of, self).map_err(|e| e.to_string())?;
        let Kind::Linear(linear) = unit.kind else {
            return Err(format!(
                "{:?} is no linear unit, as a definition is of",
                definition.of
            ));
        };
        linear
            .scaled(Factor::of(definition.factor))
            .ok_or_else(|| "a factor past range".to_string())
    }

    /// The prefix of the power of ten `exponent`, if the registry has one.
    pub fn prefix(&self, exponent: i32) -> Option<&Prefix> {
        self.prefixes
            .iter()
            .find(|prefix| prefix.exponent == exponent)
    }

    /// Whether `symbol`, a symbol that `resolve` gave, takes a prefix.
    pub fn takes_prefixes(&self, symbol: &str) -> bool {
        self.symbols[symbol].prefixes
    }

    /// What `symbol`, a symbol that `resolve` gave, means.
    pub fn meaning(&self, symbol: &str) -> &Meaning {
        &self.symbols[symbol].meaning
    }

    /// The levels against a reference of `dimension`, by their symbols in
    /// their code points' order: `dBV` and `dBu` of a voltage's.
    pub fn levels_of(&self, dimension: &Dimension) -> Vec<&str> {
        let mut levels: Vec<&str> = self
            .symbols
            .iter()
            .filter(|(_, symbol)| {
                matches!(&symbol.meaning, Meaning::Level(Some(linear)) if &linear.dimension == dimension)
            })
            .map(|(name, _)| name.as_str())
            .collect();
        levels.sort_unstable();
        levels
    }

    /// `token`, a run of letters or `%`, as a symbol: whole where the
    /// registry has it, else as one prefix and a symbol that takes it.
    pub fn resolve(&self, token: &str) -> Result<Atom, String> {
        if self.symbols.contains_key(token) {
            return Ok(Atom {
                prefix: None,
                symbol: token.to_string(),
            });
        }
        let mut refused = None;
        for prefix in &self.prefixes {
            let Some(rest) = token.strip_prefix(prefix.symbol.as_str()) else {
                continue;
            };
            match self.symbols.get(rest) {
                Some(symbol) if symbol.prefixes => {
                    return Ok(Atom {
                        prefix: Some(prefix.clone()),
                        symbol: rest.to_string(),
                    });
                }
                Some(_) => refused = Some(rest),
                None => {}
            }
        }
        Err(match refused {
            Some(symbol) => format!("{symbol:?} takes no prefix, as in {token:?}"),
            None => format!("{token:?} is no unit of the registry's, nor one with a prefix"),
        })
    }
}

/// The inverse of the square matrix `rows`, by Gauss-Jordan elimination;
/// None where it has none, or past range.
fn invert(mut rows: Vec<Vec<Rational>>) -> Option<Vec<Vec<Rational>>> {
    let n = rows.len();
    let mut inverse: Vec<Vec<Rational>> = (0..n)
        .map(|i| {
            (0..n)
                .map(|j| {
                    if i == j {
                        Rational::ONE
                    } else {
                        Rational::ZERO
                    }
                })
                .collect()
        })
        .collect();
    for column in 0..n {
        let pivot = (column..n).find(|&r| !rows[r][column].is_zero())?;
        rows.swap(column, pivot);
        inverse.swap(column, pivot);
        let p = rows[column][column];
        for k in 0..n {
            rows[column][k] = rows[column][k].checked_div(p)?;
            inverse[column][k] = inverse[column][k].checked_div(p)?;
        }
        for r in 0..n {
            let f = rows[r][column];
            if r == column || f.is_zero() {
                continue;
            }
            for k in 0..n {
                let (a, b) = (rows[column][k], inverse[column][k]);
                rows[r][k] = rows[r][k].checked_sub(f.checked_mul(a)?)?;
                inverse[r][k] = inverse[r][k].checked_sub(f.checked_mul(b)?)?;
            }
        }
    }
    Some(inverse)
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
