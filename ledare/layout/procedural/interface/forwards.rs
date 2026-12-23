// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The whole-pin forwards, `forward(...)` and the members of
//! `forward_group(...)`: read from the schematic's connections, and each
//! resolved to the placed child's pin that it hands on, through a private
//! subcell that forwards it in turn.

use std::collections::BTreeSet;

use buffa::MessageField;
use circuit_rust_proto::ledare::module;
use expansion_rust_proto::ledare::stick::{
    AuthoredChildSite, AuthoredPort, AuthoredSite, AuthoredWholeForward, authored_access_leaf,
};
use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedPort, Row, Rows};
use procedural_host::{Diagnostic, Place};

use super::access::authored_leaf;
use super::bound_u32;
use super::placed::intervening_subcell_for_instance;
use crate::host::Inputs;
use crate::recorder::Recorder;
use crate::references::crossing_kind;

/// One child's pin that the interface forwards whole, as its own port `net`.
pub(super) struct Forward {
    pub net: String,
    instance: String,
    pub child_port: String,
    /// The port group whose `forward_group(...)` gives it.
    pub from_group: Option<String>,
    pub place: Place,
}

impl Forward {
    /// The forward as errors write it.
    pub(super) fn source_desc(&self) -> String {
        let Forward {
            instance,
            child_port,
            ..
        } = self;
        match &self.from_group {
            None => format!("forward(port(\"{instance}.{child_port}\"))"),
            Some(group) => {
                format!(
                    "`{instance}.{child_port}` from forward_group(part({instance:?}), {group:?})"
                )
            }
        }
    }
}

/// The forward of `forward(port("instance.child_port"))`, to the net that the
/// schematic connects the pin to.
pub(super) fn forward_of(
    inputs: &Inputs,
    instance: &str,
    child_port: &str,
    place: &Place,
) -> Result<Forward, String> {
    let direct_instances = match &inputs.module().body {
        Some(module::Body::Netlist(netlist)) => netlist.instances.as_slice(),
        _ => &[],
    };
    let Some(inst) = direct_instances.iter().find(|i| i.name == *instance) else {
        return Err(format!(
            "`forward(port(\"{instance}.{child_port}\"))`: {instance} is no instance of {}, whose \
             port the interface could hand on",
            inputs.module().name
        ));
    };
    let Some(conn) = inst.connections.iter().find(|c| c.port == *child_port) else {
        return Err(format!(
            "`forward(port(\"{instance}.{child_port}\"))` names unknown or unconnected port \
             {child_port:?} on instance {instance:?}"
        ));
    };
    if conn.net.is_empty() {
        return Err(format!(
            "`forward(port(\"{instance}.{child_port}\"))`: `{instance}.{child_port}` is unconnected"
        ));
    }
    Ok(Forward {
        net: conn.net.clone(),
        instance: instance.to_string(),
        child_port: child_port.to_string(),
        from_group: None,
        place: place.clone(),
    })
}

/// The forwards of `forward_group(instance, group, without = ...)`, in the
/// group's order.
pub(super) fn group_forwards(
    inputs: &Inputs,
    instance: &str,
    group: &str,
    without: &[String],
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Vec<Forward> {
    let members = match circuit::port_groups::instance_port_group(
        inputs.package(),
        inputs.module(),
        instance,
        group,
    ) {
        Ok(members) => members,
        Err(err) => {
            errors.push(Diagnostic::at(
                place,
                format!("`forward_group(part({instance:?}), {group:?})`: {err}"),
            ));
            return Vec::new();
        }
    };
    let member_names: BTreeSet<&str> = members.iter().map(|m| m.port.name.as_str()).collect();
    let mut without_ok = true;
    for excluded in without {
        if !member_names.contains(excluded.as_str()) {
            let avail: Vec<String> = members
                .iter()
                .map(|m| format!("{:?}", m.port.name))
                .collect();
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`forward_group(part({instance:?}), {group:?})` `without` names unknown port \
                     {excluded:?} (group {group:?} ports: {})",
                    avail.join(", ")
                ),
            ));
            without_ok = false;
        }
    }
    if !without_ok {
        return Vec::new();
    }
    let without_set: BTreeSet<&str> = without.iter().map(String::as_str).collect();
    let mut forwards = Vec::new();
    for member in members {
        let port_name = member.port.name.as_str();
        if without_set.contains(port_name) {
            continue;
        }
        let Some(net) = member.net else {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "`forward_group(part({instance:?}), {group:?})` member `{instance}.{port_name}` is \
                     open/unconnected; exclude it with `without = [{port_name:?}]`"
                ),
            ));
            continue;
        };
        forwards.push(Forward {
            net: net.to_string(),
            instance: instance.to_string(),
            child_port: port_name.to_string(),
            from_group: Some(group.to_string()),
            place: place.clone(),
        });
    }
    forwards
}

/// The placed pin that a forward hands on: a direct instance's own, or that of
/// the private subcell which holds the instance and forwards its pin.
struct ForwardedPin<'a> {
    row: &'a Row,
    instance: &'a PlacedInstance,
    port: &'a PlacedPort,
}

/// Resolves a forward to the port that it gives the interface, each site of
/// the placed pin a site of the port.
pub(super) fn resolve_whole_forward(
    inputs: &Inputs,
    recorder: &Recorder,
    forward: &Forward,
) -> Result<AuthoredPort, String> {
    let source_desc = forward.source_desc();
    let instance = &forward.instance;
    let Some(placed) = recorder.placed.as_ref() else {
        return Err(format!(
            "{source_desc} requires `place_rows` to have been called"
        ));
    };
    let direct_matches: Vec<(&Row, &PlacedInstance)> = placed
        .rows
        .rows
        .iter()
        .filter_map(|row| {
            row.placed_instances
                .iter()
                .find(|pi| !pi.is_subcell && pi.instance == *instance)
                .map(|pi| (row, pi))
        })
        .collect();
    let pin = match direct_matches.as_slice() {
        [(row, pi)] => direct_pin(row, pi, forward)?,
        [] => {
            let Some((sub_row, sub_name)) =
                intervening_subcell_for_instance(inputs, recorder, instance)
            else {
                return Err(format!(
                    "{source_desc} names instance {instance:?}, which is not placed in any active \
                     row of cells or private subcell"
                ));
            };
            pin_through_subcell(inputs, &placed.rows, &sub_row, &sub_name, forward)?
        }
        _ => {
            return Err(format!(
                "{source_desc} names instance {instance:?}, which appears in more than one placed \
                 row"
            ));
        }
    };
    let place = &forward.place;
    Ok(AuthoredPort {
        name: forward.net.clone(),
        named_sites: !pin.port.single_unnamed_site,
        sites: forwarded_sites(&pin, forward)?,
        whole_forward: MessageField::some(AuthoredWholeForward {
            instance: instance.clone(),
            child_port: forward.child_port.clone(),
            ..Default::default()
        }),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    })
}

/// The pin of the direct schematic instance that `row` places as `pi`.
fn direct_pin<'a>(
    row: &'a Row,
    pi: &'a PlacedInstance,
    forward: &Forward,
) -> Result<ForwardedPin<'a>, String> {
    let source_desc = forward.source_desc();
    let Forward {
        net: dest_net,
        instance,
        child_port,
        ..
    } = forward;
    if !pi.checked {
        return Err(format!(
            "{source_desc} requires a checked physical interface on child instance {instance:?}"
        ));
    }
    let Some(port) = pi.ports.iter().find(|p| p.name == *child_port) else {
        return Err(format!(
            "{source_desc}: placed instance {instance:?} has no port {child_port:?} in its checked \
             interface"
        ));
    };
    if port.parent_net != *dest_net {
        return Err(format!(
            "{source_desc}: placed `{instance}.{child_port}` connects to {:?}, expected \
             {dest_net:?}",
            port.parent_net
        ));
    }
    Ok(ForwardedPin {
        row,
        instance: pi,
        port,
    })
}

/// The pin of the private subcell `sub_name`, placed in row `sub_row`, that
/// forwards the instance's port whole: a multi-level whole-forward chain across
/// an intervening private subcell.
fn pin_through_subcell<'a>(
    inputs: &Inputs,
    rows: &'a Rows,
    sub_row: &str,
    sub_name: &str,
    forward: &Forward,
) -> Result<ForwardedPin<'a>, String> {
    let Forward {
        net: dest_net,
        instance,
        child_port,
        ..
    } = forward;
    let refused = format!(
        "{} cannot whole-forward `{instance}.{child_port}` through private subcell `{sub_name}` \
         placed in row `{sub_row}`: `{sub_name}`",
        forward.source_desc()
    );
    let found = rows.rows.iter().find_map(|row| {
        if row.name != sub_row {
            return None;
        }
        row.placed_instances
            .iter()
            .find(|pi| pi.is_subcell && pi.instance == sub_name)
            .map(|pi| (row, pi))
    });
    let Some((row, pi)) = found.filter(|(_, pi)| pi.checked) else {
        return Err(format!(
            "{refused} does not declare an explicit `interface(...)` that whole-forwards \
             `{instance}.{child_port}`"
        ));
    };
    let Some(port) = pi.ports.iter().find(|p| p.name == *dest_net) else {
        return Err(format!(
            "{refused} does not expose crossing net {dest_net:?}"
        ));
    };
    match port.whole_forward.as_option() {
        Some(wf) if wf.instance == *instance && wf.child_port == *child_port => Ok(ForwardedPin {
            row,
            instance: pi,
            port,
        }),
        Some(wf) => Err(format!(
            "{refused} whole-forwards {dest_net:?} from `{}.{}`, not `{instance}.{child_port}`",
            wf.instance, wf.child_port
        )),
        None => Err(format!(
            "{refused} declares an explicit `expose(net({dest_net:?}), ...)` (site keys: {}), which \
             breaks the whole-forward chain; {}",
            port_site_keys(row, port),
            explicit_port_suggestion(inputs, sub_row, forward)
        )),
    }
}

/// The keys of the sites of `port`, a placed port of `row`, as an error lists
/// them.
fn port_site_keys(row: &Row, port: &PlacedPort) -> String {
    let site_keys: Vec<String> = port
        .contacts
        .iter()
        .filter_map(|cn| row.contacts.iter().find(|c| c.name == *cn))
        .filter(|c| !c.site_key.is_empty())
        .map(|c| format!("{:?}", c.site_key))
        .collect();
    if site_keys.is_empty() {
        "<single unnamed site>".to_string()
    } else {
        site_keys.join(", ")
    }
}

/// What to write instead of `forward` where the private subcell in row
/// `sub_row` gives its net a port of its own.
fn explicit_port_suggestion(inputs: &Inputs, sub_row: &str, forward: &Forward) -> String {
    let Forward {
        net: dest_net,
        instance,
        child_port,
        ..
    } = forward;
    let dest = crossing_kind(inputs).written(dest_net);
    if let Some(group) = &forward.from_group {
        format!(
            "exclude rewritten member `{instance}.{child_port}` with `forward_group(part({instance:?}), \
             {group:?}, without = [{child_port:?}])` and declare `expose({dest}, \
             contact_set({sub_row}, net({dest_net:?}), ...))`"
        )
    } else {
        format!(
            "use `expose({dest}, contact_set({sub_row}, net({dest_net:?}), ...))` (or \
             `placed.cell(...).site(net({dest_net:?}))`) instead"
        )
    }
}

/// The sites of the forwarded pin, each under its own key.
fn forwarded_sites(pin: &ForwardedPin<'_>, forward: &Forward) -> Result<Vec<AuthoredSite>, String> {
    let source_desc = forward.source_desc();
    let place = &forward.place;
    let (instance, port) = (&pin.instance.instance, &pin.port.name);
    let mut authored_sites = Vec::with_capacity(pin.port.contacts.len());
    for cname in &pin.port.contacts {
        let Some(c) = pin.row.contacts.iter().find(|c| c.name == *cname) else {
            return Err(format!(
                "{source_desc}: contact `{cname}` for `{instance}.{port}` was not found on row `{}`",
                pin.row.name
            ));
        };
        let key = if pin.port.single_unnamed_site {
            String::new()
        } else {
            c.site_key.clone()
        };
        let child_site = AuthoredChildSite {
            contact: c.name.clone(),
            row: pin.row.name.clone(),
            instance: instance.clone(),
            child_port: port.clone(),
            child_site_key: c.site_key.clone(),
            ..Default::default()
        };
        authored_sites.push(AuthoredSite {
            key,
            optional_site: c.optional_site,
            leaves: vec![authored_leaf(
                source_desc.clone(),
                place,
                authored_access_leaf::Kind::ChildSite(Box::new(child_site)),
            )],
            start: bound_u32(place.call.start),
            end: bound_u32(place.call.end),
            ..Default::default()
        });
    }
    if authored_sites.is_empty() {
        return Err(format!(
            "{source_desc}: `{instance}.{port}` has no placed sites to forward"
        ));
    }
    Ok(authored_sites)
}

#[cfg(test)]
#[path = "forwards_tests.rs"]
mod tests;
