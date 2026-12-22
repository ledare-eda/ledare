// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of a port's access expressions ([`Checker::check_access_expr`]):
//! runs, their parts at an edge and between joins, and placed blocks' sites.

use std::collections::BTreeSet;

use crate::document::Span;
use crate::facts::DeviceKind;
use crate::variant::*;

use super::Checker;

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;

impl<'a> Checker<'a> {
    /// Check a `site("X1.vdd"[, "key"])` reference. When `expected_net` is
    /// `Some`, verify that `X1.vdd` connects to that net in the schematic.
    pub(super) fn check_site_pin(
        &mut self,
        pin: &PinEntry,
        expected_net: Option<&str>,
        range: Span,
    ) {
        let Some(dev) = self.facts.devices.get(&pin.device) else {
            self.fail(
                range,
                format!(
                    "{} names unknown instance {:?}: not a device or block instance of the \
                     schematic",
                    pin.code(),
                    pin.device
                ),
            );
            return;
        };
        if dev.kind != DeviceKind::Instance {
            self.fail(
                range,
                format!(
                    "{} names {}, not a placed block instance: device terminals have no layout \
                     sites",
                    pin.code(),
                    dev.kind.what()
                ),
            );
            return;
        }
        let Some(net) = dev.net(&pin.terminal) else {
            self.fail(
                range,
                format!(
                    "{} names unknown port {:?} on instance {:?}",
                    pin.code(),
                    pin.terminal,
                    pin.device
                ),
            );
            return;
        };
        if let Some(expected) = expected_net
            && net != expected
        {
            self.fail(
                range,
                format!(
                    "{} connects to net {:?}, not port net {:?}",
                    pin.code(),
                    net,
                    expected
                ),
            );
        }
        let rows = self.placed_cell_instance_rows(&pin.device);
        if rows.is_empty() {
            if let Some((row_id, sub)) = self.intervening_subcell_for_instance(&pin.device) {
                let row_name = self.name(row_id);
                let keys_hint = self
                    .subcell_site_keys_hint(sub, net)
                    .map(|keys| format!(" (available site keys on {net:?}: {keys})"))
                    .unwrap_or_default();
                self.fail(
                    range,
                    format!(
                        "{} cannot reach through private subcell `{sub}` placed in {row_name} to \
                         inner instance {:?}: address the private cut via `contact_set({row_name}, \
                         {net:?}, ...)`{keys_hint}",
                        pin.code(),
                        pin.device
                    ),
                );
            } else {
                self.fail(
                    range,
                    format!(
                        "{} names instance {:?}, which is not placed in any active row of cells",
                        pin.code(),
                        pin.device
                    ),
                );
            }
        } else if rows.len() > 1 {
            self.fail(
                range,
                format!(
                    "{} names instance {:?}, which appears in more than one active row of cells",
                    pin.code(),
                    pin.device
                ),
            );
        }
    }

    /// Check a `between_joins` endpoint against `run`.
    /// Whether two `between_joins` endpoints on `run` name the exact same
    /// target (e.g. the same column twice, a column and its via on `run`, the
    /// same track/rail twice, the same contact/gate selector twice, or the
    /// same join label twice).
    fn same_between_endpoint(&self, run: Id, a: &JoinEndpoint, b: &JoinEndpoint) -> bool {
        self.v.same_join_endpoint(run, a, b)
    }

    fn check_join_endpoint(&mut self, run: Id, run_net: &str, ep: &JoinEndpoint) {
        let run_is_col = matches!(self.v.thing(run).def, Def::Column(_));
        let run_is_wire = matches!(self.v.thing(run).def, Def::Wire(_));
        let run_is_rail = matches!(self.v.thing(run).def, Def::Rail(_));
        let run_is_strap = matches!(self.v.thing(run).def, Def::Strap(_));
        match ep {
            JoinEndpoint::Thing(id, range) => match &self.v.thing(*id).def {
                Def::Track(_) => {
                    if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a track, which can only stop a \
                                 column, not {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.joined(run, *id) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which {} does not cross",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Column(col) => {
                    if col.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                col.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot stop at column {}",
                                self.name(run),
                                self.name(*id)
                            ),
                        );
                    } else if !self.v.run_lists_column(run, *id) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which {} does not join",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Wire(w) => {
                    if w.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                w.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a wire, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.v.run_lists_column(*id, run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which does not join {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Rail(r) => {
                    if r.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                r.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        if !self.joined(run, *id) {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} references {}, which {} does not join",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_strap {
                        let lands = self
                            .v
                            .strap_of(run)
                            .joins
                            .iter()
                            .flat_map(Item::joins)
                            .any(|j| matches!(j, StrapJoin::Rail(l) if l.rail == *id));
                        if !lands {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} references {}, which {} does not land on",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a rail, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Strap(_) => {
                    let s = self.v.strap_of(*id);
                    if s.net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                s.net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if !run_is_col {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` endpoint {} is a strap, which cannot stop {}",
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    } else if !self.v.run_lists_column(*id, run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} references {}, which does not join {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Via(v) => {
                    if self.v.column(v.column).net != run_net {
                        self.fail(
                            *range,
                            format!(
                                "{} is on net {:?}, not {:?} like {}",
                                self.name(*id),
                                self.v.column(v.column).net,
                                run_net,
                                self.name(run)
                            ),
                        );
                    } else if run_is_col {
                        if v.column != run {
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} cannot use via {}, which belongs to \
                                     {}, not {}",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(v.column),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_wire || run_is_rail {
                        if v.of != Some(run) {
                            let (_, owner) = self.v.via_owner(*id);
                            self.fail(
                                *range,
                                format!(
                                    "`between_joins` on {} cannot use via {}, which belongs to \
                                     {owner}, not {}",
                                    self.name(run),
                                    self.name(*id),
                                    self.name(run)
                                ),
                            );
                        }
                    } else if run_is_strap && !self.v.strap_owns_via(run, *id) {
                        let (_, owner) = self.v.via_owner(*id);
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot use via {}, which belongs to \
                                 {owner}, not {}",
                                self.name(run),
                                self.name(*id),
                                self.name(run)
                            ),
                        );
                    }
                }
                Def::Row(_)
                | Def::Cells(_)
                | Def::Resistors(_)
                | Def::Capacitors(_)
                | Def::CapacitorUnits(_)
                | Def::Diodes(_) => {}
                other => {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` endpoint {} is a {}, which cannot stop a run",
                            self.name(*id),
                            other.word()
                        ),
                    );
                }
            },
            JoinEndpoint::JoinLabel {
                name,
                def_range,
                range,
            } => {
                if let Some((owner_id, owner_desc)) = self.v.join_label_owner(*def_range) {
                    if owner_id != Some(run) {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} cannot use join `{name}`, which belongs to \
                                 {owner_desc}, not {}",
                                self.name(run),
                                self.name(run)
                            ),
                        );
                    }
                } else {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` on {} cannot use join `{name}`, which does not \
                             belong to {}",
                            self.name(run),
                            self.name(run)
                        ),
                    );
                }
            }
            JoinEndpoint::ContactSet(set) => {
                if set.net != run_net {
                    self.fail(
                        set.range,
                        format!(
                            "this `contact_set` is on net {:?}, not {:?} like {}",
                            set.net,
                            run_net,
                            self.name(run)
                        ),
                    );
                } else {
                    self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                }
            }
            JoinEndpoint::Gate { of, net, range, .. } => {
                if net != run_net {
                    self.fail(
                        *range,
                        format!(
                            "this `gate` is on net {:?}, not {:?} like {}",
                            net,
                            run_net,
                            self.name(run)
                        ),
                    );
                } else {
                    self.set(*of, net, true, None, *range);
                }
            }
        }
    }

    /// Check an access expression for port `port_name`.
    pub(super) fn check_access_expr(&mut self, port_name: &str, expr: &AccessExpr) {
        match expr {
            AccessExpr::Run { id, range } => {
                if let Some(net) = self.v.conductor_net(*id)
                    && net != port_name
                {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*id),
                            net,
                            port_name
                        ),
                    );
                }
                if let Def::Column(column) = &self.v.thing(*id).def
                    && let Some(landings) = self.ix.landings.get(id)
                    && !landings.is_empty()
                {
                    let lines: BTreeSet<Id> = landings.iter().map(|&(l, ..)| l).collect();
                    let stations: BTreeSet<(bool, usize)> = lines
                        .iter()
                        .map(|&l| match self.ix.aligned_rail_group(l) {
                            Some(g) => (true, g),
                            None => (false, l.0 as usize),
                        })
                        .collect();
                    let edges = column.to.iter().collect::<BTreeSet<_>>().len();
                    if lines.len() >= 2 && stations.len() + edges < 2 {
                        self.fail(
                            *range,
                            format!(
                                "{} has no height: its joins stand at one aligned height and it \
                                 runs on to no edge",
                                self.name(*id)
                            ),
                        );
                    }
                }
            }
            AccessExpr::EdgePart { run, edge, range }
            | AccessExpr::RunAtEnd { run, edge, range } => {
                let func = if matches!(expr, AccessExpr::EdgePart { .. }) {
                    "edge_part"
                } else {
                    "run_at_end"
                };
                if let Some(net) = self.v.conductor_net(*run)
                    && net != port_name
                {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*run),
                            net,
                            port_name
                        ),
                    );
                }
                let (valid_edges, reached): (&[Edge], &[Edge]) = match &self.v.thing(*run).def {
                    Def::Wire(w) => (&[Edge::Left, Edge::Right], w.to.as_slice()),
                    Def::Rail(r) => (&[Edge::Left, Edge::Right], r.to.as_slice()),
                    Def::Column(c) => (&[Edge::Top, Edge::Bottom], c.to.as_slice()),
                    Def::Strap(_) => {
                        self.fail(
                            *range,
                            format!(
                                "`{func}` cannot select an edge of strap {}: straps do not run \
                                 to cell edges",
                                self.name(*run)
                            ),
                        );
                        return;
                    }
                    _ => (&[], &[]),
                };
                if !valid_edges.contains(edge) {
                    self.fail(
                        *range,
                        format!(
                            "`{func}` edge {edge:?} does not match the direction of {}",
                            self.name(*run)
                        ),
                    );
                } else if !reached.contains(edge) {
                    self.fail(
                        *range,
                        format!(
                            "{} does not reach the {edge:?} edge: add {edge:?} to its `to` edges \
                             or select a part of the run that exists",
                            self.name(*run)
                        ),
                    );
                }
            }
            AccessExpr::BetweenJoins {
                run,
                first,
                last,
                range,
            } => {
                let Some(net) = self.v.conductor_net(*run).map(str::to_string) else {
                    return;
                };
                if net != port_name {
                    self.fail(
                        *range,
                        format!(
                            "{} carries net {:?}, not port {:?}",
                            self.name(*run),
                            net,
                            port_name
                        ),
                    );
                }
                self.check_join_endpoint(*run, &net, first);
                self.check_join_endpoint(*run, &net, last);
                if self.same_between_endpoint(*run, first, last) {
                    self.fail(
                        *range,
                        format!(
                            "`between_joins` on {} requires two distinct endpoints, not the same \
                             endpoint twice",
                            self.name(*run)
                        ),
                    );
                } else if let Def::Column(_) = &self.v.thing(*run).def
                    && let (JoinEndpoint::Thing(a, _), JoinEndpoint::Thing(b, _)) =
                        (first.as_ref(), last.as_ref())
                {
                    let line_of = |id: Id| -> Id {
                        match &self.v.thing(id).def {
                            Def::Via(v) => v.of.unwrap_or(id),
                            _ => id,
                        }
                    };
                    let la = line_of(*a);
                    let lb = line_of(*b);
                    if la != lb
                        && let Some(g) = self.ix.aligned_rail_group(la)
                        && self.ix.aligned_rail_group(lb) == Some(g)
                    {
                        self.fail(
                            *range,
                            format!(
                                "`between_joins` on {} between {} and {} has no piece between \
                                 them: they stand at one aligned height",
                                self.name(*run),
                                self.name(*a),
                                self.name(*b),
                            ),
                        );
                    }
                }
            }
            AccessExpr::Site { pin, range } => {
                self.check_site_pin(pin, Some(port_name), *range);
            }
            AccessExpr::ContactSet(set) => {
                if !matches!(self.v.thing(set.of.band).def, Def::Cells(_)) {
                    self.fail(
                        set.range,
                        format!(
                            "`contact_set` in port {port_name:?} access references {} ({}), not a \
                             row of cells: `contact_set` in port access only selects a placed \
                             block or private subcell site",
                            self.name(set.of.band),
                            self.v.thing(set.of.band).def.word()
                        ),
                    );
                } else if set.net != port_name {
                    self.fail(
                        set.range,
                        format!(
                            "this `contact_set` is on net {:?}, not port {:?}",
                            set.net, port_name
                        ),
                    );
                } else {
                    self.set(set.of, &set.net, false, set.pins.as_ref(), set.range);
                }
            }
            AccessExpr::Union { items, .. } => {
                for item in items {
                    self.check_access_expr(port_name, item);
                }
            }
        }
    }
}
