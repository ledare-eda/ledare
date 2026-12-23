// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A voltage read where it is named (proposals/done/names_and_terminals.md, "A
//! voltage is read where it is named"): of a device's terminal, `DUT/M1.g`,
//! or of an instance's port, `DUT/X1.out`, inside an instance of a testbench,
//! the nodes that it reads and the weight of each, whose weighted sum is its
//! voltage (`reading_with`).
//!
//! - **Before layout**, and of an element that no layout draws, a terminal or
//!   a pin reads the net that it is on, through each port that the net is of
//!   to the net that the port joins above it: one node of weight 1.
//! - **After layout**, inside a block extracted from its layout, a terminal
//!   reads the mean over its units' occurrences, each a unit's pin that is the
//!   terminal, of weight 1/n of n: a MOSFET's fingers by the break's mapping
//!   (cut.rs, `reading_fingers`), a passive's and a diode's cards by the
//!   block's pools (`Annotated.pools`), of a device that is its key's only
//!   one, or a passive's of a pool of several by their places
//!   (`Pool.placed`). A pin reads the mean over its points of each point's weighted nodes
//!   (`Annotated.pins`), each node's weight its point's over the number of
//!   points.
//! - **A node on the testbench's ground** has no vector and reads 0 V, and
//!   keeps its weight; no reading drops its share and spreads it over the
//!   rest.
//! - **Which terminals** (proposals/done/names_and_terminals.md, "Which
//!   terminals"): a MOSFET's `g`, `s` and `d`; a PDK resistor's and capacitor's
//!   `a` and `b`; a PDK diode's diffusion's side, an N+ diode's cathode `c` and
//!   a P+ diode's anode `a`, as its class's junction says; and each terminal
//!   of an element that no layout draws. A body, a MOSFET's `b`, a resistor's
//!   `body` and a diode's other side, is refused, in every query: the
//!   substrate or a well, which devices share. Pins that can't be told apart
//!   share a reading: a MOSFET whose drain and source are on one net reads
//!   both channel pins of every finger as its `d` and its `s`, and a resistor
//!   whose ends are on one net both ends of every card as its `a` and its `b`;
//!   a gate is told by its position always.
//!
//! It walks the path as the terminal's walk does (terminal.rs), through an
//! extracted block's source schematic, and splits it by the references'
//! syntax (`circuit_references`), its leaf at its first dot. Each node of a
//! terminal's reading says which occurrence it is read at ([`Occurrence`]), so
//! that a look's meter, which moves that occurrence onto a node of its own,
//! binds it there.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use circuit_references::{ConnectionForm, Reference, join};
use circuit_rust_proto::ledare::cards::card;
use circuit_rust_proto::ledare::{Device, Module, Netlist, Package, device, module, port};
use compile_rust_proto::ledare::sim as compile;
use ledare_literals::quoted;
use pdk_rust_proto::ledare::{Pdk, diode_class};
use reference_kinds::Kind as Named;

#[cfg(test)]
#[path = "reading_tests.rs"]
mod tests;

/// The side of a PDK diode whose terminal is read, its diffusion's: an N+
/// diode's cathode, of N+ in the substrate, and a P+ diode's anode, of P+ in
/// an n-well, as its class's junction says (pdk.proto's
/// `DiodeClass.Junction`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiodeSide {
    Anode,
    Cathode,
}

impl DiodeSide {
    /// Its terminal's name, as circuit.proto's `PdkDiode` names its net.
    pub fn name(self) -> &'static str {
        match self {
            DiodeSide::Anode => "a",
            DiodeSide::Cathode => "c",
        }
    }
}

/// What a module of cards, a block extracted from its layout, carries of
/// its own that a reading after layout reads (`compile.Annotated`): its
/// source schematic, its fingers' places, each a card's name and the
/// schematic device that it is a finger of (`Place.instance` and
/// `Place.device`), none where it has none, its PDK passives' and diodes'
/// pools, and its placed blocks' pins' points.
#[derive(Clone, Debug)]
pub struct Records<'a> {
    pub schematic: &'a Package,
    pub places: Option<Vec<(&'a str, &'a str)>>,
    pub pools: &'a [compile::Pool],
    pub pins: &'a [compile::PlacedPin],
}

impl<'a> Records<'a> {
    /// The records of `annotated`, where it carries its schematic.
    pub fn of(annotated: &'a compile::Annotated) -> Option<Records<'a>> {
        Some(Records {
            schematic: annotated.schematic.as_option()?,
            places: annotated.places.as_option().map(|places| {
                (places.places.iter())
                    .map(|place| (place.instance.as_str(), place.device.as_str()))
                    .collect()
            }),
            pools: &annotated.pools,
            pins: &annotated.pins,
        })
    }
}

/// `pins` with each point's nodes by their new names in `names`, for a block
/// whose wiring was changed. The weights of nodes that are now one add up.
///
/// # Errors
///
/// A node that has no name there.
pub fn renamed_pins(
    pins: &[compile::PlacedPin],
    names: &BTreeMap<String, String>,
) -> Result<Vec<compile::PlacedPin>, String> {
    let mut pins = pins.to_vec();
    for point in pins.iter_mut().flat_map(|pin| &mut pin.points) {
        let mut weights = BTreeMap::new();
        for read in &point.nodes {
            let node = names
                .get(&read.node)
                .ok_or_else(|| format!("a placed pin reads {}, which isn't a node", read.node))?;
            *weights.entry(node).or_insert(0.) += read.weight;
        }
        point.nodes = weights
            .into_iter()
            .map(|(node, weight)| compile::NodeWeight {
                node: node.clone(),
                weight,
                ..Default::default()
            })
            .collect();
    }
    Ok(pins)
}

/// A node that a reading reads: the instances of the testbench, as it is
/// written, that hold it, outermost first, and its name in the innermost
/// one's module, a net of a netlist's or a node of an extracted block's
/// cards, which is no port of that module; or, of no instance, a net of the
/// testbench's own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub inside: Vec<String>,
    pub node: String,
}

impl Node {
    /// Its path as a probe writes one, `DUT/opb.t3`, `DUT/X1/mid`: its
    /// instances and its name joined by a slash, which the probe walk finds
    /// (probed.rs); none of a net of the testbench's own.
    pub fn path(&self) -> Option<String> {
        (!self.inside.is_empty()).then(|| join(self.inside.iter().chain([&self.node])))
    }
}

/// What holds an occurrence of a terminal: an extracted block's card, by its
/// position among its module's cards; or a schematic device, by its name, and
/// the terminal, by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unit {
    Card(usize),
    Device { name: String, terminal: String },
}

/// The occurrence of a terminal that a term reads, a unit's pin that is the
/// terminal (proposals/done/names_and_terminals.md, "A terminal of several
/// units"): the instances of the testbench, as it is written, that reach the
/// module that holds it, its unit there, and its position among the unit's
/// pins in a card's order, a card's net's or a device's terminal's, `d`, `g`,
/// `s` 0, 1, 2. A look's meter moves an occurrence onto a node of its own,
/// which a reading of it binds (bindings.rs of the compile program).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub inside: Vec<String>,
    pub unit: Unit,
    pub position: usize,
}

/// A node that a reading reads, its weight and the terminal's occurrence that
/// it is read at; no node of the testbench's ground, which reads 0 V with its
/// weight, and no occurrence of an instance's port, whose nodes are its
/// points'.
#[derive(Clone, Debug, PartialEq)]
pub struct Term {
    pub node: Option<Node>,
    pub weight: f64,
    pub occurrence: Option<Occurrence>,
}

/// What a terminal's or a port's voltage is: the weighted sum of its terms'
/// voltages, in their order, its weights summing to 1; and the mean that it
/// is, in words, as a view says it, `mean of 2 fingers`, empty of the net's
/// one node.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub terms: Vec<Term>,
    pub mean: String,
}

/// What a reading's path is, as a refusal states it.
const FORM: &str = "a voltage is read at a device's terminal or an instance's port by its path, \
     the instances that hold the part, joined by a slash, and the part's name and the terminal's \
             or the port's, joined by a dot, as DUT/M1.g or DUT/X1.out";

/// A body's refusal, of `named`'s `terminal`, `what` it is.
fn body(named: &str, terminal: &str, what: &str) -> String {
    format!(
        "{named}: {} is {what}, which devices share, and no device's own terminal, so no \
         voltage is read at it; its net is read by its name",
        quoted(terminal)
    )
}

/// The modules of `package`, by their names.
fn modules(package: &Package) -> HashMap<&str, &Module> {
    package
        .modules
        .iter()
        .map(|module| (module.name.as_str(), module))
        .collect()
}

/// The netlist of `module`, which the walk reaches as `what`; or why it has
/// none, of the reading `named`.
fn netlist_of<'a>(module: &'a Module, named: &str, what: &str) -> Result<&'a Netlist, String> {
    match &module.body {
        Some(module::Body::Netlist(netlist)) => Ok(netlist),
        Some(module::Body::Cards(_)) | None => Err(format!("{named}: {what} has no netlist")),
    }
}

/// `terminal` of `device`, of the reading `named`: its net in its
/// module and its position among its terminals in an extracted card's order;
/// or why it isn't read, a body's, a diode's other side's, a terminal that the
/// device hasn't. `side` gives a diode's cell's side that is read
/// (`reading_with`).
fn terminal_of<S>(
    named: &str,
    device: &Device,
    terminal: &str,
    side: &S,
) -> Result<(String, usize, Kind), String>
where
    S: Fn(&str) -> Result<Option<DiodeSide>, String>,
{
    let found = |terminals: &[(&str, &str)], kind: Kind| {
        terminals
            .iter()
            .position(|(name, _)| *name == terminal)
            .map(|at| (terminals[at].1.to_string(), at, kind))
            .ok_or_else(|| {
                let names: Vec<&str> = terminals.iter().map(|(name, _)| *name).collect();
                format!(
                    "{named}: {} isn't a terminal of {}, whose terminals are {}",
                    quoted(terminal),
                    quoted(&device.name),
                    names.join(", ")
                )
            })
    };
    match &device.kind {
        Some(device::Kind::Mosfet(mosfet)) => {
            if terminal == "b" {
                return Err(body(
                    named,
                    terminal,
                    "a MOSFET's body, the substrate or a well",
                ));
            }
            found(
                &[("d", &mosfet.d), ("g", &mosfet.g), ("s", &mosfet.s)],
                Kind::Mosfet,
            )
        }
        Some(device::Kind::PdkResistor(resistor)) => {
            if terminal == "body" {
                return Err(body(
                    named,
                    terminal,
                    "a resistor's body, the substrate or a well",
                ));
            }
            found(
                &[("a", &resistor.a), ("b", &resistor.b)],
                Kind::Resistor(resistor.multiplier),
            )
        }
        Some(device::Kind::PdkCapacitor(capacitor)) => found(
            &[("a", &capacitor.a), ("b", &capacitor.b)],
            Kind::Capacitor(capacitor.multiplier),
        ),
        Some(device::Kind::PdkDiode(diode)) => {
            let made = found(&[("a", &diode.a), ("c", &diode.c)], Kind::Diode)?;
            match side(&diode.cell)? {
                Some(read) if read.name() != terminal => Err(body(
                    named,
                    terminal,
                    match read {
                        DiodeSide::Cathode => "an N+ diode's anode, the substrate",
                        DiodeSide::Anode => "a P+ diode's cathode, the n-well",
                    },
                )),
                Some(_) | None => Ok(made),
            }
        }
        Some(device::Kind::IdealResistor(ideal)) => {
            found(&[("a", &ideal.a), ("b", &ideal.b)], Kind::Undrawn)
        }
        Some(device::Kind::IdealCapacitor(ideal)) => {
            found(&[("a", &ideal.a), ("b", &ideal.b)], Kind::Undrawn)
        }
        Some(device::Kind::IdealInductor(ideal)) => {
            found(&[("a", &ideal.a), ("b", &ideal.b)], Kind::Undrawn)
        }
        Some(device::Kind::VoltageSource(source)) => {
            found(&[("p", &source.p), ("n", &source.n)], Kind::Undrawn)
        }
        Some(device::Kind::CurrentSource(source)) => {
            found(&[("p", &source.p), ("n", &source.n)], Kind::Undrawn)
        }
        Some(device::Kind::Vcvs(source)) => found(
            &[
                ("p", &source.p),
                ("n", &source.n),
                ("cp", &source.cp),
                ("cn", &source.cn),
            ],
            Kind::Undrawn,
        ),
        Some(device::Kind::Vccs(source)) => found(
            &[
                ("p", &source.p),
                ("n", &source.n),
                ("cp", &source.cp),
                ("cn", &source.cn),
            ],
            Kind::Undrawn,
        ),
        Some(device::Kind::Switch(switch)) => found(
            &[
                ("a", &switch.a),
                ("b", &switch.b),
                ("cp", &switch.cp),
                ("cn", &switch.cn),
            ],
            Kind::Undrawn,
        ),
        None => Err(format!(
            "{named}: {} is a device of no kind",
            quoted(&device.name)
        )),
    }
}

/// What a terminal's device is, as its reading after layout finds its units:
/// a MOSFET's fingers, a passive's cards and its units, a diode's card, or an
/// element that no layout draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Mosfet,
    Resistor(i32),
    Capacitor(i32),
    Diode,
    Undrawn,
}

/// The testbench's modules on a path as it is written, from its top: each
/// module and the instance of the next, up to the module of cards that the
/// path enters, where it enters one.
struct Written<'a> {
    modules: Vec<&'a Module>,
    instances: Vec<String>,
}

impl Written<'_> {
    /// The node that `node` is of the module that the first `depth` of the
    /// instances reach: where it is a port of that module, the net that the
    /// port joins in the module above, and so up to the module of which it is
    /// no port, or the testbench; none where that is the testbench's ground.
    fn resolved(&self, mut depth: usize, mut node: String) -> Result<Option<Node>, String> {
        while depth > 0 {
            let module = self.modules[depth];
            if !module.ports.iter().any(|port| port.name == node) {
                break;
            }
            let instance = &self.instances[depth - 1];
            let Some(module::Body::Netlist(above)) = &self.modules[depth - 1].body else {
                return Err(format!(
                    "{} holds no netlist of its instance {}",
                    self.modules[depth - 1].name,
                    quoted(instance)
                ));
            };
            let joined = above
                .instances
                .iter()
                .find(|found| found.name == *instance)
                .and_then(|found| found.connections.iter().find(|c| c.port == node))
                .ok_or_else(|| {
                    format!(
                        "{}'s instance {} joins no net to its port {}",
                        self.modules[depth - 1].name,
                        quoted(instance),
                        quoted(&node)
                    )
                })?;
            node = joined.net.clone();
            depth -= 1;
        }
        if depth == 0
            && self.modules[0].ports.iter().any(|found| {
                found.name == node && found.role.as_known() == Some(port::Role::GROUND)
            })
        {
            return Ok(None);
        }
        Ok(Some(Node {
            inside: self.instances[..depth].to_vec(),
            node,
        }))
    }
}

/// `count` of `what`, a mean's words: `mean of 2 fingers`, and of one
/// `its finger`.
fn mean_of(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("its {one}")
    } else {
        format!("mean of {count} {many}")
    }
}

/// The side of a PDK diode of `cell` that is read, its diffusion's, by the
/// junction of `pdk`'s diode class of the cell (pdk.proto's
/// `DiodeClass.Junction`); or why `pdk` says none.
pub fn diode_side(pdk: &Pdk, cell: &str) -> Result<Option<DiodeSide>, String> {
    let Some(class) = pdk.diode_classes.iter().find(|class| class.cell == cell) else {
        return Err(format!(
            "{} has no diode class of the cell {cell}, whose junction says which side is its \
             diffusion",
            pdk.name
        ));
    };
    match class.junction.as_known() {
        Some(diode_class::Junction::N_IN_SUBSTRATE) => Ok(Some(DiodeSide::Cathode)),
        Some(diode_class::Junction::P_IN_NWELL) => Ok(Some(DiodeSide::Anode)),
        Some(diode_class::Junction::JUNCTION_UNSPECIFIED) | None => Err(format!(
            "{}'s diode class of the cell {cell} states no junction, which says which side is \
             its diffusion",
            pdk.name
        )),
    }
}

/// The kind of connection that `path`, a path inside an instance of
/// `package`, a testbench as it is written, names, a device's terminal or a
/// part's port of the schematic, or None where it names neither, through each module of cards that it enters by the schematic
/// that `records` gives of it: its leaf a connection's form, `M1.g` or `X1.out`,
/// whose part is a device of the module that its instances reach with a
/// terminal of that name, a body's too, or an instance there whose module
/// has a port of that name. A path that names one is read where it is named,
/// or refused there (`reading_with`), and as no net, whatever net has the
/// name (proposals/done/explicit_references.md, "Measuring the same object in
/// different ways").
pub fn connection_at<'a, R>(package: &'a Package, records: R, path: &str) -> Option<Named>
where
    R: Fn(&str) -> Option<Records<'a>>,
{
    let reference = Reference::split(path);
    let ConnectionForm {
        part,
        name: connection,
    } = ConnectionForm::split(reference.leaf)?;
    if reference.path.is_empty() {
        return None;
    }
    let Ok(Walk {
        within, netlist, ..
    }) = walk(package, &records, &reference.path, path)
    else {
        return None;
    };
    if let Some(device) = netlist.devices.iter().find(|d| d.name == part) {
        return circuit::devices::terminals(device)
            .is_ok_and(|terminals| terminals.iter().any(|(name, _)| *name == connection))
            .then_some(Named::Terminal);
    }
    netlist
        .instances
        .iter()
        .find(|instance| instance.name == part)
        .and_then(|instance| within.get(instance.module.as_str()))
        .filter(|module| module.ports.iter().any(|port| port.name == connection))
        .map(|_| Named::PartPort)
}

/// A block's schematic placed as the one element of a testbench of it
/// alone, by which a path inside the block, as a look or a probe writes
/// one, its first part the block's element, `DUT/M1.d`, is told a device's
/// terminal or an instance's port of the schematic (`connection_at`) from a net's
/// path, as a refusal of a look's that offers a path that it found itself
/// asks. It is placed once, for each term of each call.
pub struct PinsInside {
    placed: Package,
}

/// The name of the element that a [`PinsInside`] places the block as, which
/// a path's own first part stands for.
const ELEMENT: &str = "DUT";

impl PinsInside {
    /// `schematic`, a block's, placed.
    pub fn new(schematic: &Package) -> Self {
        let mut placed = schematic.clone();
        let mut name = "look".to_string();
        while placed.modules.iter().any(|found| found.name == name) {
            name.push('_');
        }
        placed.modules.push(Module {
            name: name.clone(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                instances: vec![circuit_rust_proto::ledare::Instance {
                    name: ELEMENT.to_string(),
                    module: schematic.top.clone(),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        placed.top = name;
        Self { placed }
    }

    /// Whether `path`, whatever its first part, the block's element, names
    /// a device's terminal or an instance's port of the schematic; a path of
    /// no instance, `M1.g`, names none.
    pub fn names(&self, path: &str) -> bool {
        let Some((_, rest)) = path.split_once('/') else {
            return false;
        };
        connection_at(&self.placed, |_| None, &format!("{ELEMENT}/{rest}")).is_some()
    }
}

/// Where a path's instances, `instances`, reach from `package`'s top, a
/// testbench as it is written: the modules on the path as it is written,
/// the modules that the module reached is among, a schematic's where the
/// path entered a module of cards, that module and its netlist, and the
/// module of cards that the path enters, with how many of the instances
/// reach it; or why the walk stops, of the reading `named`.
struct Walk<'a> {
    written: Written<'a>,
    within: HashMap<&'a str, &'a Module>,
    module: &'a Module,
    netlist: &'a Netlist,
    extracted: Option<(&'a Module, usize)>,
}

/// The walk of `instances` from `package`'s top, through each module of
/// cards that it enters by the schematic that `records` gives of it
/// ([`Walk`]).
fn walk<'a, R>(
    package: &'a Package,
    records: &R,
    instances: &[&str],
    named: &str,
) -> Result<Walk<'a>, String>
where
    R: Fn(&str) -> Option<Records<'a>>,
{
    let mut within = modules(package);
    let mut module = *within
        .get(package.top.as_str())
        .ok_or_else(|| format!("the testbench has no top module {}", quoted(&package.top)))?;
    let mut written = Written {
        modules: vec![module],
        instances: Vec::new(),
    };
    // The module of cards that the path enters, and how many of its
    // instances reach it.
    let mut extracted: Option<(&'a Module, usize)> = None;
    let mut netlist = netlist_of(module, named, "the testbench")?;
    for (at, step) in instances.iter().enumerate() {
        let Some(instance) = netlist.instances.iter().find(|i| i.name == *step) else {
            let is = if netlist.devices.iter().any(|d| d.name == *step) {
                format!("{} is a device of {}", quoted(step), module.name)
            } else {
                format!("{} has no instance {}", module.name, quoted(step))
            };
            return Err(format!("{named}: {is}; {FORM}"));
        };
        module = *within.get(instance.module.as_str()).ok_or_else(|| {
            format!(
                "{named}: the circuit has no module {}",
                quoted(&instance.module)
            )
        })?;
        if extracted.is_none() {
            written.instances.push((*step).to_string());
            written.modules.push(module);
        }
        if let Some(module::Body::Cards(_)) = &module.body {
            let Some(own) = records(&module.name).map(|own| own.schematic) else {
                return Err(format!(
                    "{named}: {} is a module of cards without its schematic, whose parts no \
                     path names",
                    join(&instances[..=at])
                ));
            };
            extracted.get_or_insert((module, at + 1));
            within = modules(own);
            module = *within.get(own.top.as_str()).ok_or_else(|| {
                format!(
                    "{named}: the schematic of {} has no top module {}",
                    join(&instances[..=at]),
                    quoted(&own.top)
                )
            })?;
        }
        netlist = netlist_of(module, named, &join(&instances[..=at]))?;
    }
    Ok(Walk {
        written,
        within,
        module,
        netlist,
        extracted,
    })
}

/// The reading of the voltage at what `path` names inside an instance of
/// `package`, a testbench as it is written: a device's terminal, `DUT/M1.g`,
/// or an instance's port, `DUT/X1.out`, through each module of cards that the
/// path enters, an extracted block, by the source schematic, the places, the
/// pools and the pins that `records(module)` gives of it ([`Records`]);
/// `side(cell)` gives the side of a PDK diode's cell
/// that is read, none where either is (as the pool gate takes the reading
/// that the compile program bound), or why the PDK names no such cell.
/// Refuses a path outside an instance, a leaf of no dot, instances that a
/// module lacks, a part that the module reached lacks, a body and a diode's
/// other side, a terminal that the device hasn't, a pin that the instance's
/// module hasn't, and after layout what the units' mapping refuses: a
/// MOSFET's fingers as a break's mapping refuses them (cut.rs), a diode that
/// shares its key with another, a passive that does where its pool has no
/// places or a card of it no device by its place, a passive or a diode whose
/// cards so taken aren't its units ([`pool_cards`]), and a pin whose points
/// the extraction doesn't bind.
pub fn reading_with<'a, R, S>(
    package: &'a Package,
    records: R,
    path: &str,
    side: S,
) -> Result<Reading, String>
where
    R: Fn(&str) -> Option<Records<'a>>,
    S: Fn(&str) -> Result<Option<DiodeSide>, String>,
{
    let named = format!("reading {}", quoted(path));
    let reference = Reference::split(path);
    let (instances, last) = (reference.path.as_slice(), reference.leaf);
    if instances.is_empty() {
        return Err(format!(
            "{named} isn't inside an instance of the testbench: {FORM}"
        ));
    }
    let Some(ConnectionForm {
        part,
        name: connection,
    }) = ConnectionForm::split(last)
    else {
        return Err(format!(
            "{named}: {} names no device's terminal or instance's port; {FORM}",
            quoted(last)
        ));
    };
    let Walk {
        written,
        within,
        module,
        netlist,
        extracted,
    } = walk(package, &records, instances, &named)?;
    // A device's terminal, or an instance's port: the net on it in the module
    // reached, and what finds its units after layout.
    let (net, found) = if let Some(device) = netlist.devices.iter().find(|d| d.name == part) {
        let (net, position, kind) = terminal_of(&named, device, connection, &side)?;
        (net, Found::Terminal { position, kind })
    } else if let Some(instance) = netlist.instances.iter().find(|i| i.name == part) {
        let of = within.get(instance.module.as_str()).ok_or_else(|| {
            format!(
                "{named}: the circuit has no module {}",
                quoted(&instance.module)
            )
        })?;
        if !of.ports.iter().any(|port| port.name == connection) {
            let ports: Vec<&str> = of.ports.iter().map(|port| port.name.as_str()).collect();
            return Err(format!(
                "{named}: {} has no port {}, as {} declares none of the name: its ports are {}",
                quoted(part),
                quoted(connection),
                of.name,
                ports.join(", ")
            ));
        }
        let joined = instance
            .connections
            .iter()
            .find(|c| c.port == connection)
            .ok_or_else(|| {
                format!(
                    "{named}: {} of {} joins no net to its port {}",
                    quoted(part),
                    module.name,
                    quoted(connection)
                )
            })?;
        (joined.net.clone(), Found::Pin)
    } else {
        return Err(format!(
            "{named}: {} has no device or instance {}; {FORM}",
            module.name,
            quoted(part)
        ));
    };
    let Some((cards, reached)) = extracted else {
        // Before layout, the net that it is on, of the device's terminal or
        // of no occurrence, an instance's port.
        let depth = written.instances.len();
        let occurrence = match found {
            Found::Terminal { position, .. } => Some(Occurrence {
                inside: written.instances.clone(),
                unit: Unit::Device {
                    name: part.to_string(),
                    terminal: connection.to_string(),
                },
                position,
            }),
            Found::Pin => None,
        };
        return Ok(Reading {
            terms: vec![Term {
                node: written.resolved(depth, net)?,
                weight: 1.0,
                occurrence,
            }],
            mean: String::new(),
        });
    };
    let Some(own) = records(&cards.name) else {
        return Err(format!("{named}: {} has no schematic", cards.name));
    };
    let schematic = own.schematic;
    // The part's path in the block's schematic, `X1/M3`.
    let local = join(
        instances[reached..]
            .iter()
            .copied()
            .chain(std::iter::once(part)),
    );
    let (nodes, mean): (Vec<Weighed>, String) = match found {
        Found::Terminal {
            kind: Kind::Undrawn,
            ..
        } => {
            return Err(format!(
                "{named}: {} of {}, a block extracted from its layout, is an element that no \
                 layout draws",
                quoted(part),
                cards.name
            ));
        }
        Found::Terminal {
            kind: Kind::Mosfet,
            position,
        } => {
            let fingers = sim_compile_cut::reading_fingers(
                cards,
                schematic,
                own.places.as_deref(),
                &local,
                position,
            )
            .map_err(|why| format!("{named}: {why}"))?;
            let nodes = nodes_of(cards, &fingers)?;
            let count = fingers
                .iter()
                .map(|(at, _)| *at)
                .collect::<BTreeSet<usize>>()
                .len();
            let mean = if nodes.len() == count {
                mean_of(count, "finger", "fingers")
            } else {
                format!(
                    "mean of both channel pins of {}",
                    plural(count, "finger", "fingers")
                )
            };
            (weighted(nodes, &fingers), mean)
        }
        Found::Terminal {
            kind: kind @ (Kind::Resistor(units) | Kind::Capacitor(units)),
            position,
        } => passive(&named, cards, &own, &local, position, units, kind)?,
        Found::Terminal {
            kind: Kind::Diode,
            position,
        } => passive(&named, cards, &own, &local, position, 1, Kind::Diode)?,
        Found::Pin => points(&named, &own, &local, connection)?,
    };
    let mut terms = Vec::with_capacity(nodes.len());
    for (node, weight, pin) in nodes {
        terms.push(Term {
            node: written.resolved(reached, node)?,
            weight,
            occurrence: pin.map(|(card, position)| Occurrence {
                inside: written.instances.clone(),
                unit: Unit::Card(card),
                position,
            }),
        });
    }
    Ok(Reading { terms, mean })
}

/// What a reading's part is: a device's terminal, at `position` among its
/// terminals in an extracted card's order, of a device of `kind`; or an
/// instance's port.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Found {
    Terminal { position: usize, kind: Kind },
    Pin,
}

/// The nodes of the pins `pins` of `cards`, each a card's position among its
/// cards and its terminal's among its nets, in their order.
fn nodes_of(cards: &Module, pins: &[(usize, usize)]) -> Result<Vec<String>, String> {
    let Some(module::Body::Cards(found)) = &cards.body else {
        return Err(format!("{} isn't a module of cards", cards.name));
    };
    pins.iter()
        .map(|&(at, position)| match &found.cards[at].element {
            Some(card::Element::Device(device)) => {
                device.nets.get(position).cloned().ok_or_else(|| {
                    format!(
                        "{}'s card {} has no terminal {}",
                        cards.name,
                        found.cards[at].name,
                        position + 1
                    )
                })
            }
            _ => Err(format!(
                "{}'s card {} is no device's",
                cards.name, found.cards[at].name
            )),
        })
        .collect()
}

/// A node that a reading reads after layout, its weight, and of a terminal's
/// occurrence the card's pin that it is, by the card's position among its
/// module's cards and the pin's among its nets.
type Weighed = (String, f64, Option<(usize, usize)>);

/// Each of `nodes`, an occurrence of the `nodes.len()` that a terminal's
/// mean takes, the node of the card's pin of `pins` in its order, with its
/// weight, 1/n.
fn weighted(nodes: Vec<String>, pins: &[(usize, usize)]) -> Vec<Weighed> {
    let weight = 1.0 / nodes.len() as f64;
    nodes
        .into_iter()
        .zip(pins)
        .map(|(node, pin)| (node, weight, Some(*pin)))
        .collect()
}

/// The nodes of the terminal at `position` of `local`, a PDK passive's or
/// diode's path in `schematic` of `units` units and of `kind`, in `cards`, a
/// module of cards extracted from a layout of `schematic`, and the mean that
/// they make, in words: of its cards' pins ([`passive_pins`]), a resistor's
/// end by its net either way round and both ends of each card where its ends
/// are on one net, as they can't be told apart. Refuses what
/// [`passive_pins`] refuses, each by the reading `named`.
#[allow(clippy::too_many_arguments)]
fn passive(
    named: &str,
    cards: &Module,
    own: &Records<'_>,
    local: &str,
    position: usize,
    units: i32,
    kind: Kind,
) -> Result<(Vec<Weighed>, String), String> {
    let ends = matches!(kind, Kind::Resistor(_));
    let found = passive_pins(named, cards, own, local, position, Some(units), ends)?;
    let mean = if found.both {
        format!(
            "mean of both ends of {}",
            plural(found.count, "unit", "units")
        )
    } else {
        mean_of(found.count, "unit", "units")
    };
    Ok((weighted(nodes_of(cards, &found.pins)?, &found.pins), mean))
}

/// The pins of a PDK passive's or diode's terminal after layout
/// ([`passive_pins`]): each a card's place among the module's cards and its
/// pin's among the card's nets; whether a resistor's ends, on one net, are
/// both taken of each card; and how many cards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PassivePins {
    pub pins: Vec<(usize, usize)>,
    pub both: bool,
    pub count: usize,
}

/// The pins of the terminal at `position` of `local`, a PDK passive's or
/// diode's path in `own.schematic` of `units` units, its multiplier where
/// none is given, in `cards`, a module of
/// cards extracted from a layout of that schematic: of its cards of its key
/// in the block's pools (`own.pools`, [`pool_cards`]), all of the key's
/// where it is its key's only device, else those that their places give it,
/// a card a unit; each card's pin by its position, or, of a resistor's end
/// (`ends`), by its net either way round, and both ends of each card where
/// its ends are on one net, as they can't be told apart. Refuses a device
/// that no pool holds, what [`pool_cards`] refuses, and a card whose pin isn't
/// on the device's net, each by the reading or the meter `named`.
///
/// # Errors
///
/// As said.
pub fn passive_pins(
    named: &str,
    cards: &Module,
    own: &Records<'_>,
    local: &str,
    position: usize,
    units: Option<i32>,
    ends: bool,
) -> Result<PassivePins, String> {
    let Some(pool) = own
        .pools
        .iter()
        .find(|pool| pool.devices.iter().any(|device| device == local))
    else {
        return Err(format!(
            "{named}: {}, a block extracted from its layout, keys no card of {local} \
             (`Annotated.pools`)",
            cards.name
        ));
    };
    let schematic_words = |raised: net_names::Raised| {
        format!("{named}: the schematic of {}: {}", cards.name, raised.words)
    };
    let devices =
        net_names::schematic_devices_with_paths(own.schematic).map_err(schematic_words)?;
    let device = devices.iter().find(|found| found.path == local);
    let units = match (units, device.map(|found| &found.message.kind)) {
        (Some(units), _) => units,
        (None, Some(Some(device::Kind::PdkResistor(resistor)))) => resistor.multiplier,
        (None, Some(Some(device::Kind::PdkCapacitor(capacitor)))) => capacitor.multiplier,
        (None, _) => 1,
    };
    let taken = pool_cards(named, pool, local, units)?;
    let Some(device) = device else {
        return Err(format!(
            "{named}: the schematic of {} has no device {}",
            cards.name,
            quoted(local)
        ));
    };
    let nets = &device.device.nets;
    let Some(net) = nets.get(position) else {
        return Err(format!(
            "{named}: {local} of the schematic of {} has no terminal {}",
            cards.name,
            position + 1
        ));
    };
    // A resistor's ends on one net can't be told apart: both are taken.
    let by_net = ends && position < 2;
    let both = by_net && nets.first() == nets.get(1);
    let flat_nets = net_names::flat_nets(own.schematic).map_err(schematic_words)?;
    let Some(module::Body::Cards(found)) = &cards.body else {
        return Err(format!("{named}: {} isn't a module of cards", cards.name));
    };
    let mut pins: Vec<(usize, usize)> = Vec::new();
    for name in &taken {
        let Some(at) = found.cards.iter().position(|card| card.name == *name) else {
            return Err(format!(
                "{named}: {}'s pools name a card {name} that it lacks",
                cards.name
            ));
        };
        let Some(card::Element::Device(card)) = &found.cards[at].element else {
            return Err(format!(
                "{named}: {}'s card {name} is no device's",
                cards.name
            ));
        };
        let on = |end: usize| {
            card.nets
                .get(end)
                .is_some_and(|node| net_names::net(node, &flat_nets) == *net)
        };
        let ends: Vec<usize> = if both {
            vec![0, 1]
        } else if by_net {
            (0..2).filter(|&end| on(end)).collect()
        } else {
            vec![position]
        };
        if ends.len() != if both { 2 } else { 1 } || !ends.iter().all(|&end| on(end)) {
            return Err(format!(
                "{named}: {}'s card {name}, of {local}'s key, has no pin on {net}, where \
                 {local}'s is, as one",
                cards.name
            ));
        }
        pins.extend(ends.into_iter().map(|end| (at, end)));
    }
    Ok(PassivePins {
        pins,
        both,
        count: taken.len(),
    })
}

/// The cards of `local`'s key in `pool`, by their names, that are `local`'s,
/// `units` of them, a card a unit (proposals/done/names_and_terminals.md,
/// "Whose card a passive's is"): every card of the key, where `local` is its
/// key's only device; else, of a pool of several, whose cards the extraction
/// keys alike, those whose places give them to `local` (`Pool.placed`, the
/// strip or plate of the drawn cells that holds each card's point). Refuses, by
/// the reading or the meter `named`, a pool of several that has no places, a
/// diode's, or of which a card has no device by its place, naming the card,
/// and a device whose cards so taken aren't its units.
///
/// # Errors
///
/// As said.
pub fn pool_cards<'p>(
    named: &str,
    pool: &'p compile::Pool,
    local: &str,
    units: i32,
) -> Result<Vec<&'p str>, String> {
    let units_word = |count: i32| if count == 1 { "unit" } else { "units" };
    if pool.devices.len() == 1 {
        if usize::try_from(units).ok() != Some(pool.cards.len()) {
            return Err(format!(
                "{named}: {local} has {units} {} in the schematic, and the extraction has {} {} \
                 of its key, {}, where a reading takes a card a unit",
                units_word(units),
                pool.cards.len(),
                if pool.cards.len() == 1 {
                    "card"
                } else {
                    "cards"
                },
                pool.key
            ));
        }
        return Ok(pool.cards.iter().map(String::as_str).collect());
    }
    let others: Vec<&str> = (pool.devices.iter())
        .filter(|device| *device != local)
        .map(String::as_str)
        .collect();
    if pool.placed.is_empty() {
        return Err(format!(
            "{named}: {local} shares its key, {}, with {}, so that the extraction's cards of the \
             key are theirs together and which of them are {local}'s isn't known",
            pool.key,
            others.join(", ")
        ));
    }
    let placed = |at: usize| pool.placed.get(at).map_or("", String::as_str);
    if let Some(at) = (0..pool.cards.len()).find(|&at| placed(at).is_empty()) {
        return Err(format!(
            "{named}: {local} shares its key, {}, with {}, and the extraction's card {} of the \
             key has no device by its place, no strip or plate of theirs holding its point, so \
             which of the key's cards are {local}'s isn't known",
            pool.key,
            others.join(", "),
            pool.cards[at]
        ));
    }
    let taken: Vec<&str> = (0..pool.cards.len())
        .filter(|&at| placed(at) == local)
        .map(|at| pool.cards[at].as_str())
        .collect();
    if usize::try_from(units).ok() != Some(taken.len()) {
        return Err(format!(
            "{named}: {local} has {units} {} in the schematic, and {} of its key's cards, {}, \
             which it shares with {}, stand in its strips or plates, where a reading takes a card \
             a unit",
            units_word(units),
            taken.len(),
            pool.key,
            others.join(", ")
        ));
    }
    Ok(taken)
}

/// `count` and its noun: `1 unit`, `2 units`.
fn plural(count: usize, one: &str, many: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {many}")
    }
}

/// The nodes of the pin `pin` of `local`, an instance's path in a block's
/// schematic, each with its weight, and the mean that they make, in words:
/// of each of its points that the extraction records (`own.pins`), each node
/// with its weight there over the number of points, in their order. Refuses
/// a pin of no points, and one of a point that reads no node, naming the pin
/// and the point, by the reading `named`.
fn points(
    named: &str,
    own: &Records<'_>,
    local: &str,
    pin: &str,
) -> Result<(Vec<Weighed>, String), String> {
    let Some(found) = (own.pins.iter()).find(|found| found.instance == local && found.pin == pin)
    else {
        return Err(format!(
            "{named}: the extraction records no point of {local}'s port {pin} \
             (`Annotated.pins`)"
        ));
    };
    if found.points.is_empty() {
        return Err(format!(
            "{named}: the extraction records {local}'s port {pin} of no point"
        ));
    }
    let count = found.points.len() as f64;
    let mut nodes = Vec::new();
    for (at, point) in found.points.iter().enumerate() {
        if !point.unbound.is_empty() || point.nodes.is_empty() {
            let why = if point.unbound.is_empty() {
                "it reads no node"
            } else {
                point.unbound.as_str()
            };
            return Err(format!(
                "{named}: point {} of {local}'s port {pin}, of its shape {} at ({}, {}) nm, is \
                 unbound: {why}",
                at + 1,
                point.shape + 1,
                point.x_nm,
                point.y_nm
            ));
        }
        nodes.extend(
            (point.nodes.iter()).map(|node| (node.node.clone(), node.weight / count, None)),
        );
    }
    Ok((nodes, mean_of(found.points.len(), "point", "points")))
}
