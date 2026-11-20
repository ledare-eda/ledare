//! The Rust's answers of the circuit parity test
//! (proposals/done/procedural_schematics.md, "The parity"): what the circuit's
//! library in Rust, the crates `circuit`, `pdk_classes` and
//! `procedural_finish`, answers of a package, on the PDKs given, and of
//! the declarations given, their devices made and their intents expanded,
//! a binary `ledare.parity.Answers`, which parity.py holds to the
//! Python's: the package encoded again, the kinds of device, its devices
//! made again, what validation reads of its modules' intents, each netlist
//! module's symmetry, exclusions, coverage and nets' images, the package
//! canonical, each module's hash and validation's problems. Each operation
//! ends on its own: an error of one is its answer, and the others are
//! answered. It writes the answers and exits 0; where its inputs don't
//! read, it says so on stderr and exits 2.
//!
//! Usage:
//!
//! ```text
//! circuit_answers --package=<package.binpb> [--pdk=<descriptor.binpb> ...]
//!     [--declarations=<declarations.binpb>] --output=<answers.binpb>
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use buffa::Message;
use circuit::devices::{self, Kind};
use circuit::intents::{self, Classification};
use circuit::modules::Modules;
use circuit::{canonical, electrical, images, symmetry, validate};
use circuit_rust_proto::ledare::{Device, NetPair, Package, Polarity, device, intent, module};
use declarations_rust_proto::ledare::procedural::{Declarations, part};
use parity_rust_proto::ledare::parity::{
    Answers, Asked, Canonical, Carried, Covers, Encoded, Ending, Excluded, Exclusions, Expanded,
    Images, KindFacts, Made, Members, ModuleHash, ModuleIntents, ModuleSymmetry, Problems, Sourced,
};
use pdk_classes::{MosfetSize, Pdk, PdkError};
use procedural_finish::intents as declared;
use procedural_finish::parts::{self, Refused};

struct Args {
    package: String,
    pdks: Vec<String>,
    declarations: Option<String>,
    output: String,
}

fn args() -> Result<Args, String> {
    let mut package = None;
    let mut pdks = Vec::new();
    let mut declarations = None;
    let mut output = None;
    for arg in std::env::args().skip(1) {
        let Some((flag, value)) = arg.split_once('=') else {
            return Err(format!("{arg}: not --flag=value"));
        };
        let once = match flag {
            "--pdk" => {
                pdks.push(value.to_string());
                continue;
            }
            "--package" => &mut package,
            "--declarations" => &mut declarations,
            "--output" => &mut output,
            _ => return Err(format!("{flag} is no flag of circuit_answers")),
        };
        if once.replace(value.to_string()).is_some() {
            return Err(format!("{flag} is given twice"));
        }
    }
    Ok(Args {
        package: package.ok_or("--package is required")?,
        pdks,
        declarations,
        output: output.ok_or("--output is required")?,
    })
}

fn read_file(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("circuit_answers: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let args = args()?;
    let bytes = read_file(&args.package)?;
    let package =
        Package::decode_from_slice(&bytes).map_err(|e| format!("{}: {e}", args.package))?;
    let mut pdks = Vec::new();
    for path in &args.pdks {
        let descriptor = pdk_rust_proto::ledare::Pdk::decode_from_slice(&read_file(path)?)
            .map_err(|e| format!("{path}: {e}"))?;
        pdks.push(Pdk::new(descriptor).map_err(|e| format!("{path}: {e}"))?);
    }
    let declarations = match &args.declarations {
        Some(path) => Some(
            Declarations::decode_from_slice(&read_file(path)?)
                .map_err(|e| format!("{path}: {e}"))?,
        ),
        None => None,
    };
    let answers = Answers {
        encoded: package.encode_to_vec(),
        kinds: kinds(),
        remade: remade(&package, &pdks),
        made: declarations
            .as_ref()
            .map(|declarations| made(declarations, &pdks))
            .unwrap_or_default(),
        intents: module_intents(&package),
        expanded: declarations.as_ref().map(expanded).unwrap_or_default(),
        symmetry: module_symmetry(&package),
        canonical: buffa::MessageField::some(canonical_form(&package)),
        hashes: hashes(&package),
        problems: buffa::MessageField::some(problems(&package)),
        ..Default::default()
    };
    std::fs::write(&args.output, answers.encode_to_vec())
        .map_err(|e| format!("{}: {e}", args.output))
}

/// Each kind of device and the facts of it that the Rust reads, in the
/// oneof's order.
fn kinds() -> Vec<KindFacts> {
    Kind::ALL
        .iter()
        .map(|kind| {
            let facts = devices::facts(*kind);
            KindFacts {
                kind: kind.name().to_string(),
                terminals: facts.terminals.iter().map(|t| t.to_string()).collect(),
                ends: facts
                    .ends
                    .map(|(a, b)| vec![a.to_string(), b.to_string()])
                    .unwrap_or_default(),
                ideal: facts.ideal,
                ..Default::default()
            }
        })
        .collect()
}

/// The device of `device`'s kind and size, made again by its class on
/// `pdk`: a MOSFET by `nmos` or `pmos` of its polarity, its width its
/// finger width times its fingers, and a resistor with its width; `None`
/// for an ideal element, a device of no kind and a MOSFET of neither
/// polarity.
fn remake(pdk: &Pdk, device: &Device) -> Option<Result<device::Kind, PdkError>> {
    let made = match device.kind.as_ref()? {
        device::Kind::Mosfet(m) => {
            let size = MosfetSize {
                width_nm: i128::from(m.finger_width_nm) * i128::from(m.fingers),
                length_nm: m.length_nm,
                fingers: m.fingers,
                multiplier: m.multiplier,
            };
            match m.polarity.as_known() {
                Some(Polarity::NMOS) => pdk
                    .device_class(&m.device_class)
                    .and_then(|class| class.nmos(size)),
                Some(Polarity::PMOS) => pdk
                    .device_class(&m.device_class)
                    .and_then(|class| class.pmos(size)),
                Some(Polarity::POLARITY_UNSPECIFIED) | None => return None,
            }
        }
        device::Kind::PdkResistor(r) => pdk
            .resistor_class(&r.device_class)
            .and_then(|class| class.resistor(r.length_nm, Some(r.width_nm), r.multiplier)),
        device::Kind::PdkCapacitor(c) => pdk
            .capacitor_class(&c.device_class)
            .and_then(|class| class.capacitor(c.width_nm, c.length_nm, c.multiplier)),
        device::Kind::PdkDiode(d) => pdk
            .diode_class(&d.device_class)
            .and_then(|class| class.diode(d.width_nm, d.length_nm)),
        device::Kind::IdealResistor(_)
        | device::Kind::IdealCapacitor(_)
        | device::Kind::IdealInductor(_)
        | device::Kind::VoltageSource(_)
        | device::Kind::CurrentSource(_)
        | device::Kind::Vcvs(_)
        | device::Kind::Vccs(_) => return None,
    };
    Some(made)
}

/// The answer of a device `name`, of `made` placed on `nets`.
fn answer(
    pdk: &Pdk,
    module: &str,
    name: &str,
    made: Result<device::Kind, Refused>,
    nets: &BTreeMap<String, String>,
) -> Made {
    let mut answer = Made {
        pdk: pdk.name().to_string(),
        module: module.to_string(),
        name: name.to_string(),
        ..Default::default()
    };
    match made {
        Ok(kind) => match devices::placed(name, kind, nets) {
            Ok(device) => {
                answer.ending = Ending::VALUE.into();
                answer.device = buffa::MessageField::some(device);
            }
            Err(_) => answer.ending = Ending::MISSING.into(),
        },
        Err(Refused::Pdk(error)) => {
            answer.ending = Ending::ERROR.into();
            answer.error = format!("PdkError: {error}");
        }
        Err(Refused::Caller(_)) => answer.ending = Ending::UNSUPPORTED.into(),
    }
    answer
}

/// Each PDK device of each netlist module of `package`, made again by its
/// class on each of `pdks`, with its terminals on its nets.
fn remade(package: &Package, pdks: &[Pdk]) -> Vec<Made> {
    let mut answers = Vec::new();
    for pdk in pdks {
        for module in &package.modules {
            let Some(module::Body::Netlist(netlist)) = &module.body else {
                continue;
            };
            for device in &netlist.devices {
                let Some(made) = remake(pdk, device) else {
                    continue;
                };
                // A device of a kind has its terminals.
                let nets = devices::terminals(device)
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(terminal, net)| (terminal.to_string(), net.to_string()))
                    .collect();
                answers.push(answer(
                    pdk,
                    &module.name,
                    &device.name,
                    made.map_err(Refused::Pdk),
                    &nets,
                ));
            }
        }
    }
    answers
}

/// Each device of `declarations`, made by its class on each of `pdks` as
/// the finish makes it, with its pins on their nets.
fn made(declarations: &Declarations, pdks: &[Pdk]) -> Vec<Made> {
    let mut answers = Vec::new();
    for pdk in pdks {
        for part in &declarations.parts {
            let Some(part::Part::Device(device)) = &part.part else {
                continue;
            };
            let nets = device
                .pins
                .iter()
                .map(|pin| (pin.pin.clone(), pin.net.clone()))
                .collect();
            answers.push(answer(pdk, "", &part.name, parts::make(pdk, device), &nets));
        }
    }
    answers
}

/// What validation reads of each netlist module's intents: its sensitive
/// and aggressor nets, sorted; its clock ports' complements, sorted by the
/// port; each of its nets, in their order, with the devices that carry its
/// current; and each dummy switch's ratio, in the intents' order. And what
/// the rows' placement reads: its matched members, its resistance-critical
/// nets and the devices enclosed as matched, sorted, and the groups that
/// ask for each geometric property, in `GEOMETRY`'s order.
fn module_intents(package: &Package) -> Vec<ModuleIntents> {
    let mut answers = Vec::new();
    for module in &package.modules {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        let named = |nets: BTreeSet<&str>| -> Vec<String> {
            nets.into_iter().map(str::to_string).collect()
        };
        answers.push(ModuleIntents {
            module: module.name.clone(),
            sensitive: named(intents::classified_nets(module, Classification::Sensitive)),
            aggressor: named(intents::classified_nets(module, Classification::Aggressor)),
            complements: intents::complements(module)
                .into_iter()
                .map(|(a, b)| NetPair {
                    a: a.to_string(),
                    b: b.to_string(),
                    ..Default::default()
                })
                .collect(),
            carrying: netlist
                .nets
                .iter()
                .map(|net| Carried {
                    net: net.clone(),
                    devices: netlist
                        .devices
                        .iter()
                        .filter(|device| intents::carrying(device, &[net.as_str()]))
                        .map(|device| device.name.clone())
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ratios: netlist
                .intents
                .iter()
                .filter_map(|intent| match &intent.kind {
                    Some(intent::Kind::DummySwitch(value)) => Some(intents::ratio(value)),
                    _ => None,
                })
                .collect(),
            matched_members: named(intents::matched_members(module)),
            resistance_critical: named(intents::resistance_critical(module)),
            enclosed_as_matched: named(intents::enclosed_as_matched(module)),
            asking: intents::GEOMETRY
                .iter()
                .map(|&geometry| Asked {
                    geometry: geometry as i32,
                    groups: intents::asking(module, geometry)
                        .into_iter()
                        .map(|members| Members {
                            members: named(members),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        });
    }
    answers
}

/// Each intent of `declarations`, expanded as the finish expands it, each
/// with its source, or how it was refused: the script's error is ERROR,
/// whose words are the finish's own, and the caller's UNSUPPORTED.
fn expanded(declarations: &Declarations) -> Vec<Expanded> {
    declarations
        .intents
        .iter()
        .map(|intent| match declared::expand(intent) {
            Ok(sourced) => Expanded {
                ending: Ending::VALUE.into(),
                intents: sourced
                    .into_iter()
                    .map(|each| Sourced {
                        source: each.source.to_string(),
                        intent: each.intent.encode_to_vec(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            },
            Err(declared::Refused::Script(_)) => Expanded {
                ending: Ending::ERROR.into(),
                ..Default::default()
            },
            Err(declared::Refused::Caller(_)) => Expanded {
                ending: Ending::UNSUPPORTED.into(),
                ..Default::default()
            },
        })
        .collect()
}

/// The pairs of `map`, sorted.
fn net_pairs(map: symmetry::Map) -> Vec<NetPair> {
    map.into_iter()
        .map(|(a, b)| NetPair {
            a,
            b,
            ..Default::default()
        })
        .collect()
}

/// A map of the symmetry's, or how it failed: its `SymmetryError` with its
/// words, MISSING or UNSUPPORTED.
fn mapped(found: Result<symmetry::Map, symmetry::Failure>) -> Images {
    match found {
        Ok(map) => Images {
            ending: Ending::VALUE.into(),
            map: net_pairs(map),
            ..Default::default()
        },
        Err(symmetry::Failure::Symmetry(words)) => Images {
            ending: Ending::ERROR.into(),
            error: format!("SymmetryError: {words}"),
            ..Default::default()
        },
        Err(symmetry::Failure::Missing(_)) => Images {
            ending: Ending::MISSING.into(),
            ..Default::default()
        },
        Err(symmetry::Failure::Unsupported(_)) => Images {
            ending: Ending::UNSUPPORTED.into(),
            ..Default::default()
        },
    }
}

/// A declaration's exclusions, sorted by their pairs, or how they failed.
fn excluded(
    found: Result<BTreeMap<electrical::NetPair, BTreeSet<String>>, electrical::Failure>,
) -> Exclusions {
    let (ending, error) = match found {
        Ok(found) => {
            return Exclusions {
                ending: Ending::VALUE.into(),
                excluded: found
                    .into_iter()
                    .map(|((a, b), nets)| Excluded {
                        pair: buffa::MessageField::some(NetPair {
                            a,
                            b,
                            ..Default::default()
                        }),
                        nets: nets.into_iter().collect(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            };
        }
        Err(electrical::Failure::Exclusion(words)) => {
            (Ending::ERROR, format!("ExclusionError: {words}"))
        }
        Err(electrical::Failure::Symmetry(words)) => {
            (Ending::ERROR, format!("SymmetryError: {words}"))
        }
        Err(electrical::Failure::Missing(_)) => (Ending::MISSING, String::new()),
        Err(electrical::Failure::Unsupported(_)) => (Ending::UNSUPPORTED, String::new()),
    };
    Exclusions {
        ending: ending.into(),
        error,
        ..Default::default()
    }
}

/// The images of the module `name` of `package`, encoded, or how they
/// failed.
fn encoded_images(package: &Package, name: &str) -> Encoded {
    match images::images(package, name) {
        Ok(found) => Encoded {
            ending: Ending::VALUE.into(),
            bytes: found.encode_to_vec(),
            ..Default::default()
        },
        Err(images::Failure::Missing(_)) => Encoded {
            ending: Ending::MISSING.into(),
            ..Default::default()
        },
        Err(images::Failure::Unsupported(_)) => Encoded {
            ending: Ending::UNSUPPORTED.into(),
            ..Default::default()
        },
    }
}

/// What `value`, a mirror parasitics declaration of a netlist of `nets`,
/// covers (parity.proto's `Covers`): of the 2-subsets of the nets that it
/// names and the netlist's first, each and each from it on, of each kind.
fn covered(nets: &[String], value: &circuit_rust_proto::ledare::MirrorParasitics) -> Covers {
    let named: BTreeSet<&str> = value
        .nets
        .iter()
        .chain(value.exclude_capacitances.iter().flat_map(|e| [&e.a, &e.b]))
        .chain(nets.first())
        .map(String::as_str)
        .collect();
    let named: Vec<&str> = named.into_iter().collect();
    let mut pairs: Vec<[&str; 2]> = Vec::new();
    for (i, a) in named.iter().enumerate() {
        for b in &named[i + 1..] {
            pairs.push([*a, *b]);
        }
    }
    let of = |kind: electrical::Comparison| -> Vec<bool> {
        let mut found = Vec::new();
        for (i, pair) in pairs.iter().enumerate() {
            for image in &pairs[i..] {
                found.push(electrical::covers(value, kind, *pair, *image));
            }
        }
        found
    };
    Covers {
        capacitance: of(electrical::Comparison::Capacitance),
        resistance: of(electrical::Comparison::Resistance),
        ..Default::default()
    }
}

/// Each netlist module's symmetry: its symmetric and mirrored pairs, of
/// the module itself; the mirror images of its nets, `mirror` and
/// `partial`, of the package's module of its name; each mirror parasitics
/// declaration's exclusions, in the intents' order; and its nets' images.
fn module_symmetry(package: &Package) -> Vec<ModuleSymmetry> {
    let modules = Modules::of(package);
    let mut answers = Vec::new();
    for module in &package.modules {
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            continue;
        };
        let name = module.name.as_str();
        answers.push(ModuleSymmetry {
            module: module.name.clone(),
            pairs: buffa::MessageField::some(mapped(symmetry::pairs(module))),
            mirrored: buffa::MessageField::some(mapped(symmetry::mirrored(module))),
            mirror: buffa::MessageField::some(mapped(symmetry::mirror(&modules, name))),
            partial: buffa::MessageField::some(mapped(symmetry::partial(&modules, name))),
            exclusions: netlist
                .intents
                .iter()
                .filter_map(|intent| match &intent.kind {
                    Some(intent::Kind::MirrorParasitics(value)) => {
                        Some(excluded(electrical::exclusions(value, &modules, name)))
                    }
                    _ => None,
                })
                .collect(),
            images: buffa::MessageField::some(encoded_images(package, name)),
            covers: netlist
                .intents
                .iter()
                .filter_map(|intent| match &intent.kind {
                    Some(intent::Kind::MirrorParasitics(value)) => {
                        Some(covered(&netlist.nets, value))
                    }
                    _ => None,
                })
                .collect(),
            ..Default::default()
        });
    }
    answers
}

/// The package canonical, encoded, or that it is unsupported.
fn canonical_form(package: &Package) -> Canonical {
    match canonical::canonicalize(package) {
        Ok(found) => Canonical {
            ending: Ending::VALUE.into(),
            package: found.encode_to_vec(),
            ..Default::default()
        },
        Err(_) => Canonical {
            ending: Ending::UNSUPPORTED.into(),
            ..Default::default()
        },
    }
}

/// Each module's hash, in the package's order, or how it failed.
fn hashes(package: &Package) -> Vec<ModuleHash> {
    package
        .modules
        .iter()
        .map(|module| {
            let (ending, hash) = match canonical::module_hash(package, &module.name) {
                Ok(hash) => (Ending::VALUE, hash),
                Err(canonical::Failure::Missing(_)) => (Ending::MISSING, String::new()),
                Err(canonical::Failure::Unsupported(_)) => (Ending::UNSUPPORTED, String::new()),
            };
            ModuleHash {
                module: module.name.clone(),
                ending: ending.into(),
                hash,
                ..Default::default()
            }
        })
        .collect()
}

/// Every rule that the package breaks, in validation's words and order,
/// or that it is unsupported.
fn problems(package: &Package) -> Problems {
    match validate::problems(package) {
        Ok(found) => Problems {
            ending: Ending::VALUE.into(),
            problems: found,
            ..Default::default()
        },
        Err(_) => Problems {
            ending: Ending::UNSUPPORTED.into(),
            ..Default::default()
        },
    }
}
