// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! `Facts`: what the checks read of a block in a variant
//! (proposals/done/stick.md, "The functions"), from its circuit, which the
//! build writes from its schematic alone
//! (`name_<pdk>_schematic_circuit.binpb`), the images of its nets under its
//! schematic's pairs, which the same action writes
//! (`name_<pdk>_net_images.binpb`), and its PDK's layers.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use buffa_descriptor::DescriptorPool;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessage, Value as Field};
pub use circuit::intents::PlacedGroup;
use circuit::intents::{placed_groups, resistance_critical};
use circuit_rust_proto::ledare::{
    MatchGroup as MatchGroupProto, Module, Package, device, match_group, module, port,
};
use net_images_rust_proto::ledare::NetImages;

/// What a device of the schematic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKind {
    /// A MOSFET: its terminals `d`, `g`, `s` and `b`.
    Mosfet,
    /// A PDK resistor: `a`, `b` and its `body`.
    Resistor,
    /// A PDK capacitor: `a` and `b`.
    Capacitor,
    /// A PDK diode: `a` and `c`, one of which is its body, in the
    /// substrate or the well, which its row's tap ties ([`Facts::body`]).
    Diode,
    /// An instance of another block, by the names of its ports.
    Instance,
    /// Anything else: an ideal element, which a block's circuit has none of.
    Other,
}

impl DeviceKind {
    /// What a diagnostic calls it.
    pub fn what(self) -> &'static str {
        match self {
            DeviceKind::Mosfet => "a MOSFET",
            DeviceKind::Resistor => "a resistor",
            DeviceKind::Capacitor => "a capacitor",
            DeviceKind::Diode => "a diode",
            DeviceKind::Instance => "an instance of a block",
            DeviceKind::Other => "an ideal element",
        }
    }
}

/// A device of the schematic: its kind, and each terminal's net.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Its kind.
    pub kind: DeviceKind,
    /// Each terminal, by its name (`"d"`, `"a"`, a port's), and its net.
    pub terminals: BTreeMap<String, String>,
}

impl Device {
    /// The net on `terminal`, if it has one.
    pub fn net(&self, terminal: &str) -> Option<&str> {
        self.terminals.get(terminal).map(String::as_str)
    }

    /// The nets of its terminals, each once.
    pub fn nets(&self) -> BTreeSet<&str> {
        self.terminals.values().map(String::as_str).collect()
    }
}

/// A port's role, as the schematic declares it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A signal.
    Signal,
    /// A supply.
    Supply,
    /// A ground.
    Ground,
    /// A bias.
    Bias,
    /// A clock.
    Clock,
    /// None declared.
    Unspecified,
}

/// A port of the schematic.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    /// Its role.
    pub role: Role,
    /// The edge where a parent joins it, `"top"`, `"bottom"`, `"left"` or
    /// `"right"`, if it declares one.
    pub edge: Option<&'static str>,
}

/// One ordered port group of the block's own module, indexed into
/// [`Facts::module`]'s canonical flat `ports`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PortGroupFacts {
    /// The group's name.
    pub name: String,
    /// Indices of its member ports in [`Facts::module`]'s `ports`, in
    /// declaration order.
    pub port_indices: Vec<usize>,
}

/// One resolved member of a direct schematic instance's ordered port group.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePortMember {
    /// Index of this port in the child module's flat `ports`.
    pub port_index: usize,
    /// The child module's port declaration (child-local `name`, `direction`,
    /// `role`, `edge`, `complement`, `group`).
    pub port: circuit_rust_proto::ledare::Port,
    /// The connected parent net, or `None` if deliberately open (`no_connect`).
    pub net: Option<String>,
    /// Selector-ready pin reference, `<instance>.<port>`.
    pub pin: String,
}

/// The resolved port groups of one direct schematic instance.
#[derive(Clone, Debug, PartialEq)]
pub struct InstancePortGroups {
    /// The child module's name.
    pub child_module: String,
    /// Ordered groups declared on the child module, or `None` if the child
    /// module definition was omitted from a synthetic test package.
    pub groups: Option<Vec<(String, Vec<InstancePortMember>)>>,
}

/// A matched group of the schematic, and what of it the statements read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MatchGroup {
    /// Its members, sorted.
    pub members: Vec<String>,
    /// Whether it asks for the same metal over its members' gates
    /// (`EQUAL_METAL_COVERAGE`), which `same_metal` serves.
    pub equal_metal_coverage: bool,
    /// Whether it asks for no unrelated conductors over its members' gates
    /// (`NO_UNRELATED_CONDUCTORS`), which `allow_unrelated_conductors` names.
    pub no_unrelated_conductors: bool,
    /// Whether it asks for a common centroid (`COMMON_CENTROID`), which
    /// keeps its members' centroids together across the rows, as a gap
    /// between them that the lowering derives could move them apart.
    pub common_centroid: bool,
    /// Whether it asks for equal second moments (`EQUAL_SECOND_MOMENTS`),
    /// which keep them together so too.
    pub equal_second_moments: bool,
}

/// The PDK's layers, by Ledare's names (its descriptor's `layout`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PdkLayers {
    /// Every layer, by name: `"diff"`, `"poly"`, `"m1"`, ...
    pub layers: BTreeSet<String>,
    /// The metals that blocks route on, bottom up.
    pub metals: Vec<String>,
    /// Each layer's least width in nm, of the layers that state one.
    pub min_widths: BTreeMap<String, i64>,
    /// Each layer's least space in nm, of the layers that state one: the
    /// PDK's, which a `most_gap`'s check reads as the least that two nets'
    /// columns on the layer stand apart, the drawn space being at least it.
    pub min_spaces: BTreeMap<String, i64>,
    /// The manufacturing grid in nm; 0 where the descriptor states none.
    pub grid: i64,
    /// Of each metal but the top one, the least pad on it of a via from it
    /// up to the metal above, in nm: the cut and the metal's enclosure of
    /// it on two sides, and its end enclosure, or the enclosure where the
    /// descriptor states none, on the other two, as the descriptor's cuts
    /// and rules give them. A terminal holds a parent's via where its metal
    /// holds this pad either way round.
    pub pads: BTreeMap<String, (i64, i64)>,
    /// Of each metal but the top one, the cut of a via from it up to the
    /// metal above: its name, its size and the least space between two of
    /// them, in nm, as the descriptor's `cuts` give them, the space 0 where
    /// it states none; two vias' cuts stand at least the size and a space
    /// that it states apart, centre to centre.
    pub cuts: BTreeMap<String, (String, i64, i64)>,
    /// How far each conductor encloses each cut on every side over a
    /// matched device's cuts, in nm, by the conductor's name and the cut's,
    /// as the descriptor's answer to the matched cuts gives it
    /// (`signoff.matched_cuts`), the largest of its figures for the pair,
    /// as `Tech::matched_enclosure` reads it for the rows and the lowering:
    /// none where the answer gives no figures, as unchecked or by a deck.
    /// The lowering encloses a matched device's first via by it on the
    /// metal that its escape is on ([`PdkLayers::matched_enclosure`]).
    pub matched: BTreeMap<(String, String), i64>,
    /// Of each diode class's cell whose junction the descriptor gives, the
    /// terminal in the substrate or the well, which a row of a diode's tap
    /// ties: "a" of an N+ diode in the substrate, "c" of a P+ one in an
    /// n-well (pdk.proto's `DiodeClass.Junction`).
    pub diode_bodies: BTreeMap<String, String>,
}

impl PdkLayers {
    /// The layers of a PDK's descriptor, `bytes` a binary `ledare.Pdk`
    /// of the descriptors in `pool`, which hold ledare/pdk/pdk.proto's.
    pub fn decode(pool: &Arc<DescriptorPool>, bytes: &[u8]) -> Result<PdkLayers, String> {
        let mut pdk = DynamicMessage::new_by_name(pool.clone(), "ledare.Pdk")
            .ok_or("the descriptor set has no `ledare.Pdk`")?;
        pdk.merge_with_options(bytes, &build_decode::options())
            .map_err(|e| format!("not a PDK's descriptor: {e}"))?;
        let field = |message: &DynamicMessage, name: &str| -> Option<Field> {
            let descriptor = message.message_descriptor().field_by_name(name)?;
            message.field_by_number(descriptor.number()).cloned()
        };
        let Some(Field::Message(layout)) = field(&pdk, "layout") else {
            return Err("the PDK's descriptor has no `layout`".to_string());
        };
        let mut found = PdkLayers::default();
        if let Some(Field::I64(grid)) = field(&pdk, "grid_nm") {
            found.grid = grid;
        }
        if let Some(Field::List(layers)) = field(&layout, "layers") {
            for layer in layers {
                if let Field::Message(layer) = layer
                    && let Some(Field::String(name)) = field(&layer, "name")
                {
                    if let Some(Field::I64(width)) = field(&layer, "min_width_nm")
                        && width > 0
                    {
                        found.min_widths.insert(name.clone(), width);
                    }
                    if let Some(Field::I64(space)) = field(&layer, "min_space_nm")
                        && space > 0
                    {
                        found.min_spaces.insert(name.clone(), space);
                    }
                    found.layers.insert(name);
                }
            }
        }
        if let Some(Field::List(metals)) = field(&layout, "metals") {
            for metal in metals {
                if let Field::String(metal) = metal {
                    found.metals.push(metal);
                }
            }
        }
        if found.metals.is_empty() {
            return Err("the PDK's descriptor names no metals".to_string());
        }
        if let Some(Field::List(classes)) = field(&pdk, "diode_classes") {
            for class in classes {
                let Field::Message(class) = class else {
                    continue;
                };
                let (Some(Field::String(cell)), Some(Field::EnumNumber(junction))) =
                    (field(&class, "cell"), field(&class, "junction"))
                else {
                    continue;
                };
                // N_IN_SUBSTRATE and P_IN_NWELL, by their numbers.
                let body = match junction {
                    1 => "a",
                    2 => "c",
                    _ => continue,
                };
                found.diode_bodies.insert(cell, body.to_string());
            }
        }
        // Each metal's enclosures of each cut, by the rules of a metal over
        // a cut: its sides', and its ends' where stated.
        let mut enclosures: BTreeMap<(String, String), (i64, Option<i64>)> = BTreeMap::new();
        if let Some(Field::List(rules)) = field(&layout, "rules") {
            for rule in rules {
                let Field::Message(rule) = rule else { continue };
                let (Some(Field::String(layer)), Some(Field::String(other))) =
                    (field(&rule, "layer"), field(&rule, "other"))
                else {
                    continue;
                };
                let Some(Field::I64(enclosure)) = field(&rule, "enclosure_nm") else {
                    continue;
                };
                let end = match field(&rule, "end_enclosure_nm") {
                    Some(Field::I64(end)) => Some(end),
                    _ => None,
                };
                enclosures.insert((layer, other), (enclosure, end));
            }
        }
        if let Some(Field::List(cuts)) = field(&layout, "cuts") {
            for cut in cuts {
                let Field::Message(cut) = cut else { continue };
                let (Some(Field::String(name)), Some(Field::String(above)), Some(Field::I64(size))) = (
                    field(&cut, "name"),
                    field(&cut, "above"),
                    field(&cut, "size_nm"),
                ) else {
                    continue;
                };
                let below: Vec<String> = match field(&cut, "below") {
                    Some(Field::List(below)) => below
                        .into_iter()
                        .filter_map(|b| match b {
                            Field::String(b) => Some(b),
                            _ => None,
                        })
                        .collect(),
                    _ => Vec::new(),
                };
                for pair in found.metals.windows(2) {
                    let (metal, up) = (&pair[0], &pair[1]);
                    if *up != above || !below.contains(metal) {
                        continue;
                    }
                    let (side, end) = enclosures
                        .get(&(metal.clone(), name.clone()))
                        .copied()
                        .unwrap_or((0, None));
                    let end = end.unwrap_or(side);
                    found
                        .pads
                        .insert(metal.clone(), (size + 2 * side, size + 2 * end));
                    // The cut's name and size whatever its space, which a
                    // matched device's pad is reckoned from; its space 0
                    // where the descriptor states none.
                    let space = match field(&cut, "space_nm") {
                        Some(Field::I64(space)) if space > 0 => space,
                        _ => 0,
                    };
                    found
                        .cuts
                        .insert(metal.clone(), (name.clone(), size, space));
                }
            }
        }
        // The figures of a matched device's cuts, where the descriptor
        // answers the hazard by them.
        if let Some(Field::Message(signoff)) = field(&pdk, "signoff")
            && let Some(Field::Message(answer)) = field(&signoff, "matched_cuts")
            && let Some(Field::Message(limits)) = field(&answer, "limits")
            && let Some(Field::List(enclosures)) = field(&limits, "enclosures")
        {
            for enclosure in enclosures {
                let Field::Message(enclosure) = enclosure else {
                    continue;
                };
                let (Some(Field::String(cut)), Some(Field::String(layer))) =
                    (field(&enclosure, "cut"), field(&enclosure, "layer"))
                else {
                    continue;
                };
                let figure = match field(&enclosure, "enclosure_nm") {
                    Some(Field::I64(figure)) => figure,
                    _ => 0,
                };
                let at = found.matched.entry((layer, cut)).or_insert(figure);
                *at = (*at).max(figure);
            }
        }
        Ok(found)
    }

    /// How far `layer` encloses `cut` on every side over a matched
    /// device's cuts, in nm, as `Tech::matched_enclosure` gives it: 0 where
    /// the descriptor gives no figure for the two.
    pub fn matched_enclosure(&self, layer: &str, cut: &str) -> i64 {
        self.matched
            .get(&(layer.to_string(), cut.to_string()))
            .copied()
            .unwrap_or(0)
    }
}

/// What the checks read of a block in a variant: of its circuit, its
/// module, devices, ports and matched groups, and the groups of the blocks
/// that it places; the images of its nets under its
/// schematic's pairs; and its PDK's layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// The block's module, the circuit's top: its nets, which every net
    /// that a diagram names is one of, and its name, by which a net that
    /// it hasn't is refused in the drawing's words
    /// (`statements::net_problem`, [`Facts::net_problem`]).
    pub module: Module,
    /// Its devices and instances, by name.
    pub devices: BTreeMap<String, Device>,
    /// Its ports, by name.
    pub ports: BTreeMap<String, Port>,
    /// Its declared ordered port groups, derived from [`Facts::module`]'s flat
    /// canonical `ports` order.
    pub port_groups: Vec<PortGroupFacts>,
    /// Resolved port groups for each direct schematic instance of
    /// [`Facts::module`], keyed by instance name.
    pub instance_port_groups: BTreeMap<String, InstancePortGroups>,
    /// Its matched groups.
    pub groups: Vec<MatchGroup>,
    /// The nets that it states resistance-critical
    /// (`circuit::intents::resistance_critical`; intents.md,
    /// "Resistance-critical nets"), whose sources' and drains' contacts the
    /// expansion joins on no via by a reach (decisions/routing.md, "Two
    /// rows' contacts, or two rows' gate straps, that face each other on one
    /// wire share one via, ...").
    pub resistance_critical: BTreeSet<String>,
    /// The matched groups of the blocks that it places, at any depth, that
    /// a parent's lowering holds, each named by its members' paths ("XC/M1"),
    /// which a statement of the same metal or a waiver may name
    /// (`circuit::intents::placed_groups`, the groups that the rows of cells
    /// record).
    pub placed: Vec<PlacedGroup>,
    /// Its pairs of devices or instances, symmetric (`SymmetryPair`) and
    /// mirrored (`MirroredPair`), each as declared.
    pub pairs: Vec<(String, String)>,
    /// Each net whose image under the schematic's pairs is another net.
    pub images: BTreeMap<String, String>,
    /// The PDK's layers.
    pub pdk: PdkLayers,
    /// Whether these are a subcell's facts, a cut of the block's circuit
    /// ([`Facts::of_part`]), whose `same_metal` may name part of a matched
    /// group that other diagrams draw too, at coverage "none".
    pub cut: bool,
    /// Of each diode whose class's junction the PDK's descriptor gives, by
    /// its name, its terminal in the substrate or the well, its body: "a"
    /// of an N+ diode, "c" of a P+ one ([`PdkLayers::diode_bodies`]).
    pub diode_bodies: BTreeMap<String, String>,
    /// What the centroid guard counts of each MOSFET and each MIM capacitor
    /// whole, by its name: a MOSFET's fingers, fingers times multiplier,
    /// and a capacitor's units, its multiplier, as the procedural host's
    /// guard counts them (layout/procedural/centroids.rs).
    pub units: BTreeMap<String, i64>,
    /// Of each device that `units` counts, by its name, its cell and one
    /// unit's width and length, which with its count tell the centroid
    /// guard two members of one size (expansion/symmetry.rs,
    /// `check_centroids`).
    pub unit_sizes: BTreeMap<String, UnitSize>,
    /// Of each PDK capacitor, by its name, what the rules of a call tree
    /// read of it, its multiplier and whether it is square: a capacitor
    /// that rows of capacitor units draw may stand in part in several
    /// diagrams, each some of its units, which the call tree holds to its
    /// multiplier and to one turn where it isn't square (the crate `cuts`'
    /// `Tree::capacitors`).
    pub capacitors: BTreeMap<String, cuts::Capacitor>,
    /// Whether the block's own layout must pin or pass through every port of
    /// `ports`: true for every block's build and check (`Facts::new`,
    /// `Facts::decode`), and false only for partial-layout unit fixtures
    /// checked against a shared circuit ([`Facts::without_port_pin_check`]).
    /// Ignored for a subcell (`cut`), whose cut ports are checked by the
    /// call tree (`parts::check_tree`).
    pub check_ports_pinned: bool,
}

/// One unit of a MOSFET or a PDK capacitor: its cell, and a finger's width
/// and its length, or a capacitor's width and length, nm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnitSize {
    /// Its cell.
    pub cell: String,
    /// A finger's width, or a capacitor's width.
    pub width: i64,
    /// Its length.
    pub length: i64,
}

impl Facts {
    /// The facts of `circuit`'s top module, the block's, with the images of
    /// its nets and the PDK's layers.
    pub fn new(circuit: &Package, images: &NetImages, pdk: PdkLayers) -> Result<Facts, String> {
        let module = circuit
            .modules
            .iter()
            .find(|module| module.name == circuit.top)
            .ok_or_else(|| format!("the circuit has no module {:?}, its top", circuit.top))?;
        let Some(module::Body::Netlist(netlist)) = &module.body else {
            return Err(format!(
                "the circuit's module {} has no netlist",
                module.name
            ));
        };
        let mut devices = BTreeMap::new();
        let mut diode_bodies = BTreeMap::new();
        let mut units = BTreeMap::new();
        let mut unit_sizes = BTreeMap::new();
        let mut capacitors = BTreeMap::new();
        for device in &netlist.devices {
            match &device.kind {
                Some(device::Kind::Mosfet(m)) => {
                    units.insert(
                        device.name.clone(),
                        i64::from(m.fingers) * i64::from(m.multiplier),
                    );
                    unit_sizes.insert(
                        device.name.clone(),
                        UnitSize {
                            cell: m.cell.clone(),
                            width: m.finger_width_nm,
                            length: m.length_nm,
                        },
                    );
                }
                Some(device::Kind::PdkCapacitor(c)) => {
                    units.insert(device.name.clone(), i64::from(c.multiplier));
                    unit_sizes.insert(
                        device.name.clone(),
                        UnitSize {
                            cell: c.cell.clone(),
                            width: c.width_nm,
                            length: c.length_nm,
                        },
                    );
                    capacitors.insert(
                        device.name.clone(),
                        cuts::Capacitor {
                            multiplier: i64::from(c.multiplier),
                            square: c.width_nm == c.length_nm,
                        },
                    );
                }
                Some(
                    device::Kind::PdkResistor(_)
                    | device::Kind::PdkDiode(_)
                    | device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => {}
            }
            let terminals = |pairs: &[(&str, &String)]| -> BTreeMap<String, String> {
                pairs
                    .iter()
                    .map(|(terminal, net)| (terminal.to_string(), (*net).clone()))
                    .collect()
            };
            let (kind, terminals) = match &device.kind {
                Some(device::Kind::Mosfet(m)) => (
                    DeviceKind::Mosfet,
                    terminals(&[("d", &m.d), ("g", &m.g), ("s", &m.s), ("b", &m.b)]),
                ),
                Some(device::Kind::PdkResistor(r)) => (
                    DeviceKind::Resistor,
                    terminals(&[("a", &r.a), ("b", &r.b), ("body", &r.body)]),
                ),
                Some(device::Kind::PdkCapacitor(c)) => (
                    DeviceKind::Capacitor,
                    terminals(&[("a", &c.a), ("b", &c.b)]),
                ),
                Some(device::Kind::PdkDiode(d)) => {
                    if let Some(body) = pdk.diode_bodies.get(&d.cell) {
                        diode_bodies.insert(device.name.clone(), body.clone());
                    }
                    (DeviceKind::Diode, terminals(&[("a", &d.a), ("c", &d.c)]))
                }
                Some(
                    device::Kind::IdealResistor(_)
                    | device::Kind::IdealCapacitor(_)
                    | device::Kind::IdealInductor(_)
                    | device::Kind::VoltageSource(_)
                    | device::Kind::CurrentSource(_)
                    | device::Kind::Vcvs(_)
                    | device::Kind::Vccs(_)
                    | device::Kind::Switch(_),
                )
                | None => (DeviceKind::Other, BTreeMap::new()),
            };
            devices.insert(device.name.clone(), Device { kind, terminals });
        }
        let mut instance_port_groups = BTreeMap::new();
        for instance in &netlist.instances {
            let terminals = instance
                .connections
                .iter()
                .map(|c| (c.port.clone(), c.net.clone()))
                .collect();
            devices.insert(
                instance.name.clone(),
                Device {
                    kind: DeviceKind::Instance,
                    terminals,
                },
            );
            let resolved =
                match circuit::port_groups::instance_port_groups(circuit, module, &instance.name) {
                    Ok(groups) => {
                        let child = circuit
                            .modules
                            .iter()
                            .find(|m| m.name == instance.module)
                            .expect("child module resolved by instance_port_groups");
                        let port_indices: BTreeMap<&str, usize> = child
                            .ports
                            .iter()
                            .enumerate()
                            .map(|(index, port)| (port.name.as_str(), index))
                            .collect();
                        let entries = groups
                            .into_iter()
                            .map(|(group_name, members)| {
                                let members = members
                                    .into_iter()
                                    .map(|m| InstancePortMember {
                                        port_index: *port_indices
                                            .get(m.port.name.as_str())
                                            .expect("group member exists in child ports"),
                                        port: m.port.clone(),
                                        net: m.net.map(str::to_string),
                                        pin: m.pin,
                                    })
                                    .collect();
                                (group_name.to_string(), members)
                            })
                            .collect();
                        Some(entries)
                    }
                    Err(circuit::port_groups::InstanceGroupError::MissingChildModule {
                        ..
                    }) => None,
                    Err(error) => return Err(error.to_string()),
                };
            instance_port_groups.insert(
                instance.name.clone(),
                InstancePortGroups {
                    child_module: instance.module.clone(),
                    groups: resolved,
                },
            );
        }
        let module_port_indices: BTreeMap<&str, usize> = module
            .ports
            .iter()
            .enumerate()
            .map(|(index, port)| (port.name.as_str(), index))
            .collect();
        let port_groups = circuit::port_groups::of_ports(&module.ports)
            .into_iter()
            .map(|group| PortGroupFacts {
                name: group.name.to_string(),
                port_indices: group
                    .ports
                    .iter()
                    .map(|p| {
                        *module_port_indices
                            .get(p.name.as_str())
                            .expect("group member exists in module ports")
                    })
                    .collect(),
            })
            .collect();
        let ports = module
            .ports
            .iter()
            .map(|p| {
                let role = match p.role.as_known() {
                    Some(port::Role::SIGNAL) => Role::Signal,
                    Some(port::Role::SUPPLY) => Role::Supply,
                    Some(port::Role::GROUND) => Role::Ground,
                    Some(port::Role::BIAS) => Role::Bias,
                    Some(port::Role::CLOCK) => Role::Clock,
                    _ => Role::Unspecified,
                };
                let edge = match p.edge.as_known() {
                    Some(port::Edge::TOP) => Some("top"),
                    Some(port::Edge::BOTTOM) => Some("bottom"),
                    Some(port::Edge::LEFT) => Some("left"),
                    Some(port::Edge::RIGHT) => Some("right"),
                    _ => None,
                };
                (p.name.clone(), Port { role, edge })
            })
            .collect();
        use circuit_rust_proto::ledare::intent::Kind;
        let groups = netlist
            .intents
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(Kind::Match(group)) => Some(match_group(group)),
                _ => None,
            })
            .collect();
        let pairs = netlist
            .intents
            .iter()
            .filter_map(|intent| match &intent.kind {
                Some(Kind::Symmetry(pair)) => Some((pair.a.clone(), pair.b.clone())),
                Some(Kind::Mirrored(pair)) => Some((pair.a.clone(), pair.b.clone())),
                _ => None,
            })
            .collect();
        Ok(Facts {
            module: module.clone(),
            devices,
            ports,
            port_groups,
            instance_port_groups,
            groups,
            resistance_critical: resistance_critical(module)
                .into_iter()
                .map(str::to_string)
                .collect(),
            placed: placed_groups(circuit, module),
            pairs,
            images: images
                .images
                .iter()
                .map(|i| (i.net.clone(), i.image.clone()))
                .collect(),
            pdk,
            cut: false,
            diode_bodies,
            units,
            unit_sizes,
            capacitors,
            check_ports_pinned: true,
        })
    }

    /// The facts of a circuit and its nets' images in binary, as the build
    /// writes them, and the PDK's layers.
    pub fn decode(circuit: &[u8], images: &[u8], pdk: PdkLayers) -> Result<Facts, String> {
        let circuit = build_decode::decode::<Package>(circuit)
            .map_err(|e| format!("not a binary Package: {e}"))?;
        let images = build_decode::decode::<NetImages>(images)
            .map_err(|e| format!("not a binary NetImages: {e}"))?;
        Facts::new(&circuit, &images, pdk)
    }

    /// The facts that a subcell's layout is checked against: the block's,
    /// but for its ports, which are `ports`, the nets that cross its part's
    /// cut ([`crate::parts`]): each with the role of the block's port of
    /// that net where it is one, else none, and no edge, as the edge where
    /// a parent joins a port is the block's, which a subcell's pin needn't
    /// reach (stick_format.md, "Subcells"); and a cut's (`cut`).
    pub fn of_part(&self, ports: &[String]) -> Facts {
        let ports = ports
            .iter()
            .map(|net| {
                let role = self.ports.get(net).map_or(Role::Unspecified, |p| p.role);
                (net.clone(), Port { role, edge: None })
            })
            .collect();
        Facts {
            ports,
            cut: true,
            ..self.clone()
        }
    }

    /// These facts without the block-level check that every port of `ports`
    /// has a pin: for partial-layout unit fixtures checked against a shared
    /// circuit.
    pub fn without_port_pin_check(&self) -> Facts {
        Facts {
            check_ports_pinned: false,
            ..self.clone()
        }
    }

    /// The terminal of device `name` that is its body, which its row's tap
    /// ties and which is no contact of its row: a resistor's `body`, and a
    /// diode's terminal in the substrate or the well, by its class's
    /// junction; None of any other device, and of a diode of a class whose
    /// junction the PDK's descriptor doesn't give.
    pub fn body(&self, name: &str) -> Option<&str> {
        match self.devices.get(name)?.kind {
            DeviceKind::Resistor => Some("body"),
            DeviceKind::Diode => self.diode_bodies.get(name).map(String::as_str),
            DeviceKind::Mosfet
            | DeviceKind::Capacitor
            | DeviceKind::Instance
            | DeviceKind::Other => None,
        }
    }

    /// Why a diagram can't name `net`: a net that the block's module
    /// hasn't, in the words in which the drawing refuses a shape on it and
    /// the rows' placement a tap row, "blk has no net 'zz'"
    /// (`statements::net_problem`), so that one fault has one wording at
    /// whichever step finds it first (decisions/routing.md, "A net that the
    /// schematic hasn't is refused in one wording, ..."); None for one of
    /// its nets.
    pub fn net_problem(&self, net: &str) -> Option<String> {
        statements::net_problem(&self.module, &self.module.name, net)
    }

    /// The image of `net` under the schematic's pairs: itself where it has
    /// no other.
    pub fn image<'a>(&'a self, net: &'a str) -> &'a str {
        self.images.get(net).map_or(net, String::as_str)
    }

    /// Whether `port` is a supply or a ground port of the schematic.
    pub fn is_power(&self, port: &str) -> bool {
        self.ports
            .get(port)
            .is_some_and(|p| matches!(p.role, Role::Supply | Role::Ground))
    }

    /// The module's declared port group `name`, in canonical flat order.
    pub fn port_group(
        &self,
        name: &str,
    ) -> Result<Vec<&circuit_rust_proto::ledare::Port>, circuit::port_groups::MissingGroup> {
        if let Some(found) = self.port_groups.iter().find(|g| g.name == name) {
            return Ok(found
                .port_indices
                .iter()
                .map(|&idx| &self.module.ports[idx])
                .collect());
        }
        Err(circuit::port_groups::MissingGroup {
            name: name.to_string(),
            available: self.port_groups.iter().map(|g| g.name.clone()).collect(),
        })
    }

    /// Direct schematic instance `instance`'s ordered port group `group`, using
    /// the same resolution and error wording as `circuit::port_groups`.
    pub fn instance_port_group(
        &self,
        instance: &str,
        group: &str,
    ) -> Result<&[InstancePortMember], circuit::port_groups::InstanceGroupError> {
        let Some(inst) = self.instance_port_groups.get(instance) else {
            let available = match &self.module.body {
                Some(module::Body::Netlist(netlist)) => {
                    netlist.instances.iter().map(|i| i.name.clone()).collect()
                }
                _ => self.instance_port_groups.keys().cloned().collect(),
            };
            return Err(circuit::port_groups::InstanceGroupError::MissingInstance {
                module: self.module.name.clone(),
                instance: instance.to_string(),
                available,
            });
        };
        let Some(groups) = &inst.groups else {
            return Err(
                circuit::port_groups::InstanceGroupError::MissingChildModule {
                    instance: instance.to_string(),
                    module: inst.child_module.clone(),
                },
            );
        };
        if let Some((_, members)) = groups.iter().find(|(name, _)| name == group) {
            return Ok(members.as_slice());
        }
        Err(circuit::port_groups::InstanceGroupError::MissingGroup {
            instance: instance.to_string(),
            child_module: inst.child_module.clone(),
            group: circuit::port_groups::MissingGroup {
                name: group.to_string(),
                available: groups.iter().map(|(name, _)| name.clone()).collect(),
            },
        })
    }
}

fn match_group(group: &MatchGroupProto) -> MatchGroup {
    let asks = |geometry: match_group::Geometry| {
        group
            .geometry
            .iter()
            .any(|g| g.as_known() == Some(geometry))
    };
    let mut members = group.members.clone();
    members.sort();
    MatchGroup {
        members,
        equal_metal_coverage: asks(match_group::Geometry::EQUAL_METAL_COVERAGE),
        no_unrelated_conductors: asks(match_group::Geometry::NO_UNRELATED_CONDUCTORS),
        common_centroid: asks(match_group::Geometry::COMMON_CENTROID),
        equal_second_moments: asks(match_group::Geometry::EQUAL_SECOND_MOMENTS),
    }
}
