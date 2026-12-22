// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! One net's external wiring graph: its nodes, its components, the paths
//! between them and the metal that a component gives on a layer.

use std::collections::{HashMap, HashSet, VecDeque};

use geometry::Rect;
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{AttachmentEvent, ComponentPath, InterfaceCheckEntry};

use crate::layer_support::ComponentLayerSupport;

/// Connected-component identifier within a single net's external wiring graph.
pub type CompId = usize;

/// One node in a net's external wiring graph.
#[derive(Clone, Debug)]
pub(super) struct GraphNode {
    pub(super) label: String,
    pub(super) kind: GraphNodeKind,
}

#[derive(Clone, Debug)]
pub(super) enum GraphNodeKind {
    ParentWire { layer: String, rect: Rect },
    ParentViaPad { layer: String, rect: Rect },
    ParentCut,
    ParentTerminal { layer: String, rect: Rect },
    ChildSite { layer: String, region: Region },
}

/// One placed checked child site transformed into cell 0's frame.
#[derive(Clone, Debug)]
pub(super) struct PlacedSiteInfo {
    pub(super) node_id: usize,
    pub(super) instance: String,
    pub(super) port: String,
    pub(super) site_key: String,
    pub(super) layer: String,
    pub(super) region: Region,
}

impl PlacedSiteInfo {
    pub(super) fn display_name(&self) -> String {
        if self.site_key.is_empty() {
            format!("{}.{}", self.instance, self.port)
        } else {
            format!("{}.{}:{}", self.instance, self.port, self.site_key)
        }
    }
}

/// One finishing shape retained strictly for single-component public-site
/// support coverage (never for attachments or bridging components).
#[derive(Clone, Debug)]
pub(super) struct FinishingShapeInfo {
    pub(super) layer: String,
    pub(super) rect: Rect,
    pub(super) origin_shape_index: Option<u32>,
}

/// Per-net verified external wiring graph after attachment resolution and
/// component computation.
///
/// Rejected via stacks (any via failing `via_landing`) have all incident edges
/// removed from `adj` and `comp_of[nid] == usize::MAX` so failed cuts/pads
/// never supply connectivity to policy coverage, `can_leave_open`, internal-net
/// checks, private-site support, or witness path reconstruction.
pub(super) struct NetGraph {
    pub(super) nodes: Vec<GraphNode>,
    pub(super) adj: Vec<Vec<usize>>,
    pub(super) comp_of: Vec<CompId>,
    pub(super) placed_sites: Vec<PlacedSiteInfo>,
    pub(super) child_site_index: HashMap<(String, String, String), usize>,
    pub(super) shape_to_nodes: HashMap<u32, Vec<usize>>,
    pub(super) finishing_shapes: Vec<FinishingShapeInfo>,
    pub(super) attachments: Vec<AttachmentEvent>,
    pub(super) landing_violations: Vec<InterfaceCheckEntry>,
}

impl NetGraph {
    /// Deterministic shortest node-label path between `src` and `dst` within
    /// the same verified connected component.
    pub(super) fn shortest_path(&self, src: usize, dst: usize) -> Option<ComponentPath> {
        let (&cs, &cd) = (self.comp_of.get(src)?, self.comp_of.get(dst)?);
        if cs == usize::MAX || cs != cd {
            return None;
        }
        if src == dst {
            return Some(ComponentPath {
                nodes: vec![self.nodes[src].label.clone()],
                ..Default::default()
            });
        }
        let mut prev: Vec<Option<usize>> = vec![None; self.nodes.len()];
        let mut visited = vec![false; self.nodes.len()];
        let mut queue = VecDeque::new();
        visited[src] = true;
        queue.push_back(src);
        while let Some(u) = queue.pop_front() {
            for &v in &self.adj[u] {
                if !visited[v] {
                    visited[v] = true;
                    prev[v] = Some(u);
                    if v == dst {
                        let mut chain = vec![dst];
                        let mut cur = dst;
                        while let Some(p) = prev[cur] {
                            chain.push(p);
                            cur = p;
                        }
                        chain.reverse();
                        return Some(ComponentPath {
                            nodes: chain
                                .into_iter()
                                .map(|id| self.nodes[id].label.clone())
                                .collect(),
                            ..Default::default()
                        });
                    }
                    queue.push_back(v);
                }
            }
        }
        None
    }

    /// Computes the same-layer planar support region of component `comp` on
    /// `layer`, including parent non-excluded conductor shapes in `comp`,
    /// finishing shapes originating from parent shapes in `comp`, and the exact
    /// transformed regions of explicitly allowed child sites in `comp`.
    pub(super) fn support_region_for_component(
        &self,
        comp: CompId,
        layer: &str,
        allowed_child_site_nodes: &HashSet<usize>,
    ) -> Region {
        let mut rects: Vec<Rect> = Vec::new();
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect, .. }
                | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
                | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                    if l == layer =>
                {
                    rects.push(*rect)
                }
                GraphNodeKind::ChildSite {
                    layer: l, region, ..
                } if l == layer && allowed_child_site_nodes.contains(&node_id) => {
                    rects.extend(region.rects());
                }
                _ => {}
            }
        }
        for fin in &self.finishing_shapes {
            if fin.layer != layer {
                continue;
            }
            if let Some(orig_idx) = fin.origin_shape_index
                && let Some(orig_nodes) = self.shape_to_nodes.get(&orig_idx)
                && orig_nodes.iter().any(|&nid| self.comp_of[nid] == comp)
            {
                rects.push(fin.rect);
            }
        }
        Region::from_rects(rects).unwrap_or_else(|_| Region::empty())
    }

    /// Picks a deterministic representative node in component `comp` on `layer`
    /// that intersects `region` (preferring an explicit child site origin when
    /// present, otherwise a parent conductor overlapping `region`).
    pub(super) fn representative_node_for_site(
        &self,
        comp: CompId,
        layer: &str,
        region: &Region,
        origin_nodes: &[usize],
    ) -> Option<usize> {
        if let Some(&nid) = origin_nodes.iter().find(|&&nid| self.comp_of[nid] == comp) {
            return Some(nid);
        }
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect, .. }
                | GraphNodeKind::ParentViaPad { layer: l, rect, .. }
                | GraphNodeKind::ParentTerminal { layer: l, rect, .. }
                    if l == layer && region.overlaps_interior_rect(rect) =>
                {
                    return Some(node_id);
                }
                _ => {}
            }
        }
        // Fallback: any node in `comp` on `layer`, or any node in `comp`.
        for (node_id, node) in self.nodes.iter().enumerate() {
            if self.comp_of[node_id] != comp {
                continue;
            }
            let same_layer = match &node.kind {
                GraphNodeKind::ParentWire { layer: l, .. }
                | GraphNodeKind::ParentViaPad { layer: l, .. }
                | GraphNodeKind::ParentTerminal { layer: l, .. }
                | GraphNodeKind::ChildSite { layer: l, .. } => l == layer,
                GraphNodeKind::ParentCut => false,
            };
            if same_layer {
                return Some(node_id);
            }
        }
        self.comp_of.iter().position(|&c| c == comp)
    }

    /// Extracts eligible same-layer support (`ParentWire`, `ParentTerminal`,
    /// placed `ChildSite`, and verified non-deferred `ParentViaPad` nodes
    /// grouped by verified external component, strictly excluding finishing
    /// shapes, forwarded copies, and failed deferred vias) on `layer` for
    /// private-site validation.
    pub(super) fn private_layer_support(&self, layer: &str) -> Option<ComponentLayerSupport> {
        let mut parent_shapes: Vec<(CompId, String, Rect)> = Vec::new();
        let mut parent_via_pads: Vec<(CompId, String, Rect)> = Vec::new();
        let mut child_sites: Vec<(CompId, usize, String, String, Region)> = Vec::new();

        for (nid, node) in self.nodes.iter().enumerate() {
            let cid = self.comp_of[nid];
            if cid == usize::MAX {
                continue;
            }
            match &node.kind {
                GraphNodeKind::ParentWire { layer: l, rect }
                | GraphNodeKind::ParentTerminal { layer: l, rect }
                    if l == layer =>
                {
                    parent_shapes.push((cid, node.label.clone(), *rect));
                }
                GraphNodeKind::ParentViaPad { layer: l, rect } if l == layer => {
                    parent_via_pads.push((cid, node.label.clone(), *rect));
                }
                _ => {}
            }
        }
        for (s_idx, site) in self.placed_sites.iter().enumerate() {
            if site.layer != layer {
                continue;
            }
            let cid = self.comp_of[site.node_id];
            if cid == usize::MAX {
                continue;
            }
            child_sites.push((
                cid,
                s_idx,
                site.instance.clone(),
                site.display_name(),
                site.region.clone(),
            ));
        }
        ComponentLayerSupport::from_parts(parent_shapes, parent_via_pads, child_sites)
    }
}

pub(super) fn add_edge(adj: &mut [Vec<usize>], u: usize, v: usize) {
    if u != v {
        adj[u].push(v);
        adj[v].push(u);
    }
}

pub(super) fn compute_components(adj: &[Vec<usize>]) -> Vec<CompId> {
    let excluded = vec![false; adj.len()];
    compute_components_excluding(adj, &excluded)
}

pub(super) fn compute_components_excluding(adj: &[Vec<usize>], excluded: &[bool]) -> Vec<CompId> {
    let mut comp_of = vec![usize::MAX; adj.len()];
    let mut next_comp = 0usize;
    let mut queue = VecDeque::new();
    for start in 0..adj.len() {
        if excluded[start] || comp_of[start] != usize::MAX {
            continue;
        }
        let cid = next_comp;
        next_comp += 1;
        comp_of[start] = cid;
        queue.push_back(start);
        while let Some(u) = queue.pop_front() {
            for &v in &adj[u] {
                if !excluded[v] && comp_of[v] == usize::MAX {
                    comp_of[v] = cid;
                    queue.push_back(v);
                }
            }
        }
    }
    comp_of
}
