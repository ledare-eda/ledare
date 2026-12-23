// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The structural invariants of a [`PhysicalInterface`]: its identity, outline,
//! ports and their pins, port groups, guarantees and requirements, checked
//! against each other alone, without the drawn cell.

use std::collections::{BTreeSet, HashMap, HashSet};

use buffa::EnumValue;
use circuit_rust_proto::ledare::port;
use geometry::Rect;
use physical_interface_rust_proto::ledare::{
    Axis, ConnectForm, ConnectRequirement, DesignatedConductor, InterfaceIdentity, InterfacePin,
    InterfacePort, PhysicalInterface, Requirement, WholeForwardRequirement, guarantee, requirement,
    requirement_origin,
};

use crate::{FORMAT_VERSION, InterfaceError, Region, SEMANTICS_VERSION, known_axis};

#[cfg(test)]
#[path = "structure_tests.rs"]
mod tests;

/// Validates the structural invariants of a [`PhysicalInterface`].
pub fn validate_structure(iface: &PhysicalInterface) -> Result<(), InterfaceError> {
    let (identity, outline) = check_identity_and_outline(iface)?;
    let checked = !identity.unchecked;
    check_child_interfaces(identity)?;
    let landmarks = check_landmarks(iface)?;
    let port_pins = check_ports(iface, checked, outline)?;
    check_guarantees(iface, &landmarks, &port_pins)?;
    let port_policies = check_requirements(iface, &port_pins)?;
    for port in &iface.ports {
        check_policy_coverage(
            &port.name,
            &port_pins[port.name.as_str()],
            port_policies.get(port.name.as_str()),
            checked,
        )?;
    }
    Ok(())
}

/// Checks the versions, that the identity names the block, and that the outline
/// is not empty, and returns the latter two.
fn check_identity_and_outline(
    iface: &PhysicalInterface,
) -> Result<(&InterfaceIdentity, Rect), InterfaceError> {
    if iface.format_version != FORMAT_VERSION {
        return Err(InterfaceError::UnsupportedFormatVersion {
            found: iface.format_version,
            expected: FORMAT_VERSION,
        });
    }
    if iface.semantics_version != SEMANTICS_VERSION {
        return Err(InterfaceError::UnsupportedSemanticsVersion {
            found: iface.semantics_version,
            expected: SEMANTICS_VERSION,
        });
    }
    let identity = iface
        .identity
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing identity".to_string()))?;
    if identity.target_label.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.target_label must be non-empty".to_string(),
        ));
    }
    if identity.pdk.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.pdk must be non-empty".to_string(),
        ));
    }
    if identity.top_cell.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.top_cell must be non-empty".to_string(),
        ));
    }
    if identity.cell_fingerprint.is_empty() {
        return Err(InterfaceError::Malformed(
            "identity.cell_fingerprint must be non-empty".to_string(),
        ));
    }
    let outline = iface
        .outline
        .as_option()
        .ok_or_else(|| InterfaceError::Malformed("missing outline".to_string()))?;
    if outline.x0 >= outline.x1 || outline.y0 >= outline.y1 {
        return Err(InterfaceError::Malformed(format!(
            "outline ({}, {})-({}, {}) is empty",
            outline.x0, outline.y0, outline.x1, outline.y1
        )));
    }
    let outline = Rect::new(outline.x0, outline.y0, outline.x1, outline.y1);
    Ok((identity, outline))
}

/// Checks that each entry of `identity.child_interfaces` is whole and the only
/// one of its field.
fn check_child_interfaces(identity: &InterfaceIdentity) -> Result<(), InterfaceError> {
    let mut child_fields = HashSet::new();
    for child in &identity.child_interfaces {
        if child.field.is_empty() {
            return Err(InterfaceError::Malformed(
                "identity.child_interfaces contains an entry with empty field".to_string(),
            ));
        }
        if !child_fields.insert(child.field.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate child field `{}` in identity.child_interfaces",
                child.field
            )));
        }
        if child.target_label.is_empty() || child.interface_digest.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "child interface entry `{}` is missing target_label or interface_digest",
                child.field
            )));
        }
    }
    Ok(())
}

/// Checks the landmarks' names and axes, and returns each one's axis.
fn check_landmarks(iface: &PhysicalInterface) -> Result<HashMap<&str, Axis>, InterfaceError> {
    let mut landmarks: HashMap<&str, Axis> = HashMap::new();
    for landmark in &iface.landmarks {
        if landmark.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "landmark name must be non-empty".to_string(),
            ));
        }
        let axis = known_axis(landmark.axis).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "landmark `{}` has unspecified or unknown axis",
                landmark.name
            ))
        })?;
        if landmarks.insert(landmark.name.as_str(), axis).is_some() {
            return Err(InterfaceError::Malformed(format!(
                "duplicate landmark `{}`",
                landmark.name
            )));
        }
    }
    Ok(landmarks)
}

/// The pin keys of a port.
struct PortPins<'a> {
    all: HashSet<&'a str>,
    optional: HashSet<&'a str>,
    active: HashSet<&'a str>,
    pin_count: usize,
}

/// The port groups as the ports give them: each a single run of ports.
#[derive(Default)]
struct GroupRuns<'a> {
    /// Each group with its ports, in order.
    seen: Vec<(String, Vec<String>)>,
    closed: HashSet<&'a str>,
    active: Option<&'a str>,
}

impl<'a> GroupRuns<'a> {
    /// Adds the next port, refusing one that takes up a group that has ended.
    fn add(&mut self, port: &'a InterfacePort) -> Result<(), InterfaceError> {
        if port.group.is_empty() {
            if let Some(prev) = self.active.take() {
                self.closed.insert(prev);
            }
        } else {
            let group = port.group.as_str();
            if self.active != Some(group) {
                if let Some(prev) = self.active.take() {
                    self.closed.insert(prev);
                }
                if self.closed.contains(group) {
                    return Err(InterfaceError::Malformed(format!(
                        "port group `{group}` is not a single contiguous run in ports"
                    )));
                }
                self.active = Some(group);
                self.seen.push((group.to_string(), Vec::new()));
            }
            if let Some((_, members)) = self.seen.last_mut() {
                members.push(port.name.clone());
            }
        }
        Ok(())
    }
}

/// The pins checked so far, as `(port, pin key, region)` by layer.
type PinsByLayer<'a> = HashMap<&'a str, Vec<(&'a str, &'a str, Region)>>;

/// Checks the ports, their pins, and that `port_groups` are the runs of the
/// ports' groups in schematic order. Returns each port's pins.
fn check_ports(
    iface: &PhysicalInterface,
    checked: bool,
    outline: Rect,
) -> Result<HashMap<&str, PortPins<'_>>, InterfaceError> {
    let mut port_pins: HashMap<&str, PortPins<'_>> = HashMap::new();
    let mut pins_by_layer = PinsByLayer::new();
    let mut groups = GroupRuns::default();
    for port in &iface.ports {
        if port.name.is_empty() {
            return Err(InterfaceError::Malformed(
                "port name must be non-empty".to_string(),
            ));
        }
        if port_pins.contains_key(port.name.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate port `{}`",
                port.name
            )));
        }
        groups.add(port)?;
        let pins = check_port_pins(port, checked, outline, &mut pins_by_layer)?;
        port_pins.insert(port.name.as_str(), pins);
    }

    let declared_groups: Vec<(String, Vec<String>)> = iface
        .port_groups
        .iter()
        .map(|g| (g.name.clone(), g.ports.clone()))
        .collect();
    if declared_groups != groups.seen {
        return Err(InterfaceError::Malformed(
            "port_groups do not match the contiguous port group runs and order of ports"
                .to_string(),
        ));
    }
    Ok(port_pins)
}

/// Checks the pins of `port` and that, on a checked interface, their interiors
/// are apart from each other's and from those of `pins_by_layer`, to which it
/// adds them.
fn check_port_pins<'a>(
    port: &'a InterfacePort,
    checked: bool,
    outline: Rect,
    pins_by_layer: &mut PinsByLayer<'a>,
) -> Result<PortPins<'a>, InterfaceError> {
    let mut pin_keys = HashSet::new();
    let mut optional_pins = HashSet::new();
    let mut active_pins = HashSet::new();
    if port.single_unnamed_pin {
        if port.pins.len() != 1 || !port.pins[0].key.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` has single_unnamed_pin=true but does not have exactly one pin \
                 with an empty key",
                port.name
            )));
        }
    } else if checked && port.pins.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "port `{}` must export at least one physical pin",
            port.name
        )));
    }

    for pin in &port.pins {
        if !port.single_unnamed_pin && pin.key.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` has single_unnamed_pin=false but contains a pin with an empty key",
                port.name
            )));
        }
        if !pin_keys.insert(pin.key.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "port `{}` defines duplicate pin key `{}`",
                port.name, pin.key
            )));
        }
        if pin.optional_pin {
            optional_pins.insert(pin.key.as_str());
        } else {
            active_pins.insert(pin.key.as_str());
        }
        let region = validate_pin(&port.name, pin, outline, checked)?;
        if checked {
            let same_layer = pins_by_layer.entry(pin.layer.as_str()).or_default();
            for (prev_port, prev_key, prev_region) in same_layer.iter() {
                if prev_region.overlaps_interior(&region) {
                    return Err(InterfaceError::Malformed(format!(
                        "port `{prev_port}` pin `{prev_key}` and port `{}` pin `{}` have \
                         intersecting interiors on layer `{}`",
                        port.name, pin.key, pin.layer
                    )));
                }
            }
            same_layer.push((port.name.as_str(), pin.key.as_str(), region));
        }
    }
    if checked && !port.pins.is_empty() && active_pins.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "port `{}` marks every pin as optional_pin",
            port.name
        )));
    }
    Ok(PortPins {
        all: pin_keys,
        optional: optional_pins,
        active: active_pins,
        pin_count: port.pins.len(),
    })
}

/// Checks that each guarantee is given once, and of a landmark or pin that the
/// interface has.
fn check_guarantees(
    iface: &PhysicalInterface,
    landmarks: &HashMap<&str, Axis>,
    port_pins: &HashMap<&str, PortPins<'_>>,
) -> Result<(), InterfaceError> {
    let mut seen_abutment_edges: HashSet<i32> = HashSet::new();
    let mut seen_published_positions: HashSet<&str> = HashSet::new();
    let mut seen_mating_offers: HashSet<(&str, &str, i32)> = HashSet::new();
    for g in &iface.guarantees {
        match &g.kind {
            Some(guarantee::Kind::Abutment(abut)) => {
                if abut.edges.is_empty() {
                    return Err(InterfaceError::Malformed(
                        "abutment guarantee must specify at least one edge".to_string(),
                    ));
                }
                for edge in &abut.edges {
                    let known = known_edge(*edge).ok_or_else(|| {
                        InterfaceError::Malformed(
                            "abutment guarantee contains unspecified or unknown edge".to_string(),
                        )
                    })?;
                    if !seen_abutment_edges.insert(known as i32) {
                        return Err(InterfaceError::Malformed(
                            "abutment guarantee lists duplicate edge".to_string(),
                        ));
                    }
                }
            }
            Some(guarantee::Kind::PublishedPosition(pos)) => {
                let Some(&landmark_axis) = landmarks.get(pos.landmark.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "published position references unknown local landmark `{}`",
                        pos.landmark
                    )));
                };
                let axis = known_axis(pos.axis).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "published position on `{}` has unspecified or unknown axis",
                        pos.landmark
                    ))
                })?;
                if axis != landmark_axis {
                    return Err(InterfaceError::Malformed(format!(
                        "published position on `{}` axis does not match landmark axis",
                        pos.landmark
                    )));
                }
                if !seen_published_positions.insert(pos.landmark.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate published position guarantee on landmark `{}`",
                        pos.landmark
                    )));
                }
            }
            Some(guarantee::Kind::MatingOffer(offer)) => {
                let Some(pins) = port_pins.get(offer.port.as_str()) else {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown port `{}`",
                        offer.port
                    )));
                };
                if !pins.all.contains(offer.pin_key.as_str()) {
                    return Err(InterfaceError::Malformed(format!(
                        "mating offer references unknown pin `{}` on port `{}`",
                        offer.pin_key, offer.port
                    )));
                }
                let side = known_edge(offer.side).ok_or_else(|| {
                    InterfaceError::Malformed(format!(
                        "mating offer on port `{}` has unspecified or unknown side",
                        offer.port
                    ))
                })?;
                if !seen_mating_offers.insert((
                    offer.port.as_str(),
                    offer.pin_key.as_str(),
                    side as i32,
                )) {
                    return Err(InterfaceError::Malformed(format!(
                        "duplicate mating offer guarantee on port `{}` pin `{}` side {side:?}",
                        offer.port, offer.pin_key
                    )));
                }
            }
            None => {
                return Err(InterfaceError::Malformed(
                    "guarantee has no kind set".to_string(),
                ));
            }
        }
    }
    Ok(())
}

/// What the requirements on a port ask for together.
#[derive(Default)]
struct PortPolicy<'a> {
    has_whole_forward: bool,
    has_resolved_whole_forward: bool,
    has_connect: bool,
    covered_pins: HashSet<&'a str>,
    choices: Vec<BTreeSet<&'a str>>,
}

/// Checks each requirement by itself, and returns what those on each port ask
/// for together.
fn check_requirements<'a>(
    iface: &'a PhysicalInterface,
    port_pins: &HashMap<&str, PortPins<'_>>,
) -> Result<HashMap<&'a str, PortPolicy<'a>>, InterfaceError> {
    let mut port_policies: HashMap<&str, PortPolicy<'_>> = HashMap::new();
    for req in &iface.requirements {
        let Some(pins) = port_pins.get(req.port.as_str()) else {
            return Err(InterfaceError::Malformed(format!(
                "requirement references unknown port `{}`",
                req.port
            )));
        };
        check_requirement_origin(req)?;
        let policy = port_policies.entry(req.port.as_str()).or_default();
        match &req.kind {
            Some(requirement::Kind::Connect(connect)) => {
                let subject = format!("connect requirement on port `{}`", req.port);
                policy.add_connect(connect, pins, &subject, &format!("{subject} has"))?;
                policy.has_connect = true;
            }
            Some(requirement::Kind::WholeForward(fwd)) => {
                check_forwarded_keys(req, fwd, pins, policy.has_whole_forward)?;
                policy.has_whole_forward = true;
                check_forwarded_origin(req, fwd)?;
                if let Some(port) = iface.ports.iter().find(|p| p.name == req.port) {
                    check_forwarded_pins(port, fwd)?;
                }
                let subject = format!("whole_forward requirement on port `{}`", req.port);
                for connect in &fwd.resolved_connects {
                    policy.has_resolved_whole_forward = true;
                    policy.add_connect(
                        connect,
                        pins,
                        &format!("{subject} resolved connect"),
                        &format!("{subject} has resolved connect with"),
                    )?;
                }
            }
            None => {
                return Err(InterfaceError::Malformed(format!(
                    "requirement on port `{}` has no kind set",
                    req.port
                )));
            }
        }
    }
    Ok(port_policies)
}

/// Checks that the origin of `req`, if it has one, names what it comes from.
fn check_requirement_origin(req: &Requirement) -> Result<(), InterfaceError> {
    if let Some(origin) = req.origin.as_option() {
        match &origin.source {
            Some(requirement_origin::Source::Own(_)) => {}
            Some(requirement_origin::Source::Child(child)) => {
                if child.instance.is_empty() || child.child_port.is_empty() {
                    return Err(InterfaceError::Malformed(format!(
                        "child requirement origin on port `{}` must name instance and \
                         child_port",
                        req.port
                    )));
                }
            }
            None => {
                return Err(InterfaceError::Malformed(format!(
                    "requirement on port `{}` has empty origin",
                    req.port
                )));
            }
        }
    }
    Ok(())
}

impl<'a> PortPolicy<'a> {
    /// Adds the choices of `connect`, which must name pins of its port that
    /// aren't optional, each once. `subject` names it in messages, and `has`
    /// starts the ones on what it has.
    fn add_connect(
        &mut self,
        connect: &'a ConnectRequirement,
        pins: &PortPins<'_>,
        subject: &str,
        has: &str,
    ) -> Result<(), InterfaceError> {
        let form = match connect.form.as_known() {
            Some(f @ (ConnectForm::CONNECT_FORM_ANY_OF | ConnectForm::CONNECT_FORM_ALL_OF)) => f,
            _ => {
                return Err(InterfaceError::Malformed(format!("{has} invalid form")));
            }
        };
        if connect.pin_keys.is_empty() {
            return Err(InterfaceError::Malformed(format!("{has} no pin_keys")));
        }
        let mut seen_keys = HashSet::new();
        for key in &connect.pin_keys {
            if !pins.all.contains(key.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "{subject} references unknown pin `{key}`"
                )));
            }
            if !seen_keys.insert(key.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "{subject} lists duplicate pin `{key}`"
                )));
            }
            if pins.optional.contains(key.as_str()) {
                return Err(InterfaceError::Malformed(format!(
                    "{subject} references optional pin `{key}`"
                )));
            }
            self.covered_pins.insert(key.as_str());
        }
        match form {
            ConnectForm::CONNECT_FORM_ALL_OF => {
                for key in &connect.pin_keys {
                    self.choices.push(BTreeSet::from([key.as_str()]));
                }
            }
            ConnectForm::CONNECT_FORM_ANY_OF => {
                self.choices.push(
                    connect
                        .pin_keys
                        .iter()
                        .map(String::as_str)
                        .collect::<BTreeSet<&str>>(),
                );
            }
            ConnectForm::CONNECT_FORM_UNSPECIFIED => unreachable!(),
        }
        Ok(())
    }
}

/// Checks that the whole forward `fwd` of `req` is its port's only one, names
/// what it forwards, and lists every pin of the port once.
fn check_forwarded_keys(
    req: &Requirement,
    fwd: &WholeForwardRequirement,
    pins: &PortPins<'_>,
    already_forwarded: bool,
) -> Result<(), InterfaceError> {
    if fwd.instance.is_empty() || fwd.child_port.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "whole_forward requirement on port `{}` must name instance and child_port",
            req.port
        )));
    }
    if already_forwarded {
        return Err(InterfaceError::Malformed(format!(
            "port `{}` declares duplicate whole_forward requirements",
            req.port
        )));
    }
    if fwd.pin_keys.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "whole_forward requirement on port `{}` has no pin_keys",
            req.port
        )));
    }
    let mut seen_keys = HashSet::new();
    for key in &fwd.pin_keys {
        if !pins.all.contains(key.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "whole_forward requirement on port `{}` references unknown pin \
                 `{key}`",
                req.port
            )));
        }
        if !seen_keys.insert(key.as_str()) {
            return Err(InterfaceError::Malformed(format!(
                "whole_forward requirement on port `{}` lists duplicate pin `{key}`",
                req.port
            )));
        }
    }
    if seen_keys != pins.all {
        let mut missing: Vec<&str> = pins
            .all
            .iter()
            .copied()
            .filter(|k| !seen_keys.contains(k))
            .collect();
        missing.sort_unstable();
        return Err(InterfaceError::Malformed(format!(
            "whole_forward requirement on port `{}` does not cover all pins of the \
             port (missing: {})",
            req.port,
            missing.join(", ")
        )));
    }
    Ok(())
}

/// Checks that the origin of `req`, if it has one, is the child's port that
/// `fwd` forwards.
fn check_forwarded_origin(
    req: &Requirement,
    fwd: &WholeForwardRequirement,
) -> Result<(), InterfaceError> {
    if let Some(origin) = req.origin.as_option() {
        match &origin.source {
            Some(requirement_origin::Source::Child(child))
                if child.instance == fwd.instance && child.child_port == fwd.child_port => {}
            Some(requirement_origin::Source::Child(child)) => {
                return Err(InterfaceError::Malformed(format!(
                    "whole_forward requirement on port `{}` forwards `{}.{}`, but \
                     origin names `{}.{}`",
                    req.port, fwd.instance, fwd.child_port, child.instance, child.child_port
                )));
            }
            _ => {
                return Err(InterfaceError::Malformed(format!(
                    "whole_forward requirement on port `{}` forwarding `{}.{}` cannot \
                     have a non-child origin",
                    req.port, fwd.instance, fwd.child_port
                )));
            }
        }
    }
    Ok(())
}

/// Checks that `port` has its pins in the order that `fwd` lists them, each
/// from the same pin of the forwarded port alone.
fn check_forwarded_pins(
    port: &InterfacePort,
    fwd: &WholeForwardRequirement,
) -> Result<(), InterfaceError> {
    let port_key_order: Vec<&str> = port.pins.iter().map(|s| s.key.as_str()).collect();
    let fwd_key_order: Vec<&str> = fwd.pin_keys.iter().map(String::as_str).collect();
    if fwd_key_order != port_key_order {
        return Err(InterfaceError::Malformed(format!(
            "whole_forward requirement on port `{}` lists pin_keys \
             {fwd_key_order:?} out of port pin declaration order \
             {port_key_order:?}",
            port.name
        )));
    }
    for pin in &port.pins {
        if pin.origins.len() != 1 {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on whole_forward port `{}` (forwarding `{}.{}`) must \
                 declare exactly one direct PinOrigin (`{}.{}` pin `{}`), found \
                 {}",
                pin.key,
                port.name,
                fwd.instance,
                fwd.child_port,
                fwd.instance,
                fwd.child_port,
                pin.key,
                pin.origins.len()
            )));
        }
        let origin = &pin.origins[0];
        if origin.instance != fwd.instance
            || origin.port != fwd.child_port
            || origin.pin_key != pin.key
        {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on whole_forward port `{}` (forwarding `{}.{}`) has \
                 contradictory origin `{}.{}` pin `{}`",
                pin.key,
                port.name,
                fwd.instance,
                fwd.child_port,
                origin.instance,
                origin.port,
                origin.pin_key
            )));
        }
    }
    Ok(())
}

/// Checks that the requirements on the port `port` don't repeat each other, and
/// that on a checked interface they cover each of its active pins, if it has
/// several.
fn check_policy_coverage(
    port: &str,
    pins: &PortPins<'_>,
    policy: Option<&PortPolicy<'_>>,
    checked: bool,
) -> Result<(), InterfaceError> {
    if let Some(policy) = policy {
        if policy.has_whole_forward && policy.has_connect {
            return Err(InterfaceError::Malformed(format!(
                "port `{port}` mixes whole_forward and explicit connect requirements"
            )));
        }
        for i in 0..policy.choices.len() {
            for j in (i + 1)..policy.choices.len() {
                let a = &policy.choices[i];
                let b = &policy.choices[j];
                if a.is_subset(b) || b.is_subset(a) {
                    let fmt_choice = |s: &BTreeSet<&str>| -> String {
                        s.iter().copied().collect::<Vec<_>>().join(", ")
                    };
                    return Err(InterfaceError::Malformed(format!(
                        "port `{port}` has redundant connect choices [{}] and [{}]",
                        fmt_choice(a),
                        fmt_choice(b)
                    )));
                }
            }
        }
    }
    if checked && pins.pin_count > 1 {
        let has_whole_forward = policy.is_some_and(|p| p.has_whole_forward);
        let has_resolved_wf = policy.is_some_and(|p| p.has_resolved_whole_forward);
        if !has_whole_forward || has_resolved_wf {
            let Some(policy) = policy.filter(|p| p.has_connect || p.has_resolved_whole_forward)
            else {
                return Err(InterfaceError::Malformed(format!(
                    "port `{port}` of several pins requires at least one connect requirement"
                )));
            };
            let mut uncovered: Vec<&str> = pins
                .active
                .iter()
                .copied()
                .filter(|k| !policy.covered_pins.contains(k))
                .collect();
            uncovered.sort_unstable();
            if !uncovered.is_empty() {
                return Err(InterfaceError::Malformed(format!(
                    "port `{port}` of several pins leaves active pin(s) uncovered by connect \
                     requirements: {}",
                    uncovered.join(", ")
                )));
            }
        }
    }
    Ok(())
}

fn validate_pin(
    port_name: &str,
    pin: &InterfacePin,
    outline: Rect,
    checked: bool,
) -> Result<Region, InterfaceError> {
    if pin.layer.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` has empty layer",
            pin.key
        )));
    }
    let proto_region = pin.region.as_option().ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` has no region",
            pin.key
        ))
    })?;
    let region =
        Region::from_proto_normalized(proto_region).map_err(|error| InterfaceError::Region {
            port: port_name.to_string(),
            pin_key: pin.key.clone(),
            error,
        })?;
    if region.is_empty() {
        return Err(InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` has an empty region",
            pin.key
        )));
    }
    if checked && !region.is_connected() {
        return Err(InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` region is disconnected",
            pin.key
        )));
    }
    if checked
        && let Some(bounds) = region.bounds()
        && (bounds.x0 < outline.x0
            || bounds.x1 > outline.x1
            || bounds.y0 < outline.y0
            || bounds.y1 > outline.y1)
    {
        return Err(InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` region bounds {bounds} extend outside cell outline \
             {outline}",
            pin.key
        )));
    }
    let straight_orientation = match pin.straight_orientation.as_known() {
        Some(Axis::AXIS_UNSPECIFIED) => None,
        Some(axis @ (Axis::AXIS_HORIZONTAL | Axis::AXIS_VERTICAL)) => Some(axis),
        None => {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on port `{port_name}` has unknown straight_orientation ({})",
                pin.key,
                pin.straight_orientation.to_i32()
            )));
        }
    };
    if let Some(axis) = straight_orientation
        && !region.is_rectangle()
    {
        return Err(InterfaceError::Malformed(format!(
            "pin `{}` on port `{port_name}` declares straight_orientation ({axis:?}) on a \
             non-rectangular region",
            pin.key
        )));
    }
    let mut seen_origins: HashSet<(&str, &str, &str)> = HashSet::new();
    for origin in &pin.origins {
        if origin.instance.is_empty() || origin.port.is_empty() {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on port `{port_name}` has an origin missing instance or port",
                pin.key
            )));
        }
        if !seen_origins.insert((
            origin.instance.as_str(),
            origin.port.as_str(),
            origin.pin_key.as_str(),
        )) {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on port `{port_name}` lists duplicate origin `{}.{}` pin `{}`",
                pin.key, origin.instance, origin.port, origin.pin_key
            )));
        }
    }
    if let Some(designated) = pin.designated.as_option() {
        let designated_axis =
            validate_designated(port_name, &pin.key, designated, &region, outline)?;
        if let Some(axis) = straight_orientation
            && axis != designated_axis
        {
            return Err(InterfaceError::Malformed(format!(
                "pin `{}` on port `{port_name}` straight_orientation ({axis:?}) contradicts \
                 designated conductor orientation ({designated_axis:?})",
                pin.key
            )));
        }
    }
    Ok(region)
}

fn validate_designated(
    port_name: &str,
    pin_key: &str,
    designated: &DesignatedConductor,
    region: &Region,
    outline: Rect,
) -> Result<Axis, InterfaceError> {
    let orientation = known_axis(designated.orientation).ok_or_else(|| {
        InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` pin `{pin_key}` has unspecified or \
             unknown orientation"
        ))
    })?;
    if designated.x0 >= designated.x1 || designated.y0 >= designated.y1 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` pin `{pin_key}` has empty bounds"
        )));
    }
    let strip = Rect::new(designated.x0, designated.y0, designated.x1, designated.y1);
    if !region.contains_rect(&strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` pin `{pin_key}` is not \
             contained in the pin's region"
        )));
    }
    let maximal = region.maximal_strip(orientation, &strip);
    if maximal != Some(strip) {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor {strip} on port `{port_name}` pin `{pin_key}` is not the \
             maximal continuous full-width strip in the pin's region (maximal is {maximal:?})"
        )));
    }
    if designated.mating_ends.len() > 2 {
        return Err(InterfaceError::Malformed(format!(
            "designated conductor on port `{port_name}` pin `{pin_key}` has more than 2 mating \
             ends"
        )));
    }
    let mut sides = HashSet::new();
    for end in &designated.mating_ends {
        let side = known_edge(end.side).ok_or_else(|| {
            InterfaceError::Malformed(format!(
                "designated conductor on port `{port_name}` pin `{pin_key}` has invalid mating \
                 end side"
            ))
        })?;
        let compatible = match orientation {
            Axis::AXIS_HORIZONTAL => matches!(side, port::Edge::LEFT | port::Edge::RIGHT),
            Axis::AXIS_VERTICAL => matches!(side, port::Edge::TOP | port::Edge::BOTTOM),
            Axis::AXIS_UNSPECIFIED => false,
        };
        if !compatible {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor mating end side does not match orientation on port \
                 `{port_name}` pin `{pin_key}`"
            )));
        }
        let reaches_outline = match side {
            port::Edge::LEFT => strip.x0 == outline.x0,
            port::Edge::RIGHT => strip.x1 == outline.x1,
            port::Edge::BOTTOM => strip.y0 == outline.y0,
            port::Edge::TOP => strip.y1 == outline.y1,
            _ => false,
        };
        if !reaches_outline {
            return Err(InterfaceError::Malformed(format!(
                "designated conductor {strip} on port `{port_name}` pin `{pin_key}` offers \
                 mating end {side:?} that does not reach cell outline {outline}"
            )));
        }
        if !sides.insert(side as i32) {
            return Err(InterfaceError::Malformed(format!(
                "duplicate mating end side on port `{port_name}` pin `{pin_key}`"
            )));
        }
    }
    if designated.mating_ends.iter().any(|end| end.continuable) {
        let (across, depth) = match orientation {
            Axis::AXIS_HORIZONTAL => (
                i128::from(strip.y1) - i128::from(strip.y0),
                i128::from(strip.x1) - i128::from(strip.x0),
            ),
            Axis::AXIS_VERTICAL => (
                i128::from(strip.x1) - i128::from(strip.x0),
                i128::from(strip.y1) - i128::from(strip.y0),
            ),
            Axis::AXIS_UNSPECIFIED => unreachable!(),
        };
        if 2 * depth < across {
            return Err(InterfaceError::Malformed(format!(
                "continuable designated conductor {strip} on port `{port_name}` pin `{pin_key}` \
                 has depth {depth} nm, less than half its width ({across} nm)"
            )));
        }
    }
    Ok(orientation)
}

fn known_edge(value: EnumValue<port::Edge>) -> Option<port::Edge> {
    match value.as_known() {
        Some(
            edge @ (port::Edge::TOP | port::Edge::BOTTOM | port::Edge::LEFT | port::Edge::RIGHT),
        ) => Some(edge),
        _ => None,
    }
}
