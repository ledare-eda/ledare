// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The mirror image of a symmetric circuit, and of the nets that have one in
//! a circuit with mirrored pairs: symmetry.py, function by function, each
//! with its Python's name without its leading `_`.
//!
//! A module declares pairs of devices or instances that are each other's
//! mirror image (`SymmetryPair` intents); a part in no pair is its own.
//! [`mirror`] computes the map of each net to its mirror image that the
//! pairs give and checks that it is a symmetry of the circuit; [`partial`]
//! maps each net that has a mirror image when the mirrored pairs
//! (`MirroredPair` intents) are pairs too; [`complete`] finds a symmetry
//! from some of its pairs. See symmetry.py for what each means.
//!
//! The searches, [`search`] and [`most_mirrored`], give results that follow
//! from their orders, so they are ported line for line
//! (proposals/done/procedural_schematics.md, "Byte for byte", "The searches",
//! and "Risks"): the parts in sorted order, each part's options in
//! `possible`'s order, a pair's ends straight and then crossed, the first
//! part of the fewest options, the first step of the least key, a stable
//! sort that tries first the ways that fit, and [`MAX_TRIES`] counted at
//! each call of the inner search. An inner `def` of the Python is a method
//! of a struct that holds what it reads of its closure, and what it changes
//! of it (`nonlocal`) a struct of its own that it takes. The dict whose
//! order reaches a result, `_parts`', keeps the dict's order ([`Parts`]);
//! the others, which only lookups and `sorted` read, are `BTreeMap`s, and
//! the ways' cache, which only lookups read, a `HashMap`.
//!
//! No function's depth of calls follows from its input, so that none
//! overflows its stack, where the Python's recursion would pass its limit:
//!
//! - Each search's recursive inner `search` keeps its calls on a stack of
//!   its own, each call's frame what the Python's call holds ([`Guess`],
//!   [`Step`]), and takes them in the Python's order.
//! - The Python's `mirror` of a block on an axis, which `_ways` and
//!   `_problems` call within the search of its parent, is the mirror that
//!   the library's call has found already ([`Mirrors`]): a step that needs
//!   one that it hasn't stops, the call finds that one, depth first on a
//!   stack of its own ([`find`]), and runs the step again from its start,
//!   which, as every step is a function of its input alone, comes to that
//!   point by the same steps and goes on as the Python's did where its
//!   `mirror` returned or raised.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

use buffa::Message;
use circuit_rust_proto::ledare::{Module, intent};

use crate::devices::{self, Kind};
use crate::modules::{self, Modules};
use crate::{Missing, Unsupported};

/// How a function of the symmetry fails: Python's `SymmetryError`, in its
/// words, a `KeyError` of a lookup, or a `ValueError` of an input that no
/// caller gives (proposals/done/procedural_schematics.md, "Where the Python
/// raises").
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `SymmetryError`: a module's symmetric pairs are not a symmetry of its
    /// circuit, or its mirrored pairs are no pairs that a layout can mirror.
    Symmetry(String),
    /// A part, a module or a terminal that the package lacks.
    Missing(Missing),
    /// A device of no kind, or a module that is its own mirror image within
    /// itself, through a cycle of instances, on which the Python recurses
    /// until it raises a `RecursionError`, as no caller gives one:
    /// validation refuses a cycle of instances first.
    Unsupported(Unsupported),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Symmetry(words) => f.write_str(words),
            Failure::Missing(missing) => write!(f, "{missing}"),
            Failure::Unsupported(unsupported) => write!(f, "{unsupported}"),
        }
    }
}

impl std::error::Error for Failure {}

impl From<Missing> for Failure {
    fn from(missing: Missing) -> Failure {
        Failure::Missing(missing)
    }
}

impl From<Unsupported> for Failure {
    fn from(unsupported: Unsupported) -> Failure {
        Failure::Unsupported(unsupported)
    }
}

/// A map of names: each part's mirror image, or each net's.
pub type Map = BTreeMap<String, String>;

/// Each part's choices of a mirror image, in the order tried.
pub type Choices = BTreeMap<String, Vec<String>>;

/// Why a step of a call of the library stopped: it failed, or it needs the
/// mirror of a module that the call hasn't found yet ([`run`]).
enum Stop {
    Failed(Failure),
    Needs(String),
}

impl From<Failure> for Stop {
    fn from(failure: Failure) -> Stop {
        Stop::Failed(failure)
    }
}

impl From<Missing> for Stop {
    fn from(missing: Missing) -> Stop {
        Stop::Failed(Failure::Missing(missing))
    }
}

impl From<Unsupported> for Stop {
    fn from(unsupported: Unsupported) -> Stop {
        Stop::Failed(Failure::Unsupported(unsupported))
    }
}

/// Each device or instance of `module` that is in a symmetric pair, and its
/// mirror image. Fails with [`Failure::Symmetry`] where a part is paired
/// with itself or is in two symmetric pairs.
pub fn pairs(module: &Module) -> Result<Map, Failure> {
    let mut mirrored = Map::new();
    for intent in modules::intents(module) {
        let Some(intent::Kind::Symmetry(pair)) = &intent.kind else {
            continue;
        };
        let (a, b) = (&pair.a, &pair.b);
        if a == b {
            return Err(Failure::Symmetry(format!(
                "{}: {a} is paired with itself",
                module.name
            )));
        }
        for part in [a, b] {
            if mirrored.contains_key(part) {
                return Err(Failure::Symmetry(format!(
                    "{}: {part} is in two symmetric pairs",
                    module.name
                )));
            }
        }
        mirrored.insert(a.clone(), b.clone());
        mirrored.insert(b.clone(), a.clone());
    }
    Ok(mirrored)
}

/// Each device or instance of `module` that is in a mirrored pair, and the
/// other. Fails with [`Failure::Symmetry`] where a part is mirrored with
/// itself, is in two mirrored pairs, or is in a symmetric pair too, or
/// where the symmetric pairs fail ([`pairs`]).
pub fn mirrored(module: &Module) -> Result<Map, Failure> {
    let symmetric = pairs(module)?;
    let mut found = Map::new();
    for intent in modules::intents(module) {
        let Some(intent::Kind::Mirrored(pair)) = &intent.kind else {
            continue;
        };
        let (a, b) = (&pair.a, &pair.b);
        if a == b {
            return Err(Failure::Symmetry(format!(
                "{}: {a} is mirrored with itself",
                module.name
            )));
        }
        for part in [a, b] {
            if symmetric.contains_key(part) {
                return Err(Failure::Symmetry(format!(
                    "{}: {part} is in a symmetric pair and a mirrored pair",
                    module.name
                )));
            }
            if found.contains_key(part) {
                return Err(Failure::Symmetry(format!(
                    "{}: {part} is in two mirrored pairs",
                    module.name
                )));
            }
        }
        found.insert(a.clone(), b.clone());
        found.insert(b.clone(), a.clone());
    }
    Ok(found)
}

/// What a part is but for its nets: a device without them, its name and
/// its terminals' nets emptied, encoded, or an instance's module. A device
/// is never an instance, as the Python's bytes never equal its str.
#[derive(Clone, Debug, PartialEq, Eq)]
enum What {
    Device(Vec<u8>),
    Module(String),
}

/// A device or instance, `_Part`: what it is but for its nets, its
/// terminals' nets, and the two of its terminals that are the same either
/// way round, if any.
#[derive(Clone, Debug)]
struct Part {
    what: What,
    terminals: Vec<(String, String)>,
    ends: Option<(&'static str, &'static str)>,
}

impl Part {
    /// Each terminal's net, `dict(part.terminals)`: of a terminal given
    /// twice, as an instance's port may be, the last.
    fn nets(&self) -> BTreeMap<&str, &str> {
        self.terminals
            .iter()
            .map(|(terminal, net)| (terminal.as_str(), net.as_str()))
            .collect()
    }

    /// The module of an instance, `str(part.what)`. Of a device, which a
    /// caller reads only where an instance has its name, the Python's
    /// `str` of its bytes would name no module, so it is [`Missing`].
    fn module(&self) -> Result<&str, Missing> {
        match &self.what {
            What::Module(module) => Ok(module),
            What::Device(_) => Err(Missing("the module of a device".to_string())),
        }
    }

    /// Whether `terminal` is none of the part's ends,
    /// `here.ends is None or terminal not in here.ends`.
    fn rigid(&self, terminal: &str) -> bool {
        self.ends
            .is_none_or(|(first, second)| terminal != first && terminal != second)
    }
}

/// A module's parts by name, as `_parts`' dict holds them: each name where
/// it first comes, its devices' and then its instances', with the last
/// part of that name, so that iterating them is iterating the dict.
#[derive(Debug, Default)]
struct Parts {
    order: Vec<String>,
    by_name: BTreeMap<String, Part>,
}

impl Parts {
    fn insert(&mut self, name: &str, part: Part) {
        if self.by_name.insert(name.to_string(), part).is_none() {
            self.order.push(name.to_string());
        }
    }

    fn get(&self, name: &str) -> Option<&Part> {
        self.by_name.get(name)
    }

    /// The part `name`, or [`Missing`], as `parts[name]` raises.
    fn part(&self, name: &str) -> Result<&Part, Missing> {
        self.get(name)
            .ok_or_else(|| Missing(format!("part {}", ledare_literals::quoted(name))))
    }

    /// The names, sorted, `sorted(parts)`.
    fn sorted(&self) -> impl Iterator<Item = &str> {
        self.by_name.keys().map(String::as_str)
    }

    /// Each name and its part, in the dict's order, `parts.items()`.
    fn items(&self) -> impl Iterator<Item = (&str, &Part)> {
        self.order
            .iter()
            .filter_map(|name| Some((name.as_str(), self.by_name.get(name)?)))
    }
}

/// The net of `terminal` in `nets`, or [`Missing`], as `nets[terminal]`
/// raises.
fn lookup<'n>(nets: &BTreeMap<&str, &'n str>, terminal: &str) -> Result<&'n str, Missing> {
    nets.get(terminal)
        .copied()
        .ok_or_else(|| Missing(format!("terminal {}", ledare_literals::quoted(terminal))))
}

/// Each device and instance of `module`, `_parts`.
fn parts(module: &Module) -> Result<Parts, Unsupported> {
    let mut parts = Parts::default();
    for device in modules::devices(module) {
        let mut bare = device.clone();
        bare.name.clear();
        let Some(value) = bare.kind.as_mut() else {
            return Err(Unsupported(format!(
                "device {} has no kind",
                ledare_literals::quoted(&device.name)
            )));
        };
        let kind = Kind::of(value);
        for net in devices::nets_mut(value) {
            net.clear();
        }
        let terminals = devices::terminals(device)?
            .into_iter()
            .map(|(terminal, net)| (terminal.to_string(), net.to_string()))
            .collect();
        parts.insert(
            &device.name,
            Part {
                what: What::Device(bare.encode_to_vec()),
                terminals,
                ends: devices::facts(kind).ends,
            },
        );
    }
    for instance in modules::instances(module) {
        parts.insert(
            &instance.name,
            Part {
                what: What::Module(instance.module.clone()),
                terminals: instance
                    .connections
                    .iter()
                    .map(|c| (c.port.clone(), c.net.clone()))
                    .collect(),
                ends: None,
            },
        );
    }
    Ok(parts)
}

/// The mirror image of each net of module `name` (one of `modules`, with
/// the modules that it instantiates). Fails with [`Failure::Symmetry`]
/// where its symmetric pairs are not a symmetry of its circuit.
pub fn mirror(modules: &Modules, name: &str) -> Result<Map, Failure> {
    run(modules, |mirrors| mirrors.mirror(name))
}

/// What a step of a call of the library reads: the package's modules, and
/// the mirror of each module that the call has found, or how finding it
/// failed.
struct Mirrors<'m> {
    modules: &'m Modules<'m>,
    found: &'m BTreeMap<String, Result<Map, Failure>>,
}

impl Mirrors<'_> {
    /// The Python's `mirror(modules, name)` within a step: the mirror that
    /// the call has found, or its failure, or [`Stop::Needs`] where it
    /// hasn't found it yet.
    fn mirror(&self, name: &str) -> Result<Map, Stop> {
        match self.found.get(name) {
            Some(found) => found.clone().map_err(Stop::Failed),
            None => Err(Stop::Needs(name.to_string())),
        }
    }
}

/// What `step`, a call of the library, gives: where it needs the mirror of
/// a module that it hasn't found yet, `run` finds that one ([`find`]) and
/// runs `step` again from its start, until it gives its value or fails.
/// Each run comes by the same steps to where the last stopped, as a step
/// is a function of the package alone, and there reads the mirror found.
fn run<T>(modules: &Modules, step: impl Fn(&Mirrors) -> Result<T, Stop>) -> Result<T, Failure> {
    let mut found = BTreeMap::new();
    loop {
        let mirrors = Mirrors {
            modules,
            found: &found,
        };
        let needed = match step(&mirrors) {
            Ok(value) => return Ok(value),
            Err(Stop::Failed(failure)) => return Err(failure),
            Err(Stop::Needs(name)) => name,
        };
        find(modules, &mut found, needed);
    }
}

/// Finds the mirror of module `name`, or how it fails, into `found`, with
/// the mirror of each module that it needs first: depth first, on a stack
/// of the modules whose mirror is being found, as the Python's calls of
/// `mirror` stand on its stack, each found again from its start once the
/// one that it needs is. A module that needs one on the stack is its own
/// mirror image within itself, on which the Python recurses without end:
/// it is [`Failure::Unsupported`], and so is each below it on the stack,
/// whose finding reads it.
fn find(modules: &Modules, found: &mut BTreeMap<String, Result<Map, Failure>>, name: String) {
    let mut finding = vec![name];
    while let Some(name) = finding.last().cloned() {
        let mirrors = Mirrors {
            modules,
            found: &*found,
        };
        let result = match mirror_of(&mirrors, &name) {
            Ok(map) => Ok(map),
            Err(Stop::Failed(failure)) => Err(failure),
            Err(Stop::Needs(needed)) if !finding.contains(&needed) => {
                finding.push(needed);
                continue;
            }
            Err(Stop::Needs(_)) => Err(Failure::Unsupported(Unsupported(format!(
                "module {} is its own mirror image within itself",
                ledare_literals::quoted(&name)
            )))),
        };
        found.insert(name, result);
        finding.pop();
    }
}

/// The Python's `mirror` of module `name`, its body, which reads the
/// mirrors of the blocks on its axis from `mirrors`.
fn mirror_of(mirrors: &Mirrors, name: &str) -> Result<Map, Stop> {
    let module = mirrors.modules.named(name)?;
    let mirrored = pairs(module)?;
    if mirrored.is_empty() {
        // A module without pairs claims no symmetry, also for the blocks in
        // it.
        return Ok(modules::nets(module)
            .iter()
            .map(|net| (net.clone(), net.clone()))
            .collect());
    }
    images(mirrors, name, &mirrored)
}

/// The mirror image of each net of module `name` (one of `modules`, with
/// the modules that it instantiates) that has one when its symmetric and
/// its mirrored pairs are pairs, and every other part is its own mirror
/// image; without mirrored pairs, [`mirror`]'s map. A part's ends go the
/// way round that leaves the most nets a mirror image ([`most_mirrored`]).
/// Fails with [`Failure::Symmetry`] where the symmetric pairs are not a
/// symmetry, where the mirrored pairs are no pairs ([`mirrored`]), where
/// mirrored parts differ but for their nets, where a mirrored pair is in a
/// symmetry of the circuit ([`mirrored_symmetry`]), or where a port's
/// mirror image is not a port.
pub fn partial(modules: &Modules, name: &str) -> Result<Map, Failure> {
    run(modules, |mirrors| partial_in(mirrors, name))
}

/// [`partial`] within a call of the library.
fn partial_in(mirrors: &Mirrors, name: &str) -> Result<Map, Stop> {
    let images = mirrors.mirror(name)?;
    let module = mirrors.modules.named(name)?;
    let mirroring = mirrored(module)?;
    if mirroring.is_empty() {
        return Ok(images);
    }
    let parts = parts(module)?;
    for (a, b) in mirroring.iter().filter(|(a, b)| a < b) {
        if parts.part(a)?.what != parts.part(b)?.what {
            return Err(Failure::Symmetry(format!(
                "{name}: {a} and {b} are mirrored, but differ, so are no mirror images"
            ))
            .into());
        }
    }
    if let Some(problem) = mirrored_symmetry(mirrors, name, &mirroring)? {
        return Err(Failure::Symmetry(format!("{name}: {problem}")).into());
    }
    let mut paired = pairs(module)?;
    paired.extend(mirroring);
    let images = most_mirrored(mirrors, name, &paired, MAX_TRIES)?;
    let mut problems = port_problems(module, &images);
    if !problems.is_empty() {
        problems.sort();
        return Err(Failure::Symmetry(format!(
            "{name}: with the mirrored pairs, {}",
            problems.join("; ")
        ))
        .into());
    }
    Ok(images)
}

/// A symmetry of the circuit of module `name` in which the mirror image of
/// each part in `choices` is one of its choices, preferring the first: its
/// pairs, both ways round, or `None` where there is none or the search
/// gives up, after [`MAX_TRIES`]. Any other part may be its own mirror
/// image, which it is if it can be, or that of another of its kind and
/// size.
pub fn complete(modules: &Modules, name: &str, choices: &Choices) -> Result<Option<Map>, Failure> {
    run(modules, |mirrors| complete_in(mirrors, name, choices))
}

/// [`complete`] within a call of the library.
fn complete_in(mirrors: &Mirrors, name: &str, choices: &Choices) -> Result<Option<Map>, Stop> {
    let Some((pairing, _)) = search(mirrors, name, choices, true, MAX_TRIES)? else {
        return Ok(None);
    };
    Ok(Some(
        pairing
            .into_iter()
            .filter(|(part, other)| part != other)
            .collect(),
    ))
}

/// How many partial pairings [`search`] tries before it gives up, and how
/// many steps [`most_mirrored`] takes, `_MAX_TRIES`.
pub const MAX_TRIES: i64 = 1000;

/// A way that a part can be another's mirror image: the mirror image that
/// it makes of each of its nets.
type Way = Vec<(String, String)>;

/// A symmetry: each part's mirror image and each net's.
type Found = (Map, Map);

/// What `_search`'s inner functions read of its closure.
struct Search<'s> {
    mirrors: &'s Mirrors<'s>,
    parts: &'s Parts,
    ports: &'s BTreeSet<&'s str>,
    instances: &'s BTreeSet<&'s str>,
    options: &'s Choices,
}

/// What `_search`'s inner functions change of its closure: the ways found
/// of each part and its mirror image, and the tries left.
struct Searched {
    ways: HashMap<(String, String), Vec<Way>>,
    tries: i64,
}

/// A symmetry of the circuit of module `name`, `_search`: each part's
/// mirror image and each net's, or `None` where there is none or the
/// search gives up after `tries`, which its callers give as [`MAX_TRIES`]
/// and tests otherwise. The mirror image of a part in `choices` is one of
/// its choices (tried in order); that of any other part is itself or, if
/// `free`, another part of its kind and size.
fn search(
    mirrors: &Mirrors,
    name: &str,
    choices: &Choices,
    free: bool,
    tries: i64,
) -> Result<Option<Found>, Stop> {
    let module = mirrors.modules.named(name)?;
    let parts = parts(module)?;
    let ports: BTreeSet<&str> = module.ports.iter().map(|port| port.name.as_str()).collect();
    let instances: BTreeSet<&str> = modules::instances(module)
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    let options: Choices = parts
        .items()
        .map(|(part, _)| (part.to_string(), possible(part, choices, free, &parts)))
        .collect();
    let searching = Search {
        mirrors,
        parts: &parts,
        ports: &ports,
        instances: &instances,
        options: &options,
    };
    let mut searched = Searched {
        ways: HashMap::new(),
        tries,
    };
    let Some((pairing, mut images)) = searching.search(&mut searched, Map::new(), Map::new())?
    else {
        return Ok(None);
    };
    for net in modules::nets(module) {
        images.entry(net.clone()).or_insert_with(|| net.clone());
    }
    Ok(Some((pairing, images)))
}

/// The parts that can be the mirror image of `part`, `_search`'s
/// `possible`: its choices, or itself, or, if `free`, itself and then each
/// other part of its kind and size, sorted.
fn possible(part: &str, choices: &Choices, free: bool, parts: &Parts) -> Vec<String> {
    if let Some(given) = choices.get(part) {
        return given.clone();
    }
    if !free {
        return vec![part.to_string()];
    }
    let what = parts.get(part).map(|here| &here.what);
    std::iter::once(part.to_string())
        .chain(
            parts
                .sorted()
                .filter(|other| *other != part)
                .filter(|other| parts.get(other).map(|there| &there.what) == what)
                .map(str::to_string),
        )
        .collect()
}

impl<'s> Search<'s> {
    /// The ways that `other` can be the mirror image of `part`, found once.
    fn ways_to(&self, searched: &mut Searched, part: &str, other: &str) -> Result<Vec<Way>, Stop> {
        let key = (part.to_string(), other.to_string());
        if let Some(found) = searched.ways.get(&key) {
            return Ok(found.clone());
        }
        let found = ways(self.mirrors, self.parts, self.instances, part, other)?;
        searched.ways.insert(key, found.clone());
        Ok(found)
    }

    /// Whether `way` agrees with `images` and with itself, and maps ports
    /// to ports alone.
    fn fits(&self, images: &Map, way: &Way) -> bool {
        let mut added: BTreeMap<&str, &str> = BTreeMap::new();
        for (net, other) in way {
            for (a, b) in [(net, other), (other, net)] {
                if self.ports.contains(a.as_str()) != self.ports.contains(b.as_str()) {
                    return false;
                }
                let known = added
                    .get(a.as_str())
                    .copied()
                    .or_else(|| images.get(a).map(String::as_str));
                match known {
                    None => {
                        added.insert(a.as_str(), b.as_str());
                    }
                    Some(known) if known != b.as_str() => return false,
                    Some(_) => {}
                }
            }
        }
        true
    }

    /// The mirror images that `part` can still have, and how.
    fn left(
        &self,
        searched: &mut Searched,
        part: &str,
        pairing: &Map,
        images: &Map,
    ) -> Result<Vec<(String, Way)>, Stop> {
        let options = self
            .options
            .get(part)
            .ok_or_else(|| Missing(format!("the options of {}", ledare_literals::quoted(part))))?;
        let mut found = Vec::new();
        for other in options {
            if other != part
                && (pairing.contains_key(other)
                    || !self
                        .options
                        .get(other)
                        .is_some_and(|theirs| theirs.iter().any(|o| o == part)))
            {
                continue;
            }
            for way in self.ways_to(searched, part, other)? {
                if self.fits(images, &way) {
                    found.push((other.clone(), way));
                }
            }
        }
        Ok(found)
    }

    /// A call of `_search`'s inner `search` to its first guess: the
    /// symmetry that extends `pairing` and `images`, or `None`, or the
    /// guess, each of whose mirror images the call tries in turn. Each call
    /// takes a try; a part with one mirror image left gets it without a
    /// guess.
    fn start(
        &self,
        searched: &mut Searched,
        mut pairing: Map,
        mut images: Map,
    ) -> Result<Started<'s>, Stop> {
        searched.tries -= 1;
        if searched.tries < 0 {
            return Ok(Started::Ended(None));
        }
        // A part with one mirror image left gets it in the call's own pairing
        // and images, which it owns, as the Python's copies replaced them;
        // and each scan begins past the sorted parts that are paired
        // already, which it would skip. Where the paired parts are a prefix
        // of the sorted, as of many parts that each have one mirror image
        // and are paired in their order, the search is then near linear in
        // them, not quadratic. Unpaired parts before those that a scan
        // pairs, as parts on the axis whose ends stay undecided, are scanned
        // again after each pair, as before.
        let sorted: Vec<&'s str> = self.parts.sorted().collect();
        // The first of the sorted parts that may be unpaired.
        let mut first = 0;
        loop {
            while sorted
                .get(first)
                .is_some_and(|part| pairing.contains_key(*part))
            {
                first += 1;
            }
            let mut best: Option<(&'s str, Vec<(String, Way)>)> = None;
            for &part in &sorted[first..] {
                if pairing.contains_key(part) {
                    continue;
                }
                let possible = self.left(searched, part, &pairing, &images)?;
                let few = possible.len() <= 1;
                if best
                    .as_ref()
                    .is_none_or(|(_, kept)| possible.len() < kept.len())
                {
                    best = Some((part, possible));
                }
                if few {
                    break;
                }
            }
            let Some((part, mut possible)) = best else {
                return Ok(Started::Ended(Some((pairing, images))));
            };
            if possible.len() != 1 {
                return Ok(Started::Guessing(Guess {
                    part,
                    possible,
                    tried: 0,
                    pairing,
                    images,
                }));
            }
            if let Some((other, way)) = possible.pop() {
                pairing.insert(part.to_string(), other.clone());
                pairing.insert(other, part.to_string());
                for (net, image) in way {
                    images.insert(net.clone(), image.clone());
                    images.insert(image, net);
                }
            }
        }
    }

    /// `_search`'s inner `search`: the symmetry that extends `pairing` and
    /// `images`, or `None`. Its calls stand on a stack of their guesses,
    /// rather than Rust's: the innermost tries its next mirror image, a
    /// call that finds a symmetry gives it to each caller, which returns
    /// it, and one whose guess has none left gives `None` to its caller,
    /// which tries its next.
    fn search(
        &self,
        searched: &mut Searched,
        pairing: Map,
        images: Map,
    ) -> Result<Option<Found>, Stop> {
        let mut guesses: Vec<Guess<'s>> = Vec::new();
        let mut started = self.start(searched, pairing, images)?;
        loop {
            match started {
                Started::Ended(Some(found)) => return Ok(Some(found)),
                Started::Ended(None) => {}
                Started::Guessing(guess) => guesses.push(guess),
            }
            started = loop {
                let Some(guess) = guesses.last_mut() else {
                    return Ok(None);
                };
                if let Some((other, way)) = guess.possible.get(guess.tried) {
                    guess.tried += 1;
                    let pairing = paired(&guess.pairing, guess.part, other);
                    let images = with(&guess.images, way);
                    break self.start(searched, pairing, images)?;
                }
                guesses.pop();
            };
        }
    }
}

/// A guess of a call of `_search`'s inner `search`, as the call holds it:
/// the part that it gives a mirror image, the mirror images that the part
/// can have and how, how many of them it has tried, and the pairing and
/// the nets' images that it extends.
struct Guess<'s> {
    part: &'s str,
    possible: Vec<(String, Way)>,
    tried: usize,
    pairing: Map,
    images: Map,
}

/// How a call of `_search`'s inner `search` goes on from its start: it
/// ends with its value, or guesses.
enum Started<'s> {
    Ended(Option<Found>),
    Guessing(Guess<'s>),
}

/// `pairing | {part: other, other: part}`.
fn paired(pairing: &Map, part: &str, other: &str) -> Map {
    let mut result = pairing.clone();
    result.insert(part.to_string(), other.to_string());
    result.insert(other.to_string(), part.to_string());
    result
}

/// The ways that part `other` can be the mirror image of `part`, `_ways`:
/// none if they differ but for their nets, two if the ends can be either
/// way round, and one otherwise.
fn ways(
    mirrors: &Mirrors,
    parts: &Parts,
    instances: &BTreeSet<&str>,
    part: &str,
    other: &str,
) -> Result<Vec<Way>, Stop> {
    let Some(there) = parts.get(other) else {
        return Ok(Vec::new());
    };
    let here = parts.part(part)?;
    if here.what != there.what {
        return Ok(Vec::new());
    }
    let nets = there.nets();
    if part == other && instances.contains(part) {
        // A block that is its own mirror image maps its ports by its own
        // symmetry.
        let inner = mirrors.mirror(here.module()?)?;
        let mut way = Way::new();
        for (terminal, net) in &here.terminals {
            let image = inner
                .get(terminal)
                .map_or(terminal.as_str(), String::as_str);
            way.push((net.clone(), lookup(&nets, image)?.to_string()));
        }
        return Ok(vec![way]);
    }
    let mut rigid = Way::new();
    for (terminal, net) in &here.terminals {
        if here.rigid(terminal) {
            rigid.push((net.clone(), lookup(&nets, terminal)?.to_string()));
        }
    }
    let Some((first, second)) = here.ends else {
        return Ok(vec![rigid]);
    };
    let own = here.nets();
    let (a, b) = (lookup(&own, first)?, lookup(&own, second)?);
    let (ma, mb) = (lookup(&nets, first)?, lookup(&nets, second)?);
    let ending = |pairs: [(&str, &str); 2]| -> Way {
        let mut way = rigid.clone();
        way.extend(pairs.map(|(net, image)| (net.to_string(), image.to_string())));
        way
    };
    if a == b || ma == mb {
        return Ok(vec![ending([(a, ma), (b, mb)])]);
    }
    Ok(vec![ending([(a, ma), (b, mb)]), ending([(a, mb), (b, ma)])])
}

/// `images` with the mirror images that `way` makes, both ways round,
/// `_with`.
fn with(images: &Map, way: &Way) -> Map {
    let mut result = images.clone();
    for (net, other) in way {
        result.insert(net.clone(), other.clone());
        result.insert(other.clone(), net.clone());
    }
    result
}

/// Why some of the mirrored pairs of module `name` (`mirroring`) must be
/// declared symmetric, for people, or `None`, `_mirrored_symmetry`: a
/// mirrored pair that is in a symmetry of the circuit ([`complete`]) with
/// the symmetric pairs, the other mirrored pairs as pairs or their own
/// mirror images, and the pairs of resistors, capacitors or blocks that it
/// needs. Every other transistor is its own mirror image.
fn mirrored_symmetry(
    mirrors: &Mirrors,
    name: &str,
    mirroring: &Map,
) -> Result<Option<String>, Stop> {
    let module = mirrors.modules.named(name)?;
    let symmetric = pairs(module)?;
    let mut choices = Choices::new();
    for device in modules::devices(module) {
        let Some(kind) = devices::kind(device) else {
            return Err(Unsupported(format!(
                "device {} has no kind",
                ledare_literals::quoted(&device.name)
            ))
            .into());
        };
        if kind == Kind::Mosfet {
            choices.insert(device.name.clone(), vec![device.name.clone()]);
        }
    }
    for (part, other) in &symmetric {
        choices.insert(part.clone(), vec![other.clone()]);
    }
    for (part, other) in mirroring {
        choices.insert(part.clone(), vec![other.clone(), part.clone()]);
    }
    for (a, b) in mirroring.iter().filter(|(a, b)| a < b) {
        let mut given = choices.clone();
        given.insert(a.clone(), vec![b.clone()]);
        given.insert(b.clone(), vec![a.clone()]);
        let Some(found) = complete_in(mirrors, name, &given)? else {
            continue;
        };
        let listed: Vec<(&String, &String)> = found
            .iter()
            .filter(|(part, other)| part < other && !symmetric.contains_key(*part))
            .collect();
        let named = |declared: bool| -> String {
            listed
                .iter()
                .filter(|(part, _)| mirroring.contains_key(*part) == declared)
                .map(|(part, other)| circuit_references::group([part, other]))
                .collect::<Vec<_>>()
                .join(", ")
        };
        let (names, rest) = (named(true), named(false));
        let with = if rest.is_empty() {
            String::new()
        } else {
            format!(", with {rest},")
        };
        return Ok(Some(format!(
            "the mirrored pairs {names}{with} are a symmetry of the circuit: declare them as \
             symmetric pairs, which validation checks"
        )));
    }
    Ok(None)
}

/// Each net's mirror images, as `_most_mirrored`'s search holds them.
type Imaged = BTreeMap<String, BTreeSet<String>>;

/// What `_most_mirrored`'s inner `search` changes of its closure: the
/// tries left.
struct MostMirrored {
    tries: i64,
}

/// The mirror image of each net of module `name` that has one when each
/// part of `mirrored` is paired with its value, and every other part with
/// itself, with the parts' ends the way round that leaves the most nets
/// one, `_most_mirrored`: the best found in `tries` steps, which its caller
/// gives as [`MAX_TRIES`] and tests otherwise.
fn most_mirrored(mirrors: &Mirrors, name: &str, mirrored: &Map, tries: i64) -> Result<Map, Stop> {
    let module = mirrors.modules.named(name)?;
    let parts = parts(module)?;
    let instances: BTreeSet<&str> = modules::instances(module)
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    let mut known = Imaged::new();
    let mut either: Vec<Vec<Way>> = Vec::new();
    for part in parts.sorted() {
        let other = mirrored.get(part).map_or(part, String::as_str);
        if other < part {
            // Its pair maps the same nets.
            continue;
        }
        let ways = ways(mirrors, &parts, &instances, part, other)?;
        if let [way] = ways.as_slice() {
            known = adding(&known, way);
        } else {
            either.push(ways);
        }
    }
    let left: Vec<&[Way]> = either.iter().map(Vec::as_slice).collect();
    // Without a bound, the first way tried at each step is searched.
    let Some((_, images)) = (MostMirrored { tries }).search(known, &left, None) else {
        // The Python asserts that it finds one, which it does where each
        // part has a way, as `partial`'s checks before it hold.
        return Err(Unsupported(format!(
            "a part of {} has no way to be its pair's mirror image",
            ledare_literals::quoted(name)
        ))
        .into());
    };
    let lost = unmirrored(&images);
    let mut found = Map::new();
    for (net, others) in &images {
        if !lost.contains(net.as_str())
            && let Some(other) = others.first()
        {
            found.insert(net.clone(), other.clone());
        }
    }
    for net in modules::nets(module) {
        if !images.contains_key(net) {
            found.insert(net.clone(), net.clone());
        }
    }
    Ok(found)
}

impl MostMirrored {
    /// A call of `_most_mirrored`'s inner `search` to its step: the way
    /// round of the ends of the parts `left` that leaves the fewest nets
    /// without a mirror image, fewer than `bound`, or `None`, or the step,
    /// each of whose ways round the call tries in turn.
    fn start<'w>(&mut self, images: Imaged, left: &[&'w [Way]], bound: Option<usize>) -> Taken<'w> {
        self.tries -= 1;
        let lost = unmirrored(&images).len();
        if bound.is_some_and(|bound| lost >= bound || self.tries < 0) {
            return Taken::Ended(None);
        }
        if left.is_empty() {
            return Taken::Ended(Some((lost, images)));
        }
        let fitting: Vec<usize> = left
            .iter()
            .map(|ways| ways.iter().filter(|way| fits(&images, way)).count())
            .collect();
        // Each key holds its index, so that no two are equal, and the least
        // is `min`'s, the first of the least.
        let Some(step) = (0..left.len()).min_by_key(|&i| (fitting[i] != 1, fitting[i] == 0, i))
        else {
            return Taken::Ended(None);
        };
        let rest: Vec<&'w [Way]> = left[..step]
            .iter()
            .chain(&left[step + 1..])
            .copied()
            .collect();
        let mut ways: Vec<&'w Way> = left[step].iter().collect();
        // A stable sort, as `sorted` is.
        ways.sort_by_key(|way| !fits(&images, way));
        Taken::Stepping(Step {
            images,
            rest,
            ways,
            tried: 0,
            best: None,
            bound,
        })
    }

    /// `_most_mirrored`'s inner `search`: the way round of the ends of the
    /// parts `left` that leaves the fewest nets without a mirror image,
    /// fewer than `bound`: how many, and the nets' mirror images; `None` if
    /// there is none. Its calls stand on a stack of their steps, rather
    /// than Rust's: the innermost tries its next way round, and one that
    /// has tried them all gives its best to its caller, which keeps it, and
    /// its count as its bound, where it is one.
    fn search<'w>(
        &mut self,
        images: Imaged,
        left: &[&'w [Way]],
        bound: Option<usize>,
    ) -> Option<(usize, Imaged)> {
        let mut steps: Vec<Step<'w>> = Vec::new();
        let mut taken = self.start(images, left, bound);
        loop {
            let mut given = match taken {
                Taken::Ended(found) => Some(found),
                Taken::Stepping(step) => {
                    steps.push(step);
                    None
                }
            };
            taken = loop {
                if let Some(found) = given.take() {
                    let Some(step) = steps.last_mut() else {
                        return found;
                    };
                    if let Some(found) = found {
                        step.bound = Some(found.0);
                        step.best = Some(found);
                    }
                }
                // A step stands here: one was just taken, or its call's
                // value was given to it.
                let step = steps.last_mut()?;
                if let Some(way) = step.ways.get(step.tried).copied() {
                    step.tried += 1;
                    let images = adding(&step.images, way);
                    break self.start(images, &step.rest, step.bound);
                }
                given = steps.pop().map(|step| step.best);
            };
        }
    }
}

/// A step of a call of `_most_mirrored`'s inner `search`, as the call holds
/// it: the nets' images that it extends, the parts left after it, its
/// part's ways round in the order tried, how many it has tried, the best
/// found so far and its bound.
struct Step<'w> {
    images: Imaged,
    rest: Vec<&'w [Way]>,
    ways: Vec<&'w Way>,
    tried: usize,
    best: Option<(usize, Imaged)>,
    bound: Option<usize>,
}

/// How a call of `_most_mirrored`'s inner `search` goes on from its start:
/// it ends with its value, or takes a step.
enum Taken<'w> {
    Ended(Option<(usize, Imaged)>),
    Stepping(Step<'w>),
}

/// Whether `way` gives no net that has mirror images in `images` another,
/// nor any other net two, `_fits`.
fn fits(images: &Imaged, way: &Way) -> bool {
    let mut added: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (net, other) in way {
        added.entry(net).or_default().insert(other);
        added.entry(other).or_default().insert(net);
    }
    added.iter().all(|(net, others)| match images.get(*net) {
        Some(known) => others.iter().all(|other| known.contains(*other)),
        None => others.len() == 1,
    })
}

/// `images` with the mirror images that `way` makes, both ways round,
/// beside those already known, `_adding`.
fn adding(images: &Imaged, way: &Way) -> Imaged {
    let mut result = images.clone();
    for (net, other) in way {
        result.entry(net.clone()).or_default().insert(other.clone());
        result.entry(other.clone()).or_default().insert(net.clone());
    }
    result
}

/// The nets that `images` gives no mirror image, `_unmirrored`: those that
/// it maps to more than one net, and the nets that those map to.
fn unmirrored(images: &Imaged) -> BTreeSet<&str> {
    let lost: BTreeSet<&str> = images
        .iter()
        .filter(|(_, others)| others.len() > 1)
        .map(|(net, _)| net.as_str())
        .collect();
    let mut found = lost.clone();
    for net in &lost {
        if let Some(others) = images.get(*net) {
            found.extend(others.iter().map(String::as_str));
        }
    }
    found
}

/// The mirror image of each net of module `name` when each part of
/// `mirrored` is paired with its value, and every other part is its own
/// mirror image, `_images`. Fails with [`Failure::Symmetry`] where that is
/// not a symmetry of its circuit, saying why ([`problems`]).
fn images(mirrors: &Mirrors, name: &str, mirrored: &Map) -> Result<Map, Stop> {
    let choices: Choices = mirrored
        .iter()
        .map(|(part, other)| (part.clone(), vec![other.clone()]))
        .collect();
    if let Some((_, images)) = search(mirrors, name, &choices, false, MAX_TRIES)? {
        return Ok(images);
    }
    let mut problems = problems(mirrors, name, mirrored)?;
    if problems.is_empty() {
        problems.push("no way round of the parts' ends is".to_string());
    }
    let problems: BTreeSet<String> = problems.into_iter().collect();
    Err(Failure::Symmetry(format!(
        "{name}: the symmetric pairs are not a symmetry of the circuit: {}",
        problems.into_iter().collect::<Vec<_>>().join("; ")
    ))
    .into())
}

/// The nets' mirror images that `_problems` has found, and its problems,
/// which its inner `image` changes.
struct Problems {
    images: Map,
    problems: Vec<String>,
}

impl Problems {
    /// `other` the mirror image of `net`, and `net` of `other`, or a
    /// problem for each that has another already.
    fn image(&mut self, net: &str, other: &str, why: &str) {
        // Mirror images are mutual, so each is the other's.
        for (a, b) in [(net, other), (other, net)] {
            let known = self
                .images
                .entry(a.to_string())
                .or_insert_with(|| b.to_string());
            if known != b {
                self.problems.push(format!(
                    "{why} makes {b} the mirror image of {a}, whose mirror image is already {known}"
                ));
            }
        }
    }
}

/// A part's ends: why, for people, the nets of its ends and those of its
/// mirror image's.
type Ends = (String, (String, String), (String, String));

/// Why pairing the parts of module `name` in `mirrored` with their values,
/// and every other part with itself, is no symmetry of its circuit, for
/// people, `_problems`: the nets each pair maps, where they disagree,
/// taking the ends of parts as written where nothing else says which way
/// round.
fn problems(mirrors: &Mirrors, name: &str, mirrored: &Map) -> Result<Vec<String>, Stop> {
    let module = mirrors.modules.named(name)?;
    let parts = parts(module)?;
    let instances: BTreeSet<&str> = modules::instances(module)
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    let mut found = Problems {
        images: Map::new(),
        problems: Vec::new(),
    };
    // The nets of the ends of each part, and of its mirror image's, which
    // may be either way round: which way is known once one of the nets'
    // mirror images is.
    let mut ends: Vec<Ends> = Vec::new();
    for (part, here) in parts.items() {
        let other = mirrored.get(part).map_or(part, String::as_str);
        let Some(there) = parts.get(other) else {
            found.problems.push(format!(
                "{part} is paired with {other}, which is not in {name}"
            ));
            continue;
        };
        if here.what != there.what {
            found.problems.push(format!(
                "{part} and {other} differ, so are no mirror images"
            ));
            continue;
        }
        let nets = there.nets();
        if part == other && instances.contains(part) {
            // A block that is its own mirror image maps its ports by its
            // own symmetry.
            let inner = mirrors.mirror(here.module()?)?;
            for (terminal, net) in &here.terminals {
                let image = inner
                    .get(terminal)
                    .map_or(terminal.as_str(), String::as_str);
                found.image(net, lookup(&nets, image)?, part);
            }
            continue;
        }
        let why = if part == other {
            part.to_string()
        } else {
            format!("{part} and {other}")
        };
        for (terminal, net) in &here.terminals {
            if here.rigid(terminal) {
                found.image(
                    net,
                    lookup(&nets, terminal)?,
                    &format!("{why} ({terminal})"),
                );
            }
        }
        if let Some((first, second)) = here.ends {
            let own = here.nets();
            let at = (lookup(&own, first)?, lookup(&own, second)?);
            let mirror_at = (lookup(&nets, first)?, lookup(&nets, second)?);
            ends.push((
                why,
                (at.0.to_string(), at.1.to_string()),
                (mirror_at.0.to_string(), mirror_at.1.to_string()),
            ));
        }
    }
    while !ends.is_empty() {
        let count = ends.len();
        let mut undecided = Vec::new();
        for (why, (a, b), (ma, mb)) in ends {
            match straight(
                &found.images,
                (a.as_str(), b.as_str()),
                (ma.as_str(), mb.as_str()),
            ) {
                None => undecided.push((why, (a, b), (ma, mb))),
                Some(true) => {
                    found.image(&a, &ma, &why);
                    found.image(&b, &mb, &why);
                }
                Some(false) => {
                    found.image(&a, &mb, &why);
                    found.image(&b, &ma, &why);
                }
            }
        }
        if undecided.len() == count {
            // Nothing else says which way round the first is: as written,
            // unless that would make a net the mirror image of two.
            let mut rest = undecided.into_iter();
            if let Some((why, (a, b), (mut ma, mut mb))) = rest.next() {
                if (ma == b) != (mb == a) {
                    std::mem::swap(&mut ma, &mut mb);
                }
                found.image(&a, &ma, &why);
                found.image(&b, &mb, &why);
            }
            ends = rest.collect();
        } else {
            ends = undecided;
        }
    }
    for net in modules::nets(module) {
        found
            .images
            .entry(net.clone())
            .or_insert_with(|| net.clone());
    }
    let mut problems = found.problems;
    problems.extend(port_problems(module, &found.images));
    Ok(problems)
}

/// The nets of `module` that are ports while their mirror images by
/// `images` aren't, or the other way round, for people, `_port_problems`.
fn port_problems(module: &Module, images: &Map) -> Vec<String> {
    let ports: BTreeSet<&str> = module.ports.iter().map(|port| port.name.as_str()).collect();
    images
        .iter()
        .filter(|(net, other)| ports.contains(net.as_str()) != ports.contains(other.as_str()))
        .map(|(net, other)| format!("{net} is {other}'s mirror image, but only one is a port"))
        .collect()
}

/// Whether a part's ends, on nets `ends`, are on `mirror_ends` in its
/// mirror image in the same order (or the order doesn't matter), by the
/// mirror images known so far; `None` if they don't say, `_straight`.
fn straight(images: &Map, ends: (&str, &str), mirror_ends: (&str, &str)) -> Option<bool> {
    let (a, b) = ends;
    let (ma, mb) = mirror_ends;
    if a == b || ma == mb {
        return Some(true);
    }
    for (net, crossed) in [(a, mb), (b, ma)] {
        if let Some(image) = images.get(net) {
            // A known image that is neither is a problem either way round.
            return Some(image != crossed);
        }
    }
    None
}

#[cfg(test)]
#[path = "symmetry_tests.rs"]
mod tests;
