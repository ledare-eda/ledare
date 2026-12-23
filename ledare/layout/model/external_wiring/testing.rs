// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Synthetic PDKs, trees, modules, interfaces and drawing bindings for the
//! unit tests.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, Geometry as CellGeometry, Library, Rect as ProtoRect, Shape, cell,
};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Connection, Instance, Module, Netlist, Port, module};
use geometry::Rect;
use pdk_rust_proto::ledare::{Cut, Layer, LayoutRules, Pdk, Rule};
use physical_interface::region::Region;
use physical_interface_rust_proto::ledare::{
    ConnectForm, ConnectRequirement, ContributionKind, DrawingBindings, FinishingKind,
    FinishingProvenance, ForwardedCopy, InterfacePin, InterfacePort, LayerOwnership,
    PhysicalInterface, PinOrigin, Requirement, RequirementOrigin, RunContribution, TerminalPiece,
    WholeForwardRequirement, requirement, requirement_origin,
};

pub(super) fn rect_pb(x0: i64, y0: i64, x1: i64, y1: i64) -> ProtoRect {
    ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

pub(super) fn reg(rects: &[(i64, i64, i64, i64)]) -> Region {
    Region::from_rects(
        rects
            .iter()
            .map(|&(x0, y0, x1, y1)| Rect::new(x0, y0, x1, y1)),
    )
    .unwrap()
}

/// Synthetic PDK with asymmetric cut enclosures (`sides = 20, ends = 50`) and
/// `min_width_nm = 200` on `m1..m4` for clean exact-coordinate geometry tests.
pub(super) fn test_pdk() -> Pdk {
    let metal = |name: &str| Layer {
        name: name.to_string(),
        min_width_nm: 200,
        ..Default::default()
    };
    let enc = |layer: &str, cut: &str, sides: i64, ends: i64| Rule {
        layer: layer.to_string(),
        other: cut.to_string(),
        enclosure_nm: Some(sides),
        end_enclosure_nm: Some(ends),
        ..Default::default()
    };
    Pdk {
        name: "test_pdk".to_string(),
        layout: MessageField::some(LayoutRules {
            metals: vec![
                "m1".to_string(),
                "m2".to_string(),
                "m3".to_string(),
                "m4".to_string(),
            ],
            layers: vec![
                Layer {
                    name: "diff".to_string(),
                    min_width_nm: 150,
                    ..Default::default()
                },
                Layer {
                    name: "tap".to_string(),
                    min_width_nm: 150,
                    ..Default::default()
                },
                Layer {
                    name: "poly".to_string(),
                    min_width_nm: 150,
                    ..Default::default()
                },
                metal("m1"),
                metal("m2"),
                metal("m3"),
                metal("m4"),
            ],
            cuts: vec![
                Cut {
                    name: "contact".to_string(),
                    below: vec!["diff".to_string(), "tap".to_string(), "poly".to_string()],
                    above: "m1".to_string(),
                    ..Default::default()
                },
                Cut {
                    name: "via1".to_string(),
                    below: vec!["m1".to_string()],
                    above: "m2".to_string(),
                    ..Default::default()
                },
                Cut {
                    name: "via2".to_string(),
                    below: vec!["m2".to_string()],
                    above: "m3".to_string(),
                    ..Default::default()
                },
                Cut {
                    name: "via3".to_string(),
                    below: vec!["m3".to_string()],
                    above: "m4".to_string(),
                    ..Default::default()
                },
            ],
            rules: vec![
                enc("diff", "contact", 20, 20),
                enc("tap", "contact", 20, 20),
                enc("poly", "contact", 20, 20),
                enc("m1", "contact", 10, 40),
                enc("m1", "via1", 20, 50),
                enc("m2", "via1", 20, 50),
                enc("m2", "via2", 20, 50),
                enc("m3", "via2", 20, 50),
                enc("m3", "via3", 20, 50),
                enc("m4", "via3", 20, 50),
            ],
            ..Default::default()
        }),
        ..Default::default()
    }
}

pub(super) fn tree_with_shapes(shapes: Vec<Shape>) -> Tree {
    let lib = Library {
        top: "top".to_string(),
        pdk: "test_pdk".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(CellGeometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Tree::read(lib.encode_to_vec()).unwrap()
}

pub(super) fn mk_shape(
    layer: &str,
    net: &str,
    r: (i64, i64, i64, i64),
    relaxed_strip: bool,
) -> Shape {
    Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
        relaxed_strip,
        ..Default::default()
    }
}

pub(super) fn mk_pin(
    key: &str,
    layer: &str,
    rects: &[(i64, i64, i64, i64)],
    optional_pin: bool,
    origins: Vec<(&str, &str, &str)>,
) -> InterfacePin {
    InterfacePin {
        key: key.to_string(),
        layer: layer.to_string(),
        region: MessageField::some(reg(rects).to_proto()),
        optional_pin,
        origins: origins
            .into_iter()
            .map(|(inst, port, sk)| PinOrigin {
                instance: inst.to_string(),
                port: port.to_string(),
                pin_key: sk.to_string(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

pub(super) fn mk_port(name: &str, can_leave_open: bool, pins: Vec<InterfacePin>) -> InterfacePort {
    let single_unnamed_pin = pins.len() == 1 && pins[0].key.is_empty();
    InterfacePort {
        name: name.to_string(),
        can_leave_open,
        single_unnamed_pin,
        pins,
        ..Default::default()
    }
}

pub(super) fn mk_connect(port: &str, form: ConnectForm, keys: &[&str]) -> Requirement {
    Requirement {
        port: port.to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(form),
            pin_keys: keys.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub(super) fn mk_whole_forward(
    port: &str,
    inst: &str,
    child_port: &str,
    keys: &[&str],
) -> Requirement {
    Requirement {
        port: port.to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Child(Box::new(
                physical_interface_rust_proto::ledare::ChildRequirementOrigin {
                    instance: inst.to_string(),
                    child_port: child_port.to_string(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: inst.to_string(),
                child_port: child_port.to_string(),
                pin_keys: keys.iter().map(|s| (*s).to_string()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

pub(super) fn mk_iface(
    ports: Vec<InterfacePort>,
    requirements: Vec<Requirement>,
) -> PhysicalInterface {
    PhysicalInterface {
        format_version: 1,
        semantics_version: 1,
        ports,
        requirements,
        ..Default::default()
    }
}

pub(super) fn mk_module(ports: &[&str], instances: &[(&str, &[(&str, &str)])]) -> Module {
    Module {
        name: "top".to_string(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: (*p).to_string(),
                ..Default::default()
            })
            .collect(),
        body: Some(module::Body::Netlist(Box::new(Netlist {
            instances: instances
                .iter()
                .map(|(name, conns)| Instance {
                    name: (*name).to_string(),
                    module: "child".to_string(),
                    connections: conns
                        .iter()
                        .map(|(cp, net)| Connection {
                            port: (*cp).to_string(),
                            net: (*net).to_string(),
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Builder for parent `DrawingBindings` + cell-0 `Shape` list keeping
/// `shape_index` exact.
#[derive(Default)]
pub(super) struct ParentBuilder {
    pub(super) shapes: Vec<Shape>,
    pub(super) db: DrawingBindings,
    pub(super) next_id: usize,
}

impl ParentBuilder {
    fn next_cid(&mut self) -> String {
        let id = self.next_id;
        self.next_id += 1;
        format!("c:{id}")
    }

    pub(super) fn add_wire(&mut self, layer: &str, net: &str, r: (i64, i64, i64, i64)) -> u32 {
        let idx = self.shapes.len() as u32;
        self.shapes.push(mk_shape(layer, net, r, false));
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid.clone(),
            run_id: format!("w:{idx}"),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            ..Default::default()
        });
        self.db.layer_ownership.push(LayerOwnership {
            layer: layer.to_string(),
            net: net.to_string(),
            owner_id: format!("w:{idx}"),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_via_cut(
        &mut self,
        via_name: &str,
        cut_layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        self.add_scoped_via_cut("", via_name, cut_layer, net, r)
    }

    pub(super) fn add_scoped_via_cut(
        &mut self,
        scope: &str,
        via_name: &str,
        cut_layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let idx = self.shapes.len() as u32;
        self.shapes.push(mk_shape(cut_layer, net, r, false));
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid,
            scope: scope.to_string(),
            layer: cut_layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
            ..Default::default()
        });
        self.db.layer_ownership.push(LayerOwnership {
            layer: cut_layer.to_string(),
            net: net.to_string(),
            owner_id: via_name.to_string(),
            via_name: via_name.to_string(),
            scope: scope.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            is_via_cut: true,
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_via_pad(
        &mut self,
        via_name: &str,
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        self.add_scoped_via_pad("", via_name, layer, net, r)
    }

    pub(super) fn add_scoped_via_pad(
        &mut self,
        scope: &str,
        via_name: &str,
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let idx = self.shapes.len() as u32;
        self.shapes.push(mk_shape(layer, net, r, false));
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid,
            scope: scope.to_string(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD),
            ..Default::default()
        });
        self.db.layer_ownership.push(LayerOwnership {
            layer: layer.to_string(),
            net: net.to_string(),
            owner_id: via_name.to_string(),
            via_name: via_name.to_string(),
            scope: scope.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            is_via_pad: true,
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_terminal(
        &mut self,
        piece_id: &str,
        endpoints: &[&str],
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let idx = self.shapes.len() as u32;
        self.shapes.push(mk_shape(layer, net, r, false));
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid,
            run_id: piece_id.to_string(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
            ..Default::default()
        });
        self.db.terminal_pieces.push(TerminalPiece {
            piece_id: piece_id.to_string(),
            owner: piece_id.to_string(),
            terminal: "t".to_string(),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            endpoints: endpoints.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_forwarded_copy(
        &mut self,
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let idx = self.shapes.len() as u32;
        self.shapes.push(mk_shape(layer, net, r, false));
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid,
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_forwarded_copy_origin(
        &mut self,
        origin: (&str, &str, &str),
        parent: (&str, &str),
        layer: &str,
        r: (i64, i64, i64, i64),
    ) -> u32 {
        let (instance, child_port, child_pin_key) = origin;
        let (parent_port, parent_pin_key) = parent;
        let idx = self.add_forwarded_copy(layer, parent_port, r);
        let pin_idx = self.db.forwarded_copies.len() as u32;
        self.db.forwarded_copies.push(ForwardedCopy {
            instance: instance.to_string(),
            child_port: child_port.to_string(),
            child_pin_key: child_pin_key.to_string(),
            parent_port: parent_port.to_string(),
            parent_pin_key: parent_pin_key.to_string(),
            layer: layer.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            pin_index: pin_idx,
            region: MessageField::some(reg(&[r]).to_proto()),
            ..Default::default()
        });
        idx
    }

    pub(super) fn add_finishing(
        &mut self,
        kind: FinishingKind,
        layer: &str,
        net: &str,
        r: (i64, i64, i64, i64),
        origin_shape_index: Option<u32>,
    ) -> u32 {
        let idx = self.shapes.len() as u32;
        let is_relaxed = kind == FinishingKind::FINISHING_RELAXED_STRIP;
        self.shapes.push(mk_shape(layer, net, r, is_relaxed));
        let contrib_kind = match kind {
            FinishingKind::FINISHING_RELAXED_STRIP => ContributionKind::CONTRIBUTION_RELAXED_STRIP,
            FinishingKind::FINISHING_END_PAD => ContributionKind::CONTRIBUTION_END_PAD,
            FinishingKind::FINISHING_NOTCH_FILL => ContributionKind::CONTRIBUTION_NOTCH_FILL,
            FinishingKind::FINISHING_KIND_UNSPECIFIED => {
                ContributionKind::CONTRIBUTION_RELAXED_STRIP
            }
        };
        let cid = self.next_cid();
        self.db.run_contributions.push(RunContribution {
            contribution_id: cid,
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            kind: EnumValue::from(contrib_kind),
            ..Default::default()
        });
        self.db.finishing_provenance.push(FinishingProvenance {
            kind: EnumValue::from(kind),
            layer: layer.to_string(),
            net: net.to_string(),
            rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
            shape_index: idx,
            origin_shape_index,
            ..Default::default()
        });
        idx
    }

    pub(super) fn finish(self) -> (Tree, DrawingBindings) {
        (tree_with_shapes(self.shapes), self.db)
    }
}
