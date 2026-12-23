// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's tests' fixtures: a block's spec's hooks given by hand
//! (`Fixed`), of signoff_measure's current mirror, fed in its testbench
//! (testing.rs's `fed`); and gf180mcuD's pool's answers, with its
//! descriptor and simulator's configuration (stage_testing.rs's
//! `gf180_process`), with which a pool is planned
//! (`given`). The stages' fixtures that signoff_prepared's tests share,
//! stage_testing.rs's, are here too.

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::Package;
use descriptor_answers_rust_proto::ledare::DescriptorAnswers;
use parameters_rust_proto::ledare::Lifetime;
use quantity_rust_proto::ledare::Quantity;
use signoff_measure::hooks::{DeclaredSpec, HooksSource, Period, State, Switching};
use signoff_readings::{Class, Raised};
use spec_fixtures::compile;

use crate::layout_pool::Given;
pub use crate::stage_testing::{Scratch, gf180, gf180_facts, runfile, runfile_path};
use crate::testing::{fed, mirror};
use card_format_rust_proto::ledare::toolbox::spice::CardFormat;
use simulation_rust_proto::ledare::toolbox::ngspice::Simulation as SimulatorConfig;
use simulations_rust_proto::ledare::sim::StageSimulations;
use simulator_facts_rust_proto::ledare::SimulatorFacts;

/// gf180mcuD's simulator's facts without the passive corners `missing`
/// beside its MOSFET corner "tt", as a PDK that lacks them.
pub fn gf180_without(missing: &[&str]) -> SimulatorFacts {
    let mut facts = gf180_facts();
    for corner in &mut facts.corners {
        if corner.name == "tt" {
            corner
                .passive_corners
                .retain(|found| !missing.contains(&found.as_str()));
            for groups in [
                &mut corner.resistor_only_groups,
                &mut corner.capacitor_only_groups,
            ] {
                for group in groups.iter_mut() {
                    group
                        .passive_corners
                        .retain(|found| !missing.contains(&found.as_str()));
                }
                groups.retain(|group| group.passive_corners.len() >= 2);
            }
        }
    }
    facts
}

/// gf180mcuD's configuration of the ngspice simulator, without the passive
/// corners `missing` beside its MOSFET corner "tt", as `gf180_without`'s
/// facts lack them.
pub fn gf180_config_without(missing: &[&str]) -> SimulatorConfig {
    let mut config = SimulatorConfig::decode_from_slice(&runfile("GF180MCUD_SIMULATION"))
        .expect("the configuration");
    for corner in &mut config.corners {
        if corner.name == "tt" {
            corner
                .passive_corners
                .retain(|found| !missing.contains(&found.name.as_str()));
        }
    }
    config
}

/// A stage's `simulations`, compiled as gf180mcuD's compile program
/// compiles them, of its configuration `config` and its facts `facts`,
/// given Ledare's estimate of each finger's stress.
pub fn compiled(
    simulations: &StageSimulations,
    config: SimulatorConfig,
    facts: SimulatorFacts,
) -> Result<batch_compile::StageOutput, batch_compile::BatchError> {
    let config = batch_compile::PdkConfig {
        pdk: gf180(),
        simulation: config,
        cards: CardFormat::decode_from_slice(&runfile("GF180MCUD_SPICE_CARD_FORMAT"))
            .expect("the cards' facts"),
        cell_devices: sim_compile::deck::load_cell_devices(&runfile("GF180MCUD_CELL_DEVICES"))
            .expect("the cells' devices"),
        facts: Some(facts),
        estimates: vec![
            estimates::parsed("gf180mcuD", &runfile("GF180MCUD_STRESS_COEFFICIENTS"))
                .expect("the coefficients"),
        ],
    };
    batch_compile::compile_stage(&config, simulations, 0, None)
}

/// gf180mcuD's answers file of the pool's programs, its electromigration
/// limits filled from Ledare's estimates.
pub fn answers() -> DescriptorAnswers {
    DescriptorAnswers::decode_from_slice(&runfile("GF180MCUD_POOL_ANSWERS")).expect("the answers")
}

/// A use's lifetime at `celsius`, at `supplies` of the nominal.
pub fn lifetime(celsius: f64, supplies: &[f64]) -> Lifetime {
    Lifetime {
        temperature: MessageField::some(Quantity {
            value: Some(celsius),
            unit: Some("degC".to_string()),
            ..Default::default()
        }),
        supply_scales: supplies.to_vec(),
        ..Default::default()
    }
}

/// A spec's hooks given by hand: what it declares, its use's lifetime, or
/// the words that refuse it, and the testbench of every hook, the mirror fed
/// as testing.rs's `fed` feeds it, an activity's a transient of 20 ns, 10
/// ps a step, whose last 10 ns are its period.
#[derive(Clone)]
pub struct Fixed {
    pub declared: DeclaredSpec,
    pub lifetime: Result<Lifetime, String>,
    pub bench: Package,
}

impl Fixed {
    /// Of the DC states `states` and the activities `activities`, at a
    /// use of 125 °C at the nominal supply.
    pub fn of(states: &[&str], activities: &[&str]) -> Fixed {
        Fixed {
            declared: DeclaredSpec {
                states: states
                    .iter()
                    .map(|name| State {
                        name: name.to_string(),
                        typical: false,
                        steered: None,
                    })
                    .collect(),
                activities: activities
                    .iter()
                    .map(|name| Switching {
                        name: name.to_string(),
                        steered: Vec::new(),
                    })
                    .collect(),
                no_dc_state: states.is_empty().then(|| "it has none".to_string()),
                no_activity: activities.is_empty().then(|| "it idles".to_string()),
                no_steering: Some("no pair".to_string()),
            },
            lifetime: Ok(lifetime(125.0, &[1.0])),
            bench: fed(&mirror()),
        }
    }

    fn fixture(&self) -> compile::Fixture {
        compile::Fixture {
            testbench: MessageField::some(self.bench.clone()),
            ..Default::default()
        }
    }
}

impl HooksSource for Fixed {
    fn declared(&self) -> &DeclaredSpec {
        &self.declared
    }

    fn lifetime(&self, _: &str, _: &str) -> Result<Lifetime, String> {
        self.lifetime.clone()
    }

    fn dc_state(&self, name: &str, _: &compile::Condition) -> Result<compile::Fixture, Raised> {
        if !self.declared.states.iter().any(|state| state.name == name) {
            return Err(Raised::new(Class::KeyError, name));
        }
        Ok(self.fixture())
    }

    fn activity(&self, name: &str, _: &compile::Condition) -> Result<Period, Raised> {
        if !self
            .declared
            .activities
            .iter()
            .any(|found| found.name == name)
        {
            return Err(Raised::new(Class::KeyError, name));
        }
        Ok(Period {
            testbench: self.fixture(),
            stop_s: 20e-9,
            step_s: 10e-12,
            max_step_s: None,
            period_s: 10e-9,
        })
    }
}

/// What a pool of the mirror, `//t:mirror`, is planned of on gf180mcuD,
/// with its pool's answers, of the first `max_conditions` conditions of its
/// use; its spec's files, which `Fixed` stands for, none.
pub fn given(max_conditions: Option<usize>) -> Given {
    let pdk = gf180();
    let facts = gf180_facts();
    let answers = answers();
    Given {
        block: "//t:mirror".to_string(),
        pdk_bytes: pdk.encode_to_vec(),
        facts_bytes: facts.encode_to_vec(),
        facts,
        pdk,
        circuit_bytes: mirror().encode_to_vec(),
        circuit: mirror(),
        spec: None,
        parameters: Vec::new(),
        requirements: None,
        answers_bytes: answers.encode_to_vec(),
        answers,
        max_conditions,
        circuit_only: false,
        extracted: None,
    }
}
