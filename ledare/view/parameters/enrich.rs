// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Optional enrichment of [`ParametersViewData`] from a PDK descriptor
//! (`nominal_supply` of the `"core"` class, matching `ledare/spec/conditions.py`),
//! elaborated circuit protobufs (`ledare.Package`, for root and recursive child
//! modules), and drawn `.schi` schematic files (`schematic_format::read_shape`).
//!
//! Enrichment is strictly additive and degrades gracefully when unavailable:
//! - From a binary `ledare.Pdk` descriptor: fills `nominal_supply_v` from the
//!   `"core"` device class (`SUPPLY_CLASS = "core"`), matching sign-off's
//!   resolution of `ledare.Lifetime` supply scales.
//! - From elaborated `ledare.Package` circuits (`--circuit` and
//!   `--module-circuit`): supplies authoritative port `edge` declarations
//!   (including unset edges) on `ledare.EdgePin` for every block kind (`.schi`,
//!   `.schi.star`, or Python) across root and children, and validates `.schi`
//!   part links against the actual devices and MOSFET polarities in each module.
//! - From drawn `.schi` files (`schematic_format::read_shape`): extracts MOSFET
//!   polarity (`NMOS`/`PMOS`) and part names (`M1, M2`) for `ledare.MosfetSize`
//!   (and `w = p().wn` `ledare.Length` fields), dummy-switch part names for
//!   `ledare.Ratio` fields, and fallback port `edge` names when no elaborated
//!   circuit is supplied. Procedural `.schi.star` scripts are not statically
//!   analyzed; their authoritative port edges come from their elaborated
//!   `ledare.Package`.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{
    Package, Polarity as CircuitPolarity, device, module, port as circuit_port,
};
use parameters_view_rust_proto::ledare::view::parameters::{
    FieldView, MessageView, ParametersViewData, Polarity, field_view,
};
use pdk_rust_proto::ledare::Pdk;
use schematic_format::{PartKind, Ratio as SchiRatio, Sizing};

/// Device class whose nominal supply `ledare.Lifetime` supply scales multiply
/// (matching `SUPPLY_CLASS = "core"` in `ledare/spec/conditions.py`).
const LIFETIME_SUPPLY_CLASS: &str = "core";

/// Accumulated MOSFET `(part_name, polarity)` references for one parameter
/// field path from a drawn `.schi` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PolarityHint {
    parts: Vec<(String, Polarity)>,
    seen: BTreeSet<(String, i32)>,
}

impl PolarityHint {
    fn add(&mut self, polarity: Polarity, part: &str) {
        if part.is_empty() {
            return;
        }
        let pol_key = match polarity {
            Polarity::POLARITY_NMOS => 1,
            Polarity::POLARITY_PMOS => 2,
            Polarity::POLARITY_UNKNOWN => 0,
        };
        if self.seen.insert((part.to_owned(), pol_key)) {
            self.parts.push((part.to_owned(), polarity));
        }
    }
}

/// Tracks whether a literal MOSFET part name is unambiguously claimed by one
/// parameter field in a `.schi` file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum PartClaim {
    #[default]
    Unclaimed,
    Single(String),
    Ambiguous,
}

impl PartClaim {
    fn record(&mut self, field: Option<&str>) {
        if matches!(self, Self::Ambiguous) {
            return;
        }
        match (self.clone(), field) {
            (_, None) => *self = Self::Ambiguous,
            (Self::Unclaimed, Some(path)) => *self = Self::Single(path.to_owned()),
            (Self::Single(existing), Some(path)) if existing == path => {}
            (Self::Single(_), Some(_)) | (Self::Ambiguous, Some(_)) => *self = Self::Ambiguous,
        }
    }

    fn is_unambiguous_for(&self, field: &str) -> bool {
        matches!(self, Self::Single(existing) if existing == field)
    }
}

/// Unambiguous or conflicting port edge hint gathered from a drawn `.schi` file.
#[derive(Clone, Debug, PartialEq, Eq)]
enum PortEdgeHint {
    Fixed(String),
    Ambiguous,
}

impl PortEdgeHint {
    fn resolved(&self) -> Option<&str> {
        match self {
            Self::Fixed(edge) => Some(edge.as_str()),
            Self::Ambiguous => None,
        }
    }
}

/// Authoritative device and port-edge inventory from an elaborated `ledare.Package`.
#[derive(Clone, Debug, Default)]
struct CircuitFacts {
    /// Device name -> `Some(Polarity)` for MOSFETs, `None` for other devices.
    devices: BTreeMap<String, Option<Polarity>>,
    /// Declared port name -> `Some(edge)` (`"top"`, `"bottom"`, `"left"`,
    /// `"right"`) or `None` when the elaborated port explicitly has no edge.
    port_edges: BTreeMap<String, Option<String>>,
}

/// Hints extracted from one block's drawn `.schi` file.
#[derive(Clone, Debug, Default)]
struct SchematicHints {
    /// Parameter field path (e.g. `"input"`, `"wn"`) -> polarity + part names.
    mosfet_fields: BTreeMap<String, PolarityHint>,
    /// Literal MOSFET part name -> which parameter field(s) claim it.
    part_claims: BTreeMap<String, PartClaim>,
    /// Parameter field path (e.g. `"output_dummy_switches"`,
    /// `"dummy_switches.precharge"`) -> dummy switch part names.
    ratio_fields: BTreeMap<String, Vec<String>>,
    /// Port name -> cell edge (`"bottom"`, `"top"`, `"left"`, `"right"`), or
    /// `Ambiguous` when conflicting.
    port_edges: BTreeMap<String, PortEdgeHint>,
}

impl SchematicHints {
    fn record_port_edge(&mut self, port: String, edge: String) {
        match self.port_edges.get(&port) {
            None => {
                self.port_edges.insert(port, PortEdgeHint::Fixed(edge));
            }
            Some(PortEdgeHint::Fixed(existing)) if existing == &edge => {}
            Some(_) => {
                self.port_edges.insert(port, PortEdgeHint::Ambiguous);
            }
        }
    }

    fn record_part_claim(&mut self, part: &str, field: Option<&str>) {
        self.part_claims
            .entry(part.to_owned())
            .or_default()
            .record(field);
    }

    /// Resolves `(polarity, parts)` for `field_path`, filtering against
    /// `circuit` when an elaborated netlist protobuf is supplied so absent or
    /// mismatched devices never emit false polarity or part links.
    fn resolve_mosfet(
        &self,
        field_path: &str,
        circuit: Option<&CircuitFacts>,
    ) -> (Polarity, Vec<(String, Polarity)>) {
        let Some(hint) = self.mosfet_fields.get(field_path) else {
            return (Polarity::POLARITY_UNKNOWN, Vec::new());
        };
        let mut has_nmos = false;
        let mut has_pmos = false;
        let mut verified_parts: Vec<(String, Polarity)> = Vec::new();
        let mut seen_names: BTreeSet<String> = BTreeSet::new();

        for (name, pol) in &hint.parts {
            if let Some(facts) = circuit {
                match facts.devices.get(name) {
                    Some(Some(dev_pol)) if dev_pol == pol => {}
                    _ => continue,
                }
            }
            match pol {
                Polarity::POLARITY_NMOS => has_nmos = true,
                Polarity::POLARITY_PMOS => has_pmos = true,
                Polarity::POLARITY_UNKNOWN => {}
            }
            if self
                .part_claims
                .get(name)
                .is_none_or(|c| c.is_unambiguous_for(field_path))
                && seen_names.insert(name.clone())
            {
                verified_parts.push((name.clone(), *pol));
            }
        }

        let resolved_pol = match (has_nmos, has_pmos) {
            (true, false) => Polarity::POLARITY_NMOS,
            (false, true) => Polarity::POLARITY_PMOS,
            _ => Polarity::POLARITY_UNKNOWN,
        };
        (resolved_pol, verified_parts)
    }
}

/// Enrichment inputs attached to one module (root or child) in the block
/// hierarchy.
#[derive(Clone, Debug, Default)]
struct ModuleEnrichment {
    circuit: Option<CircuitFacts>,
    schematic: Option<SchematicHints>,
    /// Parameter field name -> child module key in [`Enrichment::modules`].
    children: BTreeMap<String, String>,
}

/// Optional PDK, elaborated circuit, and drawn `.schi` enrichment sources
/// applied before model building.
#[derive(Clone, Debug, Default)]
pub struct Enrichment {
    /// Nominal supplies in volts by PDK device class name (e.g. `"core" -> 1.8`).
    pdk_supplies: BTreeMap<String, f64>,
    /// Enrichment for the root block.
    root: ModuleEnrichment,
    /// Enrichment for distinct child modules keyed by unambiguous module key.
    modules: BTreeMap<String, ModuleEnrichment>,
}

impl Enrichment {
    /// Decodes a binary `ledare.Pdk` descriptor and records each device class's
    /// `nominal_supply` in volts.
    ///
    /// # Errors
    ///
    /// Returns an error if `bytes` cannot be decoded as a `ledare.Pdk`.
    pub fn load_pdk_bytes(&mut self, bytes: &[u8], source: &str) -> Result<(), String> {
        let pdk = build_decode::decode::<Pdk>(bytes).map_err(|err| format!("{source}: {err}"))?;
        for cls in &pdk.device_classes {
            if let Some(q) = cls.nominal_supply.as_option()
                && let Ok(volts) = quantity::value_in(q, "V")
                && volts.is_finite()
                && volts > 0.0
            {
                self.pdk_supplies.insert(cls.name.clone(), volts);
            }
        }
        Ok(())
    }

    /// Decodes a binary `ledare.Package` circuit for the root block so port
    /// edges are authoritative and `.schi` hints are validated against the
    /// selected variant's elaborated devices.
    ///
    /// # Errors
    ///
    /// Returns an error if `bytes` cannot be decoded as a `ledare.Package`.
    pub fn load_circuit_bytes(&mut self, bytes: &[u8], source: &str) -> Result<(), String> {
        self.root.circuit = decode_circuit_facts(bytes, source)?;
        Ok(())
    }

    /// Decodes a binary `ledare.Package` circuit for child module `module_key`.
    ///
    /// # Errors
    ///
    /// Returns an error if `bytes` cannot be decoded as a `ledare.Package`.
    pub fn load_module_circuit_bytes(
        &mut self,
        module_key: &str,
        bytes: &[u8],
        source: &str,
    ) -> Result<(), String> {
        let facts = decode_circuit_facts(bytes, source)?;
        self.modules
            .entry(module_key.to_owned())
            .or_default()
            .circuit = facts;
        Ok(())
    }

    /// Parses the root block's drawn `.schi` schematic file. Non-`.schi` files
    /// (such as `.schi.star` scripts) and malformed files are silently ignored
    /// so enrichment never breaks rendering.
    pub fn load_schematic(&mut self, filename: &str, text: &str) {
        if filename.ends_with(".schi") {
            self.root.schematic = Some(extract_schi_hints(text));
        }
    }

    /// Parses child module `module_key`'s drawn `.schi` schematic file.
    /// Non-`.schi` files and malformed files are silently ignored.
    pub fn load_module_schematic(&mut self, module_key: &str, filename: &str, text: &str) {
        if filename.ends_with(".schi") {
            self.modules
                .entry(module_key.to_owned())
                .or_default()
                .schematic = Some(extract_schi_hints(text));
        }
    }

    /// Connects root parameter field `field` to child module `module_key`.
    pub fn add_root_child(&mut self, field: &str, module_key: &str) {
        self.root
            .children
            .insert(field.to_owned(), module_key.to_owned());
    }

    /// Connects child module `parent_key`'s parameter field `field` to
    /// `child_key`.
    pub fn add_module_child(&mut self, parent_key: &str, field: &str, child_key: &str) {
        self.modules
            .entry(parent_key.to_owned())
            .or_default()
            .children
            .insert(field.to_owned(), child_key.to_owned());
    }
}

fn decode_circuit_facts(bytes: &[u8], source: &str) -> Result<Option<CircuitFacts>, String> {
    let pkg = build_decode::decode::<Package>(bytes).map_err(|err| format!("{source}: {err}"))?;
    let Some(top) = pkg.modules.iter().find(|m| m.name == pkg.top) else {
        return Ok(None);
    };
    let mut facts = CircuitFacts::default();
    for port in &top.ports {
        let edge = match port.edge.as_known() {
            Some(circuit_port::Edge::TOP) => Some("top".to_owned()),
            Some(circuit_port::Edge::BOTTOM) => Some("bottom".to_owned()),
            Some(circuit_port::Edge::LEFT) => Some("left".to_owned()),
            Some(circuit_port::Edge::RIGHT) => Some("right".to_owned()),
            _ => None,
        };
        facts.port_edges.insert(port.name.clone(), edge);
    }
    if let Some(module::Body::Netlist(nl)) = &top.body {
        for dev in &nl.devices {
            let pol = match &dev.kind {
                Some(device::Kind::Mosfet(m)) => match m.polarity.as_known() {
                    Some(CircuitPolarity::NMOS) => Some(Polarity::POLARITY_NMOS),
                    Some(CircuitPolarity::PMOS) => Some(Polarity::POLARITY_PMOS),
                    _ => None,
                },
                _ => None,
            };
            facts.devices.insert(dev.name.clone(), pol);
        }
    }
    Ok(Some(facts))
}

/// Applies `enrichment` in place to `data`, preserving any hints already set in
/// `data` itself.
pub fn apply(data: &mut ParametersViewData, enrichment: &Enrichment) {
    // 1. Apply circuit & drawn `.schi` hints recursively to parameters and children.
    if let Some(params) = data.parameters.as_option_mut() {
        apply_message_hints(params, Some(&enrichment.root), "", enrichment);
    }

    // 2. Resolve nominal supply voltage against the PDK's `"core"` class
    //    (matching `SUPPLY_CLASS = "core"` in `ledare/spec/conditions.py`).
    if data.nominal_supply_v.is_none()
        && let Some(&volts) = enrichment.pdk_supplies.get(LIFETIME_SUPPLY_CLASS)
    {
        data.nominal_supply_v = Some(volts);
        if data.nominal_supply_class.is_empty() {
            data.nominal_supply_class = LIFETIME_SUPPLY_CLASS.to_owned();
        }
    }
}

fn validate_ratio_parts(parts: Vec<String>, circuit: Option<&CircuitFacts>) -> Vec<String> {
    let Some(facts) = circuit else {
        return parts;
    };
    parts
        .into_iter()
        .filter(|name| facts.devices.contains_key(name))
        .collect()
}

fn apply_message_hints(
    msg: &mut MessageView,
    module: Option<&ModuleEnrichment>,
    local_prefix: &str,
    enrichment: &Enrichment,
) {
    for field in &mut msg.fields {
        apply_field_hints(field, module, local_prefix, enrichment);
    }
}

fn apply_mosfet_hint(
    polarity: &mut buffa::EnumValue<Polarity>,
    parts: &mut Vec<String>,
    local_path: &str,
    hints: Option<&SchematicHints>,
    circuit: Option<&CircuitFacts>,
) {
    let Some(s) = hints else {
        return;
    };
    let (resolved_pol, verified) = s.resolve_mosfet(local_path, circuit);
    if polarity.as_known() == Some(Polarity::POLARITY_UNKNOWN)
        && resolved_pol != Polarity::POLARITY_UNKNOWN
    {
        *polarity = resolved_pol.into();
    }
    let eff_pol = polarity.as_known().unwrap_or(Polarity::POLARITY_UNKNOWN);
    let filtered: Vec<String> = verified
        .into_iter()
        .filter(|(_, pol)| eff_pol == Polarity::POLARITY_UNKNOWN || *pol == eff_pol)
        .map(|(name, _)| name)
        .collect();
    if parts.is_empty() && !filtered.is_empty() {
        *parts = filtered;
    }
}

fn apply_field_hints(
    field: &mut FieldView,
    module: Option<&ModuleEnrichment>,
    local_prefix: &str,
    enrichment: &Enrichment,
) {
    let local_path = if local_prefix.is_empty() {
        field.name.clone()
    } else {
        format!("{local_prefix}.{}", field.name)
    };
    let hints = module.and_then(|m| m.schematic.as_ref());
    let circuit = module.and_then(|m| m.circuit.as_ref());

    match &mut field.value {
        Some(field_view::Value::MosfetSize(mos)) => {
            apply_mosfet_hint(
                &mut mos.polarity,
                &mut mos.parts,
                &local_path,
                hints,
                circuit,
            );
        }
        Some(field_view::Value::Length(len)) => {
            apply_mosfet_hint(
                &mut len.polarity,
                &mut len.parts,
                &local_path,
                hints,
                circuit,
            );
        }
        Some(field_view::Value::Ratio(ratio)) => {
            if let Some(raw_parts) = hints.and_then(|s| s.ratio_fields.get(&local_path))
                && ratio.parts.is_empty()
            {
                let parts = validate_ratio_parts(raw_parts.clone(), circuit);
                if !parts.is_empty() {
                    ratio.parts = parts;
                }
            }
        }
        Some(field_view::Value::EdgePins(eps)) => {
            for pin in &mut eps.pins {
                if !pin.edge.is_empty() {
                    continue;
                }
                if let Some(c) = circuit {
                    // When the elaborated circuit protobuf is present, its port
                    // edge declaration (including an unset edge) is authoritative.
                    if let Some(Some(edge)) = c.port_edges.get(&pin.port) {
                        pin.edge = edge.clone();
                    }
                } else if let Some(edge) = hints
                    .and_then(|s| s.port_edges.get(&pin.port))
                    .and_then(PortEdgeHint::resolved)
                {
                    pin.edge = edge.to_owned();
                }
            }
        }
        Some(field_view::Value::NestedMessage(nested)) => {
            if let Some(sub) = nested.message.as_option_mut() {
                apply_message_hints(sub, module, &local_path, enrichment);
            }
        }
        Some(field_view::Value::ChildBlock(child)) => {
            let next_module = module
                .and_then(|m| m.children.get(&field.name))
                .and_then(|key| enrichment.modules.get(key));
            if let Some(sub) = child.message.as_option_mut() {
                apply_message_hints(sub, next_module, "", enrichment);
            }
        }
        _ => {}
    }
}

fn polarity_of_word(word: &str) -> Polarity {
    match word {
        "nmos" => Polarity::POLARITY_NMOS,
        "pmos" => Polarity::POLARITY_PMOS,
        _ => Polarity::POLARITY_UNKNOWN,
    }
}

fn join_path(path: &schematic_format::Path) -> String {
    path.fields
        .iter()
        .map(|s| s.value.as_str())
        .collect::<Vec<_>>()
        .join(".")
}

/// Extracts hints from a drawn `.schi` file using Ledare's own
/// `schematic_format::read_shape`.
fn extract_schi_hints(text: &str) -> SchematicHints {
    let mut hints = SchematicHints::default();
    let Ok(doc) = schematic_format::read_shape(text) else {
        return hints;
    };

    for port in doc.schematic.flat_ports() {
        if let Some(edge) = &port.edge {
            hints.record_port_edge(port.name.value.clone(), edge.value.clone());
        }
    }

    for part in &doc.schematic.parts {
        let PartKind::Device(dev) = &part.kind else {
            continue;
        };
        let pol = polarity_of_word(dev.word.word);
        if pol == Polarity::POLARITY_UNKNOWN {
            continue;
        }
        match &dev.sizing {
            Sizing::Size { size, .. } => {
                let path = join_path(size);
                if !path.is_empty() {
                    hints.record_part_claim(&part.name.value, Some(&path));
                    hints
                        .mosfet_fields
                        .entry(path)
                        .or_default()
                        .add(pol, &part.name.value);
                } else {
                    hints.record_part_claim(&part.name.value, None);
                }
            }
            Sizing::DummySwitch { ratio, .. } => {
                if let SchiRatio::Path(ratio_path) = ratio {
                    let key = join_path(ratio_path);
                    if !key.is_empty() {
                        let list = hints.ratio_fields.entry(key).or_default();
                        if !list.iter().any(|p| p == &part.name.value) {
                            list.push(part.name.value.clone());
                        }
                    }
                }
            }
            Sizing::Keywords(items) => {
                let mut claimed = false;
                for (size_kw, node) in items {
                    if matches!(size_kw, schematic_format::Size::Width)
                        && let formulas::Expr::Parameter(segs) = &node.expr
                    {
                        let path = segs
                            .iter()
                            .map(|s| s.value.as_str())
                            .collect::<Vec<_>>()
                            .join(".");
                        if !path.is_empty() {
                            claimed = true;
                            hints.record_part_claim(&part.name.value, Some(&path));
                            hints
                                .mosfet_fields
                                .entry(path)
                                .or_default()
                                .add(pol, &part.name.value);
                        }
                    }
                }
                if !claimed {
                    hints.record_part_claim(&part.name.value, None);
                }
            }
        }
    }

    hints
}

#[cfg(test)]
mod tests {
    use super::*;
    use buffa::Message;
    use circuit_rust_proto::ledare::{Device, Module, Mosfet, Netlist, Port as CircuitPort};
    use parameters_view_rust_proto::ledare::view::parameters::{
        ChildBlockValue, EdgePinEntry, EdgePinsValue, LengthValue, MosfetSizeValue, RatioValue,
    };

    fn mosfet_device(name: &str, polarity: CircuitPolarity) -> Device {
        Device {
            name: name.into(),
            kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                polarity: polarity.into(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    fn simple_pkg(top: &str, ports: Vec<CircuitPort>, devices: Vec<Device>) -> Package {
        Package {
            top: top.into(),
            modules: vec![Module {
                name: top.into(),
                ports,
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    devices,
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn extracts_schi_polarity_parts_ratios_and_edges() {
        let schi = r#"
schematic(
    ports = [
        inp("inp", edge = "bottom", at = (10, 20)),
        out("outp", edge = "top", at = (30, 10)),
    ],
    parts = {
        "M0": nmos("core", size = p().tail, at = (20, 20)),
        "M1": nmos("core", size = p().input, at = (15, 15)),
        "M2": nmos("core", size = p().input, at = (25, 15)),
        "M5": pmos("core", size = p().latch_p, at = (20, 10)),
        "MD7": pmos("core", size = dummy_switch_size(p().latch_p, p().output_dummy_switches), at = (12, 10)),
        "MP": pmos("core", w = p().wp, l = p().l, at = (10, 5)),
    },
    wires = [],
)
"#;
        let mut enrichment = Enrichment::default();
        enrichment.load_schematic("demo.schi", schi);

        let mut data = ParametersViewData::default();
        let mut msg = MessageView::default();
        msg.fields.push(FieldView {
            name: "input".into(),
            value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
                w_nm: 2000,
                l_nm: 300,
                ..Default::default()
            }))),
            ..Default::default()
        });
        msg.fields.push(FieldView {
            name: "latch_p".into(),
            value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
                w_nm: 1000,
                l_nm: 150,
                ..Default::default()
            }))),
            ..Default::default()
        });
        msg.fields.push(FieldView {
            name: "output_dummy_switches".into(),
            value: Some(field_view::Value::Ratio(Box::new(RatioValue {
                numerator: 1,
                denominator: 2,
                ..Default::default()
            }))),
            ..Default::default()
        });
        msg.fields.push(FieldView {
            name: "wp".into(),
            value: Some(field_view::Value::Length(Box::new(LengthValue {
                nm: 2100,
                ..Default::default()
            }))),
            ..Default::default()
        });
        msg.fields.push(FieldView {
            name: "pins".into(),
            value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
                pins: vec![EdgePinEntry {
                    port: "inp".into(),
                    at_nm: -650,
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        });
        data.parameters = Some(msg).into();
        apply(&mut data, &enrichment);

        let fields = &data.parameters.fields;
        match &fields[0].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_NMOS));
                assert_eq!(m.parts, vec!["M1", "M2"]);
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &fields[1].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_PMOS));
                assert_eq!(m.parts, vec!["M5"]);
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &fields[2].value {
            Some(field_view::Value::Ratio(r)) => {
                assert_eq!(r.parts, vec!["MD7"]);
            }
            other => panic!("expected ratio, got {other:?}"),
        }
        match &fields[3].value {
            Some(field_view::Value::Length(l)) => {
                assert_eq!(l.polarity.as_known(), Some(Polarity::POLARITY_PMOS));
                assert_eq!(l.parts, vec!["MP"]);
            }
            other => panic!("expected length, got {other:?}"),
        }
        match &fields[4].value {
            Some(field_view::Value::EdgePins(ep)) => {
                assert_eq!(ep.pins[0].edge, "bottom");
            }
            other => panic!("expected edge pins, got {other:?}"),
        }
    }

    #[test]
    fn ignores_starlark_scripts_and_uses_circuit_for_authoritative_port_edges() {
        let star = r#"
ports([inp("inp", edge = "left"), out("outp", edge = "bottom")])
nmos("MN", "core", d = "outp", g = "inp", s = "vss", b = "vss", size = p().input)
"#;
        let pkg = simple_pkg(
            "script_block",
            vec![
                CircuitPort {
                    name: "inp".into(),
                    edge: circuit_port::Edge::TOP.into(),
                    ..Default::default()
                },
                CircuitPort {
                    name: "outp".into(),
                    edge: circuit_port::Edge::EDGE_UNSPECIFIED.into(),
                    ..Default::default()
                },
            ],
            vec![mosfet_device("MN", CircuitPolarity::NMOS)],
        );

        let mut enrichment = Enrichment::default();
        enrichment.load_schematic("script_block.schi.star", star);
        enrichment
            .load_circuit_bytes(&pkg.encode_to_vec(), "script_block.binpb")
            .expect("circuit decode");

        let mut data = ParametersViewData::default();
        let mut msg = MessageView::default();
        msg.fields.push(FieldView {
            name: "input".into(),
            value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
                w_nm: 1000,
                l_nm: 150,
                ..Default::default()
            }))),
            ..Default::default()
        });
        msg.fields.push(FieldView {
            name: "pins".into(),
            value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
                pins: vec![
                    EdgePinEntry {
                        port: "inp".into(),
                        at_nm: 0,
                        ..Default::default()
                    },
                    EdgePinEntry {
                        port: "outp".into(),
                        at_nm: 500,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        });
        data.parameters = Some(msg).into();
        apply(&mut data, &enrichment);

        match &data.parameters.fields[0].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_UNKNOWN));
                assert!(m.parts.is_empty());
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &data.parameters.fields[1].value {
            Some(field_view::Value::EdgePins(ep)) => {
                assert_eq!(ep.pins[0].edge, "top");
                assert_eq!(ep.pins[1].edge, "");
            }
            other => panic!("expected edge pins, got {other:?}"),
        }
    }

    #[test]
    fn circuit_validates_schi_devices_polarities_and_authoritative_unset_edges() {
        let schi = r#"
schematic(
    ports = [
        inp("inp", edge = "left", at = (10, 20)),
        out("outp", edge = "bottom", at = (30, 10)),
    ],
    parts = {
        "M_OK": nmos("core", size = p().ok, at = (10, 10)),
        "M_MISSING": nmos("core", size = p().missing, at = (20, 10)),
        "M_FLIPPED": nmos("core", size = p().flipped, at = (30, 10)),
    },
    wires = [],
)
"#;
        let pkg = simple_pkg(
            "validated",
            vec![
                CircuitPort {
                    name: "inp".into(),
                    edge: circuit_port::Edge::RIGHT.into(),
                    ..Default::default()
                },
                CircuitPort {
                    name: "outp".into(),
                    edge: circuit_port::Edge::EDGE_UNSPECIFIED.into(),
                    ..Default::default()
                },
            ],
            vec![
                mosfet_device("M_OK", CircuitPolarity::NMOS),
                mosfet_device("M_FLIPPED", CircuitPolarity::PMOS),
            ],
        );

        let mut enrichment = Enrichment::default();
        enrichment.load_schematic("validated.schi", schi);
        enrichment
            .load_circuit_bytes(&pkg.encode_to_vec(), "validated.binpb")
            .expect("circuit decode");

        let mut data = ParametersViewData::default();
        let mut msg = MessageView::default();
        for name in ["ok", "missing", "flipped"] {
            msg.fields.push(FieldView {
                name: name.into(),
                value: Some(field_view::Value::MosfetSize(Box::new(MosfetSizeValue {
                    w_nm: 1000,
                    l_nm: 150,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        msg.fields.push(FieldView {
            name: "pins".into(),
            value: Some(field_view::Value::EdgePins(Box::new(EdgePinsValue {
                pins: vec![
                    EdgePinEntry {
                        port: "inp".into(),
                        at_nm: 0,
                        ..Default::default()
                    },
                    EdgePinEntry {
                        port: "outp".into(),
                        at_nm: 200,
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        });
        data.parameters = Some(msg).into();
        apply(&mut data, &enrichment);

        match &data.parameters.fields[0].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_NMOS));
                assert_eq!(m.parts, vec!["M_OK"]);
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &data.parameters.fields[1].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_UNKNOWN));
                assert!(m.parts.is_empty());
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &data.parameters.fields[2].value {
            Some(field_view::Value::MosfetSize(m)) => {
                assert_eq!(m.polarity.as_known(), Some(Polarity::POLARITY_UNKNOWN));
                assert!(m.parts.is_empty());
            }
            other => panic!("expected mosfet, got {other:?}"),
        }
        match &data.parameters.fields[3].value {
            Some(field_view::Value::EdgePins(ep)) => {
                assert_eq!(ep.pins[0].edge, "right");
                assert_eq!(
                    ep.pins[1].edge, "",
                    "elaborated unset port edge must not fall back to .schi hint"
                );
            }
            other => panic!("expected edge pins, got {other:?}"),
        }
    }

    #[test]
    fn hierarchical_module_dag_enriches_shared_and_nested_children() {
        let leaf_schi = r#"
schematic(
    ports = [inp("a", edge = "top", at = (4, 9))],
    parts = {
        "MN": nmos("core", w = p().wn, l = p().l, at = (10, 10)),
    },
    wires = [],
)
"#;
        let leaf_pkg = simple_pkg(
            "leaf",
            vec![CircuitPort {
                name: "a".into(),
                edge: circuit_port::Edge::BOTTOM.into(),
                ..Default::default()
            }],
            vec![mosfet_device("MN", CircuitPolarity::NMOS)],
        );

        let mut enrichment = Enrichment::default();
        enrichment.add_root_child("left", "//pkg:mid");
        enrichment.add_root_child("right", "//pkg:mid");
        enrichment.add_module_child("//pkg:mid", "stage", "//pkg:leaf");
        enrichment.load_module_schematic("//pkg:leaf", "leaf.schi", leaf_schi);
        enrichment
            .load_module_circuit_bytes("//pkg:leaf", &leaf_pkg.encode_to_vec(), "leaf.binpb")
            .expect("leaf circuit decode");

        let make_mid = |field_name: &str| FieldView {
            name: field_name.into(),
            value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
                name: "mid".into(),
                message: Some(MessageView {
                    fields: vec![FieldView {
                        name: "stage".into(),
                        value: Some(field_view::Value::ChildBlock(Box::new(ChildBlockValue {
                            name: "leaf".into(),
                            message: Some(MessageView {
                                fields: vec![
                                    FieldView {
                                        name: "wn".into(),
                                        value: Some(field_view::Value::Length(Box::new(
                                            LengthValue {
                                                nm: 840,
                                                ..Default::default()
                                            },
                                        ))),
                                        ..Default::default()
                                    },
                                    FieldView {
                                        name: "pins".into(),
                                        value: Some(field_view::Value::EdgePins(Box::new(
                                            EdgePinsValue {
                                                pins: vec![EdgePinEntry {
                                                    port: "a".into(),
                                                    at_nm: 0,
                                                    ..Default::default()
                                                }],
                                                ..Default::default()
                                            },
                                        ))),
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            })
                            .into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .into(),
                ..Default::default()
            }))),
            ..Default::default()
        };

        let mut data = ParametersViewData {
            parameters: Some(MessageView {
                fields: vec![make_mid("left"), make_mid("right")],
                ..Default::default()
            })
            .into(),
            ..Default::default()
        };
        apply(&mut data, &enrichment);

        for idx in 0..2 {
            let Some(field_view::Value::ChildBlock(mid)) = &data.parameters.fields[idx].value
            else {
                panic!("expected mid child");
            };
            let Some(field_view::Value::ChildBlock(leaf)) = &mid.message.fields[0].value else {
                panic!("expected leaf grandchild");
            };
            match &leaf.message.fields[0].value {
                Some(field_view::Value::Length(l)) => {
                    assert_eq!(l.polarity.as_known(), Some(Polarity::POLARITY_NMOS));
                    assert_eq!(l.parts, vec!["MN"]);
                }
                other => panic!("expected length, got {other:?}"),
            }
            match &leaf.message.fields[1].value {
                Some(field_view::Value::EdgePins(ep)) => {
                    assert_eq!(
                        ep.pins[0].edge, "bottom",
                        "grandchild circuit overrides .schi edge across shared DAG"
                    );
                }
                other => panic!("expected edge pins, got {other:?}"),
            }
        }
    }
}
