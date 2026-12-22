// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! hooks.rs's tests, on the loaded inverter's spec of data, Ledare's own
//! fixture of ledare/tests/data_spec_test, which ledare/spec/data_spec_test.py
//! makes a spec's class of, and gf180mcuD's descriptor: what it declares,
//! in the order of its hooks' names; its hooks' testbenches and its use's
//! lifetime; the conditions of its use, held to the PDK's limits; and each
//! refusal by its words.

use buffa::{Message, MessageField};
use circuit_rust_proto::ledare::{Device, Package, PdkResistor, device, module, port};
use data_spec_rust_proto::ledare::spec::{DataSpec, data_spec};
use parameters_rust_proto::ledare::Lifetime;
use pdk_rust_proto::ledare::Pdk;
use quantity_rust_proto::ledare::Quantity;
use readings_rust_proto::ledare::pool_readings::{Condition as UseCondition, Use};
use signoff_readings::{Class, Condition, Failure, Raised};
use spec_fixtures::compile;

use super::{
    DataSpecHooks, DeclaredSpec, HooksSource, Period, State, Switching, condition_proto,
    conditions_of, use_of,
};
use crate::testing::{
    dc, ground, instance, module as built_module, nmos, package, port as port_of,
};

/// The runfile that the environment's `variable` names.
fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("the runfile's path");
    let found = runfiles.rlocation(&path).expect("the runfile");
    std::fs::read(found).expect("the runfile's bytes")
}

/// The runfile that `variable` names, as text.
fn text(variable: &str) -> String {
    String::from_utf8(runfile(variable)).expect("a text")
}

const BENCH: &str = "ledare/tests/data_spec_test/loaded.bench";
const SPEC: &str = "ledare/tests/data_spec_test/loaded.spec";

/// The loaded inverter's spec of data, of `bench` and `spec`, its texts.
fn data(bench: String, spec: String) -> DataSpec {
    DataSpec {
        bench_path: BENCH.to_string(),
        bench,
        spec_path: SPEC.to_string(),
        spec,
        descriptors: runfile("LOADED_DESCRIPTORS"),
        types: vec![data_spec::Type {
            name: "operating_point".to_string(),
            description: runfile("OPERATING_POINT_DESCRIPTION"),
            ..Default::default()
        }],
        parameters_type: "ledare.Length".to_string(),
        requirements_type: "ledare.electromigration.testing.Use".to_string(),
        ..Default::default()
    }
}

/// gf180mcuD's descriptor.
fn gf180() -> Pdk {
    Pdk::decode_from_slice(&runfile("GF180MCUD_DESCRIPTOR")).expect("the descriptor")
}

/// The loaded inverter's circuit (ledare/signoff/testing.py's `loaded`):
/// an NMOS, its drain on y, which a resistor pulls to vdd.
fn loaded() -> Package {
    let resistor = Device {
        name: "R1".to_string(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            a: "vdd".to_string(),
            b: "y".to_string(),
            body: "vss".to_string(),
            cell: "ppolyf_u_1k".to_string(),
            device_class: "poly_high".to_string(),
            width_nm: 1000,
            length_nm: 10000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    package(
        "loaded",
        vec![built_module(
            "loaded",
            module::Kind::MANUFACTURABLE,
            vec![
                port_of("a", port::Direction::INPUT, port::Role::SIGNAL),
                port_of("y", port::Direction::OUTPUT, port::Role::SIGNAL),
                port_of("vdd", port::Direction::INOUT, port::Role::SUPPLY),
                ground("vss"),
            ],
            &["a", "vdd", "vss", "y"],
            vec![],
            vec![nmos("MN", ["y", "a", "vss", "vss"], 1), resistor],
        )],
    )
}

/// The requirements of the inverter's use, `ledare.electromigration.testing.Use`,
/// its lifetime `lifetime` where it states one: field 1 of the message.
fn requirements(lifetime: Option<&Lifetime>) -> Vec<u8> {
    let Some(lifetime) = lifetime else {
        return Vec::new();
    };
    let inner = lifetime.encode_to_vec();
    let mut found = vec![0x0a, u8::try_from(inner.len()).expect("a short lifetime")];
    found.extend(inner);
    found
}

/// A lifetime at `celsius`, at `supplies`.
fn lifetime(celsius: f64, supplies: &[f64]) -> Lifetime {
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

/// The hooks of the loaded inverter's spec, of `found`, 2 um wide (its
/// `ledare.Length`, field 1, nm, 2000), at the use's `lifetime`.
fn hooks_of(found: DataSpec, lifetime: Option<&Lifetime>) -> Result<DataSpecHooks, Raised> {
    DataSpecHooks::new(
        found,
        gf180(),
        loaded(),
        vec![0x08, 0xd0, 0x0f],
        requirements(lifetime),
    )
}

/// The loaded inverter's hooks at a use of 90 °C, at the nominal supply.
fn hooks() -> DataSpecHooks {
    hooks_of(
        data(text("LOADED_BENCH"), text("LOADED_SPEC")),
        Some(&lifetime(90.0, &[1.0])),
    )
    .expect("the hooks")
}

/// Replaces data_spec_test.py's
/// `test_its_class_declares_the_spec_s_hooks_and_messages`, of its hooks:
/// the DC states and the activities, each in the order of their names, as
/// the Python's class finds its hooks, the typical one, and no refusal.
#[test]
fn the_hooks_are_the_specs_in_the_order_of_their_names() {
    let found = hooks();
    let switching = |name: &str, steered: &[&str]| Switching {
        name: name.to_string(),
        steered: steered.iter().map(|input| input.to_string()).collect(),
    };
    assert_eq!(
        found.declared(),
        &DeclaredSpec {
            states: vec![
                State {
                    name: "high".to_string(),
                    typical: false,
                    steered: Some("a".to_string()),
                },
                State {
                    name: "midway".to_string(),
                    typical: true,
                    steered: None,
                },
            ],
            activities: vec![
                switching("cycling", &[]),
                switching("driven", &[]),
                switching("rising", &["a"]),
                switching("stepping", &[]),
            ],
            no_dc_state: None,
            no_activity: None,
            no_steering: None,
        }
    );
    assert_eq!(
        found.declared().declared(),
        [
            "the DC state high",
            "the DC state midway",
            "the activity cycling",
            "the activity driven",
            "the activity rising",
            "the activity stepping",
        ]
    );
    assert_eq!(
        found.declared().typical().map(|s| s.name.as_str()),
        Some("midway")
    );
}

/// Replaces data_spec_test.py's
/// `test_what_doesn_t_read_or_check_is_refused_with_its_place`, of the
/// hooks: a spec that doesn't read is refused at its place; a DC state and
/// an activity of one name are refused, which one class can't declare
/// apart; a bench that doesn't check is refused when a hook's testbench is
/// first built, at its place, which of hooks that `hooks_spec` derived is
/// the derived text's.
#[test]
fn what_doesnt_read_or_check_is_refused_with_its_place() {
    let bench = text("LOADED_BENCH");
    let spec = text("LOADED_SPEC");
    let unread = hooks_of(
        data(
            bench.clone(),
            spec.replacen("dc_states = {", "dc_states = [", 1),
        ),
        None,
    );
    let Err(raised) = unread else {
        panic!("a spec that doesn't read");
    };
    assert_eq!(raised.class, Class::ValueError);
    // Each diagnostic of the parser's at its place, as the hooks
    // extension's `declarations` renders them.
    assert_eq!(
        raised.words,
        [
            "8:17: Python syntax error: Expected an expression or a ']'\n        \"midway\": \
             dc_state(\n                ^\n",
            "13:15: Python syntax error: Expected `,`, found `:`\n        \"high\": dc_state(\n  \
             \x20           ^\n",
            "18:5: Python syntax error: Expected `,`, found `}`\n    },\n    ^\n",
            "18:6: Python syntax error: Expected an expression or a ']'\n    },\n     ^\n",
            "19:16: Python syntax error: Expected `,`, found `=`\n    activities = {\n  \
             \x20            ^\n",
            "51:11: Python syntax error: Expected `,`, found `=`\n    tests = {\n          ^\n",
            "57:1: Python syntax error: Expected `]`, found `)`\n)\n^\n",
        ]
        .map(|diagnostic| format!("{SPEC}:{diagnostic}"))
        .join("\n")
    );
    let shared = hooks_of(
        data(
            bench.clone(),
            spec.replacen("\"rising\": activity(", "\"high\": activity(", 1),
        ),
        None,
    );
    assert_eq!(
        shared.err(),
        Some(Raised::new(
            Class::ValueError,
            format!("{SPEC}: high is a DC state and an activity: name them apart")
        ))
    );
    let unchecked = bench.replacen("\"VA\": vsource(level", "\"VA\": vsource(depth", 1);
    for (hooks, path) in [
        (false, BENCH.to_string()),
        (true, format!("{BENCH} (its hooks' derived text)")),
    ] {
        let mut found = data(unchecked.clone(), spec.clone());
        found.hooks = hooks;
        let made = hooks_of(found, Some(&lifetime(90.0, &[1.0]))).expect("the hooks, unloaded");
        assert!(made.lifetime("//t", "gf180mcuD").is_ok());
        let Err(raised) = made.dc_state("high", &condition_proto(&nominal())) else {
            panic!("a bench that doesn't check");
        };
        assert_eq!(raised.class, Class::ValueError);
        assert_eq!(
            raised.words,
            format!(
                "{path}:38:23: nothing is named depth here: an expression reads the fields of \
                 p(), r(), condition() and schematic(), as p().bias_current, and the names of \
                 the fixture's parameters, level, and the file's formulas, half and edge\n        \
                 \"VA\": vsource(depth, at = (4, 16)),\n                      ^^^^^\n"
            )
        );
    }
}

/// What spec.py's class statement refuses, data_spec.py's `made` refuses
/// as it makes the class, before any hook is built, as the hooks refuse it:
/// DC states of which none is typical, or two; and an activity's period,
/// when the hook is built, that is longer than its transient, as
/// spec.py's `Activity` refuses it.
#[test]
fn a_spec_that_its_class_refuses_is_refused_as_it_is() {
    let bench = text("LOADED_BENCH");
    let spec = text("LOADED_SPEC");
    let made = |spec: String| hooks_of(data(bench.clone(), spec), None).err();
    let typed = |words: &str| Some(Raised::new(Class::TypeError, words));
    // Parameters of a message that no file of the descriptors defines, and
    // no typical state: `made` finds the messages before its class
    // statement checks the states, so the message is refused first.
    let mut unknown = data(bench.clone(), spec.replacen("typical = True,", "", 1));
    unknown.parameters_type = "ledare.Nope".to_string();
    assert_eq!(
        hooks_of(unknown, None).err(),
        Some(Raised::new(
            Class::ValueError,
            "no message ledare.Nope is in the block's descriptors: a spec of data's parameters \
             and requirements are messages of the block's protos"
        ))
    );
    assert_eq!(
        made(spec.replacen("typical = True,", "", 1)),
        typed(
            "loaded declares 2 DC states, high, midway, and none of them typical: mark the one \
             at which its block typically runs, as its tests simulate it, \
             @operating_point(typical=True), a lone state too, as the symmetry test takes the \
             drops there"
        )
    );
    assert_eq!(
        made(spec.replacen(
            "steered = port(\"a\"),\n            doc = \"A steered DC state.\"",
            "typical = True",
            1
        )),
        typed(
            "loaded declares 2 typical DC states, high, midway: one is typical, \
             @operating_point(typical=True), and the others @operating_point()"
        )
    );
    let long = spec.replacen(
        "period = q(\"10 ns\"),\n            steered",
        "period = q(\"30 ns\"),\n            steered",
        1,
    );
    assert_ne!(long, spec);
    let hooked = hooks_of(data(bench.clone(), long), Some(&lifetime(90.0, &[1.0])))
        .expect("the hooks, whose class takes the period");
    assert_eq!(
        hooked
            .activity("rising", &condition_proto(&nominal()))
            .err(),
        Some(Raised::new(
            Class::ValueError,
            "an activity's period, 3e-08 s, is the last of its transient, which stops at 2e-08 \
             s: a period above 0, no longer than the transient"
        ))
    );
    assert!(
        hooked
            .activity("cycling", &condition_proto(&nominal()))
            .is_ok()
    );
}

/// The nominal condition: tt, 27 °C, the nominal supply.
fn nominal() -> Condition {
    Condition {
        corner: "tt".to_string(),
        passive_corner: "tt".to_string(),
        temperature_c: 27.0,
        supply_scale: 1.0,
        vdd: 3.3,
        described: "tt, 27 °C, vdd 3.3 V".to_string(),
    }
}

/// A DC state's testbench is its fixture's at the condition, around the
/// block under test, its input at half of gf180mcuD's 3.3 V; an
/// activity's, its transient's times; and a hook that the spec doesn't
/// declare is refused.
#[test]
fn a_hooks_testbench_is_built_at_its_condition() {
    let found = hooks();
    let at = condition_proto(&nominal());
    let fixture = found.dc_state("midway", &at).expect("the testbench");
    let testbench = fixture.testbench.as_option().expect("its circuit");
    let mut expected = package(
        "",
        vec![
            loaded().modules.remove(0),
            built_module(
                "",
                module::Kind::TESTBENCH,
                vec![ground("gnd")],
                &["a", "gnd", "vdd", "y"],
                vec![instance(
                    "DUT",
                    "loaded",
                    &[("a", "a"), ("vdd", "vdd"), ("vss", "gnd"), ("y", "y")],
                )],
                vec![
                    crate::testing::vsource("VA", "a", "gnd", dc(1.65)),
                    crate::testing::vsource("VDD", "vdd", "gnd", dc(3.3)),
                ],
            ),
        ],
    );
    let digest = circuit::canonical::module_hash(&expected, "").expect("a hash");
    let name = format!("testbench_{}", &digest[..12]);
    expected.modules[1].name.clone_from(&name);
    expected.top = name;
    assert_eq!(
        *testbench,
        circuit::canonical::canonicalize(&expected).expect("canonical")
    );
    let Period {
        stop_s,
        step_s,
        max_step_s,
        period_s,
        ..
    } = found.activity("cycling", &at).expect("the period");
    assert_eq!(
        (stop_s, step_s, max_step_s, period_s),
        (20e-9, 10e-12, Some(10e-12), 10e-9)
    );
    assert_eq!(
        found.dc_state("nope", &at).err(),
        Some(Raised::new(
            Class::ValueError,
            "the spec declares no DC state nope"
        ))
    );
    assert_eq!(
        found.activity("nope", &at).err(),
        Some(Raised::new(
            Class::ValueError,
            "the spec declares no activity nope"
        ))
    );
}

/// What a spec's hooks build at a condition is the same at each of its
/// passive corners, as no expression of a bench or a spec reads one
/// (ledare/spec/runner/scope.rs), on which a sign-off pool relies where it
/// stores one entry for the conditions that differ only in their passive
/// corner (layout_pool.rs's `pooled`): each DC state's testbench, and each
/// activity's period, its testbench, its transient and its period's start
/// and stop, at every MOSFET corner.
#[test]
fn a_hooks_bench_is_the_same_at_each_passive_corner() {
    let found = hooks();
    for corner in ["tt", "ff", "ss"] {
        let typical = Condition {
            corner: corner.to_string(),
            ..nominal()
        };
        let state = found
            .dc_state("midway", &condition_proto(&typical))
            .expect("the testbench");
        let period = found
            .activity("cycling", &condition_proto(&typical))
            .expect("the period");
        for passive_corner in ["ll", "hh", "hl", "lh"] {
            let at = condition_proto(&Condition {
                passive_corner: passive_corner.to_string(),
                ..typical.clone()
            });
            assert_eq!(
                found.dc_state("midway", &at).as_ref(),
                Ok(&state),
                "{corner}, {passive_corner}"
            );
            assert_eq!(
                found.activity("cycling", &at).as_ref(),
                Ok(&period),
                "{corner}, {passive_corner}"
            );
        }
    }
}

/// The use's lifetime is found by its type among its requirements' fields;
/// requirements that don't set it are refused, naming the target and the
/// PDK, as the RequirementError that use_of records says it.
#[test]
fn the_lifetime_is_found_by_its_type() {
    assert_eq!(
        hooks().lifetime("//t", "gf180mcuD"),
        Ok(lifetime(90.0, &[1.0]))
    );
    let unset = hooks_of(data(text("LOADED_BENCH"), text("LOADED_SPEC")), None).expect("hooks");
    assert_eq!(
        unset.lifetime("//t", "gf180mcuD"),
        Err(
            "//t on gf180mcuD: its requirements don't set lifetime, the junction temperature \
             at which its use's chip runs for its lifetime and the supplies that it runs at, \
             which the electromigration and voltage checks need"
                .to_string()
        )
    );
}

/// A spec's hooks given by hand, as a test of a planner may give them.
struct Given {
    declared: DeclaredSpec,
    lifetime: Result<Lifetime, String>,
}

impl HooksSource for Given {
    fn declared(&self) -> &DeclaredSpec {
        &self.declared
    }

    fn lifetime(&self, _: &str, _: &str) -> Result<Lifetime, String> {
        self.lifetime.clone()
    }

    fn dc_state(&self, name: &str, _: &compile::Condition) -> Result<compile::Fixture, Raised> {
        Err(Raised::new(
            Class::ValueError,
            format!("no testbench {name}"),
        ))
    }

    fn activity(&self, name: &str, _: &compile::Condition) -> Result<Period, Raised> {
        Err(Raised::new(Class::ValueError, format!("no period {name}")))
    }
}

/// Hooks of one DC state, at a use of `lifetime`.
fn given(lifetime: Result<Lifetime, String>) -> Given {
    Given {
        declared: DeclaredSpec {
            states: vec![State {
                name: "fed".to_string(),
                typical: true,
                steered: None,
            }],
            ..Default::default()
        },
        lifetime,
    }
}

/// Every MOSFET corner with every passive corner, written out here, the
/// typical ones first, at each of the use's supplies, its scale and its
/// supply in volts as a condition describes it, at 90 °C on gf180mcuD,
/// whose nominal supply is 3.3 V.
fn stated(supplies: &[(f64, f64, &str)]) -> Vec<UseCondition> {
    let mut found = Vec::new();
    for corner in ["tt", "ff", "ss", "fs", "sf"] {
        for passive in ["tt", "ll", "hh", "hl", "lh"] {
            for &(scale, vdd, written) in supplies {
                let described = if passive == "tt" {
                    format!("{corner}, 90 °C, vdd {written} V")
                } else {
                    format!("{corner}, passives {passive}, 90 °C, vdd {written} V")
                };
                found.push(UseCondition {
                    corner: corner.to_string(),
                    passive_corner: passive.to_string(),
                    temperature_c: 90.0,
                    supply_scale: scale,
                    supply_class: "core".to_string(),
                    vdd,
                    described,
                    ..Default::default()
                });
            }
        }
    }
    found
}

/// The conditions of the use, as the readings record them
/// (simulation.py's `use_of`, whose own cases simulation_test.py holds and
/// step 7c ports): every corner with every passive corner at each supply,
/// as stated; the lifetime's error where it states none; none of a spec
/// that declares no hook.
#[test]
fn the_uses_conditions_are_every_corners_at_its_supplies() {
    let pdk = gf180();
    let two = given(Ok(lifetime(90.0, &[1.0, 1.1])));
    assert_eq!(
        use_of(&two, "//t", &pdk),
        Ok(Some(Use {
            lifetime_error: None,
            temperature_c: 90.0,
            conditions: stated(&[(1.0, 3.3, "3.3"), (1.1, 3.3 * 1.1, "3.63")]),
            ..Default::default()
        }))
    );
    let without = given(Err("no lifetime".to_string()));
    assert_eq!(
        use_of(&without, "//t", &pdk),
        Ok(Some(Use {
            lifetime_error: Some("no lifetime".to_string()),
            ..Default::default()
        }))
    );
    let none = Given {
        declared: DeclaredSpec::default(),
        lifetime: Ok(lifetime(90.0, &[1.0])),
    };
    assert_eq!(use_of(&none, "//t", &pdk), Ok(None));
    assert_eq!(
        use_of(&hooks(), "//t", &pdk),
        Ok(Some(Use {
            temperature_c: 90.0,
            conditions: stated(&[(1.0, 3.3, "3.3")]),
            ..Default::default()
        }))
    );
}

/// The conditions that the check simulates are the use's, held to the
/// PDK's limits: refused where the PDK gives none, where the use states no
/// lifetime, and where no limits cover its temperature; none of a spec
/// that declares no hook.
#[test]
fn conditions_of_holds_the_use_to_the_pdks_limits() {
    let pdk = gf180();
    let tech = tech::Tech::new(pdk.clone()).expect("gf180mcuD's rules");
    let held: Vec<Condition> = stated(&[(1.0, 3.3, "3.3")])
        .into_iter()
        .map(|c| Condition {
            corner: c.corner,
            passive_corner: c.passive_corner,
            temperature_c: c.temperature_c,
            supply_scale: c.supply_scale,
            vdd: c.vdd,
            described: c.described,
        })
        .collect();
    assert_eq!(conditions_of(&hooks(), &tech, "//t", &pdk), Ok(held));
    assert_eq!(
        conditions_of(&given(Err("no lifetime".to_string())), &tech, "//t", &pdk),
        Err(Failure::Reported("no lifetime".to_string()))
    );
    let none = Given {
        declared: DeclaredSpec::default(),
        lifetime: Err("unread".to_string()),
    };
    assert_eq!(conditions_of(&none, &tech, "//t", &pdk), Ok(vec![]));
    let hot = conditions_of(&given(Ok(lifetime(300.0, &[1.0]))), &tech, "//t", &pdk);
    let Err(Failure::Reported(words)) = hot else {
        panic!("a use that no limits cover: {hot:?}");
    };
    assert_eq!(
        words,
        "no source covers gf180mcuD at 300 °C: its electromigration limits are tabulated at \
         85, 110, 125 °C, and a limit is never extrapolated"
    );
    let mut bare = pdk.clone();
    bare.signoff.get_or_insert_default().electromigration = MessageField::none();
    let unlimited = tech::Tech::new(bare.clone()).expect("gf180mcuD's rules");
    assert_eq!(
        conditions_of(&hooks(), &unlimited, "//t", &bare),
        Err(Failure::Reported(
            "//t on gf180mcuD: gf180mcuD's descriptor gives no electromigration limits, which \
             the check holds the layout's wires and cuts to: give it its sources' limits \
             (`electromigration` in the descriptor, ElectromigrationRules in \
             ledare/pdk/pdk.proto)"
                .to_string()
        ))
    );
}

/// A condition as the deck compiler takes it: its corners, its temperature
/// in °C and its supply's scale, of the core devices' supply, and nothing
/// else.
#[test]
fn a_condition_as_the_deck_compiler_takes_it() {
    let quantity = |value: f64, unit: &str| {
        MessageField::some(Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
    };
    let mut hot = nominal();
    hot.corner = "ss".to_string();
    hot.passive_corner = "hl".to_string();
    hot.temperature_c = 125.0;
    hot.supply_scale = 1.1;
    assert_eq!(
        condition_proto(&hot),
        compile::Condition {
            corner: "ss".to_string(),
            passive_corner: "hl".to_string(),
            temperature: quantity(125.0, "degC"),
            supply_scale: quantity(1.1, "1"),
            supply_class: "core".to_string(),
            ..Default::default()
        }
    );
}
