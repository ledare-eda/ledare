// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Writes a block's bench view: the page or fragment, its plain-text
//! summary, and its content as a binary `ledare.spec.view.BenchView`.
//!
//! ```text
//! bench_view --bench=<file.bench> --spec=<file.spec>
//!     --descriptors=<FileDescriptorSet> --parameters-type=<full name>
//!     --requirements-type=<full name> [--type=<name>=<description>]...
//!     --circuit=<schematic_circuit.binpb> --parameters=<binpb>
//!     --requirements=<binpb> --pdk-descriptor=<binpb>
//!     [--scenes-dir=<dir>]
//!     --block=<name> --pdk=<name> [--bench-name=<path>] [--spec-name=<path>]
//!     [--output=<page.html>] [--summary=<summary.txt>] [--data=<view.binpb>]
//!     [--report=<check>=<report.binpb>]... [--calls=<check>=<extracted.binpb>]
//!     [--plan=<check>=<plan.binpb>] [--compiled=<check>=<compiled.binpb>]...
//!     [--simulations=<check>=<simulations.binpb>]...
//!     [--results=<check>=<set>=<directory>]...
//!     [--first=<check>=<compile_inputs.binpb>]...
//!     [--figures=<check>=<responses.binpb>]...
//!     [--fragment] [--saved-curves] [--all-curves] [--id=<id>] [--height=<px>] [--focus=<selector>]
//!     [--layout=<layout_view_fragment.html>]
//!     [--probe-group=<block's label>@<pdk>] [--block-scene=<scene.binpb>]
//!     [--block-declarations=<declarations.binpb> --block-schematic=<block.schi>
//!      [--block-title=<name>] [--child=<field>=<key>]... [--module=<key> ...]...]
//!     [--block-under-test=<check>=<block_under_test.binpb>]
//!     [--unsimulated=<kind>|<why>]...
//! ```
//!
//! `<block>_<pdk>_bench_view` (ledare/ledare.bzl) runs it on a block's files,
//! and the spec views with each check, `schematic` and `postlayout`: its
//! reports, its pool's extractions, its pool's last plan and results'
//! directories, of which it draws the calls' curves, its first round's
//! compile inputs, each type's, by which it names the condition that each call
//! ran at, and the figures that
//! the types that show gave of its calls, and after layout its pool's block
//! under test, whose places name each extracted card's schematic device; of
//! a block with a layout, the layout viewer's fragment of it; and of a block
//! of a drawn schematic, its scene, on which a line shows its calls'
//! operating points, and with its declarations, its `.schi` file and its
//! drawn children's, as the schematic view takes them (`--child`,
//! `--module`, ...), its levels, which the page holds once and its
//! fixtures' blocks under test open.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::ExitCode;

use bench_view::html::{self, Options};
use bench_view::{USAGE, fill, results, select, summary};
use buffa::Message;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk;
use schematic_geometry::scene_proto::Scene;
use spec_fixtures::BlockUnderTest;
use spec_fixtures::load::Text;
use spec_format::{FileDescriptorSet, MeasurementType};

const VALUED: &[&str] = &[
    "--bench",
    "--spec",
    "--descriptors",
    "--parameters-type",
    "--requirements-type",
    "--type",
    "--circuit",
    "--parameters",
    "--requirements",
    "--pdk-descriptor",
    "--scenes-dir",
    "--block",
    "--pdk",
    "--bench-name",
    "--spec-name",
    "--output",
    "--summary",
    "--data",
    "--id",
    "--height",
    "--focus",
    "--report",
    "--calls",
    "--plan",
    "--compiled",
    "--simulations",
    "--results",
    "--first",
    "--figures",
    "--layout",
    "--probe-group",
    "--block-scene",
    "--block-declarations",
    "--block-schematic",
    "--block-title",
    "--block-under-test",
    "--unsimulated",
];

mod fill_check {
    /// A check's files as its flags give them, before they are checked.
    #[derive(Default)]
    pub struct Pending {
        pub reports: Vec<spec_report_rust_proto::ledare::SpecReport>,
        pub extracted: Option<Vec<u8>>,
        pub plan: Option<Vec<u8>>,
        pub compiled: Vec<std::path::PathBuf>,
        pub simulations: Vec<std::path::PathBuf>,
        pub results: Vec<(String, std::path::PathBuf)>,
        pub first: Vec<spec_fixtures::protocol::CompileInputs>,
        pub figures: Vec<Vec<u8>>,
        pub block_under_test: Option<Vec<u8>>,
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("bench_view: {why}");
            ExitCode::FAILURE
        }
    }
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| format!("{path}: {error}"))
}

fn text(path: &str) -> Result<String, String> {
    String::from_utf8(read(path)?).map_err(|error| format!("{path}: {error}"))
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = Path::new(path).parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| format!("{path}: {error}"))?;
    }
    std::fs::write(path, bytes).map_err(|error| format!("{path}: {error}"))
}

fn run() -> Result<(), String> {
    let mut given: Vec<(String, String)> = Vec::new();
    let mut fragment = false;
    let mut saved_curves = false;
    let mut all_curves = false;
    // The block's drawn children, as the schematic view takes them.
    let mut hierarchy = schematic_view::HierarchyFlags::default();
    for argument in std::env::args().skip(1) {
        if hierarchy.take(&argument)? {
            continue;
        }
        if argument == "--fragment" {
            fragment = true;
            continue;
        }
        if argument == "--saved-curves" {
            saved_curves = true;
            continue;
        }
        if argument == "--all-curves" {
            all_curves = true;
            continue;
        }
        match argument.split_once('=') {
            Some((flag, value)) if VALUED.contains(&flag) => {
                given.push((flag.to_string(), value.to_string()));
            }
            _ => return Err(format!("{argument}: unknown argument\n{USAGE}")),
        }
    }
    let all = |flag: &str| -> Vec<&str> {
        given
            .iter()
            .filter(|(name, _)| name == flag)
            .map(|(_, value)| value.as_str())
            .collect()
    };
    let optional = |flag: &str| -> Result<Option<&str>, String> {
        match all(flag).as_slice() {
            [] => Ok(None),
            [one] => Ok(Some(one)),
            _ => Err(format!("{flag} is given twice")),
        }
    };
    let one = |flag: &str| -> Result<&str, String> {
        optional(flag)?.ok_or_else(|| format!("{flag} is required\n{USAGE}"))
    };

    let output = optional("--output")?;
    let summary_path = optional("--summary")?;
    let data_path = optional("--data")?;
    if output.is_none() && summary_path.is_none() && data_path.is_none() {
        return Err(format!("missing --output, --summary or --data\n{USAGE}"));
    }
    let mut options = Options::default();
    if let Some(id) = optional("--id")? {
        if !html::valid_id(id) {
            return Err(format!(
                "--id={id}: an id is a letter, then letters, digits, - and _"
            ));
        }
        options.id = Some(id.to_string());
    }
    if let Some(height) = optional("--height")? {
        options.height = Some(
            height
                .parse()
                .ok()
                .filter(|&h: &u32| h > 0)
                .ok_or_else(|| format!("--height={height}: a height is a positive integer"))?,
        );
    }

    options.saved_curves = saved_curves;

    if let Some(layout) = optional("--layout")? {
        options.layout = Some(text(layout)?);
    }

    let bench_path = one("--bench")?;
    let spec_path = one("--spec")?;
    let bench_text = text(bench_path)?;
    let spec_text = text(spec_path)?;
    let bench_name = optional("--bench-name")?.unwrap_or(bench_path);
    let spec_name = optional("--spec-name")?.unwrap_or(spec_path);
    let descriptors_path = one("--descriptors")?;
    let descriptors = build_decode::decode::<FileDescriptorSet>(&read(descriptors_path)?)
        .map_err(|error| format!("{descriptors_path}: {error}"))?;
    let mut types = Vec::new();
    for value in all("--type") {
        let (name, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--type={value} isn't --type=<name>=<description>"))?;
        types.push(MeasurementType::from_description(name, &read(path)?)?);
    }
    let circuit_path = one("--circuit")?;
    let circuit = build_decode::decode::<Package>(&read(circuit_path)?)
        .map_err(|error| format!("{circuit_path}: {error}"))?;
    let pdk_path = one("--pdk-descriptor")?;
    let pdk = build_decode::decode::<Pdk>(&read(pdk_path)?)
        .map_err(|error| format!("{pdk_path}: {error}"))?;
    let mut scenes = BTreeMap::new();
    if let Some(dir) = optional("--scenes-dir")? {
        let entries = std::fs::read_dir(dir).map_err(|error| format!("{dir}: {error}"))?;
        for entry in entries {
            let path = entry.map_err(|error| format!("{dir}: {error}"))?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if let Some(fixture) = name.strip_suffix(".scene.binpb") {
                let shown = path.display().to_string();
                let scene = build_decode::decode::<Scene>(&read(&shown)?)
                    .map_err(|error| format!("{shown}: {error}"))?;
                scenes.insert(fixture.to_string(), scene);
            }
        }
    }

    let block_scene = match optional("--block-scene")? {
        Some(path) => Some(
            build_decode::decode::<Scene>(&read(path)?)
                .map_err(|error| format!("{path}: {error}"))?,
        ),
        None => None,
    };

    // The block's levels: its drawing and each distinct drawn module below
    // it, once, of its scene, declarations, `.schi` file and its children's.
    let (children, modules) = hierarchy.finish()?;
    let block_levels = match (
        optional("--block-declarations")?,
        optional("--block-schematic")?,
    ) {
        (None, None) if children.is_empty() && modules.is_empty() => None,
        (Some(declarations), Some(schematic)) => {
            let scene = optional("--block-scene")?
                .ok_or_else(|| format!("--block-declarations needs --block-scene\n{USAGE}"))?;
            let loaded = schematic_view::load_modules(&modules)?;
            let child_modules: Vec<schematic_view::ChildModule<'_>> = loaded
                .iter()
                .map(schematic_view::LoadedModule::child)
                .collect();
            let (file_name, stem) = schematic_view::file_name_and_stem(Path::new(schematic));
            let mut found = schematic_view::hierarchy(&schematic_view::Inputs {
                scene: &read(scene)?,
                declarations: &read(declarations)?,
                text: &text(schematic)?,
                file_name: &file_name,
                heading: schematic_view::html::Heading {
                    title: optional("--block-title")?.unwrap_or(&stem).to_string(),
                    pdk: one("--pdk")?.to_string(),
                },
                probe_group: optional("--probe-group")?,
                children: &children,
                modules: &child_modules,
            })
            .map_err(|why| format!("the block's levels: {why}"))?;
            // Shown without a panel, so without its intents.
            found.drop_intents();
            Some(found)
        }
        _ => {
            return Err(format!(
                "the block's levels need --block-declarations and --block-schematic together\n{USAGE}"
            ));
        }
    };

    // Each check's report shards and its pool's extractions, by the check:
    // `schematic`, before layout, and `postlayout`, after it.
    let mut checks: BTreeMap<String, fill_check::Pending> = BTreeMap::new();
    for value in all("--report") {
        let (check, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--report={value} isn't --report=<check>=<report.binpb>"))?;
        let report = reports::decoded(&read(path)?).map_err(|error| format!("{path}: {error}"))?;
        checks
            .entry(check.to_string())
            .or_default()
            .reports
            .push(report);
    }
    for value in all("--calls") {
        let (check, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--calls={value} isn't --calls=<check>=<extracted.binpb>"))?;
        checks.entry(check.to_string()).or_default().extracted = Some(read(path)?);
    }
    for value in all("--plan") {
        let (check, path) = value
            .split_once('=')
            .ok_or_else(|| format!("--plan={value} isn't --plan=<check>=<plan.binpb>"))?;
        checks.entry(check.to_string()).or_default().plan = Some(read(path)?);
    }
    for value in all("--compiled") {
        let (check, path) = value.split_once('=').ok_or_else(|| {
            format!("--compiled={value} isn't --compiled=<check>=<compiled.binpb>")
        })?;
        checks
            .entry(check.to_string())
            .or_default()
            .compiled
            .push(path.into());
    }
    for value in all("--simulations") {
        let (check, path) = value.split_once('=').ok_or_else(|| {
            format!("--simulations={value} isn't --simulations=<check>=<simulations.binpb>")
        })?;
        checks
            .entry(check.to_string())
            .or_default()
            .simulations
            .push(path.into());
    }
    for value in all("--results") {
        let (check, set, path) = value
            .split_once('=')
            .and_then(|(check, rest)| rest.split_once('=').map(|(set, path)| (check, set, path)))
            .ok_or_else(|| {
                format!("--results={value} isn't --results=<check>=<set>=<directory>")
            })?;
        checks
            .entry(check.to_string())
            .or_default()
            .results
            .push((set.to_string(), path.into()));
    }
    for value in all("--first") {
        let (check, path) = value.split_once('=').ok_or_else(|| {
            format!("--first={value} isn't --first=<check>=<compile_inputs.binpb>")
        })?;
        let inputs = build_decode::decode::<spec_fixtures::protocol::CompileInputs>(&read(path)?)
            .map_err(|error| format!("{path}: {error}"))?;
        checks
            .entry(check.to_string())
            .or_default()
            .first
            .push(inputs);
    }
    for value in all("--figures") {
        let (check, path) = value.split_once('=').ok_or_else(|| {
            format!("--figures={value} isn't --figures=<check>=<responses.binpb>")
        })?;
        checks
            .entry(check.to_string())
            .or_default()
            .figures
            .push(read(path)?);
    }
    for value in all("--block-under-test") {
        let (check, path) = value.split_once('=').ok_or_else(|| {
            format!("--block-under-test={value} isn't --block-under-test=<check>=<binpb>")
        })?;
        checks
            .entry(check.to_string())
            .or_default()
            .block_under_test = Some(read(path)?);
    }
    let mut taken = |name: &str| -> Result<Option<results::Check>, String> {
        match checks.remove(name) {
            None => Ok(None),
            Some(pending) => Ok(Some(results::Check {
                reports: pending.reports,
                extracted: pending
                    .extracted
                    .ok_or_else(|| format!("{name}'s check has a --report but no --calls"))?,
                // The pool's curves, where its plan and results are given.
                pool: pending.plan.map(|plan| bench_view::curves::Pool {
                    plan,
                    compiled: pending.compiled,
                    simulations: pending.simulations,
                    results: pending.results,
                    compile_inputs: pending.first,
                    failed: Default::default(),
                }),
                figures: pending.figures,
                block_under_test: match pending.block_under_test {
                    Some(bytes) => Some(
                        build_decode::decode::<BlockUnderTest>(&bytes)
                            .map_err(|error| format!("{name}'s block under test: {error}"))?,
                    ),
                    None => None,
                },
            })),
        }
    };
    let schematic = taken("schematic")?;
    let extracted = taken("postlayout")?;
    if let Some(name) = checks.keys().next() {
        return Err(format!(
            "{name} is no check: a view shows schematic and postlayout"
        ));
    }

    let mut unsimulated = Vec::new();
    for value in all("--unsimulated") {
        unsimulated.push(fill::parse_unsimulated(value)?);
    }

    let inputs = fill::Inputs {
        block: one("--block")?,
        pdk_name: one("--pdk")?,
        bench: Text {
            path: bench_name,
            text: &bench_text,
        },
        spec: Text {
            path: spec_name,
            text: &spec_text,
        },
        descriptors,
        parameters_type: one("--parameters-type")?,
        requirements_type: one("--requirements-type")?,
        types,
        circuit,
        parameters: read(one("--parameters")?)?,
        requirements: read(one("--requirements")?)?,
        pdk,
        scenes,
        schematic,
        extracted,
        probe_group: optional("--probe-group")?.unwrap_or(""),
        block_scene,
        block_levels,
        unsimulated,
        all_curves,
        saved_curves,
    };
    // SAFETY: the pools' results that the command line names are the view's
    // action's inputs, the solver target's outputs, which no build modifies
    // or truncates while the action runs.
    let view = unsafe { fill::view(inputs) }.map_err(|errors| errors.join("\n"))?;

    let focus = match optional("--focus")? {
        Some(selector) => select::resolve(&view, selector)?,
        None => "results".to_string(),
    };
    options.focus = Some(focus.clone());
    if let Some(path) = output {
        write(
            path,
            html::render(&view, &options, fragment, &focus).as_bytes(),
        )?;
    }
    if let Some(path) = summary_path {
        write(path, summary::render(&view).as_bytes())?;
    }
    if let Some(path) = data_path {
        write(path, &view.encode_to_vec())?;
    }
    Ok(())
}
