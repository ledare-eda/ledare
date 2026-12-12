// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The well bias's check of a block's circuit: each body on a net of a port
//! whose role the PDK's rule asks for, in the sign-off report's findings
//! (docs/proposals/done/signoff.md, "Well bias"), and each second ring around a
//! stated forward-biased junction's ring. The sign-off program runs it on a
//! block's circuit, and on the second rings that its cells record
//! (signoff/cells, `Cells::well_bias_rings`); its tests read this package's
//! fixtures (well_bias_fixtures_test.rs; proposals/done/layout_in_rust.md, step
//! 15j).
//!
//! GF180MCU's LU.9 and LU.10 put n-well taps on the highest potential and the
//! substrate on the lowest. The check holds them in their static form, by the
//! roles of the block's ports (decision 6): a body that is an n-well on a net
//! of a `SUPPLY` port, and one that is the substrate on a net of a `GROUND`
//! port. Ledare draws no isolated p-well, and a resistor's body is the
//! substrate under it (`ResistorLayout` in ledare/pdk/pdk.proto), so a PMOS's
//! body is an n-well, and an NMOS's or a resistor's is the substrate; so is a
//! diode's, by its class's junction (`DiodeClass.junction`): the n-well of P+
//! diffusion in one, its cathode, and the substrate of N+ diffusion in it, its
//! anode.
//!
//! It holds each second ring so too (`ring_findings`), a ring of the other
//! region's taps around a stated forward-biased junction's ring (cell.proto's
//! `GuardRing.around`), whose taps tie an n-well or the substrate that no
//! device's body names: a well's taps' second ring on a net of a `SUPPLY` port,
//! the highest rail in GF180MCU IO.1(a2), and a substrate's on a net of
//! a `GROUND` port, the lowest rail in IO.3(a2),
//! read as LU.9 and LU.10 are, from the cells that the layout draws, each
//! ring's net as the block's module connects it.
//!
//! It reads the circuit alone, flat: the block's own module and the modules
//! that it places, at every level, each body's net as the block's module
//! connects it, so that a child's body on its own port is held where its parent
//! joins that port. A module of cards, whose bodies it can't see, is its
//! error. Its item is the device, by its path as every item that names a device
//! names it (`items.device`: "M3", "X1/M3"). The rule states no figure, so a
//! finding has value, limit and ratio 0, and every one falls short; its
//! `context` says where the body is and what the rule asks for, and its
//! `devices` and `nets` the device and its body's net, a second ring's its
//! net, each named as an item names a device, so that the sign-off view can
//! show it. The descriptor's answer says whether it runs: by its rules
//! (`limits`), which name the source's rule for each body; a hazard that a
//! deck answers is DRC's, and one that is unchecked the report lists without
//! a finding.
//!
//! A body that is an n-well, a PMOS's or a P+ diode's cathode, must be on a net
//! of a `SUPPLY` port, and one that is the substrate, an NMOS's, a resistor's
//! or an N+ diode's anode, on a net of a `GROUND` port, each net as the block's
//! own module connects it. A second ring's taps are held so, from what the
//! cells record of their guard rings (`Cells`), which the program reads from
//! the cells' message. Each net is its placement's
//! (`signoff_items::Placements`) and its name there; the walks keep stacks of
//! their own.

use std::collections::HashMap;

use circuit::modules::Modules;
use circuit_rust_proto::ledare::{Instance, Module, Package, Polarity, Port, device, module};
use pdk_rust_proto::ledare::diode_class::Junction;
use report_rust_proto::ledare::{FindingPart, SignoffFinding, WellBiasPart, finding_part};
use signoff_items::{ROOT, Walk};
use signoff_rust_proto::ledare::__buffa::oneof::well_bias::Answer;
use signoff_rust_proto::ledare::{WellBias, WellBiasRules};

/// The hazard's field in the catalogue.
pub const HAZARD: &str = "well_bias";

/// The role of the port whose net an n-well must be on, the highest
/// potential, and the substrate, the lowest, by its name (`Port.Role` in
/// ledare/circuit/circuit.proto).
const N_WELL: &str = "SUPPLY";
const SUBSTRATE: &str = "GROUND";

/// Why the check can't measure a circuit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// A module of cards, a MOSFET without a polarity, or a diode of a
    /// cell of no diode class: the check's own error (`WellBiasError`), in
    /// its words.
    Bias(String),
    /// A module that the package doesn't have, by its name, where the
    /// Python's `modules[name]` raised a `KeyError`.
    Missing(String),
    /// A port's role that names no value, where protobuf's `Role.Name`
    /// raised a `ValueError`, in its words.
    Role(String),
    /// A module, or a cell, placed within itself, where the Python's
    /// recursion raised a `RecursionError`.
    Recursion,
}

/// A diode class's junction, by its cell (well_bias.py's `junctions`), as
/// its number in pdk.proto's `DiodeClass.Junction`.
pub type Junctions = HashMap<String, i32>;

/// A device's body, as the block's own module connects it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Body {
    /// The device, as an item names it (`signoff_items::device`).
    pub device: String,
    /// Whether it is an n-well, a PMOS's or a P+ diode's, rather than the
    /// substrate.
    pub n_well: bool,
    /// Its net: of the block's own module, or of a placed module that no
    /// port of it joins to one of the block's, by the path of its
    /// instances.
    pub net: String,
    pub path: Vec<String>,
}

/// A guard ring that a cell records: its name, its net, whether its taps
/// are a well's, and the ring that it surrounds, none of a first ring
/// (cell.proto's `GuardRing`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardRing {
    pub name: String,
    pub net: String,
    pub well: bool,
    pub around: String,
}

/// What a cell records of its guard rings, and the cells that it places.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// Its name, its module's.
    pub name: String,
    /// Its own guard rings.
    pub guard_rings: Vec<GuardRing>,
    /// The guard rings of each subcell that its drawing flattened, by the
    /// subcell's path (`Cell.subcells`).
    pub subcells: Vec<(String, Vec<GuardRing>)>,
    /// Each instance that it places, by its name, and its cell's index.
    pub instances: Vec<(String, usize)>,
}

/// A layout's cells, the top's first, each placed cell once, by its index.
pub type Cells = [Cell];

/// A second ring, as the block's own module connects its net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ring {
    /// The ring, as an item names it: its name, by the path of the
    /// instances that place its cell ("second", "X1/second").
    pub item: String,
    /// Whether its taps are a well's, in an n-well, rather than the
    /// substrate's.
    pub n_well: bool,
    /// The ring that it surrounds.
    pub around: String,
    pub net: String,
    pub path: Vec<String>,
}

/// A net as the block's own module connects it: its module's placement, its
/// name there, and, when it entered a level-1 instance through one of that
/// instance's ports, that port's name.
type Net<'a> = (usize, &'a str, Option<&'a str>);

/// Provenance of a body or second ring for `WellBiasPart`.
struct Provenance {
    instance: String,
    local_item: String,
    port_fed: bool,
    local_net: String,
}

fn provenance(
    holder_path: &[&str],
    item: &str,
    local_name: &str,
    owner_path: &[&str],
    net: &str,
    level1_port: Option<&str>,
) -> Provenance {
    if let Some(&inst) = holder_path.first()
        && !inst.is_empty()
    {
        let local_item = signoff_items::device(&holder_path[1..], local_name);
        let (port_fed, local_net) = match level1_port {
            Some(port) => (true, port.to_owned()),
            None => (
                false,
                signoff_items::device(owner_path.get(1..).unwrap_or(&[]), net),
            ),
        };
        Provenance {
            instance: inst.to_owned(),
            local_item,
            port_fed,
            local_net,
        }
    } else {
        Provenance {
            instance: String::new(),
            local_item: item.to_owned(),
            port_fed: false,
            local_net: signoff_items::device(owner_path, net),
        }
    }
}

/// The roles of the top module's ports, by their names, as protobuf's
/// `Role.Name` names them; an error of a role that names no value.
fn roles(top: &Module) -> Result<HashMap<&str, &'static str>, Error> {
    top.ports
        .iter()
        .map(|p| Ok((p.name.as_str(), role(p)?)))
        .collect()
}

fn role(p: &Port) -> Result<&'static str, Error> {
    use buffa::Enumeration;
    match p.role.as_known() {
        Some(role) => Ok(role.proto_name()),
        None => Err(Error::Role(format!(
            "Enum Role has no name defined for value {}",
            p.role.to_i32()
        ))),
    }
}

/// Where a net is, as a finding says it.
fn place(net: &str, path: &[String], role: Option<&str>) -> String {
    if !path.is_empty() {
        return format!("{net} of {}, no port of the block", path.join("/"));
    }
    match role {
        None => format!("{net}, no port"),
        Some(role) => format!("{net}, a {role} port"),
    }
}

/// The role of the port whose net it is, where it is the block's own
/// module's net, and the role that `n_well` asks for.
fn held_role<'r>(
    roles: &HashMap<&str, &'r str>,
    net: &str,
    path: &[String],
    n_well: bool,
) -> (Option<&'r str>, &'static str) {
    let role = if path.is_empty() {
        roles.get(net).copied()
    } else {
        None
    };
    (role, if n_well { N_WELL } else { SUBSTRATE })
}

/// The well bias's findings of the circuit `package`, its top module the
/// block's: each device whose body isn't on a net of a port of the role
/// that its kind asks for, by its item, a diode's by its class's junction
/// in `diodes`; none where the PDK doesn't answer the hazard by its rules.
pub fn findings(
    package: &Package,
    hazard: &WellBias,
    diodes: &Junctions,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(rules)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let modules = Modules::of(package);
    let top = named(&modules, &package.top)?;
    let roles = roles(top)?;
    let mut found = measured_bodies(&modules, top, diodes)?;
    found.sort_by(|a, b| a.0.device.cmp(&b.0.device));
    let mut findings = Vec::new();
    for (body, prov) in found {
        let (role, wanted) = held_role(&roles, &body.net, &body.path, body.n_well);
        if role != Some(wanted) {
            findings.push(body_finding(&body, prov, role, wanted, hazard, rules));
        }
    }
    Ok(findings)
}

fn named<'a>(modules: &Modules<'a>, name: &str) -> Result<&'a Module, Error> {
    modules
        .get(name)
        .ok_or_else(|| Error::Missing(name.to_owned()))
}

/// The finding of `body`, on a net of a port of `role`, or of none, where
/// the rule asks for one of `wanted`.
fn body_finding(
    body: &Body,
    prov: Provenance,
    role: Option<&str>,
    wanted: &str,
    hazard: &WellBias,
    rules: &WellBiasRules,
) -> SignoffFinding {
    let (kind, rule) = if body.n_well {
        ("an n-well", &rules.n_well)
    } else {
        ("the substrate", &rules.substrate)
    };
    SignoffFinding {
        hazard: HAZARD.to_owned(),
        item: body.device.clone(),
        source: hazard.source.clone(),
        guideline: hazard.guideline,
        context: format!(
            "its body, {kind}, on {}; {rule} asks for a {wanted} port's net",
            place(&body.net, &body.path, role)
        ),
        devices: vec![body.device.clone()],
        nets: vec![signoff_items::device(&body.path, &body.net)],
        parts: vec![FindingPart {
            instance: prov.instance,
            local_item: prov.local_item,
            detail: Some(finding_part::Detail::WellBias(Box::new(WellBiasPart {
                n_well: body.n_well,
                second_ring: false,
                rule: rule.clone(),
                wanted_role: wanted.to_owned(),
                actual_role: role.unwrap_or("").to_owned(),
                port_fed: prov.port_fed,
                local_net: prov.local_net,
                around: String::new(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// How many bodies of the circuit `package` the check holds: of every
/// MOSFET, resistor and diode, at every level (`bodies`).
pub fn held(package: &Package, diodes: &Junctions) -> Result<usize, Error> {
    let modules = Modules::of(package);
    let top = named(&modules, &package.top)?;
    Ok(bodies(&modules, top, diodes)?.len())
}

/// The body of each MOSFET, resistor and diode of module `top` and of the
/// modules that it places, at every level, on its net as `top` connects
/// it: a diode's by its class's junction, by its cell in `diodes`. They
/// come, and its errors, in the order of well_bias.py's walk: a module's
/// devices, then its instances', depth first.
pub fn bodies<'a>(
    modules: &Modules<'a>,
    top: &'a Module,
    diodes: &Junctions,
) -> Result<Vec<Body>, Error> {
    Ok(measured_bodies(modules, top, diodes)?
        .into_iter()
        .map(|(body, _)| body)
        .collect())
}

fn measured_bodies<'a>(
    modules: &Modules<'a>,
    top: &'a Module,
    diodes: &Junctions,
) -> Result<Vec<(Body, Provenance)>, Error> {
    let mut found = Vec::new();
    type Visit<'a> = (Option<&'a str>, usize, HashMap<&'a str, Net<'a>>);
    let mut walk: Walk<'a, &'a str, Visit<'a>> = Walk::new((None, ROOT, HashMap::new()));
    while let Some((name, at, outer)) = walk.visit() {
        let module = match name {
            None => top,
            Some(name) => named(modules, name)?,
        };
        walk.enter(module.name.as_str(), at)
            .map_err(|_| Error::Recursion)?;
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            let path = walk.path(at);
            let what = if path.is_empty() {
                "the block is".to_owned()
            } else {
                format!("{}, a module of", path.join("/"))
            };
            // A module of cards, in the words of the SPICE text that its body was
            // until step 6 of proposals/done/pdk_packages.md, which the reports keep.
            return Err(Error::Bias(format!(
                "{what} SPICE text ({}), whose bodies the check can't see",
                module.name
            )));
        };
        let net =
            |name: &'a str| -> Net<'a> { outer.get(name).copied().unwrap_or((at, name, None)) };
        let path = if netlist.devices.is_empty() {
            Vec::new()
        } else {
            walk.path(at)
        };
        for device in &netlist.devices {
            let item = signoff_items::device(&path, &device.name);
            let (n_well, (owner, net, level1_port)) = match &device.kind {
                Some(device::Kind::Mosfet(m)) => match m.polarity.as_known() {
                    Some(Polarity::NMOS) => (false, net(&m.b)),
                    Some(Polarity::PMOS) => (true, net(&m.b)),
                    _ => return Err(Error::Bias(format!("{item} has no polarity"))),
                },
                Some(device::Kind::PdkResistor(r)) => (false, net(&r.body)),
                Some(device::Kind::PdkDiode(d)) => match diodes.get(&d.cell).copied() {
                    Some(j) if j == Junction::P_IN_NWELL as i32 => (true, net(&d.c)),
                    Some(j) if j == Junction::N_IN_SUBSTRATE as i32 => (false, net(&d.a)),
                    _ => {
                        return Err(Error::Bias(format!(
                            "{item}'s cell, {}, is of no diode class of the PDK",
                            d.cell
                        )));
                    }
                },
                Some(
                    device::Kind::PdkCapacitor(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => continue,
            };
            let owner_path = walk.path(owner);
            let prov = provenance(&path, &item, &device.name, &owner_path, net, level1_port);
            found.push((
                Body {
                    device: item,
                    n_well,
                    net: net.to_owned(),
                    path: owner_path.into_iter().map(str::to_owned).collect(),
                },
                prov,
            ));
        }
        for instance in netlist.instances.iter().rev() {
            let inner = walk.place(at, instance.name.as_str());
            let top_level = at == ROOT && !instance.name.is_empty();
            let joined: HashMap<&'a str, Net<'a>> = instance
                .connections
                .iter()
                .map(|c| {
                    let (owner, on, port) = net(&c.net);
                    let port = if top_level {
                        Some(c.port.as_str())
                    } else {
                        port
                    };
                    (c.port.as_str(), (owner, on, port))
                })
                .collect();
            walk.push((Some(instance.module.as_str()), inner, joined));
        }
    }
    Ok(found)
}

/// The well bias's findings of the second rings of `cells`, the top's and
/// the cells that it places (`second_rings`), whose circuit is `package`:
/// each whose net isn't a net of a port of the role that its taps' region
/// asks for, as a body's (`findings`); none where the PDK doesn't answer
/// the hazard by its rules.
pub fn ring_findings(
    cells: &Cells,
    package: &Package,
    hazard: &WellBias,
) -> Result<Vec<SignoffFinding>, Error> {
    let Some(Answer::Limits(rules)) = &hazard.answer else {
        return Ok(Vec::new());
    };
    let modules = Modules::of(package);
    let top = named(&modules, &package.top)?;
    let roles = roles(top)?;
    let mut found = Vec::new();
    for (ring, prov) in measured_second_rings(cells, |name| modules.get(name))? {
        let (role, wanted) = held_role(&roles, &ring.net, &ring.path, ring.n_well);
        if role == Some(wanted) {
            continue;
        }
        let (kind, rule) = if ring.n_well {
            ("an n-well's", &rules.n_well)
        } else {
            ("the substrate's", &rules.substrate)
        };
        found.push(SignoffFinding {
            hazard: HAZARD.to_owned(),
            item: ring.item.clone(),
            source: hazard.source.clone(),
            // The I/O rules' second ring is a rule's, whatever LU.9's
            // answer says.
            guideline: false,
            context: format!(
                "its taps, {kind}, a second ring around ring {}, on {}; {rule} asks for a \
                 {wanted} port's net, as the I/O latch-up rules ask a second ring's",
                ledare_literals::quoted(&ring.around),
                place(&ring.net, &ring.path, role)
            ),
            nets: vec![signoff_items::device(&ring.path, &ring.net)],
            parts: vec![FindingPart {
                instance: prov.instance,
                local_item: prov.local_item,
                detail: Some(finding_part::Detail::WellBias(Box::new(WellBiasPart {
                    n_well: ring.n_well,
                    second_ring: true,
                    rule: rule.clone(),
                    wanted_role: wanted.to_owned(),
                    actual_role: role.unwrap_or("").to_owned(),
                    port_fed: prov.port_fed,
                    local_net: prov.local_net,
                    around: ring.around,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        });
    }
    Ok(found)
}

/// The second rings of `cells`, the top's and the cells' that it places, at
/// every level, of the modules `modules`, each on its net as the top cell's
/// module connects it; and of the subcells that each cell's drawing
/// flattened, on the cell's nets, each named by its path, `<path>/<ring>`
/// (stick_format.md, "Subcells"), each cell's module found by its name in
/// `modules`, the caller's lookup. They come in well_bias.py's order: a
/// cell's own rings, its subcells', then its instances', depth first.
pub fn second_rings<'a>(
    cells: &'a Cells,
    modules: impl Fn(&str) -> Option<&'a Module>,
) -> Result<Vec<Ring>, Error> {
    Ok(measured_second_rings(cells, modules)?
        .into_iter()
        .map(|(ring, _)| ring)
        .collect())
}

fn measured_second_rings<'a>(
    cells: &'a Cells,
    modules: impl Fn(&str) -> Option<&'a Module>,
) -> Result<Vec<(Ring, Provenance)>, Error> {
    let mut found = Vec::new();
    if cells.is_empty() {
        return Ok(found);
    }
    type Visit<'a> = (usize, usize, HashMap<&'a str, Net<'a>>);
    let mut walk: Walk<'a, usize, Visit<'a>> = Walk::new((0, ROOT, HashMap::new()));
    while let Some((index, at, outer)) = walk.visit() {
        walk.enter(index, at).map_err(|_| Error::Recursion)?;
        let part = &cells[index];
        let net =
            |name: &'a str| -> Net<'a> { outer.get(name).copied().unwrap_or((at, name, None)) };
        let path = if part.guard_rings.is_empty() && part.subcells.is_empty() {
            Vec::new()
        } else {
            walk.path(at)
        };
        let own = part.guard_rings.iter().map(|ring| (String::new(), ring));
        let scoped = part
            .subcells
            .iter()
            .flat_map(|(scope, rings)| rings.iter().map(move |ring| (format!("{scope}/"), ring)));
        for (prefix, ring) in own.chain(scoped) {
            if ring.around.is_empty() {
                continue;
            }
            let (owner, on, level1_port) = net(&ring.net);
            let local_name = format!("{prefix}{}", ring.name);
            let item = signoff_items::device(&path, &local_name);
            let owner_path = walk.path(owner);
            let prov = provenance(&path, &item, &local_name, &owner_path, on, level1_port);
            found.push((
                Ring {
                    item,
                    n_well: ring.well,
                    around: format!("{prefix}{}", ring.around),
                    net: on.to_owned(),
                    path: owner_path.into_iter().map(str::to_owned).collect(),
                },
                prov,
            ));
        }
        let placed: HashMap<&str, &'a Instance> = match modules(&part.name).map(|m| &m.body) {
            Some(Some(module::Body::Netlist(netlist))) => netlist
                .instances
                .iter()
                .map(|i| (i.name.as_str(), i))
                .collect(),
            _ => HashMap::new(),
        };
        for (name, child) in part.instances.iter().rev() {
            let top_level = at == ROOT && !name.is_empty();
            let joined: HashMap<&'a str, Net<'a>> = match placed.get(name.as_str()) {
                Some(instance) => instance
                    .connections
                    .iter()
                    .map(|c| {
                        let (owner, on, port) = net(&c.net);
                        let port = if top_level {
                            Some(c.port.as_str())
                        } else {
                            port
                        };
                        (c.port.as_str(), (owner, on, port))
                    })
                    .collect(),
                None => HashMap::new(),
            };
            let inner = walk.place(at, name.as_str());
            walk.push((*child, inner, joined));
        }
    }
    Ok(found)
}

#[cfg(test)]
#[path = "well_bias_tests.rs"]
mod tests;
