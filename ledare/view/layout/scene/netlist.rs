// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Phase 1 (nets), Phase 2 (devices & schematic intents), and net/device
//! description helpers shared by both [`super::build`] and
//! [`super::build_mask_scene`].

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::Geometry;
use circuit_rust_proto::ledare::{Device, Module, Polarity, device, intent, module, port};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing::{Graph, node};
use placed_rust_proto::ledare::rows::Rows;

use super::SceneInput;
use super::statements::dedup_preserve;
use super::transistors::collect_row_devices;
use super::types::{DeviceItem, NetItem, PortGroupItem, PortItem, PortPinRect};

pub(super) struct NetlistData {
    pub(super) net_index: BTreeMap<String, usize>,
    pub(super) nets: Vec<NetItem>,
    pub(super) devices: Vec<DeviceItem>,
    pub(super) device_index: BTreeMap<String, usize>,
    pub(super) row_devices: BTreeMap<String, Vec<String>>,
    pub(super) nwell_rects_p: Vec<[f64; 4]>,
}

pub(super) fn collect(ctx: &SceneInput<'_>) -> NetlistData {
    let inputs = ctx.inputs;
    let rows_prop = ctx.rows_prop;
    let logical = &ctx.logical;
    let top_module = ctx.top_module;
    let top_geom = ctx.top_geom;
    // -------------------------------------------------------------------------
    // 1. Collect Nets (from schematic module + rows + logical columns/tracks)
    // -------------------------------------------------------------------------
    let mut net_names: BTreeSet<String> = BTreeSet::new();
    let mut port_meta: BTreeMap<String, (String, String, String)> = BTreeMap::new();
    if let Some(mod_) = top_module {
        for p in &mod_.ports {
            net_names.insert(p.name.clone());
            let role = match p.role.as_known() {
                Some(port::Role::SUPPLY) => "PWR",
                Some(port::Role::GROUND) => "GND",
                Some(port::Role::BIAS) => "BIAS",
                Some(port::Role::CLOCK) => "CLK",
                _ => "SIG",
            };
            let dir = match p.direction.as_known() {
                Some(port::Direction::INPUT) => "IN",
                Some(port::Direction::OUTPUT) => "OUT",
                Some(port::Direction::INOUT) => "IO",
                _ => "",
            };
            let edge = match p.edge.as_known() {
                Some(port::Edge::TOP) => "top",
                Some(port::Edge::BOTTOM) => "bottom",
                Some(port::Edge::LEFT) => "left",
                Some(port::Edge::RIGHT) => "right",
                _ => "",
            };
            port_meta.insert(
                p.name.clone(),
                (role.to_owned(), dir.to_owned(), edge.to_owned()),
            );
        }
        if let Some(module::Body::Netlist(nl)) = &mod_.body {
            for net in &nl.nets {
                net_names.insert(net.clone());
            }
        }
    }
    for c in logical.columns.values() {
        if !c.net.is_empty() {
            net_names.insert(c.net.clone());
        }
    }
    for tr in logical.tracks.values() {
        for n in &tr.nets {
            if !n.is_empty() {
                net_names.insert(n.clone());
            }
        }
    }
    for s in &rows_prop.shapes {
        if !s.net.is_empty() {
            net_names.insert(s.net.clone());
        }
    }

    let mut ordered_nets: Vec<String> = net_names.into_iter().collect();
    ordered_nets.sort_by_key(|name| {
        let rank = match port_meta.get(name).map(|(r, _, _)| r.as_str()) {
            Some("PWR") => 0,
            Some("GND") => 1,
            Some("SIG") => 2,
            Some("CLK") => 3,
            Some("BIAS") => 4,
            _ => 5,
        };
        (rank, name.clone())
    });
    let net_index: BTreeMap<String, usize> = ordered_nets
        .iter()
        .enumerate()
        .map(|(i, n)| (n.clone(), i))
        .collect();

    let mut nets: Vec<NetItem> = ordered_nets
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (role, direction, edge) = port_meta
                .get(name)
                .cloned()
                .unwrap_or_else(|| ("INT".to_owned(), String::new(), String::new()));
            NetItem {
                name: name.clone(),
                role,
                direction,
                edge,
                color: net_accent_color(i, name),
                mate: String::new(),
                rules: Vec::new(),
                devices: Vec::new(),
            }
        })
        .collect();

    // -------------------------------------------------------------------------
    // 2. Collect Schematic Devices & Intents (for the Devices tab)
    // -------------------------------------------------------------------------
    let mut devices: Vec<DeviceItem> = Vec::new();
    let mut device_index: BTreeMap<String, usize> = BTreeMap::new();
    let mut matched_devices: BTreeSet<String> = BTreeSet::new();
    let mut dev_mate: BTreeMap<String, String> = BTreeMap::new();

    if let Some(mod_) = top_module
        && let Some(module::Body::Netlist(nl)) = &mod_.body
    {
        for it in &nl.intents {
            match &it.kind {
                Some(intent::Kind::Match(mg)) => {
                    for m in &mg.members {
                        matched_devices.insert(m.clone());
                    }
                }
                Some(intent::Kind::Symmetry(sp)) => {
                    dev_mate.insert(sp.a.clone(), sp.b.clone());
                    dev_mate.insert(sp.b.clone(), sp.a.clone());
                }
                Some(intent::Kind::Mirrored(mp)) => {
                    dev_mate.insert(mp.a.clone(), mp.b.clone());
                    dev_mate.insert(mp.b.clone(), mp.a.clone());
                }
                _ => {}
            }
        }
        for dev in &nl.devices {
            let (kind, summary, dev_nets, detail) = describe_device(dev);
            let idx = devices.len();
            for n in &dev_nets {
                if let Some(&ni) = net_index.get(n)
                    && !nets[ni].devices.contains(&dev.name)
                {
                    nets[ni].devices.push(dev.name.clone());
                }
            }
            device_index.insert(dev.name.clone(), idx);
            devices.push(DeviceItem {
                name: dev.name.clone(),
                kind,
                summary,
                row: String::new(),
                nets: dev_nets,
                mate: dev_mate.get(&dev.name).cloned().unwrap_or_default(),
                matched: matched_devices.contains(&dev.name),
                l_box: [0.0; 4],
                p_box: [0.0; 4],
                detail,
            });
        }
        for inst in &nl.instances {
            let idx = devices.len();
            let inst_nets: Vec<String> = inst
                .connections
                .iter()
                .map(|c| c.net.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            for n in &inst_nets {
                if let Some(&ni) = net_index.get(n)
                    && !nets[ni].devices.contains(&inst.name)
                {
                    nets[ni].devices.push(inst.name.clone());
                }
            }
            device_index.insert(inst.name.clone(), idx);
            devices.push(DeviceItem {
                name: inst.name.clone(),
                kind: "CELL".to_owned(),
                summary: inst.module.clone(),
                row: String::new(),
                nets: inst_nets,
                mate: dev_mate.get(&inst.name).cloned().unwrap_or_default(),
                matched: matched_devices.contains(&inst.name),
                l_box: [0.0; 4],
                p_box: [0.0; 4],
                detail: format!(
                    "Child block instance {} ({}) with {} port connections.",
                    inst.name,
                    inst.module,
                    inst.connections.len()
                ),
            });
        }
    }

    let row_devices = collect_row_devices(inputs.declarations, top_geom, rows_prop);
    for (rname, devs) in &row_devices {
        for d in devs {
            if let Some(&di) = device_index.get(d) {
                if devices[di].row.is_empty() {
                    devices[di].row = rname.clone();
                } else if !devices[di].row.split(", ").any(|x| x == rname) {
                    devices[di].row.push_str(", ");
                    devices[di].row.push_str(rname);
                }
            }
        }
    }

    // Detect nwell overlap per row so even blocks without `--circuit` get [P]/[N] badges.
    let nwell_rects_p: Vec<[f64; 4]> = rows_prop
        .shapes
        .iter()
        .filter(|s| s.layer == "nwell")
        .filter_map(|s| s.rect.as_option())
        .map(|r| [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64])
        .collect();

    NetlistData {
        net_index,
        nets,
        devices,
        device_index,
        row_devices,
        nwell_rects_p,
    }
}

pub(super) fn describe_device(dev: &Device) -> (String, String, Vec<String>, String) {
    match &dev.kind {
        Some(device::Kind::Mosfet(m)) => {
            let pol = match m.polarity.as_known() {
                Some(Polarity::NMOS) => "NMOS",
                Some(Polarity::PMOS) => "PMOS",
                _ => "MOS",
            };
            let w_um = m.finger_width_nm as f64 * 1e-3;
            let l_um = m.length_nm as f64 * 1e-3;
            let nf = m.fingers.max(1);
            let mult = m.multiplier.max(1);
            let summary = if mult > 1 {
                format!("W={w_um:.2} L={l_um:.2} nf={nf} m={mult}")
            } else {
                format!("W={w_um:.2} L={l_um:.2} nf={nf}")
            };
            let mut nets = vec![m.d.clone(), m.g.clone(), m.s.clone(), m.b.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "{pol} {} ({}, {summary}) — D={}, G={}, S={}, B={}.",
                dev.name, m.device_class, m.d, m.g, m.s, m.b
            );
            (pol.to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkCapacitor(c)) => {
            let summary = format!(
                "{:.2}×{:.2} µm (m={})",
                c.width_nm as f64 * 1e-3,
                c.length_nm as f64 * 1e-3,
                c.multiplier.max(1)
            );
            let mut nets = vec![c.a.clone(), c.b.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Capacitor {} ({}, {summary}) — a={}, b={}.",
                dev.name, c.device_class, c.a, c.b
            );
            ("CAP".to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkResistor(r)) => {
            let summary = format!(
                "{:.2}×{:.2} µm (m={})",
                r.width_nm as f64 * 1e-3,
                r.length_nm as f64 * 1e-3,
                r.multiplier.max(1)
            );
            let mut nets = vec![r.a.clone(), r.b.clone(), r.body.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Resistor {} ({}, {summary}) — a={}, b={}, body={}.",
                dev.name, r.device_class, r.a, r.b, r.body
            );
            ("RES".to_owned(), summary, nets, detail)
        }
        Some(device::Kind::PdkDiode(d)) => {
            let summary = format!(
                "{:.2}×{:.2} µm",
                d.width_nm as f64 * 1e-3,
                d.length_nm as f64 * 1e-3
            );
            let mut nets = vec![d.a.clone(), d.c.clone()];
            dedup_preserve(&mut nets);
            let detail = format!(
                "Diode {} ({}, {summary}) — anode={}, cathode={}.",
                dev.name, d.device_class, d.a, d.c
            );
            ("DIODE".to_owned(), summary, nets, detail)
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
        | None => (
            "DEV".to_owned(),
            String::new(),
            Vec::new(),
            format!("Device {}.", dev.name),
        ),
    }
}

pub(super) fn infer_node_nets(
    expanded: &Expanded,
    graph: &Graph,
    rows: &Rows,
) -> BTreeMap<String, String> {
    let mut map: BTreeMap<String, String> = BTreeMap::new();
    let pin_net: BTreeMap<&str, &str> = rows
        .pins
        .iter()
        .filter_map(|p| Some((p.name.as_str(), p.shape.as_option()?.net.as_str())))
        .collect();
    for n in &graph.nodes {
        if let Some(node::Kind::Pin(p)) = &n.kind
            && let Some(&net) = pin_net.get(p.source.as_str())
        {
            map.insert(p.name.clone(), net.to_owned());
        }
    }
    for exp in &graph.exports {
        if let Some(seg) = graph.segments.iter().find(|s| s.name == exp.segment) {
            map.entry(seg.start.clone())
                .or_insert_with(|| exp.net.clone());
            map.entry(seg.end.clone())
                .or_insert_with(|| exp.net.clone());
        }
    }
    for frame in &expanded.frames {
        for tr in &frame.tracks {
            for wire in &tr.wires {
                for stop in &wire.stops {
                    if !wire.net.is_empty() {
                        map.entry(stop.clone()).or_insert_with(|| wire.net.clone());
                    }
                }
            }
        }
        for col in &frame.columns {
            for n in &col.nodes {
                if !col.net.is_empty() {
                    map.entry(n.clone()).or_insert_with(|| col.net.clone());
                }
            }
        }
    }
    for _ in 0..12 {
        let mut changed = false;
        for seg in &graph.segments {
            if let Some(net) = map.get(&seg.start).cloned() {
                if !map.contains_key(&seg.end) {
                    map.insert(seg.end.clone(), net);
                    changed = true;
                }
            } else if let Some(net) = map.get(&seg.end).cloned() {
                map.insert(seg.start.clone(), net);
                changed = true;
            }
        }
        for n in &graph.nodes {
            if let Some(node::Kind::Via(v)) = &n.kind {
                let target =
                    v.at.as_deref()
                        .or_else(|| v.on.as_option().map(|o| o.first.as_str()));
                if let Some(t) = target {
                    if let Some(net) = map.get(t).cloned()
                        && !map.contains_key(&v.name)
                    {
                        map.insert(v.name.clone(), net);
                        changed = true;
                    } else if let Some(net) = map.get(&v.name).cloned()
                        && !map.contains_key(t)
                    {
                        map.insert(t.to_owned(), net);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    map
}

/// Collects declared ports and ordered port groups from `top_module` in
/// schematic declaration order, pairing each port with its net index and all
/// matching pin shapes from `top_geom.pins` (preserving split pins).
///
/// Returns empty vectors when `top_module` is `None` (geometry-only views such
/// as bare `gds_view`), so the **Ports** tab stays hidden when no circuit data
/// was supplied.
pub(super) fn collect_ports(
    top_module: Option<&Module>,
    top_geom: Option<&Geometry>,
    net_index: &BTreeMap<String, usize>,
) -> (Vec<PortItem>, Vec<PortGroupItem>) {
    let Some(mod_) = top_module else {
        return (Vec::new(), Vec::new());
    };
    let mut pins_by_net: BTreeMap<&str, Vec<PortPinRect>> = BTreeMap::new();
    if let Some(geom) = top_geom {
        for pin in &geom.pins {
            if let Some(r) = pin.rect.as_option() {
                pins_by_net
                    .entry(pin.net.as_str())
                    .or_default()
                    .push(PortPinRect {
                        layer: pin.layer.clone(),
                        rect: [r.x0 as f64, r.y0 as f64, r.x1 as f64, r.y1 as f64],
                    });
            }
        }
    }
    let mut ports = Vec::with_capacity(mod_.ports.len());
    let mut port_groups: Vec<PortGroupItem> = Vec::new();
    for p in &mod_.ports {
        let role = match p.role.as_known() {
            Some(port::Role::SUPPLY) => "PWR",
            Some(port::Role::GROUND) => "GND",
            Some(port::Role::BIAS) => "BIAS",
            Some(port::Role::CLOCK) => "CLK",
            _ => "SIG",
        };
        let direction = match p.direction.as_known() {
            Some(port::Direction::INPUT) => "IN",
            Some(port::Direction::OUTPUT) => "OUT",
            Some(port::Direction::INOUT) => "IO",
            _ => "",
        };
        let edge = match p.edge.as_known() {
            Some(port::Edge::TOP) => "top",
            Some(port::Edge::BOTTOM) => "bottom",
            Some(port::Edge::LEFT) => "left",
            Some(port::Edge::RIGHT) => "right",
            _ => "",
        };
        let port_idx = ports.len();
        ports.push(PortItem {
            name: p.name.clone(),
            role: role.to_owned(),
            direction: direction.to_owned(),
            edge: edge.to_owned(),
            group: p.group.clone(),
            net: net_index.get(&p.name).copied(),
            pins: pins_by_net
                .get(p.name.as_str())
                .cloned()
                .unwrap_or_default(),
        });
        if !p.group.is_empty() {
            if let Some(last) = port_groups.last_mut()
                && last.name == p.group
            {
                last.ports.push(port_idx);
            } else {
                port_groups.push(PortGroupItem {
                    name: p.group.clone(),
                    ports: vec![port_idx],
                });
            }
        }
    }
    (ports, port_groups)
}

pub(super) fn net_accent_color(index: usize, name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("vdd") || lower.starts_with("avdd") {
        return "#ef4444".to_owned();
    }
    if lower.starts_with("vss") || lower.starts_with("gnd") {
        return "#60a5fa".to_owned();
    }
    const PALETTE: &[&str] = &[
        "#f59e0b", "#10b981", "#ec4899", "#a855f7", "#06b6d4", "#84cc16", "#f97316", "#38bdf8",
    ];
    PALETTE[index % PALETTE.len()].to_owned()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::{Geometry, Pin, Rect};
    use circuit_rust_proto::ledare::{Device, Module, Mosfet, Polarity, Port, device, port};

    use super::{collect_ports, describe_device, net_accent_color};

    #[test]
    fn describes_mosfet_geometry_and_terminals() {
        let dev = Device {
            name: "M1".to_owned(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                d: "out".to_owned(),
                g: "inp".to_owned(),
                s: "vss".to_owned(),
                b: "vss".to_owned(),
                polarity: EnumValue::from(Polarity::NMOS),
                finger_width_nm: 1000,
                length_nm: 500,
                fingers: 2,
                multiplier: 1,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let (kind, summary, nets, detail) = describe_device(&dev);
        assert_eq!(kind, "NMOS");
        assert_eq!(summary, "W=1.00 L=0.50 nf=2");
        assert_eq!(nets, vec!["out", "inp", "vss"]);
        assert!(detail.contains("NMOS M1"), "{detail}");
    }

    #[test]
    fn assigns_supply_and_ground_accent_colors() {
        assert_eq!(net_accent_color(0, "vdd"), "#ef4444");
        assert_eq!(net_accent_color(1, "vss"), "#60a5fa");
        assert_eq!(net_accent_color(2, "gnd"), "#60a5fa");
        assert!(net_accent_color(3, "sig").starts_with('#'));
    }

    #[test]
    fn collect_ports_omits_ports_without_circuit_and_preserves_order_groups_and_split_pins() {
        // Without a circuit module (geometry-only GDS view), no ports or groups are emitted.
        let (empty_ports, empty_groups) = collect_ports(None, None, &BTreeMap::new());
        assert!(empty_ports.is_empty());
        assert!(empty_groups.is_empty());

        let module = Module {
            name: "dac".to_owned(),
            ports: vec![
                Port {
                    name: "vdd".to_owned(),
                    role: EnumValue::from(port::Role::SUPPLY),
                    edge: EnumValue::from(port::Edge::TOP),
                    ..Default::default()
                },
                Port {
                    name: "b0".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    edge: EnumValue::from(port::Edge::BOTTOM),
                    group: "bits".to_owned(),
                    ..Default::default()
                },
                Port {
                    name: "b1".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    edge: EnumValue::from(port::Edge::BOTTOM),
                    group: "bits".to_owned(),
                    ..Default::default()
                },
                Port {
                    name: "out".to_owned(),
                    direction: EnumValue::from(port::Direction::OUTPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    edge: EnumValue::from(port::Edge::RIGHT),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        // Two split pins for `b0` (mirrored x coordinates), one for `vdd`, none for `b1` or `out`.
        let geom = Geometry {
            pins: vec![
                Pin {
                    layer: "m2".to_owned(),
                    net: "b0".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 3000,
                        y0: 0,
                        x1: 3200,
                        y1: 200,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Pin {
                    layer: "m2".to_owned(),
                    net: "b0".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 1000,
                        y0: 0,
                        x1: 1200,
                        y1: 200,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Pin {
                    layer: "m3".to_owned(),
                    net: "vdd".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 0,
                        y0: 4000,
                        x1: 4000,
                        y1: 4400,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let net_index = BTreeMap::from([
            ("vdd".to_owned(), 0),
            ("b0".to_owned(), 1),
            ("b1".to_owned(), 2),
            ("out".to_owned(), 3),
        ]);

        let (ports, groups) = collect_ports(Some(&module), Some(&geom), &net_index);
        let names: Vec<&str> = ports.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["vdd", "b0", "b1", "out"]);
        assert_eq!(ports[0].pins.len(), 1);
        assert_eq!(ports[1].pins.len(), 2, "split pins stay distinct");
        assert_eq!(ports[1].pins[0].rect, [3000.0, 0.0, 3200.0, 200.0]);
        assert_eq!(ports[1].pins[1].rect, [1000.0, 0.0, 1200.0, 200.0]);
        assert!(ports[2].pins.is_empty(), "missing pin stays empty");
        assert!(ports[3].pins.is_empty());

        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "bits");
        assert_eq!(groups[0].ports, vec![1, 2]);
    }
}
