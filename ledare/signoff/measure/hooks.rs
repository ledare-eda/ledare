// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A block's spec as sign-off's own measurements read it: what it declares,
//! its DC states and activities and its refusals (`DeclaredSpec`), each
//! hook's testbench at a condition and the use's lifetime (`HooksSource`),
//! of a spec of data's hooks (`DataSpecHooks`, the crate `spec_fixtures`'
//! hooks on a `ledare.spec.DataSpec` with the block's own circuit, PDK,
//! parameters and requirements, as ledare/spec/data_spec.py's class reads
//! them); and the conditions of the block's use, at which the
//! electromigration check simulates its hooks (`use_of`, `conditions_of`,
//! as ledare/signoff/electromigration/use.py gives them), each as the
//! deck compiler takes it (`condition_proto`).

use std::cell::OnceCell;

use buffa::MessageField;
use buffa_descriptor::generated::descriptor::DescriptorProto;
use circuit_rust_proto::ledare::Package;
use data_spec_rust_proto::ledare::spec::DataSpec;
use ledare_literals::quoted;
use ledare_params::{Schema, extract_lifetime};
use parameters_rust_proto::ledare::Lifetime;
use pdk_rust_proto::ledare::Pdk;
use python_format::{format_g, is_space};
use quantity_rust_proto::ledare::Quantity;
use readings_rust_proto::ledare::pool_readings::{Condition as UseCondition, Use};
use signoff_readings::{
    Class, Condition, Failure, Raised, declared_names, describe, held_conditions, nominal_supply,
};
use spec_fixtures::BlockUnderTest;
use spec_fixtures::compile;
use spec_fixtures::conditions::{ALL_CORNERS, ALL_PASSIVE_CORNERS, SUPPLY_CLASS};
use spec_fixtures::hooks::Hooks;
pub use spec_fixtures::hooks::Period;
use spec_fixtures::load::{Block, Loaded, Text, loaded};
use spec_format::model::Spec;
use spec_format::{FileDescriptorSet, MeasurementType, read_spec};
use tech::Tech;

/// A `ValueError` of `words`.
fn refused(words: impl Into<String>) -> Raised {
    Raised::new(Class::ValueError, words)
}

/// A DC state that a spec declares: its name, whether it is the typical
/// state, where the symmetry test takes the drops, and the input that it
/// holds above its mirror image, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct State {
    pub name: String,
    pub typical: bool,
    pub steered: Option<String>,
}

/// An activity that a spec declares: its name and the inputs that its
/// period holds above their mirror images.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Switching {
    pub name: String,
    pub steered: Vec<String>,
}

/// What a spec declares that sign-off's checks read: its DC states and its
/// activities, each in the order of their names, as the Python's class
/// finds its hooks among its attributes, sorted (spec.py's `dc_states` and
/// `activities`, which the planners and the readings follow), and why it
/// declares none of either and why its use holds no input above its mirror
/// image, each `None` where it gives none (the hooks extension's
/// `declarations`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeclaredSpec {
    pub states: Vec<State>,
    pub activities: Vec<Switching>,
    pub no_dc_state: Option<String>,
    pub no_activity: Option<String>,
    pub no_steering: Option<String>,
}

impl DeclaredSpec {
    /// What `spec`, a spec file's model, declares.
    pub fn of(spec: &Spec) -> DeclaredSpec {
        let why = |reason: Option<&spec_format::model::Reason>| reason.map(|r| r.why.clone());
        let mut states: Vec<State> = spec
            .dc_states
            .iter()
            .map(|state| State {
                name: state.name.clone(),
                typical: state.typical,
                steered: state.steered.as_option().map(|found| found.name.clone()),
            })
            .collect();
        states.sort_by(|a, b| a.name.cmp(&b.name));
        let mut activities: Vec<Switching> = spec
            .activities
            .iter()
            .map(|found| Switching {
                name: found.name.clone(),
                steered: found
                    .steered
                    .iter()
                    .map(|input| input.name.clone())
                    .collect(),
            })
            .collect();
        activities.sort_by(|a, b| a.name.cmp(&b.name));
        DeclaredSpec {
            states,
            activities,
            no_dc_state: why(spec.no_dc_state.as_option()),
            no_activity: why(spec.no_activity.as_option()),
            no_steering: why(spec.no_steering.as_option()),
        }
    }

    /// What it declares, for people: its DC states and its activities, by
    /// their names (simulation.py's `declared`).
    pub fn declared(&self) -> Vec<String> {
        let states: Vec<&str> = self.states.iter().map(|s| s.name.as_str()).collect();
        let activities: Vec<&str> = self.activities.iter().map(|a| a.name.as_str()).collect();
        declared_names(&states, &activities)
    }

    /// The typical DC state, where the symmetry test takes the drops; none
    /// where the spec declares no DC state.
    pub fn typical(&self) -> Option<&State> {
        self.states.iter().find(|state| state.typical)
    }
}

/// A block's spec, as the planners of sign-off's own measurements read it:
/// what it declares, its use's lifetime, and each hook's testbench at a
/// condition, which places the block under test once. A spec of data's is
/// `DataSpecHooks`; a test may give its own.
pub trait HooksSource {
    /// What the spec declares.
    fn declared(&self) -> &DeclaredSpec;

    /// The use's lifetime, of `target` on `pdk`, found by its type among
    /// the requirements' fields (requirements.py's `lifetime`), or the words
    /// of the RequirementError that it raises.
    fn lifetime(&self, target: &str, pdk: &str) -> Result<Lifetime, String>;

    /// The testbench of the DC state `name` at `condition`.
    fn dc_state(
        &self,
        name: &str,
        condition: &compile::Condition,
    ) -> Result<compile::Fixture, Raised>;

    /// The period of the activity `name` at `condition`: its testbench and
    /// its transient.
    fn activity(&self, name: &str, condition: &compile::Condition) -> Result<Period, Raised>;
}

/// The hooks of a spec of data, `DataSpec`, of one block under test: its
/// circuit, its PDK, its parameters and its use's requirements, each
/// message's bytes, as the planner reads them. Its bench and spec are
/// loaded and checked when a hook's testbench is first built, as
/// data_spec.py's class builds the hooks' crate's then.
pub struct DataSpecHooks {
    found: DataSpec,
    bench_path: String,
    spec_path: String,
    declared: DeclaredSpec,
    pdk: Pdk,
    dut: Package,
    parameters: Vec<u8>,
    requirements: Vec<u8>,
    loaded: OnceCell<Result<Loaded, Raised>>,
}

impl DataSpecHooks {
    /// The hooks of `found` of the block under test `dut` on `pdk`, of its
    /// parameters and its requirements, each message's bytes; refused, as
    /// data_spec.py's `made` refuses its class, in its order: a spec that
    /// doesn't read, each diagnostic at its place; a DC state and an
    /// activity of one name; a hook that its decorator refuses
    /// (`decorated`); parameters or requirements of a message that no file
    /// of its descriptors defines (`message`); and hooks and refusals that
    /// its class statement refuses (`answered`). Of hooks that `hooks_spec` derived of
    /// a checked spec (`DataSpec.hooks`), an error at a place names the
    /// derived text and the source file.
    pub fn new(
        found: DataSpec,
        pdk: Pdk,
        dut: Package,
        parameters: Vec<u8>,
        requirements: Vec<u8>,
    ) -> Result<DataSpecHooks, Raised> {
        let (bench_path, spec_path) = if found.hooks {
            (
                format!("{} (its hooks' derived text)", found.bench_path),
                format!("{} (its hooks' derived text)", found.spec_path),
            )
        } else {
            (found.bench_path.clone(), found.spec_path.clone())
        };
        let spec = read_spec(&found.spec).map_err(|diagnostics| {
            refused(
                diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(&spec_path, &found.spec))
                    .collect::<Vec<_>>()
                    .join("\n"),
            )
        })?;
        let declared = DeclaredSpec::of(&spec);
        let mut both: Vec<&str> = declared
            .states
            .iter()
            .map(|state| state.name.as_str())
            .filter(|name| declared.activities.iter().any(|a| a.name == *name))
            .collect();
        both.sort_unstable();
        both.dedup();
        if !both.is_empty() {
            return Err(refused(format!(
                "{}: {} is a DC state and an activity: name them apart",
                found.spec_path,
                both.join(", ")
            )));
        }
        let stem = std::path::Path::new(&found.spec_path)
            .file_stem()
            .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned());
        decorated(&spec)?;
        for full_name in [&found.parameters_type, &found.requirements_type] {
            message(full_name, &found.descriptors)?;
        }
        answered(&spec, &stem)?;
        Ok(DataSpecHooks {
            found,
            bench_path,
            spec_path,
            declared,
            pdk,
            dut,
            parameters,
            requirements,
            loaded: OnceCell::new(),
        })
    }

    /// The bench and the spec, loaded and checked against the block's
    /// messages and the condition's, the types' descriptions and the ports
    /// of the block under test, once (the hooks extension's `Hooks`).
    fn loaded(&self) -> Result<&Loaded, Raised> {
        self.loaded
            .get_or_init(|| {
                let found = &self.found;
                let types = found
                    .types
                    .iter()
                    .map(|kind| MeasurementType::from_description(&kind.name, &kind.description))
                    .collect::<Result<Vec<_>, String>>()
                    .map_err(refused)?;
                let descriptors = build_decode::decode::<FileDescriptorSet>(&found.descriptors)
                    .map_err(|e| refused(format!("the descriptors doesn't decode: {e}")))?;
                let block = BlockUnderTest {
                    pdk: MessageField::some(self.pdk.clone()),
                    dut: MessageField::some(compile::Fixture {
                        testbench: MessageField::some(self.dut.clone()),
                        ..Default::default()
                    }),
                    parameters: self.parameters.clone(),
                    requirements: self.requirements.clone(),
                    // Its source schematic, which `schematic()` reads: the
                    // block under test itself, a schematic's circuit.
                    schematic: MessageField::some(self.dut.clone()),
                    ..Default::default()
                };
                loaded(
                    Text {
                        path: &self.bench_path,
                        text: &found.bench,
                    },
                    Text {
                        path: &self.spec_path,
                        text: &found.spec,
                    },
                    Block {
                        block,
                        descriptors,
                        parameters_type: found.parameters_type.clone(),
                        requirements_type: found.requirements_type.clone(),
                        types,
                    },
                )
                .map_err(|errors| refused(errors.join("\n")))
            })
            .as_ref()
            .map_err(Clone::clone)
    }
}

impl HooksSource for DataSpecHooks {
    fn declared(&self) -> &DeclaredSpec {
        &self.declared
    }

    fn lifetime(&self, target: &str, pdk: &str) -> Result<Lifetime, String> {
        let found = &self.found;
        let schema = Schema::from_descriptor_sets(&[&found.descriptors]).map_err(|e| e.0)?;
        let requirements = schema
            .decode_message(&found.requirements_type, &self.requirements)
            .map_err(|e| e.0)?;
        let bytes = extract_lifetime(&schema, &requirements, target, pdk).map_err(|e| e.0)?;
        build_decode::decode::<Lifetime>(&bytes)
            .map_err(|e| format!("the lifetime doesn't decode: {e}"))
    }

    fn dc_state(
        &self,
        name: &str,
        condition: &compile::Condition,
    ) -> Result<compile::Fixture, Raised> {
        let loaded = self.loaded()?;
        Hooks { loaded }.dc_state(name, condition).map_err(refused)
    }

    fn activity(&self, name: &str, condition: &compile::Condition) -> Result<Period, Raised> {
        let loaded = self.loaded()?;
        let period = Hooks { loaded }
            .activity(name, condition)
            .map_err(refused)?;
        // An activity's period is the last of its transient (spec.py's
        // `Activity`).
        if !(0.0 < period.period_s && period.period_s <= period.stop_s) {
            return Err(refused(format!(
                "an activity's period, {} s, is the last of its transient, which stops at {} s: \
                 a period above 0, no longer than the transient",
                format_g(period.period_s),
                format_g(period.stop_s)
            )));
        }
        Ok(period)
    }
}

/// Where spec.py says why hooks are declared, as its refusals cite it.
const RULE: &str = "decisions/specs.md, \"The hooks that a check reads are declared, ...\"";

/// `text` without Python's whitespace about it (`str.strip`).
fn stripped(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// The inputs that a hook's `steered` names, each refused as spec.py's
/// `_inputs` refuses it: a blank one, then one named twice, its tuple of
/// `hook`'s words as Python writes a tuple of strs.
fn inputs(steered: &[String], hook: &str, tuple: bool) -> Result<(), Raised> {
    for name in steered {
        if stripped(name).is_empty() {
            return Err(refused(format!(
                "{hook}(steered=...) names an input port, not {}",
                quoted(name)
            )));
        }
    }
    let unique: std::collections::HashSet<&String> = steered.iter().collect();
    if unique.len() < steered.len() {
        let written: Vec<String> = steered.iter().map(|name| quoted(name)).collect();
        let shown = match (tuple, written.as_slice()) {
            (false, [one]) => one.clone(),
            (true, [one]) => format!("({one},)"),
            _ => format!("({})", written.join(", ")),
        };
        return Err(refused(format!(
            "{hook}(steered={shown}) names an input twice"
        )));
    }
    Ok(())
}

/// What spec.py's decorators refuse of the hooks that `spec` declares, as
/// data_spec.py's `made` decorates them, a ValueError: each DC state's and
/// then each activity's, in the file's order.
fn decorated(spec: &Spec) -> Result<(), Raised> {
    for state in &spec.dc_states {
        let steered = state.steered.as_option().map(|found| found.name.clone());
        if let (true, Some(steered)) = (state.typical, &steered) {
            return Err(refused(format!(
                "@operating_point(typical=True, steered={}): the typical state is where the \
                 block typically runs, where the symmetry test takes the drops, and steered, its \
                 pair's tail runs through one side; declare the steered state beside it",
                quoted(steered)
            )));
        }
        if let Some(steered) = steered {
            inputs(&[steered], "@operating_point", false)?;
        }
    }
    for activity in &spec.activities {
        let steered: Vec<String> = activity
            .steered
            .iter()
            .map(|input| input.name.clone())
            .collect();
        inputs(&steered, "@activity", true)?;
    }
    Ok(())
}

/// The full names of `messages`, of a file of `prefix`, and of those nested
/// in them (data_spec.py's `_names`).
fn names_of(prefix: &str, messages: &[DescriptorProto], into: &mut Vec<String>) {
    for message in messages {
        let name = format!("{prefix}{}", message.name.as_deref().unwrap_or(""));
        into.push(name.clone());
        names_of(&format!("{name}."), &message.nested_type, into);
    }
}

/// Refused, as data_spec.py's `_message` refuses it, where no file of
/// `descriptors`, a `FileDescriptorSet`'s bytes, defines the message
/// `full_name`: the block's parameters' or its requirements', which `made`
/// finds after it decorates the hooks and before the class statement
/// checks them. (The Python finds a message that something has imported
/// already without its file; a spec of data's descriptors hold every file
/// of its messages.)
fn message(full_name: &str, descriptors: &[u8]) -> Result<(), Raised> {
    let files = build_decode::decode::<FileDescriptorSet>(descriptors)
        .map_err(|e| Raised::new(Class::DecodeError, e.to_string()))?;
    let defined = files.file.iter().any(|file| {
        let prefix = match file.package.as_deref() {
            Some(package) if !package.is_empty() => format!("{package}."),
            _ => String::new(),
        };
        let mut names = Vec::new();
        names_of(&prefix, &file.message_type, &mut names);
        names.iter().any(|name| name == full_name)
    });
    if !defined {
        return Err(refused(format!(
            "no message {full_name} is in the block's descriptors: a spec of data's parameters \
             and requirements are messages of the block's protos"
        )));
    }
    Ok(())
}

/// What a spec's class statement refuses of the hooks and the refusals that
/// `spec`, a spec file of the stem `name`, declares, as spec.py refuses
/// them, in its order: a refusal without a reason, a ValueError; then, a
/// TypeError, a question answered neither way, or both, steered hooks
/// beside `no_steering`, and DC states not exactly one of them typical.
fn answered(spec: &Spec, name: &str) -> Result<(), Raised> {
    let typed = |words: String| Raised::new(Class::TypeError, words);
    fn why(reason: Option<&spec_format::model::Reason>) -> Option<&str> {
        reason.map(|r| r.why.as_str())
    }
    let (no_dc_state, no_activity, no_steering) = (
        why(spec.no_dc_state.as_option()),
        why(spec.no_activity.as_option()),
        why(spec.no_steering.as_option()),
    );
    for (keyword, reason, what) in [
        (
            "no_operating_point",
            no_dc_state,
            "why the block has no DC state",
        ),
        ("no_activity", no_activity, "why the block has no activity"),
        (
            "no_steering",
            no_steering,
            "why the block's use holds no input above its mirror image",
        ),
    ] {
        if reason.is_some_and(|reason| stripped(reason).is_empty()) {
            return Err(refused(format!("{name}: {keyword} needs a reason, {what}")));
        }
    }
    let declared = DeclaredSpec::of(spec);
    let states: Vec<&str> = declared.states.iter().map(|s| s.name.as_str()).collect();
    let switching: Vec<&str> = declared
        .activities
        .iter()
        .map(|a| a.name.as_str())
        .collect();
    let mut unanswered = Vec::new();
    if states.is_empty() && no_dc_state.is_none() {
        unanswered.push(format!(
            "whether its block has DC states, which checks of its layout read (the symmetry \
             test's drops, at the typical one, and the electromigration test's currents): \
             decorate each method that builds a testbench of the block at one, (self, \
             condition: Condition) -> Block, with @operating_point(), the typical one \
             @operating_point(typical=True) (from ledare.spec.spec), or give its class statement \
             the keyword no_operating_point=\"why it has none\", class {name}(Spec[...], \
             no_operating_point=...)"
        ));
    }
    if switching.is_empty() && no_activity.is_none() {
        unanswered.push(format!(
            "whether its block switches, which the electromigration test reads: decorate each \
             method that builds a period of its activity, (self, condition: Condition) -> \
             Activity, with @activity (from ledare.spec.spec), or give its class statement the \
             keyword no_activity=\"why it has none\", class {name}(Spec[...], no_activity=...)"
        ));
    }
    if !unanswered.is_empty() {
        let said: Vec<String> = unanswered
            .iter()
            .map(|item| format!("{name} doesn't say {item}"))
            .collect();
        return Err(typed(format!("{} ({RULE})", said.join("; "))));
    }
    if let (false, Some(reason)) = (states.is_empty(), no_dc_state) {
        return Err(typed(format!(
            "{name} declares DC states ({}) and refuses them, no_operating_point={}: a block has \
             DC states or it has none",
            states.join(", "),
            quoted(reason)
        )));
    }
    if let (false, Some(reason)) = (switching.is_empty(), no_activity) {
        return Err(typed(format!(
            "{name} declares activities ({}) and refuses them, no_activity={}: a block switches \
             or it doesn't",
            switching.join(", "),
            quoted(reason)
        )));
    }
    let mut steered: Vec<&str> = declared
        .states
        .iter()
        .filter(|s| s.steered.is_some())
        .map(|s| s.name.as_str())
        .chain(
            declared
                .activities
                .iter()
                .filter(|a| !a.steered.is_empty())
                .map(|a| a.name.as_str()),
        )
        .collect();
    steered.sort_unstable();
    if let (false, Some(reason)) = (steered.is_empty(), no_steering) {
        return Err(typed(format!(
            "{name} marks hooks steered ({}) and says that its use holds no input apart, \
             no_steering={}: its use holds an input above its mirror image or it doesn't",
            steered.join(", "),
            quoted(reason)
        )));
    }
    let typical: Vec<&str> = declared
        .states
        .iter()
        .filter(|s| s.typical)
        .map(|s| s.name.as_str())
        .collect();
    if typical.len() > 1 {
        return Err(typed(format!(
            "{name} declares {} typical DC states, {}: one is typical, \
             @operating_point(typical=True), and the others @operating_point()",
            typical.len(),
            typical.join(", ")
        )));
    }
    if !states.is_empty() && typical.is_empty() {
        return Err(typed(format!(
            "{name} declares {} DC state{}, {}, and none of them typical: mark the one at which \
             its block typically runs, as its tests simulate it, @operating_point(typical=True), \
             a lone state too, as the symmetry test takes the drops there",
            states.len(),
            if states.len() > 1 { "s" } else { "" },
            states.join(", ")
        )));
    }
    Ok(())
}

/// The conditions of `source`'s use, `target`'s on `pdk`, apart from the
/// PDK's limits, as the readings record them (simulation.py's `use_of`):
/// every MOSFET corner with every corner of the resistors and capacitors,
/// the typical ones first, at each supply that the use states, as it states
/// it (`use_supplies`, which the PDK's cap never lowers; the lifetime holds
/// them apart, so none is made one with another there), at the junction
/// temperature that it states; or why the use states no lifetime. None
/// where the spec declares no DC state and no activity.
pub fn use_of(source: &dyn HooksSource, target: &str, pdk: &Pdk) -> Result<Option<Use>, Raised> {
    if source.declared().declared().is_empty() {
        return Ok(None);
    }
    let lifetime = match source.lifetime(target, &pdk.name) {
        Ok(found) => found,
        Err(words) => {
            return Ok(Some(Use {
                lifetime_error: Some(words),
                ..Default::default()
            }));
        }
    };
    let temperature = lifetime
        .temperature
        .as_option()
        .cloned()
        .unwrap_or_default();
    let celsius = quantity::value_in(&temperature, "degC")
        .map_err(|e| Raised::new(Class::QuantityError, e.to_string()))?;
    let nominal = nominal_supply(pdk, SUPPLY_CLASS)?;
    let mut conditions = Vec::new();
    for corner in ALL_CORNERS {
        for passive_corner in ALL_PASSIVE_CORNERS {
            for &supply_scale in &lifetime.supply_scales {
                let vdd = nominal * supply_scale;
                conditions.push(UseCondition {
                    corner: corner.to_string(),
                    passive_corner: passive_corner.to_string(),
                    temperature_c: celsius,
                    supply_scale,
                    supply_class: SUPPLY_CLASS.to_string(),
                    vdd,
                    described: describe(corner, passive_corner, celsius, vdd),
                    ..Default::default()
                });
            }
        }
    }
    Ok(Some(Use {
        lifetime_error: None,
        temperature_c: celsius,
        conditions,
        ..Default::default()
    }))
}

/// The conditions at which the electromigration check simulates the DC
/// states and the activities that `source` declares (`use_of`), held to
/// `tech`'s limits, `pdk`'s, as each check that reads the pool holds its
/// readings' to its own (simulation.py's `conditions_of`, readings.py's
/// `held_conditions`): none where the spec declares neither. Reports a PDK
/// whose descriptor gives no limits, a use that states no lifetime, and one
/// that no limits cover.
pub fn conditions_of(
    source: &dyn HooksSource,
    tech: &Tech,
    target: &str,
    pdk: &Pdk,
) -> Result<Vec<Condition>, Failure> {
    let found = use_of(source, target, pdk)?;
    held_conditions(found.as_ref(), tech, target, pdk)
}

/// A quantity of `value` in `unit`.
fn quantity_of(value: f64, unit: &str) -> Quantity {
    Quantity {
        value: Some(value),
        unit: Some(unit.to_string()),
        ..Default::default()
    }
}

/// `condition`, of the use's supply class, as the deck compiler takes it
/// and a hook's testbench is built at it (protocol.py's `condition_proto`):
/// its corners, its temperature in °C and its supply's scale, without a
/// sample, a gradient, an axis of the block's own or an estimate.
pub fn condition_proto(condition: &Condition) -> compile::Condition {
    compile::Condition {
        corner: condition.corner.clone(),
        passive_corner: condition.passive_corner.clone(),
        temperature: MessageField::some(quantity_of(condition.temperature_c, "degC")),
        supply_scale: MessageField::some(quantity_of(condition.supply_scale, "1")),
        supply_class: SUPPLY_CLASS.to_string(),
        ..Default::default()
    }
}

#[cfg(test)]
#[path = "hooks_tests.rs"]
mod tests;
