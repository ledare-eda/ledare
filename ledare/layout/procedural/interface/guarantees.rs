// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the returned interface guarantees, written into the authored interface:
//! the edges that abut, the lines at a coordinate, and the offers of
//! `continuable` and `reaches` at a port's pin.

use std::collections::BTreeMap;

use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredContinuable, AuthoredInterface, AuthoredReaches,
};
use procedural_host::{Diagnostic, Place};
use reference_kinds::Kind;

use super::access::{PortExportTracker, resolve_access_leaf};
use super::declared::{ScriptAccessLeaf, ScriptLine, TrackedDeclKind};
use super::lines::{LineAt, author_line_at};
use super::{Scope, Written, bound_u32, line_number};
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::references::crossing_kind;

/// Writes the guarantees whose declarations are `decl_ids`, in their order.
pub(super) fn author_guarantees(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    decl_ids: &[usize],
    written: &mut Written,
    errors: &mut Vec<Diagnostic>,
) {
    let mut seen = SeenGuarantees::default();
    for &decl_id in decl_ids {
        let decl = recorder.interface_decls[decl_id].clone();
        let place = &decl.place;
        match &decl.kind {
            TrackedDeclKind::Abut { edges } => {
                for edge in edges {
                    if let Err(message) = seen.claim_abut(scope.inputs, edge, place) {
                        errors.push(Diagnostic::at(place, message));
                        continue;
                    }
                    written.authored.abut_edges.push(edge.clone());
                    if !recorder.abut.contains(edge) {
                        recorder.abut.push(edge.clone());
                    }
                }
            }
            TrackedDeclKind::LineAt { .. } => {
                if let Some(at) = LineAt::of(&decl) {
                    author_guaranteed_line(scope, recorder, &at, &mut seen, written, errors);
                }
            }
            TrackedDeclKind::Continuable {
                port,
                pin_key,
                along,
                to,
            } => {
                let offer = PinOffer {
                    offered: Offered::Continuable,
                    port,
                    kind: crossing_kind(scope.inputs),
                    pin_key: pin_key.as_deref(),
                    along: along.as_ref(),
                    group: None,
                    place,
                };
                author_continuable(
                    scope,
                    recorder,
                    &offer,
                    to.as_deref(),
                    &mut seen,
                    &mut written.authored,
                    errors,
                );
            }
            TrackedDeclKind::Reaches {
                port,
                to,
                pin_key,
                along,
            } => {
                let offer = PinOffer {
                    offered: Offered::Reaches,
                    port,
                    kind: crossing_kind(scope.inputs),
                    pin_key: pin_key.as_deref(),
                    along: along.as_ref(),
                    group: None,
                    place,
                };
                author_reaches(
                    scope,
                    recorder,
                    &offer,
                    to,
                    &mut seen,
                    &mut written.authored,
                    errors,
                );
            }
            TrackedDeclKind::ReachesGroup { group, to } => {
                let members = match group_members(scope.inputs, group) {
                    Ok(members) => members,
                    Err(message) => {
                        errors.push(Diagnostic::at(place, message));
                        continue;
                    }
                };
                for member in members {
                    let offer = PinOffer {
                        offered: Offered::Reaches,
                        port: &member,
                        kind: Kind::OwnPort,
                        pin_key: None,
                        along: None,
                        group: Some(group),
                        place,
                    };
                    author_reaches(
                        scope,
                        recorder,
                        &offer,
                        to,
                        &mut seen,
                        &mut written.authored,
                        errors,
                    );
                }
            }
            _ => {}
        }
    }
}

/// Where each guarantee of an interface was first given, by which a second of
/// the same is refused.
#[derive(Default)]
struct SeenGuarantees {
    abut: BTreeMap<String, Place>,
    landmarks: BTreeMap<String, Place>,
    /// By port and pin.
    continuables: BTreeMap<(String, String), Place>,
    /// By port, pin and edge, each with its label.
    reaches: BTreeMap<(String, String, String), (Place, String)>,
}

impl SeenGuarantees {
    fn claim_abut(&mut self, inputs: &Inputs, edge: &str, place: &Place) -> Result<(), String> {
        if let Some(first) = self.abut.get(edge) {
            return Err(format!(
                "`abut` names edge {edge:?} more than once in `guarantees` (first at line {})",
                line_number(inputs, first)
            ));
        }
        self.abut.insert(edge.to_string(), place.clone());
        Ok(())
    }

    fn claim_landmark(
        &mut self,
        inputs: &Inputs,
        landmark: &str,
        place: &Place,
    ) -> Result<(), String> {
        if let Some(first) = self.landmarks.get(landmark) {
            return Err(format!(
                "`guarantees` sets `line_at` on landmark {landmark:?} more than once (first at \
                 line {})",
                line_number(inputs, first)
            ));
        }
        self.landmarks.insert(landmark.to_string(), place.clone());
        Ok(())
    }

    fn claim_continuable(
        &mut self,
        inputs: &Inputs,
        port: &str,
        pin_key: &str,
        place: &Place,
    ) -> Result<(), String> {
        let key = (port.to_string(), pin_key.to_string());
        if let Some(first) = self.continuables.get(&key) {
            return Err(format!(
                "duplicate active `continuable` guarantee on port {port:?}{} (first at line {}): \
                 one pin offers at most one continuable conductor",
                pin_desc(pin_key),
                line_number(inputs, first)
            ));
        }
        self.continuables.insert(key, place.clone());
        Ok(())
    }

    /// Claims each edge of `to` for the offer called `label`, and gives an
    /// error for each that an earlier offer has.
    fn claim_reaches(
        &mut self,
        inputs: &Inputs,
        (port, pin_key): (&str, &str),
        to: &[String],
        label: &str,
        place: &Place,
    ) -> Vec<String> {
        let mut duplicates = Vec::new();
        for edge in to {
            let key = (port.to_string(), pin_key.to_string(), edge.clone());
            if let Some((first_place, first_label)) = self.reaches.get(&key) {
                duplicates.push(format!(
                    "duplicate explicit mating offer on port {port:?}{} side {edge:?}: `{label}` \
                     conflicts with earlier `{first_label}` (at line {})",
                    pin_desc(pin_key),
                    line_number(inputs, first_place)
                ));
            } else {
                self.reaches.insert(key, (place.clone(), label.to_string()));
            }
        }
        duplicates
    }
}

/// ` pin "<key>"`, or "" for the single unnamed pin.
fn pin_desc(pin_key: &str) -> String {
    if pin_key.is_empty() {
        String::new()
    } else {
        format!(" pin {pin_key:?}")
    }
}

/// Writes a guaranteed `line_at(landmark(...), ...)`.
fn author_guaranteed_line(
    scope: Scope<'_>,
    recorder: &Recorder,
    at: &LineAt<'_>,
    seen: &mut SeenGuarantees,
    written: &mut Written,
    errors: &mut Vec<Diagnostic>,
) {
    let lm_name = match at.line {
        ScriptLine::Landmark { name, .. } => name.clone(),
        _ => String::new(),
    };
    if let Err(message) = seen.claim_landmark(scope.inputs, &lm_name, at.place) {
        errors.push(Diagnostic::at(at.place, message));
        return;
    }
    author_line_at(scope, recorder, at, Some(lm_name), written, errors);
}

/// What a guarantee offers at a pin.
#[derive(Clone, Copy)]
enum Offered {
    /// A conductor that the parent may continue, `continuable(...)`.
    Continuable,
    /// An edge to mate at, `reaches(...)`.
    Reaches,
}

/// A guarantee that offers something at one pin of a port.
struct PinOffer<'a> {
    offered: Offered,
    port: &'a str,
    /// What the script names `port` as ([`crossing_kind`]).
    kind: Kind,
    /// The pin that the script named.
    pin_key: Option<&'a str>,
    along: Option<&'a ScriptAccessLeaf>,
    /// The group of a `reaches(port_group(...))` that `port` is a member of.
    group: Option<&'a str>,
    place: &'a Place,
}

impl PinOffer<'_> {
    /// The offer's call, bound to the pin of `pin_key`, "" for the single unnamed one.
    fn label(&self, pin_key: &str) -> String {
        let port = self.port;
        let word = match self.offered {
            Offered::Continuable => "continuable",
            Offered::Reaches => "reaches",
        };
        match self.group {
            Some(group) => format!("reaches(port_group({group:?})) (member {port:?})"),
            None if pin_key.is_empty() => format!("{word}({})", self.kind.written(port)),
            None => format!("{word}({}, key = {pin_key:?})", self.kind.written(port)),
        }
    }

    /// The key of the pin that the offer binds to: the one that it names, or
    /// the port's only one.
    fn bind_pin(&self, authored: &AuthoredInterface) -> Result<String, String> {
        let port = self.port;
        // How an error names the offer: a `continuable` by its word alone, and
        // so beside its port, and a `reaches` by its call, which has the port.
        let (called, called_on_port) = match self.offered {
            Offered::Continuable => (
                "`continuable`".to_string(),
                format!("`continuable` on port {port:?}"),
            ),
            Offered::Reaches => {
                let call = format!("`{}`", self.label(self.pin_key.unwrap_or_default()));
                (call.clone(), call)
            }
        };
        let Some(ap) = authored.ports.iter().find(|p| p.name == port) else {
            return Err(format!(
                "{called} references unknown or inactive port {port:?}"
            ));
        };
        let keys = || {
            let keys: Vec<String> = ap.pins.iter().map(|s| format!("{:?}", s.key)).collect();
            keys.join(", ")
        };
        if let Some(req) = self.pin_key {
            if !ap.named_pins {
                return Err(format!(
                    "{called_on_port} specifies `key = {req:?}`, but port {port:?} has a single \
                     unnamed pin: omit `key`"
                ));
            }
            if !ap.pins.iter().any(|s| s.key == *req) {
                return Err(format!(
                    "{called_on_port} references unknown pin {req:?} (available pins: {})",
                    keys()
                ));
            }
            return Ok(req.to_string());
        }
        match (ap.pins.as_slice(), self.group) {
            ([only], _) => Ok(only.key.clone()),
            ([], _) => Err(format!(
                "{called} on port {port:?} has no active pin to bind"
            )),
            (pins, Some(group)) => Err(format!(
                "`reaches(port_group({group:?}))` member {port:?} has {} pins ({}): a group \
                 requires exactly one pin on each member port; declare individual \
                 `reaches(port({port:?}), key = ..., to = ...)` guarantees instead",
                pins.len(),
                keys()
            )),
            (_, None) => Err(format!(
                "{called} on port {port:?}, which has several pins, requires `key = ...` (available pins: {})",
                keys()
            )),
        }
    }

    /// The conductor that the offer runs along, if the script named one; None
    /// where it doesn't resolve. It exports nothing.
    fn resolve_along(
        &self,
        scope: Scope<'_>,
        recorder: &mut Recorder,
        errors: &mut Vec<Diagnostic>,
    ) -> Option<Option<AuthoredAccessLeaf>> {
        let Some(leaf) = self.along else {
            return Some(None);
        };
        let mut noop = PortExportTracker::without_exports(self.port);
        resolve_access_leaf(scope, recorder, leaf, &mut noop, errors).map(Some)
    }
}

/// Writes a `continuable(...)`, which offers its pin's conductor to the
/// parent to continue, to the edge `to` where it names one.
fn author_continuable(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    offer: &PinOffer<'_>,
    to: Option<&str>,
    seen: &mut SeenGuarantees,
    authored: &mut AuthoredInterface,
    errors: &mut Vec<Diagnostic>,
) {
    let place = offer.place;
    let claimed = offer.bind_pin(authored).and_then(|pin_key| {
        seen.claim_continuable(scope.inputs, offer.port, &pin_key, place)
            .map(|()| pin_key)
    });
    let pin_key = match claimed {
        Ok(pin_key) => pin_key,
        Err(message) => {
            errors.push(Diagnostic::at(place, message));
            return;
        }
    };
    let Some(along) = offer.resolve_along(scope, recorder, errors) else {
        return;
    };
    authored.continuables.push(AuthoredContinuable {
        port: offer.port.to_string(),
        label: offer.label(&pin_key),
        pin_key,
        key_explicit: offer.pin_key.is_some(),
        to_edge: to.unwrap_or_default().to_string(),
        along: along.into(),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    });
}

/// Writes a `reaches(...)`, or one member's of a port group's, which
/// offers its pin at the edges `to` for the parent to mate with.
fn author_reaches(
    scope: Scope<'_>,
    recorder: &mut Recorder,
    offer: &PinOffer<'_>,
    to: &[String],
    seen: &mut SeenGuarantees,
    authored: &mut AuthoredInterface,
    errors: &mut Vec<Diagnostic>,
) {
    let place = offer.place;
    let pin_key = match offer.bind_pin(authored) {
        Ok(pin_key) => pin_key,
        Err(message) => {
            errors.push(Diagnostic::at(place, message));
            return;
        }
    };
    let label = offer.label(&pin_key);
    let duplicates = seen.claim_reaches(scope.inputs, (offer.port, &pin_key), to, &label, place);
    if !duplicates.is_empty() {
        errors.extend(duplicates.into_iter().map(|m| Diagnostic::at(place, m)));
        return;
    }
    let Some(along) = offer.resolve_along(scope, recorder, errors) else {
        return;
    };
    authored.reaches.push(AuthoredReaches {
        port: offer.port.to_string(),
        pin_key,
        key_explicit: offer.pin_key.is_some(),
        to_edges: to.to_vec(),
        along: along.into(),
        label,
        from_group: offer.group.unwrap_or_default().to_string(),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    });
}

/// The names of the ports of the block's port group `group`, in its order.
fn group_members(inputs: &Inputs, group: &str) -> Result<Vec<String>, String> {
    if inputs.part().is_some() {
        return Err(format!(
            "`reaches(port_group({group:?}))` cannot be used in a private subcell: a subcell has \
             no ports, so no port groups; declare `reaches(net(...), ...)` for each net instead"
        ));
    }
    match circuit::port_groups::lookup(&inputs.module().ports, group) {
        Ok(members) => Ok(members.iter().map(|member| member.name.clone()).collect()),
        Err(err) => Err(format!("`reaches(port_group({group:?}))`: {err}")),
    }
}

#[cfg(test)]
#[path = "guarantees_tests.rs"]
mod tests;
