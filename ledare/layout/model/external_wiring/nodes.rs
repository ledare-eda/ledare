// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Collecting the nodes of one net's external wiring graph: the parent's
//! wires, terminals, via pads and cuts, and the sites of its placed children.

use std::collections::{BTreeMap, HashMap, HashSet};

use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    ContributionKind, InterfacePort, LayerOwnership, RunContribution, Site,
};

use crate::PlacedChildInput;
use crate::choices::terminal_endpoints;
use crate::context::WiringContext;
use crate::net_graph::{GraphNode, GraphNodeKind, PlacedSiteInfo};
use crate::rules::pi_rect_checked;
use crate::via_landings::ViaGroup;

/// The nodes of one net, with the lookups that find the edges between them.
#[derive(Default)]
pub(super) struct NetNodes {
    /// Every node, by its id.
    pub(super) all: Vec<GraphNode>,
    pub(super) shape_to_nodes: HashMap<u32, Vec<usize>>,
    /// Parent via stacks by `(scope, via_name)`.
    pub(super) via_groups: BTreeMap<(String, String), ViaGroup>,
    /// Parent conductor nodes indexed by layer for parent-to-parent connectivity.
    pub(super) parent_conductors_by_layer: BTreeMap<String, Vec<(usize, Rect)>>,
    /// Parent wire/terminal nodes ONLY (excluding via pads!) for same-layer site joins.
    pub(super) wire_terminal_by_layer: BTreeMap<String, Vec<(usize, Rect)>>,
    /// Parent cuts for parent-to-parent cut connectivity.
    pub(super) parent_cuts: Vec<(usize, String, Rect)>,
    pub(super) placed_sites: Vec<PlacedSiteInfo>,
    /// Indices into `placed_sites` by `(instance, port, site_key)`.
    pub(super) child_site_index: HashMap<(String, String, String), usize>,
    /// Indices into `placed_sites` by layer.
    pub(super) sites_by_layer: BTreeMap<String, Vec<usize>>,
}

impl NetNodes {
    /// Collects the nodes of `net`: parent non-excluded wires, terminals, via
    /// pads, and cuts (excluding forwarded copies and finishing shapes), and
    /// one node per placed checked child site.
    pub(super) fn collect(net: &str, context: &WiringContext<'_>) -> Self {
        let mut found = Self::default();
        let seen_contrib_shapes = found.add_contributions(net, context);
        found.add_uncovered_ownership(net, context, seen_contrib_shapes);
        found.add_terminal_pieces(net, context);
        found.add_child_sites(net, context);
        found
    }

    /// Collects pre-union parent contributions from `run_contributions`,
    /// excluding forwarded copies and finishing additions. Returns the shapes
    /// that they cover.
    fn add_contributions(&mut self, net: &str, context: &WiringContext<'_>) -> HashSet<u32> {
        let mut seen_contrib_shapes: HashSet<u32> = HashSet::new();
        for rc in &context.input.drawing_bindings.run_contributions {
            if rc.net != net || context.excluded_finishing_shapes.contains(&rc.shape_index) {
                continue;
            }
            let kind = rc
                .kind
                .as_known()
                .unwrap_or(ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED);
            if matches!(
                kind,
                ContributionKind::CONTRIBUTION_FORWARDED_COPY
                    | ContributionKind::CONTRIBUTION_RELAXED_STRIP
                    | ContributionKind::CONTRIBUTION_END_PAD
                    | ContributionKind::CONTRIBUTION_NOTCH_FILL
            ) {
                continue;
            }
            let Some(rect) = pi_rect_checked(rc.rect.as_option()) else {
                continue;
            };
            seen_contrib_shapes.insert(rc.shape_index);
            self.add_contribution(rc, kind, rect, context);
        }
        seen_contrib_shapes
    }

    fn add_contribution(
        &mut self,
        rc: &RunContribution,
        kind: ContributionKind,
        rect: Rect,
        context: &WiringContext<'_>,
    ) {
        let rules = &context.rules;
        let ownership = &context.ownership_by_shape;
        match kind {
            ContributionKind::CONTRIBUTION_VIA_CUT if rules.is_cut(&rc.layer) => {
                let via_key = resolve_via_key(rc.shape_index, &rc.scope, true, false, ownership);
                self.add_via_cut(rc.shape_index, via_key, &rc.layer, rect);
            }
            ContributionKind::CONTRIBUTION_VIA_PAD if rules.is_conductor(&rc.layer) => {
                let via_key = resolve_via_key(rc.shape_index, &rc.scope, false, true, ownership);
                self.add_via_pad(rc.shape_index, via_key, &rc.layer, rect);
            }
            ContributionKind::CONTRIBUTION_WIRE
            | ContributionKind::CONTRIBUTION_KIND_UNSPECIFIED
                if rules.is_conductor(&rc.layer) =>
            {
                let run_tag = if !rc.run_id.is_empty() {
                    rc.run_id.as_str()
                } else {
                    rc.contribution_id.as_str()
                };
                self.add_wire(rc.shape_index, run_tag, &rc.layer, rect);
            }
            ContributionKind::CONTRIBUTION_TERMINAL => {
                self.add_terminal(rc.shape_index, &rc.run_id, &rc.layer, rect);
            }
            _ => {}
        }
    }

    /// Includes any non-excluded `LayerOwnership` shapes not already covered by
    /// `run_contributions` (defensive for synthetic test bindings).
    fn add_uncovered_ownership(
        &mut self,
        net: &str,
        context: &WiringContext<'_>,
        mut seen_contrib_shapes: HashSet<u32>,
    ) {
        for lo in &context.input.drawing_bindings.layer_ownership {
            if lo.net != net
                || context.excluded_finishing_shapes.contains(&lo.shape_index)
                || context.pure_forwarded_copy_shapes.contains(&lo.shape_index)
                || seen_contrib_shapes.contains(&lo.shape_index)
            {
                continue;
            }
            let Some(rect) = pi_rect_checked(lo.rect.as_option()) else {
                continue;
            };
            seen_contrib_shapes.insert(lo.shape_index);
            let via_key = |what: &str| {
                let via_name = if !lo.via_name.is_empty() {
                    lo.via_name.clone()
                } else {
                    format!("{what}:{}", lo.shape_index)
                };
                (lo.scope.clone(), via_name)
            };
            if lo.is_via_cut && context.rules.is_cut(&lo.layer) {
                self.add_via_cut(lo.shape_index, via_key("cut"), &lo.layer, rect);
            } else if lo.is_via_pad && context.rules.is_conductor(&lo.layer) {
                self.add_via_pad(lo.shape_index, via_key("pad"), &lo.layer, rect);
            } else if !lo.is_via_cut && !lo.is_via_pad && context.rules.is_conductor(&lo.layer) {
                self.add_wire(lo.shape_index, &lo.owner_id, &lo.layer, rect);
            }
        }
    }

    /// Ensures every physical parent `TerminalPiece` on `net` has a node.
    fn add_terminal_pieces(&mut self, net: &str, context: &WiringContext<'_>) {
        for tp in &context.input.drawing_bindings.terminal_pieces {
            if tp.net != net || context.excluded_finishing_shapes.contains(&tp.shape_index) {
                continue;
            }
            if self.shape_to_nodes.contains_key(&tp.shape_index) {
                continue;
            }
            let Some(rect) = pi_rect_checked(tp.rect.as_option()) else {
                continue;
            };
            let ep_label = terminal_endpoints(tp).join(",");
            self.add_terminal(tp.shape_index, &ep_label, &tp.layer, rect);
        }
    }

    /// Creates one node per placed checked child `(instance, port, site_key)`
    /// connected to `net` (including optional sites; never adding internal
    /// edges between different sites or pins of the child).
    fn add_child_sites(&mut self, net: &str, context: &WiringContext<'_>) {
        for child in context.children_by_inst.values() {
            for cport in &child.interface.ports {
                if context.net_of_pin(child.instance, &cport.name) != Some(net) {
                    continue;
                }
                for site in &cport.sites {
                    self.add_child_site(child, cport, site);
                }
            }
        }
    }

    fn add_child_site(&mut self, child: &PlacedChildInput<'_>, cport: &InterfacePort, site: &Site) {
        let Some(proto_reg) = site.region.as_option() else {
            return;
        };
        let Ok(local_reg) = Region::from_proto_normalized(proto_reg) else {
            return;
        };
        let Ok(transformed_reg) = local_reg.transform(&child.transform) else {
            return;
        };
        if transformed_reg.is_empty() {
            return;
        }
        let inst_name = child.instance;
        let label = if site.key.is_empty() {
            format!("site:{inst_name}.{}@{}", cport.name, site.layer)
        } else {
            format!(
                "site:{inst_name}.{}:{}@{}",
                cport.name, site.key, site.layer
            )
        };
        let nid = self.add_node(
            label,
            GraphNodeKind::ChildSite {
                layer: site.layer.clone(),
                region: transformed_reg.clone(),
            },
        );
        let site_idx = self.placed_sites.len();
        self.placed_sites.push(PlacedSiteInfo {
            node_id: nid,
            instance: inst_name.to_string(),
            port: cport.name.clone(),
            site_key: site.key.clone(),
            layer: site.layer.clone(),
            region: transformed_reg,
        });
        self.child_site_index.insert(
            (inst_name.to_string(), cport.name.clone(), site.key.clone()),
            site_idx,
        );
        self.sites_by_layer
            .entry(site.layer.clone())
            .or_default()
            .push(site_idx);
    }

    fn add_via_cut(
        &mut self,
        shape_index: u32,
        via_key: (String, String),
        layer: &str,
        rect: Rect,
    ) {
        let label = format!("via_cut:{}:{layer}", via_key.1);
        let nid = self.add_shape_node(shape_index, label, GraphNodeKind::ParentCut);
        self.parent_cuts.push((nid, layer.to_string(), rect));
        let vg = self.via_groups.entry(via_key).or_default();
        vg.cuts.push((nid, layer.to_string(), rect));
    }

    fn add_via_pad(
        &mut self,
        shape_index: u32,
        via_key: (String, String),
        layer: &str,
        rect: Rect,
    ) {
        let kind = GraphNodeKind::ParentViaPad {
            layer: layer.to_string(),
            rect,
        };
        let label = format!("via_pad:{}:{layer}", via_key.1);
        let nid = self.add_shape_node(shape_index, label, kind);
        self.parent_conductors_by_layer
            .entry(layer.to_string())
            .or_default()
            .push((nid, rect));
        let vg = self.via_groups.entry(via_key).or_default();
        vg.pads_by_layer
            .entry(layer.to_string())
            .or_default()
            .push((nid, rect));
    }

    fn add_wire(&mut self, shape_index: u32, run: &str, layer: &str, rect: Rect) {
        let kind = GraphNodeKind::ParentWire {
            layer: layer.to_string(),
            rect,
        };
        let nid = self.add_shape_node(shape_index, format!("wire:{run}:{layer}"), kind);
        self.index_wire_or_terminal(nid, layer, rect);
    }

    fn add_terminal(&mut self, shape_index: u32, name: &str, layer: &str, rect: Rect) {
        let kind = GraphNodeKind::ParentTerminal {
            layer: layer.to_string(),
            rect,
        };
        let nid = self.add_shape_node(shape_index, format!("terminal:{name}:{layer}"), kind);
        self.index_wire_or_terminal(nid, layer, rect);
    }

    fn index_wire_or_terminal(&mut self, nid: usize, layer: &str, rect: Rect) {
        for by_layer in [
            &mut self.parent_conductors_by_layer,
            &mut self.wire_terminal_by_layer,
        ] {
            by_layer
                .entry(layer.to_string())
                .or_default()
                .push((nid, rect));
        }
    }

    /// Adds a node for the parent's shape `shape_index`, returning its id.
    fn add_shape_node(&mut self, shape_index: u32, label: String, kind: GraphNodeKind) -> usize {
        let nid = self.add_node(label, kind);
        self.shape_to_nodes
            .entry(shape_index)
            .or_default()
            .push(nid);
        nid
    }

    fn add_node(&mut self, label: String, kind: GraphNodeKind) -> usize {
        self.all.push(GraphNode { label, kind });
        self.all.len() - 1
    }
}

fn resolve_via_key(
    shape_index: u32,
    scope: &str,
    want_cut: bool,
    want_pad: bool,
    ownership_by_shape: &HashMap<u32, Vec<&LayerOwnership>>,
) -> (String, String) {
    if let Some(entries) = ownership_by_shape.get(&shape_index)
        && let Some(lo) = entries
            .iter()
            .find(|lo| (want_cut && lo.is_via_cut) || (want_pad && lo.is_via_pad))
            .or_else(|| entries.first())
    {
        let name = if !lo.via_name.is_empty() {
            lo.via_name.clone()
        } else if !lo.owner_id.is_empty() {
            lo.owner_id.clone()
        } else {
            format!("shape:{shape_index}")
        };
        return (lo.scope.clone(), name);
    }
    (scope.to_string(), format!("shape:{shape_index}"))
}
