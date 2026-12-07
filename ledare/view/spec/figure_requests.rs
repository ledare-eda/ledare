// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes the show calls of a spec view's check, a file a type, of each
//! type that shows (`Description.shows`, of `--type`'s description; an
//! empty file of the others): of each call whose id ends with `/0`
//! (non-sample calls, plus sample 0 of a Monte Carlo or gradient population,
//! whose sessions may simulate with mismatch models), what its extraction
//! was given, from the pool's last plan and its results as the runner's
//! `extract` gives them (`spec_runner::rounds::extractions`), with each
//! analysis's result naming its plot and each series its vector there,
//! holding no value, and the result that its extraction gave
//! (`extracted.binpb`), validated against the call's declared result type and
//! every `ledare.Quantity` field's stated `(ledare.dimension)` unit through
//! `spec_runner::figures::decode_result`. Calls whose extraction fails
//! validation are omitted so no unchecked result reaches `show`.
//!
//! ```text
//! figure_requests --plan=<plan.binpb>
//!     --first=<type>=<requests.binpb>...
//!     --first-inputs=<type>=<compile_inputs.binpb>...
//!     [--compiled=<compiled.binpb>]... [--simulations=<simulations.binpb>]...
//!     [--results=<set>=<dir>]...
//!     [--descriptors=<descriptors.binpb>]...
//!     --extracted=<extracted.binpb> --type=<type>=<description.binpb>...
//!     --requests=<type>=<show_requests.binpb>...
//! ```
//!
//! A spec view's rule runs it, and each type's program on its calls with the
//! same results' directories in the same order, so that no check runs them
//! (ledare/ledare.bzl, `_view_figures`). It reads only the results of the
//! calls of the types that it writes calls of.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use buffa::{Message, UnknownFieldData, UnknownFields};
use buffa_descriptor::DescriptorPool;
use preparation_rust_proto::ledare::spec::Preparation;
use spec_format::{FileDescriptorSet, MeasurementType};
use spec_runner::encode::requests_bytes;
use spec_runner::figures::{DeclaredResult, ExpectedResults, decode_result};
use spec_runner::protocol::request::Call;
use spec_runner::protocol::response::Outcome;
use spec_runner::protocol::{CompileInputs, Requests, Responses, Show};
use spec_runner::rounds::{First, extractions};
use spec_runner::stages::Stages;

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn decoded<M: Message + Default>(path: &str) -> Result<M, String> {
    build_decode::decode(&read(path)?).map_err(|error| format!("{path}: {error}"))
}

/// Whether a type's description says that it shows: its field `shows`, 8,
/// read as the checker reads a description's fields, by number
/// (spec_format's `MeasurementType::from_description`).
fn shows(description: &[u8]) -> Result<bool, String> {
    let fields = UnknownFields::decode_from_slice(description)
        .map_err(|error| format!("a description doesn't decode: {error}"))?;
    Ok(fields.into_iter().any(
        |field| matches!((field.number, field.data), (8, UnknownFieldData::Varint(v)) if v != 0),
    ))
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    run_with_args(&args)
}

fn run_with_args(args: &[String]) -> Result<(), String> {
    let mut given: Vec<(String, String)> = Vec::new();
    for argument in args {
        let (flag, value) = argument
            .split_once('=')
            .ok_or_else(|| format!("{argument}: unknown argument"))?;
        given.push((flag.to_string(), value.to_string()));
    }
    let all = |flag: &str| -> Vec<&str> {
        given
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect()
    };
    let one = |flag: &str| -> Result<&str, String> {
        match all(flag).as_slice() {
            [one] => Ok(one),
            _ => Err(format!("{flag} is given once")),
        }
    };
    let named = |flag: &str| -> Result<BTreeMap<String, String>, String> {
        all(flag)
            .into_iter()
            .map(|value| {
                value
                    .split_once('=')
                    .map(|(name, path)| (name.to_string(), path.to_string()))
                    .ok_or_else(|| format!("{flag}={value} isn't {flag}=<type>=<path>"))
            })
            .collect()
    };
    let plan: Preparation = decoded(one("--plan")?)?;
    let mut calls = BTreeMap::new();
    for (name, path) in named("--first")? {
        calls.insert(name, decoded::<Requests>(&path)?);
    }
    let mut compile_inputs = BTreeMap::new();
    for (name, path) in named("--first-inputs")? {
        compile_inputs.insert(name, decoded::<CompileInputs>(&path)?);
    }
    let requested = named("--requests")?;
    let mut showing = BTreeSet::new();
    let mut types_by_name: BTreeMap<String, MeasurementType> = BTreeMap::new();
    for (name, path) in named("--type")? {
        let bytes = read(&path)?;
        if shows(&bytes)? {
            showing.insert(name.clone());
        }
        let described = MeasurementType::from_description(&name, &bytes)?;
        types_by_name.insert(name, described);
    }
    let mut pool = DescriptorPool::default();
    for path in all("--descriptors") {
        let set: FileDescriptorSet = decoded(path)?;
        pool.add_file_descriptor_set(set)
            .map_err(|error| format!("{path}: {error}"))?;
    }
    for (name, described) in &types_by_name {
        pool.add_file_descriptor_set(described.descriptors.clone())
            .map_err(|error| format!("{name}'s descriptors: {error}"))?;
    }
    let pool = Arc::new(pool);
    // Map each call's `(test, measure)` to the result message its measurement
    // type declares, so every packed extraction is validated through the
    // runner's shared `decode_result` before emitting a `Show` request.
    let mut expected = ExpectedResults::default();
    for (type_name, requests) in &calls {
        let Some(described) = types_by_name.get(type_name) else {
            continue;
        };
        let declared = DeclaredResult {
            type_name: described.name.clone(),
            result: described.result.clone(),
        };
        for request in &requests.requests {
            let mut parts = request.id.split('/');
            if let (Some(test), Some(_index), Some(measure), Some(_sample), None) = (
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
                parts.next(),
            ) {
                expected.insert(test, measure, declared.clone());
            }
        }
    }
    // Calls of the types that show whose id ends with `/0` (non-sample
    // calls, plus sample 0 of a Monte Carlo or gradient population).
    let shown: BTreeSet<String> = calls
        .iter()
        .filter(|(name, _)| showing.contains(*name))
        .flat_map(|(_, requests)| requests.requests.iter().map(|r| r.id.clone()))
        .filter(|id| id.ends_with("/0"))
        .collect();
    let first = First::new(calls, compile_inputs)?;
    let mut own = plan.clone();
    own.invocations
        .retain(|invocation| shown.contains(&invocation.id));
    let paths = |flag: &str| -> Vec<PathBuf> { all(flag).into_iter().map(PathBuf::from).collect() };
    let mut results = Vec::new();
    for value in all("--results") {
        let (set, directory) = value
            .split_once('=')
            .ok_or_else(|| format!("--results={value} isn't --results=<set>=<directory>"))?;
        results.push((set.to_string(), PathBuf::from(directory)));
    }
    // SAFETY: the directories that the command line names are the action's
    // inputs, the solve actions' outputs, which no build modifies or
    // truncates while the action runs.
    let stages = unsafe { Stages::read(&paths("--compiled"), &paths("--simulations"), results) }
        .map_err(|why| why.to_string())?;
    // Each show call names its extraction's analyses' plots, holding no
    // value: the view's rule gives each type's show action the same
    // results' directories in the same order (ledare/ledare.bzl,
    // `_view_figures`).
    let (extracted_calls, _) = extractions(&own, &first, &stages)?;
    let extracted: Responses = decoded(one("--extracted")?)?;
    let mut results_of: BTreeMap<&str, Option<&Outcome>> = BTreeMap::new();
    for response in &extracted.responses {
        if results_of
            .insert(response.id.as_str(), response.outcome.as_ref())
            .is_some()
        {
            return Err(format!("{} is extracted twice", response.id));
        }
    }
    for (name, path) in &requested {
        let mut out = Requests::default();
        if let Some(found) = extracted_calls.get(name).filter(|_| showing.contains(name)) {
            for request in &found.requests {
                let Some(Call::Extract(extract)) = &request.call else {
                    continue;
                };
                let Some(outcome) = results_of.get(request.id.as_str()).copied() else {
                    continue;
                };
                let Some(Outcome::Result(result)) = outcome else {
                    continue;
                };
                if decode_result(&pool, &expected, &request.id, outcome).is_err() {
                    continue;
                }
                let mut shows = request.clone();
                shows.call = Some(Call::Show(Box::new(Show {
                    state: extract.state.clone(),
                    results: extract.results.clone(),
                    result: buffa::MessageField::some((**result).clone()),
                    ..Default::default()
                })));
                out.requests.push(shows);
            }
            if !out.requests.is_empty() {
                out.views = found.views.clone();
            }
        }
        let bytes = requests_bytes(&format!("{name}'s show calls"), &out)?;
        std::fs::write(path, bytes).map_err(|error| format!("{path}: {error}"))?;
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("figure_requests: {why}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use buffa::{
        ExtensionSet, Message, MessageField, UnknownField, UnknownFieldData, UnknownFields,
    };
    use buffa_descriptor::DescriptorPool;
    use buffa_descriptor::generated::descriptor::descriptor_proto::ExtensionRange;
    use buffa_descriptor::generated::descriptor::field_descriptor_proto::{Label, Type};
    use buffa_descriptor::generated::descriptor::{FieldDescriptorProto, FieldOptions};
    use buffa_descriptor::reflect::{DynamicMessage, ReflectMessageMut, Value as Field};
    use compile_rust_proto::ledare::sim::Fixture;
    use preparation_rust_proto::ledare::spec::{Preparation, PreparedInvocation, Simulated};
    use quantity_rust_proto::ledare::DIMENSION;
    use spec_format::FileDescriptorSet;
    use spec_runner::protocol;
    use spec_runner::protocol::request::Call;
    use spec_runner::protocol::response::Outcome;
    use spec_runner::protocol::{
        CompileCall, CompileInputs, FixtureView, Packed, Request, Requests,
    };

    use super::run_with_args;

    fn encode_unknown(fields: Vec<UnknownField>) -> Vec<u8> {
        let mut unknown = UnknownFields::new();
        for field in fields {
            unknown.push(field);
        }
        let mut bytes = Vec::new();
        unknown.write_to(&mut bytes);
        bytes
    }

    fn description_bytes(descriptors_bytes: &[u8]) -> Vec<u8> {
        encode_unknown(vec![
            UnknownField {
                number: 1,
                data: UnknownFieldData::LengthDelimited(b"Probe".to_vec()),
            },
            UnknownField {
                number: 2,
                data: UnknownFieldData::LengthDelimited(
                    b"ledare.bench_view_test.ProbeParameters".to_vec(),
                ),
            },
            UnknownField {
                number: 3,
                data: UnknownFieldData::LengthDelimited(
                    b"ledare.bench_view_test.ProbeResult".to_vec(),
                ),
            },
            UnknownField {
                number: 4,
                data: UnknownFieldData::LengthDelimited(descriptors_bytes.to_vec()),
            },
            UnknownField {
                number: 6,
                data: UnknownFieldData::Varint(1),
            },
            UnknownField {
                number: 8,
                data: UnknownFieldData::Varint(1),
            },
        ])
    }

    fn dyn_message(
        pool: &Arc<DescriptorPool>,
        name: &str,
        fields: Vec<(&str, Field)>,
    ) -> DynamicMessage {
        let mut msg = DynamicMessage::new_by_name(pool.clone(), name).expect("message");
        let desc = pool.message(msg.message_index());
        for (field_name, value) in fields {
            let field = desc.field_by_name(field_name).expect("field");
            msg.try_set(field, value).expect("set field");
        }
        msg
    }

    fn dyn_quantity(pool: &Arc<DescriptorPool>, value: f64, unit: &str) -> Field {
        Field::Message(dyn_message(
            pool,
            "ledare.Quantity",
            vec![
                ("value", Field::F64(value)),
                ("unit", Field::String(unit.to_string())),
            ],
        ))
    }

    fn packed_response(
        pool: &Arc<DescriptorPool>,
        id: &str,
        type_name: &str,
        fields: Vec<(&str, Field)>,
    ) -> protocol::Response {
        protocol::Response {
            id: id.to_string(),
            outcome: Some(Outcome::Result(Box::new(Packed {
                type_name: type_name.to_string(),
                payload: dyn_message(pool, type_name, fields).encode_to_vec(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    #[test]
    fn unit_or_type_mismatched_extractions_never_reach_show_requests() {
        let runfiles = runfiles::Runfiles::create().expect("runfiles");
        let desc_path = runfiles
            .rlocation(std::env::var("BENCH_VIEW_TEST_DESCRIPTORS").expect("descriptors env"))
            .expect("descriptors file");
        let descriptors_bytes = std::fs::read(desc_path).expect("read descriptors");
        let mut extended_fds =
            FileDescriptorSet::decode_from_slice(&descriptors_bytes).expect("decode fds");
        {
            let file = extended_fds
                .file
                .iter_mut()
                .find(|f| f.package.as_deref() == Some("ledare.bench_view_test"))
                .expect("bench_view_test.proto");
            let probe_result = file
                .message_type
                .iter_mut()
                .find(|m| m.name.as_deref() == Some("ProbeResult"))
                .expect("ProbeResult");
            probe_result.extension_range.push(ExtensionRange {
                start: Some(100),
                end: Some(200),
                ..Default::default()
            });
            let mut options = FieldOptions::default();
            options.set_extension(&DIMENSION, "V".to_string());
            file.extension.push(FieldDescriptorProto {
                name: Some("extra_v".to_string()),
                number: Some(100),
                label: Some(Label::LABEL_OPTIONAL),
                r#type: Some(Type::TYPE_MESSAGE),
                type_name: Some(".ledare.Quantity".to_string()),
                extendee: Some(".ledare.bench_view_test.ProbeResult".to_string()),
                options: MessageField::some(options),
                ..Default::default()
            });
        }
        let extended_descriptors_bytes = extended_fds.encode_to_vec();
        let pool = Arc::new(DescriptorPool::new(extended_fds).expect("pool"));

        let dir =
            std::env::temp_dir().join(format!("ledare_figure_requests_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");

        let plan_path = dir.join("plan.binpb");
        let first_path = dir.join("first.binpb");
        let first_inputs_path = dir.join("first_inputs.binpb");
        let compiled_path = dir.join("compiled.binpb");
        let simulations_path = dir.join("simulations.binpb");
        let desc_path_out = dir.join("descriptors.binpb");
        let type_path = dir.join("probe.description.binpb");
        let extracted_path = dir.join("extracted.binpb");
        let out_path = dir.join("probe_show_requests.binpb");

        let call_ids = [
            "good/0/probe/0",
            "bad_unit/0/probe/0",
            "bad_level/0/probe/0",
            "bad_ext/0/probe/0",
            "bad_type/0/probe/0",
        ];
        let plan = Preparation {
            invocations: call_ids
                .iter()
                .map(|id| PreparedInvocation {
                    id: (*id).to_string(),
                    complete: true,
                    stages: 1,
                    history: vec![Simulated {
                        stage: 1,
                        simulations: vec![],
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let mut views = BTreeMap::new();
        views.insert(
            "bench".to_string(),
            FixtureView {
                ground: "vss".to_string(),
                ..Default::default()
            },
        );
        let first = Requests {
            views,
            requests: call_ids
                .iter()
                .map(|id| Request {
                    id: (*id).to_string(),
                    fixture: "bench".to_string(),
                    parameters: MessageField::some(Packed {
                        type_name: "ledare.bench_view_test.ProbeParameters".to_string(),
                        payload: Vec::new(),
                        ..Default::default()
                    }),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let mut fixtures = BTreeMap::new();
        fixtures.insert("bench".to_string(), Fixture::default());
        let first_inputs = CompileInputs {
            fixtures,
            calls: call_ids
                .iter()
                .map(|id| CompileCall {
                    id: (*id).to_string(),
                    fixture: "bench".to_string(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };

        std::fs::write(&plan_path, plan.encode_to_vec()).expect("plan");
        std::fs::write(&first_path, first.encode_to_vec()).expect("first");
        std::fs::write(&first_inputs_path, first_inputs.encode_to_vec()).expect("first_inputs");
        std::fs::write(&compiled_path, b"").expect("compiled");
        std::fs::write(&simulations_path, b"").expect("simulations");
        std::fs::write(&desc_path_out, &extended_descriptors_bytes).expect("descriptors");
        std::fs::write(&type_path, description_bytes(&descriptors_bytes)).expect("type");

        let mut bad_ext_msg = dyn_message(
            &pool,
            "ledare.bench_view_test.ProbeResult",
            vec![("gain", dyn_quantity(&pool, 10.0, "V/V"))],
        );
        let extra_v = pool
            .extension_by_name("ledare.bench_view_test.extra_v")
            .expect("extra_v");
        bad_ext_msg
            .try_set(extra_v.field(), dyn_quantity(&pool, 900.0, "mV"))
            .expect("set extra_v");

        // Supply one valid extraction alongside a same-dimension unit mismatch
        // (`mV` where `high` states `V`), a level (`dB` where `gain` states
        // `V/V`), a set extension in the wrong unit (`mV` where `extra_v`
        // states `V`), and a wrong declared message type (`ProbeParameters`).
        let extracted = protocol::Responses {
            responses: vec![
                packed_response(
                    &pool,
                    "good/0/probe/0",
                    "ledare.bench_view_test.ProbeResult",
                    vec![
                        ("gain", dyn_quantity(&pool, 10.0, "V/V")),
                        ("high", dyn_quantity(&pool, 1.8, "V")),
                    ],
                ),
                packed_response(
                    &pool,
                    "bad_unit/0/probe/0",
                    "ledare.bench_view_test.ProbeResult",
                    vec![
                        ("gain", dyn_quantity(&pool, 10.0, "V/V")),
                        ("high", dyn_quantity(&pool, 1800.0, "mV")),
                    ],
                ),
                packed_response(
                    &pool,
                    "bad_level/0/probe/0",
                    "ledare.bench_view_test.ProbeResult",
                    vec![("gain", dyn_quantity(&pool, 20.0, "dB"))],
                ),
                protocol::Response {
                    id: "bad_ext/0/probe/0".to_string(),
                    outcome: Some(Outcome::Result(Box::new(Packed {
                        type_name: "ledare.bench_view_test.ProbeResult".to_string(),
                        payload: bad_ext_msg.encode_to_vec(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                packed_response(
                    &pool,
                    "bad_type/0/probe/0",
                    "ledare.bench_view_test.ProbeParameters",
                    vec![("count", Field::U32(1))],
                ),
            ],
            ..Default::default()
        };
        std::fs::write(&extracted_path, extracted.encode_to_vec()).expect("extracted");

        let args = vec![
            format!("--plan={}", plan_path.display()),
            format!("--first=probe={}", first_path.display()),
            format!("--first-inputs=probe={}", first_inputs_path.display()),
            format!("--compiled={}", compiled_path.display()),
            format!("--simulations={}", simulations_path.display()),
            format!("--descriptors={}", desc_path_out.display()),
            format!("--extracted={}", extracted_path.display()),
            format!("--type=probe={}", type_path.display()),
            format!("--requests=probe={}", out_path.display()),
        ];
        run_with_args(&args).expect("figure_requests succeeds");

        let written = std::fs::read(&out_path).expect("read show requests");
        let show_requests = Requests::decode_from_slice(&written).expect("decode show requests");
        let emitted_ids: Vec<&str> = show_requests
            .requests
            .iter()
            .map(|r| r.id.as_str())
            .collect();
        assert_eq!(emitted_ids, vec!["good/0/probe/0"]);
        assert!(matches!(
            show_requests.requests[0].call,
            Some(Call::Show(_))
        ));

        // When every call's extraction fails validation, the written requests
        // file is completely empty so `answer` skips spawning the program.
        let all_bad = protocol::Responses {
            responses: vec![packed_response(
                &pool,
                "good/0/probe/0",
                "ledare.bench_view_test.ProbeResult",
                vec![("high", dyn_quantity(&pool, 1800.0, "mV"))],
            )],
            ..Default::default()
        };
        std::fs::write(&extracted_path, all_bad.encode_to_vec()).expect("all bad");
        run_with_args(&args).expect("figure_requests succeeds on all-bad");
        assert!(
            std::fs::read(&out_path).expect("read empty").is_empty(),
            "all-invalid show requests file should be empty"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
