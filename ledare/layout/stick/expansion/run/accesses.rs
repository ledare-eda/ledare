// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The escapes from a wire's transistors' contacts and gate straps to its
//! track, and their pins' accesses. A paired join's, and a stepped via
//! stack's, are its construction's.

use buffa::EnumValue;
use constructions::Access;
use graph_rust_proto::ledare::routing::{NativeAccess, native_access, segment};
use stick_frontend::variant::Side;

use super::super::origin;
use super::nodes::ContactNode;
use super::{Expander, Plan, Taken};
use crate::contacts::layer_of;

/// Each contact that the run of `plan` takes that escapes to a via of its own
/// or one that it shares, of `nodes`, no construction's, with its side and the
/// via.
fn escaping<'p, 'a>(
    plan: &'p Plan<'_, 'a>,
    nodes: &'p [ContactNode],
) -> impl Iterator<Item = (&'p Taken<'a>, Side, &'p String)> {
    (plan.takes.taken.iter().zip(nodes).enumerate())
        .filter(|(k, _)| !plan.constructed(*k))
        .filter_map(|(_, (t, node))| Some((t, t.side?, node.via.as_ref()?)))
}

/// The access that a construction makes of `t`'s pin, whatever the lowering
/// chooses: a contact's envelope the wire's other vias, `envelope`, and the
/// construction's own, a gate strap's none.
pub(super) fn site_access(t: &Taken, envelope: &[String]) -> Access {
    if t.sd {
        Access {
            envelope: envelope.to_vec(),
            own_vias: true,
        }
    } else {
        Access::default()
    }
}

impl Expander<'_> {
    /// Makes the escapes of the run of `plan`, each to its via of `nodes`.
    pub(super) fn escapes(&mut self, plan: &Plan, nodes: &[ContactNode]) {
        let run = plan.takes.run;
        for (t, side, via) in escaping(plan, nodes) {
            let escape = format!("{}/{}.escape", run.name, t.contact.name);
            if !self.claim(&escape, t.range) {
                continue;
            }
            let direction = match side {
                Side::Up => segment::Direction::UP,
                Side::Down => segment::Direction::DOWN,
            };
            self.segment(
                &escape,
                layer_of(t.contact),
                &t.contact.name,
                via,
                direction,
                false,
                t.range,
                format!("the escape from one of {} to {}", t.set, run.words),
            );
        }
    }

    /// Makes the accesses of the run of `plan`: a contact's envelope the vias
    /// of every contact that the wire takes, of `nodes`, a gate strap's none.
    /// The envelope, which a construction's access takes with its own vias.
    pub(super) fn accesses(&mut self, plan: &Plan, nodes: &[ContactNode]) -> Vec<String> {
        let run = plan.takes.run;
        let mut envelope: Vec<String> = Vec::new();
        for (t, _, via) in escaping(plan, nodes) {
            if t.sd && !envelope.contains(via) {
                envelope.push(via.clone());
            }
        }
        for (t, side, via) in escaping(plan, nodes) {
            let access = format!("{}/{}", run.name, t.contact.name);
            if !self.claim(&access, t.range) {
                continue;
            }
            self.graph.accesses.push(NativeAccess {
                name: access.clone(),
                pin: t.contact.name.clone(),
                landing: via.clone(),
                side: EnumValue::from(match side {
                    Side::Up => native_access::Side::UP,
                    Side::Down => native_access::Side::DOWN,
                }),
                envelope: if t.sd { envelope.clone() } else { Vec::new() },
                ..Default::default()
            });
            self.accesses.push(origin(
                &access,
                t.range,
                format!("the access from {} to one of {}", run.words, t.set),
            ));
        }
        envelope
    }
}
