// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec's hooks as data declares them (`dc_states` and `activities` of
//! the format's spec): each a fixture of the bench, used with its own
//! parameters' values, whose testbench is built at a condition as a
//! measure's is (`testbench::built`), the block under test placed once; and
//! of an activity, its transient's stop and step and the period that it
//! ends with, in seconds, evaluated there. The checks that read a spec's
//! DC states and activities read these through Python
//! (ledare/spec/data_spec.py; decisions/specs.md, "The checks read a spec
//! of data's DC states and activities through a spec's class that Python
//! makes of it, ...").

use std::collections::BTreeMap;

use pdk_rust_proto::ledare::Pdk;
use quantity::evaluator::Value;
use spec_format::Values;
use spec_format::model::{Bench, Fixture, FixtureUse};

use crate::compile;
use crate::conditions::{Condition, Gradient, Mask, nominal_supply};
use crate::load::Loaded;
use crate::scope::{Owner, Scope, evaluated, value_in};
use crate::testbench::built;

/// The fixture that `used` names of `bench`, and its own parameters'
/// values, each binding's expression, of `file`, evaluated in `scope`; of
/// an instance that a look writes or alters, each binding that is the
/// look's, of `owner`, evaluated in its scope instead.
pub fn fixture_of<'b>(
    bench: &'b Bench,
    used: &FixtureUse,
    scope: &Scope,
    file: &str,
    owner: Option<Owner>,
) -> Result<(&'b Fixture, BTreeMap<String, Value>), String> {
    let name = &used.fixture.name;
    let fixture = bench
        .fixtures
        .iter()
        .find(|found| &found.name == name)
        .ok_or_else(|| format!("the bench has no fixture {name}"))?;
    let mut local = BTreeMap::new();
    for parameter in &fixture.parameters {
        let given = used
            .parameters
            .iter()
            .find(|binding| binding.name == parameter.name)
            .ok_or_else(|| format!("{name} is used without its {}", parameter.name))?;
        let value = match owner {
            Some(owner) if owner.owned.parameter(&parameter.name) => {
                evaluated(&given.value, owner.scope, owner.file)?
            }
            _ => evaluated(&given.value, scope, file)?,
        };
        local.insert(parameter.name.clone(), value);
    }
    Ok((fixture, local))
}

/// The condition that `found` crosses as (protocol.py's `condition_proto`),
/// on `pdk`, and its supply, in V, the nominal supply of its class times its
/// scale, as conditions.py's `vdd` computes it.
pub fn condition_of(found: &compile::Condition, pdk: &Pdk) -> Result<(Condition, f64), String> {
    let quantity =
        |given: Option<&quantity_rust_proto::ledare::Quantity>, unit: &str, what: &str| {
            let given = given.ok_or_else(|| format!("the condition states no {what}"))?;
            crate::conditions::value_in(given, unit, &format!("the condition's {what}"))
        };
    let temperature_c = quantity(found.temperature.as_option(), "degC", "temperature")?;
    let supply_scale = quantity(found.supply_scale.as_option(), "1", "supply scale")?;
    let gradient = match found.gradient.as_option() {
        None => None,
        Some(gradient) => {
            let (parameter, size) = match &gradient.size {
                Some(compile::gradient::Size::Threshold(size)) => {
                    ("threshold", quantity(Some(size), "V/m", "gradient's size")?)
                }
                Some(compile::gradient::Size::CurrentFactor(size)) => (
                    "current_factor",
                    quantity(Some(size), "1/m", "gradient's size")?,
                ),
                None => return Err("the condition's gradient states no size".to_string()),
            };
            let polarity = match gradient.polarity.as_str() {
                "nmos" => "nmos",
                "pmos" => "pmos",
                other => {
                    return Err(format!(
                        "the condition's gradient is of {other:?} fingers, neither nmos nor pmos"
                    ));
                }
            };
            Some(Gradient {
                parameter,
                polarity,
                dx: gradient.dx,
                dy: gradient.dy,
                size,
            })
        }
    };
    // Its axes of the block's own, as stated, each in its unit, in the
    // order that `condition_proto` gives them, by name.
    let mut values = Vec::new();
    for swept in &found.swept {
        let given = swept.quantity.as_option();
        let (Some(value), Some(unit)) = (
            given.and_then(|q| q.value),
            given.and_then(|q| q.unit.clone()),
        ) else {
            return Err(format!(
                "the condition's axis {} is a quantity without its value or its unit",
                swept.name
            ));
        };
        values.push((swept.name.clone(), value, unit));
    }
    let condition = Condition {
        corner: found.corner.clone(),
        passive_corner: found.passive_corner.clone(),
        temperature_c,
        supply_scale,
        sample: found.sample,
        mismatch: found.mismatch,
        process: found.process,
        values,
        gradient,
        mask: found
            .mismatch_mask
            .as_option()
            .map(Mask::from_proto)
            .transpose()?,
        ablation: found.wiring_ablation.as_option().cloned(),
    };
    let vdd = nominal_supply(pdk, &found.supply_class)? * supply_scale;
    Ok((condition, vdd))
}

/// A period of an activity: its testbench, and its transient's stop and
/// step, its most step where it states one, and the period that the
/// transient ends with, in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Period {
    pub testbench: compile::Fixture,
    pub stop_s: f64,
    pub step_s: f64,
    pub max_step_s: Option<f64>,
    pub period_s: f64,
}

/// What a spec's hooks are built of: its bench and spec, checked, with the
/// block's messages and what its Python wrote of it.
pub struct Hooks<'a> {
    pub loaded: &'a Loaded,
}

impl Hooks<'_> {
    fn pdk(&self) -> Result<&Pdk, String> {
        self.loaded
            .block
            .pdk
            .as_option()
            .ok_or_else(|| "the block under test names no PDK".to_string())
    }

    /// The testbench of the fixture that `used`, a hook's, names, at
    /// `condition`, of the supply `vdd`.
    fn testbench(
        &self,
        used: &FixtureUse,
        condition: &Condition,
        vdd: f64,
    ) -> Result<compile::Fixture, String> {
        let loaded = self.loaded;
        let none = BTreeMap::new();
        // The hook's fixture's parameters are the spec's expressions, and
        // its elements' values the bench's, each reading its file's
        // formulas.
        let spec_formulas = Values::new(&loaded.spec_formulas, &loaded.spec_file);
        let scope = Scope {
            messages: &loaded.messages,
            condition,
            vdd,
            local: &none,
            formulas: &spec_formulas,
            block: None,
        };
        let (fixture, local) = fixture_of(&loaded.bench, used, &scope, &loaded.spec_file, None)?;
        let bench_formulas = Values::new(&loaded.bench_formulas, &loaded.bench_file);
        let scope = Scope {
            local: &local,
            formulas: &bench_formulas,
            ..scope
        };
        let dut = loaded
            .block
            .dut
            .as_option()
            .ok_or("the block under test has no circuit")?;
        built(fixture, &scope, dut, &loaded.bench_file)
    }

    /// The testbench of the DC state `name` at `condition`, which crosses as
    /// protocol.py's `condition_proto` gives it.
    pub fn dc_state(
        &self,
        name: &str,
        condition: &compile::Condition,
    ) -> Result<compile::Fixture, String> {
        let (condition, vdd) = condition_of(condition, self.pdk()?)?;
        let state = self
            .loaded
            .spec
            .dc_states
            .iter()
            .find(|found| found.name == name)
            .ok_or_else(|| format!("the spec declares no DC state {name}"))?;
        self.testbench(&state.fixture, &condition, vdd)
    }

    /// The period of the activity `name` at `condition`: its testbench, and
    /// its times, each its expression evaluated in the bench's scope there,
    /// in seconds.
    pub fn activity(&self, name: &str, condition: &compile::Condition) -> Result<Period, String> {
        let (condition, vdd) = condition_of(condition, self.pdk()?)?;
        let loaded = self.loaded;
        let activity = loaded
            .spec
            .activities
            .iter()
            .find(|found| found.name == name)
            .ok_or_else(|| format!("the spec declares no activity {name}"))?;
        let none = BTreeMap::new();
        let formulas = Values::new(&loaded.spec_formulas, &loaded.spec_file);
        let scope = Scope {
            messages: &loaded.messages,
            condition: &condition,
            vdd,
            local: &none,
            formulas: &formulas,
            block: None,
        };
        let seconds = |expression, what: &str| {
            let value = evaluated(expression, &scope, &loaded.spec_file)?;
            value_in(&value, "s", &format!("{name}'s {what}"))
        };
        Ok(Period {
            testbench: self.testbench(&activity.fixture, &condition, vdd)?,
            stop_s: seconds(&activity.stop, "stop")?,
            step_s: seconds(&activity.step, "step")?,
            max_step_s: match activity.max_step.as_option() {
                Some(max_step) => Some(seconds(max_step, "most step")?),
                None => None,
            },
            period_s: seconds(&activity.period, "period")?,
        })
    }
}
