// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The whole-pin forwards, `forward(...)` and the members of
//! `forward_group(...)`, each resolved to the placed child's pin that it hands
//! on, through a private subcell that forwards it in turn.

use buffa::MessageField;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredPort, AuthoredSite, AuthoredWholeForward,
    authored_access_leaf,
};
use placed_rust_proto::ledare::rows::Row;
use procedural_host::{Diagnostic, Place};

use super::bound_u32;
use super::placed::intervening_subcell_for_instance;
use crate::host::Inputs;
use crate::recorder::Recorder;

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_whole_forward(
    inputs: &Inputs,
    recorder: &Recorder,
    dest_net: &str,
    instance: &str,
    child_port: &str,
    from_group: Option<&str>,
    source_desc: &str,
    place: &Place,
    errors: &mut Vec<Diagnostic>,
) -> Option<AuthoredPort> {
    let Some(placed) = recorder.placed.as_ref() else {
        errors.push(Diagnostic::at(
            place,
            format!("{source_desc} requires `place_rows` to have been called"),
        ));
        return None;
    };
    // 1. Immediate direct schematic instance placement.
    let direct_matches: Vec<(&Row, &placed_rust_proto::ledare::rows::PlacedInstance)> = placed
        .rows
        .rows
        .iter()
        .filter_map(|row| {
            row.placed_instances
                .iter()
                .find(|pi| !pi.is_subcell && pi.instance == instance)
                .map(|pi| (row, pi))
        })
        .collect();
    if direct_matches.len() > 1 {
        errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc} names instance {instance:?}, which appears in more than one placed \
                 row"
            ),
        ));
        return None;
    }
    let (placed_row, placed_inst, placed_port_name, port_meta) =
        if let [(row, pi)] = direct_matches.as_slice() {
            if !pi.checked {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{source_desc} requires a checked physical interface on child instance \
                     {instance:?}"
                    ),
                ));
                return None;
            }
            let Some(port_meta) = pi.ports.iter().find(|p| p.name == child_port) else {
                errors.push(Diagnostic::at(
                    place,
                    format!(
                        "{source_desc}: placed instance {instance:?} has no port {child_port:?} in \
                     its checked interface"
                    ),
                ));
                return None;
            };
            if port_meta.parent_net != dest_net {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc}: placed `{instance}.{child_port}` connects to {:?}, expected \
                     {dest_net:?}",
                    port_meta.parent_net
                ),
            ));
                return None;
            }
            (*row, pi.instance.as_str(), child_port, port_meta)
        } else if let Some((sub_row, sub_name)) =
            intervening_subcell_for_instance(inputs, recorder, instance)
        {
            // 2. Multi-level whole-forward chain across an intervening private subcell.
            let Some((row, pi)) = placed.rows.rows.iter().find_map(|row| {
                if row.name != sub_row {
                    return None;
                }
                row.placed_instances
                    .iter()
                    .find(|pi| pi.is_subcell && pi.instance == sub_name)
                    .map(|pi| (row, pi))
            }) else {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not \
                     declare an explicit `interface(...)` that whole-forwards \
                     `{instance}.{child_port}`"
                ),
            ));
                return None;
            };
            if !pi.checked {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not \
                     declare an explicit `interface(...)` that whole-forwards \
                     `{instance}.{child_port}`"
                ),
            ));
                return None;
            }
            let Some(port_meta) = pi.ports.iter().find(|p| p.name == dest_net) else {
                errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc} cannot whole-forward `{instance}.{child_port}` through private \
                     subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` does not expose \
                     crossing net {dest_net:?}"
                ),
            ));
                return None;
            };
            match port_meta.whole_forward.as_option() {
                Some(wf) if wf.instance == instance && wf.child_port == child_port => {
                    (row, pi.instance.as_str(), dest_net, port_meta)
                }
                Some(wf) => {
                    let other = format!("`{}.{}`", wf.instance, wf.child_port);
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` \
                         whole-forwards {dest_net:?} from {other}, not `{instance}.{child_port}`"
                        ),
                    ));
                    return None;
                }
                None => {
                    let site_keys: Vec<String> = port_meta
                        .contacts
                        .iter()
                        .filter_map(|cn| row.contacts.iter().find(|c| c.name == *cn))
                        .filter(|c| !c.site_key.is_empty())
                        .map(|c| format!("{:?}", c.site_key))
                        .collect();
                    let keys_desc = if site_keys.is_empty() {
                        "<single unnamed site>".to_string()
                    } else {
                        site_keys.join(", ")
                    };
                    let suggest = if let Some(group) = from_group {
                        format!(
                            "exclude rewritten member `{instance}.{child_port}` with \
                         `forward_group({instance:?}, {group:?}, without = [{child_port:?}])` and \
                         declare `port({dest_net:?}, contact_set({sub_row:?}, {dest_net:?}, ...))`"
                        )
                    } else {
                        format!(
                            "use `port({dest_net:?}, contact_set({sub_row:?}, {dest_net:?}, ...))` \
                         (or `placed.instance(...).port({dest_net:?}).site(...)`) instead"
                        )
                    };
                    errors.push(Diagnostic::at(
                        place,
                        format!(
                            "{source_desc} cannot whole-forward `{instance}.{child_port}` through \
                         private subcell `{sub_name}` placed in row `{sub_row}`: `{sub_name}` \
                         declares an explicit `port({dest_net:?}, ...)` (site keys: {keys_desc}), \
                         which breaks the whole-forward chain; {suggest}"
                        ),
                    ));
                    return None;
                }
            }
        } else {
            errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc} names instance {instance:?}, which is not placed in any active row \
                 of cells or private subcell"
            ),
        ));
            return None;
        };

    let mut authored_sites = Vec::with_capacity(port_meta.contacts.len());
    for cname in &port_meta.contacts {
        let Some(c) = placed_row.contacts.iter().find(|c| c.name == *cname) else {
            errors.push(Diagnostic::at(
                place,
                format!(
                    "{source_desc}: contact `{cname}` for `{placed_inst}.{placed_port_name}` was \
                     not found on row `{}`",
                    placed_row.name
                ),
            ));
            return None;
        };
        let key = if port_meta.single_unnamed_site {
            String::new()
        } else {
            c.site_key.clone()
        };
        authored_sites.push(AuthoredSite {
            key,
            optional_site: c.optional_site,
            leaves: vec![AuthoredAccessLeaf {
                label: source_desc.to_string(),
                start: bound_u32(place.call.start),
                end: bound_u32(place.call.end),
                kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                    AuthoredChildSite {
                        contact: c.name.clone(),
                        row: placed_row.name.clone(),
                        instance: placed_inst.to_string(),
                        child_port: placed_port_name.to_string(),
                        child_site_key: c.site_key.clone(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            start: bound_u32(place.call.start),
            end: bound_u32(place.call.end),
            ..Default::default()
        });
    }
    if authored_sites.is_empty() {
        errors.push(Diagnostic::at(
            place,
            format!(
                "{source_desc}: `{placed_inst}.{placed_port_name}` has no placed sites to forward"
            ),
        ));
        return None;
    }
    Some(AuthoredPort {
        name: dest_net.to_string(),
        named_sites: !port_meta.single_unnamed_site,
        sites: authored_sites,
        whole_forward: MessageField::some(AuthoredWholeForward {
            instance: instance.to_string(),
            child_port: child_port.to_string(),
            ..Default::default()
        }),
        start: bound_u32(place.call.start),
        end: bound_u32(place.call.end),
        ..Default::default()
    })
}
