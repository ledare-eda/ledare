// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Finishes each of the finish's fixtures (finish_fixtures/) on each PDK
//! given, and compares what comes of it with finish_golden.commented.txt: the top
//! module's name, which ends in its content's hash, the images of its
//! nets and each intent with its source; or each error of the script's
//! rendered at its place, or at none; or the words of its caller's error.
//! A fixture's outcome is written once for the PDKs on which it is the same.
//!
//! A fixture is a script, `<case>.schi.star`, which the host declares, with
//! procedural_test.proto's parameters, fixtures/parameters.txtpb, and the
//! host's children `left` and `right` (fixtures/children/); or
//! declarations written by hand, `<case>.txtpb`, which protoc encodes,
//! where the host refuses what the finish is to meet, whose places are in
//! the text of the script of the same name beside it, where there is one.
//! The finish is given the host's children and each of
//! finish_fixtures/children/, packages that the build never gives.
//!
//! `bazel run //ledare/schematic/procedural:finish_fixtures_test -- --update`
//! writes the golden file into the source tree.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use buffa::Message;
use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::DynamicMessage;
use circuit::images;
use circuit_rust_proto::ledare::{Intent, Package, intent};
use declarations_rust_proto::ledare::procedural::Declarations;
use pdk_classes::Pdk;
use procedural_finish::{Failed, Finished, finish};
use procedural_schematic::{Inputs, declare};

const PARAMETERS: &str = "ledare.procedural_test.ProceduralTestParameters";

/// The file that an rlocation path names in the runfiles.
fn runfile(runfiles: &runfiles::Runfiles, path: &str) -> PathBuf {
    runfiles
        .rlocation(path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"))
}

/// The name of the file at `path`.
fn file_name(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .expect("a fixture's name")
}

/// Names joined by commas, in brackets.
fn listed<T: AsRef<str>>(names: &[T]) -> String {
    let names: Vec<&str> = names.iter().map(AsRef::as_ref).collect();
    format!("[{}]", names.join(", "))
}

/// An intent on one line: its kind and what it names.
fn described(intent: &Intent) -> String {
    let Some(kind) = &intent.kind else {
        return "no kind".to_string();
    };
    match kind {
        intent::Kind::Match(group) => format!(
            "match {} geometry {} electrical {}",
            listed(&group.members),
            listed(
                &group
                    .geometry
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            ),
            listed(
                &group
                    .electrical
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
            ),
        ),
        intent::Kind::Symmetry(pair) => format!("symmetry {} {}", pair.a, pair.b),
        intent::Kind::Mirrored(pair) => format!("mirrored {} {}", pair.a, pair.b),
        intent::Kind::DifferentialPair(pair) => format!("differential_pair {} {}", pair.a, pair.b),
        intent::Kind::MirrorParasitics(value) => format!(
            "mirror_parasitics {} capacitance {} resistance {} exclude {}",
            listed(&value.nets),
            value.capacitance,
            value.resistance,
            listed(
                &value
                    .exclude_capacitances
                    .iter()
                    .map(|pair| format!("{}–{}", pair.a, pair.b))
                    .collect::<Vec<_>>()
            ),
        ),
        intent::Kind::Sensitive(value) => format!("sensitive {}", value.net),
        intent::Kind::Aggressor(value) => format!("aggressor {}", value.net),
        intent::Kind::SpeedCritical(value) => format!("speed_critical {}", value.net),
        intent::Kind::ResistanceCritical(value) => format!("resistance_critical {}", value.net),
        intent::Kind::DummySwitch(value) => format!(
            "dummy_switch {} switch {} node {} ratio {}/{}",
            value.dummy, value.switch, value.node, value.numerator, value.denominator
        ),
        intent::Kind::ForwardBiased(value) => format!(
            "forward_biased {} {} why {:?}",
            value.device, value.terminal, value.why
        ),
        intent::Kind::AgingCritical(value) => format!("aging_critical {}", value.device),
    }
}

/// What a finished module is, as the golden file holds it: its name, the
/// images of its nets, or why it has none, and each intent with its
/// source.
fn finished(made: &Finished) -> String {
    let package = &made.package;
    let mut out = format!("module {}\n", package.top);
    match images::images(package, &package.top) {
        Ok(found) if !found.no_symmetry.is_empty() => {
            let _ = writeln!(out, "no symmetry: {}", found.no_symmetry);
        }
        Ok(found) => {
            for image in &found.images {
                let _ = writeln!(out, "image {} {}", image.net, image.image);
            }
        }
        Err(failure) => {
            let _ = writeln!(out, "images: {failure}");
        }
    }
    for sourced in &made.sources {
        let _ = writeln!(
            out,
            "source {}: {}",
            sourced.source,
            described(&sourced.intent)
        );
    }
    out
}

/// What finishing `declarations`, of the script `text`, on `pdk` gives.
fn outcome(
    declarations: &Declarations,
    text: &str,
    pdk: &Pdk,
    children: &BTreeMap<String, Package>,
) -> String {
    match finish(declarations, text, pdk, children) {
        Ok(made) => finished(&made),
        Err(Failed::Script(words)) => words,
        Err(Failed::Caller(words)) => format!("caller: {words}\n"),
    }
}

fn main() -> ExitCode {
    let mut flags: BTreeMap<String, String> = BTreeMap::new();
    let mut pdks = Vec::new();
    let mut given = Vec::new();
    let mut update = false;
    let mut fixtures = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--update" {
            update = true;
        } else if let Some(path) = arg.strip_prefix("--pdk=") {
            pdks.push(path.to_string());
        } else if let Some(child) = arg.strip_prefix("--child=") {
            given.push(child.to_string());
        } else if let Some((flag, value)) = arg.split_once('=')
            && flag.starts_with("--")
        {
            flags.insert(flag.to_string(), value.to_string());
        } else {
            fixtures.push(arg);
        }
    }
    let flag = |name: &str| {
        flags.get(name).cloned().unwrap_or_else(|| {
            eprintln!(
                "usage: finish_fixtures_test --descriptors=PATH --parameters=PATH --left=PATH \
                 --right=PATH --golden=PATH [--pdk=PATH ...] [--child=FIELD=PATH ...] \
                 [--update] FIXTURE[:SCRIPT]..."
            );
            std::process::exit(2)
        })
    };
    let golden = flag("--golden");
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let read = |path: &str| std::fs::read(runfile(&runfiles, path)).expect("a fixture's file");
    let pool =
        Arc::new(DescriptorPool::decode(&read(&flag("--descriptors"))).expect("a descriptor set"));
    let encoded = read(&flag("--parameters"));
    let parameters = || {
        let mut message =
            DynamicMessage::new_by_name(pool.clone(), PARAMETERS).expect("the fixtures' message");
        message.merge(&encoded).expect("the fixtures' parameters");
        message
    };
    let package = |path: &str| Package::decode_from_slice(&read(path)).expect("a child's package");
    // The host's children, which the host is given; the finish is given
    // these and its own.
    let hosts: BTreeMap<String, Package> = ["left", "right"]
        .iter()
        .map(|field| (field.to_string(), package(&flag(&format!("--{field}")))))
        .collect();
    let mut children = hosts.clone();
    for child in &given {
        let (field, path) = child.split_once('=').expect("--child=FIELD=PATH");
        children.insert(field.to_string(), package(path));
    }
    let mut pdks: Vec<Pdk> = pdks
        .iter()
        .map(|path| {
            let descriptor = pdk_rust_proto::ledare::Pdk::decode_from_slice(&read(path))
                .expect("a PDK's descriptor");
            Pdk::new(descriptor).expect("a PDK of a grid")
        })
        .collect();
    pdks.sort_by(|a, b| a.name().cmp(b.name()));
    fixtures.sort();
    let mut actual = String::from(concat!(
        include_str!(env!("SPDX_HEADER")),
        "# What the finish makes of each fixture of finish_fixtures/ on each PDK, as\n\
         # finish_fixtures_test writes it.\n"
    ));
    for fixture in &fixtures {
        let (path, script) = match fixture.split_once(':') {
            Some((path, script)) => (path, Some(script)),
            None => (fixture.as_str(), None),
        };
        let name = file_name(path);
        let (case, declarations, text) = if let Some(stem) = name.strip_suffix(".schi.star") {
            let text = String::from_utf8(read(path)).expect("a fixture in UTF-8");
            let inputs = Inputs::new(name, text.clone(), parameters(), &hosts)
                .unwrap_or_else(|error| panic!("{name}'s inputs: {error}"));
            let declarations = declare(&inputs).unwrap_or_else(|diagnostics| {
                let rendered: String = diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.render(name, &text))
                    .collect();
                panic!("the host refuses {name}, which it is to declare:\n{rendered}")
            });
            (format!("{stem}.schi.star"), declarations, text)
        } else {
            let stem = name
                .strip_suffix(".binpb")
                .expect("a .schi.star or a .binpb");
            let declarations =
                Declarations::decode_from_slice(&read(path)).expect("a fixture's declarations");
            let text = script.map_or_else(String::new, |script| {
                String::from_utf8(read(script)).expect("a script in UTF-8")
            });
            (format!("{stem}.txtpb"), declarations, text)
        };
        // Each outcome once, with the PDKs that it is of, in their order.
        let mut outcomes: Vec<(Vec<&str>, String)> = Vec::new();
        for pdk in &pdks {
            let made = outcome(&declarations, &text, pdk, &children);
            match outcomes.iter_mut().find(|(_, known)| *known == made) {
                Some((names, _)) => names.push(pdk.name()),
                None => outcomes.push((vec![pdk.name()], made)),
            }
        }
        for (names, made) in &outcomes {
            let _ = write!(actual, "\n== {case} on {}\n{made}", names.join(" and "));
        }
    }
    if update {
        let Ok(workspace) = std::env::var("BUILD_WORKSPACE_DIRECTORY") else {
            eprintln!("--update writes into the source tree: run it with bazel run");
            return ExitCode::from(2);
        };
        // The golden file's rlocation path is its repository's, then its
        // path in the source tree.
        let relative = golden
            .split_once('/')
            .map_or(golden.as_str(), |(_, path)| path);
        std::fs::write(Path::new(&workspace).join(relative), &actual).expect("the golden file");
        println!("wrote {relative}");
        return ExitCode::SUCCESS;
    }
    let expected = std::fs::read_to_string(runfile(&runfiles, &golden)).unwrap_or_default();
    if expected == actual {
        return ExitCode::SUCCESS;
    }
    for (index, (want, got)) in expected.lines().zip(actual.lines()).enumerate() {
        if want != got {
            println!("the golden file differs first at its line {}:", index + 1);
            println!("  golden: {want}");
            println!("  now:    {got}");
            break;
        }
    }
    println!("\nWhat the finish makes of the fixtures now:\n{actual}");
    println!(
        "If the change is intended, update the golden file with\n  \
         bazel run //ledare/schematic/procedural:finish_fixtures_test -- --update"
    );
    ExitCode::FAILURE
}
