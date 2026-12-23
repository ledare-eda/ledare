// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The schematic's net names in a flat netlist extracted from a layout, as
//! ledare/layout's names.py reads them (proposals/done/layout_in_rust.md, step
//! 11c): a node's net (`net`), a device's PDK cell (`device_cell`), the
//! schematic's devices flat (`schematic_devices`), with their slash-separated
//! instance paths and protobuf messages (`schematic_devices_with_paths`), and
//! the dummies that a layout's cells report (`dummy_devices`), the flat
//! netlist's nets (`flat_nets`), the extracted devices (`extracted_devices`)
//! and capacitors (`capacitors`), each extracted device matched with the
//! schematic devices that it can be (`matched`), and the check that the netlist
//! names its nets as the schematic does (`check`). The symmetry check reads it
//! (ledare/signoff/symmetry), the extraction (ledare/toolbox/extraction), and
//! the block under test (ledare/spec/dut).
//!
//! It reads an extracted netlist's element cards through `Card`, whatever
//! holds them: Magic's netlist's, as the extraction parses it
//! (magic_netlist.rs), or the symmetry check's readings. Each refusal is Python's, by
//! its class and its words (`Raised`).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use circuit::devices;
use circuit_rust_proto::ledare::{Device as Message, Module, Package, device::Kind, module::Body};

#[cfg(test)]
#[path = "net_names_tests.rs"]
mod tests;

/// names.py's `NamesError`.
pub const NAMES_ERROR: &str = "ledare.layout.names.NamesError";

/// An error as the Python raised it: its class, by the name that a
/// traceback gives it, and its words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raised {
    pub class: String,
    pub words: String,
}

impl Raised {
    pub fn new(class: &str, words: impl Into<String>) -> Raised {
        Raised {
            class: class.to_owned(),
            words: words.into(),
        }
    }
}

/// An element card of an extracted netlist, as external_spice.py's `Card`
/// read it of its words, until step 6 of proposals/done/pdk_packages.md: its
/// name, its kind, its nodes and its value, each Python's IndexError where it
/// has none.
pub trait Card {
    /// Its words, as read.
    fn words(&self) -> &[String];

    /// Its name, its first word.
    fn name(&self) -> Result<&str, Raised> {
        (self.words().first())
            .map(String::as_str)
            .ok_or_else(|| Raised::new("IndexError", "tuple index out of range"))
    }

    /// Its kind, its name's first character: R, C, X, M or D.
    fn kind(&self) -> Result<char, Raised> {
        (self.name()?.chars().next())
            .ok_or_else(|| Raised::new("IndexError", "string index out of range"))
    }

    /// Its words before its parameters: its name, its nodes, and its value,
    /// its cell or its model.
    fn positional(&self) -> Vec<&str> {
        (self.words().iter())
            .map(String::as_str)
            .filter(|word| !word.contains('='))
            .collect()
    }

    /// Its nodes, its positional words but the first and the last, as
    /// Python's `[1:-1]` slices them.
    fn nodes(&self) -> Vec<&str> {
        let positional = self.positional();
        if positional.len() < 2 {
            return Vec::new();
        }
        positional[1..positional.len() - 1].to_vec()
    }

    /// An R or a C card's value, an X card's cell or a D card's model: its
    /// last positional word.
    fn value(&self) -> Result<&str, Raised> {
        (self.positional().last().copied())
            .ok_or_else(|| Raised::new("IndexError", "tuple index out of range"))
    }
}

impl Card for magic_netlist::Card {
    fn words(&self) -> &[String] {
        &self.words
    }
}

impl<T: Card + ?Sized> Card for &T {
    fn words(&self) -> &[String] {
        (**self).words()
    }
}

/// `value`, a card's number, in units of 10^`power` (cards.rs's `number`),
/// its refusal raised as external_spice.py's SpiceError was.
pub fn number(value: &str, power: i32) -> Result<f64, Raised> {
    circuit_cards::number(value, power)
        .map_err(|error| Raised::new(magic_netlist::SPICE_ERROR, error.0))
}

/// The name in a flat netlist of net or device `name` of instance
/// `instance`: `XX1.mid` for net `mid` of `X1` (names.py's `inside`).
pub fn inside(instance: &str, name: &str) -> String {
    format!("X{instance}.{name}")
}

/// The net of a node of an extracted netlist whose nets are `nets`: the
/// node, if it is one of them, or the net whose resistor network it is a
/// node of ("M1.d" for "M1.d.t2"), as names.py's `net` reads it by
/// `^(.*)\.[a-z][0-9]+$`: its last dot followed by a lower-case letter and
/// ASCII digits to its end, or to a last newline, and no newline before.
pub fn net(node: &str, nets: &HashSet<String>) -> String {
    if nets.contains(node) {
        return node.to_string();
    }
    let body = node.strip_suffix('\n').unwrap_or(node);
    let Some(dot) = body.rfind('.') else {
        return node.to_string();
    };
    let (head, tail) = (&body[..dot], &body[dot + 1..]);
    let mut rest = tail.chars();
    let lettered = rest.next().is_some_and(|c| c.is_ascii_lowercase());
    let digits = rest.as_str();
    if lettered
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
        && !head.contains('\n')
    {
        head.to_string()
    } else {
        node.to_string()
    }
}

/// A device of a flat netlist: its name, its cell and the nets of its
/// terminals, in the order of its SPICE card; of an extracted netlist, its terminals'
/// nodes too (names.py's `Device`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    pub cell: String,
    pub nets: Vec<String>,
    pub nodes: Vec<String>,
}

/// What a device is, by its cell and its terminals' nets, as names.py's
/// `Device.key` makes it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A MOSFET's cell, gate and bulk, and its source and drain either way
    /// round.
    Mosfet(String, String, String, BTreeSet<String>),
    /// A diode's cell and its nets in order.
    Diode(String, Vec<String>),
    /// Another's cell, its two ends either way round, and the rest in
    /// order.
    Other(String, BTreeSet<String>, Vec<String>),
}

impl Device {
    pub fn key(&self, mosfets: &HashSet<String>, diodes: &HashSet<String>) -> Key {
        if mosfets.contains(&self.cell) && self.nets.len() == 4 {
            let [d, g, s, b] = [0, 1, 2, 3].map(|i| self.nets[i].clone());
            return Key::Mosfet(self.cell.clone(), g, b, [d, s].into_iter().collect());
        }
        if diodes.contains(&self.cell) {
            return Key::Diode(self.cell.clone(), self.nets.clone());
        }
        let ends = self.nets.len().min(2);
        Key::Other(
            self.cell.clone(),
            self.nets[..ends].iter().cloned().collect(),
            self.nets[ends..].to_vec(),
        )
    }
}

/// The PDK cell of `device`, as `getattr(device, devices.kind(device)).cell`
/// read it: an ideal element's message has none, which protobuf refuses in an
/// AttributeError of the field's name, and a device without a kind is refused
/// with ValueError.
pub fn device_cell(device: &Message) -> Result<&str, Raised> {
    match &device.kind {
        None => Err(Raised::new(
            "ValueError",
            format!(
                "device {} has no kind",
                ledare_literals::quoted(&device.name)
            ),
        )),
        Some(Kind::Mosfet(m)) => Ok(&m.cell),
        Some(Kind::PdkResistor(r)) => Ok(&r.cell),
        Some(Kind::PdkCapacitor(c)) => Ok(&c.cell),
        Some(Kind::PdkDiode(d)) => Ok(&d.cell),
        Some(
            Kind::IdealResistor(_)
            | Kind::IdealCapacitor(_)
            | Kind::IdealInductor(_)
            | Kind::VoltageSource(_)
            | Kind::CurrentSource(_)
            | Kind::Vcvs(_)
            | Kind::Vccs(_)
            | Kind::Switch(_),
        ) => Err(Raised::new("AttributeError", "cell")),
    }
}

/// A schematic device of a flat hierarchy walk: its slash-separated instance
/// path (`"M1"`, `"X1/R1"`), its protobuf message, and its flat netlist
/// [`Device`] (flat name, cell and flat terminal nets).
#[derive(Clone, Debug, PartialEq)]
pub struct SchematicDevice<'a> {
    pub path: String,
    pub message: &'a Message,
    pub device: Device,
}

/// How many levels of modules within modules the walk enters: names.py's
/// `_flat` recursed a generator's frame a level, and a frame of each level's
/// path to name each device, to Python's recursion limit of 1,000 frames,
/// those of its callers among them, so that a chain of 495 modules ended it
/// in a RecursionError from a shallow caller (2026-11-26), at a depth that
/// its callers' frames move. The walk refuses a module this many levels
/// below the top, fewer, by its own count, at the same depth from every
/// caller, as the drawing program does (row_cells.rs's `LEVELS`), as no
/// circuit nests so deep: a hierarchy of 301 to 494 levels, which Python
/// walked, is refused.
pub const LEVELS: usize = 300;

/// Python's RecursionError, in which a module that instantiates itself, or a
/// hierarchy `LEVELS` deep, is refused.
fn recursion() -> Raised {
    Raised::new("RecursionError", "maximum recursion depth exceeded")
}

/// A net's name in the flat netlist, as the walk holds it: the path's
/// prefix up to `prefix`, an ancestor's, followed by `net`, its name in that
/// ancestor's module. It is made a string only where a device names it
/// (`Binding::flat`), so that a port bound to a parent's own net, at every
/// level below, holds no copy of the path, which a deep hierarchy of long
/// instance names would make quadratic in its depth.
#[derive(Clone, Copy, Debug)]
struct Binding<'a> {
    prefix: usize,
    net: &'a str,
}

impl Binding<'_> {
    /// The net's flat name, of `path`, the walk's prefix, which holds its
    /// ancestor's while the module that binds it is walked.
    fn flat(self, path: &str) -> String {
        format!("{}{}", &path[..self.prefix], self.net)
    }
}

/// A module of the walk: its message, the lengths of the flat and
/// slash-separated prefixes of its names, and its ports' nets outside it.
struct Frame<'a> {
    module: &'a Module,
    prefix: usize,
    slash: usize,
    outer: HashMap<&'a str, Binding<'a>>,
    // The next of its instances to walk.
    next: usize,
    // How many devices the walk had found when it entered the module, and
    // how many levels its instances' walks have gone below it.
    found: usize,
    below: usize,
}

/// The devices of `package`'s top module and of the modules that it
/// instantiates, with the flat netlist's names of their nets, as names.py's
/// `schematic_devices` gives them: each module's own, then its instances'
/// in their order, depth first. A module that instantiates itself, at any
/// depth, is refused as Python's recursion refused it, as is a module
/// `LEVELS` deep. The walk keeps one path, its prefix one string and its
/// modules a set; and a module whose walk gave no devices is walked once,
/// as it gives none again where it has room for its levels below.
pub fn schematic_devices(package: &Package) -> Result<Vec<Device>, Raised> {
    let mut found = Vec::new();
    let _ = walk::<false, false>(package, None, |_, _, device| found.push(device))?;
    Ok(found)
}

/// Result of [`walk_schematic_with_paths`]: every device visited across
/// `Body::Netlist` modules in DFS order, plus the first `NamesError` for any
/// visited module without a `Netlist` body (`Cards` or `None`) so callers
/// whose own checks run before flat-netlist verification (`dut_places::units`)
/// can report that error at the exact stage it belonged to.
#[derive(Clone, Debug, PartialEq)]
pub struct WalkedSchematic<'a> {
    pub devices: Vec<SchematicDevice<'a>>,
    pub no_netlist: Option<Raised>,
}

/// The devices of `package`'s top module and of the modules that it
/// instantiates, each with its slash-separated instance path (`"M1"`,
/// `"X1/R1"`), its protobuf message, and its flat netlist [`Device`]: the same
/// depth-first walk, `LEVELS` depth limit, cycle guard, and refusals as
/// [`schematic_devices`], completing the full hierarchy walk (treating modules
/// without a `Netlist` body as leaves) before returning device-level cell/kind
/// errors, and carrying any `no_netlist` refusal in [`WalkedSchematic::no_netlist`].
pub fn walk_schematic_with_paths(package: &Package) -> Result<WalkedSchematic<'_>, Raised> {
    let mut devices = Vec::new();
    let no_netlist = walk::<true, true>(package, None, |path_prefix, message, device| {
        devices.push(SchematicDevice {
            path: format!("{path_prefix}{}", message.name),
            message,
            device,
        });
    })?;
    Ok(WalkedSchematic {
        devices,
        no_netlist,
    })
}

/// The devices of `package`'s top module and of the modules that it
/// instantiates, each with its slash-separated instance path (`"M1"`,
/// `"X1/R1"`), its protobuf message, and its flat netlist [`Device`]: calls
/// [`walk_schematic_with_paths`] and refuses any module without a `Netlist`
/// body after hierarchy and device checks.
pub fn schematic_devices_with_paths(package: &Package) -> Result<Vec<SchematicDevice<'_>>, Raised> {
    let walked = walk_schematic_with_paths(package)?;
    if let Some(err) = walked.no_netlist {
        return Err(err);
    }
    Ok(walked.devices)
}

/// The dummies that the cells of `package`'s top module and of the modules
/// that it instantiates report (`dummies`, by module, as dummies.py's
/// `by_module` gives them), with the flat netlist's names of their nets, as
/// names.py's `dummy_devices` gives them: walked as `schematic_devices`
/// walks the schematic's devices.
pub fn dummy_devices(
    package: &Package,
    dummies: &HashMap<String, Vec<Message>>,
) -> Result<Vec<Device>, Raised> {
    let mut found = Vec::new();
    let _ = walk::<false, false>(package, Some(dummies), |_, _, device| found.push(device))?;
    Ok(found)
}

/// The devices of each module of the walk (names.py's `_flat`): its
/// netlist's, or of `dummies`, those that its cell reports.
///
/// When `DEFER_NON_HIERARCHY_ERRORS` is `false`, any module without a
/// `Netlist` body or device without a PDK cell returns immediately. When
/// `true`, modules without a `Netlist` body are treated as leaves during the
/// hierarchy walk (recording the first `NamesError`), device cell/terminal
/// errors are deferred until the full hierarchy walk succeeds, and the
/// recorded `NamesError` (if any) is returned as `Ok(Some(err))` once both
/// hierarchy and device checks succeed.
fn walk<'a, const TRACK_PATH: bool, const DEFER_NON_HIERARCHY_ERRORS: bool>(
    package: &'a Package,
    dummies: Option<&'a HashMap<String, Vec<Message>>>,
    mut emit: impl FnMut(&str, &'a Message, Device),
) -> Result<Option<Raised>, Raised> {
    let modules: HashMap<&str, &Module> = package
        .modules
        .iter()
        .map(|m| (m.name.as_str(), m))
        .collect();
    let module = |name: &str| {
        modules
            .get(name)
            .copied()
            .ok_or_else(|| Raised::new("KeyError", ledare_literals::quoted(name)))
    };
    let top = module(&package.top)?;
    let outer = top
        .ports
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                Binding {
                    prefix: 0,
                    net: &p.name,
                },
            )
        })
        .collect();
    let mut count = 0usize;
    let mut first_device_error: Option<Raised> = None;
    let mut first_no_netlist: Option<Raised> = None;
    // The path's flat prefix, its optional slash-separated instance prefix,
    // its active modules, and of each module whose walk gave no devices, how
    // many levels it went below it.
    let mut prefix = String::new();
    let mut slash = String::new();
    let mut active: HashSet<*const Module> = HashSet::new();
    let mut empty: HashMap<*const Module, usize> = HashMap::new();
    let mut stack: Vec<Frame<'_>> = Vec::new();
    let mut entering = Some(Frame {
        module: top,
        prefix: 0,
        slash: 0,
        outer,
        next: 0,
        found: 0,
        below: 0,
    });
    loop {
        if let Some(frame) = entering.take() {
            if stack.len() >= LEVELS || !active.insert(std::ptr::from_ref(frame.module)) {
                return Err(recursion());
            }
            if let Some(Body::Netlist(netlist)) = &frame.module.body {
                let own: &[Message] = match dummies {
                    None => &netlist.devices,
                    Some(dummies) => dummies.get(&frame.module.name).map_or(&[], Vec::as_slice),
                };
                for device in own {
                    count += 1;
                    if DEFER_NON_HIERARCHY_ERRORS && first_device_error.is_some() {
                        continue;
                    }
                    let cell = match device_cell(device) {
                        Ok(cell) => cell.to_owned(),
                        Err(err) if DEFER_NON_HIERARCHY_ERRORS => {
                            first_device_error = Some(err);
                            continue;
                        }
                        Err(err) => return Err(err),
                    };
                    let terminals = match devices::terminals(device)
                        .map_err(|unsupported| Raised::new("ValueError", unsupported.0))
                    {
                        Ok(terminals) => terminals,
                        Err(err) if DEFER_NON_HIERARCHY_ERRORS => {
                            first_device_error = Some(err);
                            continue;
                        }
                        Err(err) => return Err(err),
                    };
                    let flat = Device {
                        name: format!("{}{}", &prefix[..frame.prefix], device.name),
                        cell,
                        nets: terminals
                            .iter()
                            .map(|(_, net)| bound(&frame, net).flat(&prefix))
                            .collect(),
                        nodes: Vec::new(),
                    };
                    emit(&slash[..frame.slash], device, flat);
                }
            } else if DEFER_NON_HIERARCHY_ERRORS {
                first_no_netlist.get_or_insert_with(|| {
                    Raised::new(NAMES_ERROR, format!("{} has no netlist", frame.module.name))
                });
            } else {
                return Err(Raised::new(
                    NAMES_ERROR,
                    format!("{} has no netlist", frame.module.name),
                ));
            }
            stack.push(frame);
        }
        // The level of an instance of the module on top.
        let level = stack.len();
        let Some(frame) = stack.last_mut() else {
            return match first_device_error {
                Some(err) => Err(err),
                None => Ok(first_no_netlist),
            };
        };
        let instances = match &frame.module.body {
            Some(Body::Netlist(netlist)) => netlist.instances.as_slice(),
            _ => &[],
        };
        let Some(instance) = instances.get(frame.next) else {
            let done = stack.pop().expect("the frame above");
            active.remove(&std::ptr::from_ref(done.module));
            if count == done.found {
                empty.insert(std::ptr::from_ref(done.module), done.below);
            }
            if let Some(parent) = stack.last_mut() {
                parent.below = parent.below.max(done.below + 1);
                prefix.truncate(parent.prefix);
                if TRACK_PATH {
                    slash.truncate(parent.slash);
                }
            }
            continue;
        };
        frame.next += 1;
        let inner = module(&instance.module)?;
        // A module that gave no devices gives none again, where its levels
        // below fit within `LEVELS` here.
        if let Some(&below) = empty.get(&std::ptr::from_ref(inner))
            && level + below < LEVELS
        {
            frame.below = frame.below.max(below + 1);
            continue;
        }
        let frame = &*frame;
        let outer = instance
            .connections
            .iter()
            .map(|c| (c.port.as_str(), bound(frame, &c.net)))
            .collect();
        prefix.push_str(&inside(&instance.name, ""));
        if TRACK_PATH {
            slash.push_str(&instance.name);
            slash.push('/');
        }
        entering = Some(Frame {
            module: inner,
            prefix: prefix.len(),
            slash: slash.len(),
            outer,
            next: 0,
            found: count,
            below: 0,
        });
    }
}

/// A net of `frame`'s module in the flat netlist: its port's net outside,
/// or its own name after the module's prefix.
fn bound<'a>(frame: &Frame<'a>, net: &'a str) -> Binding<'a> {
    frame.outer.get(net).copied().unwrap_or(Binding {
        prefix: frame.prefix,
        net,
    })
}

/// The nets of the flat netlist of `package`'s top module (names.py's
/// `flat_nets`): the top found first, as `next` found it, then its walk's
/// devices (`schematic_devices`), gathered by `flat_nets_of`.
pub fn flat_nets(package: &Package) -> Result<HashSet<String>, Raised> {
    let top = package
        .modules
        .iter()
        .find(|m| m.name == package.top)
        .ok_or_else(|| Raised::new("StopIteration", ""))?;
    Ok(flat_nets_of(top, &schematic_devices(package)?))
}

/// The nets of a flat netlist, of its top module `top` and of `devices`, a
/// walk of it (`schematic_devices`, or `schematic_devices_with_paths`'s
/// devices): every net that a device's terminal is on and every net of the
/// top module's netlist.
pub fn flat_nets_of<'d>(
    top: &Module,
    devices: impl IntoIterator<Item = &'d Device>,
) -> HashSet<String> {
    let mut nets: HashSet<String> = (devices.into_iter())
        .flat_map(|device| device.nets.iter().cloned())
        .collect();
    if let Some(Body::Netlist(netlist)) = &top.body {
        nets.extend(netlist.nets.iter().cloned());
    }
    nets
}

/// The kinds of cards of an extracted netlist's devices: a subcircuit's, a
/// MOSFET's and a diode's, each kind's `extracted_prefixes` together.
fn extracted_prefixes() -> BTreeSet<char> {
    devices::Kind::ALL
        .iter()
        .flat_map(|kind| devices::facts(*kind).extracted_prefixes.chars())
        .collect()
}

/// The devices, not the resistors or the capacitors, of an extracted
/// netlist's `cards`, whose nets are `nets`, with the nets of their
/// terminals (names.py's `extracted_devices`).
pub fn extracted_devices<C: Card>(
    cards: &[C],
    nets: &HashSet<String>,
) -> Result<Vec<Device>, Raised> {
    let prefixes = extracted_prefixes();
    let mut found = Vec::new();
    for card in cards {
        if !prefixes.contains(&card.kind()?) {
            continue;
        }
        let nodes = card.nodes();
        found.push(Device {
            name: card.name()?.to_string(),
            cell: card.value()?.to_string(),
            nets: nodes.iter().map(|n| net(n, nets)).collect(),
            nodes: nodes.iter().map(|n| n.to_string()).collect(),
        });
    }
    Ok(found)
}

/// The capacitors of an extracted netlist's `cards`: their nodes, and
/// femtofarads (names.py's `capacitors`).
pub fn capacitors<C: Card>(cards: &[C]) -> Result<Vec<(String, String, f64)>, Raised> {
    let mut found = Vec::new();
    for card in cards {
        if card.kind()? != 'C' {
            continue;
        }
        let [a, b] = two(&card.nodes())?;
        found.push((a.to_string(), b.to_string(), number(card.value()?, -15)?));
    }
    Ok(found)
}

/// `nodes` unpacked into two, as Python's `a, b = nodes` refused others.
pub fn two<'a>(nodes: &[&'a str]) -> Result<[&'a str; 2], Raised> {
    match nodes {
        [a, b] => Ok([a, b]),
        [] | [_] => Err(Raised::new(
            "ValueError",
            format!(
                "not enough values to unpack (expected 2, got {})",
                nodes.len()
            ),
        )),
        _ => Err(Raised::new(
            "ValueError",
            "too many values to unpack (expected 2)",
        )),
    }
}

/// The cells of `package`'s devices of one kind, its MOSFETs' or its
/// diodes' (names.py's `mosfet_cells` and `diode_cells`).
fn cells_of(package: &Package, of: fn(&Kind) -> Option<&String>) -> HashSet<String> {
    package
        .modules
        .iter()
        .filter_map(|m| match &m.body {
            Some(Body::Netlist(netlist)) => Some(netlist),
            _ => None,
        })
        .flat_map(|netlist| &netlist.devices)
        .filter_map(|device| device.kind.as_ref().and_then(of).cloned())
        .collect()
}

pub fn mosfet_cells(package: &Package) -> HashSet<String> {
    cells_of(package, |kind| match kind {
        Kind::Mosfet(m) => Some(&m.cell),
        _ => None,
    })
}

pub fn diode_cells(package: &Package) -> HashSet<String> {
    cells_of(package, |kind| match kind {
        Kind::PdkDiode(d) => Some(&d.cell),
        _ => None,
    })
}

/// An extracted device and the schematic devices that it can be, a group
/// that the devices of its key share.
pub type Match = (Device, Rc<[Device]>);

/// Each device of the extracted netlist's `cards` that is a device of
/// `package`, with the schematic devices that it can be, those on the same
/// nets, each group held once and shared by the devices of its key; `cells`
/// the schematic's cells of those that Magic extracts as their keys
/// (names.py's `matched`).
pub fn matched<C: Card>(
    cards: &[C],
    package: &Package,
    cells: &HashMap<String, String>,
) -> Result<Vec<Match>, Raised> {
    let (mosfets, diodes) = (mosfet_cells(package), diode_cells(package));
    let mut grouped: HashMap<Key, Vec<Device>> = HashMap::new();
    for device in schematic_devices(package)? {
        grouped
            .entry(device.key(&mosfets, &diodes))
            .or_default()
            .push(device);
    }
    // Each group once, which every extracted device of its key shares.
    let schematic: HashMap<Key, Rc<[Device]>> = grouped
        .into_iter()
        .map(|(key, group)| (key, Rc::from(group)))
        .collect();
    let nets = flat_nets(package)?;
    let mut found = Vec::new();
    for mut device in extracted_devices(cards, &nets)? {
        if let Some(cell) = cells.get(&device.cell) {
            device.cell = cell.clone();
        }
        if let Some(group) = schematic.get(&device.key(&mosfets, &diodes)) {
            found.push((device, Rc::clone(group)));
        }
    }
    Ok(found)
}

impl Device {
    /// The device as names.py's `describe` names it: its cell on its nets.
    pub fn describe(&self) -> String {
        format!("{} on {}", self.cell, self.nets.join(" "))
    }
}

/// Devices by their keys, in the order of their keys' first devices, as a
/// dict of them keeps them (names.py's `_by_key`).
struct Grouped {
    groups: Vec<(Key, Vec<Device>)>,
    at: HashMap<Key, usize>,
}

impl Grouped {
    fn of(devices: Vec<Device>, mosfets: &HashSet<String>, diodes: &HashSet<String>) -> Grouped {
        let mut grouped = Grouped {
            groups: Vec::new(),
            at: HashMap::new(),
        };
        for device in devices {
            let key = device.key(mosfets, diodes);
            match grouped.at.get(&key) {
                Some(&k) => grouped.groups[k].1.push(device),
                None => {
                    grouped.at.insert(key.clone(), grouped.groups.len());
                    grouped.groups.push((key, vec![device]));
                }
            }
        }
        grouped
    }
}

/// Checks that the extracted netlist's `cards`, of `package`'s top module,
/// name its nets as the schematic does (the old names.py's `check`): that each of
/// its devices is a schematic device, or a dummy that the layout's cells
/// report (`dummies`, by module, as dummies.py's `by_module` gives them),
/// by its cell and the names of the nets on its terminals, and that each
/// schematic device and each dummy is in it; `cells` the schematic's cells
/// of those that Magic extracts devices as, where they differ
/// (`CapacitorClass.extracted_cell`). A NamesError that lists each problem,
/// in names.py's order and words, where it doesn't.
///
/// # Errors
///
/// As said, and the refusals of the walk of `package` (`schematic_devices`)
/// and of the cards (`Card`), in the order in which names.py met them.
pub fn check<C: Card>(
    cards: &[C],
    package: &Package,
    cells: &HashMap<String, String>,
    dummies: &HashMap<String, Vec<Message>>,
) -> Result<(), Raised> {
    let (mosfets, diodes) = (mosfet_cells(package), diode_cells(package));
    let expected = Grouped::of(schematic_devices(package)?, &mosfets, &diodes);
    // A dummy is of the cell of the device beside it, one of the package's
    // MOSFETs'.
    let drawn = Grouped::of(dummy_devices(package, dummies)?, &mosfets, &diodes);
    let nets = flat_nets(package)?;
    let mut extracted = extracted_devices(cards, &nets)?;
    for device in &mut extracted {
        if let Some(cell) = cells.get(&device.cell) {
            device.cell = cell.clone();
        }
    }
    let mut problems: Vec<String> = Vec::new();
    for device in &extracted {
        let unknown: BTreeSet<&str> = (device.nets.iter())
            .filter(|net| !nets.contains(*net))
            .map(String::as_str)
            .collect();
        let key = device.key(&mosfets, &diodes);
        if !unknown.is_empty() {
            problems.push(format!(
                "{} ({}) is on {}, which the schematic has no net of: a net without a label, or \
                 one that is two pieces in the layout",
                device.name,
                device.describe(),
                unknown.into_iter().collect::<Vec<&str>>().join(", ")
            ));
        } else if !expected.at.contains_key(&key) && !drawn.at.contains_key(&key) {
            let what = if drawn.groups.is_empty() {
                "schematic device"
            } else {
                "schematic device or dummy"
            };
            problems.push(format!(
                "{} ({}) is no {what}: a label names the wrong net",
                device.name,
                device.describe()
            ));
        }
    }
    let found: HashSet<Key> = (extracted.iter())
        .map(|device| device.key(&mosfets, &diodes))
        .collect();
    for (key, group) in expected.groups.iter().chain(&drawn.groups) {
        if !found.contains(key) {
            problems.extend(group.iter().map(|device| {
                format!(
                    "{} ({}) is not in the extracted netlist with these nets",
                    device.name,
                    device.describe()
                )
            }));
        }
    }
    if problems.is_empty() {
        return Ok(());
    }
    Err(Raised::new(
        NAMES_ERROR,
        format!(
            "the extracted netlist doesn't name its nets as the schematic does:\n{}",
            problems.join("\n")
        ),
    ))
}
